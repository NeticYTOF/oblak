//! Turning protocol lines into UI state.
//!
//! This is the only place that reads a wire payload. Everything here is
//! defensive: a reply with a missing field leaves the UI as it was rather than
//! panicking, because the sidecar is a separate process with its own bugs.

use crate::app::{App, Ask, Presence, Row, RowKind, Section};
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
    #[serde(default, rename = "is_archived")]
    archived: bool,
    // Whether this user is in the channel. The sidecar sends is_member, and a row built without
    // it said every channel was one you are in.
    #[serde(default, rename = "is_member")]
    member: bool,
    // The channel's topic and purpose arrive as Slack's {"value": "..."} objects
    // (commands.go:707-708), and member_count beside them (commands.go:706).
    #[serde(default)]
    topic: Option<serde_json::Value>,
    #[serde(default)]
    purpose: Option<serde_json::Value>,
    #[serde(default)]
    member_count: u32,
    #[serde(default)]
    presence: String,
    // The person a DM row stands for, which the sidebar sends so a presence event can find its
    // row (review-log 515). `user_id` on the wire (`wireChannel`); read as `user` alone, no DM row
    // ever knew whose it was and no presence dot ever moved.
    #[serde(default, alias = "user_id")]
    user: String,
    // A read marker that arrives as something other than a string costs the divider
    // and nothing else, so it is read as a generic value.
    #[serde(default)]
    last_read: Option<serde_json::Value>,
    #[serde(default)]
    latest: Option<serde_json::Value>,
}

/// What the status line says from the start of the sidecar until a workspace is live.
pub const WAITING: &str = "waiting for the sidecar";

