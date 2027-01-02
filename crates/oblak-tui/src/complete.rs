//! What is offered while something is being written, and what is done with it
//! when it is sent: names to finish, slash commands, and Slack's way of pointing
//! at people and places.

use crate::app::{App, At, Due, OverlayKind};
use crate::cards::{Then, Do, Show, about_when, web};
use crate::draft::Draft;
use crate::emoji;
use crate::looks::Look;
use crate::when;
use oblak_store::{Message, Sending};
use serde_json::json;
use std::hash::{BuildHasher, RandomState};
use std::time::{Duration, Instant};

/// The most that is offered at once.
const MOST: usize = 8;
/// How often Slack is told that we are writing.
const TYPED: Duration = Duration::from_secs(4);
const PAUSE: Duration = Duration::from_millis(250);

/// The names that would finish the word the caret is behind.
#[derive(Debug, Clone, Default)]
pub struct Complete {
    /// Where in the draft the word begins, its mark with it.
    pub from: usize,
    pub items: Vec<Choice>,
    pub selected: usize,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Choice {
    pub glyph: String,
    pub name: String,
    pub note: String,
    /// What takes the word's place.
    pub with: String,
}

/// The slash commands that are done here: name, what comes after it, what it does.
const LOCAL: &[(&str, &str, &str)] = &[
    ("active", "", "set yourself active"),
    ("archive", "", "archive this channel"),
    ("away", "", "set yourself away"),
    ("collapse", "", "fold every section of the sidebar"),
    ("create", "name", "make a channel"),
    ("date", "yesterday, or 2026-12-01", "go back to a day"),
    ("dm", "@somebody message", "write to somebody"),
    ("dnd", "1h, or off", "pause notifications"),
    ("drafts", "", "what you have not sent yet"),
    ("expand", "", "unfold every section"),
    ("invite", "@somebody", "add people to this channel"),
    ("join", "#channel", "go into a channel"),
    ("keywords", "ferry, release notes", "words that count as a mention"),
    ("leave", "", "leave this channel"),
    ("msg", "#channel message", "say something somewhere else"),
    ("mute", "", "mute this channel, or unmute it"),
    ("notify", "everything, mentions or nothing", "what makes a noise here"),
    ("open", "#channel", "go to a channel"),
    ("remind", "what in 2h", "have Slack remind you"),
    ("rename", "a-new-name", "rename this channel"),
    ("remove", "@somebody", "take somebody out of this channel"),
    ("schedule", "message tomorrow at 9", "send it later"),
    ("search", "words", "search messages"),
    ("shrug", "message", "\u{af}\\_(\u{30c4})_/\u{af}"),
    ("star", "", "star this channel, or take the star off"),
    ("status", ":emoji: words in 2h", "set your status, or clear it"),
    ("theme", "name", "wear another theme"),
    ("topic", "words", "set the topic"),
    ("upload", "path", "send a file"),
    ("who", "", "who is in here"),
];

fn boundary(c: Option<char>) -> bool {
    !c.is_some_and(|c| c.is_alphanumeric() || c == '_')
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

fn unescape(text: &str) -> String {
    text.replace("&lt;", "<").replace("&gt;", ">").replace("&amp;", "&")
}

/// Something already written the way Slack writes it.
fn points(inside: &str) -> bool {
    let id = |rest: &str| {
        let id = rest.split('|').next().unwrap_or("");
        id.len() > 1 && id.bytes().all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
    };
    !inside.contains(['\n', '<'])
        && (inside.strip_prefix(['@', '#']).is_some_and(id)
            || inside.strip_prefix("!subteam^").is_some_and(id)
            || inside.starts_with("!date^")
            || inside.starts_with("mailto:")
            || web(inside.split('|').next().unwrap_or("")))
}

impl App {
    /// Who a name after an @ is. A name two people go by is nobody's.
    fn called(&self, name: &str) -> Option<&str> {
        if let Some((id, _)) = self.people.iter().find(|(_, person)| person.handle == name && !person.gone) {
            return Some(id);
        }
        let mut found = self.people.iter().filter(|(_, person)| person.shown() == name && !person.gone);
        let one = found.next()?;
        found.next().is_none().then_some(one.0.as_str())
    }

    /// What to write after an @ so that it comes out as this person.
    fn call(&self, id: &str) -> String {
        let person = self.people.get(id);
        person
            .into_iter()
            .flat_map(|person| [person.shown(), &person.handle])
            .find(|name| !name.is_empty() && self.called(name) == Some(id))
            .map_or_else(|| format!("<@{id}>"), |name| format!("@{name}"))
    }

    /// The longest name `text` begins with, of those there are, and what it is.
    fn named(&self, mark: char, text: &str) -> Option<(usize, String)> {
        let fits = |name: &str| {
            !name.is_empty() && text.strip_prefix(name).is_some_and(|rest| !rest.starts_with(|c: char| c.is_alphanumeric()))
        };
        let mut best: Option<(usize, String)> = None;
        let mut offer = |name: &str, out: String| {
            if best.as_ref().is_none_or(|(len, _)| *len < name.len()) {
                best = Some((name.len(), out));
            }
        };
        if mark == '#' {
            for row in self.rows.iter().filter(|row| row.is_channel() && fits(&row.name)) {
                offer(&row.name, format!("<#{}>", row.id));
            }
            return best;
        }
        for name in ["here", "channel", "everyone"].into_iter().filter(|name| fits(name)) {
            offer(name, format!("<!{name}>"));
        }
        for (id, handle, _) in self.groups.iter().filter(|(_, handle, _)| fits(handle)) {
            offer(handle, format!("<!subteam^{id}>"));
        }
        for name in self.people.values().flat_map(|person| [person.shown(), &person.handle]).filter(|name| fits(name)) {
            if let Some(id) = self.called(name) {
                offer(name, format!("<@{id}>"));
            }
        }
        best
    }

    /// What was written, the way Slack has it: people and channels by their ids.
    pub fn outgoing(&self, text: &str) -> String {
        let mut out = String::new();
        let mut rest = text;
        let mut before = None;
        while let Some(first) = rest.chars().next() {
            let code = ["```", "`"].into_iter().find_map(|fence| {
                let inside = rest.strip_prefix(fence)?;
                Some(&rest[..inside.find(fence)? + fence.len() * 2])
            });
            let (made, used) = if let Some(code) = code {
                (escape(code), code.len())
            } else if first == '<'
                && let Some(end) = rest.find('>')
                && points(&rest[1..end])
            {
                (rest[..=end].to_owned(), end + 1)
            } else if matches!(first, '@' | '#')
                && boundary(before)
                && let Some((len, made)) = self.named(first, &rest[1..])
            {
                (made, len + 1)
            } else {
                (escape(first.encode_utf8(&mut [0; 4])), first.len_utf8())
            };
            out.push_str(&made);
            before = rest[..used].chars().next_back();
            rest = &rest[used..];
        }
        out
    }

    /// The other way round: a message as it is written, to be changed.
    pub fn editable(&self, text: &str) -> String {
        let mut out = String::new();
        let mut rest = text;
        while let Some(from) = rest.find('<') {
            out.push_str(&unescape(&rest[..from]));
            let Some(end) = rest[from..].find('>') else { break };
            let raw = &rest[from..=from + end];
            let inside = &raw[1..raw.len() - 1];
            let (target, label) = inside.split_once('|').map_or((inside, None), |(target, label)| (target, Some(label)));
            let group = target.strip_prefix("!subteam^");
            let known = |id: &str| self.groups.iter().find(|(had, _, _)| had == id).map(|(_, handle, _)| format!("@{handle}"));
            let channel = |id: &str| self.rows.iter().find(|row| row.id == id && row.is_channel()).map(|row| format!("#{}", row.name));
            let plain = if let Some(id) = target.strip_prefix('@') {
                Some(self.call(id))
            } else if let Some(id) = target.strip_prefix('#') {
                channel(id)
            } else if let Some(id) = group {
                known(id)
            } else if matches!(target, "!here" | "!channel" | "!everyone") {
                Some(format!("@{}", &target[1..]))
            } else if web(target) && label.is_none_or(|label| target.contains(label)) {
                Some(unescape(target))
            } else {
                None
            };
            out.push_str(plain.as_deref().unwrap_or(raw));
            rest = &rest[from + end + 1..];
        }
        out.push_str(&unescape(rest));
        out
    }

    // finishing a word

    /// Look again at what could be meant by the word that is being written.
    pub fn recomplete(&mut self) {
        let was = self.complete.take();
        if !self.composer_focus {
            return;
        }
        let before = self.writing().before().to_owned();
        let from = before.rfind(|c: char| c.is_whitespace() || matches!(c, '(' | '`')).map_or(0, |at| at + before[at..].chars().next().map_or(1, char::len_utf8));
        let word = &before[from..];
        let mut chars = word.chars();
        let (Some(mark), rest) = (chars.next(), chars.as_str()) else { return };
        let query = rest.to_lowercase();
        let items = match mark {
            '@' => {
                self.want("usergroups");
                let items = self.offer_people(&query);
                self.look_up("users", &query, items.len());
                items
            }
            '#' => {
                let items = self.offer_channels(&query);
                self.look_up("channels", &query, items.len());
                items
            }
            ':' if query.chars().count() >= 2 && !query.contains(':') => {
                self.want("emoji");
                let own: Vec<String> = self.own_emoji.iter().chain(self.emoji_alias.keys()).cloned().collect();
                emoji::search(&query, &own, MOST)
                    .into_iter()
                    .map(|found| Choice {
                        glyph: found.glyph.or_else(|| self.glyph(&found.name)).unwrap_or("\u{25a2}").into(),
                        with: format!(":{}: ", found.name),
                        name: format!(":{}:", found.name),
                        note: String::new(),
                    })
                    .collect()
            }
            '/' if from == 0 && self.editing.is_none() => {
                self.want("commands");
                self.offer_commands(&query)
            }
            _ => return,
        };
        if items.is_empty() {
            return;
        }
        // the one the keys were on stays under them while it is still there
        let held = was.filter(|was| was.selected > 0).and_then(|was| was.items.into_iter().nth(was.selected));
        let selected = held.and_then(|held| items.iter().position(|item| *item == held)).unwrap_or(0);
        self.complete = Some(Complete { from, items, selected });
    }

    fn offer_people(&self, query: &str) -> Vec<Choice> {
        let rank = |names: &[&str]| {
            names
                .iter()
                .filter_map(|name| {
                    let name = name.to_lowercase();
                    match name.find(query)? {
                        0 => Some(0),
                        at if name[..at].ends_with([' ', '-', '_', '.']) => Some(1),
                        _ => Some(2),
                    }
                })
                .min()
        };
        let mut found: Vec<(u8, bool, Choice)> = Vec::new();
        for (id, person) in &self.people {
            if person.gone || person.shown().is_empty() {
                continue;
            }
            let Some(rank) = rank(&[person.shown(), &person.handle, &person.real_name]) else { continue };
            let (sign, _) = crate::cards::presence_sign(person.presence);
            let near = self.rows.iter().any(|row| row.user == *id);
            let note = if person.real_name == person.shown() { String::new() } else { person.real_name.clone() };
            found.push((rank, !near, Choice { glyph: sign.into(), name: person.shown().to_string(), note, with: format!("{} ", self.call(id)) }));
        }
        for (name, note) in [("here", "everybody who is here now"), ("channel", "everybody in the channel"), ("everyone", "everybody there is")] {
            if let Some(rank) = rank(&[name]).filter(|rank| *rank == 0) {
                // it wakes people up, so it is never the first thing offered by itself
                found.push((rank, true, Choice { glyph: "\u{25c8}".into(), name: name.into(), note: note.into(), with: format!("@{name} ") }));
            }
        }
        for (_, handle, _) in &self.groups {
            if let Some(rank) = rank(&[handle]) {
                found.push((rank, true, Choice { glyph: "\u{229e}".into(), name: handle.clone(), note: "group".into(), with: format!("@{handle} ") }));
            }
        }
        found.sort_by_key(|(rank, group, choice)| (*rank, *group, choice.name.to_lowercase()));
        found.into_iter().take(MOST).map(|(_, _, choice)| choice).collect()
    }

    fn offer_channels(&self, query: &str) -> Vec<Choice> {
        let mut found: Vec<_> = self
            .rows
            .iter()
            .filter(|row| row.is_channel())
            .filter_map(|row| Some((row.name.find(query)? > 0, !row.member, row)))
            .collect();
        found.sort_by_key(|(inside, out, row)| (*inside, *out, row.name.len()));
        found
            .into_iter()
            .take(MOST)
            .map(|(_, _, row)| Choice {
                glyph: "#".into(),
                name: row.name.clone(),
                note: crate::markup::plain(self, &row.topic),
                with: format!("#{} ", row.name),
            })
            .collect()
    }

    fn offer_commands(&self, query: &str) -> Vec<Choice> {
        let choice = |name: &str, usage: &str, about: &str| Choice {
            glyph: "/".into(),
            name: format!("{name} {usage}").trim_end().into(),
            note: about.into(),
            with: format!("/{name} "),
        };
        let mut out: Vec<Choice> =
            LOCAL.iter().filter(|(name, ..)| name.starts_with(query)).map(|(name, usage, about)| choice(name, usage, about)).collect();
        for (name, about) in &self.commands {
            let name = name.trim_start_matches('/');
            if name.starts_with(query) && !LOCAL.iter().any(|(had, ..)| *had == name) {
                out.push(choice(name, "", about));
            }
        }
        out.truncate(40);
        out
    }

    /// Ask Slack about a name when few that are known have it.
    pub(crate) fn look_up(&mut self, kind: &'static str, query: &str, known: usize) {
        self.due.retain(|(_, due)| !matches!(due, Due::Names(..)));
        let asked = (kind, query.to_owned());
        if self.live && known < 5 && query.chars().count() >= 2 && !self.looked_up.contains(&asked) {
            self.later(PAUSE, Due::Names(kind, asked.1));
        }
    }

    pub(crate) fn ask_names(&mut self, kind: &'static str, query: String) {
        if self.looked_up.insert((kind, query.clone())) {
            self.ask("directory", json!({"kind": kind, "query": query}));
        }
    }

    pub fn move_choice(&mut self, delta: isize) {
        if let Some(open) = &mut self.complete {
            // round and round, because the list is short and it stands over the text
            let len = open.items.len() as isize;
            open.selected = (open.selected as isize + delta).rem_euclid(len) as usize;
        }
    }

    pub fn take_choice(&mut self) {
        let Some(open) = self.complete.take() else { return };
        if let Some(choice) = open.items.get(open.selected) {
            self.draft_mut().swap(open.from, &choice.with);
        }
    }

    // writing and sending

    /// Change what is being written, and do what follows from its having changed.
    pub fn write(&mut self, edit: impl FnOnce(&mut Draft)) {
        edit(self.draft_mut());
        self.recomplete();
        let words = self.writing().text();
        let worth = self.live && self.editing.is_none() && !words.trim().is_empty() && !words.starts_with('/');
        if worth
            && self.typed.is_none_or(|at| at.elapsed() > TYPED)
            && let Some(channel) = self.open_id().map(str::to_owned)
        {
            self.typed = Some(Instant::now());
            self.ask("typing", json!({"channel_id": channel, "thread_ts": self.thread_root}));
        }
    }

    /// Send what is written. `broadcast` sends a reply to the channel as well.
    pub fn send(&mut self, broadcast: bool) {
        self.complete = None;
        let words = self.writing().text().trim().to_owned();
        if words.is_empty() {
            return;
        }
        if let Some(ts) = self.editing.clone() {
            let at = crate::app::At { channel: self.open_id().unwrap_or_default().to_string(), ts };
            let text = self.outgoing(&words);
            if self.message(&at).is_some_and(|had| had.text != text) {
                self.ask("edit", json!({"channel_id": at.channel, "ts": at.ts, "text": text}));
            }
            self.stop_editing();
            return;
        }
        // +:tada: is a reaction to what was said last
        if let Some(name) = words.strip_prefix("+:").and_then(|rest| rest.strip_suffix(':'))
            && !name.contains([' ', '\n'])
        {
            // what is still on its way has nothing to put a reaction on yet
            let sent = |message: &&Message| message.sending == Sending::Done;
            let last = if self.thread_root.is_some() {
                self.thread_page().into_iter().rfind(sent)
            } else {
                self.messages().iter().rfind(sent)
            };
            if let Some(at) = last.map(|message| At { channel: message.channel_id.clone(), ts: message.ts.clone() }) {
                self.toggle_reaction(&at, name);
                self.draft_mut().take();
            }
            return;
        }
        if let Some(command) = words.strip_prefix('/') {
            let (name, rest) = command.split_once(char::is_whitespace).unwrap_or((command, ""));
            // a path is a message like any other
            if !name.is_empty() && !name.contains('/') {
                // a command can lead somewhere else, where there is another draft
                self.draft_mut().take();
                if let Err(why) = self.slash(&name.to_lowercase(), rest.trim()) {
                    self.status = why;
                    *self.draft_mut() = Draft::from(words.as_str());
                }
                return;
            }
        }
        let Some(channel) = self.open_id().map(str::to_owned) else {
            self.status = "no channel is open".into();
            return;
        };
        let thread = self.thread_root.clone();
        self.draft_mut().take();
        self.say(&channel, thread, &words, broadcast);
        if self.thread_root.is_some() {
            self.thread_scroll.up.set(0);
        } else {
            self.scroll.up.set(0);
        }
    }

    /// Say something somewhere. It is on screen before Slack has it.
    pub fn say(&mut self, channel: &str, thread: Option<String>, words: &str, broadcast: bool) {
        let now = chrono::Utc::now();
        let lot = RandomState::new();
        let (a, b) = (lot.hash_one(0u8), lot.hash_one(1u8));
        let message = Message {
            channel_id: channel.to_owned(),
            ts: format!("{}.{:06}", now.timestamp(), now.timestamp_subsec_micros()),
            is_broadcast: broadcast && thread.is_some(),
            thread_ts: thread,
            user_id: Some(self.my_id().to_string()),
            text: self.outgoing(words),
            client_id: Some(format!(
                "{:08x}-{:04x}-4{:03x}-8{:03x}-{:012x}",
                a >> 32,
                a >> 16 & 0xffff,
                a & 0xfff,
                b >> 48 & 0xfff,
                b & 0xffff_ffff_ffff
            )),
            sending: Sending::Going,
            ..Message::default()
        };
        self.typed = None;
        if self.open_id() == Some(channel) {
            if message.is_reply() {
                if self.thread_root == message.thread_ts {
                    self.thread_messages.push(message.clone());
                    self.thread_cursor = self.thread_messages.len().saturating_sub(1);
                }
            } else {
                self.new_from = None;
                if self.newer {
                    self.reload();
                }
                self.push_message(message.clone());
                self.msg_cursor = self.messages().len() - 1;
                self.motion.fire("stir", 1600.0);
            }
        }
        self.post(&message);
    }

    pub(crate) fn post(&mut self, message: &Message) {
        self.ask(
            "send",
            json!({
                "channel_id": message.channel_id, "thread_ts": message.thread_ts, "text": message.text,
                "client_id": message.client_id, "broadcast": message.is_broadcast,
            }),
        );
    }

    /// The people or places some words begin with, and the words after them.
    fn aimed(&self, words: &str) -> (Vec<String>, String) {
        let written = self.outgoing(words);
        let mut rest = written.as_str();
        let mut ids = Vec::new();
        while let Some(after) = rest.trim_start_matches([' ', ',']).strip_prefix('<') {
            let Some((inside, after)) = after.split_once('>') else { break };
            let Some(id) = inside.strip_prefix(['@', '#']) else { break };
            ids.push(id.split('|').next().unwrap_or(id).to_owned());
            rest = after;
        }
        (ids, self.editable(rest.trim_start()))
    }

    /// Do a slash command, here or, when it is not one of ours, at Slack's.
    fn slash(&mut self, name: &str, rest: &str) -> Result<(), String> {
        let row = self.open_channel.map(|at| self.rows[at].clone());
        let here = || row.clone().ok_or_else(|| "no channel is open".to_owned());
        let place = || here().and_then(|row| if row.is_channel() { Ok(row) } else { Err("this is not a channel".into()) });
        let now = chrono::Local::now();
        match name {
            "active" => self.ask_and("set_presence", json!({"state": "auto"}), "you are active"),
            "away" => self.ask_and("set_presence", json!({"state": "away"}), "you are away"),
            "archive" => {
                let does = Do::Ask("archive", json!({"channel_id": place()?.id}), "archived".into());
                self.run(Do::Sure("Archive it for everybody?".into(), does.into()));
            }
            "leave" => {
                let does = Do::Ask("leave", json!({"channel_id": place()?.id}), "you have left".into());
                self.run(Do::Sure("Leave the channel?".into(), does.into()));
            }
            "collapse" | "expand" => self.collapse_all(name == "collapse"),
            "create" => {
                if rest.is_empty() {
                    return Err("it needs a name: /create garden-club".into());
                }
                self.ask_and("create", json!({"name": crate::cards::channel_name(rest)}), format!("made #{}", crate::cards::channel_name(rest)));
            }
            "date" => {
                if rest.is_empty() {
                    self.run(Do::Write(Then::Date));
                } else {
                    self.jump_to_day(when::past(rest, now).ok_or(crate::cards::DAY)?)?;
                }
            }
            "drafts" => self.show_card(Show::Drafts),
            "keywords" => match rest {
                "" => self.run(Do::Write(Then::Keywords)),
                _ => self.set_keywords(rest),
            },
            "notify" => {
                let channel = here()?;
                match rest {
                    "" => self.show_card(Show::Notify(channel.id)),
                    "everything" | "mentions" | "nothing" | "default" => {
                        self.ask_and("notify", json!({"channel_id": channel.id, "name": rest}), format!("{}: {rest}", channel.title()));
                    }
                    _ => return Err("say how much: /notify everything, mentions, nothing or default".into()),
                }
            }
            "dnd" => {
                let rest = rest.strip_prefix("for ").unwrap_or(rest);
                let minutes = match rest {
                    "" => 60,
                    "off" | "stop" | "end" => 0,
                    _ => when::length(rest).map(|s| s / 60).or_else(|| when::parse(rest, now).map(|at| (at - now.timestamp()) / 60)).ok_or("say how long: /dnd 2h, or /dnd off")?,
                };
                let said = if minutes == 0 { "notifications are back on".to_owned() } else { format!("quiet until {}", when::clock(now.timestamp() + minutes * 60)) };
                self.ask_and("snooze", json!({"minutes": minutes}), said);
            }
            "msg" | "dm" => {
                let (ids, words) = self.aimed(rest);
                let to = ids.first().ok_or("say who, or where: /msg @somebody hello")?.clone();
                let known = self.rows.iter().find(|row| row.id == to || row.user == to).map(|row| row.id.clone());
                match known {
                    Some(channel) => {
                        if !words.is_empty() {
                            self.say(&channel, None, &words, false);
                            self.status = "sent".into();
                        }
                        if words.is_empty() || name == "dm" {
                            self.go(&channel);
                        }
                    }
                    None => self.ask("open_dm", json!({"users": ids, "say": words})),
                }
            }
            "invite" | "remove" | "kick" => {
                let channel = place()?;
                let (ids, _) = self.aimed(rest);
                if ids.is_empty() {
                    return Err(format!("say who: /{name} @somebody"));
                }
                let who = ids.iter().map(|id| self.name_of(id)).collect::<Vec<_>>().join(", ");
                if name == "invite" {
                    self.ask_and("invite", json!({"channel_id": channel.id, "users": ids}), format!("added {who}"));
                } else {
                    for id in &ids {
                        self.ask_and("kick", json!({"channel_id": channel.id, "user_id": id}), format!("{who} is out of {}", channel.title()));
                    }
                }
            }
            "join" | "open" => {
                let (ids, _) = self.aimed(rest);
                let hashed = format!("#{}", rest.trim_start_matches('#'));
                let to = ids.into_iter().chain(self.aimed(&hashed).0).next();
                match to {
                    Some(id) if name == "join" && self.row_of(&id).is_some_and(|row| !self.rows[row].member) => {
                        self.ask("join", json!({"channel_id": id}));
                    }
                    Some(id) => self.go(&id),
                    None => {
                        self.show_card(Show::Channels);
                        self.edit_query(|query| query.push_str(rest.trim_start_matches('#')));
                    }
                }
            }
            "mute" | "star" => {
                let row = here()?;
                let at = self.row_of(&row.id);
                let on = if name == "mute" { row.muted } else { self.sections.iter().any(|s| s.kind == "stars" && at.is_some_and(|at| s.rows.contains(&at))) };
                let said = match (name, on) {
                    ("mute", true) => "unmuted",
                    ("mute", _) => "muted",
                    (_, true) => "no longer starred",
                    _ => "starred",
                };
                self.ask_and(if name == "mute" { "mute" } else { "star" }, json!({"channel_id": row.id, "on": !on}), said);
            }
            "remind" => {
                let rest = rest.strip_prefix("me ").unwrap_or(rest);
                let rest = rest.strip_prefix("to ").unwrap_or(rest);
                if rest.is_empty() || rest == "list" {
                    self.show_card(Show::Reminders);
                    return Ok(());
                }
                let (what, at) = about_when(rest, now).ok_or("say what and when: /remind water the plants in 2h")?;
                self.ask_and("remind", json!({"text": what, "at": at}), format!("slack will remind you {}", when::soon(at)));
            }
            "rename" => {
                if rest.is_empty() {
                    return Err("it needs a name".into());
                }
                self.ask_and("rename", json!({"channel_id": place()?.id, "name": crate::cards::channel_name(rest)}), "renamed");
            }
            "schedule" => {
                let (what, at) = about_when(rest, now).ok_or("say what and when: /schedule good morning tomorrow at 9")?;
                let args = json!({"channel_id": here()?.id, "thread_ts": self.thread_root, "text": self.outgoing(&what), "at": at});
                self.ask_and("schedule", args, format!("it will be sent {}", when::soon(at)));
            }
            "search" => {
                self.show_card(Show::Search);
                self.edit_query(|query| query.push_str(rest));
            }
            "shrug" => {
                let words = format!("{rest} \u{af}\\_(\u{30c4})_/\u{af}");
                self.say(&here()?.id, self.thread_root.clone(), words.trim(), false);
            }
            "status" => match rest {
                "" => self.show_card(Show::Status),
                "clear" => self.set_status("", "", 0),
                _ => self.write_status(rest),
            },
            "theme" => match Look::named(rest) {
                Some(look) => self.keep_look(look),
                None if rest.is_empty() => self.open_overlay(OverlayKind::Themes),
                None => return Err(format!("there are {}", Look::ALL.map(Look::name).join(", "))),
            },
            "topic" => {
                let text = self.outgoing(rest);
                self.ask_and("set_topic", json!({"channel_id": here()?.id, "text": text}), "the topic is set");
            }
            "upload" => return self.upload(&[rest.trim_matches('"').to_owned()]),
            "who" => self.show_card(Show::Members(here()?.id)),
            _ => {
                let known = self.commands.iter().any(|(had, _)| had.trim_start_matches('/') == name);
                if !self.commands.is_empty() && !known && name != "me" {
                    return Err(format!("there is no command /{name}"));
                }
                let args = json!({"channel_id": here()?.id, "thread_ts": self.thread_root, "name": name, "text": self.outgoing(rest)});
                self.ask("slash", args);
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture;

    fn typed(app: &mut App, text: &str) {
        for c in text.chars() {
            app.write(|draft| draft.push(c));
        }
    }

    #[test]
    fn names_go_out_as_slack_has_them_and_come_back_as_they_were_written() {
        let mut app = fixture::app();
        app.groups = vec![("S1".into(), "on-call".into(), "On-call".into())];
        app.people.get_mut("U3").unwrap().display_name = "Carol Ann".into();
        for (written, sent) in [
            ("hi @alice, see #pxl & <b>", "hi <@U1>, see <#C1> &amp; &lt;b&gt;"),
            ("@Carol Ann's turn @here", "<@U3>'s turn <!here>"),
            ("mail me@alice.dev or `@alice` or @aliceish", "mail me@alice.dev or `@alice` or @aliceish"),
            ("```@alice < b```", "```@alice &lt; b```"),
            ("@on-call https://a.dev/?a=1&b=2", "<!subteam^S1> https://a.dev/?a=1&amp;b=2"),
            ("> quoted\nand 日本 é", "&gt; quoted\nand 日本 é"),
            ("<https://a.dev|the notes>", "<https://a.dev|the notes>"),
        ] {
            assert_eq!(app.outgoing(written), sent);
            assert_eq!(app.editable(sent), written);
        }
        for text in ["", "<", "<@", "@", "#", "`", "```", "a<b>c", "<@>", "é@é"] {
            app.editable(&app.outgoing(text));
            app.editable(text);
        }
    }

    #[test]
    fn a_name_two_people_go_by_never_reaches_the_wrong_one() {
        let mut app = fixture::app();
        app.composer_focus = true;
        app.people.get_mut("U3").unwrap().display_name = "alex".into();
        app.people.get_mut("U5").unwrap().display_name = "alex".into();
        assert_eq!(app.outgoing("@alex"), "@alex");
        typed(&mut app, "@alex");
        let sent: Vec<String> = app.complete.clone().unwrap().items.iter().map(|item| app.outgoing(item.with.trim())).collect();
        assert_eq!(sent.len(), 2);
        assert!(sent.contains(&"<@U3>".to_owned()) && sent.contains(&"<@U5>".to_owned()), "{sent:?}");
    }

    #[test]
    fn a_word_is_finished_where_it_stands() {
        let mut app = fixture::app();
        // The fixture stands in the message list, so a test that types into the composer says so.
        app.composer_focus = true;
        typed(&mut app, "hey @al");
        assert_eq!(app.complete.as_ref().unwrap().items[0].name, "alice");
        app.take_choice();
        assert_eq!(app.draft.text(), "hey @alice ");
        typed(&mut app, "in #ge");
        app.take_choice();
        typed(&mut app, ":tad");
        app.take_choice();
        assert_eq!(app.draft.text(), "hey @alice in #general :tada: ");
        typed(&mut app, "at 10:30, a/b");
        assert!(app.complete.is_none());
        app.draft.take();
        typed(&mut app, "/sta");
        assert!(app.complete.as_ref().unwrap().items.iter().any(|item| item.with == "/status "));
    }

    #[test]
    fn a_message_is_on_screen_before_it_is_sent_and_is_not_there_twice_after() {
        let mut app = fixture::app();
        app.composer_focus = true;
        let before = app.messages().len();
        typed(&mut app, "hello @alice");
        app.complete = None;
        app.send(false);
        assert!(app.draft.is_empty());
        let made = app.messages().last().unwrap().clone();
        assert_eq!((made.text.as_str(), &made.sending), ("hello <@U1>", &Sending::Going));
        let ask = app.outbox.pop().unwrap();
        assert_eq!((ask.cmd, ask.args["client_id"].as_str()), ("send", made.client_id.as_deref()));
        app.sent(70, ask);
        // the socket can be there before the answer
        let mut wire = serde_json::to_value(&made).unwrap();
        wire["ts"] = "1999999999.000100".into();
        let heard = json!({"kind": "event", "seq": 40, "event": "message_new", "data": wire});
        let reply = json!({"kind": "reply", "id": 70, "ok": true, "data": {"message": wire}});
        for line in [heard, reply] {
            crate::apply_line(&mut app, &serde_json::from_value(line).unwrap());
        }
        assert_eq!(app.messages().len(), before + 1);
        assert_eq!(app.messages().last().unwrap().sending, Sending::Done);
    }

    #[test]
    fn slash_commands_do_what_they_say_and_a_wrong_one_is_kept_to_be_put_right() {
        let mut app = fixture::app();
        app.commands = vec![("/deploy".into(), "ship".into())];
        let mut run = |text: &str| {
            app.outbox.clear();
            app.overlay = None;
            app.draft = Draft::from(text);
            app.send(false);
            (app.outbox.last().map(|ask| (ask.cmd, ask.args.clone())), app.draft.text().to_owned())
        };
        assert_eq!(run("/away").0.unwrap(), ("set_presence", json!({"state": "away"})));
        assert_eq!(run("/dnd 2h").0.unwrap().1["minutes"], 120);
        assert_eq!(run("/invite @alice @bob").0.unwrap().1["users"], json!(["U1", "U2"]));
        assert_eq!(run("/deploy web").0.unwrap(), ("slash", json!({"channel_id": "C2", "thread_ts": null, "name": "deploy", "text": "web"})));
        assert_eq!(run("/topic about @alice").0.unwrap().1["text"], "about <@U1>");
        assert_eq!(run("/shrug oh well").0.unwrap().1["text"], "oh well \u{af}\\_(\u{30c4})_/\u{af}");
        assert_eq!(run("/remind me to water it in 2h").0.unwrap().1["text"], "water it");
        assert_eq!(run("/nonsense"), (None, "/nonsense".into()));
        assert_eq!(run("/invite"), (None, "/invite".into()));
        assert_eq!(run("/usr/bin is a path").0.unwrap().0, "send");
        assert_eq!(run("+:tada:").0.unwrap().0, "react");
    }
}
