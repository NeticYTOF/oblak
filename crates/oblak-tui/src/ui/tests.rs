use super::*;
use crate::app::{Focus, Picture};
use crate::cards::Show;
use oblak_store::{FileRef, Message, Reaction, Sending};
use crate::fixture;
use crate::looks::Look;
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

fn plain() -> App {
    let mut app = fixture::app();
    app.theme.scenery = false;
    app
}

#[test]
fn the_frame_has_slacks_parts_in_slacks_places() {
    let mut app = plain();
    // said while we were looking at something else
    app.look(false);
    let said = r#"{"kind":"event","seq":10,"event":"message_new","data":{"channel_id":"C2","ts":"1766000400.0001","user_id":"U2","text":"back"}}"#;
    crate::apply_line(&mut app, &serde_json::from_str(said).unwrap());
    let buf = frame(&app, 140, 48);
    let text = read(&buf);
    for part in [
        "Jump to\u{2026} in hackclub", "Home", "DMs", "Activity", "\u{25be} Starred", "# general", "48 members",
        "Message #general", "3 replies", "avatars.png", "carol is typing\u{2026}", " New ", "send",
    ] {
        assert!(text.contains(part), "no {part:?} in\n{text}");
    }
}

#[test]
fn any_size_of_window_can_be_drawn_in_any_state() {
    for look in [Look::Creme, Look::Porcelain, Look::Mango] {
        for (wide, tall) in [(1, 1), (20, 6), (32, 10), (40, 12), (60, 14), (79, 24), (80, 24), (99, 30), (120, 40), (200, 60)] {
            for focus in [Focus::Sidebar, Focus::Main, Focus::Replies, Focus::Composer] {
                for overlay in [None, Some(OverlayKind::Themes), Some(OverlayKind::Switcher), Some(OverlayKind::Help)] {
                    for thread in [false, true] {
                        let mut app = fixture::app();
                        app.theme.wear(look);
                        app.draft = "a long draft ".repeat(40).as_str().into();
                        if thread {
                            app.open_thread(3);
                        }
                        app.focus = focus;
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
    let app = App::new("x");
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
        app.msg_cursor = 6;
        app.follow.set(true);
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
    app.focus = Focus::Main;
    for at in (0..app.messages.len()).rev() {
        app.msg_cursor = at;
        app.follow.set(true);
        let buf = frame(&app, 120, 24);
        let picked = (0..24).any(|y| buf[(43, y)].symbol() == "\u{258c}" || buf[(42, y)].symbol() == "\u{258c}");
        assert!(picked, "message {at} is not on screen\n{}", read(&buf));
    }
}

#[test]
fn a_thread_stands_beside_a_wide_channel_and_over_a_narrow_one() {
    let area = |wide| Rect::new(0, 0, wide, 40);
    let beside = Plan::of(area(140), false, true);
    assert!(beside.main.width > beside.thread.width && beside.thread.width >= 32);
    let over = Plan::of(area(90), false, true);
    assert_eq!(over.main.width, 0);
    let mut app = plain();
    app.open_thread(3);
    let text = read(&frame(&app, 140, 40));
    assert!(text.contains("3 replies") && text.contains("is it though") && text.contains("Reply\u{2026}"), "{text}");
}

#[test]
fn what_is_clicked_is_what_was_drawn_there() {
    let app = plain();
    let buf = frame(&app, 140, 44);
    let find = |words: &str| {
        (0..44).find_map(|y| {
            let line: Vec<&str> = (0..140).map(|x| buf[(x, y)].symbol()).collect();
            (0..140 - words.len()).find(|x| line[*x..].concat().starts_with(words)).map(|x| (x as u16, y))
        })
    };
    let at = |words: &str| find(words).and_then(|(x, y)| app.hit(x, y));
    assert!(matches!(at("announcements"), Some(Hit::Stop(_))));
    assert_eq!(at("3 replies"), Some(Hit::Thread(3)));
    assert_eq!(at("DMs"), Some(Hit::Tab(Tab::Dms)));
    assert_eq!(at("Message #general"), Some(Hit::Composer));
    assert_eq!(at("Jump to"), Some(Hit::Switcher));
}

#[test]
fn an_overlay_leaves_the_scenery_out_of_its_card() {
    let mut app = fixture::app();
    app.theme.wear(Look::Koi);
    app.open_overlay(OverlayKind::Help);
    let text = read(&frame(&app, 120, 44));
    assert!(text.contains("jump to a channel or person"));
}

/// A message with one of everything in it.
fn full(ts: &str) -> Message {
    let names = ["tada", "heart", "man-shrugging", "flag-gb", "wave::skin-tone-6", "warning", "party-parrot", "+1"];
    let reactions = names.iter().map(|name| Reaction { name: (*name).into(), count: 3, users: vec!["U4".into()] }).collect();
    let picture = FileRef {
        id: "P1".into(), name: "harbour.png".into(), bytes: 900, width: Some(320), height: Some(200),
        mimetype: "image/png".into(), thumb: Some("https://files.slack.com/x".into()),
    };
    Message { reactions, files: vec![picture], pinned: true, ..Message::text("C2", ts, "U1", "a \u{2764}\u{fe0f} b :man-shrugging: c") }
}

#[test]
fn nothing_is_ever_drawn_into_the_second_half_of_an_emoji() {
    for look in Look::ALL {
        let mut app = fixture::app();
        app.theme.wear(look);
        app.messages.push(full("1766000400.0"));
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
    app.messages.push(full("1766000400.0"));
    let last = app.messages.len() - 1;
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
fn a_picture_is_asked_for_when_it_is_seen_and_drawn_when_it_is_there() {
    let mut app = plain();
    app.live = true;
    app.messages.push(full("1766000400.0"));
    frame(&app, 140, 44);
    app.tick();
    app.tick();
    let asked: Vec<_> = app.outbox.iter().filter(|ask| ask.cmd == "thumb").collect();
    assert_eq!(asked.len(), 1);
    let size = |key: &str| asked[0].args[key].as_u64().unwrap() as u16;
    let (width, height) = (size("width"), size("height"));
    app.keep_picture("P1".into(), Picture { width, height, rgb: [9, 200, 30].repeat(usize::from(width) * usize::from(height)) });
    let buf = frame(&app, 140, 44);
    let green = buf.content.iter().filter(|cell| cell.fg == Color::Rgb(9, 200, 30) && cell.symbol() == "\u{2580}").count();
    assert_eq!(green, usize::from(width) * usize::from(height.div_ceil(2)));
}

#[test]
fn every_card_can_be_drawn_in_any_window() {
    for (wide, tall) in [(32, 10), (60, 14), (100, 30), (200, 60)] {
        for which in 0..9 {
            let mut app = plain();
            app.messages.push(full("1766000400.0"));
            let last = app.messages.last().unwrap();
            let at = crate::app::At { channel: last.channel_id.clone(), ts: last.ts.clone() };
            let show = [
                Show::Everything, Show::Channel("C2".into()), Show::Message(at.clone()), Show::Emoji(at.clone()), Show::Who(at),
                Show::Person("U1".into()), Show::Search, Show::Status, Show::Teams,
            ][which].clone();
            app.show_card(show);
            app.move_overlay(isize::MAX);
            frame(&app, wide, tall);
            app.edit_query(|query| query.push_str(&"long \u{1f389} ".repeat(30)));
            frame(&app, wide, tall);
        }
        let mut app = plain();
        app.run(crate::cards::Do::Write(crate::cards::Then::Remind));
        app.choose_prompt();
        frame(&app, wide, tall);
        app.close_overlay();
        for text in ["@", "#", "/", ":ta"] {
            app.draft = crate::draft::Draft::default();
            app.write(|draft| draft.push_str(text));
            assert!(app.complete.is_some(), "{text}");
            frame(&app, wide, tall);
        }
        app.sign_in = Some(SignIn::default());
        frame(&app, wide, tall);
        app.sign_in = Some(SignIn { open: true, said: vec!["words ".repeat(40)] });
        frame(&app, wide, tall);
    }
}

#[test]
fn what_is_being_read_stays_where_it_is_when_more_is_said() {
    let mut app = plain();
    frame(&app, 120, 24);
    app.scroll.up.set(6);
    let line = |buf: &Buffer| (45..110).map(|x| buf[(x, 8)].symbol()).collect::<String>();
    let before = line(&frame(&app, 120, 24));
    app.messages.push(full("1766000400.0"));
    let after = frame(&app, 120, 24);
    assert_eq!(line(&after), before, "{}", read(&after));
    assert!(read(&after).contains("\u{2193} "));
}

#[test]
fn a_message_says_how_far_it_has_got() {
    let mut app = plain();
    let mut one = Message::text("C2", "1766000400.0", "U4", "going out");
    one.sending = Sending::Failed("not connected".into());
    app.messages.push(one);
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
