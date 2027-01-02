//! Everything that is picked from a list or written on one line: menus, search,
//! people, files, and what choosing something in them does.
//!
//! A card is data and so is what its lines do, so a feature is a few lines here
//! and none in the painter.

use crate::app::{App, Ask, At, Due, Effect, OverlayKind, Presence, RowKind, Section, SignIn, View};
use crate::draft::Draft;
use crate::emoji;
use crate::markup;
use crate::text;
use crate::theme::Token;
use crate::when;
use oblak_store::{Message, Sending};
use serde_json::{Value, json};
use std::time::Duration;

/// How long typing has to pause before what was typed is searched for.
const PAUSE: Duration = Duration::from_millis(250);

#[derive(Debug, Clone, Default)]
pub struct Card {
    pub title: String,
    /// What the field says before anything is typed in it.
    pub hint: String,
    pub items: Vec<Item>,
    pub source: Source,
    pub waiting: bool,
    /// What it says when there is nothing in it.
    pub none: String,
    pub then: Option<Then>,
}

/// Where the lines come from.
#[derive(Debug, Clone, Default)]
pub enum Source {
    /// They are all here, and typing narrows them down.
    #[default]
    Held,
    /// The emoji, for this message.
    Emoji(At),
    /// Typing asks again, with the words as the query.
    Asked(&'static str, Value),
}

#[derive(Debug, Clone, Default)]
pub struct Item {
    pub glyph: String,
    pub tint: Option<Token>,
    pub name: String,
    /// At the right.
    pub note: String,
    /// Under the name.
    pub about: String,
    pub does: Do,
    /// What the delete key does to it.
    pub drop: Do,
}

fn item(glyph: &str, name: impl Into<String>, does: Do) -> Item {
    Item { glyph: glyph.into(), name: name.into(), does, ..Item::default() }
}

impl Item {
    fn note(mut self, note: impl Into<String>) -> Self {
        self.note = note.into();
        self
    }

    fn about(mut self, about: impl Into<String>) -> Self {
        self.about = about.into();
        self
    }

    fn tint(mut self, token: Token) -> Self {
        self.tint = Some(token);
        self
    }

    fn drop(mut self, does: Do) -> Self {
        self.drop = does;
        self
    }
}

/// What choosing a line does.
#[derive(Debug, Clone, Default, PartialEq)]
pub enum Do {
    #[default]
    Nothing,
    Go(String),
    /// A conversation with these people.
    Dm(Vec<String>),
    Jump { at: At, thread: Option<String> },
    React(At, String),
    Ask(&'static str, Value, String),
    /// Ask first whether it is really wanted. The question names what it is about, so it is
    /// a String and not a literal: a confirmation that cannot say what it confirms is no
    /// confirmation. The yes is tinted as a warning, because this is for the answers that
    /// cannot be taken back.
    Sure(String, Box<Do>),
    /// Ask first, and the answer is not a warning: nothing is destroyed by it. Joining a
    /// channel is the case this exists for - it is visible to other people, and it is undone
    /// by leaving.
    Confirm(String, Box<Do>),
    /// Take a line out of the card as well.
    Without(Box<Do>),
    Show(Show),
    Write(Then),
    Open(String),
    Copy(String, &'static str),
    CopyLink(At),
    Reply(At),
    Edit(At),
    Pin(At),
    MarkUnread(At),
    /// Send one that did not get there again, or let it go.
    Again(At),
    Forget(At),
    ReadAll,
    Team(String),
    /// Where something is half written, by the key it is kept under.
    Draft(String),
    DropDraft(String),
    SignIn,
    Pictures,
    Scenery,
    Themes,
    Help,
    Restart,
    Quit,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Show {
    Everything,
    Channel(String),
    Message(At),
    Emoji(At),
    Who(At),
    Forward(At),
    Remind(At),
    Links(At),
    Person(String),
    Members(String),
    Invite(String),
    Sections(String),
    Pins(String),
    Bookmarks(String),
    Files(Option<String>),
    FilesOf(String),
    Threads,
    Activity,
    Later,
    Scheduled,
    Reminders,
    Search,
    SearchIn(String),
    SearchFiles,
    Drafts,
    Notify(String),
    Channels,
    People,
    Teams,
    Status,
    Snooze,
}

/// What is done with a line that was written.
#[derive(Debug, Clone, PartialEq)]
pub enum Then {
    Topic(String),
    Purpose(String),
    Rename(String),
    Create { private: bool },
    Section(String),
    Bookmark(String),
    Upload,
    Schedule,
    Remind,
    RemindAt(At),
    Status,
    Date,
    Keywords,
    Profile(&'static str),
}

fn str_of<'a>(v: &'a Value, key: &str) -> &'a str {
    v.get(key).and_then(Value::as_str).unwrap_or_default()
}

fn each<'a>(data: &'a Value, key: &str) -> impl Iterator<Item = &'a Value> {
    data.get(key).and_then(Value::as_array).into_iter().flatten()
}

pub(crate) fn presence_sign(presence: Presence) -> (&'static str, Token) {
    match presence {
        Presence::Active => ("\u{25cf}", Token::Ok),
        Presence::Dnd => ("\u{25a0}", Token::Danger),
        Presence::Away | Presence::Unknown => ("\u{25cb}", Token::Faint),
    }
}

impl View {
    pub(crate) fn show(self) -> Show {
        match self {
            Self::Threads => Show::Threads,
            Self::Later => Show::Later,
            Self::Scheduled => Show::Scheduled,
            Self::Activity => Show::Activity,
        }
    }
}

impl App {
    fn card(&mut self, kind: OverlayKind, card: Card) {
        self.open_overlay(kind);
        if let Some(open) = &mut self.overlay {
            open.card = card;
        }
    }

    fn list(&mut self, title: impl Into<String>, items: Vec<Item>) {
        self.card(OverlayKind::List, Card { title: title.into(), hint: "find".into(), items, none: "nothing here".into(), ..Card::default() });
    }

    /// A card whose lines are on their way.
    fn asked(&mut self, title: impl Into<String>, none: &str, cmd: &'static str, args: Value) {
        let source = Source::Held;
        self.card(OverlayKind::List, Card { title: title.into(), hint: "find".into(), source, waiting: true, none: none.into(), ..Card::default() });
        self.outbox.push(Ask { cmd, args, card: self.card_number, ..Ask::default() });
    }

    /// A card that asks again as somebody types.
    fn searched(&mut self, title: &str, hint: &str, none: &str, cmd: &'static str, args: Value, at_once: bool) {
        let source = Source::Asked(cmd, args);
        self.card(OverlayKind::List, Card { title: title.into(), hint: hint.into(), source, none: none.into(), ..Card::default() });
        if at_once {
            self.ask_query(self.card_number);
        }
    }

    fn prompt(&mut self, title: impl Into<String>, hint: &str, now: &str, then: Then) {
        self.card(OverlayKind::Prompt, Card { title: title.into(), hint: hint.into(), then: Some(then), ..Card::default() });
        if let Some(open) = &mut self.overlay {
            open.query = Draft::from(now);
        }
    }

    pub(crate) fn query_changed(&mut self) {
        if self.overlay.as_ref().is_some_and(|open| open.kind == OverlayKind::Switcher) {
            let query = self.query();
            let known = self.places().len();
            let kind = if query.starts_with('#') { "channels" } else { "users" };
            self.look_up(kind, query.trim_start_matches(['#', '@']), known);
        }
        if let Some(open) = &mut self.overlay
            && matches!(open.card.source, Source::Asked(..))
        {
            open.card.waiting = true;
            let number = open.number;
            self.due.retain(|(_, due)| !matches!(due, Due::Query(_)));
            self.later(PAUSE, Due::Query(number));
        }
    }

