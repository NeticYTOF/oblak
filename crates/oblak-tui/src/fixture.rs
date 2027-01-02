//! Sample data so the frame can be worked on before the sidecar exists.
//! Compiled into the binary only behind `--fixture`; never on a live session.

use crate::app::{App, Person, Presence, Row, RowKind, Section};
use oblak_protocol::SessionState;
use oblak_store::Message;

pub fn app() -> App {
    let mut app = App::new("hackclub");

    let rows = vec![
        row(
            "C1",
            "pxl",
            RowKind::Channel,
            0,
            0,
            false,
            Presence::Unknown,
        ),
        row(
            "C2",
            "general",
            RowKind::Channel,
            3,
            1,
            false,
            Presence::Unknown,
        ),
        row(
            "C3",
            "announcements",
            RowKind::Channel,
            12,
            0,
            false,
            Presence::Unknown,
        ),
        row(
            "C4",
            "leadership",
            RowKind::Private,
            0,
            0,
            false,
            Presence::Unknown,
        ),
        row("D1", "alice", RowKind::Dm, 1, 0, false, Presence::Active),
        row("D2", "bob", RowKind::Dm, 0, 0, false, Presence::Away),
        row(
            "G1",
            "design team",
            RowKind::GroupDm,
            0,
            0,
            false,
            Presence::Unknown,
        ),
    ];

    app.sections = vec![
        Section {
            name: "Priority".into(),
            rows: vec![0, 1, 4],
            collapsed: false,
            ..Default::default()
        },
        Section {
            name: "Channels".into(),
            rows: vec![2, 3],
            collapsed: false,
            ..Default::default()
        },
        Section {
            name: "Direct messages".into(),
            rows: vec![5, 6],
            collapsed: false,
            ..Default::default()
        },
    ];
    // The people a mention is written to. Without them `<@U3>` is drawn as the id it came in
    // as and `@alice` goes out unconverted, which is what six tests in this crate were failing
    // on: the fixture had rows and messages and no people at all.
    app.people = [
        ("U1", "alice"),
        ("U2", "bob"),
        ("U3", "carol"),
        ("U5", "dana"),
        ("U9", "aarav"),
    ]
    .into_iter()
    .map(|(id, name)| {
        (
            id.to_string(),
            Person {
                id: id.into(),
                display_name: name.into(),
                handle: name.into(),
                ..Default::default()
            },
        )
    })
    .collect();
    app.rows = rows;
    app.rebuild_order();
    // The fixture stands for a session in the message list, so the tests that press
    // command letters are pressing them where they work. A test that wants the composer
    // says so.
    app.composer_focus = false;

    app.open_channel = Some(1);
    app.set_messages(vec![
        msg("C2", "1766000000.000100", "alice", "morning all"),
        msg(
            "C2",
            "1766000180.000200",
            "bob",
            "the deploy is green :tada:",
        ),
        msg(
            "C2",
            "1766000240.000300",
            "carol",
            "@aarav can you look at #pxl?",
        ),
        msg("C2", "1766000300.000400", "aarav", "on it"),
    ]);
    app.msg_cursor = app.messages().len() - 1;
    app.state = SessionState::Live;
    app.status = "3 unread · 1 mention".into();
    app
}

fn row(
    id: &str,
    name: &str,
    kind: RowKind,
    unread: u32,
    mention: u32,
    muted: bool,
    presence: Presence,
) -> Row {
    Row {
        last_read: String::new(),
        latest: String::new(),
        id: id.into(),
        name: name.into(),
        user: String::new(),
        kind,
        unread,
        mention,
        muted,
        presence,
        member: true,
        archived: false,
        ..Default::default()
    }
}

fn msg(channel: &str, ts: &str, user: &str, text: &str) -> Message {
    Message::text(channel, ts, user, text)
}
