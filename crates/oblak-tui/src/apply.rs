//! Turning protocol lines into UI state.
//!
//! This is the only place that reads a wire payload. Everything here is
//! defensive: a reply with a missing field leaves the UI as it was rather than
//! panicking, because the sidecar is a separate process with its own bugs.

use crate::app::{App, Ask, At, Due, Effect, Elsewhere, Person, Picture, Presence, Row, RowKind, Section, SignIn, Stop};
use base64::Engine;
use oblak_protocol::{Event, Line, Reply, SessionState, WireError};
use oblak_store::{DEFAULT_CAP, HARD_CAP, Message, Sending};
use serde::Deserialize;
use serde_json::{Value, json};
use std::time::{Duration, Instant};

/// How long somebody is believed to be writing.
const TYPING: Duration = Duration::from_secs(6);
/// How long a message has to have been in sight to have been read.
const READ: Duration = Duration::from_millis(700);
/// How many times something is asked again when Slack says to slow down.
const TRIES: u8 = 4;
/// How long a screen may go unanswered before the person is told. A reply that never comes
/// leaves whatever it was holding held for the rest of the session, so it is given up on
/// rather than waited on.
const PATIENCE: Duration = Duration::from_secs(20);
/// A send is given longer. A slow send is Slack thinking, and a message given up on while it
/// was in fact on its way would come back as a draft and then again as its own echo.
const PATIENCE_SEND: Duration = Duration::from_secs(90);
/// How many given-up asks are kept for an answer that may still come. An id that is never
/// answered costs a few dozen bytes until it is pushed out by newer ones.
const GAVE_UP_KEPT: usize = 32;

fn patience(cmd: &str) -> Duration {
    match cmd {
        "send" | "upload" => PATIENCE_SEND,
        _ => PATIENCE,
    }
}

/// What is said when nothing came back. Nobody asked for this one by name, so it is a sentence
/// rather than a code the person has to learn.
fn no_answer() -> WireError {
    WireError { code: "no_answer".into(), message: String::new(), retry_after: None, fatal: false }
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct WireChannel {
    id: String,
    name: String,
    kind: String,
    user_id: Option<String>,
    unread: u32,
    mention: u32,
    muted: bool,
    presence: String,
    topic: String,
    purpose: String,
    member_count: Option<u32>,
    is_member: Option<bool>,
    last_read: String,
    notify: String,
}

impl WireChannel {
    fn row(self) -> Row {
        Row {
            kind: match self.kind.as_str() {
                "private" => RowKind::Private,
                "dm" => RowKind::Dm,
                "group_dm" => RowKind::GroupDm,
                _ => RowKind::Channel,
            },
            id: self.id,
            name: self.name,
            unread: self.unread,
            mention: self.mention,
            muted: self.muted,
            presence: Presence::of(&self.presence),
            member: self.is_member.unwrap_or(true),
            topic: self.topic,
            purpose: self.purpose,
            member_count: self.member_count,
            user_id: self.user_id,
            last_read: self.last_read,
            notify: self.notify,
            latest: String::new(),
        }
    }
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct WireSection {
    id: String,
    kind: String,
    name: String,
    channel_ids: Vec<String>,
    collapsed: bool,
}

#[derive(Deserialize)]
struct SidebarPayload {
    #[serde(default)]
    sections: Vec<WireSection>,
    #[serde(default)]
    channels: Vec<WireChannel>,
    #[serde(default)]
    threads: Value,
    keywords: Option<Vec<String>>,
    groups: Option<Vec<String>>,
    notify: Option<String>,
}

#[derive(Deserialize)]
struct DraftsPayload {
    #[serde(default)]
    drafts: Vec<crate::cloud::CloudDraft>,
}

#[derive(Deserialize)]
struct HistoryPayload {
    channel_id: String,
    #[serde(default)]
    messages: Vec<Message>,
    #[serde(default)]
    has_more: bool,
    #[serde(default)]
    has_newer: bool,
}

#[derive(Deserialize)]
struct ThreadPayload {
    channel_id: String,
    root_ts: String,
    root: Option<Message>,
    #[serde(default)]
    replies: Vec<Message>,
    #[serde(default)]
    subscribed: bool,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct WireUser {
    id: String,
    name: String,
    display_name: String,
    real_name: String,
    title: String,
    pronouns: String,
    email: String,
    phone: String,
    tz: String,
    tz_offset: i32,
    presence: String,
    status_emoji: String,
    status_text: String,
    is_bot: bool,
    is_deleted: bool,
}

fn text<'a>(data: &'a Value, key: &str) -> &'a str {
    data.get(key).and_then(Value::as_str).unwrap_or_default()
}

fn list<T: serde::de::DeserializeOwned>(data: &Value, key: &str) -> Vec<T> {
    data.get(key).and_then(|v| serde_json::from_value(v.clone()).ok()).unwrap_or_default()
}

pub(crate) fn meet(app: &mut App, user: &Value) -> Option<String> {
    let user: WireUser = serde_json::from_value(user.clone()).ok().filter(|user: &WireUser| !user.id.is_empty())?;
    let had = app.people.get(&user.id).map(|had| had.presence).unwrap_or_default();
    let presence = if user.presence.is_empty() { had } else { Presence::of(&user.presence) };
    let shown = if user.display_name.is_empty() { user.name.clone() } else { user.display_name };
    for row in &mut app.rows {
        if row.user_id.as_ref() == Some(&user.id) {
            row.name.clone_from(&shown);
            row.presence = presence;
        }
    }
    let person = Person {
        handle: user.name,
        shown,
        real: user.real_name,
        title: user.title,
        pronouns: user.pronouns,
        email: user.email,
        phone: user.phone,
        emoji: user.status_emoji.trim_matches(':').to_owned(),
        status: user.status_text,
        presence,
        tz: user.tz,
        tz_offset: user.tz_offset,
        bot: user.is_bot,
        gone: user.is_deleted,
    };
    app.people.insert(user.id.clone(), person);
    Some(user.id)
}

/// Apply one line. Unknown events are ignored on purpose: a newer sidecar must
/// not break an older UI.
pub fn apply_line(app: &mut App, line: &Line) {
    match line {
        Line::Reply(Reply { id, ok: true, data, .. }) => {
            let nothing = Value::Null;
            let data = data.as_ref().unwrap_or(&nothing);
            // what was asked before a workspace was left is about that one
            // a reply for an ask that was given up on is still that ask's answer
            let given_up = app.take_given_up(*id);
            let guess = (!app.live).then(|| Ask { cmd: shape(data), ..Ask::default() });
            if let Some(ask) = app.pending.remove(id).or(given_up).or(guess) {
                answered(app, &ask, data);
            }
        }
        Line::Reply(Reply { id, error, .. }) => {
            if let Some(ask) = app.pending.remove(id) {
                let error = error.clone().unwrap_or_else(|| WireError {
                    code: "failed".into(),
                    message: String::new(),
                    retry_after: None,
                    fatal: false,
                });
                refused(app, ask, &error);
            }
        }
        Line::Event(Event { event, data, .. }) => {
            if app.moving {
                match event.as_str() {
                    "session" if text(data, "team_id") == app.team_id => app.moving = false,
                    "login" | "error" | "elsewhere" => {}
                    _ => return,
                }
            }
            heard(app, event, data);
        }
        Line::Cmd(_) => {}
    }
}

/// What a reply nobody asked for must be the answer to. A file of lines has no
/// questions in it.
fn shape(data: &Value) -> &'static str {
    let has = |key: &str| data.get(key).is_some();
    match () {
        () if has("sections") => "sidebar",
        () if has("messages") => "history",
        () if has("replies") => "thread",
        () => "",
    }
}