    pub(crate) fn ask_query(&mut self, number: u64) {
        let Some(open) = self.overlay.as_mut().filter(|open| open.number == number) else { return };
        let Source::Asked(cmd, args) = &open.card.source else { return };
        let query = open.query.text().trim().to_owned();
        if query.is_empty() && cmd == &"search" {
            open.card.waiting = false;
            open.card.items.clear();
            return;
        }
        let (cmd, mut args) = (*cmd, args.clone());
        args["query"] = query.into();
        open.card.waiting = true;
        self.outbox.push(Ask { cmd, args, card: number, ..Ask::default() });
    }

    /// The answer a card was waiting for.
    pub(crate) fn fill_card(&mut self, ask: &Ask, data: &Value) {
        let Some(open) = self.overlay.as_ref().filter(|open| ask.card > 0 && open.number == ask.card) else { return };
        if let Source::Asked(..) = open.card.source
            && str_of(&ask.args, "query") != open.query.text().trim()
        {
            return; // the answer to what was typed before this
        }
        let items = if ask.cmd == "person" { self.person_items(str_of(&ask.args, "user_id")) } else { self.items(ask, data) };
        if let Some(open) = &mut self.overlay {
            open.card.items = items;
            open.card.waiting = false;
            open.selected = 0;
        }
    }

    fn items(&self, ask: &Ask, data: &Value) -> Vec<Item> {
        let channel = str_of(&ask.args, "channel_id").to_owned();
        let mut out = Vec::new();
        for found in each(data, "found") {
            if let Ok(message) = serde_json::from_value::<Message>(found.clone()) {
                out.push(self.found(ask.cmd, data, &message));
            }
        }
        for found in each(data, "files") {
            let file = &found["file"];
            let id = str_of(file, "id");
            let who = self.name_of(str_of(found, "user_id"));
            let at = found.get("at").and_then(Value::as_i64).unwrap_or(0);
            let bytes = file.get("bytes").and_then(Value::as_u64).unwrap_or(0);
            let save = Do::Ask("save_file", json!({"file_id": id}), "saving\u{2026}".into());
            out.push(item("\u{25a4}", str_of(file, "name"), save).note(when::ago(at)).about(format!("{who}, {}", text::size(bytes))));
        }
        for found in each(data, "channels") {
            let (id, count) = (str_of(found, "id"), found.get("member_count").and_then(Value::as_u64).unwrap_or(0));
            let member = found.get("is_member").and_then(Value::as_bool).unwrap_or(false);
            let about = [str_of(found, "purpose"), str_of(found, "topic")].into_iter().find(|s| !s.is_empty()).unwrap_or("");
            let mut note = format!("{count} {}", if count == 1 { "member" } else { "members" });
            if member {
                note.insert_str(0, "joined, ");
            }
            out.push(item("#", str_of(found, "name"), Do::Go(id.into())).note(note).about(markup::plain(self, about)));
        }
        for found in each(data, "users") {
            let id = str_of(found, "id");
            if !self.people.contains_key(id) {
                continue;
            }
            out.push(match ask.args.get("invite").and_then(Value::as_str) {
                Some(channel) => {
                    let said = format!("added {}", self.name_of(id));
                    self.person_item(id, Do::Ask("invite", json!({"channel_id": channel, "users": [id]}), said))
                }
                None => self.person_item(id, Do::Show(Show::Person(id.into()))),
            });
        }
        for found in each(data, "bookmarks") {
            let (id, url) = (str_of(found, "id"), str_of(found, "url"));
            let drop = Do::Ask("remove_bookmark", json!({"channel_id": channel, "id": id}), "removed the bookmark".into());
            let glyph = self.glyph(str_of(found, "emoji").trim_matches(':')).unwrap_or("\u{25c7}");
            out.push(item(glyph, str_of(found, "title"), Do::Open(url.into())).about(url).drop(Do::Without(drop.into())));
        }
        if ask.cmd == "bookmarks" {
            out.push(item("+", "Add a bookmark\u{2026}", Do::Write(Then::Bookmark(channel.clone()))));
        }
        for found in each(data, "scheduled") {
            let (id, channel) = (str_of(found, "id"), str_of(found, "channel_id"));
            let at = found.get("at").and_then(Value::as_i64).unwrap_or(0);
            let place = self.row_of(channel).map_or_else(|| channel.to_owned(), |row| self.rows[row].title());
            let drop = Do::Ask("unschedule", json!({"channel_id": channel, "id": id}), "it will not be sent".into());
            let name = markup::plain(self, str_of(found, "text"));
            out.push(item("\u{25d4}", name, Do::Go(channel.into())).note(when::soon(at)).about(place).drop(Do::Without(drop.into())));
        }
        for found in each(data, "reminders") {
            let at = found.get("at").and_then(Value::as_i64).unwrap_or(0);
            let done = Do::Ask("finish_reminder", json!({"id": str_of(found, "id")}), "done".into());
            let name = markup::plain(self, str_of(found, "text"));
            out.push(item("\u{25d4}", name, Do::Without(done.clone().into())).note(when::soon(at)).drop(Do::Without(done.into())));
        }
        out
    }

    /// A message somewhere else, as a line that goes to it.
    fn found(&self, cmd: &str, data: &Value, message: &Message) -> Item {
        let who = message.user_id.as_deref().map(|id| self.name_of(id)).or(message.bot_name.clone()).unwrap_or_else(|| "someone".to_string());
        let place = self.row_of(&message.channel_id).map_or_else(String::new, |row| format!("  {}", self.rows[row].title()));
        let at = At { channel: message.channel_id.clone(), ts: message.ts.clone() };
        // the root of a thread is in the thread too, but it is the channel it is found in
        let thread = message.thread_ts.clone().filter(|root| *root != message.ts || cmd == "threads");
        let mut said = markup::plain(self, &message.text);
        if said.is_empty()
            && let Some(file) = message.files.first()
        {
            said.clone_from(&file.name);
        }
        let note = |key: &str| data.get(key).and_then(|of| of.get(&message.ts)).cloned().unwrap_or_default();
        let mut name = format!("{who}{place}");
        if let Some(why) = note("why").as_str() {
            name = format!("{name}  {}", markup::plain(self, why));
        }
        if let Some(count) = note("unread").as_u64() {
            name = format!("{name}  {count} new");
        }
        let mut line = item("\u{258f}", name, Do::Jump { at: at.clone(), thread }).about(said).note(when::ago(message.seconds()));
        if let Some(due) = note("due").as_i64() {
            line.note = when::soon(due);
        }
        let here = json!({"channel_id": at.channel, "ts": at.ts});
        line.drop = match cmd {
            "saved" => Do::Without(Do::Ask("unsave", here, "no longer saved".into()).into()),
            "pins" => Do::Without(Do::Ask("unpin", here, "unpinned".into()).into()),
            _ => Do::Nothing,
        };
        line
    }

    fn person_item(&self, id: &str, does: Do) -> Item {
        let Some(person) = self.people.get(id) else { return item("\u{25cb}", id, does) };
        let (sign, tint) = presence_sign(person.presence);
        let mut about = person.title.clone();
        if !person.real_name.is_empty() && person.real_name != person.shown() {
            about = if about.is_empty() { person.real_name.clone() } else { format!("{}, {about}", person.real_name) };
        }
        let status = match self.glyph(person.emoji.as_deref().unwrap_or_default()) {
            Some(glyph) => format!("{glyph} {}", person.status),
            None => person.status.clone(),
        };
        let name = if person.is_bot { format!("{}  app", person.shown()) } else { person.shown().to_string() };
        item(sign, name, does).tint(tint).about(about).note(status)
    }

