//! Turning protocol lines into UI state.
//!
//! This is the only place that reads a wire payload. Everything here is
//! defensive: a reply with a missing field leaves the UI as it was rather than
//! panicking, because the sidecar is a separate process with its own bugs.

use crate::app::{App, Presence, Row, RowKind, Section};
use oblak_protocol::{Event, Line, Reply};
use serde::Deserialize;

#[derive(Deserialize)]
struct SidebarChannel {
    id: String,
    name: String,
    #[serde(default)]
    kind: String,
    #[serde(default, deserialize_with = "lenient_u32")]
    unread: u32,
    #[serde(default, deserialize_with = "lenient_u32")]
    mention: u32,
    #[serde(default)]
    muted: bool,
    #[serde(default)]
    archived: bool,
    #[serde(default)]
    presence: String,
    // The person a DM row stands for, which the sidebar sends so a presence event can find its
    // row (review-log 515).
    #[serde(default)]
    user: String,
    // A read marker that arrives as something other than a string costs the divider
    // and nothing else, so it is read as a generic value.
    #[serde(default)]
    last_read: Option<serde_json::Value>,
    #[serde(default)]
    latest: Option<serde_json::Value>,
}

#[derive(Deserialize)]
struct SidebarSection {
    name: String,
    #[serde(default)]
    channel_ids: Vec<String>,
    #[serde(default)]
    collapsed: bool,
}

/// Who this workspace is signed in as, which the sidebar carries on every answer
/// (`me`). The client never sent `own_profile` for it because this was already here.
#[derive(Deserialize)]
struct SidebarMe {
    #[serde(default)]
    user_name: String,
    #[serde(default)]
    team_id: String,
    #[serde(default)]
    team_name: String,
}

#[derive(Deserialize)]
struct SidebarPayload {
    #[serde(default)]
    sections: Vec<SidebarSection>,
    #[serde(default)]
    channels: Vec<SidebarChannel>,
    #[serde(default)]
    me: Option<SidebarMe>,
}

#[derive(Deserialize)]
struct WireReaction {
    name: String,
    #[serde(default, deserialize_with = "lenient_u32")]
    count: u32,
    /// Who reacted. The row draws the reader's own reactions in `accent`, so this list is read
    /// for our own id rather than thrown away (ui-spec 10.3, review-log 403).
    #[serde(default)]
    users: Vec<String>,
}

#[derive(Deserialize)]
struct WireFile {
    // Both defaulted: a file entry missing its id is dropped by `files_of`, and one
    // missing id must not take the whole message with it.
    #[serde(default)]
    id: String,
    #[serde(default)]
    name: String,
    // The size and the mimetype are what a person weighs a file by before saving it, and
    // what a preview decides on. A size sent as a string is still a size.
    #[serde(default, deserialize_with = "lenient_u64")]
    size: u64,
    #[serde(default)]
    mimetype: String,
    #[serde(default, deserialize_with = "lenient_u64")]
    width: u64,
    #[serde(default, deserialize_with = "lenient_u64")]
    height: u64,
}

/// A small count that arrives as a string or a float is still a count. Found by the hostile
/// test above: `reply_count: "lots"` cost a whole message, name and all.
fn lenient_u32<'de, D: serde::Deserializer<'de>>(d: D) -> Result<u32, D::Error> {
    let v = serde_json::Value::deserialize(d)?;
    Ok(match v {
        serde_json::Value::Number(n) => n.as_u64().unwrap_or(0).min(u32::MAX as u64) as u32,
        serde_json::Value::String(s) => {
            s.trim().parse::<u64>().unwrap_or(0).min(u32::MAX as u64) as u32
        }
        _ => 0,
    })
}

/// A count Slack may send as a number, a float or a numeric string, which is the sidecar's
/// `rawInt64` read the other way. A size that cannot be read costs the size and not the file.
fn lenient_u64<'de, D: serde::Deserializer<'de>>(d: D) -> Result<u64, D::Error> {
    let v = serde_json::Value::deserialize(d)?;
    Ok(match v {
        serde_json::Value::Number(n) => n
            .as_u64()
            .unwrap_or_else(|| n.as_f64().unwrap_or(0.0).max(0.0) as u64),
        serde_json::Value::String(s) => s.trim().parse().unwrap_or(0),
        _ => 0,
    })
}

/// Read a list one item at a time, and read it off a generic value first so that a null, a
/// string or an object where a list belongs costs the list and nothing else.
///
/// This exists because `Vec<T>` decodes as a whole: one item that cannot be read fails the
/// whole vector, and every payload here is applied through `.ok()`, so a single hostile
/// message would silently cost a page of fifty. Dropping only the item that cannot be read is
/// the difference between one missing line and a channel that looks empty.
fn per_item<'de, D, T>(d: D) -> Result<Vec<T>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: serde::de::DeserializeOwned,
{
    let raw = serde_json::Value::deserialize(d)?;
    Ok(match raw {
        serde_json::Value::Array(items) => items
            .into_iter()
            .filter_map(|v| serde_json::from_value::<T>(v).ok())
            .collect(),
        _ => Vec::new(),
    })
}

/// A link preview or a bot card as the sidecar sends it (`runtime.go:154`): already flattened, with
/// the GUI-only parts (fields, buttons, colours) dropped on its side.
#[derive(Deserialize)]
struct WireCard {
    #[serde(default)]
    title: String,
    #[serde(default)]
    link: String,
    #[serde(default)]
    text: String,
    #[serde(default)]
    service: String,
}

#[derive(Deserialize)]
struct WireMessage {
    ts: String,
    #[serde(default)]
    user_id: Option<String>,
    #[serde(default)]
    text: String,
    #[serde(default)]
    thread_ts: Option<String>,
    #[serde(default, deserialize_with = "lenient_u32")]
    reply_count: u32,
    // the sidecar's name for it. read under our own, a message deleted before its page was loaded came in
    // as one with no words (review-log 714).
    #[serde(default, rename = "deleted")]
    is_deleted: bool,
    #[serde(default)]
    is_system: bool,
    #[serde(default)]
    edited_ts: Option<String>,
    #[serde(default, deserialize_with = "per_item")]
    reactions: Vec<WireReaction>,
    #[serde(default, deserialize_with = "per_item")]
    files: Vec<WireFile>,
    /// How many of the message's blocks are interactive (`runtime.go`, review-log 393). A sidecar
    /// that does not send it costs the count and not the message.
    #[serde(default, deserialize_with = "lenient_u32")]
    blocks: u32,
    /// Link previews and bot cards. A card missing every field costs itself and not the message,
    /// and a message with none carries no field at all.
    #[serde(default, deserialize_with = "per_item")]
    cards: Vec<WireCard>,
}

/// One file in a files search answer: `{id, name, mimetype, bytes, permalink, thread_ts}`
/// (`runtime.go:2775`), of which the pane draws the name and the size.
#[derive(Deserialize)]
struct WireFileHit {
    #[serde(default)]
    id: String,
    #[serde(default)]
    name: String,
    #[serde(default, deserialize_with = "lenient_u64")]
    bytes: u64,
}

#[derive(Deserialize)]
struct FilesSearchPayload {
    #[serde(default)]
    query: String,
    #[serde(default)]
    total: u64,
    #[serde(default)]
    files: Vec<WireFileHit>,
}

/// One result in a search answer: `{channel_id, channel_name, ts, text, user_id,
/// permalink, thread_ts}`, of which the pane draws the first five.
#[derive(Deserialize)]
struct SearchResult {
    #[serde(default)]
    channel_id: String,
    #[serde(default)]
    channel_name: String,
    #[serde(default)]
    user_id: Option<String>,
    #[serde(default)]
    ts: String,
    #[serde(default)]
    text: String,
}

#[derive(Deserialize)]
struct SearchPayload {
    #[serde(default)]
    query: String,
    #[serde(default)]
    page: u64,
    #[serde(default)]
    total: u64,
    #[serde(default)]
    results: Vec<SearchResult>,
}

/// `thread` answers `{channel_id, root_ts, replies[], participants[], next_cursor}`,
/// the root first. The pane draws the replies and the header says who is in it.
#[derive(Deserialize)]
struct ThreadPayload {
    #[serde(default)]
    channel_id: String,
    #[serde(default)]
    root_ts: String,
    #[serde(default, deserialize_with = "per_item")]
    replies: Vec<WireMessage>,
    #[serde(default)]
    participants: Vec<String>,
}

/// The `session` command answers the stored workspaces. A UI that has never been told
/// about them cannot connect, which is why boot asks for this before anything else.
#[derive(Deserialize)]
struct SessionRecord {
    #[serde(default)]
    team_id: String,
    #[serde(default)]
    team_name: String,
}

#[derive(Deserialize)]
struct SessionsPayload {
    #[serde(default)]
    sessions: Vec<SessionRecord>,
    /// Records on disk that would not open. Without this the list is just empty, and a person
    /// cannot tell "never signed in" from "signed in, and the record will not open" - the sidecar
    /// counts them (review-log 326) and this is where the count is said out loud.
    #[serde(default, deserialize_with = "lenient_u32")]
    unreadable: u32,
}

/// conversation_open answers the header and the first page together, which is what a
/// UI gets when somebody opens a channel: `{channel, messages[], next_cursor,
/// reached_start}`, and a `channel_error` when only the header failed.
#[derive(Deserialize)]
struct OpenChannel {
    id: String,
    // Read as generic values and parsed by hand: a count that arrives as a string is
    // still a count, and one that arrives as something else must cost that count and
    // not the whole open reply.
    #[serde(default)]
    pins: Option<serde_json::Value>,
    #[serde(default)]
    bookmarks: Option<serde_json::Value>,
    #[serde(default)]
    topic: Option<serde_json::Value>,
    // How many people are in it, read the same way as the counts: a member count that arrives
    // as a string is still a member count.
    #[serde(default)]
    members: Option<serde_json::Value>,
    // what a row needs, for a channel the sidebar does not list (review-log 698).
    #[serde(default)]
    name: Option<serde_json::Value>,
    #[serde(default)]
    user: Option<serde_json::Value>,
    #[serde(default)]
    kind: Option<serde_json::Value>,
    #[serde(default)]
    member: Option<serde_json::Value>,
    #[serde(default)]
    archived: Option<serde_json::Value>,
}

impl OpenChannel {
    /// a row for a channel the sidebar does not list. a dm has no name here when the sidecar does not
    /// know its person yet: the id stands in for one until `name_dms` finds it (review-log 706).
    fn row(&self) -> Row {
        let text = |v: &Option<serde_json::Value>| {
            v.as_ref()
                .and_then(|v| v.as_str())
                .unwrap_or_default()
                .to_string()
        };
        let flag = |v: &Option<serde_json::Value>| v.as_ref().and_then(|v| v.as_bool());
        let name = text(&self.name);
        Row {
            id: self.id.clone(),
            name: if name.is_empty() {
                self.id.clone()
            } else {
                name
            },
            user: text(&self.user),
            kind: kind_of(&text(&self.kind)),
            unread: 0,
            mention: 0,
            muted: false,
            presence: Presence::Unknown,
            last_read: String::new(),
            latest: String::new(),
            member: flag(&self.member).unwrap_or(true),
            archived: flag(&self.archived).unwrap_or(false),
        }
    }
}

/// The kind of a row, from the word the sidecar uses for it.
fn kind_of(kind: &str) -> RowKind {
    match kind {
        "private" => RowKind::Private,
        "dm" => RowKind::Dm,
        "group_dm" => RowKind::GroupDm,
        _ => RowKind::Channel,
    }
}

/// A count from the header, or -1 when it is missing or is not a number at all.
fn count_of(v: &Option<serde_json::Value>) -> i64 {
    match v {
        Some(serde_json::Value::Number(n)) => n.as_i64().unwrap_or(-1),
        Some(serde_json::Value::String(s)) => s.trim().parse().unwrap_or(-1),
        _ => -1,
    }
}

#[derive(Deserialize)]
struct OpenPayload {
    channel: Option<OpenChannel>,
    #[serde(default, deserialize_with = "per_item")]
    messages: Vec<WireMessage>,
    /// Whether the page starts where the channel does. A generic value, so that an odd one costs this and
    /// not the page (review-log 716).
    #[serde(default)]
    reached_start: Option<serde_json::Value>,
}

#[derive(Deserialize)]
struct HistoryPayload {
    channel_id: String,
    #[serde(default, deserialize_with = "per_item")]
    messages: Vec<WireMessage>,
    /// Where the next older page starts, and whether this one was the start of the
    /// channel. Both are read off a generic value: the sidecar sends "" for "no more",
    /// and a null must not cost the whole page.
    #[serde(default)]
    next_cursor: Option<serde_json::Value>,
    #[serde(default)]
    reached_start: bool,
}

/// The pins reply. Each row is read field by field off a generic value, so a pin with
/// a count where a ts belongs costs that pin and not the list.
#[derive(serde::Deserialize)]
struct PinsPayload {
    #[serde(default)]
    pins: Vec<serde_json::Value>,
}

/// `connect_all`'s answer: which workspaces are live now and which are not, and why. The
/// status line says both, because "connected" with three silent failures is a lie.
fn apply_connect_all(app: &mut App, data: &serde_json::Value) {
    let connected = data
        .get("connected")
        .and_then(|v| v.as_array())
        .map(|a| a.len())
        .unwrap_or(0);
    let failed = data
        .get("failed")
        .and_then(|v| v.as_object())
        .map(|o| o.len())
        .unwrap_or(0);
    // A record that will not open is a workspace that was never attempted, so it is said beside
    // the two counts rather than folded into either of them (review-log 328 reports it).
    let unreadable = data.get("unreadable").and_then(|v| v.as_u64()).unwrap_or(0);
    let tail = match unreadable {
        0 => String::new(),
        1 => " · a stored workspace could not be read".to_string(),
        n => format!(" · {} stored workspaces could not be read", n),
    };
    app.status = match (connected, failed) {
        (0, 0) => format!("no workspace sessions to connect{}", tail),
        (n, 0) => format!("connected {} workspaces{}", n, tail),
        (0, m) => format!("none connected, {} failed{}", m, tail),
        (n, m) => format!("connected {}, {} failed{}", n, m, tail),
    };
}

/// The workspace's user groups: id, handle and name, kept for the mention list. A group
/// with no handle is dropped, because a mention of it could not be typed.
fn apply_usergroups(app: &mut App, data: &serde_json::Value) {
    app.groups = data
        .get("usergroups")
        .and_then(|v| v.as_array())
        .map(|rows| {
            rows.iter()
                .filter_map(|r| {
                    let id = r.get("id").and_then(|v| v.as_str()).unwrap_or("");
                    let handle = r.get("handle").and_then(|v| v.as_str()).unwrap_or("");
                    if handle.is_empty() {
                        return None;
                    }
                    let name = r.get("name").and_then(|v| v.as_str()).unwrap_or(handle);
                    Some((id.to_string(), handle.to_string(), name.to_string()))
                })
                .collect()
        })
        .unwrap_or_default();
}

/// The directory: {people[], next_cursor}, the workspace's people for a mention. Only
/// the first page is kept: a mention list is narrowed by typing, not paged.
fn apply_directory(app: &mut App, data: &serde_json::Value) {
    app.directory = data
        .get("people")
        .and_then(|v| v.as_array())
        .map(|rows| {
            rows.iter()
                .filter_map(|r| {
                    let id = r.get("id").and_then(|v| v.as_str())?;
                    let name = r
                        .get("display_name")
                        .and_then(|v| v.as_str())
                        .filter(|n| !n.is_empty())
                        .or_else(|| r.get("real_name").and_then(|v| v.as_str()))
                        .unwrap_or(id);
                    Some((id.to_string(), name.to_string()))
                })
                .collect()
        })
        .unwrap_or_default();
    if app.directory.is_empty() {
        app.status = "nobody in the directory".into();
    }
}

/// The reaction detail: {channel_id, ts, reactions[]{name, count, users[]}}. The names
/// are already resolved by the sidecar; an emoji with no people still lists, because the
/// count is the thing that says somebody reacted.
fn apply_reactions_detail(app: &mut App, data: &serde_json::Value) {
    app.reactions_detail = data
        .get("reactions")
        .and_then(|v| v.as_array())
        .map(|rows| {
            rows.iter()
                .filter_map(|r| {
                    let name = r.get("name").and_then(|v| v.as_str())?;
                    if name.is_empty() {
                        return None;
                    }
                    let people = r
                        .get("users")
                        .and_then(|v| v.as_array())
                        .map(|users| {
                            users
                                .iter()
                                .filter_map(|u| u.as_str().map(|s| s.to_string()))
                                .collect()
                        })
                        .unwrap_or_default();
                    Some((name.to_string(), people))
                })
                .collect()
        })
        .unwrap_or_default();
    app.reactions_open = true;
    app.reactions_asked = true;
    if app.reactions_detail.is_empty() {
        app.status = "nobody reacted to this message".into();
    }
}