fn answered(app: &mut App, ask: &Ask, data: &Value) {
    // something came back, so whatever was being waited on is no longer being waited on
    app.hold_status = false;
    if !ask.said.is_empty() {
        app.status.clone_from(&ask.said);
    }
    match ask.cmd {
        "hello" => {
            let theirs = data.get("protocol").and_then(Value::as_u64).unwrap_or(0);
            if theirs != u64::from(oblak_protocol::PROTOCOL_VERSION) {
                app.status = format!("the sidecar speaks protocol {theirs} and this is {}. build them both again", oblak_protocol::PROTOCOL_VERSION);
            }
        }
        "session" | "login" | "logout" => sessions(app, ask.cmd, data),
        "connect" => {
            app.moving = false;
            app.ask("sidebar", json!({}));
        }
        "set_keywords" => app.keywords = list(data, "keywords"),
        "sidebar" => {
            if let Ok(payload) = serde_json::from_value::<SidebarPayload>(data.clone()) {
                sidebar(app, payload);
            }
        }
        "history" => {
            if let Ok(payload) = serde_json::from_value::<HistoryPayload>(data.clone()) {
                history(app, ask, payload);
            }
        }
        "drafts" => {
            if let Ok(payload) = serde_json::from_value::<DraftsPayload>(data.clone()) {
                app.cloud_drafts = payload.drafts;
            }
        }
        "thread" => {
            if let Ok(payload) = serde_json::from_value::<ThreadPayload>(data.clone()) {
                thread(app, payload);
            }
        }
        "send" | "forward" => {
            if let Some(message) = data.get("message").and_then(|m| serde_json::from_value::<Message>(m.clone()).ok()) {
                arrive(app, message, false);
            }
        }
        "channel_info" | "create" | "open_dm" | "join" | "rename" => {
            if let Some(channel) = data.get("channel") {
                let id = upsert(app, channel);
                if let Some(id) = id
                    && (ask.cmd != "channel_info" || ask.args.get("go").is_some())
                    && ask.cmd != "rename"
                {
                    app.go(&id);
                    if let Some(words) = ask.args.get("say").and_then(Value::as_str).filter(|words| !words.is_empty()) {
                        app.say(&id, None, words, false);
                    }
                    if let Some(ts) = ask.args.get("around").and_then(Value::as_str) {
                        app.jump(&id, ts, None);
                    }
                }
            }
        }
        "mark_unread" => {
            let channel = text(&ask.args, "channel_id").to_owned();
            if let Some(row) = app.row_of(&channel) {
                app.rows[row].unread = app.rows[row].unread.max(1);
                let last = text(data, "last_read");
                if !last.is_empty() {
                    app.rows[row].last_read = last.to_owned();
                }
            }
            if app.open_id() == Some(&channel) {
                app.new_from = Some(text(&ask.args, "ts").to_owned());
            }
        }
        "person" => {
            if let Some(user) = data.get("user") {
                meet(app, user);
            }
            app.fill_card(ask, data);
        }
        "directory" => {
            for user in data.get("users").and_then(Value::as_array).into_iter().flatten() {
                meet(app, user);
            }
            if ask.card == 0 {
                // a name that was looked up while it was being written
                for channel in data.get("channels").and_then(Value::as_array).into_iter().flatten() {
                    if app.row_of(text(channel, "id")).is_none() {
                        upsert(app, channel);
                    }
                }
                if app.complete.is_some() || app.overlay.is_none() {
                    app.recomplete();
                }
            }
            app.fill_card(ask, data);
        }
        "emoji" => {
            app.own_emoji = list(data, "names");
            app.emoji_alias = data
                .get("aliases")
                .and_then(|v| serde_json::from_value(v.clone()).ok())
                .unwrap_or_default();
            app.recomplete();
        }
        "usergroups" => {
            app.groups = data
                .get("usergroups")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .map(|group| (text(group, "id").to_owned(), text(group, "handle").to_owned()))
                .collect();
            app.recomplete();
        }
        "commands" => {
            app.commands = data
                .get("commands")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .map(|cmd| (text(cmd, "name").to_owned(), format!("{} {}", text(cmd, "usage"), text(cmd, "desc")).trim().to_owned()))
                .collect();
            app.recomplete();
        }
        "permalink" => app.copy(text(data, "url").to_owned(), "copied the link"),
        "slash" => {
            let said = text(data, "text");
            if !said.is_empty() {
                app.status = said.to_owned();
            }
        }
        "save_file" => app.status = format!("saved {}", text(data, "path")),
        "thumb" => {
            let size = |key: &str| data.get(key).and_then(Value::as_u64).unwrap_or(0) as u16;
            let picture = Picture {
                width: size("width"),
                height: size("height"),
                rgb: base64::engine::general_purpose::STANDARD.decode(text(data, "rgb")).unwrap_or_default(),
            };
            if picture.rgb.len() == usize::from(picture.width) * usize::from(picture.height) * 3 {
                app.keep_picture(text(&ask.args, "id").to_owned(), picture);
            }
        }
        "create_section" => {
            // it is made so that something can be put in it
            let (id, channel) = (text(data, "id"), text(&ask.args, "channel_id"));
            if !id.is_empty() && !channel.is_empty() {
                app.ask("move", json!({"channel_id": channel, "to": id}));
            }
            app.ask("sidebar", json!({}));
        }
        "mute" | "notify" | "star" | "move" | "delete_section" => app.ask("sidebar", json!({})),
        // neither of these is followed by a socket event that refreshes the channel, so the
        // member count on screen would keep the number it had before
        "invite" | "kick" => {
            let channel = text(&ask.args, "channel_id").to_owned();
            if !channel.is_empty() {
                app.ask("channel_info", json!({"channel_id": channel}));
            }
        }
        _ => app.fill_card(ask, data),
    }
}

/// What a refusal is in words. One there are no words for is said as it came.
pub(crate) fn words(error: &WireError) -> String {
    let said = match error.code.as_str() {
        "no_session" => "not signed in",
        "session_expired" => "slack has ended this session. sign in again from ctrl p",
        "offline" => "not connected",
        "not_in_channel" => "you are not in that channel",
        "channel_not_found" => "there is no such channel",
        "is_archived" => "that channel is archived",
        "restricted_action" | "not_allowed" | "no_permission" | "access_denied" | "not_authorized" => {
            "this workspace does not let you do that"
        }
        "cant_update_message" | "edit_window_closed" => "that message can no longer be changed",
        "cant_delete_message" => "that message is not yours to delete",
        "msg_too_long" => "that is longer than slack takes",
        "no_text" => "there is nothing in it",
        "too_many_emoji" | "too_many_reactions" => "slack takes no more reactions on that message",
        "invalid_name" => "slack has no emoji by that name",
        "name_taken" => "there is already a channel by that name",
        "invalid_name_specials" | "invalid_name_punctuation" | "invalid_name_required" | "invalid_name_maxlength" => {
            "a channel's name is lower case letters, numbers and dashes"
        }
        "time_in_past" => "that time has gone by",
        "time_too_far" => "that is further off than slack takes",
        "cant_invite_self" => "you are already there",
        "cant_kick_self" | "cant_leave_general" => "slack keeps everybody in that one",
        "user_not_found" => "there is no such person",
        "message_not_found" | "thread_not_found" => "that message is gone",
        "unknown_method" => "this workspace's slack does not have that",
        "login_already_open" => "the browser is already open",
        "not_a_slack_file" => "that file is not kept in slack",
        "file_has_no_download" => "slack gives no download for that file",
        _ if error.message.is_empty() => return error.code.replace('_', " "),
        _ => return error.message.replace('_', " "),
    };
    said.to_owned()
}

fn refused(app: &mut App, mut ask: Ask, error: &WireError) {
    if let Some(wait) = error.retry_after
        && ask.tries < TRIES
    {
        ask.tries += 1;
        app.status = format!("slack is rate limiting us, again in {wait}s");
        // there is another try behind this one, so a key must not wipe the sentence
        app.hold_status = true;
        app.later(Duration::from_secs(wait.clamp(1, 120)), Due::Again(ask));
        return;
    }
    let why = words(error);
    app.hold_status = false;
    let at = At { channel: text(&ask.args, "channel_id").to_owned(), ts: text(&ask.args, "ts").to_owned() };
    match ask.cmd {
        "send" => {
            let client = text(&ask.args, "client_id").to_owned();
            let mut there = false;
            for message in app.messages.iter_mut().chain(&mut app.replies.messages) {
                if message.client_id.as_deref() == Some(&client) {
                    message.sending = Sending::Failed(why.clone());
                    there = true;
                }
            }
            if !there {
                let root = ask.args.get("thread_ts").and_then(Value::as_str);
                app.unsent(&at.channel, root, text(&ask.args, "text"));
            }
        }
        "react" | "unreact" => {
            // it was put on before Slack was asked
            let (name, me) = (text(&ask.args, "emoji").to_owned(), app.me.clone());
            app.change(&at, |message| message.react(&name, &me, ask.cmd == "unreact"));
        }
        "history" => app.paging = false,
        "login" => {
            let said = app.sign_in.take().map(|sign_in| sign_in.said).unwrap_or_default();
            app.sign_in = Some(SignIn { open: false, said });
        }
        "connect" => {
            app.moving = false;
            app.state = if error.fatal { SessionState::Expired } else { SessionState::Dead };
        }
        // nobody asked for these by name, so nobody is told
        "typing" | "thumb" | "emoji" | "usergroups" | "commands" | "mark_read" | "mark_thread" => return,
        "directory" if ask.card == 0 => return,
        _ => {}
    }
    if ask.card > 0
        && let Some(open) = app.overlay.as_mut().filter(|open| open.number == ask.card)
    {
        open.card.waiting = false;
        open.card.none = why;
        return;
    }
    app.status = why;
}