    /// The lines of a card that are shown for what has been typed in it.
    pub fn shown_items(&self) -> Vec<Item> {
        let Some(open) = &self.overlay else { return Vec::new() };
        match &open.card.source {
            Source::Asked(..) => open.card.items.clone(),
            Source::Held => {
                let query = self.query();
                let has = |item: &&Item| {
                    item.name.to_lowercase().contains(&query) || item.about.to_lowercase().contains(&query)
                };
                open.card.items.iter().filter(has).cloned().collect()
            }
            Source::Emoji(at) => {
                let own: Vec<String> = self.own_emoji.iter().chain(self.emoji_alias.keys()).cloned().collect();
                let mut found = emoji::search(open.query.text(), &own, 60);
                if open.query.text().trim().is_empty() {
                    // the ones that are used are the ones that are wanted
                    found.retain(|found| !self.recent.contains(&found.name));
                    let used = self.recent.iter().map(|name| emoji::Found { name: name.clone(), glyph: emoji::glyph(name) });
                    found.splice(0..0, used);
                }
                found
                    .into_iter()
                    .map(|found| {
                        let glyph = found.glyph.or_else(|| self.glyph(&found.name));
                        let does = Do::React(at.clone(), found.name.clone());
                        let line = item(glyph.unwrap_or("\u{25a2}"), format!(":{}:", found.name), does);
                        if glyph.is_none() { line.note("yours") } else { line }
                    })
                    .collect()
            }
        }
    }

    /// Choose the line the keys are on.
    pub fn choose_item(&mut self) {
        let chosen = self.overlay.as_ref().and_then(|open| self.shown_items().into_iter().nth(open.selected));
        let Some(chosen) = chosen.filter(|chosen| chosen.does != Do::Nothing) else { return };
        if !matches!(chosen.does, Do::Without(_)) {
            self.overlay = None;
        }
        self.run(chosen.does);
    }

    /// What the delete key does to the line the keys are on.
    pub fn drop_item(&mut self) {
        let chosen = self.overlay.as_ref().and_then(|open| self.shown_items().into_iter().nth(open.selected));
        if let Some(chosen) = chosen {
            self.run(chosen.drop);
        }
    }

    /// Do what was written for.
    pub fn choose_prompt(&mut self) {
        let Some(open) = &self.overlay else { return };
        let written = open.query.text().trim().to_owned();
        let Some(then) = open.card.then.clone() else { return };
        match self.written(then, &written) {
            Ok(()) => {}
            Err(why) => {
                if let Some(open) = &mut self.overlay {
                    open.card.none = why;
                }
            }
        }
    }

    fn written(&mut self, then: Then, written: &str) -> Result<(), String> {
        let now = chrono::Local::now();
        let need = |what: &str| if written.is_empty() { Err(what.to_owned()) } else { Ok(()) };
        match then {
            Then::Topic(channel) => {
                let text = self.outgoing(written);
                self.ask_and("set_topic", json!({"channel_id": channel, "text": text}), "the topic is set");
            }
            Then::Purpose(channel) => {
                let text = self.outgoing(written);
                self.ask_and("set_purpose", json!({"channel_id": channel, "text": text}), "the description is set");
            }
            Then::Rename(channel) => {
                need("it needs a name")?;
                self.ask_and("rename", json!({"channel_id": channel, "name": channel_name(written)}), "renamed");
            }
            Then::Create { private } => {
                need("it needs a name")?;
                let name = channel_name(written);
                let said = format!("made #{name}");
                self.ask_and("create", json!({"name": name, "private": private}), said);
            }
            Then::Section(channel) => {
                need("it needs a name")?;
                self.ask("create_section", json!({"name": written, "channel_id": channel}));
            }
            Then::Bookmark(channel) => {
                let (url, title) = written.split_once(char::is_whitespace).unwrap_or((written, written));
                if !web(url) {
                    return Err("it needs a link, and then what to call it".into());
                }
                let args = json!({"channel_id": channel, "url": url, "name": title.trim()});
                self.ask_and("add_bookmark", args, "bookmarked");
            }
            Then::Upload => {
                need("it needs a file")?;
                return self.upload(&[written.trim_matches('"').to_owned()]);
            }
            Then::Schedule => {
                let at = when::parse(written, now).ok_or(WHEN)?;
                self.schedule(at)?;
            }
            Then::Remind => {
                let (what, at) = about_when(written, now).ok_or("say what and when: water the plants in 2h")?;
                self.ask_and("remind", json!({"text": what, "at": at}), format!("slack will remind you {}", when::soon(at)));
            }
            Then::RemindAt(at) => {
                let due = when::parse(written, now).ok_or(WHEN)?;
                self.remind_at(&at, due);
            }
            Then::Status => self.write_status(written),
            Then::Date => self.jump_to_day(when::past(written, now).ok_or(DAY)?)?,
            Then::Keywords => self.set_keywords(written),
            Then::Profile(field) => {
                self.ask_and("set_profile", json!({"name": field, "text": written}), "your profile is changed");
            }
        }
        self.overlay = None;
        Ok(())
    }

    /// A status as it is written: `:palm_tree: away for a while in 3h`.
    pub(crate) fn write_status(&mut self, written: &str) {
        let (emoji, words) = match written.strip_prefix(':').and_then(|rest| rest.split_once(':')) {
            Some((emoji, words)) => (emoji, words.trim()),
            None => (if written.is_empty() { "" } else { "speech_balloon" }, written),
        };
        let (words, until) = about_when(words, chrono::Local::now()).unwrap_or_else(|| (words.to_owned(), 0));
        self.set_status(emoji, &words, until);
    }

    pub(crate) fn set_status(&mut self, emoji: &str, words: &str, until: i64) {
        let said = if words.is_empty() && emoji.is_empty() { "your status is cleared" } else { "your status is set" };
        self.ask_and("set_status", json!({"emoji": emoji, "text": words, "at": until}), said);
    }

    pub(crate) fn set_keywords(&mut self, words: &str) {
        let said = if words.is_empty() { "no words of yours count as a mention" } else { "those count as a mention now" };
        self.ask_and("set_keywords", json!({"text": words}), said);
    }

    /// The workspace after this one, round and round.
    pub fn next_team(&mut self) {
        let at = self.teams.iter().position(|(id, _)| *id == self.team_id).unwrap_or(0);
        match self.teams.get((at + 1) % self.teams.len().max(1)).filter(|(id, _)| *id != self.team_id) {
            Some((id, _)) => self.run(Do::Team(id.clone())),
            None => self.status = "there is no other workspace. ctrl p, Workspaces signs in to one".into(),
        }
    }

    /// What is half written in this workspace, wherever that is.
    fn drafts_card(&mut self) {
        self.keep_drafts();
        let mut items: Vec<(String, Item)> = self
            .drafts
            .iter()
            .filter_map(|(key, text)| {
                let (channel, root) = key.split_once(':').map_or((key.as_str(), None), |(channel, root)| (channel, Some(root)));
                // a draft whose channel has left the sidebar is still a draft, and the list of
                // what is half written is the one place it must not go missing from
                let place = self.row_of(channel).map_or_else(|| channel.to_owned(), |at| self.rows[at].title());
                let line = item("\u{270e}", place.clone(), Do::Draft(key.clone())).about(text.split_whitespace().collect::<Vec<_>>().join(" "));
                let line = if root.is_some() { line.note("in a thread") } else { line };
                Some((place, line.drop(Do::Without(Do::DropDraft(key.clone()).into()))))
            })
            .collect();
        items.sort_by(|a, b| a.0.cmp(&b.0));
        self.list("Drafts", items.into_iter().map(|(_, item)| item).collect());
        if let Some(open) = &mut self.overlay {
            open.card.none = "nothing half written".into();
        }
    }