#[derive(Deserialize)]
struct SidebarSection {
    /// Slack's section id and kind, which wireSection sends (sidecar/wire.go, commands.go:367)
    /// and this decode used to drop: move_section and delete_section are keyed by the id.
    #[serde(default)]
    id: String,
    #[serde(default)]
    kind: String,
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
    // The team's own words for a mention and how it wants to be told, which the sidebar has
    // always carried (`commands.go:415`) and this client dropped: the bell then only knew what
    // was typed here.
    #[serde(default)]
    keywords: Option<Vec<String>>,
    #[serde(default)]
    notify: Option<String>,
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
    /// Whether Slack reports the message pinned.
    #[serde(default)]
    pinned: bool,
    /// A reply that was also sent to the channel.
    #[serde(default)]
    is_broadcast: bool,
    /// The name a message of ours went out under before it had a ts, so its echo can be matched.
    #[serde(default)]
    client_id: Option<String>,
    /// The name a bot said it under.
    #[serde(default)]
    bot_name: Option<String>,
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

/// The directory: {users[], next_cursor} from this sidecar, {people[], next_cursor} from the
/// older one. Both are read because the ask changed name before the answer did, and a decode
/// that reads one key draws an empty card rather than a wrong one, which is the quieter
/// failure of the two. Only the first page is kept: a mention list is narrowed by typing,
/// not paged.
fn apply_directory(app: &mut App, data: &serde_json::Value) {
    app.directory = data
        .get("users")
        .or_else(|| data.get("people"))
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
                        // The channel page is a map, not the sidebar struct, and it spells these
                        // `member` and `archived` (runtime.go:655). The sidebar struct spells the same
                        // two facts `is_member` and `is_archived`. Two shapes, one fact.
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
    // The files answer pages with a number, not a cursor (`commands.go:1442-1455`): it carries
    // `page` and `pages`, and its own comment says a cursor here would show the first fifty files
    // forever. `files_next` holds the next page number as text, which is what the more key already
    // carries; empty means there is no next page.
    let page = data.get("page").and_then(|v| v.as_u64()).unwrap_or(1);
    let pages = data.get("pages").and_then(|v| v.as_u64()).unwrap_or(0);
    app.files_next = if pages > page {
        (page + 1).to_string()
    } else {
        String::new()
    };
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

/// A workspace forgotten: the stored session is gone, the store is not, and the client says both
/// rather than showing a blank pane (10.15).
fn apply_forgotten(app: &mut App, team: &str) {
    app.sign_out_armed = false;
    app.state = oblak_protocol::SessionState::Dead;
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
    // This sidecar answers `{found: [messages], why: {"<ts>": reason}}`: the messages Activity
    // named and the reason for each, not a list of channels with counts. So the rows are folded
    // from the messages onto their channel - one row per channel, the newest ts as `last_ts`, and
    // a mention count that counts only the reasons that are a mention. A reaction is not a
    // mention, and the reason strings are the sidecar's own words, so this is reading its
    // vocabulary rather than inventing one.
    //
    // What the card wants and the answer does not carry is left empty rather than guessed:
    // `channel_name`, `muted`, `last_read`, `root_ts`, the two header totals, and `stale`. The
    // page names them one by one.
    if data.get("channels").is_none() {
        if let Some(found) = data.get("found").and_then(|v| v.as_array()) {
        let why = data.get("why").and_then(|v| v.as_object());
        let mut rows: Vec<crate::app::ActivityRow> = Vec::new();
        for m in found {
            let channel_id = m
                .get("channel")
                .or_else(|| m.get("channel_id"))
                .and_then(|v| v.as_str())
                .unwrap_or_default();
            if channel_id.is_empty() {
                continue;
            }
            let ts = m.get("ts").and_then(|v| v.as_str()).unwrap_or_default();
            let mention = why
                .and_then(|w| w.get(ts))
                .and_then(|v| v.as_str())
                .map(|reason| reason == "mentioned you")
                .unwrap_or(false);
            match rows.iter_mut().find(|r| r.channel_id == channel_id) {
                Some(row) => {
                    if ts > row.last_ts.as_str() {
                        row.last_ts = ts.to_string();
                    }
                    if mention {
                        row.mentions += 1;
                    }
                }
                None => rows.push(crate::app::ActivityRow {
                    kind: crate::app::ActivityKind::Unread,
                    channel_id: channel_id.to_string(),
                    channel_name: String::new(),
                    mentions: if mention { 1 } else { 0 },
                    muted: false,
                    last_read: String::new(),
                    root_ts: String::new(),
                    last_ts: ts.to_string(),
                }),
            }
        }
        app.activity = rows;
        app.activity_stale = false;
        app.activity_open = true;
        app.activity_loaded = true;
        app.activity_asked = true;
        app.activity_cursor = 0;
            if app.activity.is_empty() {
                app.status = "nothing unread".into();
            }
            return;
        }
    }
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
                        channel_name: r
                            .get("channel_name")
                            .and_then(|v| v.as_str())
                            .unwrap_or_default()
                            .to_string(),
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
    // A draft's stamp is a number on the wire (sidecar/drafts.go: type draftSeconds int64)
    // and a string in some answers, so both are read. Reading only the string left the
    // delete-after-edit guard empty, which reads as a guard and protects nothing.
    let stamp = |v: &serde_json::Value, key: &str| match v.get(key) {
        Some(serde_json::Value::String(s)) => s.clone(),
        Some(serde_json::Value::Number(n)) => n.to_string(),
        _ => String::new(),
    };
    app.cloud_drafts = payload
        .drafts
        .iter()
        .map(|v| crate::cloud::CloudDraft {
            id: field(v, "id"),
            channel_id: field(v, "channel_id"),
            // the tuple could not hold this, and the matcher compares it: a channel draft and a
            // thread draft in the same channel were one edit away from the wrong one
            thread_ts: field(v, "thread_ts"),
            text: field(v, "text"),
            ts: stamp(v, "date_updated"),
        })
        .filter(|draft| !draft.id.is_empty() && !draft.channel_id.is_empty())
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
        if app.draft.is_empty() {
            if let Some((_, text)) = app.cloud_draft(&channel) {
                app.draft = text.into();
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
        // The map, not a second list of the same fact: `name_of` reads the person, so a name
        // written anywhere else is a name nothing draws.
        app.name_person(id, &name);
    }
    app.names_wanted = false;
}

/// Somebody the sidecar has just learnt about, whole (`wireUser`).
fn apply_upsert(app: &mut App, user: &serde_json::Value) {
    let text = |key: &str| user.get(key).and_then(|v| v.as_str()).unwrap_or_default().to_string();
    let flag = |key: &str| user.get(key).and_then(|v| v.as_bool()).unwrap_or(false);
    let id = text("id");
    if id.is_empty() {
        return;
    }
    // presence has its own event, so a person sent without one keeps what was known
    let said = text("presence");
    let was = app.people.get(&id).map(|person| person.presence).unwrap_or(Presence::Unknown);
    let person = crate::app::Person {
        handle: text("name"),
        display_name: text("display_name"),
        real_name: text("real_name"),
        title: text("title"),
        email: text("email"),
        timezone: text("tz"),
        status: text("status_text"),
        is_bot: flag("is_bot"),
        deleted: flag("is_deleted"),
        gone: flag("is_deleted"),
        emoji: Some(text("status_emoji")).filter(|emoji| !emoji.is_empty()),
        pronouns: text("pronouns"),
        phone: text("phone"),
        tz_offset: user.get("tz_offset").and_then(|v| v.as_i64()).unwrap_or(0) as i32,
        presence: if said.is_empty() { was } else { Presence::of(&said) },
        id: id.clone(),
    };
    app.people.insert(id, person);
}

/// The person reply. Read field by field off the generic value for the same reason as
/// the others: a title sent as a number costs the title and not the card.
fn apply_person(app: &mut App, data: &serde_json::Value) {
    // This is the person card map (`runtime.go:1587`), not `wireUser`: it spells these `deleted` and
    // `timezone`. `wireUser` is the users list and spells the same two `is_deleted` and `tz`. Read
    // the builder, not the struct.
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
    app.person = Some(crate::app::Person {
        id: field("id"),
        handle: field("name"),
        display_name: field("display_name"),
        real_name: field("real_name"),
        title: field("title"),
        email: field("email"),
        timezone: field("tz"),
        status: field("status_text"),
        is_bot: flag("is_bot"),
        deleted: flag("is_deleted"),
        gone: flag("deleted"),
        emoji: Some(field("status_emoji")).filter(|emoji| !emoji.is_empty()),
        pronouns: field("pronouns"),
        phone: field("phone"),
        tz_offset: data.get("tz_offset").and_then(|v| v.as_i64()).unwrap_or(0) as i32,
        presence: crate::app::Presence::of(&field("presence")),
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
    app.bookmark_cursor = 0;
    if app.bookmarks.is_empty() {
        app.status = "no bookmarks here".into();
    }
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
    app.pin_cursor = 0;
    if app.pins.is_empty() {
        app.status = "nothing pinned here".into();
    }
}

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

/// The interface's own words for a refusal a person can act on. These are the sentences
/// `main`'s apply.rs gave these codes, word for word: the interface arriving from there expects
/// them, and a code it names should not reach the status line as a code. A code not listed here
/// keeps whatever Slack said, which is more than main did with it.
fn sentence(code: &str) -> Option<&'static str> {
    Some(match code {
        "no_session" => "not signed in",
        "session_expired" => "slack has ended this session. run oblak-sidecar login to sign in",
        "channel_not_found" => "there is no such channel",
        "is_archived" => "that channel is archived",
        "not_in_channel" => "you are not in that channel",
        "cant_delete_message" => "that message is not yours to delete",
        "msg_too_long" => "that is longer than slack takes",
        "no_text" => "there is nothing in it",
        "invalid_name" => "slack has no emoji by that name",
        "name_taken" => "there is already a channel by that name",
        "cant_invite_self" => "you are already there",
        "time_in_past" => "that time has gone by",
        "time_too_far" => "that is further off than slack takes",
        "user_not_found" => "there is no such person",
        "unknown_method" => "this workspace's slack does not have that",
        "login_already_open" => "the browser is already open",
        "not_a_slack_file" => "that file is not kept in slack",
        "file_has_no_download" => "slack gives no download for that file",
        _ => return None,
    })
}

/// Apply one line. Unknown events are ignored on purpose: a newer sidecar must
/// not break an older UI.
/// A list of words as the one comma-separated line the settings row keeps them in: the same
/// shape `App::keywords` reads back, so a list from Slack and a line typed here are one thing.
fn words_of(data: &serde_json::Value, key: &str) -> Option<String> {
    let list = data.get(key)?.as_array()?;
    let words: Vec<&str> = list
        .iter()
        .filter_map(|w| w.as_str())
        .map(str::trim)
        .filter(|w| !w.is_empty())
        .collect();
    Some(words.join(", "))
}

/// A thumbnail the UI asked for, answered with the path the sidecar wrote it to. The ask is
/// matched by the id it went out under, because two previews can be in flight at once and the
/// answer does not say which file it is for. An answer with no path is a file Slack has no
/// thumbnail for, which is not an error and must not be asked for again.
fn apply_thumb(app: &mut App, id: u64, data: &serde_json::Value) {
    let Some(at) = app.thumb_asks.iter().position(|(rid, _)| *rid == id) else {
        return;
    };
    let (_, file_id) = app.thumb_asks.remove(at);
    let path = data
        .get("path")
        .and_then(|v| v.as_str())
        .unwrap_or_default()
        .to_string();
    app.note_thumb(&file_id, &path);
}

/// What an answer does, dispatched on the command that asked for it. `main`'s interface works this way:
/// the ask is kept under the id the sidecar answers by, and the command decides what the payload means.
/// This branch sniffed the payload's shape instead, which cannot tell a person from a directory and
/// cannot tell an empty answer from an absent one. Each arm here is one of those shapes made explicit;
/// an arm that is not here yet falls through to the shape checks, so nothing regresses while the port runs.
fn answered(app: &mut App, ask: &Ask, id: u64, data: &serde_json::Value) -> bool {
    match ask.cmd {
        "hello" => {
            let theirs = data.get("protocol").and_then(|v| v.as_u64()).unwrap_or(0);
            // This sidecar always says which protocol it speaks (client.go:154), so a missing
            // one is a sidecar that was not built with this client - which is the case the
            // sentence is for. main warns on any mismatch and this now does the same.
            //
            // The arm cannot fire yet: the greeting is asked by `Sidecar::start`
            // (`sidecar.rs:71`), which has no `App` to record the ask in, so the answer is read
            // by the diagnostics branch. It is here because it is the shape the arriving
            // interface sends, and it goes live the day boot's asks are recorded.
            if theirs != u64::from(oblak_protocol::PROTOCOL_VERSION) {
                app.status = format!(
                    "the sidecar speaks protocol {theirs} and this is {}; build them both again",
                    oblak_protocol::PROTOCOL_VERSION
                );
            }
            true
        }
        "connect" => {
            // No sidebar ask here. This answer arrives before the session line says the
            // workspace is live, and asking then is the mistake boot.rs:5-8 records: the
            // sidecar answers no_such_workspace. `connect_requests` asks once the session is
            // live, and that ask is guarded by the state.
            app.moving = false;
            true
        }
        // The words that count as a mention, as Slack now holds them. The sidecar answers with
        // the list it just wrote (`commands.go:1542`), and this branch kept the words in `ui`
        // only when they were typed here - so a word added on another client never reached the
        // bell here. The same list rides on every sidebar (`commands.go:415`).
        "set_keywords" => {
            if let Some(words) = words_of(data, "keywords") {
                app.ui.set("keywords", &words);
            }
            true
        },
        // Who someone is, and the whole directory. Both already have a handler here that
        // decodes the payload; the command only says which one to run. The card they asked
        // for was already filled above.
        "person" => {
            if let Some(user) = data.get("user") {
                apply_person(app, user);
            }
            true
        }
        "directory" => {
            apply_directory(app, data);
            // A name that was looked up while it was being written, and a mention list that
            // was waiting on this answer.
            app.recomplete();
            true
        }
        // This sidecar answers `emoji.list` as `{names, aliases, total}` (`commands.go:991-1004`),
        // not as the raw `{emoji: {name: url}}` table `apply_emoji` decodes - that decode reads
        // the shape Slack's own API returns, and this sidecar does not pass it on. So
        // `own_emoji` and `emoji_alias` were initialised (`app.rs:2152`) and never written, and
        // the `:` completion (`complete.rs:245`) never offered the workspace's own emoji.
        "emoji" => {
            app.emoji_asked = true;
            app.own_emoji = data
                .get("names")
                .and_then(|v| v.as_array())
                .map(|rows| {
                    rows.iter()
                        .filter_map(|n| n.as_str())
                        .map(str::to_string)
                        .collect()
                })
                .unwrap_or_default();
            app.emoji_alias = data
                .get("aliases")
                .and_then(|v| v.as_object())
                .map(|table| {
                    table
                        .iter()
                        .filter_map(|(name, of)| of.as_str().map(|of| (name.clone(), of.to_string())))
                        .collect()
                })
                .unwrap_or_default();
            app.recomplete();
            true
        }
        "usergroups" => {
            apply_usergroups(app, data);
            app.recomplete();
            true
        }
        // The slash table. Nothing in the client ever set it: the composer asked for it
        // (`complete.rs:257`) and the answer had nowhere to go, so `/` offered nothing in a
        // real session. main fills it from this reply (`apply.rs:327-336`).
        "commands" => {
            app.commands = data
                .get("commands")
                .and_then(|v| v.as_array())
                .map(|rows| {
                    rows.iter()
                        .filter_map(|c| {
                            let name = c.get("name").and_then(|v| v.as_str())?;
                            let usage = c.get("usage").and_then(|v| v.as_str()).unwrap_or("");
                            let desc = c.get("desc").and_then(|v| v.as_str()).unwrap_or("");
                            Some((name.to_string(), format!("{usage} {desc}").trim().to_string()))
                        })
                        .collect()
                })
                .unwrap_or_default();
            app.recomplete();
            true
        },
        // Our own message, as the sidecar posted it (`commands.go:810`). It does not emit this
        // one as an event: while the socket is live Slack echoes it back as `message_new`, and
        // while the socket is down this answer is the only copy there is. `push_message` is the
        // same door the event goes through - it replaces a row with the same ts and takes the
        // place of the optimistic row by client_id - so the live case stays one row.
        "send" | "forward" => {
            // The message says which channel it went to, and for a forward that is not the one
            // it came from: `forward` sets the destination before sending (`commands.go:909`)
            // and the wire message carries it (`wire.go:221`). The ask's own channel is the
            // fallback, for an answer that leaves it off.
            let channel = data
                .get("message")
                .and_then(|m| m.get("channel_id"))
                .and_then(|v| v.as_str())
                .filter(|c| !c.is_empty())
                .or_else(|| ask.args.get("channel_id").and_then(|v| v.as_str()))
                .unwrap_or_default()
                .to_string();
            if let Ok(wire) = serde_json::from_value::<WireMessage>(
                data.get("message").cloned().unwrap_or_default(),
            ) {
                if !channel.is_empty() && !wire.ts.is_empty() {
                    let me = app.self_id.clone();
                    app.push_message(message_of(wire, &channel, &me));
                }
            }
            // The waiting send is over either way, which is what the shape ladder did below.
            if matches!(&app.send_wait, Some((want, _)) if *want == id) {
                app.send_wait = None;
            }
            true
        }
        // A preview the UI asked for. The answer carries where the sidecar put it, and which
        // file it is for is the id it went out under.
        "thumb" => {
            apply_thumb(app, id, data);
            true
        }
        // The four moves, in the order docs/adapter.md takes them. Each of these already has a
        // handler below that reads the payload and does the work; the command only says which
        // handler to run. So this routes, and the handlers stay exactly as they are. A payload
        // that does not fit falls through to the shape checks instead of being dropped.
        "sidebar" => match serde_json::from_value::<SidebarPayload>(data.clone()) {
            Ok(payload) => {
                apply_sidebar(app, payload);
                true
            }
            Err(_) => false,
        },
        "history" => match serde_json::from_value::<HistoryPayload>(data.clone()) {
            Ok(payload) => {
                apply_history(app, payload);
                true
            }
            Err(_) => false,
        },
        "thread" => match serde_json::from_value::<ThreadPayload>(data.clone()) {
            Ok(payload) => {
                apply_thread(app, payload, data);
                true
            }
            Err(_) => false,
        },
        "permalink" => {
            let url = data.get("url").and_then(|v| v.as_str()).unwrap_or_default().to_string();
            app.copy(url, "copied the link");
            true
        }
        "slash" => {
            if let Some(said) = data.get("text").and_then(|v| v.as_str()) {
                if !said.is_empty() {
                    app.status = said.to_string();
                }
            }
            true
        }
        // There is no `save_file` arm on purpose. The shape ladder below already reads a saved
        // path, and it does more than main's arm does: it hands the path to the desktop's
        // opener and keeps it on the card that asked (review-log 379). main's arm only sets the
        // status line because main's loop does the rest elsewhere; porting that thin arm here
        // took the thick behaviour away.
        "create_section" => {
            let id = data.get("id").and_then(|v| v.as_str()).unwrap_or_default().to_string();
            let channel = ask.args.get("channel_id").and_then(|v| v.as_str()).unwrap_or_default().to_string();
            if !id.is_empty() && !channel.is_empty() {
                app.ask("move", serde_json::json!({ "channel_id": channel, "to": id }));
            }
            app.ask("sidebar", serde_json::json!({}));
            true
        }
        "mute" | "notify" | "star" | "move" | "delete_section" => {
            app.ask("sidebar", serde_json::json!({}));
            true
        }
        // A member list changes and nothing else refreshes the channel for these two: no socket
        // event calls refresh and neither is in the list that asks for the sidebar again, so the
        // count on screen stayed as it was until something unrelated asked. audits 33, finding 1.
        "invite" | "kick" => {
            let channel = ask
                .args
                .get("channel_id")
                .and_then(|v| v.as_str())
                .unwrap_or_default()
                .to_string();
            if !channel.is_empty() {
                app.ask("channel_info", serde_json::json!({ "channel_id": channel }));
            }
            true
        }
        "mark_unread" => {
            let channel = ask.args.get("channel_id").and_then(|v| v.as_str()).unwrap_or_default().to_string();
            let last_read = data.get("last_read").and_then(|v| v.as_str()).unwrap_or_default().to_string();
            if let Some(row) = app.row_of(&channel) {
                app.rows[row].unread = app.rows[row].unread.max(1);
                // An absent marker is not a marker of zero: it is the wire saying nothing,
                // and writing it would make every message look newer than this row.
                if !last_read.is_empty() {
                    app.rows[row].last_read = last_read;
                }
            }
            if app.open_id() == Some(channel.as_str()) {
                app.new_from = ask.args.get("ts").and_then(|v| v.as_str()).map(|ts| ts.to_string());
            }
            true
        }
        _ => false,
    }
}

pub fn apply_line(app: &mut App, line: &Line) {
    match line {
        Line::Reply(Reply {
            id,
            ok: false,
            error,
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
            // The interface's sentence first, for the codes it names; Slack's own words for
            // everything else, because a code that reaches the status line raw is a code a person
            // has to look up.
            app.status = match sentence(&code) {
                Some(said) => said.to_string(),
                None if !message.is_empty() => match retry_after {
                    Some(secs) if secs > 0 => format!("{} (retry in {}s)", message, secs),
                    _ => message,
                },
                None if !code.is_empty() => code.clone(),
                None => "the sidecar refused that".to_string(),
            };
            // An ask that is refused is an ask that is over: the pane must not keep saying
            // `searching` for an answer that came back as an error (review-log 578).
            app.search_pending = false;
            // 10.12's `edit window closed`: Slack refuses an edit it is too late for, and the
            // sentence says what happened rather than passing the code through. The composer stops
            // editing with the words kept, so nothing typed is lost (review-log 582).
            if code == "edit_window_closed" {
                app.status = "slack won't accept edits after a while; this one is too old".into();
                if app.editing.is_some() {
                    app.editing = None;
                    app.composer_focus = true;
                }
            }
            if matches!(
                code.as_str(),
                "session_expired" | "invalid_auth" | "token_revoked" | "not_authed"
            ) {
                app.state = oblak_protocol::SessionState::Expired;
            }
            // 474: a message Slack refused is not a sent message. If this refusal is the answer
            // to the send that is waiting, the words go back into the composer and the status
            // keeps Slack's own sentence for why.
            if let Some((want, text)) = app.send_wait.clone() {
                if want == *id {
                    app.send_wait = None;
                    let why = app.status.clone();
                    app.send_failed(&text, &why);
                }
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
            return;
        }
        Line::Reply(Reply {
            id,
            ok: true,
            data: Some(data),
            ..
        }) => {
            // The ask this answers, if the UI still holds it, and the arm for the command that asked.
            // Anything answered() does not handle falls through to the shape checks below, which is
            // what keeps this a port rather than a rewrite: nothing that works today stops working.
            // An answer for an ask that was given up on is still read: the ask is kept for
            // exactly this, bounded to 32. A live session drops an unknown id without a word, so
            // a page that arrived after its deadline would otherwise be thrown away.
            if let Some(ask) = app.pending.remove(id).or_else(|| app.take_gave_up(*id)) {
                // A card that asked for this answer fills before anything else decides what
                // the answer means. main fills the card on the way out of every answer; this
                // branch wrote `fill_card` and called it nowhere, so a card whose list came
                // from the sidecar kept its spinner for ever. It no-ops when no overlay is
                // waiting on this card number, so every answer can call it.
                app.fill_card(&ask, data);
                if answered(app, &ask, *id, data) {
                    return;
                }
            }
            // 475: the send that was waiting has landed. Forgetting it here is what stops a
            // later refusal from putting these words back over a draft that has moved on.
            if matches!(&app.send_wait, Some((want, _)) if want == id) {
                app.send_wait = None;
            }
            // A thumbnail answer belongs to a request the UI made for a preview, not to a
            // save the person asked for: it fills the picture and opens nothing. An answer
            // with no path is a file Slack has no thumbnail for, which is not an error and
            // must not be asked for again.
            if app.thumb_asks.iter().any(|(rid, _)| *rid == *id) {
                apply_thumb(app, *id, data);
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
            } else if data.get("files").is_some()
                && (data.get("page").is_some() || data.get("pages").is_some())
            {
                // The files list answers `{files, page, pages, total}` and the files *search*
                // answers `{files, total}` (`commands.go:1387`). Same two keys at the front, and the
                // search does not echo `query` on the way back, so `query` cannot tell them apart -
                // which is what the branch above assumed. Page and pages are what only the list
                // carries. Without this a search answer was drawn as the channel files and the
                // search pane stayed empty.
                apply_files(app, data);
            } else if data.get("files").is_some() {
                // A files search: `{files, total}`, with no page and no query to say so.
                if let Ok(payload) = serde_json::from_value::<FilesSearchPayload>(data.clone()) {
                    apply_file_search(app, payload);
                }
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
            } else if data.get("next_cursor").is_some()
                && (data.get("users").is_some() || data.get("people").is_some())
            {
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
            } else if data.get("user").is_some_and(|u| u.get("id").is_some()) {
                // The client's person command answers {"user": wireUser} (commands.go, `person`), so
                // the card decodes that object. It used to read a flat map the manager built.
                apply_person(app, &data["user"]);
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
                apply_history(app, payload);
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
            "presence_changed" | "presence" => {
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
            // The sign-in flow's own words. client.go emits one line per step - what to open,
            // what to paste, what Slack said - and the card that asked for the sign-in is the
            // only thing that can show them. Nothing opens the card from here: a person who has
            // not asked to sign in does not get a card appearing under their hands.
            "login" => {
                if let Some(card) = app.sign_in.as_mut() {
                    if let Some(line) = data.get("text").and_then(|v| v.as_str()) {
                        if !line.is_empty() {
                            card.said.push(line.to_string());
                        }
                    }
                }
            }
            // An error with no reply to carry it: a line the sidecar could not read, or a send
            // it could only half finish. The status line is the one surface that always exists,
            // so a failure that no answer will mention still says that it happened.
            "error" => {
                let message = data.get("message").and_then(|v| v.as_str()).unwrap_or_default();
                let code = data.get("code").and_then(|v| v.as_str()).unwrap_or_default();
                if !message.is_empty() {
                    app.status = message.to_string();
                } else if !code.is_empty() {
                    app.status = format!("the sidecar reported {}", code);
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
                // The sidecar sends the person under `user` (`client.go:384`), and our own status on
                // its own. This is how names arrive at all: a page of messages is answered before
                // the people on it are known, so an unread upsert is a screen of raw ids.
                if let Some(user) = data.get("user").filter(|user| user.is_object()) {
                    apply_upsert(app, user);
                }
                let data = data.get("user").unwrap_or(data);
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
                // `markAllRead` sends one of these for every channel it marked, and it carries
                // ids rather than a marker: each channel was marked up to its own newest
                // message, so there is no single ts to keep. Until 2 Jan this arm read only
                // `channel_id` and `latest`, so that event cleared nothing at all (audits 37.5).
                // The marker is left where it was, because this event does not say what it became.
                if let Some(marked) = data.get("channels").and_then(|v| v.as_array()) {
                    for channel in marked.iter().filter_map(|v| v.as_str()) {
                        if let Some(row) = app.rows.iter_mut().find(|r| r.id == channel) {
                            row.unread = 0;
                            row.mention = 0;
                        }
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
                        row.member = member;
                    }
                    if let Some(name) = data.get("name").and_then(|v| v.as_str()) {
                        if !name.is_empty() {
                            row.name = name.to_string();
                        }
                    }
                    // Archiving says only this: `{id, archived}` (`runtime.go:2912`). Read it,
                    // or a channel archived while the client is open keeps drawing as live.
                    if let Some(archived) = data.get("archived").and_then(|v| v.as_bool()) {
                        row.archived = archived;
                    }
                }
            }
            // A read marker that moved, here or on another device. Slack sends the marker and
            // the counts with it, so the row is corrected to what Slack says rather than to
            // anything counted here: the row already holds the cursor, this only moves it.
            "read" => {
                let id = data
                    .get("channel_id")
                    .and_then(|v| v.as_str())
                    .unwrap_or_default();
                if !id.is_empty() {
                    if let Some(row) = app.rows.iter_mut().find(|r| r.id == id) {
                        if let Some(ts) = data.get("last_read").and_then(|v| v.as_str()) {
                            if !ts.is_empty() {
                                row.last_read = ts.to_string();
                            }
                        }
                        if let Some(n) = data.get("unread").and_then(|v| v.as_u64()) {
                            row.unread = n.min(u32::MAX as u64) as u32;
                        }
                        if let Some(n) = data.get("mention").and_then(|v| v.as_u64()) {
                            row.mention = n.min(u32::MAX as u64) as u32;
                        }
                    }
                }
            }
            // The channel is gone - left, archived, deleted. The row is dropped rather than
            // marked, and every index that points into rows goes with it: a section holds row
            // indices and the cursor order is rebuilt, so the cursor cannot be left pointing at
            // whichever row moved up into the gap. If it was the channel on screen, the screen is
            // forgotten the way leaving a workspace forgets it.
            "channel_gone" => {
                let id = data
                    .get("channel_id")
                    .and_then(|v| v.as_str())
                    .unwrap_or_default();
                if let Some(at) = app.rows.iter().position(|r| r.id == id) {
                    let was_open = app.open_channel == Some(at);
                    app.rows.remove(at);
                    for section in app.sections.iter_mut() {
                        section.rows.retain(|r| *r != at);
                        for r in section.rows.iter_mut() {
                            if *r > at {
                                *r -= 1;
                            }
                        }
                    }
                    app.rebuild_order();
                    app.open_channel = match app.open_channel {
                        Some(o) if o == at => None,
                        Some(o) if o > at => Some(o - 1),
                        keep => keep,
                    };
                    if was_open {
                        // The store is forgotten by id rather than through `set_messages`, which
                        // reads the open channel: by here the index has already moved to the row
                        // that took the gap, so asking it which channel is open would empty the
                        // wrong one and leave this one's messages behind.
                        app.store.forget(&id);
                        app.msg_cursor = 0;
                        app.thread_open = false;
                        app.thread_root = None;
                        app.thread_messages.clear();
                        app.status = "that channel is gone".into();
                    }
                }
            }
            // A pin moved, here or somewhere else. The pane's list belongs to one channel, so a
            // change to another channel is not ours to act on; for the channel on screen the
            // list is marked unloaded, which is the state the pane already has for exactly this.
            "pinned" => {
                let id = data
                    .get("channel_id")
                    .and_then(|v| v.as_str())
                    .unwrap_or_default();
                let on = data.get("on").and_then(|v| v.as_bool()).unwrap_or(false);
                if !id.is_empty() && app.open_channel_id() == id {
                    app.pins_loaded = false;
                    app.status = if on {
                        "a pin was added in this channel".into()
                    } else {
                        "a pin was removed from this channel".into()
                    };
                }
            }
            // A do-not-disturb snooze, set here or in another client. `until` is epoch seconds
            // and zero means it is off.
            "snooze" => {
                let until = data.get("until").and_then(|v| v.as_i64()).unwrap_or(0);
                // The card asks `self.snooze` whether to offer "turn notifications back on", and
                // nothing wrote that field until now: declared, initialised to zero, read, never
                // written, so the row could never appear (audits 40.5).
                app.snooze = until;
                app.status = if until > 0 {
                    format!("do not disturb until {}", crate::when::clock(until))
                } else {
                    "do not disturb is off".into()
                };
            }
            "stale" => {
                // The socket came back and something on screen was counted before it went down.
                // The flag is the whole of the re-ask: the loop sends `sidebar` whenever it is up
                // (`main.rs:569`), which is what closed the TODO in `docs/reconnect.md`. This
                // comment used to say nothing re-asked for it, and that was wrong when it was
                // written - the flag had no writer, not no reader.
                //
                // The line says which surface it is about: the sidecar says what went stale, and
                // saying "sidebar" when the emoji list is the stale one is the same fault one size
                // smaller.
                let what = data.get("what").and_then(|v| v.as_str()).unwrap_or_default();
                match what {
                    "sidebar" => {
                        app.sidebar_wanted = true;
                        app.status = "the sidebar may be out of date".into();
                    }
                    "emoji" => app.status = "the emoji list may be out of date".into(),
                    other if !other.is_empty() => {
                        app.status = format!("{} may be out of date", other)
                    }
                    _ => app.status = "something on screen may be out of date".into(),
                }
            }
            "elsewhere" => {
                // A workspace that is not the open one: how much is waiting there, and whether
                // Slack still takes its session (`quiet.go:67`, `quiet.go:112`). Whether a row
                // draws a dot is the UI's; the state has to be true here or the UI has nothing
                // to draw.
                let team = data.get("team_id").and_then(|v| v.as_str()).unwrap_or_default();
                if !team.is_empty() {
                    let entry = app.elsewhere.entry(team.to_string()).or_default();
                    if data.get("state").and_then(|v| v.as_str()) == Some("expired") {
                        entry.expired = true;
                    } else {
                        entry.unread = data.get("unread").and_then(|v| v.as_bool()).unwrap_or(false);
                        entry.mention = data.get("mention").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
                        entry.expired = false;
                    }
                }
            }
            "notify" => {
                // The sidecar's own notification, already deduped per message and carrying the
                // reasons it fired (`notify.go:377`). A terminal's way of saying so is the bell,
                // so this sets the one field the loop rings once and clears, the same path a
                // mention takes; the status line says which channel. Deliberately nothing more:
                // no title change, no flash.
                let name = data
                    .get("channel_name")
                    .and_then(|v| v.as_str())
                    .filter(|n| !n.is_empty())
                    .map(|n| n.to_string())
                    .or_else(|| {
                        data.get("channel_id")
                            .and_then(|v| v.as_str())
                            .map(|n| n.to_string())
                    });
                // The reasons are worked out in the sidecar (`notify.go:369-381`) and were thrown
                // away here: a reply in a followed thread and a direct mention rang the same bell
                // with the same words (audits 40.5).
                let because = match data
                    .get("reasons")
                    .and_then(|v| v.as_array())
                    .and_then(|list| list.first())
                    .and_then(|v| v.as_str())
                    .unwrap_or_default()
                {
                    "mention" => "a mention",
                    "thread_reply" => "a reply in a thread you follow",
                    "dm" => "a direct message",
                    "mpdm" => "a group message",
                    _ => "a message",
                };
                if let Some(name) = name {
                    app.status = format!("{} in {}", because, name);
                    app.mention_notice = Some(name);
                }
            }
            "session" | "hello" => {
                if let Some(team) = data.get("team_name").and_then(|v| v.as_str()) {
                    app.team = team.to_string();
                }
                // The name is what the header shows; the id is what every command
                // takes, and boot used to send `sidebar` with no team at all.
                if let Some(id) = data.get("team_id").and_then(|v| v.as_str()) {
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
                // A session event carries how long do-not-disturb has left, and nothing read it:
                // the settings row asks `app.snooze`, which only the `snooze` event wrote before
                // this (audits 40.5).
                if let Some(minutes) = data.get("snooze_minutes").and_then(|v| v.as_i64()) {
                    app.snooze = if minutes > 0 {
                        chrono::Utc::now().timestamp() + minutes * 60
                    } else {
                        0
                    };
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
                // A session the sidecar could not open says why, in Slack's own words
                // (`sessions.go:345`). The state already sends the person to the sign-in card;
                // the reason goes on the status line, so the card stays the UI's to draw.
                if app.state == oblak_protocol::SessionState::Expired {
                    if let Some(why) = data
                        .get("error")
                        .and_then(|v| v.as_str())
                        .filter(|w| !w.is_empty())
                    {
                        app.status = format!("signed out: {}", why);
                    }
                }
                // A session line that says live is a connection that has just opened, and
                // whatever the old one had in flight is never coming back: a history page
                // that was asked for, an upload that was halfway. Left set they are the two
                // states that stick for the rest of the session - paging never asks again
                // for that channel, and `⇡ big.png 43%` sits on the composer line forever.
                if app.state == oblak_protocol::SessionState::Live {
                    if app.status == WAITING {
                        app.status.clear();
                    }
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
                            pinned: m.pinned,
                            is_broadcast: m.is_broadcast,
                            client_id: m.client_id,
                            bot_name: m.bot_name,
                            ..Default::default()
                        };
                        // 10.4: a reply to the thread that is open lands in the pane. Nothing did
                        // this before, so a reply arriving while the pane was open stayed in the
                        // channel list behind it until the thread was reopened. If the pane is not
                        // at its end the reply is counted instead of shown, because moving the
                        // window under a person reading the top of a thread is the thing the line
                        // exists to prevent (review-log 499).
                        let root = row.thread_ts.clone().unwrap_or_else(|| row.ts.clone());
                        if app.thread_open && app.thread_root.as_deref() == Some(root.as_str()) {
                            let at_bottom = app.thread_cursor + 1 >= app.thread_messages.len();
                            app.thread_messages.push(row.clone());
                            if at_bottom {
                                app.thread_cursor = app.thread_messages.len().saturating_sub(1);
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
            "message_changed" => {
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
            "message_deleted" => {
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
                // A send that failed before Slack took it says so here, with no reply to carry it
                // (`runtime.go:800`: the same event, with `error` and no `ts`). Ignoring that field
                // made a message that never went look like one that did - the worst of the two
                // outcomes, because the composer has already cleared.
                if let Some(why) = data
                    .get("error")
                    .and_then(|v| v.as_str())
                    .filter(|w| !w.is_empty())
                {
                    app.status = format!("not sent: {}", why);
                }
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
            // reaction nobody has.
            "reactions_changed" | "reaction" => {
                let channel = data
                    .get("channel_id")
                    .and_then(|v| v.as_str())
                    .unwrap_or_default();
                let ts = data.get("ts").and_then(|v| v.as_str()).unwrap_or_default();
                // Two shapes for one event. The manager sends emoji/action; live.go relays
                // Slack's own fields, name/on. Read both here rather than teach the sidecar a
                // second vocabulary for a thing it already says.
                let emoji = data
                    .get("emoji")
                    .or_else(|| data.get("name"))
                    .and_then(|v| v.as_str())
                    .unwrap_or_default();
                let added = data.get("action").and_then(|v| v.as_str()) == Some("added")
                    || data.get("on").and_then(|v| v.as_bool()) == Some(true);
                // A live reaction says who made it, and somebody else's reaction is not ours to
                // draw as ours. The manager's answer is our own action, so it defaults to true.
                let mine = match data.get("user_id").and_then(|v| v.as_str()) {
                    Some(who) => !who.is_empty() && who == app.self_id.as_str(),
                    None => true,
                };
                // One rule, two places: the channel's window in the store, and the thread's own
                // rows, which are a page the sidecar sent rather than a window (review-log 352).
                fn react(m: &mut oblak_store::Message, emoji: &str, added: bool, mine: bool) {
                    match m.reactions.iter_mut().find(|r| r.name == emoji) {
                        Some(r) => {
                            if added {
                                r.count += 1;
                                r.mine = mine;
                            } else if r.count > 1 {
                                r.count -= 1;
                                r.mine = false;
                            } else {
                                m.reactions.retain(|r| r.name != emoji);
                            }
                        }
                        None => {
                            if added {
                                m.reactions.push(oblak_store::Reaction {
                                    name: emoji.to_string(),
                                    count: 1,
                                    mine,
                                    users: Vec::new(),
                                });
                            }
                        }
                    }
                }
                if !emoji.is_empty() {
                    app.store.channel_mut(channel).edit(ts, |m| {
                        if m.channel_id == channel {
                            react(m, emoji, added, mine);
                        }
                    });
                    for m in app.thread_messages.iter_mut() {
                        if m.channel_id == channel && m.ts == ts {
                            react(m, emoji, added, mine);
                        }
                    }
                }
            }
            _ => {}
        },
        _ => {}
    }
}

/// Slack wraps a channel's topic and purpose as `{"value": "..."}`. A missing one, or one
/// whose value is not a string, reads as empty rather than as a guess.
fn value_of(v: &Option<serde_json::Value>) -> String {
    v.as_ref()
        .and_then(|v| v.get("value"))
        .and_then(|v| v.as_str())
        .unwrap_or_default()
        .to_string()
}

fn apply_sidebar(app: &mut App, payload: SidebarPayload) {
    if let Some(words) = &payload.keywords {
        app.ui.set("keywords", &words.join(", "));
    }
    if let Some(mode) = &payload.notify {
        app.ui.set("notify", mode);
    }
    if let Some(me) = payload.me.as_ref() {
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
            kind: match c.kind.as_str() {
                "private" => RowKind::Private,
                "dm" => RowKind::Dm,
                "group_dm" => RowKind::GroupDm,
                _ => RowKind::Channel,
            },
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
            member: c.member,
            topic: value_of(&c.topic),
            purpose: value_of(&c.purpose),
            member_count: c.member_count,
        });
    }
    let sections: Vec<Section> = payload
        .sections
        .iter()
        .map(|s| Section {
            id: s.id.clone(),
            kind: s.kind.clone(),
            name: s.name.clone(),
            rows: s
                .channel_ids
                .iter()
                .filter_map(|id| index_of.get(id).copied())
                .collect(),
            collapsed: s.collapsed,
        })
        .collect();
    if !rows.is_empty() {
        app.rows = rows;
    }
    if !sections.is_empty() {
        app.sections = sections;
        app.rebuild_order();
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

/// A reaction as the row stores it: the name and how many people used it.
fn reactions_of(list: Vec<WireReaction>, me: &str) -> Vec<oblak_store::Reaction> {
    list.into_iter()
        .filter(|r| !r.name.is_empty())
        .map(|r| oblak_store::Reaction {
            mine: !me.is_empty() && r.users.iter().any(|u| u == me),
            name: r.name,
            count: r.count,
            users: r.users,
        })
        .collect()
}

fn apply_thread(app: &mut App, payload: ThreadPayload, data: &serde_json::Value) {
    let channel = payload.channel_id.clone();
    let me = app.self_id.clone();
    let older = std::mem::take(&mut app.thread_paging);
    let page: Vec<oblak_store::Message> = payload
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
            pinned: m.pinned,
            is_broadcast: m.is_broadcast,
            client_id: m.client_id,
            bot_name: m.bot_name,
            ..Default::default()
        })
        .collect();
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
        app.thread_messages = page;
    }
    app.thread_messages
        .sort_by(|a, b| a.order_key().total_cmp(&b.order_key()));
    app.thread_root = if payload.root_ts.is_empty() {
        app.thread_messages.first().map(|m| m.ts.clone())
    } else {
        Some(payload.root_ts)
    };
    app.thread_participants = payload.participants;
    app.thread_open = true;
    app.thread_channel = Some(payload.channel_id.clone());
    // A fresh page is the newest replies, so nothing is waiting any more and the cursor has to be
    // inside it: the page can be shorter than the one the cursor was placed in (review-log 503).
    // An older page is not the newest replies, so the count and the cursor stay where they are.
    if !older {
        app.new_replies = 0;
        app.thread_cursor = app
            .thread_cursor
            .min(app.thread_messages.len().saturating_sub(1));
    }
    // Where the page before this one starts, when the sidecar says there is one. 10.4 wants the
    // replies to page upward like the main list and the cursor was being dropped (review-log 504).
    app.thread_next = data
        .get("next_cursor")
        .and_then(|v| v.as_str())
        .filter(|c| !c.is_empty())
        .map(|c| c.to_string());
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
    match payload.sessions.first() {
        Some(s) if !s.team_id.is_empty() => {
            app.team_id = s.team_id.clone();
            if !s.team_name.is_empty() {
                app.team = s.team_name.clone();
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
            pinned: m.pinned,
            is_broadcast: m.is_broadcast,
            client_id: m.client_id,
            bot_name: m.bot_name,
            ..Default::default()
        })
        .collect();
    messages.sort_by(|a, b| a.order_key().total_cmp(&b.order_key()));
    // The first page comes through the same cap as every other, so there is one rule for rows
    // entering the pane rather than a rule per entry point.
    let newest = messages.len().saturating_sub(1);
    let (messages, _) = oblak_store::cap_rows(messages, oblak_store::HARD_CAP, newest, false);
    // A reply nobody is waiting for is not a channel change. A slow open for one channel that lands
    // after the person has opened another must not drag them back: the page goes into the store for
    // the channel it names, so the next open of it is warm, and the view stays where the person put
    // it (review-log 676).
    // A reply is stale only when a different open is outstanding: with nothing outstanding it is the
    // answer to the last ask (the boot open, or a respawn's reopen), and it must land.
    let waited = was_open || app.opening.is_none() || app.opening.as_deref() == Some(id.as_str());
    if !waited {
        for m in messages {
            app.store.channel_mut(&id).insert(m);
        }
        return;
    }
    app.opening = None;
    // A page from senders nobody has named yet asks for the names once, not per row.
    app.names_wanted = true;
    // Whatever was half-typed in this channel comes back with it, and the composer
    // takes the keys: a channel change is not a keystroke, it is a fresh place to type.
    // Typing in the composer wins over anything kept for the channel, and a reopen of the
    // channel already on screen must not eat it. An empty composer still takes the kept draft,
    // which is what makes switching away and back work.
    app.draft = if was_open && !app.draft.trim().is_empty() {
        app.draft.clone()
    } else {
        app.kept_draft(&id).into()
    };
    app.composer_focus = true;
    app.drafts_wanted = true;

    if let Some(idx) = app.rows.iter().position(|r| r.id == id) {
        app.open_channel = Some(idx);
    }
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
    let kept = match app.land_ts.take() {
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
    app.set_messages(messages);
    app.msg_cursor = cursor;
    app.focus = crate::app::Focus::Main;
}

/// One wire message as the store keeps it. The same shape arrives in a page of history, in a
/// thread and in the answer to a send (`commands.go:810`), so all three come through here: the
/// reactions and cards are converted with the reader's own id, because a reaction is "mine" or
/// it is not, and everything else is a field.
fn message_of(wire: WireMessage, channel_id: &str, me: &str) -> oblak_store::Message {
    oblak_store::Message {
        channel_id: channel_id.to_string(),
        ts: wire.ts,
        thread_ts: wire.thread_ts,
        user_id: wire.user_id,
        text: wire.text,
        reply_count: wire.reply_count,
        is_deleted: wire.is_deleted,
        is_system: wire.is_system,
        edited_ts: wire.edited_ts,
        reactions: reactions_of(wire.reactions, me),
        files: files_of(wire.files),
        blocks: wire.blocks,
        cards: cards_of(wire.cards),
        pinned: wire.pinned,
        is_broadcast: wire.is_broadcast,
        client_id: wire.client_id,
        bot_name: wire.bot_name,
        ..Default::default()
    }
}

fn apply_history(app: &mut App, payload: HistoryPayload) {
    let me = app.self_id.clone();
    let channel_id = payload.channel_id.clone();
    let mut messages: Vec<oblak_store::Message> = payload
        .messages
        .into_iter()
        .map(|m| message_of(m, &channel_id, &me))
        .collect();
    messages.sort_by(|a, b| a.order_key().total_cmp(&b.order_key()));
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
    if open.as_deref() != Some(payload.channel_id.as_str()) {
        app.history_asked = false;
        return;
    }
    // An older page goes above the list, and the message under the cursor stays under it:
    // its ts is noted before the merge and found again after, so the person's place does
    // not move when a page arrives. A page that arrives twice does not double the list.
    let held = app.messages().get(app.msg_cursor).map(|m| m.ts.clone());
    let mut all = app.take_messages();
    for m in messages {
        if !all.iter().any(|h| h.ts == m.ts) {
            all.push(m);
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
}

#[cfg(test)]
mod tests {
    // A refusal the interface names gets the interface's words, and one it does not gets Slack's.
    // These sentences are main's, word for word, because the interface arriving from there expects
    // them (docs/adapter.md). A code that reached the status line raw is a code a person has to
    // look up.
    #[test]
    fn a_refusal_says_what_the_interface_says() {
        let mut app = crate::fixture::app();
        apply_line(
            &mut app,
            &line(r#"{"kind":"reply","id":1,"ok":false,"error":{"code":"no_session","message":"no session"}}"#),
        );
        assert_eq!(app.status, "not signed in", "the interface's sentence, not Slack's message");
        apply_line(
            &mut app,
            &line(r#"{"kind":"reply","id":2,"ok":false,"error":{"code":"some_new_code","message":"slack said this"}}"#),
        );
        assert_eq!(app.status, "slack said this", "a code neither side names keeps Slack's words");
        apply_line(
            &mut app,
            &line(r#"{"kind":"reply","id":3,"ok":false,"error":{"code":"another_code","message":""}}"#),
        );
        assert_eq!(app.status, "another_code", "and with no message, the code, as before");
    }

    // An answer is read by the command that asked it, not by the shape of its payload. A
    // permalink answer is a url and nothing that says it is one, so the shape can only guess;
    // the ask says what it is. This is how the interface arriving from `main` reads answers
    // (docs/adapter.md), and why the ask is kept under the id it went out with.
    #[test]
    fn a_reply_is_read_by_the_command_that_asked() {
        let mut app = crate::fixture::app();
        app.ask("permalink", serde_json::json!({}));
        let ask = app.outbox.pop().expect("the ask is in the outbox");
        app.sent(7, ask);
        apply_line(
            &mut app,
            &line(
                r#"{"kind":"reply","id":7,"ok":true,"data":{"url":"https://hackclub.slack.com/archives/C1/p1"}}"#,
            ),
        );
        assert_eq!(
            app.pending_copy.as_deref(),
            Some("https://hackclub.slack.com/archives/C1/p1"),
            "the url went where a copy goes"
        );
        assert!(
            app.pending.is_empty(),
            "and the ask is spent, so a second answer for that id cannot act twice"
        );
    }

    // A sidebar answer that carries channels and no sections is still a sidebar. The shape check
    // below asks for `sections` before it will read one, and the payload from main defaults that
    // field, so an answer without it was dropped on the floor. The command that asked says what
    // the answer is; the shape was only ever a guess at it.
    #[test]
    fn a_sidebar_answer_with_no_sections_is_still_a_sidebar() {
        let mut app = crate::fixture::app();
        app.ask("sidebar", serde_json::json!({}));
        let ask = app.outbox.pop().expect("the ask is in the outbox");
        app.sent(9, ask);
        apply_line(
            &mut app,
            &line(
                r#"{"kind":"reply","id":9,"ok":true,"data":{"channels":[{"id":"C7","name":"only-channels","kind":"channel"}]}}"#,
            ),
        );
        assert!(
            app.row_of("C7").is_some(),
            "the channel the answer named is in the sidebar: {:?}",
            app.rows.iter().map(|r| r.id.as_str()).collect::<Vec<_>>()
        );
    }

    // The words that count as a mention come from Slack, not from this client's own memory of
    // what was typed here. The sidecar answers a `set_keywords` with the list it just wrote
    // (`commands.go:1542`) and puts the same list on every sidebar (`commands.go:415`).
    #[test]
    fn the_words_slack_holds_are_the_ones_the_bell_uses() {
        let mut app = crate::fixture::app();
        app.ask("set_keywords", serde_json::json!({"text": "ferry"}));
        let ask = app.outbox.pop().expect("the ask is in the outbox");
        app.sent(11, ask);
        apply_line(
            &mut app,
            &line(
                r#"{"kind":"reply","id":11,"ok":true,"data":{"keywords":[" ferry ","release notes",""]}}"#,
            ),
        );
        assert_eq!(
            app.keywords(),
            vec!["ferry".to_string(), "release notes".to_string()],
            "trimmed, empty ones dropped, in the order Slack gave them"
        );
        assert!(
            app.mentions_me("the ferry is late"),
            "a word Slack holds counts as a mention"
        );
    }

    // The slash table is Slack's, not this client's: the composer asks for it and the answer
    // fills the list `/` reads. Nothing in the client ever wrote that list, so it was always
    // empty in a real session.
    #[test]
    fn a_commands_answer_fills_the_table_slash_reads() {
        let mut app = crate::fixture::app();
        app.ask("commands", serde_json::json!({}));
        let ask = app.outbox.pop().expect("the ask is in the outbox");
        app.sent(12, ask);
        // The fixture is what crosses the pipe: `slashList` strips the leading slash before it
        // answers (`commands.go:949`), so a name arrives as `deploy`. The usage string keeps
        // whatever Slack put in it. Asserting a `/deploy` name here would be the test agreeing
        // with itself rather than with the builder.
        apply_line(
            &mut app,
            &line(
                r#"{"kind":"reply","id":12,"ok":true,"data":{"commands":[{"name":"deploy","usage":"/deploy [env]","desc":"ship it"},{"name":"me","usage":"","desc":"say it as you"}]}}"#,
            ),
        );
        assert_eq!(
            app.commands,
            vec![
                ("deploy".to_string(), "/deploy [env] ship it".to_string()),
                ("me".to_string(), "say it as you".to_string()),
            ],
            "each row is its name and what it does, the way main words it"
        );
    }

    // A send is answered with the message that was posted, and not always echoed as an event:
    // while the socket is live Slack sends it back as `message_new`, and while it is down the
    // answer is the only copy. Both doors are the same one (`push_message`), which replaces a row
    // with the same ts, so the answer arriving twice is still one row.
    #[test]
    fn a_sent_message_arrives_from_the_answer_when_no_event_does() {
        let mut app = crate::fixture::app();
        app.ask(
            "send",
            serde_json::json!({"channel_id":"C2","text":"hello","client_id":"c-1"}),
        );
        let ask = app.outbox.pop().expect("the ask is in the outbox");
        app.sent(21, ask);
        let answer = r#"{"kind":"reply","id":21,"ok":true,"data":{"message":{"ts":"50.0","user_id":"U1","text":"hello","client_id":"c-1"},"client_id":"c-1"}}"#;
        apply_line(&mut app, &line(answer));
        assert!(
            app.messages().iter().any(|m| m.ts == "50.0" && m.text == "hello"),
            "the answer carries the message when the socket does not: {:?}",
            app.messages().iter().map(|m| m.ts.as_str()).collect::<Vec<_>>()
        );
        apply_line(&mut app, &line(answer));
        assert_eq!(
            app.messages().iter().filter(|m| m.ts == "50.0").count(),
            1,
            "and the same answer twice is still one row"
        );
    }

    // The moment an ask went out is set where the ask goes out. Nothing reads it yet: the pass
    // that gives up on an ask nobody answered is audits 31.1 step two, and this is step one -
    // without it that pass would have nothing to compare against.
    #[test]
    fn an_ask_knows_when_it_went_out() {
        let mut app = crate::fixture::app();
        app.ask("sidebar", serde_json::json!({}));
        let ask = app.outbox.pop().expect("the ask is in the outbox");
        assert!(ask.sent.is_none(), "it is not out yet");
        app.sent(31, ask);
        assert!(
            app.pending.get(&31).expect("kept").sent.is_some(),
            "and once it is out it carries the moment"
        );
    }

    // Nothing drained the due queue: `later` pushed, three places cancelled, and no frame ever
    // fired one. So a card's typed query never asked the sidecar and a name lookup never went
    // out. This is the pass that fires them.
    #[test]
    fn a_deferred_ask_fires_when_its_wait_is_over() {
        use crate::app::Due;
        let mut app = crate::fixture::app();
        app.later(
            std::time::Duration::ZERO,
            Due::Names("users", "ali".to_string()),
        );
        app.fire_due();
        assert!(app.due.is_empty(), "a wait that is over is taken");
        assert_eq!(
            app.outbox.last().map(|ask| ask.cmd),
            Some("directory"),
            "and the ask it was holding goes out"
        );
        app.later(
            std::time::Duration::from_secs(30),
            Due::Names("users", "bo".to_string()),
        );
        app.fire_due();
        assert_eq!(app.due.len(), 1, "a wait that is not over stays");
    }

    // An ask whose answer never comes used to stay in pending for the life of the session, and
    // what it was holding stayed held: a channel that never pages again, a card that spins for
    // ever. Ten minutes is past any patience, and the fixture says so rather than sleeping.
    #[test]
    fn an_ask_nobody_answered_is_given_up_on() {
        let mut app = crate::fixture::app();
        app.paging = true;
        app.pending.insert(
            41,
            crate::app::Ask {
                cmd: "history",
                args: serde_json::json!({"channel_id": "C1"}),
                sent: Some(std::time::Instant::now() - std::time::Duration::from_secs(600)),
                ..Default::default()
            },
        );
        app.fire_due();
        assert!(!app.pending.contains_key(&41), "ten minutes is past its patience");
        assert!(!app.paging, "and the channel may ask again");
        assert!(
            app.status.contains("never came"),
            "and it says so: {}",
            app.status
        );
        assert!(
            app.gave_up.iter().any(|(id, _)| *id == 41),
            "kept, so an answer that arrives late is still read"
        );
    }

    // A send given up on is not a send that failed: it may have arrived, and a person told it
    // failed sends it again and the channel gets it twice. The words come back so the person
    // decides, and the sentence says only what is known.
    #[test]
    fn a_given_up_send_says_it_may_have_arrived() {
        let mut app = crate::fixture::app();
        app.pending.insert(
            43,
            crate::app::Ask {
                cmd: "send",
                args: serde_json::json!({"channel_id": "C1", "text": "hello"}),
                sent: Some(std::time::Instant::now() - std::time::Duration::from_secs(600)),
                ..Default::default()
            },
        );
        app.fire_due();
        assert!(
            app.status.contains("may have arrived"),
            "the sentence says what is known, not what was guessed: {}",
            app.status
        );
        assert_eq!(app.draft.text(), "hello", "and the words are back in the box");
    }


    // The other half: a fresh ask is left alone, and an answer for one that was given up on is
    // still read by the command that asked it. A live session drops an unknown id without a word.
    #[test]
    fn a_late_answer_is_still_read_by_the_command_that_asked() {
        let mut app = crate::fixture::app();
        app.pending.insert(
            42,
            crate::app::Ask {
                cmd: "commands",
                args: serde_json::json!({}),
                sent: Some(std::time::Instant::now() - std::time::Duration::from_secs(600)),
                ..Default::default()
            },
        );
        app.fire_due();
        assert!(app.pending.is_empty(), "given up on");
        apply_line(
            &mut app,
            &line(
                r#"{"kind":"reply","id":42,"ok":true,"data":{"commands":[{"name":"deploy","usage":"","desc":"ship it"}]}}"#,
            ),
        );
        assert_eq!(app.commands.len(), 1, "the late answer still fills the table");
        assert!(app.gave_up.is_empty(), "and the kept ask is spent");
    }

    // Marking everything read built one ts from this machine's clock for every row. A clock
    // ahead of Slack's sets a read position in the future, and that channel cannot show unread
    // until Slack's own read event puts it back. The newest message of the channel is the ts to
    // use, and the clock only covers a channel the store holds nothing for.
    #[test]
    fn marking_everything_read_uses_the_newest_message_not_the_clock() {
        let mut app = crate::fixture::app();
        app.push_message(oblak_store::Message::text(
            "C1",
            "1766700000.000100",
            "U1",
            "hi",
        ));
        let row = app.row_of("C1").expect("C1 is in the sidebar");
        app.rows[row].member = true;
        app.rows[row].unread = 3;
        app.run(crate::cards::Do::ReadAll);
        let sent = app
            .outbox
            .iter()
            .find(|ask| ask.cmd == "mark_read")
            .expect("mark_read went out");
        assert_eq!(
            sent.args["ts"], "1766700000.000100",
            "the newest message of the channel, not this machine's clock"
        );
    }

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
            "page": 1,
            "pages": 2
        });
        apply_files(&mut app, &first);
        assert_eq!(app.files.len(), 1, "the row without an id is dropped");
        assert_eq!(app.files[0].name, "one.pdf");
        assert_eq!(app.files_next, "2", "a second page is next, and it is a number");
        assert!(app.files_asked && app.files_open);
        app.files_more = true;
        app.files_loading = true;
        let second = serde_json::json!({
            "files": [{"id": "F2", "name": "two.pdf", "bytes": 0}],
            "page": 2,
            "pages": 2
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
        let page = r#"{"kind":"reply","id":1,"ok":true,"data":{"channel":{"id":"C1"},"messages":[{"ts":"1.0","text":"one"},{"ts":"2.0","text":"two"},{"ts":"3.0","text":"three"},{"ts":"4.0","text":"four"},{"ts":"5.0","text":"five"}]}}"#;
        apply_line(&mut app, &line(page));
        app.msg_cursor = 1;
        app.draft = "half typed".into();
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

    // An older page goes above the list and the message being read keeps the cursor; the
    // same page twice does not double the list; and a page for a channel nobody has open is
    // dropped rather than merged into this one.
    #[test]
    fn an_older_page_lands_above_and_keeps_the_cursor() {
        let mut app = crate::fixture::app();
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
        assert_eq!(app.status, "slack has ended this session. run oblak-sidecar login to sign in");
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

    // The shapes `client.go:384`, `live.go:232` and `wireChannel` really send.
    #[test]
    fn a_person_and_a_dm_arrive_the_way_the_sidecar_sends_them() {
        let mut app = App::new("t");
        app.status = WAITING.into();
        for said in [
            r#"{"kind":"event","seq":1,"event":"session","data":{"team_id":"T1","user_id":"U4","state":"live"}}"#,
            r#"{"kind":"event","seq":2,"event":"user_upsert","data":{"user":{"id":"U1","name":"alice","display_name":"Alice","status_emoji":":palm_tree:"}}}"#,
            r#"{"kind":"event","seq":3,"event":"user_upsert","data":{"user":{"id":"U4","name":"you","status_text":"here"}}}"#,
            r#"{"kind":"reply","id":4,"ok":true,"data":{"channels":[{"id":"D1","name":"Alice","kind":"dm","user_id":"U1"}],"sections":[{"name":"Direct messages","channel_ids":["D1"]}]}}"#,
            r#"{"kind":"event","seq":5,"event":"presence","data":{"user_id":"U1","presence":"active"}}"#,
        ] {
            apply_line(&mut app, &line(said));
        }
        assert_eq!(app.name_of("U1"), "Alice");
        assert_eq!(app.people["U1"].emoji.as_deref(), Some(":palm_tree:"));
        assert_eq!(app.own_status, "here");
        assert_eq!(app.rows[0].presence, Presence::Active, "the dot finds the row it is about");
        assert_eq!(app.status, "", "nothing is being waited for any more");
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

    // A files search from the live sidecar answers `{files, total}` with no `query` and no `page`:
    // the search does not echo the query and the list is the one that carries the page
    // (`commands.go:1387`). The dispatcher used to tell the two apart by `query`, which a search
    // never sends, so the answer was drawn as the channel's files and the search pane stayed empty.
    // The test above feeds the shape with a query in it, which nothing produces.
    #[test]
    fn a_files_search_without_a_query_still_fills_the_pane() {
        let mut app = crate::fixture::app();
        app.search_open = true;
        apply_line(
            &mut app,
            &line(
                r#"{"kind":"reply","id":9,"ok":true,"data":{"total":1,"files":[{"id":"F1","name":"runbook.pdf","bytes":412000}]}}"#,
            ),
        );
        assert_eq!(app.file_hits.len(), 1, "the search pane takes the answer");
        assert_eq!(app.file_hits[0].name, "runbook.pdf");
        assert_eq!(app.search_total, 1);
        assert!(!app.searching, "and the line is done");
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
        app.drafts.insert("C1".to_string(), "half a thought".to_string());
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
        apply_line(&mut app, &page("C1", "pxl"));
        app.msg_cursor = 0;
        apply_line(&mut app, &page("C2", "general"));
        assert_eq!(
            app.msg_cursor, 2,
            "a channel opened for the first time starts at the newest message"
        );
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
        app.name_person("U2", "alice");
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
        app.name_person("U2", "alice");
        app.name_person("U3", "bob");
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
            app.name_person(&format!("U{}", 10 + i), name);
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
        app.send_wait = Some((7, "the words I wrote".to_string()));
        apply_line(
            &mut app,
            &line(r#"{"kind":"reply","id":7,"ok":true,"data":{"ts":"100.0"}}"#),
        );
        assert!(app.send_wait.is_none(), "the waiting send is forgotten");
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
        app.send_wait = Some((7, "the words I wrote".to_string()));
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
        assert_eq!(app.status, "that is longer than slack takes", "and the line says why");
        assert!(app.send_wait.is_none(), "and the send is no longer waiting");
        // A refusal that belongs to something else does not touch the composer.
        let mut app = App::new("x");
        app.send_wait = Some((9, "still in flight".to_string()));
        apply_line(
            &mut app,
            &line(
                r#"{"kind":"reply","id":11,"ok":false,"error":{"code":"channel_not_found","message":"no channel"}}"#,
            ),
        );
        assert_eq!(app.draft, "", "an unrelated refusal leaves the draft alone");
        assert!(
            app.send_wait.is_some(),
            "and the send is still waiting for its own answer"
        );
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
            ..Default::default()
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
            ..Default::default()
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
            ..Default::default()
        });
        app.open_channel = Some(0);
        // The reaction carries who reacted, which the payload has always said and this helper
        // used to drop.
        let rea = |name: &str, count: u32, mine: bool| oblak_store::Reaction {
            name: name.to_string(),
            count,
            mine,
            users: vec!["U1".to_string(), "U2".to_string()],
        };
        apply_line(
            &mut app,
            &line(
                r#"{"kind":"reply","id":1,"ok":true,"data":{"channel":{"id":"C1"},"messages":[{"ts":"5.0","text":"green","reactions":[{"name":"tada","count":2,"users":["U1","U2"]}]}],"reached_start":true}}"#,
            ),
        );
        assert_eq!(app.messages_mut()[0].reactions, vec![rea("tada", 2, false)]);
        apply_line(
            &mut app,
            &line(
                r#"{"kind":"event","seq":2,"event":"reactions_changed","data":{"channel_id":"C1","ts":"5.0","emoji":"tada","action":"added"}}"#,
            ),
        );
        assert_eq!(app.messages_mut()[0].reactions, vec![rea("tada", 3, true)]);
        apply_line(
            &mut app,
            &line(
                r#"{"kind":"event","seq":3,"event":"reactions_changed","data":{"channel_id":"C1","ts":"5.0","emoji":"tada","action":"removed"}}"#,
            ),
        );
        assert_eq!(app.messages_mut()[0].reactions, vec![rea("tada", 2, false)]);
        apply_line(
            &mut app,
            &line(
                r#"{"kind":"event","seq":4,"event":"reactions_changed","data":{"channel_id":"C1","ts":"5.0","emoji":"heart","action":"added"}}"#,
            ),
        );
        assert_eq!(app.messages_mut()[0].reactions.len(), 2);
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
            &line(r#"{"kind":"reply","id":5,"ok":true,"data":{"user":{"id":"U1","display_name":"alice"}}}"#),
        );
        assert!(app.person.is_some(), "the answer fills the card that asked");
        app.person_open = false;
        apply_line(
            &mut app,
            &line(r#"{"kind":"reply","id":6,"ok":true,"data":{"user":{"id":"U2","display_name":"bob"}}}"#),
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
            ..Default::default()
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

    // The one of the nine that can break a screen. Rows are addressed by number, and two other
    // lists hold those numbers: a section's rows and the cursor's flat order. Dropping a row has
    // to renumber both, or the sidebar and the cursor point at whichever channel moved up into
    // the gap. No screen involved: the lists are built by hand and read back.
    #[test]
    fn a_gone_channel_takes_its_index_out_of_every_list() {
        let mut app = App::new("x");
        for id in ["C1", "C2", "C3"] {
            app.rows.push(row(id));
        }
        app.sections.push(Section {
            name: "one".to_string(),
            rows: vec![0],
            collapsed: false,
            ..Default::default()
        });
        app.sections.push(Section {
            name: "two".to_string(),
            rows: vec![1, 2],
            collapsed: false,
            ..Default::default()
        });
        app.rebuild_order();
        app.cursor = 2;
        app.open_channel = Some(2);
        assert_eq!(app.order, vec![0, 1, 2], "the order starts as every row, in section order");

        apply_line(
            &mut app,
            &line(r#"{"kind":"event","seq":1,"event":"channel_gone","data":{"channel_id":"C2"}}"#),
        );

        assert_eq!(app.rows.len(), 2, "the row is gone");
        assert_eq!(app.rows[1].id, "C3", "and the row after it moved up one");
        assert_eq!(app.sections[0].rows, vec![0], "a section below the gap is untouched");
        assert_eq!(app.sections[1].rows, vec![1], "the section above it is renumbered");
        assert_eq!(app.order, vec![0, 1], "the cursor order is rebuilt from the sections");
        assert!(app.cursor < app.order.len(), "the cursor cannot sit past the end");
        assert_eq!(app.open_channel, Some(1), "an open channel below the gap moves up with it");
    }

    #[test]
    fn a_gone_channel_that_was_on_screen_closes_the_pane() {
        let mut app = App::new("x");
        for id in ["C1", "C2"] {
            app.rows.push(row(id));
        }
        app.sections.push(Section {
            name: "one".to_string(),
            rows: vec![0, 1],
            collapsed: false,
            ..Default::default()
        });
        app.rebuild_order();
        app.open_channel = Some(1);
        app.msg_cursor = 4;
        app.thread_open = true;
        app.thread_root = Some("1.0".to_string());

        apply_line(
            &mut app,
            &line(r#"{"kind":"event","seq":1,"event":"channel_gone","data":{"channel_id":"C2"}}"#),
        );

        assert_eq!(app.open_channel, None, "nothing is on screen that no longer exists");
        assert_eq!(app.msg_cursor, 0, "and the cursor does not point into messages that went");
        assert!(!app.thread_open, "a thread of a channel that is gone is not open");
        assert_eq!(app.thread_root, None);
        assert!(app.messages().is_empty(), "the messages go with it");
        assert!(app.status.contains("gone"), "and the line says why the screen emptied");
    }

    fn row(id: &str) -> Row {
        Row {
            id: id.to_string(),
            name: id.to_string(),
            user: String::new(),
            kind: RowKind::Channel,
            unread: 0,
            mention: 0,
            muted: false,
            presence: Presence::Unknown,
            last_read: String::new(),
            latest: String::new(),
            member: true,
            archived: false,
            ..Default::default()
        }
    }


    #[test]
    fn a_read_marker_moves_the_row_and_leaves_the_others_alone() {
        let mut app = App::new("x");
        app.rows.push(row("C1"));
        app.rows.push(row("C2"));
        app.rows[0].unread = 5;
        app.rows[0].mention = 2;
        app.rows[0].last_read = "1.0".to_string();
        app.rows[1].unread = 3;

        apply_line(
            &mut app,
            &line(r#"{"kind":"event","seq":1,"event":"read","data":{"channel_id":"C1","last_read":"9.0","unread":0,"mention":0}}"#),
        );

        assert_eq!(app.rows[0].last_read, "9.0", "the row is read up to Slack's marker");
        assert_eq!(app.rows[0].unread, 0, "and the counts go with it");
        assert_eq!(app.rows[0].mention, 0);
        assert_eq!(app.rows[1].unread, 3, "a row the event is not about is untouched");
        assert_eq!(app.rows[1].last_read, "", "and its marker is still the one it had");
    }

    #[test]
    fn a_login_line_lands_in_the_card_that_asked_for_it_and_nowhere_else() {
        let mut app = App::new("x");
        apply_line(
            &mut app,
            &line(r#"{"kind":"event","seq":1,"event":"login","data":{"text":"open this address"}}"#),
        );
        assert!(app.sign_in.is_none(), "an event does not open a card nobody asked for");

        app.sign_in = Some(crate::app::SignIn {
            open: true,
            said: Vec::new(),
        });
        apply_line(
            &mut app,
            &line(r#"{"kind":"event","seq":2,"event":"login","data":{"text":"open this address"}}"#),
        );
        let card = app.sign_in.as_ref().expect("the card is still open");
        assert_eq!(card.said, vec!["open this address".to_string()], "the card shows the line");
    }

    #[test]
    fn an_error_event_says_so_even_when_no_answer_will() {
        let mut app = App::new("x");
        apply_line(
            &mut app,
            &line(r#"{"kind":"event","seq":1,"event":"error","data":{"code":"bad_json","message":"that line was not json"}}"#),
        );
        assert_eq!(app.status, "that line was not json", "the message is what a person needs");

        apply_line(
            &mut app,
            &line(r#"{"kind":"event","seq":2,"event":"error","data":{"code":"partial"}}"#),
        );
        assert_eq!(
            app.status, "the sidecar reported partial",
            "with no message the code still says something happened"
        );
    }

    #[test]
    fn a_pin_marks_the_open_channels_list_and_not_another_channels() {
        let mut app = App::new("x");
        app.rows.push(row("C1"));
        app.rows.push(row("C2"));
        app.rebuild_order();
        app.open_channel = Some(0);
        app.pins_loaded = true;

        apply_line(
            &mut app,
            &line(r#"{"kind":"event","seq":1,"event":"pinned","data":{"channel_id":"C2","ts":"1.0","on":true}}"#),
        );
        assert!(app.pins_loaded, "a pin in another channel leaves this pane's list alone");

        apply_line(
            &mut app,
            &line(r#"{"kind":"event","seq":2,"event":"pinned","data":{"channel_id":"C1","ts":"1.0","on":true}}"#),
        );
        assert!(!app.pins_loaded, "a pin in the open channel marks its list unloaded");
        assert!(app.status.contains("added"), "and the line says which way it moved");
    }

    #[test]
    fn a_snooze_says_until_when_and_says_off_at_zero() {
        let mut app = App::new("x");
        apply_line(
            &mut app,
            &line(r#"{"kind":"event","seq":1,"event":"snooze","data":{"until":0}}"#),
        );
        assert_eq!(app.status, "do not disturb is off", "zero is off, not 1970");

        apply_line(
            &mut app,
            &line(r#"{"kind":"event","seq":2,"event":"snooze","data":{"until":4102444800}}"#),
        );
        assert!(
            app.status.starts_with("do not disturb until "),
            "a real snooze names the time: {}",
            app.status
        );
    }


    // `markAllRead` clears every row it marked in one event, and the event carries ids, not a
    // marker: the rows it names lose their counts and the rows it does not are untouched.
    #[test]
    fn a_mark_all_answer_clears_the_rows_it_names() {
        let mut app = App::new("x");
        for (id, unread, mention) in [("C1", 3u32, 1u32), ("C2", 2u32, 0u32)] {
            app.rows.push(crate::app::Row {
                id: id.into(),
                name: id.into(),
                user: String::new(),
                kind: crate::app::RowKind::Channel,
                unread,
                mention,
                muted: false,
                presence: crate::app::Presence::Unknown,
                last_read: "1.0".into(),
                latest: "9.0".into(),
                member: true,
                archived: false,
                ..Default::default()
            });
        }
        apply_line(
            &mut app,
            &line(
                r#"{"kind":"event","seq":1,"event":"read_state_changed","data":{"all":true,"channels":["C1"],"skipped":[]}}"#,
            ),
        );
        assert_eq!((app.rows[0].unread, app.rows[0].mention), (0, 0));
        assert_eq!((app.rows[1].unread, app.rows[1].mention), (2, 0));
        assert_eq!(app.rows[0].last_read, "1.0", "no marker was sent, so none is invented");
    }

}
