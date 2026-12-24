//! oblak: Slack in a terminal.
//!
//! This binary owns the terminal, the event loop and the store. It talks to the
//! sidecar over stdin/stdout and never to Slack itself.

mod boot;
mod ipc;

use oblak_protocol::Line;
use oblak_tui::{fixture, handle, ui, Action};
use ratatui::crossterm::event::{self, Event, KeyEventKind};
use std::time::Duration;

fn main() -> std::io::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let use_fixture = args.iter().any(|a| a == "--fixture");
    let sidecar = sidecar_path(&args);

    let mut app = match arg_value(&args, "--fake") {
        Some(path) => app_from_fake(&path)?,
        None => fixture::app(),
    };

    if let Some(spec) = args.iter().position(|a| a == "--dump-frame") {
        let size = args.get(spec + 1).cloned().unwrap_or_else(|| "100x30".into());
        return dump_frame(&size, &app);
    }
    if !use_fixture {
        match ipc::Ipc::spawn(&sidecar) {
            Ok(mut conn) => {
                for cmd in boot::BOOT {
                    let _ = conn.send(cmd, serde_json::json!({}));
                }
                app.status = "waiting for the sidecar".into();
                let _ = &mut conn;
            }
            Err(e) => {
                app.status = format!("no sidecar at {}: {}", sidecar, e);
            }
        }
    } else {
        app.status = "fixture data".into();
    }

    let mut terminal = ratatui::init();
    let result = run(&mut terminal, &mut app);
    ratatui::restore();
    result
}

fn run(
    terminal: &mut ratatui::DefaultTerminal,
    app: &mut oblak_tui::App,
) -> std::io::Result<()> {
    while !app.quit {
        terminal.draw(|f| ui::draw(f, app))?;
        if event::poll(Duration::from_millis(16))? {
            match event::read()? {
                Event::Key(key) if key.kind == KeyEventKind::Press => match handle(app, key) {
                    Action::Quit => break,
                    Action::Send(text) => {
                        app.status = format!("send: {}", text);
                    }
                    Action::OpenChannel(_) | Action::MarkRead(_) | Action::None => {}
                },
                _ => {}
            }
        }
    }
    Ok(())
}

/// Render one frame to stdout with ratatui's test backend, so a layout can be
/// checked without a terminal. This is the proof a change draws correctly.
fn arg_value(args: &[String], flag: &str) -> Option<String> {
    args.iter()
        .position(|a| a == flag)
        .and_then(|i| args.get(i + 1))
        .cloned()
}

/// Build the UI state from a file of protocol lines, exactly as the sidecar
/// would send them. This is how the UI is tested end to end without Slack.
fn app_from_fake(path: &str) -> std::io::Result<oblak_tui::App> {
    let text = std::fs::read_to_string(path)?;
    let mut app = oblak_tui::App::new("oblak");
    for line in text.lines().filter(|l| !l.trim().is_empty()) {
        match ipc::parse_line(line) {
            Ok(parsed) => oblak_tui::apply_line(&mut app, &parsed),
            Err(e) => app.status = format!("bad line in {}: {}", path, e),
        }
    }
    Ok(app)
}

fn dump_frame(size: &str, app: &oblak_tui::App) -> std::io::Result<()> {
    let (w, h) = size
        .split_once('x')
        .and_then(|(w, h)| Some((w.parse::<u16>().ok()?, h.parse::<u16>().ok()?)))
        .unwrap_or((100, 30));
    let backend = ratatui::backend::TestBackend::new(w, h);
    let mut terminal =
        ratatui::Terminal::new(backend).map_err(std::io::Error::other)?;
    terminal
        .draw(|f| ui::draw(f, app))
        .map_err(std::io::Error::other)?;
    let buffer = terminal.backend().buffer();
    for y in 0..h {
        let mut line = String::new();
        for x in 0..w {
            line.push_str(buffer[(x, y)].symbol());
        }
        println!("{}", line.trim_end());
    }
    Ok(())
}

fn sidecar_path(args: &[String]) -> String {
    if let Some(i) = args.iter().position(|a| a == "--sidecar") {
        if let Some(p) = args.get(i + 1) {
            return p.clone();
        }
    }
    if let Ok(p) = std::env::var("OBLAK_SIDECAR") {
        return p;
    }
    if let Ok(exe) = std::env::current_exe() {
        let next_to = exe.with_file_name("oblak-sidecar.exe");
        if next_to.exists() {
            return next_to.to_string_lossy().into_owned();
        }
    }
    "oblak-sidecar.exe".to_string()
}

/// Silence the unused-import warning until the ipc reader is wired into the
/// event loop (Tier 0, step 3).
#[allow(dead_code)]
fn drain(_conn: &mut ipc::Ipc) -> Option<Line> {
    _conn.rx.try_recv().ok()
}