fn sessions(app: &mut App, cmd: &str, data: &Value) {
    let before = std::mem::take(&mut app.teams);
    app.teams = data
        .get("sessions")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .map(|team| (text(team, "team_id").to_owned(), text(team, "team_name").to_owned()))
        .collect();
    let open = text(data, "open");
    if cmd == "logout" && !open.is_empty() {
        return;
    }
    if cmd == "logout" {
        app.forget();
    }
    if cmd == "login" && !open.is_empty() {
        // the one that was signed in to is the one to go to, and one that had
        // ended is picked up again
        app.sign_in = None;
        let new = app.teams.iter().find(|team| !before.contains(team)).map(|(id, _)| id.clone());
        let ended = matches!(app.state, SessionState::Expired | SessionState::Dead).then(|| app.team_id.clone());
        if let Some(team) = new.or(ended) {
            app.run(crate::cards::Do::Team(team));
        }
        return;
    }
    // the one that was open last time is asked for by whoever started us
    let first = app.teams.iter().find(|(id, _)| *id == app.team_id).or(app.teams.first()).cloned();
    match first {
        Some((id, name)) => {
            app.sign_in = None;
            app.team = name;
            app.ask("connect", json!({"team_id": id}));
        }
        None => app.sign_in = Some(SignIn::default()),
    }
}

fn sidebar(app: &mut App, payload: SidebarPayload) {
    let open = app.open_id().map(str::to_owned);
    // one that is open and not listed stays, or it would close under somebody
    let kept = app.open_row().filter(|row| payload.channels.iter().all(|c| c.id != row.id)).cloned();
    app.rows = payload.channels.into_iter().map(WireChannel::row).chain(kept).collect();
    for row in &mut app.rows {
        let person = row.user_id.as_ref().and_then(|id| app.people.get(id));
        if let Some(person) = person.filter(|person| person.presence != Presence::Unknown) {
            row.presence = person.presence;
        }
    }
    let at = |id: &String| app.rows.iter().position(|row| row.id == *id);
    app.sections = payload
        .sections
        .into_iter()
        .map(|s| Section {
            rows: s.channel_ids.iter().filter_map(at).collect(),
            collapsed: s.collapsed || app.folded.contains(&s.name),
            id: s.id,
            kind: s.kind,
            name: s.name,
        })
        .collect();
    if let Some(words) = payload.keywords {
        app.keywords = words;
    }
    if let Some(groups) = payload.groups {
        app.my_groups = groups;
    }
    if let Some(notify) = payload.notify {
        app.notify = notify;
    }
    app.threads_unread = payload.threads.get("unread").and_then(Value::as_bool).unwrap_or(false);
    app.open_channel = open.and_then(|id| app.row_of(&id));
    app.rebuild_order();
    if app.open_channel.is_none() && !app.rows.is_empty() && app.sign_in.is_none() && app.state != SessionState::Dead {
        // somewhere to start: where one was, or what Slack puts first
        let last = app.last_open.take().filter(|id| app.row_of(id).is_some());
        let first = app.order.iter().find_map(|stop| match stop {
            Stop::Row(row) => Some(app.rows[*row].id.clone()),
            _ => None,
        });
        if let Some(id) = last.or(first).filter(|_| app.live) {
            app.go(&id);
        }
    }
}

/// Add a channel to what is known, or bring it up to date.
fn upsert(app: &mut App, channel: &Value) -> Option<String> {
    let wire: WireChannel = serde_json::from_value(channel.clone()).ok()?;
    if wire.id.is_empty() {
        return None;
    }
    let mut row = wire.row();
    let id = row.id.clone();
    let member = row.member;
    let at = match app.row_of(&id) {
        Some(at) => {
            let had = &app.rows[at];
            (row.unread, row.mention, row.muted) = (had.unread, had.mention, had.muted);
            row.presence = had.presence;
            (row.notify, row.latest) = (had.notify.clone(), had.latest.clone());
            if row.last_read.is_empty() {
                row.last_read.clone_from(&had.last_read);
            }
            app.rows[at] = row;
            at
        }
        None => {
            if let Some(person) = row.user_id.as_ref().and_then(|id| app.people.get(id)) {
                row.presence = person.presence;
            }
            app.rows.push(row);
            app.rows.len() - 1
        }
    };
    let placed = app.sections.iter().any(|section| section.rows.contains(&at));
    if member && !placed {
        let kind = if app.rows[at].is_channel() { "channels" } else { "direct_messages" };
        let name = if app.rows[at].is_channel() { "Channels" } else { "Direct messages" };
        match app.sections.iter_mut().find(|section| section.kind == kind || section.name == name) {
            Some(section) if kind == "channels" => section.rows.push(at),
            Some(section) => section.rows.insert(0, at),
            None => app.sections.push(Section { kind: kind.into(), name: name.into(), rows: vec![at], ..Section::default() }),
        }
    }
    app.rebuild_order();
    Some(id)
}

/// Take a channel out of the sidebar. It is still known, and can be looked at.
fn gone(app: &mut App, channel: &str) {
    let Some(at) = app.row_of(channel) else { return };
    app.rows[at].member = false;
    (app.rows[at].unread, app.rows[at].mention) = (0, 0);
    for section in &mut app.sections {
        section.rows.retain(|row| *row != at);
    }
    app.rebuild_order();
}

fn heard(app: &mut App, event: &str, data: &Value) {
    let at = At { channel: text(data, "channel_id").to_owned(), ts: text(data, "ts").to_owned() };
    match event {
        "session" => session(app, data),
        "login" => {
            let sign_in = app.sign_in.get_or_insert_default();
            sign_in.open = true;
            sign_in.said.push(text(data, "text").to_owned());
        }
        "user_upsert" => {
            if let Some(user) = data.get("user") {
                meet(app, user);
            }
        }
        "presence" => {
            let (id, presence) = (text(data, "user_id"), Presence::of(text(data, "presence")));
            if id == app.me {
                app.presence = presence;
            }
            if let Some(person) = app.people.get_mut(id) {
                person.presence = presence;
            }
            for row in app.rows.iter_mut().filter(|row| row.user_id.as_deref() == Some(id)) {
                row.presence = presence;
            }
        }
        "snooze" => app.snooze = data.get("until").and_then(Value::as_i64).unwrap_or(0),
        "typing_start" => {
            let who = text(data, "user_id").to_owned();
            let thread = text(data, "thread_ts");
            let here = thread.is_empty() || app.thread.as_deref() == Some(thread);
            if app.open_id() == Some(&at.channel) && here && who != app.me && !who.is_empty() {
                app.typing.retain(|(had, _)| *had != who);
                app.typing.push((who, Instant::now() + TYPING));
                app.later(TYPING, Due::Look);
            }
        }
        "message_new" => {
            if let Ok(message) = serde_json::from_value::<Message>(data.clone())
                && !message.ts.is_empty()
                && !message.channel_id.is_empty()
            {
                arrive(app, message, true);
            }
        }
        "message_changed" => {
            if let Ok(message) = serde_json::from_value::<Message>(data.clone()) {
                app.change(&at, |had| {
                    let client_id = had.client_id.take();
                    *had = message.clone();
                    had.client_id = had.client_id.take().or(client_id);
                });
            }
        }
        "message_deleted" => {
            let root = app.message(&at).filter(|message| message.is_reply()).and_then(|message| message.thread_ts.clone());
            app.remove(&at);
            if let Some(ts) = root {
                app.change(&At { ts, ..at }, |root| root.reply_count = root.reply_count.saturating_sub(1));
            }
        }
        "reaction" => {
            let on = data.get("on").and_then(Value::as_bool).unwrap_or(true);
            let (name, who) = (text(data, "name").to_owned(), text(data, "user_id").to_owned());
            // the same emoji under another name is the same pill
            app.change(&at, |message| {
                let known = message.reactions.iter().map(|had| &had.name).find(|had| {
                    **had == name || crate::emoji::glyph(had).is_some_and(|glyph| crate::emoji::glyph(&name) == Some(glyph))
                });
                let name = known.cloned().unwrap_or_else(|| name.clone());
                message.react(&name, &who, on);
            });
        }
        "pinned" => {
            let on = data.get("on").and_then(Value::as_bool).unwrap_or(true);
            app.change(&at, |message| message.pinned = on);
        }
        "read" => {
            let count = |key: &str| data.get(key).and_then(Value::as_u64).unwrap_or(0) as u32;
            if let Some(row) = app.row_of(&at.channel) {
                let row = &mut app.rows[row];
                (row.unread, row.mention) = (count("unread"), count("mention"));
                // an absent ts is an empty string, and an empty one parses as nought, which
                // would make every message in the channel newer than the read position
                let last = text(data, "last_read");
                if !last.is_empty() {
                    row.last_read = last.to_owned();
                }
            }
            if app.tab == crate::app::Tab::Activity {
                app.rebuild_order();
            }
        }
        "channel_upsert" => {
            upsert(app, data);
        }
        "channel_gone" => gone(app, &at.channel),
        "elsewhere" => elsewhere(app, data),
        "stale" => match text(data, "what") {
            "sidebar" => app.ask("sidebar", json!({})),
            "emoji" if app.wanted.contains("emoji") => app.ask("emoji", json!({})),
            _ => {}
        },
        "error" => app.status = text(data, "message").to_owned(),
        _ => {}
    }
}

