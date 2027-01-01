//! What a look looks like, without a terminal: one frame as `x y fg bg glyph`
//! lines, for a program that draws pictures. And what a frame costs.
//!
//! `cargo run --release -p oblak-tui --example look -- koi 140x44 [main|side|thread|themes|jump|help|empty|dms|more|message|emoji|names|slash|signin]`
//! `cargo run --release -p oblak-tui --example look -- pace 200x60`

use oblak_tui::app::{At, Focus, SignIn};
use oblak_tui::cards::Show;
use oblak_tui::{Look, fixture, ui};
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::style::{Color, Modifier};
use std::time::Instant;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (wide, tall) = args[1].split_once('x').expect("a size like 140x44");
    let (wide, tall) = (wide.parse().expect("a width"), tall.parse().expect("a height"));
    let mut terminal = Terminal::new(TestBackend::new(wide, tall)).expect("a test terminal");
    if args[0] == "pace" {
        for look in Look::ALL {
            let mut app = fixture::app();
            app.theme.wear(look);
            let mut took: Vec<f32> = (0..300)
                .map(|_| {
                    app.motion.advance(33.0);
                    let started = Instant::now();
                    terminal.draw(|f| ui::draw(f, &app)).expect("a frame");
                    started.elapsed().as_secs_f32() * 1000.0
                })
                .collect();
            took.sort_by(f32::total_cmp);
            println!("{:<10} median {:.2} ms, p99 {:.2} ms", look.name(), took[150], took[297]);
        }
        return;
    }
    let mut app = fixture::app();
    app.theme.wear(Look::named(&args[0]).expect("a look"));
    let last = app.messages().last().expect("a message");
    let at = At { channel: last.channel_id.clone(), ts: last.ts.clone() };
    // Only the variants this branch can reach: `open_thread`, `open_overlay` and `show(Tab)`
    // are not on it, so the frames that needed them are gone rather than left to fail the
    // build of the example. They come back with the pass that puts those methods on App.
    match args.get(2).map(String::as_str) {
        Some("main") => (app.focus, app.msg_cursor) = (Focus::Main, 6),
        Some("side") => (app.focus, app.cursor) = (Focus::Sidebar, 5),
        Some("more") => app.show_card(Show::Everything),
        Some("message") => app.show_card(Show::Message(at)),
        Some("emoji") => app.show_card(Show::Emoji(at)),
        Some("names") => app.write(|draft| draft.push_str("ask @")),
        Some("slash") => app.write(|draft| draft.push('/')),
        Some("signin") => app.sign_in = Some(SignIn::default()),
        Some("empty") => { app.take_messages(); },
        _ => app.draft = "looks *so* good, merging".into(),
    }
    let mut last = None;
    // it runs for a while first, so everything has had time to arrive
    for _ in 0..200 {
        app.motion.advance(33.0);
        last = Some(terminal.draw(|f| ui::draw(f, &app)).expect("a frame").buffer.clone());
    }
    let buffer = last.expect("a frame");
    let text = |color: Color, or: Color| match if color == Color::Reset { or } else { color } {
        Color::Rgb(r, g, b) => format!("{r:02x}{g:02x}{b:02x}"),
        _ => "808080".to_owned(),
    };
    let paper = app.theme.paper();
    for y in 0..tall {
        for x in 0..wide {
            let cell = &buffer[(x, y)];
            let bold = u8::from(cell.modifier.contains(Modifier::BOLD));
            println!("{x} {y} {} {} {bold} {}", text(cell.fg, paper), text(cell.bg, paper), cell.symbol());
        }
    }
}
