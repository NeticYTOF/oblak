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
    #[serde(default)]
    unread: u32,
    #[serde(default)]
    mention: u32,
    #[serde(default)]
    muted: bool,
    #[serde(default)]
    presence: String,
}

#[derive(Deserialize)]
struct SidebarSection {
    name: String,
    #[serde(default)]
    channel_ids: Vec<String>,
    #[serde(default)]
    collapsed: bool,
}

#[derive(Deserialize)]
struct SidebarPayload {
    #[serde(default)]
    sections: Vec<SidebarSection>,
    #[serde(default)]
    channels: Vec<SidebarChannel>,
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
    #[serde(default)]
    reply_count: u32,
}

#[derive(Deserialize)]
struct HistoryPayload {
    channel_id: String,
    #[serde(default)]
    messages: Vec<WireMessage>,
}

/// Apply one line. Unknown events are ignored on purpose: a newer sidecar must
/// not break an older UI.
pub fn apply_line(app: &mut App, line: &Line) {
    match line {
        Line::Reply(Reply { ok: true, data: Some(data), .. }) => {
            if let Some(payload) = data.get("sections").and_then(|_| {
                serde_json::from_value::<SidebarPayload>(data.clone()).ok()
            }) {
                apply_sidebar(app, payload);
            } else if let Some(payload) = data
                .get("messages")
                .and_then(|_| serde_json::from_value::<HistoryPayload>(data.clone()).ok())
            {
                apply_history(app, payload);
            }
        }
        Line::Event(Event { event, data, .. }) => match event.as_str() {
            "session" | "hello" => {
                if let Some(team) = data.get("team_name").and_then(|v| v.as_str()) {
                    app.team = team.to_string();
                }
                if let Some(state) = data.get("state").and_then(|v| v.as_str()) {
                    app.state = match state {
                        "live" => oblak_protocol::SessionState::Live,
                        "reconnecting" => oblak_protocol::SessionState::Reconnecting,
                        "expired" => oblak_protocol::SessionState::Expired,
                        "dead" => oblak_protocol::SessionState::Dead,
                        _ => oblak_protocol::SessionState::Connecting,
                    };
                }
            }
            "message_new" => {
                if let Ok(m) = serde_json::from_value::<WireMessage>(data.clone()) {
                    let channel = data
                        .get("channel_id")
                        .and_then(|v| v.as_str())
                        .unwrap_or_default()
                        .to_string();
                    if !m.ts.is_empty() && !channel.is_empty() {
                        app.messages.push(oblak_store::Message {
                            channel_id: channel,
                            ts: m.ts,
                            thread_ts: m.thread_ts,
                            user_id: m.user_id,
                            text: m.text,
                            reply_count: m.reply_count,
                            is_deleted: false,
                            is_system: false,
                            edited_ts: None,
                        });
                        app.msg_cursor = app.messages.len().saturating_sub(1);
                    }
                }
            }
            _ => {}
        },
        _ => {}
    }
}

fn apply_sidebar(app: &mut App, payload: SidebarPayload) {
    let mut rows: Vec<Row> = Vec::with_capacity(payload.channels.len());
    let mut index_of: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    for (i, c) in payload.channels.iter().enumerate() {
        index_of.insert(c.id.clone(), i);
        rows.push(Row {
            id: c.id.clone(),
            name: c.name.clone(),
            kind: match c.kind.as_str() {
                "private" => RowKind::Private,
                "dm" => RowKind::Dm,
                "group_dm" => RowKind::GroupDm,
                _ => RowKind::Channel,
            },
            unread: c.unread,
            mention: c.mention,
            muted: c.muted,
            presence: match c.presence.as_str() {
                "active" => Presence::Active,
                "away" => Presence::Away,
                "dnd" => Presence::Dnd,
                _ => Presence::Unknown,
            },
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
    if !rows.is_empty() {
        app.rows = rows;
    }
    if !sections.is_empty() {
        app.sections = sections;
        app.rebuild_order();
    }
}

fn apply_history(app: &mut App, payload: HistoryPayload) {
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
            is_deleted: false,
            is_system: false,
            edited_ts: None,
        })
        .collect();
    messages.sort_by(|a, b| a.order_key().total_cmp(&b.order_key()));
    if let Some(idx) = app.rows.iter().position(|r| r.id == payload.channel_id) {
        app.open_channel = Some(idx);
    }
    app.messages = messages;
    app.msg_cursor = app.messages.len().saturating_sub(1);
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
        assert_eq!(app.order.len(), 3);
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
}