/// How much is waiting in a workspace that is not open.
fn elsewhere(app: &mut App, data: &Value) {
    let team = text(data, "team_id").to_owned();
    let now = Elsewhere {
        unread: data.get("unread").and_then(Value::as_bool).unwrap_or(false),
        mention: data.get("mention").and_then(Value::as_u64).unwrap_or(0) as u32,
        expired: text(data, "state") == "expired",
    };
    let had = app.elsewhere.insert(team.clone(), now);
    let more = had.is_some_and(|had| now.mention > had.mention);
    if more && team != app.team_id && app.snooze <= chrono::Utc::now().timestamp() {
        app.effects.push(Effect::Bell);
        let name = app.teams.iter().find(|(id, _)| *id == team).map_or("another workspace", |(_, name)| name);
        app.status = format!("something for you in {name}, f6 goes there");
    }
}

fn session(app: &mut App, data: &Value) {
    let was = app.state;
    for (into, key) in [(&mut app.team, "team_name"), (&mut app.team_id, "team_id"), (&mut app.me, "user_id")] {
        if !text(data, key).is_empty() {
            text(data, key).clone_into(into);
        }
    }
    if !app.me.is_empty() && !app.people.contains_key(&app.me) {
        let name = text(data, "user_name").to_owned();
        app.people.insert(app.me.clone(), Person { handle: name.clone(), shown: name, ..Person::default() });
    }
    app.state = match text(data, "state") {
        "live" => SessionState::Live,
        "reconnecting" => SessionState::Reconnecting,
        "expired" => SessionState::Expired,
        "dead" => SessionState::Dead,
        _ => SessionState::Connecting,
    };
    if app.state != SessionState::Expired {
        app.elsewhere.remove(&app.team_id);
    }
    // a page that was read before the socket was there can miss what came between
    let early = was == SessionState::Connecting && (app.loaded || app.paging);
    if app.state == SessionState::Live && (was == SessionState::Reconnecting || early) {
        // what was said in the gap was not heard
        if !early {
            app.ask("sidebar", json!({}));
        }
        app.reload();
        if let (Some(channel), Some(root)) = (app.open_id().map(str::to_owned), app.thread.clone()) {
            app.ask("thread", json!({"channel_id": channel, "root_ts": root}));
        }
    }
}

/// Put a message where it belongs in a list. True when it was not there.
fn insert(into: &mut Vec<Message>, message: Message) -> bool {
    let same = |had: &Message| had.ts == message.ts || (had.client_id.is_some() && had.client_id == message.client_id);
    let known = into.iter().position(same);
    if let Some(at) = known {
        into.remove(at);
    }
    let at = into.iter().rposition(|had| had.order_key() <= message.order_key()).map_or(0, |at| at + 1);
    into.insert(at, message);
    known.is_none()
}

/// A message that just came to be: somebody's, or one of ours that got there.
fn arrive(app: &mut App, message: Message, live: bool) {
    let here = app.open_id() == Some(&message.channel_id) || app.open_channel.is_none();
    let ours = message.user_id.as_deref() == Some(&app.me);
    if let Some(who) = &message.user_id {
        app.typing.retain(|(had, _)| had != who);
    }
    let pinged = !ours && meant_for_us(app, &message);
    let mut new = true;
    if message.is_reply() {
        let root = message.thread_ts.clone().unwrap_or_default();
        if here && app.thread.as_ref() == Some(&root) {
            let at_end = app.reply_cursor >= app.replies.messages.len();
            new = insert(&mut app.replies.messages, message.clone());
            if at_end && new {
                app.reply_cursor = app.replies.messages.len();
            }
            if live && !ours && app.focused {
                app.ask("mark_thread", json!({"channel_id": message.channel_id, "root_ts": root, "ts": message.ts}));
            }
        } else if live && !ours && pinged {
            app.threads_unread = true;
        }
    }
    if message.is_reply() && !message.is_broadcast {
        if here && new {
            app.motion.fire("stir", 1600.0);
        }
        if live && pinged {
            ring(app, &message);
        }
        return;
    }

    let seen = here && app.focused && app.scroll.up.get() == 0;
    if here {
        // where the live end is not on screen, it is not the live end that is held
        if app.newer {
            if ours {
                app.reload();
            }
        } else {
            let at_end = app.msg_cursor + 1 >= app.messages.len();
            new = insert(&mut app.messages, message.clone());
            if app.messages.len() > DEFAULT_CAP && app.scroll.up.get() == 0 {
                app.messages.remove(0);
                app.more = true;
                app.msg_cursor = app.msg_cursor.saturating_sub(1);
            }
            if at_end {
                app.msg_cursor = app.messages.len() - 1;
            }
            if new {
                app.motion.fire("stir", 1600.0);
            }
        }
        if !seen && !ours && live && app.new_from.is_none() {
            app.new_from = Some(message.ts.clone());
        }
        if ours && live {
            app.new_from = None;
        }
    }
    if !live || !new {
        return;
    }
    if let Some(row) = app.row_of(&message.channel_id) {
        let direct = !app.rows[row].is_channel();
        let row = &mut app.rows[row];
        let key = |ts: &str| ts.parse::<f64>().unwrap_or(0.0);
        if key(&message.ts) <= key(&row.latest) {
            return; // it has been counted
        }
        row.latest.clone_from(&message.ts);
        if ours {
            (row.unread, row.mention) = (0, 0);
            row.last_read.clone_from(&message.ts);
        } else if !message.is_system {
            row.unread += 1;
            if pinged || direct {
                row.mention += 1;
            }
        }
        if app.tab == crate::app::Tab::Activity {
            app.rebuild_order();
        }
    } else if !ours {
        // somebody new has written, and the sidebar has no line for it yet
        app.ask("channel_info", json!({"channel_id": message.channel_id}));
    }
    if seen {
        app.later(READ, Due::Read);
    }
    let row = app.row_of(&message.channel_id).map(|row| &app.rows[row]);
    let all = row.is_some_and(|row| !row.is_channel() || told(app, row) == "everything");
    if !ours && (pinged || all) {
        ring(app, &message);
    }
}

/// Whether a text names this id in a mention, and not one that merely starts the same way.
fn mentions(text: &str, id: &str) -> bool {
    let tag = format!("<@{id}");
    !id.is_empty()
        && text.match_indices(&tag).any(|(at, _)| {
            text[at + tag.len()..].chars().next().is_none_or(|after| !after.is_alphanumeric())
        })
}

fn meant_for_us(app: &App, message: &Message) -> bool {
    mentions(&message.text, &app.me)
        || ["<!here", "<!channel", "<!everyone"].iter().any(|all| message.text.contains(all))
        || app.my_groups.iter().any(|group| message.text.contains(&format!("<!subteam^{group}")))
        || app.keywords.iter().any(|word| has_word(&message.text, word))
}

/// What is to make a noise in a channel.
fn told<'a>(app: &'a App, row: &'a Row) -> &'a str {
    if row.notify.is_empty() { &app.notify } else { &row.notify }
}