    pub(crate) fn upload(&mut self, paths: &[String]) -> Result<(), String> {
        for path in paths {
            if !std::path::Path::new(path).is_file() {
                return Err(format!("there is no file {path}"));
            }
        }
        let Some(channel) = self.open_id().map(str::to_owned) else { return Err("no channel is open".into()) };
        let words = self.draft_mut().take();
        let args = json!({"channel_id": channel, "thread_ts": self.thread_root, "paths": paths, "text": self.outgoing(&words)});
        self.status = "uploading\u{2026}".into();
        self.ask_and("upload", args, "uploaded");
        self.overlay = None;
        Ok(())
    }

    /// Send what is being written at some other time.
    pub(crate) fn schedule(&mut self, at: i64) -> Result<(), String> {
        let words = self.writing().text().trim().to_owned();
        if words.is_empty() {
            return Err("write the message first, then say when".into());
        }
        let Some(channel) = self.open_id().map(str::to_owned) else { return Err("no channel is open".into()) };
        let args = json!({"channel_id": channel, "thread_ts": self.thread_root, "text": self.outgoing(&words), "at": at});
        self.ask_and("schedule", args, format!("it will be sent {}", when::soon(at)));
        self.draft_mut().take();
        Ok(())
    }

    fn remind_at(&mut self, at: &At, due: i64) {
        let args = json!({"channel_id": at.channel, "ts": at.ts, "at": due});
        self.ask_and("save", args, format!("saved, and due {}", when::soon(due)));
    }

    /// Put our reaction on a message, or take it off again.
    pub fn toggle_reaction(&mut self, at: &At, name: &str) {
        let Some(message) = self.message(at).filter(|message| message.sending == Sending::Done) else { return };
        let same = |had: &str| had == name || (emoji::glyph(had).is_some() && emoji::glyph(had) == emoji::glyph(name));
        let had = message.reactions.iter().find(|had| same(&had.name));
        let ours = had.is_some_and(|had| had.users.iter().any(|u| u == self.my_id()));
        // by the name it is already there under, or it would be there twice
        let name = had.map_or(name, |had| had.name.as_str()).to_owned();
        let me = self.my_id().to_string();
        self.change(at, |message| message.react(&name, &me, !ours));
        if !ours {
            self.used(&name);
        }
        let others = emoji::others(&name);
        let cmd = if ours { "unreact" } else { "react" };
        self.ask(cmd, json!({"channel_id": at.channel, "ts": at.ts, "emoji": name, "others": others}));
    }

    pub fn run(&mut self, does: Do) {
        match does {
            Do::Nothing => {}
            Do::Go(channel) => self.go(&channel),
            Do::Dm(users) => self.ask("open_dm", json!({"users": users})),
            Do::Jump { at, thread } => self.jump(&at.channel, &at.ts, thread.as_deref()),
            Do::React(at, name) => self.toggle_reaction(&at, &name),
            Do::Ask(cmd, args, said) => {
                if matches!(cmd, "save_file" | "upload") {
                    self.status = said;
                    self.ask(cmd, args);
                } else {
                    self.ask_and(cmd, args, said);
                }
            }
            Do::Sure(question, does) => self.ask_first(question, *does, true),
            Do::Confirm(question, does) => self.ask_first(question, *does, false),
            Do::Without(does) => {
                if let Some(open) = &mut self.overlay {
                    let at = open.card.items.iter().position(|item| {
                        [&item.does, &item.drop].into_iter().any(|had| matches!(had, Do::Without(inner) if *inner == does))
                    });
                    if let Some(at) = at {
                        open.card.items.remove(at);
                        open.selected = open.selected.min(open.card.items.len().saturating_sub(1));
                    }
                }
                if *does == Do::Nothing {
                    self.overlay = None;
                }
                self.run(*does);
            }
            Do::Show(show) => self.show_card(show),
            Do::Write(then) => self.write_card(then),
            Do::Open(url) => self.follow_link(&url),
            Do::Copy(text, said) => self.copy(text, said),
            Do::CopyLink(at) => self.ask("permalink", json!({"channel_id": at.channel, "ts": at.ts})),
            Do::Reply(at) => {
                let root = self.message(&at).and_then(|message| message.thread_ts.clone()).unwrap_or(at.ts);
                self.open_root(&root);
            }
            Do::Edit(at) => self.edit(&at),
            Do::Pin(at) => {
                let on = !self.message(&at).is_some_and(|message| message.pinned);
                self.change(&at, |message| message.pinned = on);
                let said = if on { "pinned to the channel" } else { "unpinned" };
                self.ask_and(if on { "pin" } else { "unpin" }, json!({"channel_id": at.channel, "ts": at.ts}), said);
            }
            Do::MarkUnread(at) => {
                self.due.retain(|(_, due)| !matches!(due, Due::Read));
                self.ask_and("mark_unread", json!({"channel_id": at.channel, "ts": at.ts}), "unread from here");
            }
            Do::Again(at) => {
                if let Some(message) = self.message(&at).cloned() {
                    self.change(&at, |message| message.sending = Sending::Going);
                    self.post(&message);
                }
            }
            Do::Forget(at) => self.mark_deleted(&at),
            Do::ReadAll => {
                // The newest message of each channel when the store holds one, and this
                // machine's clock only where it does not. A clock ahead of Slack's sets a read
                // position in the future, and every message in that channel is then older than
                // it until the next one arrives - so the channel cannot show unread until
                // Slack's own read event puts the position back. audits 35.3.
                let clock = format!("{}.000000", chrono::Utc::now().timestamp());
                for row in 0..self.rows.len() {
                    if self.rows[row].unread > 0 || self.rows[row].mention > 0 {
                        let id = self.rows[row].id.clone();
                        let newest = self
                            .store
                            .channel(&id)
                            .and_then(|window| {
                                window
                                    .rows()
                                    .iter()
                                    .map(|m| m.ts.clone())
                                    .max_by(|a, b| {
                                        a.parse::<f64>()
                                            .unwrap_or(0.0)
                                            .total_cmp(&b.parse::<f64>().unwrap_or(0.0))
                                    })
                            })
                            .unwrap_or_else(|| clock.clone());
                        self.mark_row(row, &newest);
                    }
                }
                self.new_from = None;
                self.status = "everything is read".into();
            }
            Do::Team(team) => {
                self.forget();
                self.last_open = self.last_in.get(&team).cloned();
                self.team_id.clone_from(&team);
                self.moving = self.live;
                if let Some((_, name)) = self.teams.iter().find(|(id, _)| *id == team) {
                    self.team.clone_from(name);
                }
                self.ask("connect", json!({"team_id": team}));
            }
            Do::Draft(key) => match key.split_once(':') {
                Some((channel, root)) => {
                    if self.open_id() != Some(channel) {
                        self.go(channel);
                    }
                    self.open_root(root);
                }
                None => {
                    if self.open_id() == Some(&key) { self.close_thread() } else { self.go(&key) }
                    self.composer_focus = true;
                }
            },
            Do::DropDraft(key) => {
                self.drafts.remove(&key);
                let here = self.open_id().map(str::to_owned).unwrap_or_default();
                if key == here {
                    self.draft.take();
                } else if self.thread_root.as_ref().is_some_and(|root| key == format!("{here}:{root}")) {
                    self.reply_draft.take();
                }
            }
            Do::SignIn => {
                self.sign_in = Some(SignIn { open: true, said: Vec::new() });
                self.ask("login", json!({}));
            }
            Do::Pictures => {
                self.show_pictures = !self.show_pictures;
                self.status = format!("pictures are {}", if self.show_pictures { "on" } else { "off" });
            }
            Do::Scenery => self.toggle_scenery(),
            Do::Themes => self.open_overlay(OverlayKind::Themes),
            Do::Help => self.open_overlay(OverlayKind::Help),
            Do::Restart => self.effects.push(Effect::Restart),
            Do::Quit => self.quit = true,
        }
    }