/// The channel browser's page: {channels[], next_cursor}. A second page is appended
/// to what is on screen; the first one replaces it.
fn apply_browse(app: &mut App, data: &serde_json::Value) {
    let flag =
        |v: &serde_json::Value, key: &str| v.get(key).and_then(|x| x.as_bool()).unwrap_or(false);
    let rows: Vec<crate::app::BrowseRow> = data
        .get("channels")
        .and_then(|v| v.as_array())
        .map(|rows| {
            rows.iter()
                .filter_map(|r| {
                    let id = r.get("id").and_then(|v| v.as_str())?;
                    if id.is_empty() {
                        return None;
                    }
                    Some(crate::app::BrowseRow {
                        id: id.to_string(),
                        name: r
                            .get("name")
                            .and_then(|v| v.as_str())
                            .unwrap_or_default()
                            .to_string(),
                        member: flag(r, "member"),
                        archived: flag(r, "archived"),
                        members: r.get("members").and_then(|v| v.as_i64()).unwrap_or(0),
                        topic: r
                            .get("topic")
                            .and_then(|v| v.as_str())
                            .unwrap_or_default()
                            .to_string(),
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    app.browse_next = data
        .get("next_cursor")
        .and_then(|v| v.as_str())
        .unwrap_or_default()
        .to_string();
    if app.browse_more {
        app.browse.extend(rows);
    } else {
        app.browse = rows;
        app.browse_cursor = 0;
    }
    app.browse_more = false;
    app.browse_open = true;
    app.browse_asked = true;
    if app.browse.is_empty() {
        app.status = "no channels came back".into();
    }
}

/// 10.21's page: {files[], next_cursor?}. A second page is appended to what is on screen; the
/// first one replaces it. A row without an id is not a file and is dropped, the way the browser
/// drops a channel without one.
fn apply_files(app: &mut App, data: &serde_json::Value) {
    let rows: Vec<crate::app::ChannelFile> = data
        .get("files")
        .and_then(|v| v.as_array())
        .map(|rows| {
            rows.iter()
                .filter_map(|r| {
                    let id = r.get("id").and_then(|v| v.as_str()).unwrap_or_default();
                    if id.is_empty() {
                        return None;
                    }
                    Some(crate::app::ChannelFile {
                        id: id.to_string(),
                        name: r
                            .get("name")
                            .and_then(|v| v.as_str())
                            .unwrap_or_default()
                            .to_string(),
                        bytes: r.get("bytes").and_then(|v| v.as_u64()).unwrap_or(0),
                        user_id: r
                            .get("user_id")
                            .and_then(|v| v.as_str())
                            .unwrap_or_default()
                            .to_string(),
                        created: r.get("created").and_then(|v| v.as_i64()).unwrap_or(0),
                        permalink: r
                            .get("permalink")
                            .and_then(|v| v.as_str())
                            .unwrap_or_default()
                            .to_string(),
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    app.files_next = data
        .get("next_cursor")
        .and_then(|v| v.as_str())
        .unwrap_or_default()
        .to_string();
    if app.files_more {
        app.files.extend(rows);
    } else {
        app.files = rows;
        app.files_cursor = 0;
    }
    app.files_more = false;
    app.files_loading = false;
    app.files_error = None;
    app.files_open = true;
    app.files_asked = true;
}

/// The mark-all-read reply: what was marked, what the cap left out, and what Slack
/// refused. All three are said, because a silent skip reads as success.
fn apply_mark_all_read(app: &mut App, data: &serde_json::Value) {
    let len = |key: &str| {
        data.get(key)
            .and_then(|v| v.as_array())
            .map(|a| a.len())
            .unwrap_or(0)
    };
    let marked = len("marked");
    let skipped = len("skipped");
    let failed = len("failed");
    app.status = format!(
        "marked {} · skipped {} · failed {}",
        marked, skipped, failed
    );
    // The badges come from the sidebar, so it has to be asked again for the change to
    // show.
    app.sidebar_wanted = true;
}

/// Whether a line names a workspace other than the one the client is in. Only a switch the person
/// made changes that one, so such a line may not. A line that names none, or a client that has none
/// yet, is not elsewhere (review-log 697).
fn elsewhere(app: &App, team: &str) -> bool {
    !team.is_empty() && !app.team_id.is_empty() && app.team_id != team
}

/// The workspace an event names, or nothing.
fn team_of(data: &serde_json::Value) -> &str {
    data.get("team_id")
        .and_then(|v| v.as_str())
        .unwrap_or_default()
}

/// The workspace an answer is about: the one on its line, or for a sidecar from before that was sent,
/// the one a diagnostics or a sidebar answer has always had inside.
fn team_answered<'a>(on_line: &'a str, data: &'a serde_json::Value) -> &'a str {
    let me = data.get("me").map(team_of).unwrap_or_default();
    [on_line, team_of(data), me]
        .into_iter()
        .find(|team| !team.is_empty())
        .unwrap_or_default()
}

/// Whether an answer is good in any workspace: what the process says of itself and of what it has
/// stored, a file or a link he asked to take with him, and a plain yes. None of them fills a pane with
/// what is in a workspace.
fn good_anywhere(data: &serde_json::Value) -> bool {
    let has = |key: &str| data.get(key).is_some();
    [
        "accepted",
        "path",
        "permalink",
        "sessions",
        "workspaces",
        "forgotten",
    ]
    .into_iter()
    .any(has)
        || (has("protocol") && team_of(data).is_empty())
        || data.get("connected").is_some_and(|v| v.is_array())
}

/// Whether an answer may fill the pane. One that names a workspace may when it is this one. One that
/// names none can only be this one's while the connection carries no other; when it carries another
/// there is nothing to tell them apart by, and a wrong page is worse than none, so it may not
/// (review-log 719).
fn answers_here(app: &App, team: &str) -> bool {
    if team.is_empty() {
        !app.carries_others()
    } else {
        !elsewhere(app, team)
    }
}

/// Whether an event deletes a message. slack's own delete frame reaches here as a change with this
/// subtype (review-log 705).
fn is_delete(event: &str, data: &serde_json::Value) -> bool {
    let sub = data.get("subtype").and_then(|v| v.as_str());
    event == "message_deleted" || (event == "message_changed" && sub == Some("message_deleted"))
}

/// A workspace forgotten: the stored session is gone, the store is not, and the client says both
/// rather than showing a blank pane (10.15).
fn apply_forgotten(app: &mut App, team: &str) {
    app.sign_out_armed = false;
    // the sidecar closed it before it answered, so the connection does not carry it now.
    app.teams.retain(|t| t != team);
    // the person may have switched before the answer came, and the workspace they are in now is not
    // the one signed out of (review-log 697).
    if !elsewhere(app, team) {
        app.state = oblak_protocol::SessionState::Dead;
        // its rows stay on screen, so the client is still in it until a sidecar that starts again says
        // what is stored (review-log 707).
        app.signed_out = Some(team.to_string());
    }
    app.status = format!("signed out of {}; the history stays", team);
}

/// The workspace's own emoji: {emoji: {name: url}}. Loaded once and kept; a workspace that
/// refuses the list has none, and 10.6 asks for that to be silent rather than an error.
fn apply_emoji(app: &mut App, data: &serde_json::Value) {
    app.emoji_asked = true;
    app.custom_emoji = data
        .get("emoji")
        .and_then(|v| v.as_object())
        .map(|table| {
            table
                .iter()
                .filter(|(name, _)| !name.is_empty())
                .map(|(name, url)| (name.clone(), url.as_str().unwrap_or_default().to_string()))
                .collect()
        })
        .unwrap_or_default();
}

/// The activity reply: {channels[], unread_channels, mentions, threads[], stale}. The
/// counts can be the last thing Slack said rather than the truth right now, and the
/// reply says which, so the view can say it too.
fn apply_activity(app: &mut App, data: &serde_json::Value) {
    let num = |v: Option<&serde_json::Value>| -> u32 {
        match v {
            Some(serde_json::Value::Number(n)) => n.as_u64().unwrap_or(0) as u32,
            Some(serde_json::Value::String(s)) => s.trim().parse().unwrap_or(0),
            _ => 0,
        }
    };
    app.activity = data
        .get("channels")
        .and_then(|v| v.as_array())
        .map(|rows| {
            rows.iter()
                .filter_map(|r| {
                    let id = r.get("channel_id").and_then(|v| v.as_str())?;
                    if id.is_empty() {
                        return None;
                    }
                    Some(crate::app::ActivityRow {
                        kind: crate::app::ActivityKind::Unread,
                        channel_id: id.to_string(),
                        channel_name: String::new(),
                        mentions: num(r.get("mentions")),
                        muted: r.get("muted").and_then(|v| v.as_bool()).unwrap_or(false),
                        last_read: r
                            .get("last_read")
                            .and_then(|v| v.as_str())
                            .unwrap_or_default()
                            .to_string(),
                        root_ts: String::new(),
                        last_ts: String::new(),
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    // The threads being followed are rows of their own: a thread is opened, not expanded, and
    // it has no unread count of its own. The sidecar sends channel, root and the newest reply.
    let threads = data
        .get("threads")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();
    app.activity.extend(threads.iter().filter_map(|r| {
        let id = r.get("channel_id").and_then(|v| v.as_str())?;
        let root = r
            .get("root_ts")
            .and_then(|v| v.as_str())
            .unwrap_or_default();
        if id.is_empty() || root.is_empty() {
            return None;
        }
        Some(crate::app::ActivityRow {
            kind: crate::app::ActivityKind::Thread,
            channel_id: id.to_string(),
            channel_name: r
                .get("channel_name")
                .and_then(|v| v.as_str())
                .unwrap_or_default()
                .to_string(),
            mentions: 0,
            muted: false,
            last_read: String::new(),
            root_ts: root.to_string(),
            last_ts: r
                .get("last_ts")
                .and_then(|v| v.as_str())
                .unwrap_or_default()
                .to_string(),
        })
    }));
    app.activity_stale = data.get("stale").and_then(|v| v.as_bool()).unwrap_or(false);
    // The two totals the reply carries and the header draws: channels Slack calls unread, and the
    // mentions in them. They are Slack's counts, not the length of the list this pane built.
    app.activity_unreads = num(data.get("unread_channels"));
    app.activity_mentions = num(data.get("mentions"));
    app.activity_open = true;
    app.activity_loaded = true;
    app.activity_asked = true;
    // The answer is the proof that the question was asked: a header that says the count is not
    // known while the rows are on screen is the pane contradicting itself, and it is what a
    // replay of this reply looks like when only the request path sets the flag.
    app.activity_cursor = 0;
    if app.activity.is_empty() {
        app.status = "nothing unread".into();
    }
}

/// The cloud drafts reply: {drafts[], available, error?}. A workspace whose drafts
/// call was refused says so with the code instead of looking like no drafts.
#[derive(serde::Deserialize)]
struct DraftsPayload {
    #[serde(default)]
    drafts: Vec<serde_json::Value>,
    #[serde(default = "yes")]
    available: bool,
}

fn yes() -> bool {
    true
}

fn apply_cloud_drafts(app: &mut App, payload: DraftsPayload, data: &serde_json::Value) {
    if !payload.available {
        let code = data
            .get("error")
            .and_then(|v| v.as_str())
            .unwrap_or("unknown");
        app.status = format!("cloud drafts unavailable ({})", code);
        return;
    }
    let field = |v: &serde_json::Value, key: &str| {
        v.get(key)
            .and_then(|x| x.as_str())
            .unwrap_or_default()
            .to_string()
    };
    app.cloud_drafts = payload
        .drafts
        .iter()
        .map(|v| (field(v, "id"), field(v, "channel_id"), field(v, "text")))
        .filter(|(id, channel, _)| !id.is_empty() && !channel.is_empty())
        .collect();
    app.cloud_replies = payload
        .drafts
        .iter()
        .filter(|v| !field(v, "thread_ts").is_empty())
        .map(|v| field(v, "id"))
        .collect();
    // `D` asked for the list, so the list is what it gets. Otherwise the reply is the
    // restore path and only fills an empty composer.
    if app.drafts_pane_wanted {
        app.drafts_pane_wanted = false;
        app.drafts_open = true;
        app.draft_cursor = 0;
        if app.cloud_drafts.is_empty() {
            app.status = "no drafts".into();
        }
        return;
    }
    // A draft is worth more than an empty composer: it is what the user last typed
    // here on another machine. It never overwrites something already typed.
    let open = app
        .open_channel
        .and_then(|i| app.rows.get(i).map(|r| r.id.clone()));
    if let Some(channel) = open {
        // an empty reply is not an empty message to the channel (review-log 698).
        if app.draft.is_empty() && app.words_are_the_channels() {
            if let Some((_, text)) = app.cloud_draft(&channel) {
                app.draft = text;
                app.status = "cloud draft restored".into();
            }
        }
    }
}

/// The people reply: a page's senders, each row the same shape as the person card.
#[derive(serde::Deserialize)]
struct PeoplePayload {
    #[serde(default)]
    people: Vec<serde_json::Value>,
}

fn apply_people(app: &mut App, payload: PeoplePayload) {
    for row in &payload.people {
        let id = row.get("id").and_then(|v| v.as_str()).unwrap_or_default();
        let name = row
            .get("display_name")
            .and_then(|v| v.as_str())
            .filter(|n| !n.is_empty())
            .or_else(|| row.get("real_name").and_then(|v| v.as_str()))
            .unwrap_or_default();
        if id.is_empty() {
            continue;
        }
        match app.names.iter_mut().find(|(known, _)| known == id) {
            Some((_, slot)) => *slot = name.to_string(),
            None => app.names.push((id.to_string(), name.to_string())),
        }
    }
    app.name_dms();
    // `names_wanted` is the loop's to clear, when it asks: cleared here, a thread page read just before
    // this reply lost its own ask.
}

/// The person reply. Read field by field off the generic value for the same reason as
/// the others: a title sent as a number costs the title and not the card.
fn apply_person(app: &mut App, data: &serde_json::Value) {
    // An answer for a card nobody is looking at any more is dropped: the pane is opened by the key
    // that asks, so a closed pane means the person has moved on (review-log 678).
    if !app.person_open {
        return;
    }
    let field = |key: &str| {
        data.get(key)
            .and_then(|v| v.as_str())
            .unwrap_or_default()
            .to_string()
    };
    let flag = |key: &str| data.get(key).and_then(|v| v.as_bool()).unwrap_or(false);
    // a status can be an emoji and no words, and the card drew nothing for one. a workspace's own
    // emoji has no glyph and keeps its `:name:`.
    let emoji = field("status_emoji");
    let mark = crate::app::emoji_by_name(emoji.trim_matches(':')).unwrap_or(&emoji);
    let status = format!("{} {}", mark, field("status_text"));
    app.person = Some(crate::app::Person {
        id: field("id"),
        display_name: field("display_name"),
        real_name: field("real_name"),
        title: field("title"),
        email: field("email"),
        timezone: field("timezone"),
        status: status.trim().to_string(),
        is_bot: flag("is_bot"),
        deleted: flag("deleted"),
    });
    app.person_open = true;
    app.person_asked = true;
}

/// The bookmarks reply, read the same way as the pins one: field by field off a
/// generic value, so a wrong type costs its own row and not the list.
#[derive(serde::Deserialize)]
struct BookmarksPayload {
    #[serde(default)]
    bookmarks: Vec<serde_json::Value>,
}

fn apply_bookmarks(app: &mut App, payload: BookmarksPayload) {
    let field = |v: &serde_json::Value, key: &str| {
        v.get(key)
            .and_then(|x| x.as_str())
            .unwrap_or_default()
            .to_string()
    };
    // The pane is opened by the key that asks, so a closed pane means the person has moved on and
    // the answer is dropped rather than reopening it (review-log 678).
    if !app.bookmarks_open {
        return;
    }
    app.bookmarks = payload
        .bookmarks
        .iter()
        .map(|v| crate::app::Bookmark {
            title: field(v, "title"),
            link: field(v, "link"),
            kind: field(v, "type"),
        })
        .filter(|b| !b.title.is_empty() || !b.link.is_empty())
        .collect();
    app.bookmarks_loaded = true;
    app.bookmarks_open = true;
    // an empty answer is said in the box, which is open here, and nowhere else (6, review-log 747).
    app.bookmark_cursor = 0;
}

fn apply_pins(app: &mut App, payload: PinsPayload) {
    let field = |v: &serde_json::Value, key: &str| {
        v.get(key)
            .and_then(|x| x.as_str())
            .unwrap_or_default()
            .to_string()
    };
    // Same rule as the bookmarks pane: the key opens it, so a closed pane drops the answer
    // (review-log 678).
    if !app.pins_open {
        return;
    }
    app.pins = payload
        .pins
        .iter()
        .map(|v| crate::app::Pin {
            ts: field(v, "ts"),
            text: field(v, "text"),
            user_id: field(v, "user_id"),
        })
        .filter(|p| !p.ts.is_empty())
        .collect();
    app.pins_loaded = true;
    app.pins_open = true;
    // said in the box alone when it is empty, as the bookmarks are (review-log 747).
    app.pin_cursor = 0;
}

/// Apply one line. Unknown events are ignored on purpose: a newer sidecar must
/// not break an older UI.
/// The workspaces the sidecar holds. A row with no team id is dropped rather than drawn:
/// every command needs the id, so a row without one is a row that cannot be opened.
fn apply_workspaces(app: &mut App, list: &[serde_json::Value]) {
    let mut out: Vec<crate::app::Workspace> = Vec::new();
    for row in list {
        let team_id = row
            .get("team_id")
            .and_then(|v| v.as_str())
            .unwrap_or_default()
            .to_string();
        if team_id.is_empty() {
            continue;
        }
        out.push(crate::app::Workspace {
            name: row
                .get("team_name")
                .and_then(|v| v.as_str())
                .unwrap_or_default()
                .to_string(),
            domain: row
                .get("team_domain")
                .and_then(|v| v.as_str())
                .unwrap_or_default()
                .to_string(),
            user: row
                .get("user_name")
                .and_then(|v| v.as_str())
                .unwrap_or_default()
                .to_string(),
            state: row
                .get("state")
                .and_then(|v| v.as_str())
                .unwrap_or_default()
                .to_string(),
            team_id,
        });
    }
    app.workspaces = out;
    app.workspaces_answered = true;
}

/// The sidecar's own report, as label/value rows in a fixed order so the pane reads the
/// same every time. A field that is missing or of another type costs its own row, never
/// the pane: that is the whole point of a diagnostics screen.
fn apply_diagnostics(app: &mut App, data: &serde_json::Value) {
    let show = |v: &serde_json::Value| -> String {
        if let Some(b) = v.as_bool() {
            return if b { "yes".into() } else { "no".into() };
        }
        if let Some(s) = v.as_str() {
            return s.to_string();
        }
        if v.is_number() {
            return v.to_string();
        }
        if v.is_null() {
            return "-".into();
        }
        // An object or array is summarised rather than dropped, so a field we have not
        // learned yet still says something.
        format!("{} fields", v.as_object().map(|o| o.len()).unwrap_or(0))
    };
    let mut rows: Vec<(String, String)> = Vec::new();
    // 10.16 asks for the last 20 errors with codes, not only the newest one. The sidecar keeps
    // the ring and sends it; each entry gets its own row so the label column says what it is and
    // `y` copies the lot. The ring's front is the error the single row used to carry, so when the
    // ring is here that row would say it twice (review-log 480).
    let errors = data.get("errors").and_then(|v| v.as_array());
    let has_errors = errors.map(|a| !a.is_empty()).unwrap_or(false);
    // The keys are the sidecar's own, from `runtime.go`'s `diagnostics`: `page_cache` and
    // `followed_threads`, not `pages` and `threads`. The pane read the wrong two names and drew
    // neither row for as long as it has existed, which a fixed row list hides completely - the
    // pane simply looks shorter (review-log 412).
    for (label, key) in [
        ("sidecar", "sidecar"),
        ("protocol", "protocol"),
        ("state", "state"),
        ("socket", "socket"),
        ("connected", "connected"),
        ("user", "user_name"),
        ("session record", "session_record"),
        ("pages", "page_cache"),
        ("page messages", "page_messages"),
        ("threads", "followed_threads"),
        ("rss", "rss_sidecar"),
        ("cache", "cache"),
        ("last error", "last_error"),
    ] {
        if let Some(v) = data.get(key) {
            if key == "last_error" && has_errors {
                continue;
            }
            // 10.16 asks for the RSS of both processes. The sidecar sends its own in kilobytes, and
            // the row says so: a bare `18432` is a number nobody can size (review-log 482).
            if key == "rss_sidecar" {
                if let Some(kb) = v.as_u64() {
                    rows.push((label.to_string(), format!("{} KB", kb)));
                }
                continue;
            }
            rows.push((label.to_string(), show(v)));
        }
    }
    if let Some(list) = errors {
        for e in list {
            let code = e.get("code").and_then(|v| v.as_str()).unwrap_or("-");
            let msg = e.get("message").and_then(|v| v.as_str()).unwrap_or("");
            rows.push(("error".to_string(), format!("{} · {}", code, msg)));
        }
    }
    app.diag = rows;
}

/// A page of channel member ids. The sidecar sends ids and no names, because the sidebar
/// has already given the client the names it draws; an id that arrived as something other
/// than a string is dropped rather than drawn as a blank row.
fn apply_members(app: &mut App, data: &serde_json::Value) {
    let mut ids: Vec<String> = Vec::new();
    if let Some(list) = data.get("members").and_then(|v| v.as_array()) {
        for v in list {
            if let Some(id) = v.as_str() {
                if !id.is_empty() {
                    ids.push(id.to_string());
                }
            }
        }
    }
    // The first page replaces the list; a page asked for with a cursor is added to it.
    if app.members_paging {
        app.members.extend(ids);
    } else {
        app.members = ids;
    }
    app.members_paging = false;
    // An empty or missing cursor is the end of the list, which is a real answer.
    app.members_next = data
        .get("next_cursor")
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string());
    app.members_open = true;
    // The list can come back shorter than the cursor: a kick is followed by a fresh page,
    // and a cursor past the end would draw nothing lit and kick nothing.
    if app.members_cursor >= app.members.len() {
        app.members_cursor = app.members.len().saturating_sub(1);
    }
}

/// The channel's own details, as label/value rows in a fixed order so the pane reads the
/// same every time. Same rule as the diagnostics pane: a field that is missing or of
/// another type costs its own row, never the pane. An empty topic is a real answer - the
/// channel has none - so it says `-` rather than leaving a blank line.
fn apply_channel_info(app: &mut App, data: &serde_json::Value) {
    let show = |v: &serde_json::Value| -> String {
        if let Some(b) = v.as_bool() {
            return if b { "yes".into() } else { "no".into() };
        }
        if let Some(s) = v.as_str() {
            return if s.trim().is_empty() {
                "-".into()
            } else {
                s.to_string()
            };
        }
        if v.is_number() {
            return v.to_string();
        }
        "-".into()
    };
    let mut rows: Vec<(String, String)> = Vec::new();
    for (label, key) in [
        ("channel", "name"),
        ("kind", "kind"),
        ("members", "members"),
        ("topic", "topic"),
        ("purpose", "purpose"),
        ("pins", "pins"),
        ("bookmarks", "bookmarks"),
        ("archived", "archived"),
        ("private", "private"),
    ] {
        if let Some(v) = data.get(key) {
            rows.push((label.to_string(), show(v)));
        }
    }
    app.info = rows;
}

/// Slack's do-not-disturb answer: whether a snooze is on and how long is left. Seconds
/// become whole minutes rounded up, because a row that says "0m left" while the snooze
/// still holds is the kind of small lie a person notices.
fn apply_dnd(app: &mut App, data: &serde_json::Value) {
    let on = data
        .get("snooze")
        .and_then(|v| v.as_bool())
        .or_else(|| data.get("enabled").and_then(|v| v.as_bool()))
        .unwrap_or(false);
    let secs = data
        .get("snooze_remaining")
        .and_then(|v| v.as_i64())
        .unwrap_or(0);
    app.dnd_on = on;
    app.dnd_minutes_left = if on && secs > 0 { (secs + 59) / 60 } else { 0 };
    app.status = if on {
        format!("do not disturb on, {}m left", app.dnd_minutes_left)
    } else {
        "do not disturb off".into()
    };
}

/// The workspace's own preferences. The names are Slack's and there are many of them, most of
/// which are not a switch; the client keeps the booleans whose name says notification and leaves
/// the rest where they are, because a row it cannot draw honestly is worse than no row
/// (review-log 374).
fn apply_prefs(app: &mut App, data: &serde_json::Value) {
    let Some(map) = data.get("prefs").and_then(|v| v.as_object()) else {
        return;
    };
    let mut rows: Vec<(String, bool)> = Vec::new();
    for (name, value) in map {
        if !name.to_ascii_lowercase().contains("notif") {
            continue;
        }
        if let Some(on) = value.as_bool() {
            rows.push((name.clone(), on));
        }
    }
    rows.sort_by(|a, b| a.0.cmp(&b.0));
    app.prefs = rows;
}

/// The presence answer for our own account, out of a map of ids. Only our own id is read:
/// the rest of the map is whoever the sidebar is drawing. A value that is not a bare
/// string is looked into once, because Slack has sent both shapes.
fn apply_own_presence(app: &mut App, data: &serde_json::Value) {
    if app.self_id.is_empty() {
        return;
    }
    let Some(map) = data.get("presence").and_then(|v| v.as_object()) else {
        return;
    };
    let state = map.get(&app.self_id).and_then(|v| {
        v.as_str().map(|s| s.to_string()).or_else(|| {
            v.get("presence")
                .and_then(|p| p.as_str())
                .map(|s| s.to_string())
        })
    });
    if let Some(state) = state {
        app.own_presence = state;
    }
}

pub fn apply_line(app: &mut App, line: &Line) {
    apply_one(app, line);
    // a line can empty the composer or open another place's, and words may wait there (review-log 707).
    app.give_back();
}

fn apply_one(app: &mut App, line: &Line) {
    if let Line::Event(Event { data, .. }) = line {
        app.heard_from(team_of(data));
    }
    match line {
        Line::Reply(Reply {
            id,
            ok: false,
            error,
            team_id,
            ..
        }) => {
            // A failure is the one thing a person must never have to guess at. The sidecar
            // carries Slack's own code and words through, so the status line shows what Slack
            // said; an expired session also moves the client to the state where it can ask
            // for a sign-in, instead of leaving a screen that quietly stops working.
            let (code, message, retry_after) = match error {
                Some(e) => (e.code.clone(), e.message.clone(), e.retry_after),
                None => (String::new(), String::new(), None),
            };
            app.status = if !message.is_empty() {
                match retry_after {
                    Some(secs) if secs > 0 => format!("{} (retry in {}s)", message, secs),
                    _ => message,
                }
            } else if !code.is_empty() {
                code.clone()
            } else {
                "the sidecar refused that".to_string()
            };
            // An ask that is refused is an ask that is over: the pane must not keep saying
            // `searching` for an answer that came back as an error (review-log 578).
            app.search_pending = false;
            let waited = app
                .send_wait
                .iter()
                .position(|(want, _, _)| want == id)
                .map(|at| app.send_wait.remove(at));
            // 10.12's `edit window closed`: Slack refuses an edit it is too late for, and the
            // sentence says what happened rather than passing the code through. The composer stops
            // editing with the words kept, so nothing typed is lost (review-log 582).
            if code == "edit_window_closed" {
                app.status = "slack won't accept edits after a while; this one is too old".into();
                // an edit that was sent has already left the composer: one open there now is of
                // another message, and goes on (review-log 699).
                if waited.is_none() && app.editing.is_some() {
                    // the words stay in the composer, unless the edit had put others aside: those come
                    // back, and the edit's are kept with its message (review-log 698).
                    let words = app.draft.clone();
                    app.end_edit();
                    if app.draft.is_empty() {
                        app.draft_set(words);
                    }
                    app.composer_focus = true;
                }
            }
            // a refusal that is another workspace's says nothing about the session of this one. one that
            // may be either loses nothing: an expired session has an event too, and that names its own
            // (review-log 719).
            if matches!(
                code.as_str(),
                "session_expired" | "invalid_auth" | "token_revoked" | "not_authed"
            ) && answers_here(app, team_id)
            {
                app.state = oblak_protocol::SessionState::Expired;
            }
            // 474: a message Slack refused is not a sent message. If this refusal is the answer
            // to a send that is waiting, the words go back to their place and the status keeps
            // Slack's own sentence for why.
            if let Some((_, text, place)) = waited {
                let why = app.status.clone();
                app.send_refused(place, &text, &why);
            }
            // A save that failed says so on its own card as well as in the status line: the card is
            // where the person pressed the key, and `⏎ retry` there is the same key that failed
            // (review-log 379).
            if let Some((file_id, _)) = app.save_asked.take() {
                // A file over the limit is not something a second press can fix, so the card says
                // `too big` and offers no key (review-log 380).
                let retry = code != "too_large";
                // A file over the limit is said in the client's own words: the sidecar's sentence
                // is about a byte count, and the thing a person needs is `too big` and no key to
                // press (review-log 380).
                let why = if retry {
                    app.status.clone()
                } else {
                    "too big for Slack".to_string()
                };
                app.save_error = Some((file_id, why, retry));
                app.saved = None;
            }
            // last, because it puts the channel and the words around the reason that the lines above
            // read (review-log 716).
            if let Some(j) = app.take_join(*id) {
                let why = app.status.clone();
                app.join_refused(&j, &why);
            }
            // only the answer to the request that named the thread is about it (review-log 717).
            if app.thread_request.as_ref().is_some_and(|r| r.0 == *id) {
                if let Some((_, channel, root)) = app.thread_request.take() {
                    if code == "thread_not_found" {
                        app.thread_gone(&channel, &root);
                    }
                }
            }
            // the older page is not coming, so the pane may ask for it again: it asks for one at a time,
            // and went on waiting for this one until it was closed (review-log 718).
            if app.thread_older == Some(*id) {
                app.thread_older = None;
                app.thread_paging = false;
            }
            return;
        }
        Line::Reply(Reply {
            id,
            ok: true,
            data: Some(data),
            team_id,
            ..
        }) => {
            // 475: the send that was waiting has landed. Forgetting it here is what stops a
            // later refusal from putting these words back over a draft that has moved on.
            app.send_wait.retain(|(want, _, _)| want != id);
            // the join he pressed enter on words for (review-log 716).
            if let Some(j) = app.take_join(*id) {
                app.join_landed(j);
                return;
            }
            // A thumbnail answer belongs to a request the UI made for a preview, not to a
            // save the person asked for: it fills the picture and opens nothing. An answer
            // with no path is a file Slack has no thumbnail for, which is not an error and
            // must not be asked for again.
            if let Some(at) = app.thumb_asks.iter().position(|(rid, _)| *rid == *id) {
                let (_, file_id) = app.thumb_asks.remove(at);
                let path = data
                    .get("path")
                    .and_then(|v| v.as_str())
                    .unwrap_or_default()
                    .to_string();
                app.note_thumb(&file_id, &path);
                return;
            }
            // after what is known by its id, which is his own ask whatever workspace he is in now. from
            // here on an answer is known by its shape, and the shape is the same in every workspace: a
            // page asked for before a switch landed in the one after it (review-log 719).
            let team = team_answered(team_id, data);
            if !good_anywhere(data) && !answers_here(app, team) {
                // nothing would load and nothing would say why.
                if team.is_empty() {
                    app.status =
                        "the sidecar is too old to say whose answer this is; rebuild it".into();
                }
                return;
            }
            if let Some(path) = data.get("path").and_then(|v| v.as_str()) {
                // save_file and save_thumb both answer a path; the UI says where it
                // went and hands it to the opener.
                app.status = format!("saved to {}", path);
                app.last_saved = Some(path.to_string());
                app.save_name = None;
                app.save_percent = None;
                // The card that asked keeps the answer: a path in the status line at the bottom of
                // the window is not where a person looks for the file they just saved
                // (review-log 379).
                if let Some((file_id, _)) = app.save_asked.take() {
                    app.saved = Some((file_id, path.to_string()));
                    app.save_error = None;
                }
            } else if let Some(payload) = data
                .get("replies")
                .and_then(|_| serde_json::from_value::<ThreadPayload>(data.clone()).ok())
            {
                apply_thread(app, payload, data);
            } else if data.get("query").is_some() && data.get("files").is_some() {
                // A files search answer, which has no `results` at all: the pane would draw
                // an empty list and the header would still say how many matched.
                if let Ok(payload) = serde_json::from_value::<FilesSearchPayload>(data.clone()) {
                    apply_file_search(app, payload);
                }
            } else if let Some(payload) = data
                .get("results")
                .and_then(|_| serde_json::from_value::<SearchPayload>(data.clone()).ok())
            {
                apply_search(app, payload);
            } else if let Some(list) = data.get("workspaces").and_then(|v| v.as_array()) {
                apply_workspaces(app, list);
                // The picker shows a shorter list when a record will not open, and the sentence
                // that explains it belongs on the same screen (review-log 331).
                let unreadable = data.get("unreadable").and_then(|v| v.as_u64()).unwrap_or(0);
                if unreadable > 0 {
                    app.status = if unreadable == 1 {
                        "a stored workspace could not be read".to_string()
                    } else {
                        format!("{} stored workspaces could not be read", unreadable)
                    };
                }
            } else if data.get("members").is_some_and(|v| v.is_array())
                && data.get("channel_id").is_some()
                && data.get("next_cursor").is_some()
            {
                apply_members(app, data);
            } else if data.get("purpose").is_some()
                && data.get("members").is_some()
                && data.get("name").is_some()
                && data.get("messages").is_none()
            {
                // A channel row on its own, which is what `channel_info` answers. The
                // `messages` guard is what keeps it apart from the channel-open reply,
                // which carries the same row nested under `channel` and a page of messages.
                apply_channel_info(app, data);
            } else if data.get("sidecar").is_some() && data.get("protocol").is_some() {
                apply_diagnostics(app, data);
            } else if data.get("snooze").is_some() || data.get("snooze_remaining").is_some() {
                apply_dnd(app, data);
            } else if data.get("prefs").is_some_and(|v| v.is_object()) {
                apply_prefs(app, data);
            } else if data.get("presence").is_some() {
                apply_own_presence(app, data);
            } else if data.get("reactions").is_some() && data.get("ts").is_some() {
                apply_reactions_detail(app, data);
            } else if let Some(link) = data.get("permalink").and_then(|v| v.as_str()) {
                if link.is_empty() {
                    app.status = "no link came back".into();
                } else {
                    app.pending_copy = Some(link.to_string());
                }
            } else if data.get("files").is_some_and(|v| v.is_array()) {
                // an upload answers `files` as a count, and reading it as a listing opened an empty
                // files pane after a good upload (review-log 720).
                apply_files(app, data);
            } else if data.get("next_cursor").is_some() && data.get("channels").is_some() {
                apply_browse(app, data);
            } else if data.get("marked").is_some() {
                apply_mark_all_read(app, data);
            } else if let Some(team) = data.get("forgotten").and_then(|v| v.as_str()) {
                apply_forgotten(app, team);
            } else if data.get("emoji").is_some() {
                apply_emoji(app, data);
            } else if data.get("unread_channels").is_some() {
                apply_activity(app, data);
            } else if let Some(payload) = data
                .get("drafts")
                .and_then(|_| serde_json::from_value::<DraftsPayload>(data.clone()).ok())
            {
                apply_cloud_drafts(app, payload, data);
            } else if data.get("next_cursor").is_some() && data.get("people").is_some() {
                apply_directory(app, data);
            } else if data.get("connected").is_some_and(|v| v.is_array())
                && data.get("failed").is_some()
            {
                apply_connect_all(app, data);
            } else if data.get("usergroups").is_some_and(|v| v.is_array()) {
                apply_usergroups(app, data);
            } else if let Some(payload) = data
                .get("people")
                .and_then(|_| serde_json::from_value::<PeoplePayload>(data.clone()).ok())
            {
                apply_people(app, payload);
            } else if data.get("display_name").is_some() && data.get("id").is_some() {
                apply_person(app, data);
            } else if let Some(payload) = data
                .get("bookmarks")
                .and_then(|_| serde_json::from_value::<BookmarksPayload>(data.clone()).ok())
            {
                apply_bookmarks(app, payload);
            } else if let Some(payload) = data
                .get("pins")
                .and_then(|_| serde_json::from_value::<PinsPayload>(data.clone()).ok())
            {
                apply_pins(app, payload);
            } else if let Some(payload) = data
                .get("sessions")
                .and_then(|_| serde_json::from_value::<SessionsPayload>(data.clone()).ok())
            {
                apply_sessions(app, payload);
            } else if let Some(payload) = data
                .get("sections")
                .and_then(|_| serde_json::from_value::<SidebarPayload>(data.clone()).ok())
            {
                apply_sidebar(app, payload);
            } else if data.get("channel_id").is_some() && data.get("users").is_some() {
                apply_dm(app, data);
            } else if let Some(payload) = data
                .get("channel")
                .and_then(|_| serde_json::from_value::<OpenPayload>(data.clone()).ok())
            {
                // Opening a channel: the reply carries the header and the page, and
                // this used to fall through to the history branch and be dropped,
                // because the reply has no `channel_id` at the top.
                apply_open(app, payload);
            } else if let Some(payload) = data
                .get("messages")
                .and_then(|_| serde_json::from_value::<HistoryPayload>(data.clone()).ok())
            {
                // only the answer to the request that named an end is known to reach up to it.
                let before = match app.history_before.take() {
                    Some((asked, ts)) if asked == *id => ts.parse::<f64>().ok(),
                    other => {
                        app.history_before = other;
                        None
                    }
                };
                apply_history(app, payload, before);
            }
        }
        // every connected workspace sends its events here and one is on screen. an event that names
        // another is dropped whole, or its mention, its edit or its upload would show on this one. one
        // that names none is applied as before (review-log 697, 705).
        Line::Event(Event { event, data, .. }) if elsewhere(app, team_of(data)) => {
            // an edit he put away there is his and not that workspace's, and after a switch back no
            // row would say its message is gone (review-log 706).
            if is_delete(event, data) {
                let text = |key: &str| data.get(key).and_then(|v| v.as_str()).unwrap_or_default();
                let (channel, ts) = (text("channel_id"), text("ts"));
                app.edit_lost(&format!("{}/{}/edit/{}", team_of(data), channel, ts));
            }
        }
        Line::Event(Event { event, data, .. }) => match event.as_str() {
            "thread_upsert" => {
                // The sidecar says whether the thread is followed after every change, so the
                // client does not have to remember what it asked for and cannot drift from it.
                let root = data
                    .get("root_ts")
                    .and_then(|v| v.as_str())
                    .unwrap_or_default();
                if app.thread_root.as_deref() == Some(root) {
                    if let Some(on) = data.get("subscribed").and_then(|v| v.as_bool()) {
                        app.thread_following = on;
                    }
                }
            }
            // Someone's presence changed. Only a row that knows whose conversation it is can carry
            // the dot, which is why the sidebar row sends the DM's user id (review-log 515).
            "presence_changed" => {
                let who = data
                    .get("user_id")
                    .and_then(|v| v.as_str())
                    .unwrap_or_default();
                let state = data
                    .get("presence")
                    .and_then(|v| v.as_str())
                    .unwrap_or_default();
                if !who.is_empty() && !state.is_empty() {
                    let presence = match state {
                        "active" => Presence::Active,
                        "away" => Presence::Away,
                        "dnd" => Presence::Dnd,
                        _ => Presence::Unknown,
                    };
                    for row in app.rows.iter_mut().filter(|r| r.user == who) {
                        row.presence = presence;
                    }
                }
            }
            // 6's state table: a rate limit the sidecar is waiting out, with the number of seconds
            // it is waiting. The number is the sidecar's, because it is the only side that sees
            // Slack's `retry_after` (review-log 516).
            "rate_limited" => {
                let wait = data.get("wait").and_then(|v| v.as_i64()).unwrap_or(0);
                if wait > 0 {
                    app.status = format!("slack is rate limiting us, retrying in {}s", wait);
                }
            }
            // Our own status, as Slack now holds it - set here, set from another client, or run
            // out. The settings row draws this rather than what was last typed into it
            // (review-log 514).
            "user_upsert" => {
                let id = data.get("id").and_then(|v| v.as_str()).unwrap_or_default();
                if !id.is_empty() && id == app.self_id {
                    if let Some(text) = data.get("status_text").and_then(|v| v.as_str()) {
                        app.own_status = text.to_string();
                    }
                }
            }
            // Someone joined or left the channel on screen: the header's count moves with the
            // event, and the member list in the info pane moves too - but only when that list is
            // the one on the screen, because appending a name to a pane nobody asked for would
            // make it claim one member of a channel it never read (review-log 513).
            "members_changed" => {
                let ids = |v: Option<&serde_json::Value>| -> Vec<String> {
                    v.and_then(|v| v.as_array())
                        .map(|a| {
                            a.iter()
                                .filter_map(|x| x.as_str().map(|s| s.to_string()))
                                .collect()
                        })
                        .unwrap_or_default()
                };
                let id = data
                    .get("channel_id")
                    .and_then(|v| v.as_str())
                    .unwrap_or_default();
                let added = ids(data.get("added"));
                let removed = ids(data.get("removed"));
                // The pane is the open channel's list, so an event about another channel must not
                // touch it even when the pane is on the screen.
                let here = app.open_row().map(|r| r.id.as_str()) == Some(id);
                if here {
                    app.head_members += added.len() as i64 - removed.len() as i64;
                    app.head_members = app.head_members.max(0);
                }
                if app.members_open && here {
                    app.members.retain(|m| !removed.contains(m));
                    for who in added {
                        if !app.members.contains(&who) {
                            app.members.push(who);
                        }
                    }
                    app.members_cursor =
                        app.members_cursor.min(app.members.len().saturating_sub(1));
                }
            }
            // A read marker that moved, here or on another device: the channel is read up to that
            // ts, so its counts go with it. Without a marker the event says nothing and the row is
            // left alone (review-log 512).
            "read_state_changed" => {
                let id = data
                    .get("channel_id")
                    .and_then(|v| v.as_str())
                    .unwrap_or_default();
                let latest = data
                    .get("latest")
                    .and_then(|v| v.as_str())
                    .unwrap_or_default();
                if !latest.is_empty() {
                    if let Some(row) = app.rows.iter_mut().find(|r| r.id == id) {
                        row.last_read = latest.to_string();
                        row.unread = 0;
                        row.mention = 0;
                    }
                }
            }
            // The sidecar's own answer to a join or a leave, and the only thing that moves a row's
            // membership after the channel list has been read. 509's join note relied on this event
            // and nothing applied it, so the note would never have cleared (review-log 511).
            "channel_upsert" => {
                let id = data.get("id").and_then(|v| v.as_str()).unwrap_or_default();
                if let Some(row) = app.rows.iter_mut().find(|r| r.id == id) {
                    if let Some(member) = data.get("is_member").and_then(|v| v.as_bool()) {
                        // a channel joined from its own pane is in no section until the list is asked
                        // for again, and only the browser's join asked (review-log 716).
                        if member && !row.member {
                            app.sidebar_wanted = true;
                        }
                        row.member = member;
                    }
                    if let Some(name) = data.get("name").and_then(|v| v.as_str()) {
                        if !name.is_empty() {
                            row.name = name.to_string();
                        }
                    }
                }
            }
            "session" | "hello" => {
                // the workspace is the one the client asked for: a switch writes `team_id` before it
                // asks to connect. every connected workspace sends this event, so an event may name
                // the workspace only while none is set (review-log 696). one from another workspace
                // was dropped above: its state and its user id are not this one's (review-log 697).
                let named = data.get("team_id").and_then(|v| v.as_str());
                if let Some(team) = data.get("team_name").and_then(|v| v.as_str()) {
                    app.team = team.to_string();
                }
                // The name is what the header shows; the id is what every command
                // takes, and boot used to send `sidebar` with no team at all.
                if let Some(id) = named {
                    let changed = app.team_id != id;
                    app.team_id = id.to_string();
                    // The workspace is named for the first time here, which is the first moment the
                    // client can say which workspace a bare store key belonged to (review-log 655).
                    if changed {
                        app.adopt_workspace_keys();
                    }
                }
                if let Some(id) = data.get("user_id").and_then(|v| v.as_str()) {
                    app.self_id = id.to_string();
                }
                // The hello line carries the protocol number and the sidecar's version, and
                // 10.15's about row wants both (review-log 595).
                if let Some(p) = data.get("protocol").and_then(|v| v.as_i64()) {
                    app.protocol = p;
                }
                if let Some(v) = data.get("sidecar").and_then(|v| v.as_str()) {
                    app.sidecar_version = v.to_string();
                }
                if let Some(state) = data.get("state").and_then(|v| v.as_str()) {
                    app.state = match state {
                        "live" => oblak_protocol::SessionState::Live,
                        "reconnecting" => oblak_protocol::SessionState::Reconnecting,
                        "offline" => oblak_protocol::SessionState::Offline,
                        "expired" => oblak_protocol::SessionState::Expired,
                        "dead" => oblak_protocol::SessionState::Dead,
                        _ => oblak_protocol::SessionState::Connecting,
                    };
                }
                // A session line that says live is a connection that has just opened, and
                // whatever the old one had in flight is never coming back: a history page
                // that was asked for, an upload that was halfway. Left set they are the two
                // states that stick for the rest of the session - paging never asks again
                // for that channel, and `⇡ big.png 43%` sits on the composer line forever.
                if app.state == oblak_protocol::SessionState::Live {
                    app.history_asked = false;
                    app.upload_name = None;
                    app.upload_percent = 0;
                }
            }
            "message_new" => {
                if let Ok(m) = serde_json::from_value::<WireMessage>(data.clone()) {
                    let channel = data
                        .get("channel_id")
                        .and_then(|v| v.as_str())
                        .unwrap_or_default()
                        .to_string();
                    // Only the channel on screen takes the row. A message from
                    // another channel used to be pushed into whatever pane was open,
                    // so reading #general could show a line from #pxl.
                    let open = app
                        .open_channel
                        .and_then(|i| app.rows.get(i))
                        .map(|r| r.id.clone())
                        .unwrap_or_default();
                    if channel != open {
                        // A mention somewhere else is the one thing worth interrupting
                        // for: the status line says where, and the loop rings once.
                        // 458: a mention is the user's own id or one of the keywords, which
                        // 10.13 treats as the same thing for the bell, the toast and the title.
                        let mentioned = app.mentions_me(&m.text);
                        // 459: 10.15's `notify me` decides whether that interruption happens at
                        // all: `nothing` silences it, `dms` only answers direct messages, `all`
                        // takes both, and `mentions` is the default the client had before.
                        let direct = matches!(
                            app.rows.iter().find(|r| r.id == channel).map(|r| r.kind),
                            Some(crate::app::RowKind::Dm) | Some(crate::app::RowKind::GroupDm)
                        );
                        // 460: quiet hours silence the interruption without silencing the
                        // count: the unread total and the title still move, the toast and the
                        // bell do not.
                        let dnd = app.quiet_for_notifications();
                        let wanted = !dnd
                            && match app.notify_mode().as_str() {
                                "nothing" => false,
                                "dms" => direct,
                                "all" => direct || mentioned,
                                _ => mentioned,
                            };
                        if wanted {
                            let found = app.rows.iter().find(|r| r.id == channel);
                            let name = found
                                .map(|r| r.name.clone())
                                .unwrap_or_else(|| channel.clone());
                            // 455: 7.4's toast names who and where, and 10.13 says a muted
                            // channel stays quiet. The bell and the title are the loop's, and
                            // they read the same unread total this mute already removes.
                            let quiet =
                                found.map(|r| r.muted).unwrap_or(false) || app.is_muted(&channel);
                            if !quiet {
                                let who = match m.user_id.as_deref() {
                                    Some(id) if !id.is_empty() => app.name_of(id),
                                    _ => "someone".to_string(),
                                };
                                // The toast says which of the two it was: a direct message that
                                // claimed to be a mention would be a small lie about who spoke.
                                app.toast_jump = Some((channel.clone(), m.ts.clone()));
                                app.raise_toast(if mentioned {
                                    format!("{} mentioned you in #{}", who, name)
                                } else {
                                    format!("{} in a direct message", who)
                                });
                            }
                            app.status = format!("mentioned in #{}", name);
                            app.mention_notice = Some(name);
                        }
                        return;
                    }
                    if !m.ts.is_empty() && !channel.is_empty() {
                        let me = app.self_id.clone();
                        let row = oblak_store::Message {
                            channel_id: channel,
                            ts: m.ts,
                            thread_ts: m.thread_ts,
                            user_id: m.user_id,
                            text: m.text,
                            reply_count: m.reply_count,
                            is_deleted: m.is_deleted,
                            is_system: m.is_system,
                            edited_ts: m.edited_ts,
                            reactions: reactions_of(m.reactions, &me),
                            files: files_of(m.files),
                            blocks: m.blocks,
                            cards: cards_of(m.cards),
                        };
                        // 10.4: a reply to the thread that is open lands in the pane. Nothing did
                        // this before, so a reply arriving while the pane was open stayed in the
                        // channel list behind it until the thread was reopened. If the pane is not
                        // at its end the reply is counted instead of shown, because moving the
                        // window under a person reading the top of a thread is the thing the line
                        // exists to prevent (review-log 499).
                        let root = row.thread_ts.clone().unwrap_or_else(|| row.ts.clone());
                        if app.thread_open && app.thread_root.as_deref() == Some(root.as_str()) {
                            // half way down a long last reply is not the end: the new one is counted
                            // and the words being read stay.
                            let at_bottom = app.thread_cursor + 1 >= app.thread_messages.len()
                                && app.thread_below.get() == 0;
                            app.thread_messages.push(row.clone());
                            // a page on its way replaces these rows, and it was asked for before this
                            // reply existed: it is kept to go back on when the page lands
                            // (review-log 720).
                            if app.thread_asked.is_some() {
                                app.thread_arrived.push(row.clone());
                            }
                            // it can be the first word from somebody nobody has named yet.
                            app.names_wanted = true;
                            if at_bottom {
                                app.thread_to(app.thread_messages.len().saturating_sub(1));
                            } else {
                                app.new_replies += 1;
                            }
                        }
                        app.push_message(row);
                        // A live message at the cap drops the oldest, which is the end furthest
                        // from the person reading; the store owns that rule now.
                        let rows = app.take_messages();
                        let at = rows.len().saturating_sub(1);
                        let (rows, _) =
                            oblak_store::cap_rows(rows, oblak_store::HARD_CAP, at, false);
                        app.set_messages(rows);
                        app.msg_cursor = app.messages().len().saturating_sub(1);
                    }
                }
            }
            // An edit changes the words of a row already on screen; a delete leaves
            // the row where it is and marks it, so the shape of the conversation does
            // not jump under the reader.
            "message_changed" if !is_delete(event, data) => {
                let channel = data
                    .get("channel_id")
                    .and_then(|v| v.as_str())
                    .unwrap_or_default();
                let ts = data.get("ts").and_then(|v| v.as_str()).unwrap_or_default();
                let text = data.get("text").and_then(|v| v.as_str());
                app.store.channel_mut(channel).edit(ts, |m| {
                    if m.channel_id == channel {
                        if let Some(t) = text {
                            m.text = t.to_string();
                            m.edited_ts = Some(ts.to_string());
                        }
                    }
                });
                // The thread's rows are a page the sidecar sent rather than a window in the store,
                // so an edit has to reach them too - the reaction arm has done this since 352 and
                // these two did not, which left a reply edited or deleted in the open pane showing
                // its old words until the thread was reopened (review-log 501).
                for m in app.thread_messages.iter_mut() {
                    if m.channel_id == channel && m.ts == ts {
                        if let Some(t) = text {
                            m.text = t.to_string();
                            m.edited_ts = Some(ts.to_string());
                        }
                    }
                }
            }
            // slack's own delete frame reaches here as a change with the subtype the guard above lets
            // through. without it a delete made anywhere but here left the row as it was (705).
            "message_deleted" | "message_changed" => {
                let channel = data
                    .get("channel_id")
                    .and_then(|v| v.as_str())
                    .unwrap_or_default();
                let ts = data.get("ts").and_then(|v| v.as_str()).unwrap_or_default();
                app.store.channel_mut(channel).edit(ts, |m| {
                    if m.channel_id == channel {
                        m.is_deleted = true;
                    }
                });
                for m in app.thread_messages.iter_mut() {
                    if m.channel_id == channel && m.ts == ts {
                        m.is_deleted = true;
                    }
                }
                app.edit_lost(&app.edit_key(channel, ts));
            }
            // Upload progress is the only sign of life for a big file, and a failure
            // has to be said out loud rather than leaving the composer claiming to be
            // uploading forever.
            "upload_progress" => {
                if let Some(p) = data.get("percent").and_then(|v| v.as_u64()) {
                    app.upload_percent = p as u32;
                }
                // The id on the progress line is what a cancel is sent with: the client never saw
                // the ticket otherwise, because it asks for the one-shot upload (review-log 377).
                if let Some(id) = data.get("upload_id").and_then(|v| v.as_str()) {
                    app.upload_id = id.to_string();
                }
                if let Some(n) = data.get("name").and_then(|v| v.as_str()) {
                    app.upload_name = Some(n.to_string());
                }
            }
            // A save is the same wait in the other direction: a big file with nothing on screen
            // looks like a key that did nothing (review-log 378).
            "save_progress" => {
                if let Some(n) = data.get("name").and_then(|v| v.as_str()) {
                    app.save_name = Some(n.to_string());
                }
                if let Some(p) = data.get("percent").and_then(|v| v.as_u64()) {
                    app.save_percent = Some(p as u32);
                }
            }
            "upload_failed" => {
                let why = data
                    .get("error")
                    .and_then(|v| v.as_str())
                    .unwrap_or("upload failed");
                app.status = format!("upload failed: {}", why);
                app.upload_name = None;
                app.upload_percent = 0;
                app.upload_id.clear();
            }
            "send_result" => {
                app.upload_name = None;
                app.upload_percent = 0;
                app.upload_id.clear();
            }
            // Someone is typing in the open channel: the composer hint says so. Slack
            // repeats this event about every five seconds while they type, so the loop
            // drops the notice after six seconds of silence.
            "typing_start" => {
                let open = app
                    .open_channel
                    .and_then(|i| app.rows.get(i).map(|r| r.id.clone()));
                let channel = data
                    .get("channel_id")
                    .and_then(|v| v.as_str())
                    .map(|c| c.to_string());
                // 10.13: a notice that carries a thread belongs to that thread and nowhere else.
                // The channel hint took it before, so a reply being written in a thread showed as
                // typing in the channel (review-log 587).
                let thread = data
                    .get("thread_ts")
                    .and_then(|v| v.as_str())
                    .filter(|t| !t.is_empty())
                    .map(|t| t.to_string());
                let in_thread = thread.is_some() && thread == app.thread_root;
                let elsewhere = thread.is_some() && !in_thread;
                if channel.is_some() && channel == open && !elsewhere {
                    // The notice carries the person's id, so the bar can name them. A name we do not
                    // have reads as "someone": a raw id in the bar is worse than not knowing who it is.
                    let who = data
                        .get("user_id")
                        .and_then(|v| v.as_str())
                        .unwrap_or_default();
                    // A notice with no id still counts as one person typing, under a key
                    // that cannot collide with an id.
                    let key = if who.is_empty() {
                        "?".to_string()
                    } else {
                        who.to_string()
                    };
                    let name = app.name_of(who);
                    let name = if who.is_empty() || name == who {
                        String::new()
                    } else {
                        name
                    };
                    // Slack repeats the notice while they type, so a person already in the
                    // list is refreshed rather than added twice.
                    let list = if in_thread {
                        &mut app.thread_typing
                    } else {
                        &mut app.typing
                    };
                    match list.iter_mut().find(|(id, _)| *id == key) {
                        Some(slot) => slot.1 = name,
                        None => list.push((key, name)),
                    }
                    app.typing_at = Some(std::time::Instant::now());
                }
            }
            // Someone stopped typing, or sent: their name comes off the hint and everyone
            // else's stays. Without this the hint lives until the six-second silence
            // expiry, which is a claim about them that is no longer true.
            "typing_stop" => {
                let open = app
                    .open_channel
                    .and_then(|i| app.rows.get(i).map(|r| r.id.clone()));
                let channel = data
                    .get("channel_id")
                    .and_then(|v| v.as_str())
                    .map(|c| c.to_string());
                if channel.is_some() && channel == open {
                    let who = data
                        .get("user_id")
                        .and_then(|v| v.as_str())
                        .unwrap_or_default();
                    let key = if who.is_empty() {
                        "?".to_string()
                    } else {
                        who.to_string()
                    };
                    // A thread's notice comes off the thread's list and a channel's off the
                    // channel's, so a stop in one never clears a name in the other (review-log 587).
                    let thread = data
                        .get("thread_ts")
                        .and_then(|v| v.as_str())
                        .filter(|t| !t.is_empty())
                        .map(|t| t.to_string());
                    let in_thread = thread.is_some() && thread == app.thread_root;
                    if in_thread {
                        app.thread_typing.retain(|(id, _)| *id != key);
                    } else {
                        app.typing.retain(|(id, _)| *id != key);
                    }
                }
            }
            // A reaction on a row already on screen: added bumps its count, removed
            // takes one off and drops the name at zero, so the row never shows a
            // reaction nobody has. it is ours only when it names us, and ours is told twice,
            // by the command and by slack's echo, so the second changes nothing
            // (review-log 713). a page that could not say whether it is ours has not told it once: read as
            // if it had, taking ours back was dropped along with its echo (review-log 714). ours is noted
            // apart from the row too, because a page between the two tellings replaces the row
            // (review-log 716).
            "reactions_changed" => {
                let channel = data
                    .get("channel_id")
                    .and_then(|v| v.as_str())
                    .unwrap_or_default();
                let ts = data.get("ts").and_then(|v| v.as_str()).unwrap_or_default();
                let emoji = data
                    .get("emoji")
                    .and_then(|v| v.as_str())
                    .unwrap_or_default();
                let added = data.get("action").and_then(|v| v.as_str()) == Some("added");
                let who = data.get("user_id").and_then(|v| v.as_str());
                let ours = !app.self_id.is_empty() && who == Some(app.self_id.as_str());
                // One rule, two places: the channel's window in the store, and the thread's own
                // rows, which are a page the sidecar sent rather than a window (review-log 352).
                fn react(m: &mut oblak_store::Message, emoji: &str, added: bool, ours: bool) {
                    // under either name, or slack's echo would put ours beside itself (review-log 727).
                    let same = |r: &oblak_store::Reaction| crate::emoji::same_emoji(&r.name, emoji);
                    match m.reactions.iter_mut().find(|r| same(r)) {
                        // the row has this one already.
                        Some(r) if ours && !r.maybe_mine && r.mine == added => {}
                        Some(r) => {
                            // somebody else's says nothing about whether we have reacted.
                            if ours {
                                r.mine = added;
                                r.maybe_mine = false;
                            }
                            if added {
                                r.count += 1;
                            } else if r.count > 1 {
                                r.count -= 1;
                            } else {
                                m.reactions.retain(|r| !same(r));
                            }
                        }
                        None => {
                            if added {
                                m.reactions.push(oblak_store::Reaction {
                                    name: emoji.to_string(),
                                    count: 1,
                                    mine: ours,
                                    maybe_mine: false,
                                    cut: false,
                                });
                            }
                        }
                    }
                }
                if !emoji.is_empty() {
                    if ours {
                        app.own_reaction(channel, ts, emoji, added);
                    }
                    app.store.channel_mut(channel).edit(ts, |m| {
                        if m.channel_id == channel {
                            react(m, emoji, added, ours);
                        }
                    });
                    for m in app.thread_messages.iter_mut() {
                        if m.channel_id == channel && m.ts == ts {
                            react(m, emoji, added, ours);
                        }
                    }
                }
            }
            // slack was asked about one message by itself, after a reaction of ours on a list it cut:
            // what it says replaces what the row has (review-log 724). a list that cannot be read
            // changes nothing.
            "reactions_settled" => {
                let text = |key: &str| data.get(key).and_then(|v| v.as_str()).unwrap_or_default();
                let list = data
                    .get("reactions")
                    .and_then(|v| serde_json::from_value::<Vec<WireReaction>>(v.clone()).ok());
                if let Some(list) = list {
                    apply_settled(app, text("channel_id"), text("ts"), list);
                }
            }
            _ => {}
        },
        _ => {}
    }
}

fn apply_sidebar(app: &mut App, payload: SidebarPayload) {
    if let Some(me) = payload.me.as_ref() {
        // asked for before a switch and answered after it: these rows are the other workspace's, and
        // a send from one of them would go to this one (review-log 697).
        if elsewhere(app, &me.team_id) {
            return;
        }
        if !me.user_name.is_empty() {
            app.me = Some(me.user_name.clone());
        }
        if app.team.is_empty() && !me.team_name.is_empty() {
            app.team = me.team_name.clone();
        }
    }
    let mut rows: Vec<Row> = Vec::with_capacity(payload.channels.len());
    let mut index_of: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    for (i, c) in payload.channels.iter().enumerate() {
        index_of.insert(c.id.clone(), i);
        rows.push(Row {
            id: c.id.clone(),
            name: c.name.clone(),
            user: c.user.clone(),
            kind: kind_of(&c.kind),
            unread: c.unread,
            mention: c.mention,
            muted: c.muted,
            archived: c.archived,
            presence: match c.presence.as_str() {
                "active" => Presence::Active,
                "away" => Presence::Away,
                "dnd" => Presence::Dnd,
                _ => Presence::Unknown,
            },
            last_read: c
                .last_read
                .as_ref()
                .and_then(|v| v.as_str())
                .unwrap_or_default()
                .to_string(),
            latest: c
                .latest
                .as_ref()
                .and_then(|v| v.as_str())
                .unwrap_or_default()
                .to_string(),
            member: true,
        });
    }
    let sections: Vec<Section> = payload
        .sections
        .iter()
        .map(|s| Section {
            name: s.name.clone(),
            rows: s
                .channel_ids
                .iter()
                .filter_map(|id| index_of.get(id).copied())
                .collect(),
            collapsed: s.collapsed,
        })
        .collect();
    // the sidebar's cursor is a place in the list too, so the row it is on is held by id. taken
    // before the rows change and put back after the order is made again (review-log 699).
    let held = app.current_row().map(|r| r.id.clone());
    if !rows.is_empty() {
        // `open_channel` is a place in the old rows, so it is found again by id in the new ones: a
        // channel added above it would otherwise make every send go to its neighbour. one that is
        // gone from the list keeps its row, in no section, because the pane still shows it and
        // with nothing open the loop would open the last channel by itself (review-log 694).
        if let Some(open) = app.open_row().cloned() {
            let at = rows.iter().position(|r| r.id == open.id);
            app.open_channel = Some(at.unwrap_or(rows.len()));
            if at.is_none() {
                rows.push(open);
            }
        }
        app.rows = rows;
    }
    if !sections.is_empty() {
        app.sections = sections;
        app.rebuild_order();
    }
    // a row that is gone from the list leaves the cursor at its place, inside the new list.
    let at = held.and_then(|id| {
        app.order
            .iter()
            .position(|i| app.rows.get(*i).is_some_and(|r| r.id == id))
    });
    if let Some(at) = at {
        app.cursor = at;
    }
}

/// The files on a row, in the order Slack sent them, with the size and mimetype kept: the
/// row draws the size and a preview needs the type.
fn files_of(list: Vec<WireFile>) -> Vec<oblak_store::FileRef> {
    list.into_iter()
        .filter(|f| !f.id.is_empty())
        .map(|f| oblak_store::FileRef {
            id: f.id,
            name: f.name,
            size: f.size,
            mimetype: f.mimetype,
            width: f.width as u32,
            height: f.height as u32,
        })
        .collect()
}

/// A card as the row stores it: the title, where it points, its text and who made it. A card with
/// nothing to say on any of the four is dropped rather than drawn as an empty arrow, and three is
/// the cap because a bot can attach a dozen and the row is not a page (ui-spec 10.22).
fn cards_of(list: Vec<WireCard>) -> Vec<oblak_store::Card> {
    list.into_iter()
        .filter(|c| !(c.title.is_empty() && c.link.is_empty() && c.text.is_empty()))
        .take(3)
        .map(|c| oblak_store::Card {
            title: c.title,
            link: c.link,
            text: c.text,
            service: c.service,
        })
        .collect()
}

/// A reaction as the row stores it: the name, how many people used it, and whether we are one of them,
/// as far as the list of who reacted can say.
///
/// One emoji is one entry, also when the page has it under two names: the counts are added, and it is
/// ours if either is. This rests on a guess, that Slack never sends both on one message. If it did, and
/// somebody was on both, they would be counted twice here (review-log 727).
fn reactions_of(list: Vec<WireReaction>, me: &str) -> Vec<oblak_store::Reaction> {
    let mut row: Vec<oblak_store::Reaction> = Vec::with_capacity(list.len());
    for r in list.into_iter().filter(|r| !r.name.is_empty()) {
        let mine = !me.is_empty() && r.users.iter().any(|u| u == me);
        let cut = (r.users.len() as u32) < r.count;
        let had = row
            .iter_mut()
            .find(|had| crate::emoji::same_emoji(&had.name, &r.name));
        if let Some(had) = had {
            had.count = had.count.saturating_add(r.count);
            had.mine |= mine;
            // one cut list is enough for the sum to have people in it that nobody named.
            had.cut |= cut;
            had.maybe_mine = !had.mine && had.cut;
            continue;
        }
        row.push(oblak_store::Reaction {
            mine,
            maybe_mine: !mine && cut,
            cut,
            name: r.name,
            count: r.count,
        });
    }
    row
}

/// One message's reactions, whole, put on its row in the list and in the thread pane. Which are ours is
/// read from who reacted, then from what we were just told, and where neither says, from the row itself.
fn apply_settled(app: &mut App, channel: &str, ts: &str, list: Vec<WireReaction>) {
    let mut told = oblak_store::Message::text(channel, ts, "", "");
    told.reactions = reactions_of(list, &app.self_id);
    app.settle_reactions(std::slice::from_mut(&mut told));
    let put = |m: &mut oblak_store::Message| {
        let mut next = told.reactions.clone();
        for r in next.iter_mut().filter(|r| r.maybe_mine) {
            let had = m
                .reactions
                .iter()
                .find(|h| crate::emoji::same_emoji(&h.name, &r.name));
            if let Some(had) = had.filter(|h| !h.maybe_mine) {
                r.mine = had.mine;
                r.maybe_mine = false;
            }
        }
        m.reactions = next;
    };
    // asked for first, because taking a channel the store does not hold makes room for it by dropping
    // one that it does.
    if app.store.channel(channel).is_some() {
        app.store.channel_mut(channel).edit(ts, put);
    }
    for m in app.thread_messages.iter_mut() {
        if m.channel_id == channel && m.ts == ts {
            put(m);
        }
    }
}

fn apply_thread(app: &mut App, payload: ThreadPayload, data: &serde_json::Value) {
    let channel = payload.channel_id.clone();
    let me = app.self_id.clone();
    let older = std::mem::take(&mut app.thread_paging);
    let mut page: Vec<oblak_store::Message> = payload
        .replies
        .into_iter()
        .map(|m| oblak_store::Message {
            channel_id: channel.clone(),
            ts: m.ts,
            thread_ts: m.thread_ts,
            user_id: m.user_id,
            text: m.text,
            reply_count: m.reply_count,
            is_deleted: m.is_deleted,
            is_system: m.is_system,
            edited_ts: m.edited_ts,
            reactions: reactions_of(m.reactions, &me),
            files: files_of(m.files),
            blocks: m.blocks,
            cards: cards_of(m.cards),
        })
        .collect();
    app.settle_reactions(&mut page);
    // whether or not anybody still waits for it, the page knows which replies there are. a first page
    // with nothing to follow is the whole thread, also when only the root is left of it. a page with not
    // even the root is not an answer about the thread (review-log 716).
    let more = data.get("next_cursor").and_then(|v| v.as_str());
    let last_page = more.unwrap_or_default().is_empty();
    let whole = !older && last_page && !page.is_empty();
    if !payload.root_ts.is_empty() {
        let until = whole.then(App::settled);
        app.edits_gone_from(&channel, &payload.root_ts, &page, whole, until);
    }
    // A page nobody is waiting for is dropped: one that lands after the pane was closed must not
    // reopen it, and one for another thread must not take the pane over (review-log 677).
    let asked_root = if payload.root_ts.is_empty() {
        None
    } else {
        Some(payload.root_ts.clone())
    };
    let waited = match (&app.thread_asked, &asked_root) {
        (Some(asked), Some(root)) => asked == root,
        _ => app.thread_open,
    };
    if !waited {
        return;
    }
    app.thread_asked = None;
    // An older page goes in front of the rows already there, and the cursor moves with them so it
    // stays on the reply the reader was looking at (10.4, review-log 504).
    if older {
        let added = page.len();
        let mut rows = page;
        rows.extend(std::mem::take(&mut app.thread_messages));
        app.thread_messages = rows;
        app.thread_cursor += added;
    } else {
        // the page replaces the rows, and a reply told while it was on its way may be older than the
        // ask that page answers: it goes back on, once, in its place (review-log 720).
        for row in std::mem::take(&mut app.thread_arrived) {
            if !page.iter().any(|m| m.ts == row.ts) {
                page.push(row);
            }
        }
        app.thread_messages = page;
    }
    app.names_wanted = true;
    app.thread_messages
        .sort_by(|a, b| a.order_key().total_cmp(&b.order_key()));
    let root = asked_root.or_else(|| app.thread_messages.first().map(|m| m.ts.clone()));
    // a thread from Activity opens here and not on a key, so words typed for the channel are put away
    // before the composer becomes a reply (review-log 698).
    app.move_words(|app| {
        app.thread_root = root;
        app.thread_channel = Some(channel);
    });
    app.thread_participants = payload.participants;
    app.thread_open = true;
    // A fresh page is the newest replies, so nothing is waiting any more and the cursor has to be
    // inside it: the page can be shorter than the one the cursor was placed in (review-log 503).
    // An older page is not the newest replies, so the count and the cursor stay where they are.
    if !older {
        app.new_replies = 0;
        let last = app.thread_messages.len().saturating_sub(1);
        app.thread_to(app.thread_cursor.min(last));
    }
    // Where the page before this one starts, when the sidecar says there is one. 10.4 wants the
    // replies to page upward like the main list and the cursor was being dropped (review-log 504).
    app.thread_next = data
        .get("next_cursor")
        .and_then(|v| v.as_str())
        .filter(|c| !c.is_empty())
        .map(|c| c.to_string());
    // the last of several pages says it for all of them together (review-log 716).
    if older && last_page && !payload.root_ts.is_empty() {
        let home = app.thread_channel.clone().unwrap_or_default();
        let rows = app.thread_messages.clone();
        app.edits_gone_from(&home, &payload.root_ts, &rows, true, Some(App::settled()));
    }
}

fn apply_search(app: &mut App, payload: SearchPayload) {
    // An answer for a search nobody is looking at any more is dropped, and the indicator is cleared
    // with it: a closed pane must not leave `searching` behind, and it must not reopen the pane
    // (review-log 679).
    if !app.search_open {
        app.searching = false;
        app.search_pending = false;
        return;
    }
    if !payload.query.is_empty() {
        app.search_query = payload.query;
    }
    app.search_total = payload.total;
    // A later page is appended to what is already there: the reader is scrolling
    // through one result set, not replacing it page by page.
    let later = payload.page > 1 && app.search_open;
    if !later {
        app.search_hits.clear();
        app.search_cursor = 0;
    }
    app.search_page = payload.page.max(1);
    app.search_hits
        .extend(payload.results.into_iter().map(|r| crate::app::SearchHit {
            channel_id: r.channel_id,
            channel_name: r.channel_name,
            user_id: r.user_id,
            ts: r.ts,
            text: r.text,
        }));
    app.search_open = true;
    app.searching = false;
    app.search_pending = false;
}

/// A files answer: the same pane, a different list. `search{kind: files}` answers
/// `{query, total, files}` with no page, so a later page is appended the same way the
/// messages one is.
fn apply_file_search(app: &mut App, payload: FilesSearchPayload) {
    // An answer for a search nobody is looking at any more is dropped, but the indicator is cleared:
    // a closed pane must not leave `searching` behind (review-log 679).
    if !app.search_open {
        app.searching = false;
        app.search_pending = false;
        return;
    }
    if !payload.query.is_empty() {
        app.search_query = payload.query;
    }
    app.search_total = payload.total;
    app.file_hits.clear();
    app.search_cursor = 0;
    app.file_hits.extend(
        payload
            .files
            .into_iter()
            .filter(|f| !f.id.is_empty())
            .map(|f| crate::app::FileHit {
                id: f.id,
                name: f.name,
                bytes: f.bytes,
            }),
    );
    app.search_open = true;
    app.searching = false;
    app.search_pending = false;
}

fn apply_sessions(app: &mut App, payload: SessionsPayload) {
    // This reply is also the answer to "which workspaces exist": a stored session list that comes
    // back empty is the fact the first-run pane needs, so the flag is set here as well as in
    // `apply_workspaces` (review-log 619).
    app.workspaces_answered = true;
    // the client was in a workspace he has signed out of: it starts over from this list, unless he has
    // signed in to the same one again since (review-log 707).
    if app.signed_out.take().as_deref() == Some(app.team_id.as_str())
        && !payload.sessions.iter().any(|s| s.team_id == app.team_id)
    {
        app.leave_workspace();
        app.team_id.clear();
        app.team.clear();
    }
    // the workspace he last switched to, if it is still stored, and the first one if not
    // (review-log 698).
    let last = app.ui.get("workspace").unwrap_or_default();
    let start = payload
        .sessions
        .iter()
        .find(|s| !last.is_empty() && s.team_id == last)
        .or(payload.sessions.first());
    match start {
        Some(s) if !s.team_id.is_empty() => {
            // the stored list is only where a client with no workspace starts. a sidecar restart
            // asks for this list again, and the client stays where it was (review-log 697).
            if app.team_id.is_empty() {
                app.team_id = s.team_id.clone();
                if !s.team_name.is_empty() {
                    app.team = s.team_name.clone();
                }
            }
        }
        // Nothing stored: say what to run, rather than sitting on "connecting". The state is
        // `connecting` and not `dead`: the sidecar answered, so nothing is disconnected - there is
        // simply no workspace to connect to, which is 10.1's `no session` state and not its `dead`
        // one. Before 618 the status bar read `✕ disconnected` over a first-run pane, and 611's
        // dead pane would have said `couldn't reach slack` to somebody who had never signed in.
        _ => {
            app.status = "no workspace stored: run oblak-sidecar.exe login".into();
            app.state = oblak_protocol::SessionState::Connecting;
            // leaving the last workspace asks for the next one's lists, and there is no next one: the
            // refusal would take the place of the line above (review-log 707).
            if app.team_id.is_empty() {
                app.sidebar_wanted = false;
                app.drafts_wanted = false;
            }
        }
    }
    // A record that will not open is the more useful sentence, so it wins over both of the above.
    if payload.unreadable > 0 {
        app.status = if payload.unreadable == 1 {
            "a stored workspace could not be read; run oblak-sidecar.exe login again".to_string()
        } else {
            format!(
                "{} stored workspaces could not be read; run oblak-sidecar.exe login again",
                payload.unreadable
            )
        };
    }
}

/// The answer to `open_dm`: which channel the conversation is, and no page. The page is asked for the
/// way any other channel's is. It counts only while that person is still what he last asked to open:
/// a channel opened since then is newer (review-log 699).
fn apply_dm(app: &mut App, data: &serde_json::Value) {
    let who = data
        .get("users")
        .and_then(|v| v.get(0))
        .and_then(|v| v.as_str())
        .unwrap_or_default();
    if who.is_empty() || app.opening.as_deref() != Some(who) {
        return;
    }
    match data.get("channel_id").and_then(|v| v.as_str()) {
        Some(id) if !id.is_empty() => {
            app.opening = Some(id.to_string());
            app.open_wanted = Some(id.to_string());
        }
        _ => app.status = "slack did not say which conversation that is".into(),
    }
}

fn apply_open(app: &mut App, payload: OpenPayload) {
    let id = match payload.channel.as_ref().map(|c| c.id.clone()) {
        Some(id) if !id.is_empty() => id,
        _ => return,
    };
    // A reopen of the channel already on screen is not a channel change: after a sidecar
    // respawn the loop asks for the open channel again, and the person is still typing in the
    // composer and still reading where they were. Both are kept, because a restart that moves
    // the reader to the newest message and empties the composer is a restart they notice.
    let was_open = app
        .open_channel
        .and_then(|i| app.rows.get(i))
        .map(|r| r.id == id)
        .unwrap_or(false);
    let reading = app.messages().get(app.msg_cursor).map(|m| m.ts.clone());
    // Switching away remembers where the reader was in the channel they are leaving. `reading` only
    // survives a reopen of the same channel; without this, coming back to a channel after looking at
    // another one landed on the newest message every time, which is the one thing Slack keeps
    // (review-log 441).
    if !was_open {
        if let (Some(prev), Some(ts)) = (
            app.open_channel
                .and_then(|i| app.rows.get(i))
                .map(|r| r.id.clone()),
            reading.clone(),
        ) {
            app.read_pos.insert(prev, ts);
        }
    }
    let me = app.self_id.clone();
    let mut messages: Vec<oblak_store::Message> = payload
        .messages
        .into_iter()
        .map(|m| oblak_store::Message {
            channel_id: id.clone(),
            ts: m.ts,
            thread_ts: m.thread_ts,
            user_id: m.user_id,
            text: m.text,
            reply_count: m.reply_count,
            is_deleted: m.is_deleted,
            is_system: m.is_system,
            edited_ts: m.edited_ts,
            reactions: reactions_of(m.reactions, &me),
            files: files_of(m.files),
            blocks: m.blocks,
            cards: cards_of(m.cards),
        })
        .collect();
    messages.sort_by(|a, b| a.order_key().total_cmp(&b.order_key()));
    app.settle_reactions(&mut messages);
    let start = payload.reached_start.as_ref().and_then(|v| v.as_bool()) == Some(true);
    // The first page comes through the same cap as every other, so there is one rule for rows
    // entering the pane rather than a rule per entry point.
    let newest = messages.len().saturating_sub(1);
    let (messages, _) = oblak_store::cap_rows(messages, oblak_store::HARD_CAP, newest, false);
    // A reply nobody is waiting for is not a channel change. A slow open for one channel that lands
    // after the person has opened another must not drag them back: the page goes into the store for
    // the channel it names, so the next open of it is warm, and the view stays where the person put
    // it (review-log 676).
    // with nothing outstanding it is late too: the open he made has landed, and this is one from
    // before it. the boot's open and a respawn's name the channel already on screen. only a client
    // with no channel open and none asked for takes whatever comes (review-log 699).
    let asked = app.opening.as_deref() == Some(id.as_str());
    let nothing_yet = app.opening.is_none() && app.open_channel.is_none();
    if !(was_open || asked || nothing_yet) {
        app.edits_gone_from(&id, "", &messages, start, Some(App::settled()));
        for m in messages {
            app.store.channel_mut(&id).insert(m);
        }
        return;
    }
    // a fresh page of the channel on screen does not answer an open of another one, which is still on
    // its way and has to land (review-log 699).
    if asked {
        app.opening = None;
    }
    // the header is on screen as much as the page is, so a late reply must not reach it either: this
    // was done before the check above (review-log 699).
    if let Some(channel) = payload.channel.as_ref() {
        app.head_pins = count_of(&channel.pins);
        app.head_bookmarks = count_of(&channel.bookmarks);
        app.head_members = count_of(&channel.members);
        app.head_topic = channel
            .topic
            .as_ref()
            .and_then(|t| t.as_str())
            .unwrap_or_default()
            .to_string();
    }
    // A page from senders nobody has named yet asks for the names once, not per row.
    app.names_wanted = true;
    // Whatever was half-typed in this channel comes back with it, and the composer
    // takes the keys: a channel change is not a keystroke, it is a fresh place to type.
    // Typing in the composer wins over anything kept for the channel, and a reopen of the
    // channel already on screen must not eat it. An empty composer still takes the kept draft,
    // which is what makes switching away and back work.
    if was_open {
        if app.draft.trim().is_empty() {
            // the composer's own place and not the channel: a thread can be open (review-log 698).
            app.draft = app.kept_words();
        }
    } else {
        // a channel the sidebar does not list gets a row, in no section: without one the pane showed
        // this channel while every send still went to the one before it (review-log 698).
        let at = app.rows.iter().position(|r| r.id == id);
        if at.is_none() {
            app.rows
                .extend(payload.channel.as_ref().map(OpenChannel::row));
            app.name_dms();
        }
        // the thread and an unfinished edit belong to the channel being left. a reopen of the same
        // channel, which is what a respawn does, keeps them (review-log 693). a channel that is still
        // in no row opens nothing rather than whatever row is last, which would send there (698).
        match app.rows.iter().position(|r| r.id == id) {
            Some(idx) => app.change_channel(Some(idx)),
            None => app.change_channel(None),
        }
    }
    // a page of the channel on screen that he did not ask for, which is what a respawn brings, leaves
    // the keys where they are: a letter meant as a command would be typed instead (review-log 700).
    if asked || !was_open {
        app.composer_focus = true;
        app.focus = crate::app::Focus::Main;
    }
    app.drafts_wanted = true;
    // A first page shorter than a page's worth is the whole channel, so there is nothing
    // older to ask for. Anything else leaves the beginning unproven until a page says so.
    app.reached_start = messages.len() < crate::app::HISTORY_PAGE;
    if app.reached_start {
        app.status = "beginning of the channel".into();
    }
    app.history_asked = false;
    app.history_cursor = None;
    // 10.5's `draft restored` state, set after the page's own line: the words came back with the
    // channel and the line says why they are there, rather than leaving a person to wonder whether
    // they typed them (review-log 445). It goes last because `beginning of the channel` is the
    // status this reply sets otherwise, and the draft is the more surprising of the two.
    if !was_open && !app.draft.trim().is_empty() {
        app.status = "draft restored".into();
    }
    // The row being read survives the page if the same message is in it; otherwise the newest
    // row is the only honest place to be.
    // Where to put the reader: the message a person picked in an activity row if they picked one,
    // the row they were on if this is the same channel, where they last were in this one, otherwise
    // the newest message (review-log 441, 449).
    // the picked message is in the channel he asked for, so a page he did not ask for leaves it be.
    let land = if was_open && !asked {
        None
    } else {
        app.land_ts.take()
    };
    let kept = match land {
        Some(ts) => Some(ts),
        None if was_open => reading.clone(),
        None => app.read_pos.get(&id).cloned(),
    };
    let cursor = match kept {
        Some(ts) => messages
            .iter()
            .position(|m| m.ts == ts)
            .unwrap_or_else(|| messages.len().saturating_sub(1)),
        None => messages.len().saturating_sub(1),
    };
    // after the page's own lines, because what became of his words is the more important one.
    app.edits_gone_from(&id, "", &messages, start, Some(App::settled()));
    app.set_messages(messages);
    app.msg_cursor = cursor;
}

/// `before` is the ts the page was asked to end before, when it is the answer to such a request.
fn apply_history(app: &mut App, payload: HistoryPayload, before: Option<f64>) {
    let me = app.self_id.clone();
    let mut messages: Vec<oblak_store::Message> = payload
        .messages
        .into_iter()
        .map(|m| oblak_store::Message {
            channel_id: payload.channel_id.clone(),
            ts: m.ts,
            thread_ts: m.thread_ts,
            user_id: m.user_id,
            text: m.text,
            reply_count: m.reply_count,
            is_deleted: m.is_deleted,
            is_system: m.is_system,
            edited_ts: m.edited_ts,
            reactions: reactions_of(m.reactions, &me),
            files: files_of(m.files),
            blocks: m.blocks,
            cards: cards_of(m.cards),
        })
        .collect();
    messages.sort_by(|a, b| a.order_key().total_cmp(&b.order_key()));
    app.settle_reactions(&mut messages);
    // A page for a channel nobody is looking at any more is dropped rather than merged:
    // merging it would put another channel's messages in this one's list.
    // An expansion in Activity is a page for a channel nobody has open: it belongs to the row
    // that asked for it, not to the pane on the right.
    if app.activity_expanded.as_deref() == Some(payload.channel_id.as_str()) {
        app.activity_messages = messages;
        app.activity_asked = false;
        return;
    }
    let open = app
        .open_channel
        .and_then(|i| app.rows.get(i).map(|r| r.id.clone()));
    let start = payload.reached_start;
    if open.as_deref() != Some(payload.channel_id.as_str()) {
        app.history_asked = false;
        // it is not drawn, and still knows which messages there are (review-log 716).
        if before.is_some() {
            app.edits_gone_from(&payload.channel_id, "", &messages, start, before);
        }
        return;
    }
    // An older page goes above the list, and the message under the cursor stays under it:
    // its ts is noted before the merge and found again after, so the person's place does
    // not move when a page arrives. A page that arrives twice does not double the list.
    let held = app.messages().get(app.msg_cursor).map(|m| m.ts.clone());
    let mut all = app.take_messages();
    for m in &messages {
        if !all.iter().any(|h| h.ts == m.ts) {
            all.push(m.clone());
        }
    }
    all.sort_by(|a, b| a.order_key().total_cmp(&b.order_key()));
    // The cap is the store's rule, applied here so the pane and the store cannot disagree about
    // it: paging back drops the newest rows, and the row being read is kept when the cap allows
    // it. A reader below the cap - the bottom of a channel they have paged far back in - lands on
    // the last kept row, which is what a hard cap means.
    let at = match held
        .as_ref()
        .and_then(|ts| all.iter().position(|m| &m.ts == ts))
    {
        Some(at) => at,
        // Nothing was under the cursor (an empty pane), so the newest row is where the reader
        // lands, which is what this did before the cap moved into the store.
        None => all.len().saturating_sub(1),
    };
    let (capped, at) = oblak_store::cap_rows(all, oblak_store::HARD_CAP, at, true);
    app.set_messages(capped);
    app.msg_cursor = at;
    app.reached_start = payload.reached_start;
    app.history_cursor = payload
        .next_cursor
        .and_then(|v| v.as_str().map(|s| s.to_string()))
        .filter(|s| !s.is_empty());
    app.history_asked = false;
    // `u` with the unread further back than the loaded page: the page that lands is the one that can
    // answer, so the cursor goes to the divider here (review-log 447).
    if app.jump_unread {
        match app.divider_at() {
            Some(i) => {
                app.msg_cursor = i;
                app.jump_unread = false;
                app.status = "first unread".into();
            }
            None if app.reached_start => {
                app.jump_unread = false;
                app.status = "nothing unread here".into();
            }
            None => {}
        }
    }
    // an older page was never asked about the edits, so words whose message was deleted further back than
    // the first page stayed with it however far he read. last, because its line is the more important
    // one (review-log 716).
    if before.is_some() {
        app.edits_gone_from(&payload.channel_id, "", &messages, start, before);
    }
}

#[cfg(test)]
mod tests {
    // 10.21's page replaces the list on the first answer and appends on the next one, and a row
    // without an id is not a file (review-log 641).
    #[test]
    fn the_files_page_replaces_then_appends() {
        let mut app = crate::fixture::app();
        let first = serde_json::json!({
            "files": [
                {"id": "F1", "name": "one.pdf", "bytes": 2048, "user_id": "U1", "created": 1766001400, "permalink": "https://x/1"},
                {"name": "no id, dropped"}
            ],
            "next_cursor": "p2"
        });
        apply_files(&mut app, &first);
        assert_eq!(app.files.len(), 1, "the row without an id is dropped");
        assert_eq!(app.files[0].name, "one.pdf");
        assert_eq!(app.files_next, "p2");
        assert!(app.files_asked && app.files_open);
        app.files_more = true;
        app.files_loading = true;
        let second = serde_json::json!({
            "files": [{"id": "F2", "name": "two.pdf", "bytes": 0}],
            "next_cursor": ""
        });
        apply_files(&mut app, &second);
        assert_eq!(app.files.len(), 2, "the second page appends");
        assert_eq!(app.files_next, "");
        assert!(!app.files_loading, "the page landed");
    }

    use super::*;
    use crate::app::App;

    // A slow open for one channel that lands after the person has opened another must not drag them
    // back to it: the page is kept in the store for the channel it names, and the view stays where
    // they put it (review-log 676).
    #[test]
    fn a_reply_for_a_channel_nobody_is_waiting_for_does_not_move_the_view() {
        let mut app = App::new("x");
        apply_line(
            &mut app,
            &line(
                r#"{"kind":"reply","id":1,"ok":true,"data":{"sections":[{"name":"P","channel_ids":["C1","C2","C3"]}],"channels":[{"id":"C1","name":"one","kind":"channel"},{"id":"C2","name":"two","kind":"channel"},{"id":"C3","name":"three","kind":"channel"}],"me":{"user_name":"a","user_id":"a"}}}"#,
            ),
        );
        apply_line(
            &mut app,
            &line(
                r#"{"kind":"reply","id":2,"ok":true,"data":{"channel":{"id":"C1"},"messages":[{"ts":"1.0","text":"one"}]}}"#,
            ),
        );
        assert_eq!(app.open_channel_id(), "C1");
        // The person asks for C2; C1's slow reply lands afterwards.
        app.opening = Some("C2".into());
        apply_line(
            &mut app,
            &line(
                r#"{"kind":"reply","id":3,"ok":true,"data":{"channel":{"id":"C3"},"messages":[{"ts":"2.0","text":"late"}]}}"#,
            ),
        );
        assert_eq!(
            app.open_channel_id(),
            "C1",
            "the view stays where the person put it, not where the reply points"
        );
        assert!(
            app.store
                .channel("C3")
                .map(|w| w.rows().iter().any(|m| m.text == "late"))
                .unwrap_or(false),
            "the late page is kept for the next open of that channel"
        );
    }

    // a page that lands after the open he made has landed is late as well, and neither the view nor the
    // header is its to change (review-log 699).
    #[test]
    fn a_late_page_with_no_open_pending_does_not_move_the_view() {
        let page = |id: &str| {
            line(&format!(
                r#"{{"kind":"reply","id":1,"ok":true,"data":{{"channel":{{"id":"{}","topic":"about {}"}},"messages":[{{"ts":"1.0","text":"one"}},{{"ts":"2.0","text":"two"}}]}}}}"#,
                id, id
            ))
        };
        let mut app = crate::fixture::app();
        app.opening = Some("C1".into());
        apply_line(&mut app, &page("C1"));
        assert_eq!(app.open_channel_id(), "C1");
        assert!(app.opening.is_none(), "nothing is outstanding");
        app.draft = "for pxl".into();

        apply_line(&mut app, &page("C3"));
        assert_eq!(app.open_channel_id(), "C1", "the view stays");
        assert_eq!(app.head_topic, "about C1", "and so does the header");
        assert_eq!(app.draft, "for pxl");
        assert!(app.store.channel("C3").is_some(), "the page is kept");

        // a fresh page of the channel on screen, as a respawn asks for, comes before the one he is
        // waiting for: that one still lands, on the message he picked.
        app.opening = Some("C3".into());
        app.land_ts = Some("1.0".into());
        apply_line(&mut app, &page("C1"));
        assert_eq!(app.open_channel_id(), "C1");
        apply_line(&mut app, &page("C3"));
        assert_eq!(app.open_channel_id(), "C3");
        assert_eq!(app.row_under_cursor().unwrap().ts, "1.0");
    }

    // the cursor is a place in the list, and a refresh can put another channel in that place: Enter
    // would then open a row he did not choose (review-log 699).
    #[test]
    fn a_sidebar_refresh_keeps_the_cursor_on_its_row() {
        let refresh = |app: &mut App, ids: &[&str]| {
            let channels: Vec<serde_json::Value> = ids
                .iter()
                .map(|id| serde_json::json!({ "id": id, "name": id, "kind": "channel" }))
                .collect();
            let reply = serde_json::json!({
                "kind": "reply", "id": 1, "ok": true,
                "data": {
                    "sections": [{ "name": "Channels", "channel_ids": ids }],
                    "channels": channels,
                },
            });
            apply_line(app, &line(&reply.to_string()));
        };
        let mut app = crate::fixture::app();
        // not the open channel, so holding that one is not enough.
        app.cursor = app
            .order
            .iter()
            .position(|i| app.rows[*i].id == "C3")
            .expect("the fixture lists C3");

        refresh(&mut app, &["C0", "C1", "C2", "C4", "C5", "C3"]);
        assert_eq!(app.current_row().unwrap().id, "C3", "it moved down");
        refresh(&mut app, &["C3", "C1", "C2"]);
        assert_eq!(app.current_row().unwrap().id, "C3", "and up");

        app.cursor = 2;
        refresh(&mut app, &["C3", "C1"]);
        assert!(
            app.current_row().is_some(),
            "a row that is gone leaves the cursor in the list"
        );
    }

    // A reply is a page of things the sidecar wrote, and the sidecar is a separate process
    // with its own bugs. One message that cannot be read must cost that message, not the page
    // The store holds the rows the pane draws, through all three write paths: an open, a page of
    // older history, and a live message. Step 3 of the store wiring makes the store the source and
    // deletes `messages`; until then this is the invariant that keeps them from drifting
    // (review-log 349).
    #[test]
    fn the_store_holds_what_the_pane_draws() {
        let mut app = crate::fixture::app();
        apply_line(
            &mut app,
            &line(
                r#"{"kind":"reply","id":1,"ok":true,"data":{"channel":{"id":"C2"},"messages":[{"ts":"1.0","text":"before"},{"ts":"2.0","text":"carried"}]}}"#,
            ),
        );
        let texts = |app: &crate::app::App| -> Vec<String> {
            app.store
                .channel("C2")
                .map(|w| w.iter().map(|m| m.text.clone()).collect())
                .unwrap_or_default()
        };
        assert_eq!(
            texts(&app),
            vec!["before".to_string(), "carried".to_string()],
            "the page that landed is in the store"
        );
        assert_eq!(texts(&app).len(), app.messages().len(), "and the two agree");
        // A page of older history, then a live message, and the store still agrees.
        apply_line(
            &mut app,
            &line(
                r#"{"kind":"reply","id":2,"ok":true,"data":{"channel_id":"C2","messages":[{"ts":"3.0","text":"later"}],"next_cursor":"","reached_start":true}}"#,
            ),
        );
        apply_line(
            &mut app,
            &line(
                r#"{"kind":"event","seq":9,"event":"message_new","data":{"channel_id":"C2","ts":"4.0","user_id":"U1","text":"newest"}}"#,
            ),
        );
        let store = texts(&app);
        let pane: Vec<String> = app.messages().iter().map(|m| m.text.clone()).collect();
        assert_eq!(store, pane, "the store and the pane hold the same rows");
    }

    // of fifty it arrived with - and a name carrying emoji and RTL text is a name, not a bug.
    #[test]
    fn one_hostile_message_costs_a_line_not_a_page() {
        let mut app = crate::fixture::app();
        app.opening = Some("C1".into());
        apply_line(
            &mut app,
            &line(
                r#"{"kind":"reply","id":1,"ok":true,"data":{"channel":{"id":"C1"},"messages":[{"ts":"1.0","text":"before"},{"ts":"2.0","text":"carried"}]}}"#,
            ),
        );
        assert_eq!(app.messages().len(), 2, "the fixture's page lands first");
        apply_line(
            &mut app,
            &line(
                r#"{"kind":"reply","id":2,"ok":true,"data":{"channel_id":"C1","messages":[{"ts":"3.0","text":"good one"},{"text":"no ts at all"},{"ts":"4.0","text":12345},"a bare string where a message belongs",{"ts":"5.0","text":"\u0645\u0631\u062d\u0628\u0627 \ud83d\ude80 \u05e9\u05dc\u05d5\u05dd","user_id":null,"reply_count":"lots"},{"ts":"6.0","text":"with a bad reaction","reactions":[{"count":2},{"name":"tada","count":1}]},{"ts":"7.0","text":"last good one"}],"next_cursor":"","reached_start":true}}"#,
            ),
        );
        let texts: Vec<&str> = app.messages().iter().map(|m| m.text.as_str()).collect();
        assert_eq!(
            texts,
            vec![
                "before",
                "carried",
                "good one",
                "\u{645}\u{631}\u{62d}\u{628}\u{627} \u{1f680} \u{5e9}\u{5dc}\u{5d5}\u{5dd}",
                "with a bad reaction",
                "last good one",
            ],
            "the four readable messages land, the three unreadable ones cost themselves"
        );
        let with_reaction = app
            .messages()
            .iter()
            .find(|m| m.text == "with a bad reaction")
            .expect("the message with the bad reaction is still a message");
        assert_eq!(
            with_reaction.reactions.len(),
            1,
            "and its one readable reaction survived the one that was not"
        );
    }

    // A list that arrives as null, a string or an object costs the list; and none of it takes
    // away what is already on screen.
    #[test]
    fn a_hostile_shape_costs_the_field_not_the_screen() {
        let mut app = crate::fixture::app();
        app.opening = Some("C1".into());
        apply_line(
            &mut app,
            &line(
                r#"{"kind":"reply","id":1,"ok":true,"data":{"channel":{"id":"C1"},"messages":[{"ts":"1.0","text":"before"}]}}"#,
            ),
        );
        let before = app.messages().len();
        for data in [
            r#"{"channel_id":"C1","messages":null,"reached_start":true}"#,
            r#"{"channel_id":"C1","messages":"a string","reached_start":true}"#,
            r#"{"channel_id":"C1","messages":{"ts":"9.0"},"reached_start":true}"#,
            r#"{"channel_id":"C1","messages":[null,true,[]],"reached_start":true}"#,
            r#"{"channel_id":"C1","messages":[{"ts":"9.0","reactions":"nope","files":null}]}"#,
        ] {
            let raw = format!(r#"{{"kind":"reply","id":2,"ok":true,"data":{}}}"#, data);
            apply_line(&mut app, &line(&raw));
            assert!(
                app.messages().len() >= before,
                "a hostile page never takes away what is already on screen: {}",
                data
            );
        }
        let sidebar = r#"{"kind":"reply","id":3,"ok":true,"data":{"sections":null,"channels":[{"id":"C1","name":"general"},null,{"name":"no id"}],"me":{"user_name":7}}}"#;
        apply_line(&mut app, &line(sidebar));
        let named: Vec<&str> = app.rows.iter().map(|r| r.name.as_str()).collect();
        assert!(
            named.iter().any(|n| *n == "general"),
            "the channel with an id and a name lands even though its neighbours did not"
        );
    }

    // The pane holds its channel the way the store does: 200 rows by default and 2000 as a hard
    // cap. Someone who pages back sixty times must not hold sixty pages, and the row they are
    // reading must still be under the cursor when the cap bites.
    #[test]
    fn paging_back_holds_the_hard_cap_and_keeps_the_reader() {
        let mut app = crate::fixture::app();
        app.opening = Some("C1".into());
        apply_line(
            &mut app,
            &line(
                r#"{"kind":"reply","id":1,"ok":true,"data":{"channel":{"id":"C1"},"messages":[{"ts":"900000.0","text":"newest"}]}}"#,
            ),
        );
        // Reading upward, which is what paging back is: the cursor sits on the oldest row held,
        // so the pages arrive above the reader and the cap drops rows far below them.
        for page in 0..60u64 {
            app.msg_cursor = 0;
            let base = 899_950 - page * 50;
            let rows: Vec<String> = (0..50u64)
                .map(|i| format!(r#"{{"ts":"{}.0","text":"row {}"}}"#, base - i, base - i))
                .collect();
            let raw = format!(
                r#"{{"kind":"reply","id":2,"ok":true,"data":{{"channel_id":"C1","messages":[{}],"next_cursor":"c{}","reached_start":false}}}}"#,
                rows.join(","),
                page
            );
            apply_line(&mut app, &line(&raw));
        }
        assert_eq!(
            app.messages().len(),
            oblak_store::HARD_CAP,
            "three thousand rows in, the pane holds the hard cap"
        );
        assert_eq!(
            app.row_under_cursor().unwrap().ts, "897001.0",
            "and the reader is still on the row they were reading when the cap bit - the last row of the page before the final one, because a page arriving does not move them"
        );
        assert_eq!(
            app.messages_mut()[0].ts,
            "896951.0",
            "while the oldest row held is the bottom of the last page"
        );
        assert!(
            !app.reached_start,
            "a channel that is still paging back has not reached its start"
        );
    }

    // A live message arriving while the pane is at the cap drops the row furthest from the
    // person reading: the oldest.
    #[test]
    fn a_live_message_at_the_cap_drops_the_oldest() {
        let mut app = crate::fixture::app();
        app.opening = Some("C1".into());
        let rows: Vec<String> = (1..=oblak_store::HARD_CAP)
            .map(|i| format!(r#"{{"ts":"{}.0","text":"row {}"}}"#, i, i))
            .collect();
        let raw = format!(
            r#"{{"kind":"reply","id":1,"ok":true,"data":{{"channel":{{"id":"C1"}},"messages":[{}]}}}}"#,
            rows.join(",")
        );
        apply_line(&mut app, &line(&raw));
        assert_eq!(app.messages().len(), oblak_store::HARD_CAP);
        apply_line(
            &mut app,
            &line(
                r#"{"kind":"event","seq":1,"event":"message_new","data":{"channel_id":"C1","ts":"999999.0","text":"live"}}"#,
            ),
        );
        assert_eq!(
            app.messages().len(),
            oblak_store::HARD_CAP,
            "the pane does not grow past the cap for a live message"
        );
        assert_eq!(app.messages_mut()[0].ts, "2.0", "the oldest row went");
        assert_eq!(
            app.row_under_cursor().unwrap().ts,
            "999999.0",
            "and the live message is the one under the cursor"
        );
    }

    // The two places a person reads a list of workspaces both carry the count of records that would
    // not open: the picker's list, and `connect_all`'s sentence.
    #[test]
    fn the_workspace_list_and_connect_all_say_what_could_not_be_read() {
        let mut app = crate::fixture::app();
        apply_line(
            &mut app,
            &line(r#"{"kind":"reply","id":1,"ok":true,"data":{"workspaces":[],"unreadable":2}}"#),
        );
        assert_eq!(app.status, "2 stored workspaces could not be read");
        let mut one = crate::fixture::app();
        apply_line(
            &mut one,
            &line(r#"{"kind":"reply","id":2,"ok":true,"data":{"workspaces":[],"unreadable":1}}"#),
        );
        assert_eq!(one.status, "a stored workspace could not be read");
        let mut ok = crate::fixture::app();
        apply_line(
            &mut ok,
            &line(
                r#"{"kind":"reply","id":3,"ok":true,"data":{"connected":["T1"],"failed":{},"unreadable":1}}"#,
            ),
        );
        assert_eq!(
            ok.status, "connected 1 workspaces · a stored workspace could not be read",
            "connect_all says the count beside the two it already had"
        );
    }

    // A stored workspace that will not open is said, not hidden behind an empty list: the person
    // who signed in yesterday and sees nothing today needs to know which of the two happened.
    #[test]
    fn an_unreadable_session_record_is_said_out_loud() {
        let mut app = crate::fixture::app();
        apply_line(
            &mut app,
            &line(r#"{"kind":"reply","id":1,"ok":true,"data":{"sessions":[],"unreadable":2}}"#),
        );
        assert_eq!(
            app.status,
            "2 stored workspaces could not be read; run oblak-sidecar.exe login again"
        );
        let mut one = crate::fixture::app();
        apply_line(
            &mut one,
            &line(r#"{"kind":"reply","id":2,"ok":true,"data":{"sessions":[],"unreadable":1}}"#),
        );
        assert_eq!(
            one.status,
            "a stored workspace could not be read; run oblak-sidecar.exe login again"
        );
        let mut none = crate::fixture::app();
        apply_line(
            &mut none,
            &line(r#"{"kind":"reply","id":3,"ok":true,"data":{"sessions":[],"unreadable":0}}"#),
        );
        assert_eq!(
            none.status, "no workspace stored: run oblak-sidecar.exe login",
            "with nothing unreadable the old sentence is still the right one"
        );
    }

    // A respawned sidecar is told which channel was open and answers with its page again. That
    // page is not a channel change: the person keeps their place in it and keeps what they were
    // typing. Opening a different channel is still a fresh place to type.
    #[test]
    fn a_respawn_reopen_keeps_the_reader_and_the_composer() {
        let mut app = crate::fixture::app();
        app.opening = Some("C1".into());
        let page = r#"{"kind":"reply","id":1,"ok":true,"data":{"channel":{"id":"C1"},"messages":[{"ts":"1.0","text":"one"},{"ts":"2.0","text":"two"},{"ts":"3.0","text":"three"},{"ts":"4.0","text":"four"},{"ts":"5.0","text":"five"}]}}"#;
        apply_line(&mut app, &line(page));
        app.msg_cursor = 1;
        app.draft = "half typed".to_string();
        assert_eq!(app.row_under_cursor().unwrap().text, "two");
        // the respawn: same channel, same page
        apply_line(&mut app, &line(page));
        assert_eq!(
            app.row_under_cursor().unwrap().text,
            "two",
            "the reader stays on the row they were reading"
        );
        assert_eq!(
            app.draft, "half typed",
            "and the composer keeps what was in it - it was never kept to the map, because the person never left the channel"
        );
        // a real channel change still takes the newest row and the kept draft
        app.opening = Some("C2".into());
        apply_line(
            &mut app,
            &line(
                r#"{"kind":"reply","id":2,"ok":true,"data":{"channel":{"id":"C2"},"messages":[{"ts":"1.0","text":"elsewhere"},{"ts":"2.0","text":"newest elsewhere"}]}}"#,
            ),
        );
        assert_eq!(
            app.row_under_cursor().unwrap().text,
            "newest elsewhere",
            "opening another channel lands at its newest row"
        );
        assert_eq!(app.draft, "", "and the composer is empty, as it was for C2");
    }

    // the page a respawn brings is not an open he made, so the keys stay in the pane they were in. one
    // he did ask for still takes them to the composer (review-log 700).
    #[test]
    fn a_respawn_reopen_leaves_the_keys_where_they_were() {
        use crate::app::Focus;
        let page = line(
            r#"{"kind":"reply","id":1,"ok":true,"data":{"channel":{"id":"C2"},"messages":[{"ts":"1.0","text":"one"},{"ts":"2.0","text":"two"}]}}"#,
        );
        for focus in [Focus::Sidebar, Focus::Main, Focus::Thread] {
            let mut app = crate::fixture::app();
            assert_eq!(app.open_channel_id(), "C2", "the fixture opens C2");
            app.focus = focus;
            app.composer_focus = false;
            apply_line(&mut app, &page);
            assert_eq!(app.messages().len(), 2, "the page landed");
            assert_eq!(app.focus, focus, "the pane keeps the keys");
            assert!(!app.composer_focus, "and the composer does not take them");

            app.opening = Some("C2".into());
            apply_line(&mut app, &page);
            assert_eq!(app.focus, Focus::Main, "an open he made moves them");
            assert!(app.composer_focus);
        }
    }

    // An older page goes above the list and the message being read keeps the cursor; the
    // same page twice does not double the list; and a page for a channel nobody has open is
    // dropped rather than merged into this one.
    #[test]
    fn an_older_page_lands_above_and_keeps_the_cursor() {
        let mut app = crate::fixture::app();
        app.opening = Some("C1".into());
        apply_line(
            &mut app,
            &line(
                r#"{"kind":"reply","id":1,"ok":true,"data":{"channel":{"id":"C1"},"messages":[{"ts":"5.0","text":"newer"},{"ts":"6.0","text":"newest"}]}}"#,
            ),
        );
        let open = app
            .open_channel
            .and_then(|i| app.rows.get(i).map(|r| r.id.clone()))
            .unwrap_or_default();
        assert_eq!(open, "C1", "the fixture opens C1");
        app.msg_cursor = 0;
        apply_line(
            &mut app,
            &line(
                r#"{"kind":"reply","id":2,"ok":true,"data":{"channel_id":"C1","messages":[{"ts":"3.0","text":"older"}],"next_cursor":"","reached_start":true}}"#,
            ),
        );
        let texts: Vec<&str> = app.messages().iter().map(|m| m.text.as_str()).collect();
        assert_eq!(texts, vec!["older", "newer", "newest"]);
        assert_eq!(app.row_under_cursor().unwrap().text, "newer");
        assert!(app.reached_start);
        assert_eq!(app.history_cursor, None);
        apply_line(
            &mut app,
            &line(
                r#"{"kind":"reply","id":3,"ok":true,"data":{"channel_id":"C1","messages":[{"ts":"3.0","text":"older"}],"next_cursor":"","reached_start":true}}"#,
            ),
        );
        assert_eq!(app.messages().len(), 3);
        apply_line(
            &mut app,
            &line(
                r#"{"kind":"reply","id":4,"ok":true,"data":{"channel_id":"C9","messages":[{"ts":"1.0","text":"elsewhere"}],"reached_start":true}}"#,
            ),
        );
        assert_eq!(app.messages().len(), 3);
    }

    // A refused command says what Slack said, and an expired session asks for a sign-in
    // instead of leaving a screen that quietly stops working.
    #[test]
    fn a_failed_reply_is_said_out_loud() {
        let mut app = crate::fixture::app();
        apply_line(
            &mut app,
            &line(
                r#"{"kind":"reply","id":1,"ok":false,"error":{"code":"ratelimited","message":"slow down","retry_after":30}}"#,
            ),
        );
        assert_eq!(app.status, "slow down (retry in 30s)");
        apply_line(
            &mut app,
            &line(
                r#"{"kind":"reply","id":2,"ok":false,"error":{"code":"session_expired","message":"session expired"}}"#,
            ),
        );
        assert_eq!(app.status, "session expired");
        assert_eq!(app.state, oblak_protocol::SessionState::Expired);
        // A failure with no error object still says something rather than nothing.
        apply_line(&mut app, &line(r#"{"kind":"reply","id":3,"ok":false}"#));
        assert_eq!(app.status, "the sidecar refused that");
        // And a code with no message is shown as the code, which is still better than silence.
        apply_line(
            &mut app,
            &line(
                r#"{"kind":"reply","id":4,"ok":false,"error":{"code":"no_such_workspace","message":""}}"#,
            ),
        );
        assert_eq!(app.status, "no_such_workspace");
    }

    // The workspace list: a row without a team id is dropped rather than drawn, because
    // every command needs the id and a row that cannot be opened is not a choice.
    #[test]
    fn a_workspace_list_keeps_only_what_can_be_opened() {
        let mut app = crate::fixture::app();
        apply_line(
            &mut app,
            &line(
                r#"{"kind":"reply","id":1,"ok":true,"data":{"workspaces":[{"team_id":"T1","team_name":"hackclub","team_domain":"hackclub","user_name":"aarav","state":"live"},{"team_name":"broken"},{"team_id":"T2","team_name":"other","state":"idle"}]}}"#,
            ),
        );
        assert_eq!(app.workspaces.len(), 2, "the row with no id is gone");
        assert_eq!(app.workspaces[0].name, "hackclub");
        assert_eq!(app.workspaces[0].state, "live");
        assert_eq!(app.workspaces[1].team_id, "T2");
        assert_eq!(app.workspaces[1].name, "other");
    }

    // 10.16 asks for the RSS of both processes, and the sidecar's own arrives in kilobytes
    // (review-log 482).
    #[test]
    fn a_diagnostics_reply_draws_the_sidecar_rss() {
        let mut app = crate::fixture::app();
        apply_line(
            &mut app,
            &line(
                r#"{"kind":"reply","id":1,"ok":true,"data":{"sidecar":"0.1.0","protocol":1,"rss_sidecar":18432}}"#,
            ),
        );
        assert!(
            app.diag.iter().any(|(l, v)| l == "rss" && v == "18432 KB"),
            "the row says what the number is: {:?}",
            app.diag
        );
    }

    // A thread page is the whole thread, so it clears the waiting count and keeps the cursor inside
    // the rows it just replaced (review-log 503).
    #[test]
    fn a_thread_page_clears_the_count_and_keeps_the_cursor_inside_it() {
        let mut app = crate::fixture::app();
        app.thread_open = true;
        app.thread_root = Some("100.0".to_string());
        app.thread_messages = app.messages().iter().take(5).cloned().collect();
        app.thread_cursor = 4;
        app.new_replies = 2;
        // A page with two replies, shorter than the five rows the cursor was on.
        apply_line(
            &mut app,
            &line(
                r#"{"kind":"reply","id":1,"ok":true,"data":{"channel_id":"C2","root_ts":"100.0","participants":[],"replies":[{"ts":"100.0","text":"root"},{"ts":"101.0","text":"one"}]}}"#,
            ),
        );
        assert_eq!(app.thread_messages.len(), 2);
        assert_eq!(
            app.new_replies, 0,
            "the page is everything, so nothing waits"
        );
        assert_eq!(app.thread_cursor, 1, "and the cursor is inside the page");
    }

    // 6's offline row: the network's side says `no network`, Slack's side keeps `reconnecting`
    // (review-log 519).
    #[test]
    fn an_offline_session_says_no_network() {
        let mut app = crate::fixture::app();
        apply_line(
            &mut app,
            &line(
                r#"{"kind":"event","seq":1,"event":"session","data":{"team_id":"T1","state":"offline"}}"#,
            ),
        );
        assert_eq!(app.state, oblak_protocol::SessionState::Offline);
        apply_line(
            &mut app,
            &line(
                r#"{"kind":"event","seq":2,"event":"session","data":{"team_id":"T1","state":"reconnecting"}}"#,
            ),
        );
        assert_eq!(app.state, oblak_protocol::SessionState::Reconnecting);
    }

    // every connected workspace sends session events, and sends and kept drafts take their team from
    // `team_id`, so only the open workspace's event may touch it (review-log 696).
    #[test]
    fn a_session_event_from_another_workspace_does_not_switch() {
        let mut app = crate::fixture::app();
        let mut session = |data: &str| {
            let event = format!(
                r#"{{"kind":"event","seq":1,"event":"session","data":{}}}"#,
                data
            );
            apply_line(&mut app, &line(&event));
            (
                app.team_id.clone(),
                app.team.clone(),
                app.open_channel_id(),
            )
        };
        let open = ("T1".to_string(), "hackclub".to_string(), "C2".to_string());
        assert_eq!(
            session(r#"{"team_id":"T1","team_name":"hackclub","state":"live"}"#),
            open,
            "the first event names a client that has no workspace yet"
        );
        // the short line a background socket sends when it reconnects, then the long one a connect
        // sends, which carries a name too.
        assert_eq!(session(r#"{"team_id":"T2","state":"live"}"#), open);
        assert_eq!(
            session(r#"{"team_id":"T2","team_name":"other","user_id":"U2","state":"connecting"}"#),
            open
        );
        assert_eq!(session(r#"{"team_id":"T1","state":"offline"}"#), open);
        assert_eq!(app.state, oblak_protocol::SessionState::Offline);
    }

    // a restarted sidecar is asked for the stored sessions again, and the first of them is not always
    // the one the client is in (review-log 697).
    #[test]
    fn a_sidecar_restart_keeps_the_workspace() {
        let mut app = crate::fixture::app();
        let stored = line(
            r#"{"kind":"reply","id":2,"ok":true,"data":{"sessions":[{"team_id":"T1","team_name":"hackclub"},{"team_id":"T2","team_name":"other"}]}}"#,
        );
        app.team_id.clear();
        apply_line(&mut app, &stored);
        assert_eq!(app.team_id, "T1", "a client with none starts in the first");
        app.team_id = "T2".to_string();
        app.team = "other".to_string();
        apply_line(&mut app, &stored);
        assert_eq!(app.team_id, "T2");
        assert_eq!(app.team, "other");
        assert_eq!(app.open_channel_id(), "C2");
    }

    // a switch writes the `workspace` setting, and a start reads it. a workspace that is no longer
    // stored cannot be started in (review-log 698).
    #[test]
    fn a_start_is_in_the_workspace_last_switched_to() {
        let stored = line(
            r#"{"kind":"reply","id":2,"ok":true,"data":{"sessions":[{"team_id":"T1","team_name":"hackclub"},{"team_id":"T2","team_name":"other"}]}}"#,
        );
        for (saved, team_id, team) in [("T2", "T2", "other"), ("T9", "T1", "hackclub")] {
            let mut app = App::new("x");
            app.ui.set("workspace", saved);
            apply_line(&mut app, &stored);
            assert_eq!(app.team_id, team_id, "saved {}", saved);
            assert_eq!(app.team, team, "saved {}", saved);
        }
    }

    // the status bar, the upload line and the user's own id are the open workspace's, whatever the
    // others say (review-log 697).
    #[test]
    fn a_background_workspace_does_not_show_on_the_open_one() {
        let mut app = crate::fixture::app();
        app.team_id = "T1".to_string();
        app.self_id = "U1".to_string();
        app.state = oblak_protocol::SessionState::Live;
        app.upload_name = Some("big.png".to_string());
        for data in [
            r#"{"team_id":"T2","state":"offline"}"#,
            r#"{"team_id":"T2","state":"expired"}"#,
            r#"{"team_id":"T2","team_name":"other","user_id":"U2","state":"connecting"}"#,
            r#"{"team_id":"T2","state":"live"}"#,
        ] {
            let event = format!(
                r#"{{"kind":"event","seq":1,"event":"session","data":{}}}"#,
                data
            );
            apply_line(&mut app, &line(&event));
            assert_eq!(app.state, oblak_protocol::SessionState::Live, "{}", data);
            assert_eq!(app.self_id, "U1", "{}", data);
            assert_eq!(app.upload_name.as_deref(), Some("big.png"), "{}", data);
        }
    }

    // two answers that name their workspace and can land after a switch away from it
    // (review-log 697).
    #[test]
    fn a_late_answer_from_the_workspace_left_behind_is_not_applied() {
        let mut app = crate::fixture::app();
        app.team_id = "T2".to_string();
        app.state = oblak_protocol::SessionState::Live;
        let rows = app.rows.len();
        apply_line(
            &mut app,
            &line(
                r#"{"kind":"reply","id":1,"ok":true,"data":{"me":{"user_name":"a","team_id":"T1"},"sections":[{"name":"Channels","channel_ids":["C9"]}],"channels":[{"id":"C9","name":"theirs","kind":"channel"}]}}"#,
            ),
        );
        assert_eq!(app.rows.len(), rows);
        assert!(app.rows.iter().all(|r| r.id != "C9"));
        apply_line(
            &mut app,
            &line(r#"{"kind":"reply","id":2,"ok":true,"data":{"forgotten":"T1"}}"#),
        );
        assert_eq!(app.state, oblak_protocol::SessionState::Live);
    }

    // a page is this workspace's when its line says so. one that names none is this one's only while
    // the connection carries no other, and is dropped with the reason when it does (review-log 719).
    #[test]
    fn a_page_that_may_be_another_workspaces_is_not_drawn() {
        let too_old = "the sidecar is too old to say whose answer this is; rebuild it";
        let cases: [(&[&str], &str, usize, &str); 5] = [
            (&["T1", "T2"], r#""team_id":"T1","#, 4, "as it was"),
            (&["T1", "T2"], "", 4, too_old),
            (&["T1", "T2"], r#""team_id":"T2","#, 5, "as it was"),
            (&["T2"], "", 5, "as it was"),
            (&[], "", 5, "as it was"),
        ];
        for (i, (heard, named, rows, status)) in cases.into_iter().enumerate() {
            let mut app = crate::fixture::app();
            app.team_id = "T2".to_string();
            for team in heard {
                let data = format!(r#"{{"team_id":"{team}","state":"live"}}"#);
                apply_line(&mut app, &event("session", &data));
            }
            app.status = "as it was".to_string();
            let page = format!(
                r#"{{"kind":"reply","id":1,"ok":true,{named}"data":{{"channel_id":"C2","messages":[{{"ts":"1765999000.000100","text":"older"}}],"reached_start":false}}}}"#
            );
            apply_line(&mut app, &line(&page));
            assert_eq!(app.messages().len(), rows, "case {i}");
            assert_eq!(app.status, status, "case {i}");
        }
    }

    // what is about the process, or is his to take with him, is good in any workspace. a new sidecar
    // carries none yet, and one that was signed out of is not carried any more (review-log 719).
    #[test]
    fn an_answer_that_fills_no_pane_needs_no_workspace() {
        let mut app = crate::fixture::app();
        app.team_id = "T2".to_string();
        app.status = "as it was".to_string();
        apply_line(&mut app, &event("session", r#"{"team_id":"T1","state":"live"}"#));
        assert!(app.carries_others());
        apply_line(
            &mut app,
            &line(r#"{"kind":"reply","id":1,"ok":true,"data":{"accepted":true}}"#),
        );
        assert_eq!(app.status, "as it was");
        apply_line(
            &mut app,
            &line(r#"{"kind":"reply","id":2,"ok":true,"team_id":"T1","data":{"path":"C:/a.txt"}}"#),
        );
        assert_eq!(app.last_saved.as_deref(), Some("C:/a.txt"));
        apply_line(
            &mut app,
            &line(r#"{"kind":"reply","id":3,"ok":true,"team_id":"T1","data":{"forgotten":"T1"}}"#),
        );
        assert_eq!(app.status, "signed out of T1; the history stays");
        assert!(!app.carries_others());
        apply_line(&mut app, &event("session", r#"{"team_id":"T3","state":"live"}"#));
        assert!(app.carries_others());
        app.connection_lost();
        assert!(!app.carries_others());
    }

    // a refusal from the workspace he left does not sign him out of this one.
    #[test]
    fn a_refusal_expires_only_its_own_workspace() {
        let mut app = crate::fixture::app();
        app.team_id = "T2".to_string();
        app.state = oblak_protocol::SessionState::Live;
        for (team, state) in [
            ("T1", oblak_protocol::SessionState::Live),
            ("T2", oblak_protocol::SessionState::Expired),
        ] {
            let refusal = format!(
                r#"{{"kind":"reply","id":1,"ok":false,"team_id":"{team}","error":{{"code":"session_expired","message":"signed out"}}}}"#
            );
            apply_line(&mut app, &line(&refusal));
            assert_eq!(app.state, state, "{team}");
        }
    }

    // 6's state table: the status line says a rate limit is being waited out, and says nothing when
    // there is no number to wait (review-log 516).
    #[test]
    fn a_rate_limit_says_how_long_it_waits() {
        let mut app = crate::fixture::app();
        app.status.clear();
        apply_line(
            &mut app,
            &line(r#"{"kind":"event","seq":1,"event":"rate_limited","data":{"wait":12}}"#),
        );
        assert_eq!(app.status, "slack is rate limiting us, retrying in 12s");
        // A limit with no wait says nothing rather than "retrying in 0s".
        app.status.clear();
        apply_line(
            &mut app,
            &line(r#"{"kind":"event","seq":2,"event":"rate_limited","data":{}}"#),
        );
        assert!(app.status.is_empty(), "no number, no line: {}", app.status);
    }

    // The sidebar row says whose DM it is, so a presence event has a row to land on - and lands on
    // that row alone (review-log 515).
    #[test]
    fn a_presence_event_lands_on_the_dm_row_it_belongs_to() {
        let mut app = crate::fixture::app();
        app.rows[0].user = "U1".to_string();
        app.rows[1].user = "U2".to_string();
        app.rows[0].presence = crate::app::Presence::Unknown;
        app.rows[1].presence = crate::app::Presence::Unknown;
        apply_line(
            &mut app,
            &line(
                r#"{"kind":"event","seq":1,"event":"presence_changed","data":{"user_id":"U2","presence":"active"}}"#,
            ),
        );
        assert_eq!(app.rows[1].presence, crate::app::Presence::Active);
        assert_eq!(
            app.rows[0].presence,
            crate::app::Presence::Unknown,
            "the other row is not touched"
        );
        // A person with no row changes nothing.
        apply_line(
            &mut app,
            &line(
                r#"{"kind":"event","seq":2,"event":"presence_changed","data":{"user_id":"U9","presence":"away"}}"#,
            ),
        );
        assert_eq!(app.rows[0].presence, crate::app::Presence::Unknown);
        // A channel row carries no user, so no presence event can match it.
        app.rows[1].user.clear();
        apply_line(
            &mut app,
            &line(
                r#"{"kind":"event","seq":3,"event":"presence_changed","data":{"user_id":"U2","presence":"dnd"}}"#,
            ),
        );
        assert_eq!(
            app.rows[1].presence,
            crate::app::Presence::Active,
            "an empty user matches nobody"
        );
    }

    // Our own status comes back from the sidecar, and only ours: another person's upsert is not a
    // status of this account (review-log 514).
    #[test]
    fn a_user_upsert_moves_our_own_status() {
        let mut app = crate::fixture::app();
        app.self_id = "U1".to_string();
        app.own_status = "old".to_string();
        apply_line(
            &mut app,
            &line(
                r#"{"kind":"event","seq":1,"event":"user_upsert","data":{"id":"U1","status_text":"shipping","status_emoji":":rocket:"}}"#,
            ),
        );
        assert_eq!(app.own_status, "shipping");
        // Someone else's upsert is not this account's status.
        apply_line(
            &mut app,
            &line(
                r#"{"kind":"event","seq":2,"event":"user_upsert","data":{"id":"U2","status_text":"lunch"}}"#,
            ),
        );
        assert_eq!(app.own_status, "shipping");
        // An upsert with no status text leaves what is there alone.
        apply_line(
            &mut app,
            &line(r#"{"kind":"event","seq":3,"event":"user_upsert","data":{"id":"U1"}}"#),
        );
        assert_eq!(app.own_status, "shipping");
    }

    // A membership change moves the header's count and the member list only when that is the
    // channel on screen, and only when the list is the one being shown (review-log 513).
    #[test]
    fn a_membership_change_moves_the_count_and_the_list() {
        let mut app = crate::fixture::app();
        app.open_channel = Some(0);
        let id = app.rows[0].id.clone();
        app.head_members = 2;
        app.members = vec!["U1".to_string(), "U2".to_string()];
        app.members_open = true;
        let ev = format!(
            r#"{{"kind":"event","seq":1,"event":"members_changed","data":{{"channel_id":"{}","added":["U3"],"removed":["U2"]}}}}"#,
            id
        );
        apply_line(&mut app, &line(&ev));
        assert_eq!(app.members, vec!["U1".to_string(), "U3".to_string()]);
        assert_eq!(app.head_members, 2, "one in, one out, the same count");
        // A change in another channel leaves this one alone.
        apply_line(
            &mut app,
            &line(
                r#"{"kind":"event","seq":2,"event":"members_changed","data":{"channel_id":"C404","added":["U9"]}}"#,
            ),
        );
        assert_eq!(
            app.members.len(),
            2,
            "another channel does not add to this list"
        );
        assert_eq!(app.head_members, 2);
        // With the list closed the count still moves and no list is invented.
        app.members_open = false;
        app.members.clear();
        let more = format!(
            r#"{{"kind":"event","seq":3,"event":"members_changed","data":{{"channel_id":"{}","added":["U4","U5"]}}}}"#,
            id
        );
        apply_line(&mut app, &line(&more));
        assert_eq!(app.head_members, 4, "the count moves");
        assert!(app.members.is_empty(), "and no list is built behind it");
    }

    // A read marker that moved clears that row's counts and leaves every other row alone
    // (review-log 512).
    #[test]
    fn a_read_marker_that_moves_clears_the_row() {
        let mut app = crate::fixture::app();
        let id = app.rows[0].id.clone();
        app.rows[0].unread = 4;
        app.rows[0].mention = 1;
        app.rows[0].last_read = "1.0".to_string();
        let moved = format!(
            r#"{{"kind":"event","seq":1,"event":"read_state_changed","data":{{"channel_id":"{}","latest":"9.0"}}}}"#,
            id
        );
        apply_line(&mut app, &line(&moved));
        assert_eq!(app.rows[0].last_read, "9.0", "the marker moved");
        assert_eq!(app.rows[0].unread, 0, "and the count went with it");
        assert_eq!(app.rows[0].mention, 0);
        // A marker with no ts says nothing about what was read, so the row keeps its counts.
        app.rows[0].unread = 2;
        let quiet = format!(
            r#"{{"kind":"event","seq":2,"event":"read_state_changed","data":{{"channel_id":"{}"}}}}"#,
            id
        );
        apply_line(&mut app, &line(&quiet));
        assert_eq!(app.rows[0].unread, 2, "no marker, no clearing");
        // And a channel that is not in the list is not invented.
        let before = app.rows.len();
        apply_line(
            &mut app,
            &line(
                r#"{"kind":"event","seq":3,"event":"read_state_changed","data":{"channel_id":"C404","latest":"9.0"}}"#,
            ),
        );
        assert_eq!(app.rows.len(), before);
    }

    // The sidecar's answer to a join is what clears 509's note: `channel_upsert` moves the row's
    // membership, a channel that is not in the list is not invented, and an event that says nothing
    // about membership leaves the row as it was (review-log 511).
    #[test]
    fn a_channel_upsert_moves_a_rows_membership() {
        let mut app = crate::fixture::app();
        let id = app.rows[0].id.clone();
        app.rows[0].member = false;
        let joined = format!(
            r#"{{"kind":"event","seq":1,"event":"channel_upsert","data":{{"id":"{}","is_member":true}}}}"#,
            id
        );
        apply_line(&mut app, &line(&joined));
        assert!(app.rows[0].member, "the join answer moves the row");
        // it is in no section yet, so the list is asked for. an event that changes nothing asks for
        // nothing (review-log 716).
        assert!(app.sidebar_wanted);
        app.sidebar_wanted = false;
        apply_line(&mut app, &line(&joined));
        assert!(!app.sidebar_wanted);
        let before = app.rows.len();
        apply_line(
            &mut app,
            &line(
                r#"{"kind":"event","seq":2,"event":"channel_upsert","data":{"id":"C404","is_member":true}}"#,
            ),
        );
        assert_eq!(
            app.rows.len(),
            before,
            "a row that is not there is not invented"
        );
        app.rows[0].member = false;
        let quiet = format!(
            r#"{{"kind":"event","seq":3,"event":"channel_upsert","data":{{"id":"{}"}}}}"#,
            id
        );
        apply_line(&mut app, &line(&quiet));
        assert!(
            !app.rows[0].member,
            "an event with no membership says nothing"
        );
    }

    // An older page goes in front of the replies already there, and the cursor stays on the reply the
    // reader was looking at rather than on the same row number (review-log 504).
    #[test]
    fn an_older_page_lands_in_front_and_keeps_the_cursor_on_its_reply() {
        let mut app = crate::fixture::app();
        app.thread_open = true;
        app.thread_root = Some("100.0".to_string());
        // The newest page first, with a cursor saying the page before it starts at 200.0.
        apply_line(
            &mut app,
            &line(
                r#"{"kind":"reply","id":1,"ok":true,"data":{"channel_id":"C2","root_ts":"100.0","participants":[],"next_cursor":"200.0","replies":[{"ts":"200.0","text":"a"},{"ts":"201.0","text":"b"}]}}"#,
            ),
        );
        assert_eq!(app.thread_messages.len(), 2);
        assert_eq!(app.thread_next.as_deref(), Some("200.0"));
        app.thread_cursor = 1;
        // Then the page before it, asked for the way the pane asks for it.
        app.thread_paging = true;
        apply_line(
            &mut app,
            &line(
                r#"{"kind":"reply","id":2,"ok":true,"data":{"channel_id":"C2","root_ts":"100.0","participants":[],"next_cursor":"","replies":[{"ts":"100.0","text":"root"},{"ts":"101.0","text":"older"}]}}"#,
            ),
        );
        assert_eq!(app.thread_messages.len(), 4, "the older page is kept");
        assert_eq!(
            app.thread_messages[app.thread_cursor].ts, "201.0",
            "the cursor is still on the reply it was on"
        );
        assert_eq!(
            app.thread_next, None,
            "an empty cursor means there is nothing older"
        );
        assert!(!app.thread_paging, "and the pane is not still waiting");
    }

    // a reply told while the pane's page is on its way is not on that page, which was asked for before it
    // existed: it goes back on when the page lands, once (review-log 720).
    #[test]
    fn a_reply_told_while_the_page_is_on_its_way_is_still_in_the_pane() {
        let mut app = crate::fixture::app();
        app.thread_open = true;
        app.thread_root = Some("100.0".to_string());
        app.thread_asked = Some("100.0".to_string());
        apply_line(
            &mut app,
            &line(
                r#"{"kind":"event","seq":1,"event":"message_new","data":{"channel_id":"C2","ts":"202.0","user_id":"U1","text":"while it loaded","thread_ts":"100.0"}}"#,
            ),
        );
        assert_eq!(app.thread_messages.len(), 1, "the reply lands first");
        // the page was asked for before that reply, so it does not have it.
        apply_line(
            &mut app,
            &line(
                r#"{"kind":"reply","id":1,"ok":true,"data":{"channel_id":"C2","root_ts":"100.0","participants":[],"next_cursor":"","replies":[{"ts":"200.0","text":"a"},{"ts":"201.0","text":"b"}]}}"#,
            ),
        );
        let ts: Vec<&str> = app
            .thread_messages
            .iter()
            .map(|m| m.ts.as_str())
            .collect();
        assert_eq!(ts, vec!["200.0", "201.0", "202.0"], "and it is still there");

        // a page that already has it does not put it on twice.
        let mut app = crate::fixture::app();
        app.thread_open = true;
        app.thread_root = Some("100.0".to_string());
        app.thread_asked = Some("100.0".to_string());
        apply_line(
            &mut app,
            &line(
                r#"{"kind":"event","seq":1,"event":"message_new","data":{"channel_id":"C2","ts":"202.0","user_id":"U1","text":"while it loaded","thread_ts":"100.0"}}"#,
            ),
        );
        apply_line(
            &mut app,
            &line(
                r#"{"kind":"reply","id":1,"ok":true,"data":{"channel_id":"C2","root_ts":"100.0","participants":[],"next_cursor":"","replies":[{"ts":"202.0","text":"while it loaded"}]}}"#,
            ),
        );
        assert_eq!(app.thread_messages.len(), 1, "it is on the page already");

        // and a pane closed before the page lands keeps none of them.
        app.thread_asked = Some("100.0".to_string());
        apply_line(
            &mut app,
            &line(
                r#"{"kind":"event","seq":2,"event":"message_new","data":{"channel_id":"C2","ts":"203.0","user_id":"U1","text":"later","thread_ts":"100.0"}}"#,
            ),
        );
        assert_eq!(app.thread_arrived.len(), 1);
        app.close_thread();
        assert!(app.thread_arrived.is_empty(), "a closed pane keeps none");
    }

    // an upload that worked answers `files` as a count. read as a listing, it opened an empty files pane
    // over the channel that was on screen (review-log 720).
    #[test]
    fn an_upload_that_worked_does_not_open_an_empty_files_pane() {
        let mut app = crate::fixture::app();
        app.files_open = false;
        apply_line(
            &mut app,
            &line(
                r#"{"kind":"reply","id":1,"ok":true,"data":{"files":2,"file_ids":["F1","F2"]}}"#,
            ),
        );
        assert!(!app.files_open, "no pane is opened");
        assert!(app.files.is_empty(), "and no listing is invented");
        // the listing itself still opens the pane and fills it.
        apply_line(
            &mut app,
            &line(
                r#"{"kind":"reply","id":2,"ok":true,"data":{"files":[{"id":"F1","name":"one.pdf","bytes":10}],"next_cursor":""}}"#,
            ),
        );
        assert!(app.files_open, "the listing opens it");
        assert_eq!(app.files.len(), 1);
        assert_eq!(app.files[0].name, "one.pdf");
    }

    // an older page that slack refuses is not on its way any more, so the pane can ask for it again. the
    // refusal of something else leaves it waiting (review-log 718).
    #[test]
    fn a_refused_older_page_can_be_asked_for_again() {
        for (id, waiting) in [(7, false), (8, true)] {
            let mut app = crate::fixture::app();
            app.thread_paging = true;
            app.thread_older = Some(7);
            apply_line(
                &mut app,
                &line(&format!(
                    r#"{{"kind":"reply","id":{},"ok":false,"error":{{"code":"ratelimited","message":"slow down"}}}}"#,
                    id
                )),
            );
            assert_eq!(app.thread_paging, waiting, "{id}");
            assert_eq!(app.thread_older.is_some(), waiting, "{id}");
            assert_eq!(app.status, "slow down", "{id}");
        }
    }

    // somebody who is only in the thread is asked about by the thread's page and by a live reply, and
    // the answer to an earlier ask does not call that off.
    #[test]
    fn a_thread_asks_for_the_names_of_its_people() {
        let mut app = crate::fixture::app();
        app.thread_open = true;
        app.thread_root = Some("100.0".to_string());
        app.names_wanted = false;
        apply_line(
            &mut app,
            &line(
                r#"{"kind":"reply","id":1,"ok":true,"data":{"channel_id":"C2","root_ts":"100.0","participants":[],"next_cursor":"","replies":[{"ts":"100.0","user_id":"U71","text":"root"}]}}"#,
            ),
        );
        assert!(app.names_wanted);
        assert!(app.unnamed().contains(&"U71".to_string()));
        apply_line(
            &mut app,
            &line(
                r#"{"kind":"reply","id":2,"ok":true,"data":{"people":[{"id":"U5","display_name":"eve"}]}}"#,
            ),
        );
        assert!(app.names_wanted, "the thread's ask is still owed");
        app.names_wanted = false;
        apply_line(
            &mut app,
            &line(
                r#"{"kind":"event","seq":1,"event":"message_new","data":{"channel_id":"C2","ts":"101.0","user_id":"U72","text":"late","thread_ts":"100.0"}}"#,
            ),
        );
        assert!(app.names_wanted);
        assert!(app.unnamed().contains(&"U72".to_string()));
    }

    // An edit or a delete of a reply reaches the open thread's own rows, which are a page rather than
    // the store's window (review-log 501).
    #[test]
    fn an_edit_and_a_delete_reach_the_open_thread() {
        let mut app = crate::fixture::app();
        app.thread_open = true;
        app.thread_root = Some("1.1".to_string());
        app.thread_messages = app.messages().iter().take(3).cloned().collect();
        let (channel, ts) = (
            app.thread_messages[1].channel_id.clone(),
            app.thread_messages[1].ts.clone(),
        );
        apply_line(
            &mut app,
            &line(&format!(
                r#"{{"kind":"event","seq":1,"event":"message_changed","data":{{"channel_id":"{}","ts":"{}","text":"edited in the pane"}}}}"#,
                channel, ts
            )),
        );
        assert_eq!(
            app.thread_messages[1].text, "edited in the pane",
            "the pane shows the edit"
        );
        assert_eq!(
            app.thread_messages[1].edited_ts.as_deref(),
            Some(ts.as_str())
        );
        apply_line(
            &mut app,
            &line(&format!(
                r#"{{"kind":"event","seq":2,"event":"message_deleted","data":{{"channel_id":"{}","ts":"{}"}}}}"#,
                channel, ts
            )),
        );
        assert!(app.thread_messages[1].is_deleted, "and the delete");
        // A row that is not in the thread is untouched by both.
        assert_eq!(app.thread_messages[0].text, app.messages()[0].text);
    }

    // a reply that lands while the last one is being read by line is counted, and moves nothing.
    #[test]
    fn a_live_reply_does_not_move_a_half_read_one() {
        let mut app = crate::fixture::app();
        app.thread_open = true;
        app.thread_root = Some("1.1".to_string());
        app.thread_messages = app.messages().iter().take(3).cloned().collect();
        app.thread_cursor = 2;
        app.thread_line.set(4);
        app.thread_below.set(6);
        apply_line(
            &mut app,
            &line(
                r#"{"kind":"event","seq":1,"event":"message_new","data":{"channel_id":"C2","ts":"4.0","user_id":"U1","text":"while you read","thread_ts":"1.1"}}"#,
            ),
        );
        assert_eq!(app.thread_messages.len(), 4);
        assert_eq!(app.new_replies, 1);
        assert_eq!((app.thread_cursor, app.thread_line.get()), (2, 4));
    }

    // 10.4: a reply to the open thread lands in the pane, and one that arrives while the pane is not
    // at its end is counted instead of shown (review-log 499).
    #[test]
    fn a_live_reply_lands_in_the_open_thread_or_is_counted() {
        let mut app = crate::fixture::app();
        app.thread_open = true;
        app.thread_root = Some("1.1".to_string());
        app.thread_messages = app.messages().iter().take(3).cloned().collect();
        // Reading the top of the thread: the cursor is on the first row, not the last.
        app.thread_cursor = 0;
        apply_line(
            &mut app,
            &line(
                r#"{"kind":"event","seq":1,"event":"message_new","data":{"channel_id":"C2","ts":"4.0","user_id":"U1","text":"while you read","thread_ts":"1.1"}}"#,
            ),
        );
        assert_eq!(app.thread_messages.len(), 4, "the reply is in the pane");
        assert_eq!(app.new_replies, 1, "and it is counted, not shown");
        assert_eq!(
            app.thread_cursor, 0,
            "the window did not move under the reader"
        );
        // At the end of the thread, the next reply is shown and the cursor follows it.
        app.thread_cursor = app.thread_messages.len() - 1;
        apply_line(
            &mut app,
            &line(
                r#"{"kind":"event","seq":2,"event":"message_new","data":{"channel_id":"C2","ts":"5.0","user_id":"U1","text":"and this one","thread_ts":"1.1"}}"#,
            ),
        );
        assert_eq!(app.thread_messages.len(), 5);
        assert_eq!(
            app.new_replies, 1,
            "the count is of the ones you have not reached"
        );
        assert_eq!(
            app.thread_cursor, 4,
            "at the end, the cursor follows the new reply"
        );
        // A reply in a thread that is not the open one changes nothing in the pane.
        apply_line(
            &mut app,
            &line(
                r#"{"kind":"event","seq":3,"event":"message_new","data":{"channel_id":"C2","ts":"6.0","user_id":"U1","text":"other thread","thread_ts":"9.9"}}"#,
            ),
        );
        assert_eq!(
            app.thread_messages.len(),
            5,
            "another thread is another thread"
        );
    }

    // 10.16 asks for the last 20 errors with codes. The pane drew the newest one and dropped the
    // rest, so three refusals in a session looked like one (review-log 480).
    #[test]
    fn a_diagnostics_reply_draws_its_error_ring() {
        let mut app = crate::fixture::app();
        apply_line(
            &mut app,
            &line(
                r#"{"kind":"reply","id":1,"ok":true,"data":{"sidecar":"0.1.0","protocol":1,"last_error":{"code":"ratelimited","message":"slow down","at":1},"errors":[{"code":"ratelimited","message":"slow down","at":1},{"code":"channel_not_found","message":"no such channel","at":2}]}}"#,
            ),
        );
        let codes: Vec<&str> = app
            .diag
            .iter()
            .filter(|(l, _)| l == "error")
            .map(|(_, v)| v.as_str())
            .collect();
        assert_eq!(codes.len(), 2, "one row per kept error: {:?}", app.diag);
        assert_eq!(codes[0], "ratelimited · slow down");
        assert_eq!(codes[1], "channel_not_found · no such channel");
        assert!(
            !app.diag.iter().any(|(l, _)| l == "last error"),
            "the ring's front is the newest error, so the single row would say it twice: {:?}",
            app.diag
        );
    }

    // The sidecar's report becomes rows in a fixed order, and a field of a type nobody
    // expected costs its own row rather than the whole pane. The payload's keys are the sidecar's
    // own, from `runtime.go`'s `diagnostics`: this test used `pages` and `threads` for a while,
    // which are names the sidecar never sends, so it held the pane's wrong keys in place instead of
    // catching them (review-log 412).
    #[test]
    fn diagnostics_reply_fills_the_pane() {
        let mut app = crate::fixture::app();
        apply_line(
            &mut app,
            &line(
                r#"{"kind":"reply","id":1,"ok":true,"data":{"sidecar":"0.1.0","protocol":1,"team_id":"T1","state":"connected","socket":true,"connected":true,"user_name":"aarav","session_record":"ok","page_cache":3,"page_messages":120,"followed_threads":2,"cache":{"users":9,"counts":40},"last_error":"none"}}"#,
            ),
        );
        assert_eq!(app.diag.len(), 12, "every field it knows, and nothing else");
        let labels: Vec<&str> = app.diag.iter().map(|(l, _)| l.as_str()).collect();
        assert!(
            labels.contains(&"pages") && labels.contains(&"threads"),
            "the counts are drawn under their own names: {:?}",
            labels
        );
        assert!(
            labels.contains(&"session record") && labels.contains(&"user"),
            "and so are the two rows the pane never drew: {:?}",
            labels
        );
        // The wire's own key names are not what the pane draws: a row labelled `page_cache` would
        // mean the label list and the payload had drifted together, which is how the wrong keys
        // survived this long (review-log 412).
        assert!(
            !labels
                .iter()
                .any(|l| l.contains("page_cache") || l.contains("followed_threads")),
            "the pane draws its own labels: {:?}",
            labels
        );
        assert_eq!(app.diag[0], ("sidecar".to_string(), "0.1.0".to_string()));
        assert_eq!(app.diag[3], ("socket".to_string(), "yes".to_string()));
        assert_eq!(app.diag[10], ("cache".to_string(), "2 fields".to_string()));
        // A field of the wrong type costs its own row: the page count arrives as a string here and
        // the rest of the report still lands.
        apply_line(
            &mut app,
            &line(
                r#"{"kind":"reply","id":2,"ok":true,"data":{"sidecar":"0.1.0","protocol":1,"page_cache":"three","connected":false}}"#,
            ),
        );
        assert_eq!(app.diag.len(), 4);
        assert_eq!(app.diag[2], ("connected".to_string(), "no".to_string()));
        assert_eq!(app.diag[3], ("pages".to_string(), "three".to_string()));
    }

    // A reconnect is a fresh connection: what the old one had in flight is gone, and the two
    // states that stick - a page that was asked for, an upload that was halfway - are cleared
    // rather than left to make the client look broken for the rest of the session.
    #[test]
    fn a_live_session_clears_what_the_old_one_left_in_flight() {
        let mut app = crate::fixture::app();
        app.history_asked = true;
        app.upload_name = Some("big.png".into());
        app.upload_percent = 43;
        apply_line(
            &mut app,
            &line(
                r#"{"kind":"event","seq":9,"event":"session","data":{"team_id":"T1","team_name":"hackclub","state":"live"}}"#,
            ),
        );
        assert!(
            !app.history_asked,
            "a page that never answered is asked for again"
        );
        assert!(app.upload_name.is_none(), "the upload line is gone");
        assert_eq!(app.upload_percent, 0);
        // A session that is only reconnecting does not clear anything: the connection may
        // still deliver, and dropping the upload line mid-flight would be a lie.
        let mut app = crate::fixture::app();
        app.upload_name = Some("big.png".into());
        app.history_asked = true;
        apply_line(
            &mut app,
            &line(
                r#"{"kind":"event","seq":10,"event":"session","data":{"team_id":"T1","state":"reconnecting"}}"#,
            ),
        );
        assert!(
            app.upload_name.is_some(),
            "still uploading as far as we know"
        );
        assert!(app.history_asked, "and still waiting for that page");
    }

    // `connect_all` says what it connected and what it could not: a count of successes with
    // three silent failures is a lie about the state of the client.
    #[test]
    fn connect_all_reports_both_halves() {
        let mut app = crate::fixture::app();
        apply_line(
            &mut app,
            &line(
                r#"{"kind":"reply","id":1,"ok":true,"data":{"connected":["T1","T2"],"failed":{"T3":"over the socket cap"}}}"#,
            ),
        );
        assert_eq!(app.status, "connected 2, 1 failed");
        apply_line(
            &mut app,
            &line(r#"{"kind":"reply","id":2,"ok":true,"data":{"connected":["T1"],"failed":{}}}"#),
        );
        assert_eq!(app.status, "connected 1 workspaces");
        apply_line(
            &mut app,
            &line(r#"{"kind":"reply","id":3,"ok":true,"data":{"connected":[],"failed":{}}}"#),
        );
        assert_eq!(app.status, "no workspace sessions to connect");
    }

    // A group with a handle joins the mention list after the people, typed as the handle
    // and drawn with the group's own name; a group with no handle is dropped, because a
    // mention of it could not be typed.
    #[test]
    fn usergroups_join_the_mention_list_by_handle() {
        let mut app = crate::fixture::app();
        apply_line(
            &mut app,
            &line(
                r#"{"kind":"reply","id":1,"ok":true,"data":{"usergroups":[{"id":"S1","handle":"design","name":"Design team","count":4},{"id":"S2","handle":"","name":"No handle"},{"id":"S3","name":"No handle at all"}]}}"#,
            ),
        );
        assert_eq!(app.groups.len(), 1, "only the group that can be typed");
        assert_eq!(app.groups[0].1, "design");
        let list = app.mention_list();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].0, "design", "the handle is what gets typed");
        assert!(
            list[0].1.contains("Design team") && list[0].1.contains("group"),
            "and the label says which kind of thing it is: {}",
            list[0].1
        );
        // Typing `des` finds it, and the name a completion would write is the handle.
        app.directory = vec![("U1".to_string(), "alice".to_string())];
        app.completing = Some('@');
        app.complete_query = "des".to_string();
        assert_eq!(app.mention_hits(), vec![1], "people first, then the group");
        assert_eq!(app.completion_name(0), Some("design".to_string()));
    }

    // A page asked for with a cursor is added to the list instead of replacing it, and the cursor
    // it brings decides whether there is another page: a list that stops at 200 and says nothing is
    // worse than a short one (review-log 340).
    #[test]
    fn a_second_page_is_added_to_the_member_list() {
        let mut app = crate::fixture::app();
        apply_line(
            &mut app,
            &line(
                r#"{"kind":"reply","id":1,"ok":true,"data":{"channel_id":"C1","members":["U1","U2"],"next_cursor":"abc"}}"#,
            ),
        );
        assert_eq!(
            app.members_next.as_deref(),
            Some("abc"),
            "the cursor is kept"
        );
        // The page the client asked for with that cursor is added, not swapped in.
        app.members_paging = true;
        apply_line(
            &mut app,
            &line(
                r#"{"kind":"reply","id":2,"ok":true,"data":{"channel_id":"C1","members":["U3"],"next_cursor":""}}"#,
            ),
        );
        assert_eq!(
            app.members,
            vec!["U1".to_string(), "U2".to_string(), "U3".to_string()],
            "the second page is added"
        );
        assert_eq!(
            app.members_next, None,
            "an empty cursor is the end of the list"
        );
        assert!(!app.members_paging, "the flag is used up by the reply");
    }

    // A page of member ids fills the list and opens it: the reply carries ids, and a row
    // that arrived as something other than a string is dropped rather than drawn blank.
    #[test]
    fn members_reply_fills_the_list() {
        let mut app = crate::fixture::app();
        apply_line(
            &mut app,
            &line(
                r#"{"kind":"reply","id":1,"ok":true,"data":{"channel_id":"C1","members":["U1","U2",""],"next_cursor":""}}"#,
            ),
        );
        assert_eq!(app.members, vec!["U1".to_string(), "U2".to_string()]);
        assert!(app.members_open, "the answer opens the list");
        // A page with a number in it costs that entry, not the page.
        apply_line(
            &mut app,
            &line(
                r#"{"kind":"reply","id":2,"ok":true,"data":{"channel_id":"C1","members":["U3",7,"U4"],"next_cursor":"abc"}}"#,
            ),
        );
        assert_eq!(app.members, vec!["U3".to_string(), "U4".to_string()]);
        // A page that comes back shorter than the cursor clamps it: after a kick the cursor
        // would otherwise point past the end and light nothing.
        app.members_cursor = 1;
        apply_line(
            &mut app,
            &line(
                r#"{"kind":"reply","id":3,"ok":true,"data":{"channel_id":"C1","members":["U3"],"next_cursor":""}}"#,
            ),
        );
        assert_eq!(app.members.len(), 1);
        assert_eq!(app.members_cursor, 0, "the cursor moves back onto the list");
    }

    // `channel_info` answers with a channel row of its own, and the pane lists it in a
    // fixed order: the name first, then what the channel is, then what people put in it.
    #[test]
    fn channel_info_reply_fills_the_pane() {
        let mut app = crate::fixture::app();
        apply_line(
            &mut app,
            &line(
                r#"{"kind":"reply","id":1,"ok":true,"data":{"id":"C1","name":"general","kind":"channel","private":false,"archived":false,"members":42,"topic":"launch","purpose":"what we ship","pins":3,"bookmarks":1}}"#,
            ),
        );
        assert_eq!(app.info.len(), 9, "every field it knows, and nothing else");
        assert_eq!(app.info[0], ("channel".to_string(), "general".to_string()));
        assert_eq!(app.info[2], ("members".to_string(), "42".to_string()));
        assert_eq!(
            app.info[4],
            ("purpose".to_string(), "what we ship".to_string())
        );
        assert_eq!(app.info[7], ("archived".to_string(), "no".to_string()));
        // A field of the wrong type costs its own row, and an empty topic is an answer.
        apply_line(
            &mut app,
            &line(
                r#"{"kind":"reply","id":2,"ok":true,"data":{"name":"random","members":"many","topic":"","purpose":null}}"#,
            ),
        );
        assert_eq!(app.info.len(), 4);
        assert_eq!(app.info[1], ("members".to_string(), "many".to_string()));
        assert_eq!(app.info[2], ("topic".to_string(), "-".to_string()));
        assert_eq!(app.info[3], ("purpose".to_string(), "-".to_string()));
    }

    // Slack's do-not-disturb answer fills the settings row: seconds become whole minutes
    // rounded up, so a live snooze never reads as "0m left".
    #[test]
    fn dnd_reply_fills_the_settings_row() {
        let mut app = crate::fixture::app();
        apply_line(
            &mut app,
            &line(
                r#"{"kind":"reply","id":1,"ok":true,"data":{"enabled":false,"snooze":true,"snooze_remaining":2519,"next_end":1766000000}}"#,
            ),
        );
        assert!(app.dnd_on);
        assert_eq!(app.dnd_minutes_left, 42, "2519s is 42 minutes up");
        // The same reply with the snooze over reads as off, not as zero minutes left.
        apply_line(
            &mut app,
            &line(
                r#"{"kind":"reply","id":2,"ok":true,"data":{"enabled":false,"snooze":false,"snooze_remaining":0}}"#,
            ),
        );
        assert!(!app.dnd_on);
        assert_eq!(app.dnd_minutes_left, 0);
    }

    // The presence answer fills our own row only, and a shape Slack has also sent (an
    // object per person rather than a bare string) is read instead of dropped.
    #[test]
    fn own_presence_reply_fills_the_settings_row() {
        let mut app = crate::fixture::app();
        app.self_id = "U1".to_string();
        apply_line(
            &mut app,
            &line(
                r#"{"kind":"reply","id":1,"ok":true,"data":{"presence":{"U1":"away","U2":"active"}}}"#,
            ),
        );
        assert_eq!(app.own_presence, "away");
        apply_line(
            &mut app,
            &line(
                r#"{"kind":"reply","id":2,"ok":true,"data":{"presence":{"U1":{"presence":"active"}}}}"#,
            ),
        );
        assert_eq!(app.own_presence, "active");
        // Someone else's presence never lands on our row.
        apply_line(
            &mut app,
            &line(r#"{"kind":"reply","id":3,"ok":true,"data":{"presence":{"U2":"away"}}}"#),
        );
        assert_eq!(app.own_presence, "active");
    }

    // The sidebar says who this workspace is signed in as, and the client kept none of it:
    // `own_profile` was on the parity page as unbuilt while the answer was already on every
    // sidebar reply. The wrong account is what a person checks for, so the name is kept.
    #[test]
    fn the_sidebar_says_who_you_are() {
        let mut app = crate::fixture::app();
        app.team.clear();
        apply_line(
            &mut app,
            &line(
                r#"{"kind":"reply","id":1,"ok":true,"data":{"me":{"user_id":"U1","user_name":"aarav","team_id":"T1","team_name":"hackclub"},"sections":[],"channels":[]}}"#,
            ),
        );
        assert_eq!(app.me.as_deref(), Some("aarav"));
        assert_eq!(app.team, "hackclub", "and the team it names");
    }

    // A files search answers `{query, total, files}` and no `results` at all: the pane used
    // to drop it, so the header said how many files matched over an empty list.
    #[test]
    fn a_files_search_fills_the_file_list() {
        let mut app = crate::fixture::app();
        // The key opens the pane before it asks (review-log 679).
        app.search_open = true;
        apply_line(
            &mut app,
            &line(
                r#"{"kind":"reply","id":9,"ok":true,"data":{"query":"runbook","total":1,"files":[{"id":"F1","name":"runbook.pdf","mimetype":"application/pdf","bytes":412000,"permalink":"https://x/y","thread_ts":"1.0"}]}}"#,
            ),
        );
        assert_eq!(app.search_total, 1);
        assert_eq!(app.file_hits.len(), 1);
        assert_eq!(app.file_hits[0].name, "runbook.pdf");
        assert_eq!(app.file_hits[0].bytes, 412000);
        assert!(app.search_open, "the pane takes the answer");
        assert!(!app.searching, "and the line is done");
        assert!(
            app.search_hits.is_empty(),
            "a file hit is not a message hit"
        );
    }

    // `u` with the unread older than the loaded page pages back and lands on the divider when the
    // page arrives, instead of saying where the messages are and stopping (review-log 447).
    #[test]
    fn u_lands_on_the_divider_when_the_page_arrives() {
        let mut app = crate::fixture::app();
        let open = app.open_channel.expect("a channel is open");
        let id = app.rows[open].id.clone();
        // The page that is loaded starts after the read marker, so there is no divider in it yet.
        app.rows[open].last_read = "1765999999.000000".to_string();
        app.jump_unread = true;
        apply_line(
            &mut app,
            &line(&format!(
                r#"{{"kind":"reply","id":9,"ok":true,"data":{{"channel_id":"{}","messages":[{{"ts":"1765999950.000050","user_id":"alice","text":"older"}}],"reached_start":true}}}}"#,
                id
            )),
        );
        let want = app.divider_at().expect("a divider above the first unread");
        assert_eq!(
            app.msg_cursor, want,
            "the cursor is on the first message past the read marker"
        );
        assert!(!app.jump_unread, "and the jump is done");
        assert_eq!(
            app.status, "first unread",
            "and it says where the reader is"
        );
    }

    // A channel that comes back with a half-written message says so: 10.5 lists `draft restored` and
    // the words appearing in the composer with no explanation is the state it is there for
    // (review-log 445).
    #[test]
    fn a_restored_draft_says_so() {
        let mut app = crate::fixture::app();
        app.opening = Some("C1".into());
        app.drafts
            .push(("C1".to_string(), "half a thought".to_string()));
        apply_line(
            &mut app,
            &line(
                r#"{"kind":"reply","id":4,"ok":true,"data":{"channel":{"id":"C1","name":"pxl"},"messages":[{"ts":"1766000000.000100","user_id":"alice","text":"one"}],"reached_start":true}}"#,
            ),
        );
        assert_eq!(app.draft, "half a thought", "the words are back");
        assert_eq!(app.status, "draft restored", "and the line says why");
    }

    // Leaving a channel and coming back puts the reader where they were, not on the newest message:
    // the one thing Slack keeps that this did not (review-log 441).
    #[test]
    fn a_channel_remembers_where_you_were_reading() {
        let mut app = crate::fixture::app();
        let page = |id: &str, name: &str| {
            line(&format!(
                r#"{{"kind":"reply","id":4,"ok":true,"data":{{"channel":{{"id":"{}","name":"{}"}},"messages":[{{"ts":"1766000000.000100","user_id":"alice","text":"one"}},{{"ts":"1766000100.000200","user_id":"bob","text":"two"}},{{"ts":"1766000200.000300","user_id":"alice","text":"three"}}],"reached_start":true}}}}"#,
                id, name
            ))
        };
        app.opening = Some("C1".into());
        apply_line(&mut app, &page("C1", "pxl"));
        app.msg_cursor = 0;
        app.opening = Some("C2".into());
        apply_line(&mut app, &page("C2", "general"));
        assert_eq!(
            app.msg_cursor, 2,
            "a channel opened for the first time starts at the newest message"
        );
        app.opening = Some("C1".into());
        apply_line(&mut app, &page("C1", "pxl"));
        assert_eq!(
            app.msg_cursor, 0,
            "and coming back puts the reader on the row they left"
        );
    }

    // A typing notice shows on the channel that is open and nowhere else: a DM
    // typing while a channel is open must not put a stranger's notice in the bar.
    #[test]
    fn a_typing_notice_shows_on_the_open_channel_only() {
        let mut app = crate::fixture::app();
        app.open_channel = Some(0);
        let open = app.rows[0].id.clone();
        apply_line(
            &mut app,
            &line(&format!(
                r#"{{"kind":"event","seq":1,"event":"typing_start","data":{{"channel_id":"{}"}}}}"#,
                open
            )),
        );
        assert_eq!(app.typing_hint().as_deref(), Some("someone is typing…"));
        assert!(app.typing_at.is_some());
        app.typing.clear();
        apply_line(
            &mut app,
            &line(
                r#"{"kind":"event","seq":2,"event":"typing_start","data":{"channel_id":"C-elsewhere"}}"#,
            ),
        );
        assert!(app.typing_hint().is_none());
    }

    // A typing notice names the person when the client knows the name, and says `someone` when it
    // does not: the bar must never show a raw id.
    #[test]
    fn a_typing_notice_names_who_it_can() {
        let mut app = crate::fixture::app();
        app.open_channel = Some(0);
        let open = app.rows[0].id.clone();
        app.names.push(("U2".to_string(), "alice".to_string()));
        apply_line(
            &mut app,
            &line(&format!(
                r#"{{"kind":"event","seq":1,"event":"typing_start","data":{{"channel_id":"{}","user_id":"U2"}}}}"#,
                open
            )),
        );
        assert_eq!(app.typing_hint().as_deref(), Some("alice is typing…"));
        apply_line(
            &mut app,
            &line(&format!(
                r#"{{"kind":"event","seq":2,"event":"typing_start","data":{{"channel_id":"{}","user_id":"U-nowhere"}}}}"#,
                open
            )),
        );
        // A second person is added to the hint, not swapped in for the first: the bar is a
        // claim about who is typing, and one of them is still typing.
        assert_eq!(
            app.typing_hint().as_deref(),
            Some("alice and someone are typing…")
        );
    }

    // A `typing_stop` takes one person off the hint and leaves everyone else on it, which
    // is what the six-second silence expiry cannot do: it would clear them all.
    #[test]
    fn a_typing_stop_takes_one_person_off() {
        let mut app = crate::fixture::app();
        app.open_channel = Some(0);
        let open = app.rows[0].id.clone();
        app.names.push(("U2".to_string(), "alice".to_string()));
        app.names.push(("U3".to_string(), "bob".to_string()));
        for (seq, user) in [(1, "U2"), (2, "U3")] {
            apply_line(
                &mut app,
                &line(&format!(
                    r#"{{"kind":"event","seq":{},"event":"typing_start","data":{{"channel_id":"{}","user_id":"{}"}}}}"#,
                    seq, open, user
                )),
            );
        }
        assert_eq!(
            app.typing_hint().as_deref(),
            Some("alice and bob are typing…")
        );
        apply_line(
            &mut app,
            &line(&format!(
                r#"{{"kind":"event","seq":3,"event":"typing_stop","data":{{"channel_id":"{}","user_id":"U2"}}}}"#,
                open
            )),
        );
        assert_eq!(app.typing_hint().as_deref(), Some("bob is typing…"));
        apply_line(
            &mut app,
            &line(&format!(
                r#"{{"kind":"event","seq":4,"event":"typing_stop","data":{{"channel_id":"{}","user_id":"U3"}}}}"#,
                open
            )),
        );
        assert!(app.typing_hint().is_none(), "nobody is left typing");
    }

    // Three or more people read as `alice, bob and 2 others`, which is the shape the spec
    // draws: the bar names two and counts the rest rather than growing past the width.
    #[test]
    fn three_or_more_people_are_counted() {
        let mut app = crate::fixture::app();
        app.open_channel = Some(0);
        let open = app.rows[0].id.clone();
        for (i, name) in ["alice", "bob", "carol", "dave"].iter().enumerate() {
            app.names.push((format!("U{}", 10 + i), name.to_string()));
        }
        for i in 0..4 {
            apply_line(
                &mut app,
                &line(&format!(
                    r#"{{"kind":"event","seq":{},"event":"typing_start","data":{{"channel_id":"{}","user_id":"U{}"}}}}"#,
                    i + 1,
                    open,
                    10 + i
                )),
            );
        }
        assert_eq!(
            app.typing_hint().as_deref(),
            Some("alice, bob and 2 others are typing…")
        );
        // Three is "1 other", singular: the count is read at a glance and a wrong plural
        // reads as a wrong count.
        apply_line(
            &mut app,
            &line(&format!(
                r#"{{"kind":"event","seq":9,"event":"typing_stop","data":{{"channel_id":"{}","user_id":"U13"}}}}"#,
                open
            )),
        );
        assert_eq!(
            app.typing_hint().as_deref(),
            Some("alice, bob and 1 other are typing…")
        );
    }

    // 10.14: Slack's own snooze silences the interruption the way quiet hours do (review-log 586).
    #[test]
    fn a_snooze_holds_the_bell_back() {
        let mut app = crate::fixture::app();
        assert!(
            !app.quiet_for_notifications(),
            "nothing is quiet by default"
        );
        app.dnd_on = true;
        assert!(app.quiet_for_notifications(), "a snooze is quiet");
    }

    // 10.12's `edit window closed`: the sentence is the spec's, and the words stay.
    #[test]
    fn a_late_edit_says_the_window_closed_and_keeps_the_words() {
        let mut app = crate::fixture::app();
        app.editing = Some("1.0".into());
        app.draft = "the words".into();
        app.composer_focus = false;
        apply_line(
            &mut app,
            &line(
                r#"{"kind":"reply","id":1,"ok":false,"error":{"code":"edit_window_closed","message":"edit_window_closed"}}"#,
            ),
        );
        assert_eq!(
            app.status,
            "slack won't accept edits after a while; this one is too old"
        );
        assert!(app.editing.is_none(), "the composer stops editing");
        assert_eq!(app.draft, "the words", "and the words stay");
        assert!(app.composer_focus, "with the keys back in it");
    }

    // the refusal can arrive while another edit is open over a draft: neither one's words replace the
    // other's (review-log 698).
    #[test]
    fn a_late_edit_does_not_cost_the_draft_under_it() {
        let mut app = crate::fixture::app();
        app.draft = "for the channel".into();
        let m = app.messages()[0].clone();
        app.begin_edit(&m);
        app.draft = "the edit".into();
        apply_line(
            &mut app,
            &line(
                r#"{"kind":"reply","id":1,"ok":false,"error":{"code":"edit_window_closed","message":"edit_window_closed"}}"#,
            ),
        );
        assert!(app.editing.is_none());
        assert_eq!(app.draft, "for the channel");
        app.begin_edit(&m);
        assert_eq!(app.draft, "the edit", "kept with its message");
    }

    // A failed upload says why and takes the progress line away: an upload that failed must not look like
    // one still running.
    #[test]
    fn a_failed_upload_says_so_and_clears_the_line() {
        let mut app = crate::fixture::app();
        apply_line(
            &mut app,
            &line(
                r#"{"kind":"event","seq":1,"event":"upload_progress","data":{"name":"big.png","percent":40}}"#,
            ),
        );
        assert_eq!(app.upload_name.as_deref(), Some("big.png"));
        assert_eq!(app.upload_percent, 40);
        apply_line(
            &mut app,
            &line(
                r#"{"kind":"event","seq":2,"event":"upload_failed","data":{"error":"too large"}}"#,
            ),
        );
        assert!(app.upload_name.is_none(), "the line is gone");
        assert_eq!(app.upload_percent, 0);
        assert!(
            app.status.contains("too large"),
            "and the reason is said: {}",
            app.status
        );
    }

    fn line(text: &str) -> Line {
        serde_json::from_str(text).unwrap()
    }

    #[test]
    fn a_sidebar_reply_builds_sections_and_rows() {
        let mut app = App::new("x");
        apply_line(
            &mut app,
            &line(
                r#"{"kind":"reply","id":1,"ok":true,"data":{"sections":[{"name":"Priority","channel_ids":["C1","C2"]},{"name":"DMs","channel_ids":["D1"]}],"channels":[{"id":"C1","name":"general","kind":"channel","unread":3,"mention":1},{"id":"C2","name":"pxl"},{"id":"D1","name":"alice","kind":"dm","presence":"active"}]}}"#,
            ),
        );
        assert_eq!(app.rows.len(), 3);
        assert_eq!(app.sections.len(), 2);
        assert_eq!(app.order.len(), 3);
        assert_eq!(app.rows[0].mention, 1);
        assert_eq!(app.rows[2].presence, crate::app::Presence::Active);
    }

    // Opening a channel answers `{channel, messages[]}`, with no `channel_id` at the
    // top. It used to fall through to the history branch and be dropped, so pressing
    // Enter on a channel left the pane as it was.
    // A live message belongs to the channel it was sent in. It used to be pushed into
    // whatever pane was open, so reading one channel could show another's line.
    #[test]
    fn a_live_message_stays_in_its_own_channel() {
        let mut app = App::new("x");
        apply_line(
            &mut app,
            &line(
                r#"{"kind":"reply","id":1,"ok":true,"data":{"sections":[{"name":"S","channel_ids":["C1","C2"]}],"channels":[{"id":"C1","name":"general"},{"id":"C2","name":"pxl"}]}}"#,
            ),
        );
        app.open_channel = Some(0);
        apply_line(
            &mut app,
            &line(
                r#"{"kind":"event","seq":1,"event":"message_new","data":{"channel_id":"C2","ts":"5.0","text":"from pxl"}}"#,
            ),
        );
        assert!(app.messages().is_empty());
        apply_line(
            &mut app,
            &line(
                r#"{"kind":"event","seq":2,"event":"message_new","data":{"channel_id":"C1","ts":"6.0","text":"from general"}}"#,
            ),
        );
        assert_eq!(app.messages().len(), 1);
        assert_eq!(app.messages_mut()[0].text, "from general");
    }

    // 459: 10.15's `notify me` decides whether the interruption happens at all, and `dms` counts
    // a direct message without a mention.
    #[test]
    fn the_notify_mode_decides_whether_the_toast_fires() {
        let mut app = App::new("x");
        app.self_id = "U9".to_string();
        apply_line(
            &mut app,
            &line(
                r#"{"kind":"reply","id":1,"ok":true,"data":{"sections":[{"name":"S","channel_ids":["C1","C2"]}],"channels":[{"id":"C1","name":"general"},{"id":"C2","name":"pxl"}]}}"#,
            ),
        );
        app.open_channel = Some(0);
        app.ui.set("notify", "nothing");
        apply_line(
            &mut app,
            &line(
                r#"{"kind":"event","seq":1,"event":"message_new","data":{"channel_id":"C2","ts":"5.0","user_id":"U2","text":"<@U9> look"}}"#,
            ),
        );
        assert!(app.toast.is_none(), "nothing means nothing, even a mention");
        app.ui.set("notify", "mentions");
        apply_line(
            &mut app,
            &line(
                r#"{"kind":"event","seq":2,"event":"message_new","data":{"channel_id":"C2","ts":"6.0","user_id":"U2","text":"<@U9> look"}}"#,
            ),
        );
        assert!(
            app.toast_live().is_some(),
            "mentions means mentions: {:?}",
            app.toast
        );
        // A direct message counts in `dms` mode without a mention, and the toast says which it
        // was rather than calling it a mention.
        app.rows[1].kind = crate::app::RowKind::Dm;
        app.ui.set("notify", "dms");
        app.toast = None;
        apply_line(
            &mut app,
            &line(
                r#"{"kind":"event","seq":3,"event":"message_new","data":{"channel_id":"C2","ts":"7.0","user_id":"U2","text":"hello"}}"#,
            ),
        );
        let toast = app.toast_live().unwrap_or_default().to_string();
        assert!(
            toast.contains("direct message"),
            "a DM says so: {:?}",
            toast
        );
    }

    // 475: a send that landed is forgotten, so its words cannot come back later.
    #[test]
    fn a_send_that_landed_is_forgotten() {
        let mut app = App::new("x");
        app.send_wait = vec![(7, "the words I wrote".to_string(), None)];
        apply_line(
            &mut app,
            &line(r#"{"kind":"reply","id":7,"ok":true,"data":{"ts":"100.0"}}"#),
        );
        assert!(app.send_wait.is_empty(), "the waiting send is forgotten");
        // And a refusal afterwards has nothing to put back.
        apply_line(
            &mut app,
            &line(
                r#"{"kind":"reply","id":7,"ok":false,"error":{"code":"msg_too_long","message":"too long"}}"#,
            ),
        );
        assert_eq!(app.draft, "", "so the composer stays empty");
    }

    // 474: a send Slack refuses is not a sent message: the words come back and the status keeps
    // Slack's own sentence. A refusal for some other request leaves the draft alone.
    #[test]
    fn a_refused_send_puts_the_words_back() {
        let mut app = App::new("x");
        app.send_wait = vec![(7, "the words I wrote".to_string(), None)];
        apply_line(
            &mut app,
            &line(
                r#"{"kind":"reply","id":7,"ok":false,"error":{"code":"msg_too_long","message":"message too long"}}"#,
            ),
        );
        assert_eq!(
            app.draft, "the words I wrote",
            "the words are back in the composer"
        );
        assert_eq!(app.status, "message too long", "with Slack's own words");
        assert!(app.send_wait.is_empty(), "and the send is no longer waiting");
        // A refusal that belongs to something else does not touch the composer.
        let mut app = App::new("x");
        app.send_wait = vec![(9, "still in flight".to_string(), None)];
        apply_line(
            &mut app,
            &line(
                r#"{"kind":"reply","id":11,"ok":false,"error":{"code":"channel_not_found","message":"no channel"}}"#,
            ),
        );
        assert_eq!(app.draft, "", "an unrelated refusal leaves the draft alone");
        assert!(
            !app.send_wait.is_empty(),
            "and the send is still waiting for its own answer"
        );
    }

    // a send refused after he has gone somewhere else keeps its words where they were typed: the
    // composer that is open now is one enter away from the wrong channel (review-log 698).
    #[test]
    fn a_refused_send_goes_back_to_where_it_was_typed() {
        let mut app = crate::fixture::app();
        let typed = app.words_key().expect("a channel is open");
        app.send_wait = vec![(7, "the words I wrote".to_string(), Some(typed.clone()))];
        // he moves on to another channel before the answer lands.
        let here = app.open_channel;
        let other = (0..app.rows.len())
            .find(|i| Some(*i) != here)
            .expect("the fixture has another channel");
        app.open(other);
        assert_ne!(
            app.words_key().as_deref(),
            Some(typed.as_str()),
            "he is in another channel now"
        );
        apply_line(
            &mut app,
            &line(
                r#"{"kind":"reply","id":7,"ok":false,"error":{"code":"channel_not_found","message":"no channel"}}"#,
            ),
        );
        assert_ne!(
            app.draft, "the words I wrote",
            "the composer that is open now is not where it was typed"
        );
        assert!(
            app.drafts.iter().any(|(k, v)| *k == typed && v == "the words I wrote"),
            "the words are kept with the place they were typed for"
        );
        assert!(
            app.status.contains("kept where they were typed"),
            "{}",
            app.status
        );
    }

    // words refused after he has typed others in the same place wait for them, in his own channel and in
    // one he has left, and come back there and nowhere else (review-log 707).
    #[test]
    fn refused_words_wait_for_the_newer_ones() {
        let refuse = |app: &mut App, id: u64| {
            let reply = format!(
                r#"{{"kind":"reply","id":{},"ok":false,"error":{{"code":"msg_too_long","message":"too long"}}}}"#,
                id
            );
            apply_line(app, &line(&reply));
        };
        for team in ["", "T1"] {
            let mut app = crate::fixture::app();
            app.team_id = team.to_string();
            let general = app.words_key();
            let thread = Some(app.reply_key("C2", "1766000000.000100"));
            app.send_wait = vec![
                (7, "first".to_string(), general.clone()),
                (8, "second".to_string(), general),
                (9, "a reply".to_string(), thread.clone()),
                (10, "another reply".to_string(), thread),
            ];
            app.draft_set("newer");
            refuse(&mut app, 7);
            assert_eq!(app.draft, "newer");
            assert_eq!(app.status, "too long · 1 unsent waiting in #general");

            app.open(0);
            assert_eq!(app.draft, "", "pxl does not get them");
            refuse(&mut app, 8);
            assert_eq!(app.draft, "");
            assert_eq!(app.status, "too long · 2 unsent waiting in #general");
            refuse(&mut app, 9);
            refuse(&mut app, 10);
            assert_eq!(app.draft, "");
            assert_eq!(
                app.status,
                "too long · 1 unsent waiting in a thread in #general"
            );

            app.open(1);
            assert_eq!(app.draft, "newer");
            for words in ["first", "second"] {
                app.draft_set("");
                assert!(app.give_back());
                assert_eq!(app.draft, words);
            }
            app.draft_set("");
            assert!(!app.give_back(), "the thread's are not the channel's");
            assert_eq!(app.draft, "");
        }
    }

    // a refused edit that waits behind the edit's newer words leaves with them when the message is
    // deleted, and neither is joined to the other (review-log 707).
    #[test]
    fn a_deleted_message_gives_up_every_edit_that_waits_with_it() {
        let mut app = crate::fixture::app();
        let m = app.messages()[3].clone();
        app.begin_edit(&m);
        app.draft_set("newer edit");
        let place = app.words_key();
        app.send_refused(place, "older edit", "ratelimited");
        assert_eq!(
            app.status,
            "ratelimited · 1 unsent waiting in an edit in #general"
        );
        apply_line(
            &mut app,
            &event(
                "message_deleted",
                r#"{"channel_id":"C2","ts":"1766000300.000400"}"#,
            ),
        );
        assert_eq!(app.editing, None);
        assert_eq!(app.draft, "newer edit");
        assert_eq!(
            app.status,
            "the message was deleted · 1 unsent waiting in #general"
        );
        app.draft_set("");
        assert!(app.give_back());
        assert_eq!(app.draft, "older edit");
    }

    // between a switch and the new workspace's answer the client does not know who the user is there, so
    // no message is taken for their own (review-log 707).
    #[test]
    fn a_switch_forgets_the_users_own_id() {
        let mut app = crate::fixture::app();
        app.team_id = "T1".to_string();
        app.self_id = "aarav".to_string();
        let m = app.messages()[3].clone();
        assert!(app.mine(&m));
        app.leave_workspace();
        app.team_id = "T2".to_string();
        assert_eq!(app.self_id, "");
        assert!(!app.mine(&m));
        assert!(!app.mentions_me("<@aarav> look"));
        apply_line(
            &mut app,
            &event(
                "session",
                r#"{"team_id":"T2","team_name":"other","user_id":"U2","state":"connecting"}"#,
            ),
        );
        assert_eq!(app.self_id, "U2");
    }

    // 455: a mention in another channel raises the toast, names who and where, and a muted
    // channel stays quiet.
    #[test]
    fn a_mention_elsewhere_raises_the_toast_unless_the_channel_is_muted() {
        let mut app = App::new("x");
        app.self_id = "U9".to_string();
        apply_line(
            &mut app,
            &line(
                r#"{"kind":"reply","id":1,"ok":true,"data":{"sections":[{"name":"S","channel_ids":["C1","C2"]}],"channels":[{"id":"C1","name":"general"},{"id":"C2","name":"pxl"}]}}"#,
            ),
        );
        app.open_channel = Some(0);
        apply_line(
            &mut app,
            &line(
                r#"{"kind":"event","seq":1,"event":"message_new","data":{"channel_id":"C2","ts":"5.0","user_id":"U2","text":"<@U9> look"}}"#,
            ),
        );
        let toast = app.toast_live().unwrap_or_default().to_string();
        assert!(
            toast.contains("mentioned you in #pxl"),
            "the toast names the channel: {:?}",
            toast
        );
        assert!(
            !toast.is_empty() && toast.contains("U2"),
            "and the author: {:?}",
            toast
        );
        // The same mention in a muted channel says nothing: 10.13's promise.
        app.raise_toast("");
        app.toast = None;
        app.toggle_mute("C2");
        apply_line(
            &mut app,
            &line(
                r#"{"kind":"event","seq":2,"event":"message_new","data":{"channel_id":"C2","ts":"6.0","user_id":"U2","text":"<@U9> again"}}"#,
            ),
        );
        assert!(app.toast.is_none(), "a muted channel raises no toast");
    }

    // An edit lands on the row already on screen, and a delete marks it rather than
    // making the row disappear under the reader.
    #[test]
    fn an_edit_and_a_delete_land_on_the_row() {
        let mut app = App::new("x");
        app.open_channel = Some(0);
        app.rows.push(crate::app::Row {
            id: "C1".into(),
            name: "general".into(),
            user: String::new(),
            kind: crate::app::RowKind::Channel,
            unread: 0,
            mention: 0,
            muted: false,
            presence: crate::app::Presence::Unknown,
            last_read: String::new(),
            latest: String::new(),
            member: true,
            archived: false,
        });
        apply_line(
            &mut app,
            &line(
                r#"{"kind":"event","seq":1,"event":"message_new","data":{"channel_id":"C1","ts":"5.0","text":"before"}}"#,
            ),
        );
        apply_line(
            &mut app,
            &line(
                r#"{"kind":"event","seq":2,"event":"message_changed","data":{"channel_id":"C1","ts":"5.0","text":"after"}}"#,
            ),
        );
        assert_eq!(app.messages_mut()[0].text, "after");
        apply_line(
            &mut app,
            &line(
                r#"{"kind":"event","seq":3,"event":"message_deleted","data":{"channel_id":"C1","ts":"5.0"}}"#,
            ),
        );
        assert!(app.messages_mut()[0].is_deleted);
        assert_eq!(app.messages().len(), 1);
    }

    fn event(name: &str, data: &str) -> Line {
        line(&format!(
            r#"{{"kind":"event","seq":1,"event":"{}","data":{}}}"#,
            name, data
        ))
    }

    // a live event from a workspace that is not open touches nothing on screen: no toast, no row, and
    // not the upload line. the same events from the open one do (review-log 705).
    #[test]
    fn a_live_event_from_another_workspace_is_dropped() {
        let mut app = crate::fixture::app();
        app.team_id = "T1".to_string();
        app.self_id = "U1".to_string();
        app.status = "as it was".to_string();
        app.upload_name = Some("big.png".to_string());
        app.upload_percent = 40;
        app.upload_id = "F1".to_string();
        for (name, data) in [
            (
                "message_new",
                r#"{"team_id":"T2","channel_id":"C1","ts":"1766000400.000500","user_id":"U2","text":"<@U1> look"}"#,
            ),
            (
                "message_new",
                r#"{"team_id":"T2","channel_id":"C2","ts":"1766000400.000500","user_id":"U2","text":"theirs"}"#,
            ),
            (
                "message_changed",
                r#"{"team_id":"T2","channel_id":"C2","ts":"1766000300.000400","text":"theirs"}"#,
            ),
            (
                "message_changed",
                r#"{"team_id":"T2","channel_id":"C2","ts":"1766000300.000400","subtype":"message_deleted"}"#,
            ),
            (
                "message_deleted",
                r#"{"team_id":"T2","channel_id":"C2","ts":"1766000300.000400"}"#,
            ),
            (
                "upload_progress",
                r#"{"team_id":"T2","upload_id":"F2","name":"theirs.png","percent":90}"#,
            ),
            (
                "upload_failed",
                r#"{"team_id":"T2","upload_id":"F2","name":"theirs.png","error":"too large"}"#,
            ),
            (
                "send_result",
                r#"{"team_id":"T2","channel_id":"C2","files":1}"#,
            ),
        ] {
            apply_line(&mut app, &event(name, data));
            assert_eq!(app.toast, None, "{} {}", name, data);
            assert_eq!(app.status, "as it was", "{} {}", name, data);
            assert_eq!(app.messages().len(), 4, "{} {}", name, data);
            assert_eq!(app.messages()[3].text, "on it", "{} {}", name, data);
            assert!(!app.messages()[3].is_deleted, "{} {}", name, data);
            assert_eq!(app.upload_name.as_deref(), Some("big.png"), "{}", name);
            assert_eq!(app.upload_percent, 40, "{}", name);
            assert_eq!(app.upload_id, "F1", "{}", name);
        }
        apply_line(
            &mut app,
            &event(
                "message_new",
                r#"{"team_id":"T1","channel_id":"C1","ts":"1766000400.000500","user_id":"U2","text":"<@U1> look"}"#,
            ),
        );
        assert_eq!(app.status, "mentioned in #pxl");
        apply_line(
            &mut app,
            &event(
                "send_result",
                r#"{"team_id":"T1","channel_id":"C2","files":1}"#,
            ),
        );
        assert_eq!(app.upload_name, None);
    }

    // the end of an upload is an event from the workspace it was started in, which is dropped after a
    // switch, so the switch takes its line and the id esc would cancel (review-log 705).
    #[test]
    fn a_switch_takes_the_upload_line_with_it() {
        let mut app = crate::fixture::app();
        app.upload_name = Some("big.png".to_string());
        app.upload_percent = 40;
        app.upload_id = "F1".to_string();
        app.save_name = Some("big.iso".to_string());
        app.save_percent = Some(42);
        app.leave_workspace();
        assert_eq!(app.save_name, None, "a save's line too (review-log 706)");
        assert_eq!(app.save_percent, None);
        assert_eq!(app.upload_name, None);
        assert_eq!(app.upload_percent, 0);
        assert_eq!(app.upload_id, "");
    }

    // an edit open on a message closes when the message is deleted, in both shapes a delete comes in.
    // what he typed is put where he can see it, and the line says where (review-log 705).
    #[test]
    fn an_open_edit_closes_when_its_message_is_deleted() {
        for (name, data) in [
            (
                "message_deleted",
                r#"{"channel_id":"C2","ts":"1766000300.000400"}"#,
            ),
            (
                "message_changed",
                r#"{"channel_id":"C2","ts":"1766000300.000400","subtype":"message_deleted"}"#,
            ),
        ] {
            // changed words, over an empty composer.
            let mut app = crate::fixture::app();
            let m = app.messages()[3].clone();
            app.begin_edit(&m);
            app.draft_set("on it now");
            apply_line(
                &mut app,
                &event(
                    "message_deleted",
                    r#"{"channel_id":"C2","ts":"1766000000.000100"}"#,
                ),
            );
            assert_eq!(
                app.editing.as_deref(),
                Some("1766000300.000400"),
                "another message's delete leaves it open"
            );
            apply_line(&mut app, &event(name, data));
            assert!(app.messages()[3].is_deleted, "{}", name);
            assert_eq!(app.editing, None, "{}", name);
            assert_eq!(app.editing_channel, None, "{}", name);
            assert_eq!(app.draft, "on it now", "{}", name);
            assert_eq!(app.words_key().as_deref(), Some("C2"), "{}", name);
            assert_eq!(
                app.status, "the message was deleted · the words are in its channel's composer",
                "{}", name
            );

            // words he had not touched are the deleted message's own.
            let mut app = crate::fixture::app();
            app.begin_edit(&m);
            assert_eq!(app.draft, "on it");
            apply_line(&mut app, &event(name, data));
            assert_eq!(app.editing, None, "{}", name);
            assert_eq!(app.draft, "", "{}", name);
            assert_eq!(app.status, "the message was deleted", "{}", name);

            // a message half written under the edit comes back, and is not replaced.
            let mut app = crate::fixture::app();
            app.draft_set("for the channel");
            app.begin_edit(&m);
            app.draft_set("on it now");
            apply_line(&mut app, &event(name, data));
            assert_eq!(app.draft, "for the channel", "{}", name);
            assert_eq!(
                app.status, "the message was deleted · 1 unsent waiting in #general",
                "{}", name
            );
            assert!(app.drafts.iter().all(|(key, _)| !key.contains("/edit/")));
            // once the channel's own words are out of the way the edit's come back (review-log 707).
            app.draft_set("");
            assert!(app.give_back());
            assert_eq!(app.draft, "on it now", "{}", name);
        }
    }

    // the words of an edited reply go back to its thread, not to the whole channel (review-log 705).
    #[test]
    fn an_edit_of_a_deleted_reply_goes_to_its_thread() {
        let mut app = crate::fixture::app();
        let mut reply = app.messages()[3].clone();
        reply.ts = "1766000400.000500".to_string();
        reply.thread_ts = Some("1766000000.000100".to_string());
        app.thread_open = true;
        app.thread_root = Some("1766000000.000100".to_string());
        app.thread_channel = Some("C2".to_string());
        app.thread_messages = vec![reply.clone()];
        app.begin_edit(&reply);
        app.draft_set("on it now");
        apply_line(
            &mut app,
            &event(
                "message_deleted",
                r#"{"channel_id":"C2","ts":"1766000400.000500"}"#,
            ),
        );
        assert_eq!(app.editing, None);
        assert_eq!(app.draft, "on it now");
        assert_eq!(app.words_key().as_deref(), Some("C2/1766000000.000100"));
        assert_eq!(
            app.status,
            "the message was deleted · the words are in its thread's composer"
        );
    }

    // a message deleted before its page was loaded is a deleted one in all three pages it can come in:
    // the channel's first, an older one and a thread's (review-log 714).
    #[test]
    fn a_page_says_which_messages_are_deleted() {
        let mut app = crate::fixture::app();
        let stone = r#"{"ts":"1766000100.000100","user_id":"bob","text":"","deleted":true}"#;
        let live = r#"{"ts":"1766000200.000100","user_id":"bob","text":"still here"}"#;
        apply_line(
            &mut app,
            &line(&format!(
                r#"{{"kind":"reply","id":1,"ok":true,"data":{{"channel":{{"id":"C2"}},"messages":[{},{}]}}}}"#,
                stone, live
            )),
        );
        let flags = |rows: &[oblak_store::Message]| -> Vec<bool> {
            rows.iter().map(|m| m.is_deleted).collect()
        };
        assert_eq!(flags(app.messages()), vec![true, false]);
        apply_line(
            &mut app,
            &line(
                r#"{"kind":"reply","id":2,"ok":true,"data":{"channel_id":"C2","messages":[{"ts":"1766000050.000100","user_id":"bob","text":"","deleted":true}],"reached_start":true}}"#,
            ),
        );
        assert_eq!(flags(app.messages()), vec![true, true, false]);
        app.thread_asked = Some("1766000100.000100".to_string());
        apply_line(
            &mut app,
            &line(&format!(
                r#"{{"kind":"reply","id":3,"ok":true,"data":{{"channel_id":"C2","root_ts":"1766000100.000100","replies":[{},{}],"participants":[]}}}}"#,
                stone, live
            )),
        );
        assert_eq!(flags(&app.thread_messages), vec![true, false]);
    }

    // slack does not repeat a delete made while nothing was listening, so the next page is what says it:
    // a message it should hold and does not is gone, and the words of its edit go where they can be
    // reached. one from before the page, or newer than the page, may well be there (review-log 714).
    #[test]
    fn a_page_without_the_edited_message_gives_its_words_back() {
        let old = r#"{"ts":"1766000000.000100","user_id":"alice","text":"morning all"}"#;
        let next = r#"{"ts":"1766000360.000600","user_id":"bob","text":"later"}"#;
        let same = r#"{"ts":"1766000300.000400","user_id":"aarav","text":"on it"}"#;
        let stone = r#"{"ts":"1766000300.000400","user_id":"aarav","text":"","deleted":true}"#;
        for (ts, rows, gone) in [
            ("1766000300.000400", vec![old, next], true),
            ("1766000300.000400", vec![old, stone, next], true),
            // it was the newest of all, so nothing on the page is newer.
            ("1766000300.000400", vec![old], true),
            ("1766000300.000400", vec![old, same], false),
            ("1766000300.000400", vec![next], false),
            ("1766000300.000400", vec![], false),
            // sent while the page was on its way.
            ("9999999999.000100", vec![old, next], false),
        ] {
            for open in [true, false] {
                let mut app = crate::fixture::app();
                let mut m = app.messages()[3].clone();
                m.ts = ts.to_string();
                app.begin_edit(&m);
                app.draft_set("on it now");
                if !open {
                    app.end_edit();
                    assert_eq!(app.draft, "");
                }
                apply_line(
                    &mut app,
                    &line(&format!(
                        r#"{{"kind":"reply","id":1,"ok":true,"data":{{"channel":{{"id":"C2"}},"messages":[{}]}}}}"#,
                        rows.join(",")
                    )),
                );
                let still = open && !gone;
                assert_eq!(app.editing.is_some(), still, "{} {:?} {}", ts, rows, open);
                let words = if open || gone { "on it now" } else { "" };
                assert_eq!(app.draft, words, "{} {:?} {}", ts, rows, open);
                if gone {
                    assert_eq!(app.words_key().as_deref(), Some("C2"));
                    let said = if open {
                        "the message was deleted · the words are in its channel's composer"
                    } else {
                        "a message you were editing was deleted · the words are in its channel's composer"
                    };
                    assert_eq!(app.status, said);
                }
            }
        }
    }

    // a channel's page does not hold the replies of its threads, so only the thread's own page can say
    // that one is gone (review-log 714).
    #[test]
    fn only_the_threads_page_says_a_reply_is_gone() {
        let mut app = crate::fixture::app();
        let mut reply = app.messages()[3].clone();
        reply.ts = "1766000200.000500".to_string();
        reply.thread_ts = Some("1766000000.000100".to_string());
        app.begin_edit(&reply);
        app.draft_set("on it now");
        app.end_edit();
        apply_line(
            &mut app,
            &line(
                r#"{"kind":"reply","id":1,"ok":true,"data":{"channel":{"id":"C2"},"messages":[{"ts":"1766000000.000100","text":"morning all"},{"ts":"1766000300.000400","text":"on it"}]}}"#,
            ),
        );
        assert_eq!(
            app.drafts,
            vec![(
                "C2/edit/1766000200.000500".to_string(),
                "on it now".to_string()
            )]
        );
        app.thread_asked = Some("1766000000.000100".to_string());
        apply_line(
            &mut app,
            &line(
                r#"{"kind":"reply","id":2,"ok":true,"data":{"channel_id":"C2","root_ts":"1766000000.000100","replies":[{"ts":"1766000000.000100","text":"morning all"},{"ts":"1766000100.000100","text":"one"},{"ts":"1766000250.000100","text":"two"}],"participants":[]}}"#,
            ),
        );
        assert_eq!(app.words_key().as_deref(), Some("C2/1766000000.000100"));
        assert_eq!(app.draft, "on it now");
        assert_eq!(
            app.status,
            "a message you were editing was deleted · the words are in its thread's composer"
        );
    }

    // an edit of the fixture's own message, moved to this ts, with words he changed and put away.
    fn with_an_edit_put_away(ts: &str, root: Option<&str>) -> App {
        let mut app = crate::fixture::app();
        let mut m = app.messages()[3].clone();
        m.ts = ts.to_string();
        m.thread_ts = root.map(|r| r.to_string());
        app.begin_edit(&m);
        app.draft_set("on it now");
        app.end_edit();
        assert_eq!(app.draft, "");
        app
    }

    // a page that starts where the channel does says that anything older than it is gone, also when
    // nothing is left on it. one that does not say so, or says it with something else than a yes, still
    // speaks only for itself (review-log 716).
    #[test]
    fn a_page_from_the_channels_start_says_what_is_gone_before_it() {
        let next = r#"{"ts":"1766000360.000600","user_id":"bob","text":"later"}"#;
        let same = r#"{"ts":"1766000300.000400","user_id":"aarav","text":"on it"}"#;
        for (ts, rows, start, gone) in [
            ("1766000300.000400", next, "true", true),
            ("1766000300.000400", "", "true", true),
            ("1766000300.000400", same, "true", false),
            ("1766000300.000400", next, "false", false),
            ("1766000300.000400", "", "false", false),
            ("1766000300.000400", next, r#""yes""#, false),
            // sent while the page was on its way.
            ("9999999999.000100", "", "true", false),
        ] {
            let mut app = with_an_edit_put_away(ts, None);
            apply_line(
                &mut app,
                &line(&format!(
                    r#"{{"kind":"reply","id":1,"ok":true,"data":{{"channel":{{"id":"C2"}},"messages":[{}],"reached_start":{}}}}}"#,
                    rows, start
                )),
            );
            let (words, said) = if gone {
                (
                    "on it now",
                    "a message you were editing was deleted · the words are in its channel's composer",
                )
            } else {
                ("", "beginning of the channel")
            };
            assert_eq!(app.draft, words, "{} {:?} {}", ts, rows, start);
            assert_eq!(app.status, said, "{} {:?} {}", ts, rows, start);
        }
    }

    // an older page speaks for everything from its first row up to where it was asked to end, which is
    // further than its last row when the deleted message was the newest on it. a page that answers
    // another request does not know that end (review-log 716).
    #[test]
    fn an_older_page_says_which_edited_message_is_gone() {
        let before = r#"{"ts":"1765980000.000100","user_id":"bob","text":"before it"}"#;
        let after = r#"{"ts":"1765995000.000100","user_id":"bob","text":"after it"}"#;
        let same = r#"{"ts":"1765990000.000100","user_id":"aarav","text":"on it"}"#;
        for (rows, start, id, gone) in [
            (before, false, 5, true),
            (after, true, 5, true),
            ("", true, 5, true),
            (after, false, 5, false),
            (same, true, 5, false),
            (before, false, 6, false),
        ] {
            let mut app = with_an_edit_put_away("1765990000.000100", None);
            app.history_before = Some((5, "1766000000.000100".to_string()));
            apply_line(
                &mut app,
                &line(&format!(
                    r#"{{"kind":"reply","id":{},"ok":true,"data":{{"channel_id":"C2","messages":[{}],"reached_start":{}}}}}"#,
                    id, rows, start
                )),
            );
            let (words, said) = if gone {
                (
                    "on it now",
                    "a message you were editing was deleted · the words are in its channel's composer",
                )
            } else {
                ("", "3 unread · 1 mention")
            };
            assert_eq!(app.draft, words, "{:?} {} {}", rows, start, id);
            assert_eq!(app.status, said, "{:?} {} {}", rows, start, id);
            assert_eq!(app.history_before.is_some(), id == 6);
        }
    }

    // the same for a thread: one page with only the root left on it, or the last of several
    // (review-log 716).
    #[test]
    fn a_whole_thread_says_which_edited_reply_is_gone() {
        let root = "1766000000.000100";
        let page = |app: &mut App, replies: &str, next: &str| {
            apply_line(
                app,
                &line(&format!(
                    r#"{{"kind":"reply","id":1,"ok":true,"data":{{"channel_id":"C2","root_ts":"1766000000.000100","replies":[{{"ts":"1766000000.000100","text":"morning all"}}{}],"participants":[],"next_cursor":"{}"}}}}"#,
                    replies, next
                )),
            );
        };
        let said = "a message you were editing was deleted · the words are in its thread's composer";

        let mut app = with_an_edit_put_away("1766000200.000500", Some(root));
        app.thread_asked = Some(root.to_string());
        page(&mut app, "", "");
        assert_eq!(app.words_key().as_deref(), Some("C2/1766000000.000100"));
        assert_eq!(app.draft, "on it now");
        assert_eq!(app.status, said);

        let mut app = with_an_edit_put_away("1766000200.000500", Some(root));
        app.thread_asked = Some(root.to_string());
        page(&mut app, r#",{"ts":"1766000300.000400","text":"on it"}"#, "p2");
        assert_eq!(app.draft, "", "it can be on the page before this one");
        app.thread_paging = true;
        page(&mut app, r#",{"ts":"1766000250.000100","text":"two"}"#, "");
        assert_eq!(app.draft, "on it now");
        assert_eq!(app.status, said);
    }

    // a thread that is gone whole has no page, only a refusal. the words go to the channel, because the
    // thread's composer cannot be opened again. another reason, or the answer to another request, says
    // nothing about the thread (review-log 717).
    #[test]
    fn a_refused_thread_says_its_edited_reply_is_gone() {
        let root = "1766000000.000100";
        for (id, code, asked, gone) in [
            (5, "thread_not_found", root, true),
            (6, "thread_not_found", root, false),
            (5, "ratelimited", root, false),
            (5, "thread_not_found", "1766000180.000200", false),
        ] {
            let mut app = with_an_edit_put_away("1766000200.000500", Some(root));
            app.thread_request = Some((5, "C2".to_string(), asked.to_string()));
            apply_line(
                &mut app,
                &line(&format!(
                    r#"{{"kind":"reply","id":{},"ok":false,"error":{{"code":"{}","message":"{}"}}}}"#,
                    id, code, code
                )),
            );
            let (words, said) = if gone {
                (
                    "on it now",
                    "a message you were editing was deleted · the words are in its channel's composer",
                )
            } else {
                ("", code)
            };
            assert_eq!(app.words_key().as_deref(), Some("C2"), "{id} {code} {asked}");
            assert_eq!(app.draft, words, "{id} {code} {asked}");
            assert_eq!(app.status, said, "{id} {code} {asked}");
            assert_eq!(app.thread_request.is_some(), id == 6, "{id} {code} {asked}");
        }
    }

    // a refused edit waits with its message only while `e` can open that message. once it is deleted
    // the words go to the channel, open or not, and the line says so (review-log 705).
    #[test]
    fn a_refused_edit_of_a_deleted_message_goes_to_its_channel() {
        let refusal = line(
            r#"{"kind":"reply","id":7,"ok":false,"error":{"code":"message_not_found","message":"message_not_found"}}"#,
        );
        for (deleted, channel_open, draft, kept, status) in [
            (
                true,
                true,
                "on it now",
                "",
                "message_not_found · the words are in its channel's composer",
            ),
            (
                true,
                false,
                "",
                "on it now",
                "message_not_found · the words are in its channel's composer",
            ),
            (
                false,
                true,
                "",
                "",
                "message_not_found · the words are kept with their message",
            ),
        ] {
            let mut app = crate::fixture::app();
            app.team_id = "T1".to_string();
            app.messages_mut()[3].is_deleted = deleted;
            let place = app.edit_key("C2", "1766000300.000400");
            app.send_wait = vec![(7, "on it now".to_string(), Some(place))];
            if !channel_open {
                app.open(0);
                assert_eq!(app.open_channel_id(), "C1");
            }
            apply_line(&mut app, &refusal);
            assert_eq!(app.draft, draft, "{} {}", deleted, channel_open);
            assert_eq!(app.kept_draft("C2"), kept, "{} {}", deleted, channel_open);
            assert_eq!(app.status, status, "{} {}", deleted, channel_open);
        }
    }

    // the smaller events of a workspace that is not open leave this one as it was, and the same events
    // from the open one land (review-log 706).
    #[test]
    fn a_smaller_event_from_another_workspace_is_dropped() {
        let mut app = crate::fixture::app();
        app.team_id = "T1".to_string();
        app.self_id = "U1".to_string();
        app.rows[4].user = "U2".to_string();
        app.thread_open = true;
        app.thread_root = Some("1766000000.000100".to_string());
        app.thread_channel = Some("C2".to_string());
        app.head_members = 5;
        app.status = "as it was".to_string();
        let seen = |app: &App| {
            (
                app.messages()[3].reactions.len(),
                app.rows[1].unread,
                app.typing.len(),
                app.rows[4].presence == Presence::Away,
                app.own_status.clone(),
                app.rows[1].name.clone(),
                app.head_members,
                app.thread_following,
                app.save_percent,
                app.status.clone(),
            )
        };
        let events = [
            (
                "reactions_changed",
                r#""channel_id":"C2","ts":"1766000300.000400","emoji":"tada","action":"added""#,
            ),
            (
                "read_state_changed",
                r#""channel_id":"C2","latest":"1766000300.000400""#,
            ),
            ("typing_start", r#""channel_id":"C2","user_id":"U2""#),
            ("presence_changed", r#""user_id":"U2","presence":"away""#),
            ("user_upsert", r#""id":"U1","status_text":"shipping""#),
            ("channel_upsert", r#""id":"C2","name":"renamed""#),
            ("members_changed", r#""channel_id":"C2","added":["U3"]"#),
            (
                "thread_upsert",
                r#""channel_id":"C2","root_ts":"1766000000.000100","subscribed":true"#,
            ),
            ("save_progress", r#""name":"big.iso","percent":42"#),
            ("rate_limited", r#""wait":12"#),
        ];
        for (name, data) in events {
            let data = format!(r#"{{"team_id":"T2",{}}}"#, data);
            apply_line(&mut app, &event(name, &data));
            assert_eq!(
                seen(&app),
                (
                    0,
                    3,
                    0,
                    false,
                    "".to_string(),
                    "general".to_string(),
                    5,
                    false,
                    None,
                    "as it was".to_string()
                ),
                "{}",
                name
            );
        }
        for (name, data) in events {
            let data = format!(r#"{{"team_id":"T1",{}}}"#, data);
            apply_line(&mut app, &event(name, &data));
        }
        assert_eq!(
            seen(&app),
            (
                1,
                0,
                1,
                true,
                "shipping".to_string(),
                "renamed".to_string(),
                6,
                true,
                Some(42),
                "slack is rate limiting us, retrying in 12s".to_string()
            )
        );
    }

    // an edit put away by a change of channel gives up its words when its message is deleted: they go
    // where an open edit's do, and words he had not changed go with the message (review-log 706).
    #[test]
    fn an_edit_put_away_gives_its_words_back_when_its_message_is_deleted() {
        for (name, data) in [
            (
                "message_deleted",
                r#"{"channel_id":"C2","ts":"1766000300.000400"}"#,
            ),
            (
                "message_changed",
                r#"{"channel_id":"C2","ts":"1766000300.000400","subtype":"message_deleted"}"#,
            ),
        ] {
            let mut app = crate::fixture::app();
            let m = app.messages()[3].clone();
            app.begin_edit(&m);
            app.draft_set("on it now");
            app.open(0);
            assert_eq!(app.open_channel_id(), "C1");
            apply_line(&mut app, &event(name, data));
            assert_eq!(app.draft, "", "C1 does not get them");
            assert_eq!(
                app.drafts,
                vec![("C2".to_string(), "on it now".to_string())],
                "{}",
                name
            );
            assert_eq!(
                app.status,
                "a message you were editing was deleted · the words are in its channel's composer"
            );
            app.open(1);
            assert_eq!(app.draft, "on it now", "{}", name);

            // nothing of his in it, so nothing is kept and nothing is said.
            let mut app = crate::fixture::app();
            app.begin_edit(&m);
            app.open(0);
            app.status = "as it was".to_string();
            apply_line(&mut app, &event(name, data));
            assert!(app.drafts.is_empty(), "{}: {:?}", name, app.drafts);
            assert_eq!(app.status, "as it was", "{}", name);
        }
    }

    // with the thread closed no row says the message was a reply, and it still goes to the thread: when
    // the edit was put away, and when it was sent and refused on either side of the delete
    // (review-log 706).
    #[test]
    fn an_edit_of_a_reply_finds_its_thread_after_the_pane_is_closed() {
        let deleted = event(
            "message_deleted",
            r#"{"channel_id":"C2","ts":"1766000400.000500"}"#,
        );
        let refusal = line(
            r#"{"kind":"reply","id":7,"ok":false,"error":{"code":"message_not_found","message":"message_not_found"}}"#,
        );
        for (sent, lines, status) in [
            (
                false,
                vec![&deleted],
                "a message you were editing was deleted · the words are in its thread's composer",
            ),
            (
                true,
                vec![&deleted, &refusal],
                "message_not_found · the words are in its thread's composer",
            ),
            (
                true,
                vec![&refusal, &deleted],
                "a message you were editing was deleted · the words are in its thread's composer",
            ),
        ] {
            let mut app = crate::fixture::app();
            let mut reply = app.messages()[3].clone();
            reply.ts = "1766000400.000500".to_string();
            reply.thread_ts = Some("1766000000.000100".to_string());
            app.thread_open = true;
            app.thread_root = Some("1766000000.000100".to_string());
            app.thread_channel = Some("C2".to_string());
            app.thread_messages = vec![reply.clone()];
            app.begin_edit(&reply);
            if sent {
                let place = app.edit_key("C2", "1766000400.000500");
                app.send_wait = vec![(7, "on it now".to_string(), Some(place))];
                app.draft_set("");
                app.end_edit();
            } else {
                app.draft_set("on it now");
            }
            app.open(0);
            assert!(app.thread_messages.is_empty(), "the row is gone");
            for l in lines {
                apply_line(&mut app, l);
            }
            assert_eq!(
                app.drafts,
                vec![(
                    "C2/1766000000.000100".to_string(),
                    "on it now".to_string()
                )]
            );
            assert_eq!(app.status, status);
        }
    }

    // the delete of a message in a workspace he has left is dropped here, except for the words of his
    // own edit: they wait in that workspace's channel (review-log 706).
    #[test]
    fn an_edit_put_away_in_another_workspace_gives_its_words_back() {
        let mut app = crate::fixture::app();
        app.team_id = "T1".to_string();
        let m = app.messages()[3].clone();
        app.begin_edit(&m);
        app.draft_set("on it now");
        app.leave_workspace();
        app.team_id = "T2".to_string();
        apply_line(
            &mut app,
            &event(
                "message_changed",
                r#"{"team_id":"T1","channel_id":"C2","ts":"1766000300.000400","subtype":"message_deleted"}"#,
            ),
        );
        assert_eq!(app.draft, "");
        assert_eq!(
            app.drafts,
            vec![("T1/C2".to_string(), "on it now".to_string())]
        );
        assert_eq!(
            app.status,
            "a message you were editing in another workspace was deleted · the words are in its channel's composer"
        );
    }

    // a dm the sidebar does not list is drawn by its person's name: the reply's, or one the client
    // knows, or the one it asks for. the id is only what stands there until then (review-log 706).
    #[test]
    fn a_dm_the_sidebar_does_not_list_has_a_name() {
        let open = |name: &str| {
            line(&format!(
                r#"{{"kind":"reply","id":0,"ok":true,"data":{{"channel":{{"id":"D9","name":"{}","kind":"dm","user":"U9"}},"messages":[]}}}}"#,
                name
            ))
        };
        for (sent, known, drawn) in [
            ("alice", "", "alice"),
            ("", "alice", "alice"),
            ("", "", "D9"),
        ] {
            let mut app = crate::fixture::app();
            if !known.is_empty() {
                app.names.push(("U9".to_string(), known.to_string()));
            }
            app.opening = Some("D9".to_string());
            apply_line(&mut app, &open(sent));
            let row = app.open_row().expect("the dm is open");
            assert_eq!(row.id, "D9");
            assert_eq!(row.user, "U9");
            assert_eq!(row.name, drawn);
            if drawn == "D9" {
                assert!(app.names_wanted);
                assert_eq!(app.unnamed(), vec!["U9".to_string()]);
                apply_line(
                    &mut app,
                    &line(
                        r#"{"kind":"reply","id":0,"ok":true,"data":{"people":[{"id":"U9","display_name":"alice"}]}}"#,
                    ),
                );
                assert_eq!(app.open_row().expect("still open").name, "alice");
                assert!(app.unnamed().is_empty());
            }
        }
    }

    // search answers `{query, page, total, results[]}`; the pane draws `total` in the
    // header and the rows from `results`, so both have to land.
    #[test]
    fn a_search_reply_fills_the_pane() {
        let mut app = App::new("x");
        // The key opens the pane before it asks (review-log 679).
        app.search_open = true;
        apply_line(
            &mut app,
            &line(
                r#"{"kind":"reply","id":9,"ok":true,"data":{"query":"deploy","page":1,"total":7,"results":[{"channel_id":"C1","channel_name":"general","user_id":"bob","ts":"2.0","text":"green"},{"channel_id":"C2","channel_name":"pxl","ts":"1.0","text":"failed"}]}}"#,
            ),
        );
        assert!(app.search_open);
        assert_eq!(app.search_total, 7);
        assert_eq!(app.search_hits.len(), 2);
        assert_eq!(app.search_hits[0].channel_name, "general");
        assert_eq!(app.search_hits[1].user_id, None);
    }

    // A file on a message is a chip with a name, and the save reply says where the
    // bytes went: both are what the row and the status line draw.
    #[test]
    fn a_file_lands_on_the_row_and_a_save_says_where() {
        let mut app = App::new("x");
        app.rows.push(crate::app::Row {
            id: "C1".into(),
            name: "general".into(),
            user: String::new(),
            kind: crate::app::RowKind::Channel,
            unread: 0,
            mention: 0,
            muted: false,
            presence: crate::app::Presence::Unknown,
            last_read: String::new(),
            latest: String::new(),
            member: true,
            archived: false,
        });
        app.open_channel = Some(0);
        apply_line(
            &mut app,
            &line(
                r#"{"kind":"reply","id":1,"ok":true,"data":{"channel":{"id":"C1"},"messages":[{"ts":"5.0","text":"here","files":[{"id":"F1","name":"notes.txt","mimetype":"text/plain","size":2048},{"name":"no-id"}]}],"reached_start":true}}"#,
            ),
        );
        assert_eq!(app.messages_mut()[0].files.len(), 1);
        assert_eq!(
            app.messages_mut()[0].files[0],
            oblak_store::FileRef {
                id: "F1".to_string(),
                name: "notes.txt".to_string(),
                size: 2048,
                mimetype: "text/plain".to_string(),
                ..Default::default()
            }
        );
        apply_line(
            &mut app,
            &line(
                r#"{"kind":"reply","id":2,"ok":true,"data":{"path":"C:/Temp/oblak/notes.txt","bytes":2048}}"#,
            ),
        );
        assert_eq!(app.last_saved.as_deref(), Some("C:/Temp/oblak/notes.txt"));
        assert!(app.status.contains("saved to"));
    }

    // Reactions arrive on the row, and the event that follows keeps them honest:
    // added bumps the count, removed takes one off and drops the name at zero.
    #[test]
    fn reactions_land_and_follow_their_event() {
        let mut app = App::new("x");
        app.rows.push(crate::app::Row {
            id: "C1".into(),
            name: "general".into(),
            user: String::new(),
            kind: crate::app::RowKind::Channel,
            unread: 0,
            mention: 0,
            muted: false,
            presence: crate::app::Presence::Unknown,
            last_read: String::new(),
            latest: String::new(),
            member: true,
            archived: false,
        });
        app.open_channel = Some(0);
        let rea = |name: &str, count: u32, mine: bool| oblak_store::Reaction {
            name: name.to_string(),
            count,
            mine,
            maybe_mine: false,
            cut: false,
        };
        apply_line(
            &mut app,
            &line(
                r#"{"kind":"reply","id":1,"ok":true,"data":{"channel":{"id":"C1"},"messages":[{"ts":"5.0","text":"green","reactions":[{"name":"tada","count":2,"users":["U1","U2"]}]}],"reached_start":true}}"#,
            ),
        );
        assert_eq!(app.messages_mut()[0].reactions, vec![rea("tada", 2, false)]);
        app.self_id = "U9".into();
        // each step is one event: whose it is, what it does, and what the row says after it. ours comes
        // twice, from the command and from slack's echo, and counts once (review-log 713).
        for (user, emoji, action, want) in [
            ("U3", "tada", "added", vec![rea("tada", 3, false)]),
            ("U9", "tada", "added", vec![rea("tada", 4, true)]),
            ("U9", "tada", "added", vec![rea("tada", 4, true)]),
            ("U3", "tada", "removed", vec![rea("tada", 3, true)]),
            ("U9", "tada", "removed", vec![rea("tada", 2, false)]),
            ("U9", "tada", "removed", vec![rea("tada", 2, false)]),
            (
                "U3",
                "heart",
                "added",
                vec![rea("tada", 2, false), rea("heart", 1, false)],
            ),
            ("U3", "heart", "removed", vec![rea("tada", 2, false)]),
            (
                "U9",
                "heart",
                "added",
                vec![rea("tada", 2, false), rea("heart", 1, true)],
            ),
            ("U9", "heart", "removed", vec![rea("tada", 2, false)]),
            ("U9", "heart", "removed", vec![rea("tada", 2, false)]),
        ] {
            let data = format!(
                r#"{{"channel_id":"C1","ts":"5.0","user_id":"{}","emoji":"{}","action":"{}"}}"#,
                user, emoji, action
            );
            apply_line(&mut app, &event("reactions_changed", &data));
            assert_eq!(app.messages_mut()[0].reactions, want, "{}", data);
        }
        // before the connect has said who we are nobody's is ours, and neither is one that names nobody.
        app.self_id.clear();
        for user in [r#""user_id":"","#, ""] {
            let data = format!(
                r#"{{{}"channel_id":"C1","ts":"5.0","emoji":"tada","action":"added"}}"#,
                user
            );
            apply_line(&mut app, &event("reactions_changed", &data));
        }
        assert_eq!(app.messages_mut()[0].reactions, vec![rea("tada", 4, false)]);
    }

    // slack names only some of the people on a reaction with very many, so a page can leave ours out.
    // the first event of ours counts then, whichever way it goes, and its echo still does not. a list
    // that names everybody is believed (review-log 714).
    #[test]
    fn our_own_reaction_counts_once_when_the_page_did_not_name_us() {
        for (count, steps) in [
            (
                900,
                [
                    ("removed", 899, false),
                    ("removed", 899, false),
                    ("added", 900, true),
                    ("added", 900, true),
                ],
            ),
            (
                900,
                [
                    ("added", 901, true),
                    ("added", 901, true),
                    ("removed", 900, false),
                    ("removed", 900, false),
                ],
            ),
            (
                2,
                [
                    ("removed", 2, false),
                    ("removed", 2, false),
                    ("added", 3, true),
                    ("added", 3, true),
                ],
            ),
        ] {
            let mut app = crate::fixture::app();
            app.self_id = "U9".to_string();
            apply_line(
                &mut app,
                &line(&format!(
                    r#"{{"kind":"reply","id":1,"ok":true,"data":{{"channel":{{"id":"C2"}},"messages":[{{"ts":"5.0","text":"green","reactions":[{{"name":"tada","count":{},"users":["U1","U2"]}}]}}]}}}}"#,
                    count
                )),
            );
            assert_eq!(app.messages()[0].reactions[0].count, count);
            for (action, want, mine) in steps {
                let data = format!(
                    r#"{{"channel_id":"C2","ts":"5.0","user_id":"U9","emoji":"tada","action":"{}"}}"#,
                    action
                );
                apply_line(&mut app, &event("reactions_changed", &data));
                let r = &app.messages()[0].reactions[0];
                assert_eq!((r.count, r.mine), (want, mine), "{} {}", count, action);
            }
        }
    }

    // a page that lands between our own reaction and slack's echo has ours in its count and may not name
    // us. the echo adds nothing then, in the channel and in the thread. after both have been told a page
    // is read as before: whether it is ours is open again, and the next one of ours counts
    // (review-log 716).
    #[test]
    fn a_page_between_our_reaction_and_its_echo_does_not_count_it_twice() {
        for (action, count, mine, undo, undone) in [
            ("added", 901, true, "removed", 900),
            ("removed", 899, false, "added", 900),
        ] {
            let mut app = crate::fixture::app();
            app.self_id = "U9".to_string();
            let told = |app: &mut App, action: &str| {
                let data = format!(
                    r#"{{"channel_id":"C2","ts":"5.0","user_id":"U9","emoji":"tada","action":"{}"}}"#,
                    action
                );
                apply_line(app, &event("reactions_changed", &data));
            };
            let row = |count: u32| {
                format!(
                    r#"{{"ts":"5.0","text":"green","reactions":[{{"name":"tada","count":{},"users":["U1","U2"]}}]}}"#,
                    count
                )
            };
            let page = |app: &mut App, count: u32| {
                apply_line(
                    app,
                    &line(&format!(
                        r#"{{"kind":"reply","id":1,"ok":true,"data":{{"channel":{{"id":"C2"}},"messages":[{}]}}}}"#,
                        row(count)
                    )),
                );
            };
            let seen = |rows: &[oblak_store::Message]| {
                let r = &rows[0].reactions[0];
                (r.count, r.mine, r.maybe_mine)
            };
            page(&mut app, 900);
            assert_eq!(seen(app.messages()), (900, false, true));
            told(&mut app, action);
            assert_eq!(seen(app.messages()), (count, mine, false));
            page(&mut app, count);
            assert_eq!(seen(app.messages()), (count, mine, false));
            app.thread_asked = Some("5.0".to_string());
            apply_line(
                &mut app,
                &line(&format!(
                    r#"{{"kind":"reply","id":2,"ok":true,"data":{{"channel_id":"C2","root_ts":"5.0","replies":[{}],"participants":[]}}}}"#,
                    row(count)
                )),
            );
            assert_eq!(seen(&app.thread_messages), (count, mine, false));
            told(&mut app, action);
            assert_eq!(seen(app.messages()), (count, mine, false), "{}", action);
            assert_eq!(seen(&app.thread_messages), (count, mine, false));

            page(&mut app, count);
            assert_eq!(seen(app.messages()), (count, false, true));
            told(&mut app, undo);
            assert_eq!(seen(app.messages()), (undone, !mine, false), "{}", undo);
        }
    }

    // a page made before our own reaction can land after it, and after its echo. a whole list says
    // whether we are in its count, so the count is put right by one, the same page again does not do it
    // again, and with no word from us the page is believed (review-log 725).
    #[test]
    fn a_whole_list_from_before_our_reaction_is_put_right_by_one() {
        for (count, users, action, want) in [
            (2, r#""U1","U2""#, "added", vec![(3, true)]),
            (3, r#""U1","U2","U9""#, "removed", vec![(2, false)]),
            // the last one taken off leaves nothing to draw.
            (1, r#""U9""#, "removed", vec![]),
            // the page agrees with what we were told.
            (3, r#""U1","U2","U9""#, "added", vec![(3, true)]),
            (2, r#""U1","U2""#, "removed", vec![(2, false)]),
            // no word from us.
            (2, r#""U1","U2""#, "", vec![(2, false)]),
            (3, r#""U1","U2","U9""#, "", vec![(3, true)]),
        ] {
            let mut app = crate::fixture::app();
            app.self_id = "U9".to_string();
            let row = format!(
                r#"{{"ts":"5.0","text":"green","reactions":[{{"name":"tada","count":{},"users":[{}]}}]}}"#,
                count, users
            );
            let page = |app: &mut App| {
                apply_line(
                    app,
                    &line(&format!(
                        r#"{{"kind":"reply","id":1,"ok":true,"data":{{"channel":{{"id":"C2"}},"messages":[{}]}}}}"#,
                        row
                    )),
                );
            };
            let told = |app: &mut App| {
                if !action.is_empty() {
                    let data = format!(
                        r#"{{"channel_id":"C2","ts":"5.0","user_id":"U9","emoji":"tada","action":"{}"}}"#,
                        action
                    );
                    apply_line(app, &event("reactions_changed", &data));
                }
            };
            let seen = |rows: &[oblak_store::Message]| {
                rows[0]
                    .reactions
                    .iter()
                    .map(|r| (r.count, r.mine))
                    .collect::<Vec<_>>()
            };
            told(&mut app);
            page(&mut app);
            assert_eq!(seen(app.messages()), want, "{} {}", count, action);
            page(&mut app);
            assert_eq!(seen(app.messages()), want, "{} {}", count, action);
            let mut rows = app.messages().to_vec();
            app.settle_reactions(&mut rows);
            assert_eq!(seen(&rows), want, "{} {}", count, action);
            // the echo adds nothing to it, and a page that lands after the echo is put right as well.
            told(&mut app);
            assert_eq!(seen(app.messages()), want, "{} {}", count, action);
            page(&mut app);
            assert_eq!(seen(app.messages()), want, "{} {}", count, action);
            app.thread_asked = Some("5.0".to_string());
            apply_line(
                &mut app,
                &line(&format!(
                    r#"{{"kind":"reply","id":2,"ok":true,"data":{{"channel_id":"C2","root_ts":"5.0","replies":[{}],"participants":[]}}}}"#,
                    row
                )),
            );
            assert_eq!(seen(&app.thread_messages), want, "{} {}", count, action);
        }
    }

    // a page from before our reaction has no such emoji when ours was the first of it, so it is put
    // there with one, ours. one taken back is still put right by one, and goes when nobody is left. the
    // same page again changes nothing, before the echo or after it, in the list and in the thread
    // (review-log 726).
    #[test]
    fn the_first_of_an_emoji_is_put_on_a_page_from_before_it() {
        let heart = r#"{"name":"heart","count":2,"users":["U1","U2"]}"#;
        let tada3 = r#"{"name":"tada","count":3,"users":["U1","U2","U9"]}"#;
        let both = r#"{"name":"heart","count":2,"users":["U1","U2"]},{"name":"tada","count":1,"users":["U9"]}"#;
        let cut = r#"{"name":"tada","count":900,"users":["U1","U2"]}"#;
        let plus = r#"{"name":"+1","count":1,"users":["U9"]}"#;
        // what the page has, what we were told first and second, and what the row says when the page
        // lands after each of the two.
        for (list, tellings, wants) in [
            (
                "",
                [("tada", "added"), ("tada", "added")],
                [vec![("tada", 1, true)], vec![("tada", 1, true)]],
            ),
            (
                heart,
                [("tada", "added"), ("tada", "added")],
                [
                    vec![("heart", 2, false), ("tada", 1, true)],
                    vec![("heart", 2, false), ("tada", 1, true)],
                ],
            ),
            // taken back at once: the page without it is right.
            (
                "",
                [("tada", "added"), ("tada", "removed")],
                [vec![("tada", 1, true)], vec![]],
            ),
            (
                tada3,
                [("tada", "removed"), ("tada", "removed")],
                [vec![("tada", 2, false)], vec![("tada", 2, false)]],
            ),
            (
                both,
                [("tada", "removed"), ("tada", "removed")],
                [vec![("heart", 2, false)], vec![("heart", 2, false)]],
            ),
            // a cut list has the emoji, so nothing is put there and its count stays. the mark is the
            // rule of 716: ours until the echo, and open again after it.
            (
                cut,
                [("tada", "added"), ("tada", "added")],
                [vec![("tada", 900, true)], vec![("tada", 900, false)]],
            ),
            // the same emoji under slack's other name: on the page already, told last, or taken off.
            (
                plus,
                [("thumbsup", "added"), ("+1", "added")],
                [vec![("+1", 1, true)], vec![("+1", 1, true)]],
            ),
            (
                "",
                [("thumbsup", "added"), ("+1", "added")],
                [vec![("thumbsup", 1, true)], vec![("+1", 1, true)]],
            ),
            (
                "",
                [("thumbsup", "added"), ("+1", "removed")],
                [vec![("thumbsup", 1, true)], vec![]],
            ),
        ] {
            let mut app = crate::fixture::app();
            app.self_id = "U9".to_string();
            // the second message was not reacted to, and stays as the page has it.
            let rows = format!(
                r#"[{{"ts":"5.0","text":"green","reactions":[{}]}},{{"ts":"6.0","text":"blue"}}]"#,
                list
            );
            let seen = |rows: &[oblak_store::Message]| {
                assert!(rows[1].reactions.is_empty());
                rows[0]
                    .reactions
                    .iter()
                    .map(|r| (r.name.clone(), r.count, r.mine))
                    .collect::<Vec<_>>()
            };
            for ((emoji, action), want) in tellings.into_iter().zip(wants) {
                let want: Vec<(String, u32, bool)> = want
                    .into_iter()
                    .map(|(name, count, mine)| (name.to_string(), count, mine))
                    .collect();
                let data = format!(
                    r#"{{"channel_id":"C2","ts":"5.0","user_id":"U9","emoji":"{}","action":"{}"}}"#,
                    emoji, action
                );
                apply_line(&mut app, &event("reactions_changed", &data));
                for _ in 0..2 {
                    apply_line(
                        &mut app,
                        &line(&format!(
                            r#"{{"kind":"reply","id":1,"ok":true,"data":{{"channel":{{"id":"C2"}},"messages":{}}}}}"#,
                            rows
                        )),
                    );
                    assert_eq!(seen(app.messages()), want, "{} {}", list, data);
                    app.thread_asked = Some("5.0".to_string());
                    apply_line(
                        &mut app,
                        &line(&format!(
                            r#"{{"kind":"reply","id":2,"ok":true,"data":{{"channel_id":"C2","root_ts":"5.0","replies":{},"participants":[]}}}}"#,
                            rows
                        )),
                    );
                    assert_eq!(seen(&app.thread_messages), want, "{} {}", list, data);
                }
                // the rows it has put right already, looked at again.
                let mut again = app.messages().to_vec();
                app.settle_reactions(&mut again);
                assert_eq!(seen(&again), want, "{} {}", list, data);
            }
        }
    }

    // the picker says `thumbsup` and slack can say `+1`: one reaction of ours is one on the row, whichever
    // name the row, the page and each telling use, in the list and in the thread (review-log 727).
    #[test]
    fn our_reaction_under_slacks_other_name_is_not_a_second_one() {
        let two = r#"{"name":"+1","count":2,"users":["U1","U2"]}"#;
        let ours = r#"{"name":"+1","count":3,"users":["U1","U2","U9"]}"#;
        let cut = r#"{"name":"+1","count":900,"users":["U1","U2"]}"#;
        // the page that is there first, whether we add or remove, what the row says after each of the
        // two tellings, and what it says when the same page, from before them, lands again.
        for (list, action, told, late) in [
            ("", "added", ("thumbsup", 1, true), ("+1", 1, true)),
            (two, "added", ("+1", 3, true), ("+1", 3, true)),
            (ours, "removed", ("+1", 2, false), ("+1", 2, false)),
            // a cut list keeps its own count, and after the echo its mark is open again (716).
            (cut, "added", ("+1", 901, true), ("+1", 900, false)),
        ] {
            let mut app = crate::fixture::app();
            app.self_id = "U9".to_string();
            let row = format!(r#"{{"ts":"5.0","text":"green","reactions":[{}]}}"#, list);
            let pages = |app: &mut App| {
                apply_line(
                    app,
                    &line(&format!(
                        r#"{{"kind":"reply","id":1,"ok":true,"data":{{"channel":{{"id":"C2"}},"messages":[{}]}}}}"#,
                        row
                    )),
                );
                app.thread_asked = Some("5.0".to_string());
                apply_line(
                    app,
                    &line(&format!(
                        r#"{{"kind":"reply","id":2,"ok":true,"data":{{"channel_id":"C2","root_ts":"5.0","replies":[{}],"participants":[]}}}}"#,
                        row
                    )),
                );
            };
            let seen = |rows: &[oblak_store::Message]| {
                rows[0]
                    .reactions
                    .iter()
                    .map(|r| (r.name.clone(), r.count, r.mine))
                    .collect::<Vec<_>>()
            };
            let told = vec![(told.0.to_string(), told.1, told.2)];
            let late = vec![(late.0.to_string(), late.1, late.2)];
            pages(&mut app);
            // the command under the picker's name, then slack's echo under its own.
            for emoji in ["thumbsup", "+1"] {
                let data = format!(
                    r#"{{"channel_id":"C2","ts":"5.0","user_id":"U9","emoji":"{}","action":"{}"}}"#,
                    emoji, action
                );
                apply_line(&mut app, &event("reactions_changed", &data));
                assert_eq!(seen(app.messages()), told, "{} {}", list, data);
                assert_eq!(seen(&app.thread_messages), told, "{} {}", list, data);
            }
            for _ in 0..2 {
                pages(&mut app);
                assert_eq!(seen(app.messages()), late, "{} {}", list, action);
                assert_eq!(seen(&app.thread_messages), late, "{} {}", list, action);
            }
        }
    }

    // a page with both names for one emoji is one entry on the row, under the first name, with the counts
    // added, and ours if either is. two emoji that are not the same stay two (review-log 727).
    #[test]
    fn a_page_with_both_names_shows_one_entry() {
        // the page's list, and each entry's name, count, `mine`, `maybe_mine` and `cut`.
        for (list, want) in [
            (
                r#"{"name":"thumbsup","count":2,"users":["U1","U2"]},{"name":"heart","count":1,"users":["U1"]},{"name":"+1","count":1,"users":["U9"]}"#,
                vec![
                    ("thumbsup", 3, true, false, false),
                    ("heart", 1, false, false, false),
                ],
            ),
            (
                r#"{"name":"+1","count":1,"users":["U9"]},{"name":"thumbsup","count":2,"users":["U1","U2"]}"#,
                vec![("+1", 3, true, false, false)],
            ),
            // one of the two is cut, so the entry is. the other names us, so the mark is not open.
            (
                r#"{"name":"+1","count":900,"users":["U1"]},{"name":"thumbsup","count":1,"users":["U9"]}"#,
                vec![("+1", 901, true, false, true)],
            ),
            (
                r#"{"name":"thumbsup","count":1,"users":["U2"]},{"name":"+1","count":900,"users":["U1"]}"#,
                vec![("thumbsup", 901, false, true, true)],
            ),
            // different ones.
            (
                r#"{"name":"+1","count":2,"users":["U1","U9"]},{"name":"-1","count":1,"users":["U2"]}"#,
                vec![
                    ("+1", 2, true, false, false),
                    ("-1", 1, false, false, false),
                ],
            ),
            (
                r#"{"name":"tada","count":1,"users":["U9"]},{"name":"heart","count":2,"users":["U1","U2"]}"#,
                vec![
                    ("tada", 1, true, false, false),
                    ("heart", 2, false, false, false),
                ],
            ),
        ] {
            let mut app = crate::fixture::app();
            app.self_id = "U9".to_string();
            apply_line(
                &mut app,
                &line(&format!(
                    r#"{{"kind":"reply","id":1,"ok":true,"data":{{"channel":{{"id":"C2"}},"messages":[{{"ts":"5.0","text":"green","reactions":[{}]}}]}}}}"#,
                    list
                )),
            );
            let seen: Vec<(&str, u32, bool, bool, bool)> = app.messages()[0]
                .reactions
                .iter()
                .map(|r| (r.name.as_str(), r.count, r.mine, r.maybe_mine, r.cut))
                .collect();
            assert_eq!(seen, want, "{}", list);
        }
    }

    // slack's answer about one message can use the other name too. where its list is cut and does not
    // name us, the mark the row had is still found (review-log 727).
    #[test]
    fn a_settled_reaction_finds_our_mark_under_the_other_name() {
        let mut app = crate::fixture::app();
        app.self_id = "U9".to_string();
        apply_line(
            &mut app,
            &line(
                r#"{"kind":"reply","id":1,"ok":true,"data":{"channel":{"id":"C2"},"messages":[{"ts":"5.0","text":"green","reactions":[{"name":"thumbsup","count":900,"users":["U1","U9"]}]}]}}"#,
            ),
        );
        apply_line(
            &mut app,
            &event(
                "reactions_settled",
                r#"{"channel_id":"C2","ts":"5.0","reactions":[{"name":"+1","count":905,"users":["U1","U2"]}]}"#,
            ),
        );
        let seen: Vec<(&str, u32, bool, bool)> = app.messages()[0]
            .reactions
            .iter()
            .map(|r| (r.name.as_str(), r.count, r.mine, r.maybe_mine))
            .collect();
        assert_eq!(seen, [("+1", 905, true, false)]);
    }

    // a cut list keeps the count slack gave it, whichever way we were told and whether or not it names
    // us: only the mark is settled, and only until the echo (review-log 716, 725).
    #[test]
    fn a_cut_list_is_not_put_right_by_one() {
        let (open, ours) = (r#""U1","U2""#, r#""U1","U9""#);
        for (users, action, once, twice) in [
            (open, "added", (900, true, false), (900, false, true)),
            (open, "removed", (900, false, false), (900, false, true)),
            (ours, "added", (900, true, false), (900, true, false)),
            (ours, "removed", (900, true, false), (900, true, false)),
        ] {
            let mut app = crate::fixture::app();
            app.self_id = "U9".to_string();
            for want in [once, twice] {
                let data = format!(
                    r#"{{"channel_id":"C2","ts":"5.0","user_id":"U9","emoji":"tada","action":"{}"}}"#,
                    action
                );
                apply_line(&mut app, &event("reactions_changed", &data));
                apply_line(
                    &mut app,
                    &line(&format!(
                        r#"{{"kind":"reply","id":1,"ok":true,"data":{{"channel":{{"id":"C2"}},"messages":[{{"ts":"5.0","text":"green","reactions":[{{"name":"tada","count":900,"users":[{}]}}]}}]}}}}"#,
                        users
                    )),
                );
                let r = &app.messages()[0].reactions[0];
                assert_eq!((r.count, r.mine, r.maybe_mine), want, "{} {}", users, action);
            }
        }
    }

    // what slack says of one message by itself replaces the counts on that row, in the list and in the
    // thread, and on no other. ours is known from who reacted, or from what we were just told when the
    // list is still cut (review-log 724).
    #[test]
    fn a_settled_reaction_replaces_the_counts_on_its_own_row_only() {
        let page = r#"[{"ts":"5.0","text":"green","reactions":[{"name":"tada","count":900,"users":["U1","U2"]}]},{"ts":"6.0","text":"blue","reactions":[{"name":"tada","count":900,"users":["U1","U2"]}]}]"#;
        let seen = |rows: &[oblak_store::Message]| {
            rows.iter()
                .map(|m| {
                    m.reactions
                        .iter()
                        .map(|r| (r.name.clone(), r.count, r.mine, r.maybe_mine))
                        .collect::<Vec<_>>()
                })
                .collect::<Vec<_>>()
        };
        let one = |name: &str, count: u32, mine: bool, maybe: bool| {
            (name.to_string(), count, mine, maybe)
        };
        let before = vec![
            vec![one("tada", 900, false, true)],
            vec![one("tada", 900, false, true)],
        ];
        let settled = vec![
            vec![one("tada", 3, true, false), one("heart", 1, false, false)],
            vec![one("tada", 900, false, true)],
        ];
        let groups = r#"[{"name":"tada","count":3,"users":["U1","U2","U9"]},{"name":"heart","count":1,"users":["U1"]}]"#;
        for (team, channel, ts, want) in [
            // another workspace can have the same channel id.
            ("T2", "C2", "5.0", &before),
            ("T1", "C2", "7.0", &before),
            ("T1", "C404", "5.0", &before),
            ("T1", "C2", "5.0", &settled),
        ] {
            let mut app = crate::fixture::app();
            app.team_id = "T1".to_string();
            app.self_id = "U9".to_string();
            apply_line(
                &mut app,
                &line(&format!(
                    r#"{{"kind":"reply","id":1,"ok":true,"team_id":"T1","data":{{"channel":{{"id":"C2"}},"messages":{}}}}}"#,
                    page
                )),
            );
            app.thread_asked = Some("5.0".to_string());
            apply_line(
                &mut app,
                &line(&format!(
                    r#"{{"kind":"reply","id":2,"ok":true,"team_id":"T1","data":{{"channel_id":"C2","root_ts":"5.0","replies":{},"participants":[]}}}}"#,
                    page
                )),
            );
            assert_eq!(seen(app.messages()), before);
            assert_eq!(seen(&app.thread_messages), before);
            let status = app.status.clone();
            apply_line(
                &mut app,
                &event(
                    "reactions_settled",
                    &format!(
                        r#"{{"team_id":"{}","channel_id":"{}","ts":"{}","reactions":{}}}"#,
                        team, channel, ts, groups
                    ),
                ),
            );
            assert_eq!(&seen(app.messages()), want, "{} {} {}", team, channel, ts);
            assert_eq!(&seen(&app.thread_messages), want, "{} {} {}", team, channel, ts);
            assert!(app.store.channel("C404").is_none());
            assert_eq!(app.status, status);
        }
    }

    // the count and the mark agree when slack's answer names us and the echo is still to come, and the
    // echo adds nothing to it. another emoji whose list is still cut keeps the mark its row had
    // (review-log 724).
    #[test]
    fn a_settled_reaction_keeps_our_mark_and_its_echo_adds_nothing() {
        let mut app = crate::fixture::app();
        app.self_id = "U9".to_string();
        apply_line(
            &mut app,
            &line(
                r#"{"kind":"reply","id":1,"ok":true,"data":{"channel":{"id":"C2"},"messages":[{"ts":"5.0","text":"green","reactions":[{"name":"tada","count":900,"users":["U1","U2"]},{"name":"heart","count":800,"users":["U1","U9"]}]}]}}"#,
            ),
        );
        let ours = r#"{"channel_id":"C2","ts":"5.0","user_id":"U9","emoji":"tada","action":"added"}"#;
        let seen = |app: &App| {
            app.messages()[0]
                .reactions
                .iter()
                .map(|r| (r.count, r.mine, r.maybe_mine))
                .collect::<Vec<_>>()
        };
        apply_line(&mut app, &event("reactions_changed", ours));
        assert_eq!(seen(&app), [(901, true, false), (800, true, false)]);
        apply_line(
            &mut app,
            &event(
                "reactions_settled",
                r#"{"channel_id":"C2","ts":"5.0","reactions":[{"name":"tada","count":905,"users":["U1","U2"]},{"name":"heart","count":802,"users":["U1","U2"]}]}"#,
            ),
        );
        assert_eq!(seen(&app), [(905, true, false), (802, true, false)]);
        apply_line(&mut app, &event("reactions_changed", ours));
        assert_eq!(seen(&app), [(905, true, false), (802, true, false)]);
        // a list that is not one is not an empty one.
        apply_line(
            &mut app,
            &event(
                "reactions_settled",
                r#"{"channel_id":"C2","ts":"5.0","reactions":null}"#,
            ),
        );
        assert_eq!(seen(&app), [(905, true, false), (802, true, false)]);
    }

    // `thread` answers the root and the replies in ts order, plus who is in it. The
    // pane draws all three, so all three have to land.
    #[test]
    fn a_thread_reply_fills_the_pane() {
        let mut app = App::new("x");
        app.thread_asked = Some("100.0".into());
        apply_line(
            &mut app,
            &line(
                r#"{"kind":"reply","id":3,"ok":true,"data":{"channel_id":"C1","root_ts":"100.0","replies":[{"ts":"112.0","user_id":"carol","text":"third"},{"ts":"100.0","user_id":"alice","text":"root"},{"ts":"111.0","user_id":"bob","text":"second"}],"participants":["alice","bob","carol"],"next_cursor":""}}"#,
            ),
        );
        assert!(app.thread_open);
        assert_eq!(app.thread_root.as_deref(), Some("100.0"));
        assert_eq!(app.thread_messages.len(), 3);
        assert_eq!(app.thread_messages[0].text, "root");
        assert_eq!(app.thread_messages[2].text, "third");
        assert_eq!(app.thread_messages[0].channel_id, "C1");
        assert_eq!(app.thread_participants.len(), 3);
    }

    // A page for a thread nobody is waiting for does not reopen the pane: a slow reply that lands
    // after the person closed the thread must not put it back on screen, and one for another thread
    // must not take the pane over (review-log 677).
    #[test]
    fn a_page_for_a_thread_nobody_is_waiting_for_does_not_reopen_the_pane() {
        let mut app = App::new("x");
        app.thread_asked = Some("100.0".into());
        apply_line(
            &mut app,
            &line(
                r#"{"kind":"reply","id":1,"ok":true,"data":{"channel_id":"C1","root_ts":"100.0","replies":[{"ts":"100.0","user_id":"alice","text":"root"}],"participants":["alice"],"next_cursor":""}}"#,
            ),
        );
        assert!(app.thread_open);
        // The person closes the pane, and a page for that thread lands afterwards.
        app.thread_open = false;
        apply_line(
            &mut app,
            &line(
                r#"{"kind":"reply","id":2,"ok":true,"data":{"channel_id":"C1","root_ts":"100.0","replies":[{"ts":"101.0","user_id":"bob","text":"late"}],"participants":["alice","bob"],"next_cursor":""}}"#,
            ),
        );
        assert!(!app.thread_open, "the pane stays closed");
        // And a page for a thread the person has moved on from does not take the pane either.
        app.thread_asked = Some("200.0".into());
        apply_line(
            &mut app,
            &line(
                r#"{"kind":"reply","id":3,"ok":true,"data":{"channel_id":"C1","root_ts":"300.0","replies":[{"ts":"300.0","user_id":"bob","text":"other"}],"participants":["bob"],"next_cursor":""}}"#,
            ),
        );
        assert!(
            !app.thread_open,
            "a page for another thread does not open it"
        );
    }

    // An answer for a search that landed after the pane closed is dropped, and the indicator goes
    // with it rather than leaving `searching` on a pane that is not there (review-log 679).
    #[test]
    fn a_search_answer_for_a_closed_pane_is_dropped_but_clears_the_indicator() {
        let mut app = App::new("x");
        app.searching = true;
        app.search_pending = true;
        apply_line(
            &mut app,
            &line(
                r#"{"kind":"reply","id":1,"ok":true,"data":{"query":"deploy","page":1,"total":1,"results":[{"channel_id":"C1","channel_name":"general","ts":"2.0","text":"one"}]}}"#,
            ),
        );
        assert!(!app.search_open, "the pane stays closed");
        assert!(app.search_hits.is_empty(), "and no rows were added");
        assert!(
            !app.searching && !app.search_pending,
            "but nothing is left searching"
        );
        // The pane that did ask still fills.
        app.search_open = true;
        apply_line(
            &mut app,
            &line(
                r#"{"kind":"reply","id":2,"ok":true,"data":{"query":"deploy","page":1,"total":1,"results":[{"channel_id":"C1","channel_name":"general","ts":"2.0","text":"one"}]}}"#,
            ),
        );
        assert_eq!(
            app.search_hits.len(),
            1,
            "an answer for an open pane fills it"
        );
    }

    // An answer that lands after the pane it belongs to was closed is dropped rather than reopening
    // it: the keys open each pane on the press, so a closed pane means the person moved on
    // (review-log 678).
    #[test]
    fn an_answer_for_a_closed_pane_does_not_reopen_it() {
        let mut app = App::new("x");
        // The key opens the pane before it asks, which is what makes the answer one to apply.
        app.pins_open = true;
        apply_line(
            &mut app,
            &line(
                r#"{"kind":"reply","id":1,"ok":true,"data":{"pins":[{"ts":"1.0","text":"pinned"}]}}"#,
            ),
        );
        assert_eq!(app.pins.len(), 1, "the answer fills the pane that asked");
        app.pins_open = false;
        apply_line(
            &mut app,
            &line(
                r#"{"kind":"reply","id":2,"ok":true,"data":{"pins":[{"ts":"2.0","text":"late"}]}}"#,
            ),
        );
        assert!(!app.pins_open, "a late pins answer leaves the pane closed");

        app.bookmarks_open = true;
        apply_line(
            &mut app,
            &line(
                r#"{"kind":"reply","id":3,"ok":true,"data":{"bookmarks":[{"title":"t","link":"https://x"}]}}"#,
            ),
        );
        assert_eq!(
            app.bookmarks.len(),
            1,
            "the answer fills the pane that asked"
        );
        app.bookmarks_open = false;
        apply_line(
            &mut app,
            &line(
                r#"{"kind":"reply","id":4,"ok":true,"data":{"bookmarks":[{"title":"late","link":"https://y"}]}}"#,
            ),
        );
        assert!(
            !app.bookmarks_open,
            "a late bookmarks answer leaves the pane closed"
        );

        app.person_open = true;
        apply_line(
            &mut app,
            &line(r#"{"kind":"reply","id":5,"ok":true,"data":{"id":"U1","display_name":"alice"}}"#),
        );
        assert!(app.person.is_some(), "the answer fills the card that asked");
        app.person_open = false;
        apply_line(
            &mut app,
            &line(r#"{"kind":"reply","id":6,"ok":true,"data":{"id":"U2","display_name":"bob"}}"#),
        );
        assert!(!app.person_open, "a late card leaves the pane closed");
    }

    // Page two is appended to page one, because the reader is scrolling one result
    // set; replacing it would make the list jump under them.
    #[test]
    fn a_later_page_is_appended() {
        let mut app = App::new("x");
        // The key opens the pane before it asks (review-log 679).
        app.search_open = true;
        apply_line(
            &mut app,
            &line(
                r#"{"kind":"reply","id":1,"ok":true,"data":{"query":"deploy","page":1,"total":3,"results":[{"channel_id":"C1","channel_name":"general","ts":"2.0","text":"one"}]}}"#,
            ),
        );
        assert_eq!(app.search_hits.len(), 1);
        apply_line(
            &mut app,
            &line(
                r#"{"kind":"reply","id":2,"ok":true,"data":{"query":"deploy","page":2,"total":3,"results":[{"channel_id":"C2","channel_name":"pxl","ts":"1.0","text":"two"}]}}"#,
            ),
        );
        assert_eq!(app.search_hits.len(), 2);
        assert_eq!(app.search_page, 2);
    }

    #[test]
    fn a_conversation_open_reply_opens_the_channel() {
        let mut app = App::new("oblak");
        apply_line(
            &mut app,
            &line(
                r#"{"kind":"reply","id":1,"ok":true,"data":{"channel":{"id":"C1"},"messages":[{"ts":"2.0","text":"second"},{"ts":"1.0","text":"first"}],"next_cursor":"","reached_start":true}}"#,
            ),
        );
        assert_eq!(app.messages().len(), 2);
        assert_eq!(app.messages_mut()[0].text, "first");
        assert_eq!(app.messages_mut()[1].text, "second");
        assert_eq!(app.messages_mut()[0].channel_id, "C1");
    }

    // A page lands in ts order whatever order it arrives in. It lands in the channel that is
    // open - a page for a channel nobody is looking at is dropped, see the paging test - which
    // is why this one opens the channel first. Before paging existed this test applied a page
    // to an app with no channel open, because a page was the only thing that filled the list;
    // `conversation_open` does that now.
    #[test]
    fn a_history_reply_lands_in_ts_order() {
        let mut app = crate::fixture::app();
        app.opening = Some("C1".into());
        apply_line(
            &mut app,
            &line(
                r#"{"kind":"reply","id":1,"ok":true,"data":{"channel":{"id":"C1"},"messages":[{"ts":"2.0","user_id":"U1","text":"second"}]}}"#,
            ),
        );
        apply_line(
            &mut app,
            &line(
                r#"{"kind":"reply","id":2,"ok":true,"data":{"channel_id":"C1","messages":[{"ts":"3.0","user_id":"U1","text":"third"},{"ts":"1.0","user_id":"U1","text":"first"}]}}"#,
            ),
        );
        assert_eq!(app.messages().len(), 3);
        assert_eq!(app.messages_mut()[0].text, "first");
        assert_eq!(app.messages_mut()[1].text, "second");
        assert_eq!(app.messages_mut()[2].text, "third");
    }

    // A live message is appended to the channel it belongs to, which means a channel
    // has to be open for it: a row pushed into no pane is not shown anywhere.
    #[test]
    fn a_message_event_appends() {
        let mut app = App::new("x");
        app.rows.push(crate::app::Row {
            id: "C1".into(),
            name: "general".into(),
            user: String::new(),
            kind: crate::app::RowKind::Channel,
            unread: 0,
            mention: 0,
            muted: false,
            presence: crate::app::Presence::Unknown,
            last_read: String::new(),
            latest: String::new(),
            member: true,
            archived: false,
        });
        app.open_channel = Some(0);
        apply_line(
            &mut app,
            &line(
                r#"{"kind":"event","seq":9,"event":"message_new","data":{"channel_id":"C1","ts":"5.0","user_id":"U2","text":"live"}}"#,
            ),
        );
        assert_eq!(app.messages().len(), 1);
        assert_eq!(app.messages_mut()[0].text, "live");
    }

    // An activity answer is proof that the question was asked: the header counts what arrived
    // instead of saying the count is not known while the rows are on screen.
    #[test]
    fn an_activity_answer_stops_the_header_saying_it_does_not_know() {
        let mut app = crate::fixture::app();
        app.activity_asked = false;
        apply_line(
            &mut app,
            &line(
                r#"{"kind":"reply","id":1,"ok":true,"data":{"channels":[{"id":"C2","mentions":2,"muted":false}],"unread_channels":1,"mentions":2,"threads":[],"stale":false}}"#,
            ),
        );
        assert!(app.activity_asked, "the answer counts as having asked");
        assert!(app.activity_loaded, "and the pane knows it has an answer");
    }

    #[test]
    fn an_unknown_event_is_ignored() {
        let mut app = App::new("x");
        let before = app.messages().len();
        apply_line(
            &mut app,
            &line(r#"{"kind":"event","seq":10,"event":"something_new","data":{"x":1}}"#),
        );
        assert_eq!(app.messages().len(), before);
    }

    #[test]
    fn a_malformed_reply_does_not_panic() {
        let mut app = App::new("x");
        apply_line(
            &mut app,
            &line(r#"{"kind":"reply","id":3,"ok":true,"data":{"sections":"not a list"}}"#),
        );
    }

    // The workspace's own emoji come from `emoji` and land after the built-in table, marked with
    // their shortcode (ui-spec 10.6). A workspace that refuses the list has none, and no error.
    #[test]
    fn an_emoji_reply_adds_the_workspaces_own_to_the_picker() {
        let mut app = crate::fixture::app();
        let built_in = app.emoji_rows().len();
        apply_line(
            &mut app,
            &line(
                r#"{"kind":"reply","id":1,"ok":true,"data":{"emoji":{"shipit":"https://x/shipit.png","party_parrot":"https://x/pp.png"}}}"#,
            ),
        );
        assert!(app.emoji_asked, "the ask is answered once and remembered");
        assert_eq!(
            app.emoji_rows().len(),
            built_in + 2,
            "both are in the picker"
        );
        assert_eq!(
            app.emoji_rows()[built_in].0,
            ":party_parrot:",
            "and they come after the built-in table, by name"
        );
        assert!(app
            .custom_emoji
            .iter()
            .any(|(n, u)| n == "shipit" && u == "https://x/shipit.png"));
        // A reply with no table is a workspace with none: still asked, still nothing listed.
        apply_line(
            &mut app,
            &line(r#"{"kind":"reply","id":2,"ok":true,"data":{"emoji":{}}}"#),
        );
        assert_eq!(app.emoji_rows().len(), built_in);
        assert!(app.emoji_asked);
    }

    // A forgotten workspace: the stored session is gone, the store is not, and the client says
    // both instead of showing a blank pane (10.15). 10.1's `no session` is not its `dead`: the
    // sidecar answered with nothing stored, so the state is connecting and the sentence names the
    // command (review-log 618).
    #[test]
    fn an_empty_session_list_is_not_a_dead_session() {
        let mut app = crate::fixture::app();
        app.state = oblak_protocol::SessionState::Live;
        apply_line(
            &mut app,
            &line(r#"{"kind":"reply","id":1,"ok":true,"data":{"sessions":[],"unreadable":0}}"#),
        );
        assert_eq!(app.state, oblak_protocol::SessionState::Connecting);
        assert_eq!(
            app.status,
            "no workspace stored: run oblak-sidecar.exe login"
        );
        // The same reply is the answer the first-run pane needs: a list that has come back empty is
        // `no workspaces found`, not "still asking" (review-log 619).
        assert!(app.workspaces_answered, "the answer landed");
        assert!(app.workspaces.is_empty());
    }

    #[test]
    fn a_forgotten_workspace_says_what_stayed() {
        let mut app = crate::fixture::app();
        app.sign_out_armed = true;
        apply_line(
            &mut app,
            &line(r#"{"kind":"reply","id":1,"ok":true,"data":{"forgotten":"T1"}}"#),
        );
        assert!(
            !app.sign_out_armed,
            "the confirm does not outlive the answer"
        );
        assert_eq!(app.state, oblak_protocol::SessionState::Dead);
        assert_eq!(app.status, "signed out of T1; the history stays");
        assert!(!app.messages().is_empty(), "the store is untouched");
    }
    // The workspace's own notification preferences arrive as Slack's dotted names with a value per
    // name. Only the switches whose name says notification are kept, sorted, and the settings list
    // draws one row per preference (review-log 374).
    #[test]
    fn the_workspace_preferences_become_settings_rows() {
        let mut app = crate::fixture::app();
        apply_line(
            &mut app,
            &line(
                r#"{"kind":"reply","id":1,"ok":true,"data":{"prefs":{"notifications.thread_replies":true,"notifications.mentions":false,"muted_channels":"C1","all_notifications_prefs":"{}","drafts_send_with_enter":true}}}"#,
            ),
        );
        assert_eq!(
            app.prefs,
            vec![
                ("notifications.mentions".to_string(), false),
                ("notifications.thread_replies".to_string(), true),
            ],
            "the two switches are kept, sorted, and a value that is not a switch is left alone"
        );
        // The preference rows have their own heading, apart from the client's notification rows
        // (review-log 588), so the count is of the rows that came off the wire: a preference is a
        // row with a `pref` name on it.
        let rows: Vec<crate::app::Setting> = app
            .settings()
            .into_iter()
            .filter(|s| s.group == "slack notifications" && s.pref.is_some())
            .collect();
        assert_eq!(rows.len(), 2, "one row per preference");
        assert_eq!(rows[0].label, "notifications.mentions");
        assert_eq!(rows[0].value, "off");
        assert_eq!(rows[1].value, "on");
        assert_eq!(
            rows[1].pref.as_deref(),
            Some("notifications.thread_replies")
        );
    }
    // A save's progress lands in the composer's line, and the answer that carries the path takes it
    // away: a line that stayed after the file was saved would be a lie (review-log 378).
    #[test]
    fn a_save_progress_event_is_shown_and_cleared_by_the_path() {
        let mut app = crate::fixture::app();
        apply_line(
            &mut app,
            &line(
                r#"{"kind":"event","seq":2,"event":"save_progress","data":{"file_id":"F1","name":"big.iso","sent":42,"total":100,"percent":42}}"#,
            ),
        );
        assert_eq!(app.save_name.as_deref(), Some("big.iso"));
        assert_eq!(app.save_percent, Some(42));
        apply_line(
            &mut app,
            &line(r#"{"kind":"reply","id":1,"ok":true,"data":{"path":"C:/Temp/big.iso"}}"#),
        );
        assert!(app.save_name.is_none(), "the line is gone once it is saved");
        assert_eq!(app.save_percent, None);
        assert_eq!(app.last_saved.as_deref(), Some("C:/Temp/big.iso"));
    }
    // A save's answer belongs to the file that was asked for: the reply carries a path and not an
    // id, so the id remembered on this side is what keys the card (review-log 379).
    #[test]
    fn a_save_answer_lands_on_the_card_that_asked() {
        let mut app = crate::fixture::app();
        app.save_asked = Some(("F1".into(), "runbook.pdf".into()));
        apply_line(
            &mut app,
            &line(
                r#"{"kind":"reply","id":1,"ok":true,"data":{"path":"C:/Temp/runbook.pdf","bytes":412000}}"#,
            ),
        );
        assert_eq!(
            app.saved,
            Some(("F1".to_string(), "C:/Temp/runbook.pdf".to_string()))
        );
        assert!(app.save_asked.is_none(), "the question is answered once");

        app.save_asked = Some(("F2".into(), "big.iso".into()));
        apply_line(
            &mut app,
            &line(
                r#"{"kind":"reply","id":2,"ok":false,"error":{"code":"download_failed","message":"download failed with status 403"}}"#,
            ),
        );
        assert_eq!(
            app.save_error,
            Some((
                "F2".to_string(),
                "download failed with status 403".to_string(),
                true
            ))
        );
        assert!(app.saved.is_none(), "a failure is not a save");
    }
    // A `too_large` answer is not a failure to retry, and it is said in the client's own words
    // rather than as the sidecar's sentence about a byte count (review-log 380).
    #[test]
    fn a_too_large_answer_is_said_plainly_and_offers_no_retry() {
        let mut app = crate::fixture::app();
        app.save_asked = Some(("F3".into(), "huge.iso".into()));
        apply_line(
            &mut app,
            &line(
                r#"{"kind":"reply","id":3,"ok":false,"error":{"code":"too_large","message":"huge.iso is over the 100 MiB upload limit"}}"#,
            ),
        );
        assert_eq!(
            app.save_error,
            Some(("F3".to_string(), "too big for Slack".to_string(), false))
        );
    }
}