/// Whether a word is in a text by itself, however it is written.
fn has_word(text: &str, word: &str) -> bool {
    let (text, word) = (text.to_lowercase(), word.to_lowercase());
    let ends = |c: Option<char>| c.is_none_or(|c| !c.is_alphanumeric());
    !word.is_empty()
        && text.match_indices(&word).any(|(at, _)| ends(text[..at].chars().next_back()) && ends(text[at + word.len()..].chars().next()))
}

/// Make a noise about a message, unless it is already being looked at or
/// somebody has asked for quiet.
fn ring(app: &mut App, message: &Message) {
    let row = app.row_of(&message.channel_id).map(|row| &app.rows[row]);
    let muted = row.is_some_and(|row| row.muted || told(app, row) == "nothing");
    let looking = app.focused && app.open_id() == Some(&message.channel_id);
    if muted || looking || app.snooze > chrono::Utc::now().timestamp() {
        return;
    }
    app.effects.push(Effect::Bell);
    if app.focused {
        let who = message.user_id.as_deref().map(|id| app.name_of(id)).or(message.bot_name.as_deref()).unwrap_or("someone");
        let place = app.row_of(&message.channel_id).map(|row| app.rows[row].title()).unwrap_or_default();
        let said = crate::markup::plain(app, &message.text);
        app.status = if place == who { format!("{who}: {said}") } else { format!("{who} in {place}: {said}") };
    }
}

fn in_order(mut messages: Vec<Message>, channel_id: &str) -> Vec<Message> {
    for message in &mut messages {
        message.channel_id = channel_id.to_string();
    }
    messages.sort_by(|a, b| a.order_key().total_cmp(&b.order_key()));
    messages
}

fn history(app: &mut App, ask: &Ask, payload: HistoryPayload) {
    let Some(row) = app.row_of(&payload.channel_id) else {
        // a page with no sidebar round it
        app.messages = in_order(payload.messages, &payload.channel_id);
        app.loaded = true;
        app.msg_cursor = app.messages.len().saturating_sub(1);
        return;
    };
    if app.open_channel != Some(row) {
        // somebody has gone on to another channel since this was asked for
        if !ask.args.is_null() {
            return;
        }
        app.open(row);
    }
    app.paging = false;
    let page = in_order(payload.messages, &payload.channel_id);
    let before = text(&ask.args, "before");
    let around = text(&ask.args, "around");
    let picked = app.messages.get(app.msg_cursor).map(|message| message.ts.clone());
    let first_page = !app.loaded;

    let (from, to) = match (page.first(), page.last()) {
        (Some(from), Some(to)) => (from.order_key(), to.order_key()),
        _ => (0.0, 0.0),
    };
    let meets = app.messages.iter().any(|had| (from..=to).contains(&had.order_key()));
    if !before.is_empty() {
        for message in page {
            insert(&mut app.messages, message);
        }
        app.more = payload.has_more;
    } else {
        // a page that meets what is held takes the place of the part it covers,
        // so what was deleted meanwhile goes; one that does not takes all of it
        let going: Vec<Message> = app.messages.iter().filter(|m| m.sending != Sending::Done).cloned().collect();
        let live = around.is_empty();
        if meets {
            let newest = if live { f64::MAX } else { to };
            app.messages.retain(|had| !(from..=newest).contains(&had.order_key()));
        } else {
            app.messages.clear();
            app.more = payload.has_more;
        }
        if app.messages.first().is_none_or(|had| had.order_key() > from) {
            app.more = payload.has_more;
        }
        if app.messages.last().is_none_or(|had| had.order_key() < to) {
            app.newer = !live && payload.has_newer;
        }
        for message in page.into_iter().chain(going) {
            insert(&mut app.messages, message);
        }
    }
    app.loaded = true;

    let at = |ts: &str| app.messages.iter().position(|message| message.ts == ts);
    if text(&ask.args, "show") == "yes" {
        // a day has no message of its own: what was said first from then on
        let wanted: f64 = around.parse().unwrap_or(0.0);
        let near = app.messages.iter().position(|message| message.order_key() >= wanted);
        app.msg_cursor = at(around).or(near).unwrap_or(app.messages.len().saturating_sub(1));
        app.focus = crate::app::Focus::Main;
        app.follow.set(true);
        return;
    }
    let last = app.messages.len().saturating_sub(1);
    app.msg_cursor = match picked.as_deref().and_then(at) {
        Some(at) if !first_page => at,
        _ => last,
    };
    if app.new_from.is_none() && before.is_empty() && around.is_empty() {
        app.new_from = first_unread(app, row);
    }
    if app.focused {
        app.later(READ, Due::Read);
    }
}

/// The first message that had not been read when the channel was opened.
fn first_unread(app: &App, row: usize) -> Option<String> {
    let row = &app.rows[row];
    if row.unread == 0 && row.mention == 0 {
        return None;
    }
    let first = if row.last_read.is_empty() {
        app.messages.len().saturating_sub(row.unread as usize)
    } else {
        let read: f64 = row.last_read.parse().unwrap_or(0.0);
        app.messages.iter().position(|m| m.order_key() > read && m.user_id.as_deref() != Some(&app.me))?
    };
    app.messages.get(first).map(|message| message.ts.clone())
}

fn thread(app: &mut App, payload: ThreadPayload) {
    // a file of lines has the replies before anybody has opened them
    let early = app.thread.is_none();
    if !early && app.thread.as_ref() != Some(&payload.root_ts) || app.open_id() != Some(&payload.channel_id) {
        return;
    }
    let going = app.replies.messages.iter().filter(|m| m.sending != Sending::Done).cloned().collect::<Vec<_>>();
    let first = !app.replies.loaded;
    let mut root = payload.root;
    if let Some(root) = &mut root {
        root.channel_id.clone_from(&payload.channel_id);
        let fresh = root.clone();
        let at = At { channel: payload.channel_id.clone(), ts: root.ts.clone() };
        app.change(&at, |had| *had = fresh.clone());
    }
    if early && root.is_none() {
        root = app.messages.iter().find(|message| message.ts == payload.root_ts).cloned();
    }
    app.replies.root = root.or(app.replies.root.take());
    app.replies.messages = in_order(payload.replies, &payload.channel_id);
    for message in going {
        insert(&mut app.replies.messages, message);
    }
    app.replies.loaded = true;
    app.replies.subscribed = payload.subscribed;
    if first {
        app.reply_cursor = app.replies.messages.len();
    }
    if let Some(last) = app.replies.messages.last().filter(|_| app.replies.subscribed && !early) {
        let ts = last.ts.clone();
        app.ask("mark_thread", json!({"channel_id": payload.channel_id, "root_ts": payload.root_ts, "ts": ts}));
    }
}

impl App {
    /// Ask for what is needed first: who is signed in. The rest follows from the
    /// answers. docs/memory.md rule 4: hello, session, sidebar, one page.
    pub fn begin(&mut self) {
        self.live = true;
        self.ask("hello", json!({}));
        self.ask("session", json!({}));
    }

    /// There is nobody to ask any more. Whatever was asked is not going to be answered.
    pub fn cut_off(&mut self, why: &str) {
        self.live = false;
        self.state = SessionState::Dead;
        self.refuse();
        self.status = why.to_owned();
    }

    /// Say no to everything that is waiting to be done.
    pub fn refuse(&mut self) {
        let offline = WireError { code: "offline".into(), message: String::new(), retry_after: None, fatal: false };
        let asks: Vec<Ask> = self.pending.drain().map(|(_, ask)| ask).chain(std::mem::take(&mut self.outbox)).collect();
        for ask in asks {
            refused(self, ask, &offline);
        }
    }

    /// Give up on what was never answered, once, and let go of what it was holding. A channel
    /// whose page never came would otherwise stop growing for the rest of the session with
    /// nothing said about it, and a card would keep its spinner for ever.
    fn give_up_on_what_was_never_answered(&mut self) {
        let late: Vec<u64> = self
            .pending
            .iter()
            .filter(|(_, ask)| ask.sent.is_some_and(|at| at.elapsed() > patience(ask.cmd)))
            .map(|(id, _)| *id)
            .collect();
        if late.is_empty() {
            return;
        }
        for id in late {
            if let Some(ask) = self.pending.remove(&id) {
                refused(self, ask.clone(), &no_answer());
                // the answer may still come, and it is still the answer to this ask
                self.gave_up.push((id, ask));
            }
        }
        let over = self.gave_up.len().saturating_sub(GAVE_UP_KEPT);
        if over > 0 {
            self.gave_up.drain(..over);
        }
        self.status = "no answer came; that is not being waited on any more".to_owned();
    }