    /// Two lines, and the cursor on the one that does nothing. `danger` tints the yes, and it
    /// is for the questions whose answer cannot be taken back.
    fn ask_first(&mut self, question: String, does: Do, danger: bool) {
        let mut yes = item("\u{2713}", "Yes", does);
        if danger {
            yes = yes.tint(Token::Danger);
        }
        self.list(question, vec![yes, item("\u{2715}", "No, leave it", Do::Without(Do::Nothing.into()))]);
        if let Some(open) = &mut self.overlay {
            open.selected = 1;
        }
    }

    /// Open a link: one to a message here goes to it, and the rest is for a browser.
    fn follow_link(&mut self, url: &str) {
        if let Some((_, rest)) = url.split_once(".slack.com/archives/") {
            let (path, query) = rest.split_once('?').unwrap_or((rest, ""));
            let mut parts = path.split('/');
            let (channel, stamp) = (parts.next().unwrap_or(""), parts.next().unwrap_or(""));
            let digits = stamp.strip_prefix('p').filter(|d| d.len() > 6 && d.bytes().all(|b| b.is_ascii_digit()));
            if self.row_of(channel).is_some() {
                match digits {
                    Some(digits) => {
                        let (seconds, micros) = digits.split_at(digits.len() - 6);
                        let thread = query.split('&').find_map(|pair| pair.strip_prefix("thread_ts=")).map(str::to_owned);
                        self.jump(channel, &format!("{seconds}.{micros}"), thread.as_deref());
                    }
                    None => self.go(channel),
                }
                return;
            }
        }
        if web(url) || url.starts_with("mailto:") {
            self.effects.push(Effect::Open(url.to_owned()));
            self.status = format!("opening {url}");
        } else {
            self.status = format!("not a link that is opened from here: {url}");
        }
    }

    fn slack_url(&self, channel: &str) -> String {
        format!("https://app.slack.com/client/{}/{channel}", self.team_id)
    }

    fn write_card(&mut self, then: Then) {
        let row = |channel: &str| self.row_of(channel).map(|at| self.rows[at].clone());
        let (title, hint, now) = match &then {
            Then::Topic(channel) => ("Topic", "what the channel is for today", row(channel).map(|row| self.editable(&row.topic))),
            Then::Purpose(channel) => ("Description", "what the channel is for", row(channel).map(|row| self.editable(&row.purpose))),
            Then::Rename(channel) => ("Rename the channel", "a-new-name", row(channel).map(|row| row.name)),
            Then::Create { private: false } => ("New channel", "its-name", None),
            Then::Create { private: true } => ("New private channel", "its-name", None),
            Then::Section(_) => ("New section", "its name", None),
            Then::Bookmark(_) => ("Bookmark", "https://\u{2026} what to call it", None),
            Then::Upload => ("Upload a file", "its path. what you have written goes with it", None),
            Then::Schedule => ("Send later", "in 2h, at 17:00, tomorrow 9am, monday 10:30", None),
            Then::Remind => ("Remind me", "water the plants tomorrow at 9", None),
            Then::RemindAt(_) => ("Remind me about this", "in 2h, at 17:00, tomorrow 9am", None),
            Then::Status => ("Status", ":palm_tree: away for a while in 3h", None),
            Then::Date => ("Go back to a day", "yesterday, monday, 3 weeks ago, 2026-12-01", None),
            Then::Keywords => ("Words that count as a mention", "ferry, release notes", Some(self.keywords().join(", "))),
            Then::Profile("title") => ("What you do", "your title", self.people.get(self.my_id()).map(|me| me.title.clone())),
            Then::Profile(_) => ("What you are called", "your display name", self.people.get(self.my_id()).map(|me| me.shown().to_string())),
        };
        self.prompt(title, hint, &now.unwrap_or_default(), then);
    }

