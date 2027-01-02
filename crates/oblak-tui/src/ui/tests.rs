use super::*;
use crate::app::{Focus, Stop};
use crate::fixture;
use crate::keymap::{Action, click, handle, right_click, wheel};
use crate::looks::Look;
use crate::preview::{Cell, Preview};
use oblak_store::{FileRef, Message, Reaction, Sending};
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::Terminal;
use ratatui::backend::TestBackend;

fn frame(app: &App, wide: u16, tall: u16) -> Buffer {
    let mut terminal = Terminal::new(TestBackend::new(wide, tall)).unwrap();
    terminal.draw(|f| draw(f, app)).unwrap().buffer.clone()
}

fn read(buf: &Buffer) -> String {
    let rows = buf.area.height;
    (0..rows)
        .map(|y| (0..buf.area.width).map(|x| buf[(x, y)].symbol()).collect::<String>())
        .collect::<Vec<_>>()
        .join("\n")
}

/// The fixture with a workspace that is signed in to, and a message that has a thread.
fn lively() -> App {
    let mut app = fixture::app();
    app.team_id = "T1".into();
    app.me = Some("aarav".into());
    app.self_id = "U9".into();
    app.head_members = 48;
    app.messages_mut()[1].reply_count = 3;
    app
}

fn plain() -> App {
    let mut app = lively();
    app.theme.scenery = false;
    app
}

/// Open the thread of the second message, with its root and a reply in it.
fn open_thread(app: &mut App) {
    let root = app.messages()[1].clone();
    app.msg_cursor = 1;
    app.open_root(&root.ts);
    let reply = Message { thread_ts: Some(root.ts.clone()), ..Message::text("C2", "1766000500.0", "U3", "is it though") };
    app.thread_messages = vec![root, reply];
}

fn find(buf: &Buffer, words: &str) -> Option<(u16, u16)> {
    let (wide, tall) = (buf.area.width, buf.area.height);
    (0..tall).find_map(|y| {
        let line: Vec<&str> = (0..wide).map(|x| buf[(x, y)].symbol()).collect();
        (0..line.len()).find(|x| line[*x..].concat().starts_with(words)).map(|x| (x as u16, y))
    })
}

fn press(app: &mut App, code: KeyCode) -> Action {
    handle(app, KeyEvent::new(code, KeyModifiers::NONE))
}

#[test]
fn the_frame_has_slacks_parts_in_slacks_places() {
    let mut app = plain();
    app.typing = vec![("U3".into(), "carol".into())];
    app.rows[1].last_read = "1766000200.0".into();
    let buf = frame(&app, 140, 48);
    let text = read(&buf);
    for part in [
        "Jump to\u{2026} in hackclub", "Home", "DMs", "Activity", "\u{25be} Priority", "# general", "48 members",
        "Message #general", "3 replies", "carol is typing\u{2026}", " New ", "send",
    ] {
        assert!(text.contains(part), "no {part:?} in\n{text}");
    }
}

#[test]
fn any_size_of_window_can_be_drawn_in_any_state() {
    for look in [Look::Creme, Look::Porcelain, Look::Mango] {
        for (wide, tall) in [(1, 1), (20, 6), (32, 10), (40, 12), (60, 14), (79, 24), (80, 24), (99, 30), (120, 40), (200, 60)] {
            for (focus, writing) in [(Focus::Sidebar, false), (Focus::Main, false), (Focus::Thread, false), (Focus::Main, true)] {
                for overlay in [None, Some(OverlayKind::Themes), Some(OverlayKind::Switcher)] {
                    for thread in [false, true] {
                        let mut app = lively();
                        app.theme.wear(look);
                        app.draft = "a long draft ".repeat(40).as_str().into();
                        if thread {
                            open_thread(&mut app);
                        }
                        app.focus = focus;
                        app.composer_focus = writing;
                        if let Some(kind) = overlay {
                            app.open_overlay(kind);
                        }
                        frame(&app, wide, tall);
                    }
                }
            }
        }
    }
}

#[test]
fn an_app_with_nothing_in_it_yet_can_be_drawn() {
    let mut app = App::new("x");
    frame(&app, 100, 30);
    app.team_id = "T1".into();
    assert!(read(&frame(&app, 100, 30)).contains("waiting for channels"));
}