    /// Do what has come due. Called before every frame.
    pub fn tick(&mut self) {
        let now = Instant::now();
        self.typing.retain(|(_, until)| *until > now);
        let mut due = Vec::new();
        self.due.retain(|(at, what)| {
            let keep = *at > now;
            if !keep {
                due.push(what.clone());
            }
            keep
        });
        for what in due {
            match what {
                Due::Read => self.mark_read(),
                Due::Again(ask) => self.outbox.push(ask),
                Due::Query(card) => self.ask_query(card),
                Due::Names(kind, query) => self.ask_names(kind, query),
                Due::Look => {}
            }
        }
        self.give_up_on_what_was_never_answered();
        if !self.live {
            return;
        }
        self.page();
        let under = crate::theme::colour_text(self.theme.ground(crate::theme::Token::Bg));
        let under = under.trim_start_matches('#');
        for (id, url, width, height) in self.missing.take() {
            if self.show_pictures && self.sought.insert(id.clone()) {
                self.ask("thumb", json!({"id": id, "url": url, "width": width, "height": height, "under": under}));
            }
        }
    }

    /// Ask for the page that is about to be scrolled into.
    fn page(&mut self) {
        if self.paging || !self.loaded || self.state != SessionState::Live {
            return;
        }
        let Some(channel) = self.open_id().map(str::to_owned) else { return };
        let (up, most) = (self.scroll.up.get(), self.scroll.most.get());
        let ends = |list: &[Message], last: bool| {
            let mut held = list.iter().filter(|m| m.sending == Sending::Done);
            if last { held.next_back() } else { held.next() }.map(|m| m.ts.clone())
        };
        if self.more && self.messages.len() < HARD_CAP && (up + 24 >= most || self.msg_cursor < 3) {
            if let Some(before) = ends(&self.messages, false) {
                self.paging = true;
                self.ask("history", json!({"channel_id": channel, "before": before, "limit": 50}));
            }
        } else if self.newer
            && up < 4
            && let Some(around) = ends(&self.messages, true)
        {
            self.paging = true;
            self.ask("history", json!({"channel_id": channel, "around": around}));
        }
    }

    /// The window is looked at, or it is not. What comes into sight is read then.
    pub fn look(&mut self, focused: bool) {
        self.focused = focused;
        if focused && self.loaded {
            self.later(READ, Due::Read);
        }
    }

    /// Tell Slack that the open channel has been read, if it has been.
    pub(crate) fn mark_read(&mut self) {
        let in_sight = self.focused && self.scroll.up.get() == 0 && !self.newer && self.loaded;
        let Some(row) = self.open_channel.filter(|_| in_sight) else { return };
        let Some(last) = self.messages.iter().rfind(|m| m.sending == Sending::Done).map(|m| m.ts.clone()) else { return };
        self.mark_row(row, &last);
    }

    /// Mark a channel read up to a message.
    pub(crate) fn mark_row(&mut self, row: usize, ts: &str) {
        let row = &mut self.rows[row];
        let new = ts.parse::<f64>().unwrap_or(0.0) > row.last_read.parse().unwrap_or(0.0);
        if !row.member || !new && row.unread == 0 && row.mention == 0 {
            return;
        }
        (row.unread, row.mention) = (0, 0);
        ts.clone_into(&mut row.last_read);
        let channel = row.id.clone();
        self.ask("mark_read", json!({"channel_id": channel, "ts": ts}));
        if self.tab == crate::app::Tab::Activity {
            self.rebuild_order();
        }
    }

    /// Go to one message, in its channel and in its thread.
    pub fn jump(&mut self, channel: &str, ts: &str, thread: Option<&str>) {
        let Some(row) = self.row_of(channel) else {
            self.ask("channel_info", json!({"channel_id": channel, "go": true, "around": ts}));
            return;
        };
        if self.open_channel != Some(row) {
            self.go(channel);
        }
        let root = thread.filter(|root| *root != ts);
        let show = root.unwrap_or(ts).to_owned();
        if let Some(at) = self.messages.iter().position(|message| message.ts == show) {
            self.msg_cursor = at;
            self.focus = crate::app::Focus::Main;
            self.follow.set(true);
        } else {
            self.paging = true;
            self.ask("history", json!({"channel_id": channel, "around": show, "show": "yes"}));
        }
        if let Some(root) = thread {
            self.open_root(root);
        }
    }

    /// Go to what was said on a day in the open channel.
    pub fn jump_to_day(&mut self, midnight: i64) -> Result<(), String> {
        let Some(channel) = self.open_id().map(str::to_owned) else { return Err("no channel is open".into()) };
        self.paging = true;
        self.ask("history", json!({"channel_id": channel, "around": format!("{midnight}.000000"), "show": "yes"}));
        Ok(())
    }