    pub fn show_card(&mut self, show: Show) {
        match show {
            Show::Everything => self.everything(),
            Show::Channel(channel) => self.channel_card(&channel),
            Show::Message(at) => self.message_card(&at),
            Show::Emoji(at) => {
                self.want("emoji");
                let source = Source::Emoji(at);
                let card = Card { title: "Add a reaction".into(), hint: "find an emoji".into(), source, none: "no emoji by that name".into(), ..Card::default() };
                self.card(OverlayKind::List, card);
            }
            Show::Who(at) => {
                let Some(message) = self.message(&at) else { return };
                let mut items = Vec::new();
                for reaction in &message.reactions {
                    let glyph = self.glyph(&reaction.name).unwrap_or("\u{25a2}");
                    for who in &reaction.users {
                        items.push(item(glyph, self.name_of(who), Do::Show(Show::Person(who.clone()))).note(format!(":{}:", reaction.name)));
                    }
                    let more = (reaction.count as usize).saturating_sub(reaction.users.len());
                    if more > 0 {
                        items.push(item(glyph, format!("and {more} more"), Do::Nothing).note(format!(":{}:", reaction.name)));
                    }
                }
                self.list("Who reacted", items);
            }
            Show::Forward(at) => {
                let mut places: Vec<_> = self.rows.iter().filter(|row| row.member).collect();
                places.sort_by_key(|row| (row.is_channel(), row.name.clone()));
                let items = places
                    .into_iter()
                    .map(|row| {
                        let args = json!({"channel_id": at.channel, "ts": at.ts, "to": row.id});
                        item(if row.is_channel() { "#" } else { "@" }, row.name.clone(), Do::Ask("forward", args, format!("forwarded to {}", row.title())))
                    })
                    .collect();
                self.list("Forward to", items);
            }
            Show::Remind(at) => {
                let now = chrono::Local::now();
                let mut items: Vec<Item> = ["in 20 minutes", "in 1 hour", "in 3 hours", "tomorrow at 9", "monday at 9"]
                    .into_iter()
                    .filter_map(|words| Some((words, when::parse(words, now)?)))
                    .map(|(words, due)| {
                        let args = json!({"channel_id": at.channel, "ts": at.ts, "at": due});
                        item("\u{25d4}", words, Do::Ask("save", args, format!("saved, and due {}", when::soon(due))))
                    })
                    .collect();
                items.push(item("\u{2026}", "Another time\u{2026}", Do::Write(Then::RemindAt(at))));
                self.list("Remind me about this", items);
            }
            Show::Links(at) => self.links_card(&at),
            Show::Person(user) => {
                let title = self.name_of(&user).to_owned();
                self.asked(title, "nobody by that name", "person", json!({"user_id": user}));
                let items = self.person_items(&user);
                if let Some(open) = &mut self.overlay {
                    open.card.items = items;
                }
            }
            Show::Members(channel) => self.asked("Members", "nobody", "directory", json!({"kind": "members", "channel_id": channel})),
            Show::Invite(channel) => {
                let args = json!({"kind": "users", "invite": channel});
                self.searched("Add somebody", "a name", "nobody by that name", "directory", args, true);
            }
            Show::Sections(channel) => {
                let from = |section: &Section| self.row_of(&channel).is_some_and(|row| section.rows.contains(&row));
                let was = self.sections.iter().find(|section| from(section) && section.kind == "standard").map_or("", |section| section.id.as_str());
                let mut items: Vec<Item> = self
                    .sections
                    .iter()
                    .filter(|section| section.kind == "standard" && !section.id.is_empty())
                    .map(|section| {
                        let args = json!({"channel_id": channel, "to": section.id, "id": was});
                        let drop = Do::Ask("delete_section", json!({"id": section.id}), format!("{} is gone", section.name));
                        item("\u{25be}", section.name.clone(), Do::Ask("move", args, "moved".into())).drop(Do::Without(drop.into()))
                    })
                    .collect();
                if !was.is_empty() {
                    items.push(item("\u{2715}", "Out of its section", Do::Ask("move", json!({"channel_id": channel, "id": was}), "moved".into())));
                }
                items.push(item("+", "A new section\u{2026}", Do::Write(Then::Section(channel))));
                self.list("Move to", items);
            }
            Show::Pins(channel) => self.asked("Pinned", "nothing is pinned here", "pins", json!({"channel_id": channel})),
            Show::Bookmarks(channel) => self.asked("Bookmarks", "no bookmarks", "bookmarks", json!({"channel_id": channel})),
            Show::Files(Some(channel)) => self.asked("Files here", "no files", "files", json!({"channel_id": channel})),
            Show::FilesOf(user) => self.asked("Their files", "no files", "files", json!({"user_id": user})),
            Show::Files(None) => self.asked("Files", "no files", "files", json!({})),
            Show::Threads => {
                self.threads_unread = false;
                self.asked("Threads", "threads you are in are listed here", "threads", json!({}));
            }
            Show::Activity => self.asked("Mentions & reactions", "nothing yet", "activity", json!({})),
            Show::Later => self.asked("Later", "nothing saved. s on a message saves it", "saved", json!({})),
            Show::Scheduled => self.asked("Scheduled", "nothing is waiting to be sent", "scheduled", json!({})),
            Show::Reminders => self.asked("Reminders", "no reminders", "reminders", json!({})),
            Show::Search => {
                let hint = "words, from:@name, in:#channel, before:2026-01-01";
                self.searched("Search messages", hint, "nothing found", "search", json!({"kind": "messages"}), false);
            }
            Show::SearchIn(channel) => {
                let Some(row) = self.row_of(&channel).map(|at| self.rows[at].clone()) else { return };
                let who = self.people.get(row.user.as_str()).map(|person| person.handle.clone());
                let place = who.filter(|who| !who.is_empty()).map_or_else(|| format!("in:#{} ", row.name), |who| format!("in:@{who} "));
                self.show_card(Show::Search);
                self.edit_query(|query| query.push_str(&place));
            }
            Show::Drafts => {
                // the account's own drafts are asked for when the card opens: the card draws the
                // local ones, and whoever draws the cloud ones beside them has the list by then
                self.ask_cloud_drafts();
                self.drafts_card();
            }
            Show::Notify(channel) => {
                let Some(row) = self.row_of(&channel).map(|at| self.rows[at].clone()) else { return };
                // The level is not known: notify_settings was the manager's command and is on the
                // port list (docs/manager-deletion.md), so nothing is marked current rather than
                // "default" being claimed for a channel nobody asked about.
                let now = "";
                let items = [
                    ("everything", "Every message"), ("mentions", "Only what is meant for you"),
                    ("nothing", "Nothing"), ("default", "What goes for every other channel"),
                ]
                .into_iter()
                .map(|(name, words)| {
                    let does = Do::Ask("notify", json!({"channel_id": channel, "name": name}), format!("{}: {}", row.title(), words.to_lowercase()));
                    item(if name == now { "\u{25cf}" } else { "\u{25cb}" }, words, does)
                })
                .collect();
                self.list("What makes a noise here", items);
            }
            Show::SearchFiles => self.searched("Search files", "a name or what is in it", "nothing found", "search", json!({"kind": "files"}), false),
            Show::Channels => self.searched("Channels", "find a channel", "no channel by that name", "directory", json!({"kind": "channels"}), true),
            Show::People => self.searched("People", "find somebody", "nobody by that name", "directory", json!({"kind": "users"}), true),
            Show::Teams => {
                let mut items: Vec<Item> = self
                    .teams
                    .iter()
                    .map(|(id, name)| {
                        let here = *id == self.team_id;
                        let out = Do::Sure("Sign out of it here?".into(), Do::Ask("logout", json!({"team_id": id}), format!("signed out of {name}")).into());
                        let does = if here { Do::Nothing } else { Do::Team(id.clone()) };
                        let there = self.elsewhere.get(id).copied().unwrap_or_default();
                        let note = match there {
                            _ if here => "open".to_owned(),
                            _ if there.expired => "signed out by slack".to_owned(),
                            _ if there.mention > 0 => format!("{} for you", there.mention),
                            _ if there.unread => "something new".to_owned(),
                            _ => String::new(),
                        };
                        item(if here { "\u{25cf}" } else { "\u{25cb}" }, name.clone(), does).note(note).drop(out)
                    })
                    .collect();
                items.push(item("+", "Sign in to another\u{2026}", Do::SignIn));
                self.list("Workspaces", items);
            }
            Show::Status => self.status_card(),
            Show::Snooze => {
                let mut items: Vec<Item> = [("20 minutes", 20), ("1 hour", 60), ("2 hours", 120), ("4 hours", 240), ("a day", 1440)]
                    .into_iter()
                    .map(|(words, minutes)| item("\u{25a0}", format!("For {words}"), Do::Ask("snooze", json!({"minutes": minutes}), format!("quiet for {words}"))))
                    .collect();
                if self.snooze > chrono::Utc::now().timestamp() {
                    items.insert(0, item("\u{25cf}", "Turn notifications back on", Do::Ask("snooze", json!({"minutes": 0}), "notifications are back on".into())));
                }
                self.list("Pause notifications", items);
            }
        }
    }

    fn status_card(&mut self) {
        let now = chrono::Local::now();
        let usual = [
            ("spiral_calendar_pad", "In a meeting", "in 1 hour"),
            ("bus", "Commuting", "in 30 minutes"),
            ("face_with_thermometer", "Out sick", "at 23:59"),
            ("palm_tree", "On holiday", ""),
            ("house_with_garden", "Working remotely", "at 23:59"),
        ];
        let mut items = vec![item("\u{2026}", "Something else\u{2026}", Do::Write(Then::Status))];
        if self.people.get(self.my_id()).is_some_and(|me| !me.status.is_empty() || me.emoji.is_some()) {
            items.push(item("\u{2715}", "Clear it", Do::Ask("set_status", json!({"emoji": "", "text": "", "at": 0}), "your status is cleared".into())));
        }
        for (name, words, until) in usual {
            let at = when::parse(until, now).unwrap_or(0);
            let args = json!({"emoji": name, "text": words, "at": at});
            items.push(item(emoji::glyph(name).unwrap_or(""), words, Do::Ask("set_status", args, "your status is set".into())).note(if at > 0 { when::soon(at) } else { String::new() }));
        }
        self.list("Status", items);
    }