#[test]
fn every_word_that_has_a_ground_of_its_own_reads_on_it() {
    // what stands on the paper is the theme's own test
    let mut wrong = Vec::new();
    for look in Look::ALL {
        let mut app = plain();
        app.theme.wear(look);
        app.focus = Focus::Main;
        app.msg_cursor = 2;
        let buf = frame(&app, 140, 44);
        for y in 0..44 {
            for x in 0..140 {
                let cell = &buf[(x, y)];
                let letter = cell.symbol().chars().next().is_some_and(char::is_alphanumeric);
                if letter && cell.bg != Color::Reset {
                    let ratio = paint::contrast(cell.fg, cell.bg);
                    if ratio < 4.3 {
                        wrong.push(format!("{} {x},{y} {:?} is {ratio:.2}", look.name(), cell.symbol()));
                    }
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn walking_up_brings_every_message_into_sight() {
    let mut app = plain();
    for at in 0..30 {
        let said = format!("number {at} ").repeat(1 + at % 5 * 9);
        app.push_message(Message::text("C2", &format!("17660010{at:02}.0"), if at % 3 == 0 { "U1" } else { "U2" }, &said));
    }
    for at in (0..app.messages().len()).rev() {
        app.msg_cursor = at;
        let buf = frame(&app, 120, 24);
        let picked = (2..22).any(|y| buf[(42, y)].symbol() == "\u{258c}");
        assert!(picked, "message {at} is not on screen\n{}", read(&buf));
    }
}

#[test]
fn a_thread_stands_beside_a_wide_channel_and_over_a_narrow_one() {
    let plan = |wide| Plan::of(Rect::new(0, 0, wide, 40), false, true, None, 45);
    let beside = plan(140);
    assert!(beside.main.width > beside.thread.width && beside.thread.width >= 32);
    assert_eq!(plan(90).main.width, 0);
    let mut app = plain();
    open_thread(&mut app);
    let text = read(&frame(&app, 140, 40));
    assert!(text.contains("3 replies") && text.contains("is it though") && text.contains("Reply\u{2026}"), "{text}");
    // what is being written is in the box it will be sent from, and in no other
    app.draft = "on its way".into();
    assert_eq!(read(&frame(&app, 140, 40)).matches("on its way").count(), 1);
}

#[test]
fn widths_that_were_set_by_hand_are_the_ones_drawn() {
    let area = Rect::new(0, 0, 160, 40);
    let (narrow, wide) = (Plan::of(area, false, true, Some(20), 30), Plan::of(area, false, true, Some(40), 60));
    assert_eq!((narrow.side.width, wide.side.width), (20, 40));
    assert!(narrow.thread.width < wide.thread.width);
}

#[test]
fn what_is_clicked_is_what_was_drawn_there() {
    let mut app = plain();
    let buf = frame(&app, 140, 44);
    let at = |words: &str| find(&buf, words).and_then(|(x, y)| app.hit(x, y));
    assert!(matches!(at("announcements"), Some(Hit::Stop(Stop::Row(2)))));
    assert_eq!(at("3 replies"), Some(Hit::Thread(1)));
    assert_eq!(at("DMs"), Some(Hit::Tab(Tab::Dms)));
    assert_eq!(at("Message #general"), Some(Hit::Composer));
    assert_eq!(at("Jump to"), Some(Hit::Switcher));

    let (x, y) = find(&buf, "announcements").unwrap();
    assert_eq!(click(&mut app, x, y), Action::OpenChannel("C3".into()), "the same as enter on it");
    let mut app = plain();
    frame(&app, 140, 44);
    let (x, y) = find(&buf, "3 replies").unwrap();
    assert!(matches!(click(&mut app, x, y), Action::OpenThread(..)) && app.thread_open);
    frame(&app, 140, 44);
    let (x, y) = find(&buf, "Message #general").unwrap();
    app.close_thread();
    frame(&app, 140, 44);
    click(&mut app, x, y);
    assert!(app.composer_focus && app.focus == Focus::Main);
}

#[test]
fn a_section_is_folded_by_a_click_and_the_lit_row_is_the_one_the_keys_open() {
    let mut app = plain();
    let buf = frame(&app, 140, 44);
    let (x, y) = find(&buf, "Priority").unwrap();
    click(&mut app, x, y);
    let buf = frame(&app, 140, 44);
    assert!(find(&buf, "\u{25b8} Priority").is_some() && !(11..41).any(|x| (0..44).any(|y| buf[(x, y)].symbol() == "p" && buf[(x + 1, y)].symbol() == "x")), "{}", read(&buf));
    for tab in [Tab::Home, Tab::Dms] {
        app.show_tab(tab);
        for cursor in 0..app.order.len() {
            app.cursor = cursor;
            let buf = frame(&app, 140, 44);
            let lit = (0..44).find(|y| buf[(11, *y)].symbol() == "\u{258c}").expect("a lit row");
            let line: String = (11..41).map(|x| buf[(x, lit)].symbol()).collect();
            assert!(line.contains(&app.current_row().unwrap().name), "{line:?}");
        }
    }
}

#[test]
fn every_pane_opens_over_the_frame_and_a_click_behind_it_does_nothing() {
    let all: [fn(&mut App); 20] = [
        |app| app.settings_open = true, |app| app.diag_open = true, |app| app.info_open = true, |app| app.ws_open = true,
        |app| app.help_open = true, |app| app.reactions_open = true, |app| app.drafts_open = true, |app| app.browse_open = true,
        |app| app.files_open = true, |app| app.groups_open = true, |app| app.activity_open = true, |app| app.person_open = true,
        |app| app.switching = true, |app| app.bookmarks_open = true, |app| app.pins_open = true, |app| app.emoji_picking = true,
        |app| app.reacting = true, |app| app.detail_open = true, |app| app.menu = Some(0), |app| app.picking = true,
    ];
    for (which, open) in all.into_iter().enumerate() {
        for (wide, tall) in [(32, 10), (60, 14), (100, 30), (200, 60)] {
            let mut app = plain();
            let before = read(&frame(&app, wide, tall));
            open(&mut app);
            assert_ne!(read(&frame(&app, wide, tall)), before, "pane {which} is not drawn at {wide}x{tall}");
            for x in (0..wide).step_by(7) {
                for y in 0..tall {
                    assert_eq!(click(&mut app, x, y), Action::None);
                }
            }
        }
    }
}

#[test]
fn every_line_that_takes_the_boxs_place_is_drawn() {
    let all: [(&str, fn(&mut App)); 5] = [
        ("topic: hello", |app| { app.path_prompt = true; app.topic_prompt = true; app.path_input = "hello".into() }),
        ("42%", |app| { app.upload_name = Some("a.png".into()); app.upload_percent = 42 }),
        ("needle", |app| { app.searching = true; app.search_query = "needle".into() }),
        ("filter: 1 of 4", |app| { app.filtering = true; app.filter = "deploy".into() }),
        ("needle", |app| { app.search_open = true; app.search_query = "needle".into() }),
    ];
    for (said, open) in all {
        let mut app = plain();
        open(&mut app);
        let text = read(&frame(&app, 120, 40));
        assert!(text.contains(said), "no {said:?} in\n{text}");
    }
}

#[test]
fn a_look_is_tried_on_and_kept_or_put_back() {
    let mut app = plain();
    app.theme.wear(Look::Creme);
    press(&mut app, KeyCode::F(2));
    press(&mut app, KeyCode::Down);
    assert_ne!(app.theme.look(), Look::Creme, "the one under the cursor is worn");
    press(&mut app, KeyCode::Esc);
    assert_eq!(app.theme.look(), Look::Creme);
    press(&mut app, KeyCode::F(2));
    for c in "koi".chars() {
        press(&mut app, KeyCode::Char(c));
    }
    press(&mut app, KeyCode::Enter);
    assert_eq!((app.theme.look(), app.overlay.is_none()), (Look::Koi, true));
    // and by hand: a click on one keeps it
    press(&mut app, KeyCode::F(2));
    let buf = frame(&app, 140, 44);
    let (x, y) = find(&buf, "\u{2727}").or_else(|| find(&buf, Look::Creme.name())).unwrap();
    click(&mut app, x, y);
    assert!(app.overlay.is_none());
}

#[test]
fn the_panes_are_drawn_in_the_look_and_slacks_colours_come_back_after() {
    let mut app = plain();
    app.theme.wear(Look::Creme);
    app.settings_open = true;
    let buf = frame(&app, 120, 40);
    let inks: Vec<Color> = [Token::Text, Token::Muted, Token::Faint, Token::Accent].map(|token| app.theme.color(token)).to_vec();
    let (x, y) = find(&buf, "theme").expect("the row");
    assert!(inks.contains(&buf[(x, y)].fg), "{:?}", buf[(x, y)].fg);
    assert!([palette::DARK.text, palette::LIGHT.text].contains(&palette::current().text));
}

/// A message with one of everything in it.
fn full(ts: &str) -> Message {
    let names = ["tada", "heart", "man-shrugging", "flag-gb", "wave::skin-tone-6", "warning", "party-parrot", "+1"];
    let reactions = names.iter().map(|name| Reaction { name: (*name).into(), count: 3, ..Default::default() }).collect();
    let picture = FileRef {
        id: "P1".into(), name: "harbour.png".into(), size: 900, width: 320, height: 200,
        mimetype: "image/png".into(),
    };
    Message { reactions, files: vec![picture], pinned: true, ..Message::text("C2", ts, "U1", "a \u{2764}\u{fe0f} b :man-shrugging: c") }
}

#[test]
fn nothing_is_ever_drawn_into_the_second_half_of_an_emoji() {
    for look in Look::ALL {
        let mut app = lively();
        app.theme.wear(look);
        app.push_message(full("1766000400.0"));
        for step in 0..12 {
            app.motion.advance(400.0);
            let wide = 100 + step * 3;
            let buf = frame(&app, wide, 40);
            for y in 0..40 {
                for x in 0..wide - 1 {
                    if width(buf[(x, y)].symbol()) > 1 {
                        let after = &buf[(x + 1, y)];
                        assert_eq!(after.symbol(), " ", "{} {x},{y} after {:?}", look.name(), buf[(x, y)].symbol());
                        assert_eq!(after.diff_option, ratatui::buffer::CellDiffOption::Skip);
                        assert_eq!(after.bg, buf[(x, y)].bg);
                    }
                }
            }
        }
    }
}

#[test]
fn every_pill_is_clicked_where_it_was_drawn() {
    let mut app = plain();
    app.push_message(full("1766000400.0"));
    let last = app.messages().len() - 1;
    for wide in [60, 80, 140] {
        let buf = frame(&app, wide, 44);
        let text = read(&buf);
        assert!(text.contains(":party-parrot: 3"), "{text}");
        let mut seen = std::collections::BTreeSet::new();
        for y in 0..44 {
            for x in 0..wide {
                match app.hit(x, y) {
                    Some(Hit::Reaction { message, which, thread: false }) if message == last => {
                        seen.insert(which);
                        assert_ne!(buf[(x, y)].bg, Color::Reset, "a pill has a ground where it is clicked");
                    }
                    Some(Hit::React { message, .. }) if message == last => {
                        seen.insert(99);
                    }
                    _ => {}
                }
            }
        }
        assert_eq!(seen.len(), 9, "{seen:?} at {wide}");
    }
}

#[test]
fn a_picture_is_drawn_when_it_is_there_and_is_a_card_until_then() {
    let mut app = plain();
    app.push_message(full("1766000400.0"));
    assert!(read(&frame(&app, 140, 44)).contains("harbour.png"));
    let green = Cell { top: [9, 200, 30], bottom: [9, 200, 30] };
    let (cols, rows) = (crate::app::PREVIEW_COLS, crate::app::PREVIEW_ROWS);
    app.previews.put("P1", cols, rows, Preview { lines: vec![vec![green; 20]; 8] });
    let buf = frame(&app, 140, 44);
    let green = buf.content.iter().filter(|cell| cell.fg == Color::Rgb(9, 200, 30) && cell.symbol() == "\u{2580}").count();
    assert_eq!(green, 160);
}

#[test]
fn a_reaction_is_taken_off_by_the_click_that_put_it_on() {
    let mut app = plain();
    let mut said = full("1766000400.0");
    said.reactions.truncate(1);
    app.push_message(said);
    app.msg_cursor = app.messages().len() - 1;
    let pill = |app: &App| {
        let buf = frame(app, 140, 44);
        (0..44).flat_map(|y| (0..140).map(move |x| (x, y))).find(|(x, y)| matches!(app.hit(*x, *y), Some(Hit::Reaction { .. }))).unwrap_or_else(|| panic!("{}", read(&buf)))
    };
    let (x, y) = pill(&app);
    assert_eq!(click(&mut app, x, y), Action::React("1766000400.0".into(), "tada".into()));
    app.messages_mut().last_mut().unwrap().reactions[0].mine = true;
    let (x, y) = pill(&app);
    assert_eq!(click(&mut app, x, y), Action::Unreact("1766000400.0".into(), "tada".into()));
    right_click(&mut app, x, y);
    assert_eq!(app.menu, Some(0));
}

#[test]
fn a_long_message_is_cut_until_it_is_opened() {
    let mut app = plain();
    let text = (0..30).map(|at| format!("line {at}\n")).collect::<String>();
    app.push_message(Message::text("C2", "1766000400.0", "U1", &text));
    app.msg_cursor = app.messages().len() - 1;
    let shut = read(&frame(&app, 120, 60));
    assert!(shut.contains("more lines, space opens it") && !shut.contains("line 29"), "{shut}");
    press(&mut app, KeyCode::Char(' '));
    assert!(read(&frame(&app, 120, 60)).contains("line 29"));
}

#[test]
fn the_wheel_moves_what_it_is_over_and_asks_for_more_at_the_top() {
    let mut app = plain();
    for at in 0..40 {
        app.push_message(Message::text("C2", &format!("17660010{at:02}.0"), "U1", &format!("number {at}")));
    }
    app.msg_cursor = app.messages().len() - 1;
    frame(&app, 120, 24);
    wheel(&mut app, 70, 10, true);
    frame(&app, 120, 24);
    assert_eq!(app.scroll.up.get(), 3, "the cursor has not moved, so nothing pulls it back");
    for _ in 0..200 {
        wheel(&mut app, 70, 10, true);
        frame(&app, 120, 24);
    }
    assert_eq!(app.msg_cursor, 0);
    for _ in 0..200 {
        wheel(&mut app, 70, 10, false);
        frame(&app, 120, 24);
    }
    assert_eq!(app.scroll.up.get(), 0);
}

#[test]
fn what_is_being_read_stays_where_it_is_when_more_is_said() {
    let mut app = plain();
    frame(&app, 120, 24);
    app.scroll.up.set(6);
    let line = |buf: &Buffer| (45..110).map(|x| buf[(x, 8)].symbol()).collect::<String>();
    let before = line(&frame(&app, 120, 24));
    app.push_message(full("1766000400.0"));
    let after = frame(&app, 120, 24);
    assert_eq!(line(&after), before, "{}", read(&after));
    assert!(read(&after).contains("\u{2193} "));
}

#[test]
fn a_message_says_how_far_it_has_got() {
    let mut app = plain();
    let mut one = Message::text("C2", "1766000400.0", "U3", "going out");
    one.sending = Sending::Failed("not connected".into());
    app.push_message(one);
    let text = read(&frame(&app, 140, 44));
    assert!(text.contains("not sent, not connected"), "{text}");
}

#[test]
fn perf_frame_time() {
    // docs/memory.md rule 7: key to paint, p99 under 16 ms at 200x60. five frames are drawn
    // first because the first one builds whatever is built once, then a hundred are timed and
    // the 99th of them is the number.
    let app = plain();
    let mut terminal = Terminal::new(TestBackend::new(200, 60)).unwrap();
    for _ in 0..5 {
        terminal.draw(|f| draw(f, &app)).unwrap();
    }
    let mut took: Vec<u128> = (0..100)
        .map(|_| {
            let started = std::time::Instant::now();
            terminal.draw(|f| draw(f, &app)).unwrap();
            started.elapsed().as_micros()
        })
        .collect();
    took.sort_unstable();
    // 99 of the hundred came in at or under this one
    let p99 = took[98];
    assert!(p99 < 16_000, "p99 was {p99} microseconds, over the 16 ms budget at 200x60");
}