    pub fn copy(&mut self, text: String, said: &str) {
        self.effects.push(Effect::Copy(text));
        self.status = said.into();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::App;

    fn line(text: &str) -> Line {
        serde_json::from_str(text).unwrap()
    }

    #[test]
    fn a_sidebar_reply_builds_sections_and_rows() {
        let mut app = App::new("x");
        apply_line(
            &mut app,
            &line(r#"{"kind":"reply","id":1,"ok":true,"data":{"sections":[{"name":"Priority","channel_ids":["C1","C2"]},{"name":"DMs","channel_ids":["D1"]}],"channels":[{"id":"C1","name":"general","kind":"channel","unread":3,"mention":1},{"id":"C2","name":"pxl"},{"id":"D1","name":"alice","kind":"dm","presence":"active"}]}}"#),
        );
        assert_eq!(app.rows.len(), 3);
        assert_eq!(app.sections.len(), 2);
        // the three lists on top, two section headings and what is under them
        assert_eq!(app.order.len(), 8);
        assert_eq!(app.rows[0].mention, 1);
        assert_eq!(app.rows[2].presence, crate::app::Presence::Active);
    }

    #[test]
    fn a_history_reply_lands_in_ts_order() {
        let mut app = App::new("x");
        apply_line(
            &mut app,
            &line(r#"{"kind":"reply","id":2,"ok":true,"data":{"channel_id":"C1","messages":[{"ts":"3.0","user_id":"U1","text":"third"},{"ts":"1.0","user_id":"U1","text":"first"}]}}"#),
        );
        assert_eq!(app.messages.len(), 2);
        assert_eq!(app.messages[0].text, "first");
        assert_eq!(app.messages[1].text, "third");
    }

    #[test]
    fn a_message_event_appends() {
        let mut app = App::new("x");
        apply_line(
            &mut app,
            &line(r#"{"kind":"event","seq":9,"event":"message_new","data":{"channel_id":"C1","ts":"5.0","user_id":"U2","text":"live"}}"#),
        );
        assert_eq!(app.messages.len(), 1);
        assert_eq!(app.messages[0].text, "live");
    }

    #[test]
    fn a_message_for_another_channel_does_not_land_in_this_one() {
        let mut app = crate::fixture::app();
        let before = app.messages.len();
        apply_line(
            &mut app,
            &line(r#"{"kind":"event","seq":9,"event":"message_new","data":{"channel_id":"C1","ts":"1766000900.0","user_id":"U2","text":"elsewhere"}}"#),
        );
        assert_eq!(app.messages.len(), before);
    }

    #[test]
    fn a_page_that_arrives_after_its_ask_was_given_up_on_still_lands() {
        let mut app = App::new("x");
        app.live = true;
        app.paging = true;
        app.sent(7, Ask { cmd: "history", args: json!({"channel_id": "C2"}), ..Ask::default() });
        // as if it had gone out ten minutes ago and nothing had come back
        app.pending.get_mut(&7).unwrap().sent = Some(Instant::now() - Duration::from_secs(600));
        app.tick();
        assert!(app.pending.is_empty() && !app.paging, "it was given up on");

        let reply: Line = serde_json::from_value(json!({
            "kind": "reply", "id": 7, "ok": true,
            "data": {"channel_id": "C2", "messages": [
                {"channel_id": "C2", "ts": "1700000000.000100", "user_id": "U1", "text": "the page that came late"}
            ]}
        }))
        .unwrap();
        apply_line(&mut app, &reply);

        assert_eq!(app.messages.len(), 1, "the page is on screen after all");
        assert_eq!(app.messages[0].text, "the page that came late");
        assert!(app.gave_up.is_empty(), "and it is not kept for a second answer");
    }

    #[test]
    fn pictures_are_bounded_by_a_count_and_a_flush() {
        let mut app = App::new("x");
        let small = || Picture { width: 1, height: 1, rgb: vec![0, 0, 0] };
        for i in 0..48 {
            app.keep_picture(format!("P{i}"), small());
        }
        assert_eq!(app.pictures.len(), 48, "the count is the bound, not the bytes");

        app.keep_picture("last".into(), small());

        assert_eq!(app.pictures.len(), 1, "one past the bound drops the whole map, so it cannot grow");
        assert!(app.pictures.contains_key("last"), "and what came after the flush is held");
    }

    #[test]
    fn an_ask_that_was_never_answered_is_said_once_and_lets_go_of_what_it_held() {
        let mut app = App::new("x");
        app.paging = true;
        app.sent(7, Ask { cmd: "history", args: json!({"channel_id": "C2"}), ..Ask::default() });
        // as if it had gone out ten minutes ago and nothing had come back
        app.pending.get_mut(&7).unwrap().sent = Some(Instant::now() - Duration::from_secs(600));

        app.tick();

        assert!(app.pending.is_empty(), "an ask that is never answered is not waited on for ever");
        assert!(!app.paging, "and the channel can be asked for another page");
        assert!(app.status.contains("no answer"), "and the person is told: {}", app.status);
    }

    #[test]
    fn an_ask_that_has_only_just_gone_out_is_left_alone() {
        let mut app = App::new("x");
        app.sent(7, Ask { cmd: "history", args: json!({"channel_id": "C2"}), ..Ask::default() });

        app.tick();

        assert_eq!(app.pending.len(), 1, "nothing is given up on in the first moments");
        assert!(!app.status.contains("no answer"), "and nothing is said: {}", app.status);
    }

    #[test]
    fn inviting_somebody_asks_for_the_channel_again() {
        let mut app = crate::fixture::app();
        let channel = app.open_id().unwrap().to_owned();
        app.ask("invite", json!({"channel_id": channel, "users": ["U1"]}));
        let ask = app.outbox.pop().unwrap();
        app.sent(11, ask);

        apply_line(&mut app, &line(r#"{"kind":"reply","id":11,"ok":true,"data":{}}"#));

        let asked: Vec<&str> = app.outbox.iter().map(|ask| ask.cmd).collect();
        assert!(asked.contains(&"channel_info"), "the member count is asked for again: {asked:?}");
    }

    #[test]
    fn a_read_event_with_no_ts_keeps_the_position_the_channel_had() {
        let mut app = crate::fixture::app();
        let at = app.open_channel.expect("a channel is open");
        let channel = app.rows[at].id.clone();
        app.rows[at].last_read = "1700000000.000100".to_owned();

        apply_line(
            &mut app,
            &line(&format!(
                r#"{{"kind":"event","seq":12,"event":"read","data":{{"channel_id":"{channel}","unread":2,"mention":1}}}}"#
            )),
        );

        assert_eq!(app.rows[at].last_read, "1700000000.000100", "a read with no ts keeps the position it had");
        assert_eq!((app.rows[at].unread, app.rows[at].mention), (2, 1), "and the counts still move");
    }

    #[test]
    fn a_mention_is_matched_whole() {
        assert!(mentions("hello <@U123ABC> how are you", "U123ABC"));
        assert!(mentions("<@U123ABC|aarav> look at this", "U123ABC"));
        assert!(!mentions("<@U123ABCD> look", "U123ABC"), "an id that starts the same way is somebody else");
        assert!(!mentions("<@U123AB> look", "U123ABC"));
        assert!(!mentions("nobody here", "U123ABC"));
        assert!(!mentions("<@> odd", ""));
    }

    #[test]
    fn an_unknown_event_is_ignored() {
        let mut app = App::new("x");
        let before = app.messages.len();
        apply_line(
            &mut app,
            &line(r#"{"kind":"event","seq":10,"event":"something_new","data":{"x":1}}"#),
        );
        assert_eq!(app.messages.len(), before);
    }

    #[test]
    fn a_malformed_reply_does_not_panic() {
        let mut app = App::new("x");
        apply_line(
            &mut app,
            &line(r#"{"kind":"reply","id":3,"ok":true,"data":{"sections":"not a list"}}"#),
        );
    }

    fn answer(app: &mut App, cmd: &str, data: Value) {
        let at = app.outbox.iter().position(|ask| ask.cmd == cmd).unwrap_or_else(|| panic!("{cmd} was not asked: {:?}", app.outbox));
        let ask = app.outbox.remove(at);
        app.sent(500, ask);
        apply_line(app, &serde_json::from_value(json!({"kind": "reply", "id": 500, "ok": true, "data": data})).unwrap());
    }

    #[test]
    fn test_boot_commands() {
        let mut app = App::new("x");
        app.begin();
        let asked = |app: &App| app.outbox.iter().map(|ask| ask.cmd).collect::<Vec<_>>();
        assert_eq!(asked(&app), ["hello", "session"]);
        answer(&mut app, "hello", json!({"protocol": 1}));
        answer(&mut app, "session", json!({"sessions": [{"team_id": "T1", "team_name": "hack"}], "open": ""}));
        assert_eq!(asked(&app), ["connect"]);
        answer(&mut app, "connect", json!({}));
        assert_eq!(asked(&app), ["sidebar"]);
        answer(&mut app, "sidebar", json!({"sections": [{"name": "Channels", "channel_ids": ["C1", "C2"]}], "channels": [{"id": "C1", "name": "a"}, {"id": "C2", "name": "b"}]}));
        assert_eq!(asked(&app), ["history"], "one page of one channel, and nothing else");
        answer(&mut app, "history", json!({"channel_id": "C1", "messages": [{"ts": "1.0", "text": "x"}]}));
        assert!(app.outbox.is_empty() && app.loaded);
    }

    fn hear(app: &mut App, event: &str, data: Value) {
        apply_line(app, &serde_json::from_value(json!({"kind": "event", "seq": 1, "event": event, "data": data})).unwrap());
    }

    fn two_teams() -> App {
        let mut app = crate::fixture::app();
        app.live = true;
        app.team_id = "T1".into();
        app.teams = vec![("T1".into(), "one".into()), ("T2".into(), "two".into())];
        app.state = SessionState::Live;
        app
    }

    #[test]
    fn going_to_another_workspace_leaves_the_first_one_behind_and_comes_back_to_it() {
        let mut app = two_teams();
        let here = app.open_id().unwrap().to_owned();
        app.sent(7, Ask { cmd: "sidebar", ..Ask::default() });
        app.next_team();
        assert_eq!((app.team_id.as_str(), app.team.as_str(), app.outbox[0].cmd), ("T2", "two", "connect"));
        // what the first one still had to say
        hear(&mut app, "session", json!({"team_id": "T1", "team_name": "one", "state": "live"}));
        hear(&mut app, "message_new", json!({"channel_id": here, "ts": "9999999999.1", "user_id": "U1", "text": "x"}));
        apply_line(&mut app, &line(r#"{"kind":"reply","id":7,"ok":true,"data":{"sections":[],"channels":[{"id":"C1","name":"a"}]}}"#));
        assert_eq!((app.team_id.as_str(), app.rows.len(), app.messages.len()), ("T2", 0, 0));
        hear(&mut app, "session", json!({"team_id": "T2", "team_name": "two", "state": "live"}));
        assert_eq!(app.state, SessionState::Live);
        app.next_team();
        assert_eq!((app.team_id.as_str(), app.last_open.as_deref()), ("T1", Some(here.as_str())));
        app.teams.truncate(1);
        app.outbox.clear();
        app.next_team();
        assert!(app.outbox.is_empty() && !app.status.is_empty());
    }

    #[test]
    fn what_waits_in_another_workspace_is_counted_and_rung_for_once() {
        let mut app = two_teams();
        let count = |unread: bool, mention: u32| json!({"team_id": "T2", "unread": unread, "mention": mention});
        hear(&mut app, "elsewhere", count(true, 1));
        assert!(app.effects.is_empty(), "what was there before is not news");
        hear(&mut app, "elsewhere", count(true, 2));
        assert_eq!(app.effects, [Effect::Bell]);
        assert!(app.status.contains("two"));
        assert_eq!(app.waiting_elsewhere().mention, 2);
        hear(&mut app, "elsewhere", count(false, 0));
        assert_eq!((app.effects.len(), app.waiting_elsewhere()), (1, Elsewhere::default()));
        hear(&mut app, "elsewhere", count(true, 3));
        hear(&mut app, "session", json!({"team_id": "T2", "state": "live"}));
        assert_eq!(app.waiting_elsewhere(), Elsewhere::default(), "the open one is not elsewhere");
    }

    #[test]
    fn signing_in_goes_to_what_was_signed_in_to() {
        let two = json!([{"team_id": "T1", "team_name": "one"}, {"team_id": "T2", "team_name": "two"}]);
        let mut app = two_teams();
        app.teams.truncate(1);
        app.ask("login", json!({}));
        answer(&mut app, "login", json!({"sessions": two, "open": "T1"}));
        assert_eq!((app.team_id.as_str(), app.outbox[0].cmd), ("T2", "connect"));
        // and one that had ended is picked up again
        let mut app = two_teams();
        app.state = SessionState::Expired;
        app.ask("login", json!({}));
        answer(&mut app, "login", json!({"sessions": two, "open": "T1"}));
        assert_eq!((app.team_id.as_str(), app.outbox[0].cmd, app.outbox[0].args["team_id"].as_str()), ("T1", "connect", Some("T1")));
    }

    #[test]
    fn words_and_groups_of_ours_are_mentions_and_a_channel_makes_the_noise_it_was_told_to() {
        let mut app = two_teams();
        app.keywords = vec!["ferry".into(), "release notes".into()];
        app.my_groups = vec!["S1".into()];
        let mut ts = 0;
        let mut say = |app: &mut App, text: &str| {
            ts += 1;
            app.effects.clear();
            hear(app, "message_new", json!({"channel_id": "C1", "ts": format!("999999999{ts}.1"), "user_id": "U1", "text": text}));
            !app.effects.is_empty()
        };
        for (text, meant) in [
            ("the FERRY, late again", true), ("ferryman", false), ("Release notes?", true), ("release the notes", false),
            ("<!subteam^S1> hi", true), ("<!subteam^S2> hi", false), ("éferry", false),
        ] {
            assert_eq!(say(&mut app, text), meant, "{text}");
        }
        let row = app.row_of("C1").unwrap();
        app.rows[row].notify = "everything".into();
        assert!(say(&mut app, "hello"));
        app.rows[row].notify = "nothing".into();
        assert!(!say(&mut app, "ferry"));
        app.rows[row].notify.clear();
        app.notify = "everything".into();
        assert!(say(&mut app, "hello"));
    }

    #[test]
    fn a_message_heard_twice_is_counted_once() {
        let mut app = two_teams();
        let row = app.row_of("C1").unwrap();
        let had = app.rows[row].unread;
        for _ in 0..2 {
            hear(&mut app, "message_new", json!({"channel_id": "C1", "ts": "9999999999.1", "user_id": "U1", "text": "x"}));
        }
        assert_eq!(app.rows[row].unread, had + 1);
    }

    #[test]
    fn a_page_from_before_the_socket_is_read_again_when_it_is_there() {
        let mut app = two_teams();
        app.state = SessionState::Connecting;
        hear(&mut app, "session", json!({"team_id": "T1", "state": "live"}));
        assert_eq!(app.outbox.iter().map(|ask| ask.cmd).collect::<Vec<_>>(), ["history"]);
    }

    #[test]
    fn a_day_leads_to_what_was_said_first_on_it() {
        let mut app = two_teams();
        app.jump_to_day(500).unwrap();
        answer(&mut app, "history", json!({"channel_id": "C2", "messages": [
            {"ts": "400.0", "text": "a"}, {"ts": "600.0", "text": "b"}, {"ts": "700.0", "text": "c"}], "has_newer": true}));
        assert_eq!(app.messages[app.msg_cursor].text, "b");
        assert!(app.newer && app.focus == crate::app::Focus::Main);
    }

    #[test]
    fn nobody_signed_in_is_asked_to_and_a_dead_sidecar_says_so() {
        let mut app = App::new("x");
        app.begin();
        answer(&mut app, "session", json!({"sessions": [], "open": ""}));
        assert!(app.sign_in.is_some());
        let mut app = crate::fixture::app();
        app.live = true;
        app.draft.push_str("are you there");
        app.send(false);
        app.cut_off("the sidecar stopped");
        assert!(app.outbox.is_empty() && app.pending.is_empty());
        assert!(matches!(app.messages.last().unwrap().sending, Sending::Failed(_)));
        assert_eq!(app.status, "the sidecar stopped");
    }

    #[test]
    fn what_did_not_get_there_is_a_draft_wherever_one_goes_next() {
        let fail = |app: &mut App| {
            app.live = true;
            app.draft.push_str("still here?");
            app.send(false);
            app.cut_off("the sidecar stopped");
        };
        // to another channel, and back
        let mut app = crate::fixture::app();
        fail(&mut app);
        app.draft.push_str("and this");
        app.go("C1");
        app.go("C2");
        assert_eq!(app.draft.text(), "still here?\nand this");
        // to a new sidecar, which opens where one was
        let mut app = crate::fixture::app();
        fail(&mut app);
        app.forget();
        assert_eq!((app.drafts["C2"].as_str(), app.last_open.as_deref()), ("still here?", Some("C2")));
        // and when the answer comes after one has left
        let mut app = crate::fixture::app();
        app.live = true;
        app.draft.push_str("on my way");
        app.send(false);
        let ask = app.outbox.pop().unwrap();
        app.sent(5, ask);
        app.go("C1");
        apply_line(&mut app, &line(r#"{"kind":"reply","id":5,"ok":false,"error":{"code":"offline","message":""}}"#));
        assert_eq!(app.drafts["C2"], "on my way");
    }

    #[test]
    fn slack_saying_slow_down_is_waited_out_and_asked_again() {
        let mut app = crate::fixture::app();
        app.due.clear();
        app.ask("pins", json!({"channel_id": "C2"}));
        let ask = app.outbox.pop().unwrap();
        app.sent(7, ask);
        apply_line(&mut app, &line(r#"{"kind":"reply","id":7,"ok":false,"error":{"code":"ratelimited","message":"","retry_after":1}}"#));
        assert!(app.outbox.is_empty() && app.wait().unwrap() <= Duration::from_secs(1));
        app.due[0].0 = Instant::now();
        app.tick();
        assert_eq!(app.outbox[0].cmd, "pins");
    }

    #[test]
    fn a_page_of_what_was_before_goes_before_and_the_newest_page_takes_away_what_is_gone() {
        let mut app = crate::fixture::app();
        let (count, first) = (app.messages.len(), app.messages[0].ts.clone());
        app.ask("history", json!({"channel_id": "C2", "before": first}));
        answer(&mut app, "history", json!({"channel_id": "C2", "has_more": false, "messages": [{"ts": "1765000000.0", "text": "older"}]}));
        assert_eq!((app.messages.len(), app.messages[0].text.as_str(), app.more), (count + 1, "older", false));
        // the last two again without the last but one of them
        let keep = [app.messages[count - 2].clone(), app.messages[count].clone()];
        app.reload();
        answer(&mut app, "history", json!({"channel_id": "C2", "has_more": true, "messages": keep}));
        assert_eq!(app.messages.len(), count);
        assert_eq!(app.messages[0].text, "older");
    }

    #[test]
    fn test_no_prefetch() {
        // docs/memory.md rule 2: one page per request, asked for when the top is reached, and
        // never asked for twice while the first is still out. a prefetch is a page nobody
        // scrolled to, and it is how a client that is meant to be lazy stops being one.
        let mut app = crate::fixture::app();
        app.state = SessionState::Live;
        app.loaded = true;
        app.more = true;
        let oldest = app
            .messages
            .iter()
            .find(|m| m.sending == Sending::Done)
            .map(|m| m.ts.clone())
            .expect("the fixture holds messages");

        app.page();

        let asked: Vec<String> = app.outbox.iter().map(|a| a.cmd.to_string()).collect();
        assert_eq!(asked, ["history"], "one page, and only because it is needed");
        assert_eq!(app.outbox[0].args["before"], oldest.as_str(), "from the oldest we hold");
        assert_eq!(app.outbox[0].args["limit"], 50, "fifty, the default page");
        assert!(app.paging, "and it waits for the answer");

        app.page();
        assert_eq!(app.outbox.len(), 1, "a second ask while the first is out is a prefetch: {asked:?}");

        app.paging = false;
        app.page();
        assert_eq!(app.outbox.len(), 2, "the page after that is asked for once the first has landed");
    }
}