    fn everything(&mut self) {
        let away = self.presence == Presence::Away;
        let mut items = vec![
            item("\u{2315}", "Search messages", Do::Show(Show::Search)).note("ctrl f"),
            item("\u{2315}", "Search files", Do::Show(Show::SearchFiles)),
            item("\u{21b3}", "Threads", Do::Show(Show::Threads)),
            item("@", "Mentions & reactions", Do::Show(Show::Activity)),
            item("\u{25c7}", "Later", Do::Show(Show::Later)).note("saved messages"),
            item("\u{270e}", "Drafts", Do::Show(Show::Drafts)),
            item("\u{25d4}", "Scheduled messages", Do::Show(Show::Scheduled)),
            item("\u{25d4}", "Reminders", Do::Show(Show::Reminders)),
            item("+", "Remind me\u{2026}", Do::Write(Then::Remind)),
            item("#", "Browse channels", Do::Show(Show::Channels)),
            item("@", "People", Do::Show(Show::People)),
            item("\u{25a4}", "Files", Do::Show(Show::Files(None))),
            item("+", "New channel\u{2026}", Do::Write(Then::Create { private: false })),
            item("+", "New private channel\u{2026}", Do::Write(Then::Create { private: true })),
        ];
        if self.open_channel.is_some() {
            items.push(item("\u{2191}", "Upload a file\u{2026}", Do::Write(Then::Upload)).note("ctrl o"));
            items.push(item("\u{25d4}", "Send this later\u{2026}", Do::Write(Then::Schedule)));
            items.push(item("\u{25d4}", "Go back to a day\u{2026}", Do::Write(Then::Date)));
        }
        items.extend([
            item("\u{263a}", "Set a status", Do::Show(Show::Status)),
            item(
                if away { "\u{25cf}" } else { "\u{25cb}" },
                if away { "Set yourself active" } else { "Set yourself away" },
                Do::Ask("set_presence", json!({"state": if away { "auto" } else { "away" }}), if away { "you are active" } else { "you are away" }.into()),
            ),
            item("\u{25a0}", "Pause notifications", Do::Show(Show::Snooze)),
            item("@", "Words that count as a mention\u{2026}", Do::Write(Then::Keywords)).note(self.keywords().join(", ")),
            item("@", "Your profile", Do::Show(Show::Person(self.my_id().to_string()))),
            item("\u{2713}", "Mark everything read", Do::ReadAll),
            item("\u{25a3}", "Workspaces", Do::Show(Show::Teams)).note("f6"),
            item("\u{25d0}", "Theme", Do::Themes).note("ctrl t"),
            item("\u{25d1}", if self.theme.scenery { "Turn the scenery off" } else { "Turn the scenery on" }, Do::Scenery).note("f3"),
            item("\u{25a6}", if self.show_pictures { "Hide pictures" } else { "Show pictures" }, Do::Pictures),
            item("?", "Keys", Do::Help).note("f1"),
            item("\u{21bb}", "Start the connection again", Do::Restart),
            item("\u{2715}", "Quit", Do::Quit).note("ctrl q"),
        ]);
        self.list(self.team.clone(), items);
    }

    fn channel_card(&mut self, channel: &str) {
        let Some(row) = self.row_of(channel).map(|at| self.rows[at].clone()) else { return };
        let id = || channel.to_owned();
        let here = json!({"channel_id": channel});
        let mut items = Vec::new();
        if !row.member {
            items.push(item("+", "Join it", Do::Ask("join", here.clone(), format!("you are in {}", row.title()))));
        }
        if !row.user.is_empty() {
            items.push(item("@", "Their profile", Do::Show(Show::Person(row.user.clone()))));
        }
        if row.is_channel() {
            items.push(item("\u{2263}", "Topic\u{2026}", Do::Write(Then::Topic(id()))).about(markup::plain(self, &row.topic)));
            items.push(item("\u{2263}", "Description\u{2026}", Do::Write(Then::Purpose(id()))).about(markup::plain(self, &row.purpose)));
        }
        if row.kind != RowKind::Dm {
            let count = if row.member_count == 0 { String::new() } else { row.member_count.to_string() };
            items.push(item("@", "Members", Do::Show(Show::Members(id()))).note(count));
        }
        if row.is_channel() {
            items.push(item("+", "Add somebody\u{2026}", Do::Show(Show::Invite(id()))));
        }
        let starred = self.row_of(channel).is_some_and(|at| self.sections.iter().any(|s| s.kind == "stars" && s.rows.contains(&at)));
        if row.kind != RowKind::GroupDm {
            items.push(item("\u{2315}", "Search in it", Do::Show(Show::SearchIn(id()))));
        }
        let with = |key: &str, on: bool| json!({"channel_id": channel, key: on});
        items.extend([
            item("\u{25c6}", "Pinned messages", Do::Show(Show::Pins(id()))),
            item("\u{25c7}", "Bookmarks", Do::Show(Show::Bookmarks(id()))),
            item("\u{25a4}", "Files", Do::Show(Show::Files(Some(id())))),
            item("\u{2605}", if starred { "Take the star off" } else { "Star it" }, Do::Ask("star", with("on", !starred), if starred { "no longer starred" } else { "starred" }.into())),
            item("\u{25a0}", if row.muted { "Unmute it" } else { "Mute it" }, Do::Ask("mute", with("on", !row.muted), if row.muted { "unmuted" } else { "muted" }.into())),
            item("\u{25a0}", "What makes a noise here\u{2026}", Do::Show(Show::Notify(id()))),
            item("\u{25be}", "Move to a section\u{2026}", Do::Show(Show::Sections(id()))),
            item("\u{25a2}", "Copy its link", Do::Copy(self.slack_url(channel), "copied the link")),
            item("\u{2197}", "Open it in Slack", Do::Open(self.slack_url(channel))).note("huddles, canvases"),
        ]);
        if row.is_channel() {
            let sure = |question: &str, cmd, said: &str| Do::Sure(question.into(), Do::Ask(cmd, here.clone(), said.into()).into());
            items.push(item("\u{2263}", "Rename it\u{2026}", Do::Write(Then::Rename(id()))));
            if row.member {
                items.push(item("\u{2715}", "Leave it", sure("Leave the channel?", "leave", "you have left")).tint(Token::Danger));
            }
            items.push(item("\u{2715}", "Archive it for everybody", sure("Archive it for everybody?", "archive", "archived")).tint(Token::Danger));
        } else {
            items.push(item("\u{2715}", "Close the conversation", Do::Ask("close_dm", here, "closed".into())));
        }
        self.list(row.title(), items);
    }

    fn message_card(&mut self, at: &At) {
        let Some(message) = self.message(at).cloned() else { return };
        let this = || at.clone();
        if message.sending != Sending::Done {
            let items = vec![item("\u{21bb}", "Send it again", Do::Again(this())), item("\u{2715}", "Let it go", Do::Forget(this())).tint(Token::Danger)];
            return self.list("This was not sent", items);
        }
        let here = json!({"channel_id": at.channel, "ts": at.ts});
        let ours = message.user_id.as_deref() == Some(self.my_id());
        let mut items = vec![
            item("\u{263a}", "Add a reaction", Do::Show(Show::Emoji(this()))).note("r"),
            item("\u{21b3}", "Reply in the thread", Do::Reply(this())).note("t"),
            item("\u{2192}", "Forward it\u{2026}", Do::Show(Show::Forward(this()))).note("f"),
            item("\u{25c7}", "Save it for later", Do::Ask("save", here.clone(), "saved. it is under Later".into())).note("s"),
            item("\u{25d4}", "Remind me about it\u{2026}", Do::Show(Show::Remind(this()))).note("R"),
            item("\u{25cf}", "Mark unread from here", Do::MarkUnread(this())).note("u"),
            item("\u{25c6}", if message.pinned { "Unpin it" } else { "Pin it" }, Do::Pin(this())).note("p"),
            item("\u{25a2}", "Copy the text", Do::Copy(markup::whole(self, &message.text), "copied the text")).note("y"),
            item("\u{25a2}", "Copy its link", Do::CopyLink(this())).note("l"),
        ];
        if !message.reactions.is_empty() {
            items.push(item("@", "Who reacted", Do::Show(Show::Who(this()))).note("w"));
        }
        if !self.links(&message).is_empty() {
            items.push(item("\u{2197}", "Links and files", Do::Show(Show::Links(this()))).note("o"));
        }
        if let Some(root) = message.thread_ts.clone().or((message.reply_count > 0).then(|| message.ts.clone())) {
            let on = self.thread_root.as_ref() == Some(&root) && self.thread_following;
            let args = json!({"channel_id": at.channel, "root_ts": root, "on": !on});
            items.push(item("\u{25d4}", if on { "Stop following the thread" } else { "Follow the thread" }, Do::Ask("subscribe_thread", args, if on { "not following it" } else { "following it" }.into())));
        }
        if let Some(user) = &message.user_id {
            items.push(item("@", format!("About {}", self.name_of(user)), Do::Show(Show::Person(user.clone()))));
        }
        if ours {
            items.push(item("\u{270e}", "Edit it", Do::Edit(this())).note("e"));
        }
        items.push(item("\u{2715}", "Delete it", self.delete(at)).note("d").tint(Token::Danger));
        self.list("This message", items);
    }

    pub(crate) fn delete(&self, at: &At) -> Do {
        let gone = Do::Ask("delete", json!({"channel_id": at.channel, "ts": at.ts}), "deleted".into());
        Do::Sure("Delete this message for everybody?".into(), gone.into())
    }

    /// Everything a message points to: what it is, and what opening it does.
    fn links(&self, message: &Message) -> Vec<Item> {
        let mut out: Vec<Item> = message
            .files
            .iter()
            .map(|file| {
                let save = Do::Ask("save_file", json!({"file_id": file.id}), "saving\u{2026}".into());
                item("\u{25a4}", file.name.clone(), save).note(format!("save, {}", text::size(file.size)))
            })
            .collect();
        for (url, label) in markup::links(&message.text) {
            out.push(item("\u{2197}", label, Do::Open(url.clone())).about(url));
        }
        out
    }

    /// Open what a message points to, or ask which when it is more than one thing.
    pub fn links_card(&mut self, at: &At) {
        let Some(message) = self.message(at).cloned() else { return };
        let mut links = self.links(&message);
        match links.len() {
            0 => self.status = "there is no link or file in it".into(),
            1 => self.run(links.remove(0).does),
            _ => self.list("Links and files", links),
        }
    }

    fn person_items(&self, user: &str) -> Vec<Item> {
        let Some(person) = self.people.get(user) else { return Vec::new() };
        let fact = |name: &str, what: &str| item("", what, Do::Copy(what.to_owned(), "copied")).note(name);
        let mut items = Vec::new();
        let (sign, tint) = presence_sign(person.presence);
        let word = match person.presence {
            Presence::Active => "active",
            Presence::Dnd => "not to be disturbed",
            _ => "away",
        };
        items.push(item(sign, word, Do::Nothing).tint(tint));
        if !person.status.is_empty() || person.emoji.is_some() {
            items.push(item(self.glyph(person.emoji.as_deref().unwrap_or_default()).unwrap_or("\u{263a}"), person.status.clone(), Do::Nothing).note("status"));
        }
        for (name, what) in [
            ("name", &person.real_name),
            ("handle", &format!("@{}", person.handle)),
            ("title", &person.title),
            ("pronouns", &person.pronouns),
            ("email", &person.email),
            ("phone", &person.phone),
        ] {
            if !what.is_empty() {
                items.push(fact(name, what));
            }
        }
        if !person.timezone.is_empty() {
            let there = chrono::Utc::now() + chrono::Duration::seconds(i64::from(person.tz_offset));
            items.push(fact("their time", &format!("{}, {}", there.format("%H:%M"), person.timezone)));
        }
        if user == self.my_id() {
            items.extend([
                item("\u{263a}", "Set a status", Do::Show(Show::Status)),
                item("\u{270e}", "Change your name\u{2026}", Do::Write(Then::Profile("display_name"))),
                item("\u{270e}", "Change your title\u{2026}", Do::Write(Then::Profile("title"))),
            ]);
        } else {
            items.push(item("\u{2192}", "Message them", Do::Dm(vec![user.to_owned()])));
            items.push(item("\u{25a4}", "Their files", Do::Show(Show::FilesOf(user.to_owned()))));
            if let Some(row) = self.open_row().filter(|row| row.is_channel()) {
                let args = json!({"channel_id": row.id, "user_id": user});
                let gone = Do::Ask("kick", args, format!("{} is out of {}", person.shown(), row.title()));
                items.push(item("\u{2715}", format!("Remove from {}", row.title()), Do::Sure("Remove them from the channel?".into(), gone.into())).tint(Token::Danger));
            }
        }
        items
    }

    /// Start changing a message of ours.
    pub fn edit(&mut self, at: &At) {
        let Some(message) = self.message(at).cloned() else { return };
        if message.user_id.as_deref() != Some(self.my_id()) || message.sending != Sending::Done {
            self.status = "only what you wrote yourself can be changed".into();
            return;
        }
        // a reply is changed where replies are written, and the rest where they are
        let in_thread = self.thread_messages.iter().any(|had| had.ts == at.ts);
        if !in_thread && self.thread_root.is_some() {
            self.close_thread();
        }
        self.keep_drafts();
        let words = self.editable(&message.text);
        *self.draft_mut() = Draft::from(words.as_str());
        self.editing = Some(at.ts.clone());
        self.composer_focus = true;
    }

    /// Put things back as they were before a message was being changed.
    pub fn stop_editing(&mut self) {
        if self.editing.take().is_none() {
            return;
        }
        let key = match (&self.thread_root, self.open_id()) {
            (Some(root), Some(channel)) => format!("{channel}:{root}"),
            (None, Some(channel)) => channel.to_owned(),
            _ => String::new(),
        };
        let was = self.drafts.get(&key).map_or("", String::as_str).to_owned();
        *self.draft_mut() = Draft::from(was.as_str());
        self.complete = None;
    }
}

pub(crate) const DAY: &str = "say which day: yesterday, monday, 3 weeks ago, 2026-12-01";
const WHEN: &str = "say when: in 2h, at 17:00, tomorrow 9am, monday 10:30";

pub(crate) fn web(url: &str) -> bool {
    (url.starts_with("https://") || url.starts_with("http://")) && !url.contains(char::is_whitespace)
}

pub(crate) fn channel_name(name: &str) -> String {
    name.trim_start_matches('#').to_lowercase().replace(' ', "-")
}

/// Words that end in a time: what, and when.
pub(crate) fn about_when(words: &str, now: chrono::DateTime<chrono::Local>) -> Option<(String, i64)> {
    let starts = std::iter::once(0).chain(words.match_indices(' ').map(|(at, _)| at + 1));
    for at in starts {
        if let Some(time) = when::parse(&words[at..], now) {
            let what = words[..at].trim().trim_end_matches(',').to_owned();
            return Some((what, time)).filter(|(what, _)| !what.is_empty());
        }
    }
    None
}
