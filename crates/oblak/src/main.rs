//! oblak: Slack in a terminal.
//!
//! This binary owns the terminal, the event loop and the store. It talks to the
//! sidecar over stdin/stdout and never to Slack itself.

mod boot;
mod ipc;
mod open;
mod sidecar;

use oblak_tui::{backdrop, fixture, handle, palette, ui, Action};
use ratatui::crossterm::event::{self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use std::time::Duration;

fn main() -> std::io::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let use_fixture = args.iter().any(|a| a == "--fixture");
    let sidecar = sidecar_path(&args);

    // How many colours the terminal can draw, decided once before anything is painted: a
    // 256-colour terminal gets the nearest colour it has instead of escape codes it will print as
    // text (review-log 381).
    oblak_tui::palette::set_depth(oblak_tui::palette::depth_from_env());

    let mut app = match arg_value(&args, "--fake") {
        Some(path) => app_from_fake(&path)?,
        None => fixture::app(),
    };

    // The settings that outlive the process. `--fake` and the tests have no file: a frame
    // dump must never rewrite the settings of the person who ran it.
    if arg_value(&args, "--fake").is_none() {
        let path = ui_state_path();
        app.ui = oblak_store::UiState::load(&path);
        // The stored window is the one the store runs at, not only the next window opened: 10.15's
        // `history per channel` row has to be true at start-up as well as after a change
        // (review-log 591).
        app.store.set_cap(app.history_window());
        if let Some(e) = app.ui.load_error.clone() {
            app.status = format!("settings could not be read: {}", e);
        }
        app.ui_path = Some(path);
        // The theme is read before the first frame, so a person who chose the light one
        // never sees a dark flash at start-up. A look chosen in settings comes back the same way.
        let kept = app.ui.get_or("theme", "slack dark").to_string();
        app.wear(&kept);
    }

    // A look from `looks.rs`, worn for this run. `--theme koi` takes the colours from the
    // recipe and draws its pond behind the messages. Without it the client wears what the
    // settings kept, and a `--fake` dump and a test, which have no settings, look as they did.
    if let Some(name) = arg_value(&args, "--theme") {
        match oblak_tui::Look::named(&name) {
            Some(look) => app.wear(look.name()),
            None => {
                let known = oblak_tui::Look::ALL.map(oblak_tui::Look::name).join(", ");
                app.status = format!("there is no theme called {name}; there are {known}");
            }
        }
    }
    // Motion stays off until the loop turns it on: a dumped frame and a test see the end of
    // every animation, which is what makes the same picture twice (motion.rs says so too).
    let dumped = args.iter().any(|a| a == "--cells" || a == "--dump-frame");
    if !dumped {
        app.may_move = true;
        app.motion.set(app.theme.motion);
        // a dump keeps the fine scenery wherever it is taken: it is not this terminal that shows it.
        app.theme.coarse = !backdrop::fine_here();
    }
    // `fill` is the one switch between painting a look's paper and asking the terminal for it: the
    // loop asks only while it is off, and the frame paints only while it is on. a dump and a
    // `--size` run have no terminal to ask. one short of 24-bit colour is painted too, because the
    // paper it was asked for would not match the nearest colour the panes are drawn in
    // (review-log 688).
    app.theme.fill |= dumped
        || args.iter().any(|a| a == "--size")
        || backdrop::deaf_here()
        || palette::depth() != palette::Depth::True;
    // The same number is the same picture: a frame taken twice shows the same pond.
    app.place_scene(0);

    // A frame of the 7.4 toast: nothing a key does raises one, because a toast is what the loop
    // says after a copy or a save, so a dump asks for it by name.
    if let Some(text) = arg_value(&args, "--toast") {
        app.raise_toast(text);
    }

    // A real session asks a fixed set of questions the moment it is live - connect, then the
    // sidebar, then which workspaces exist - and the first frame is drawn from those answers. A
    // `--fake` dump applied the fixture's session event and stopped there, so the workspace list
    // stayed empty and the picker could be neither opened nor photographed (review-log 389). These
    // are the same asks, answered out of the same `--answers` file.
    let answers = match arg_value(&args, "--answers") {
        Some(path) => answers_from_file(&path)?,
        None => Vec::new(),
    };
    if arg_value(&args, "--fake").is_some() && !answers.is_empty() {
        let mut done = Connected::default();
        // Two passes: `connect` first, then the asks that need a live session.
        for _ in 0..3 {
            let asks = connect_requests(&app, &mut done);
            if asks.is_empty() {
                break;
            }
            for (command, _) in asks {
                let answered = answer_command(&mut app, command, &answers);
                if answered > 0 {
                    eprintln!("boot: {} answered with {} line(s)", command, answered);
                }
            }
        }
    }

    // `--keys` runs keystrokes through the same `handle` the live loop uses, so a
    // frame can be dumped from any state the keyboard reaches, and any action a key
    // returns is printed above the frame.
    if let Some(i) = args.iter().position(|a| a == "--keys") {
        if let Some(spec) = args.get(i + 1) {
            // `--answers` lets a frame harness reply to the action a key produced. Without it a
            // key can only change what the app already holds, which is why the thread pane, the
            // person card, activity and the channel info rows had no photograph: their ask goes
            // out to a sidecar that a `--fake` dump does not have (review-log 354).
            for tok in spec.split(',').filter(|t| !t.is_empty()) {
                match key_event(tok) {
                    Some(k) => {
                        let action = handle(&mut app, k);
                        if !matches!(action, Action::None) {
                            eprintln!("action: {:?}", action);
                            let answered = answer_action(&mut app, &action, &answers);
                            if answered > 0 {
                                eprintln!(
                                    "answered: {} with {} line(s)",
                                    action_name(&action),
                                    answered
                                );
                            }
                        }
                    }
                    None => eprintln!("no such key: {}", tok),
                }
            }
        }
    }

    // One command against a real sidecar, printed as it came back. A live session is the
    // only place some questions can be answered - the names `prefs` returns, which search
    // modifier means "mentions of me" - and without this the client has no way to ask them.
    if let Some(spec) = args.iter().position(|a| a == "--ask") {
        let Some(cmd) = args.get(spec + 1).cloned() else {
            eprintln!("--ask needs a command name, for example: --ask prefs --args {{\"team_id\":\"T1\"}}");
            return Ok(());
        };
        let payload = arg_value(&args, "--args")
            .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok())
            .unwrap_or_else(|| serde_json::json!({}));
        return ask_once(&cmd, payload, &sidecar_path(&args));
    }
    // The frame loop timed from inside, which is the only way to check 9.1's "key to paint
    // <= 16 ms": a stopwatch around the process measures process start, not a paint.
    if let Some(spec) = args.iter().position(|a| a == "--frame-time") {
        let frames = args
            .get(spec + 1)
            .and_then(|n| n.parse::<usize>().ok())
            .unwrap_or(1000);
        let size = args
            .get(spec + 2)
            .cloned()
            .unwrap_or_else(|| "200x60".into());
        let (samples, w, h) = frame_samples(frames, &size, &app);
        let at = |p: f64| samples[((samples.len() as f64 - 1.0) * p).round() as usize];
        println!(
            "frames={} size={}x{} p50={:.3}ms p99={:.3}ms max={:.3}ms",
            frames,
            w,
            h,
            at(0.50),
            at(0.99),
            samples[samples.len() - 1]
        );
        return Ok(());
    }
    // `--cells PATH` writes the frame as styled runs for a screenshot: a terminal cannot be
    // photographed and a text dump has no colours, and the colours are the theme (review-log 682).
    let mut cells: Option<(String, String)> = None;
    if let Some(spec) = args.iter().position(|a| a == "--cells") {
        let path = args
            .get(spec + 1)
            .cloned()
            .unwrap_or_else(|| "oblak-cells.tsv".into());
        let size = arg_value(&args, "--size").unwrap_or_else(|| "150x40".into());
        cells = Some((size, path));
    }
    let mut dump_size: Option<String> = None;
    if let Some(spec) = args.iter().position(|a| a == "--dump-frame") {
        let size = args
            .get(spec + 1)
            .cloned()
            .unwrap_or_else(|| "100x30".into());
        // A dump taken before the loop can never show what a key did, so with a script the frame is
        // taken when the script runs out rather than here (review-log 664).
        if !args.iter().any(|a| a == "--script") {
            return dump_frame(&size, &app);
        }
        dump_size = Some(size);
    }
    // The connection has to outlive this block: it used to be dropped here, so the
    // four boot commands were written into a pipe nobody read and the UI never saw a
    // single reply from the sidecar.
    // The loop owns the process, which is what makes a respawn possible at all: a borrow
    // cannot be replaced, an owned `Option` can.
    let mut side = sidecar::Sidecar::new(sidecar.clone());
    if !use_fixture {
        match side.start() {
            Ok(()) => {
                // `hello` and `session` take no arguments. Everything else needs a team id,
                // which the session line brings; `sidebar` is asked for as soon as that
                // arrives, in the loop below.
                app.status = "waiting for the sidecar".into();
            }
            Err(e) => {
                app.status = format!("no sidecar at {}: {}", sidecar, e);
            }
        }
    } else {
        app.status = "fixture data".into();
    }

    // 9.3's harness: `--script` feeds keys into the live loop and `--key-time` prints what they cost.
    // Both are harness flags and neither changes a frame.
    let script_keys: Vec<String> = match args.iter().position(|a| a == "--script") {
        Some(i) => args
            .get(i + 1)
            .map(|spec| {
                spec.split(',')
                    .filter(|t| !t.is_empty())
                    .map(|t| t.to_string())
                    .collect()
            })
            .unwrap_or_default(),
        None => Vec::new(),
    };
    let key_time = args.iter().any(|a| a == "--key-time");
    // One line per key, with the key's name, when `--key-times` is also given.
    let key_times = args.iter().any(|a| a == "--key-times");
    // Hold a canned answer until the frame after the key has been drawn, so a scripted switch paints
    // first and the store read lands behind it - the order a real session sees behind a slow sidecar.
    // The flag is the whole of the timing: nothing in this binary sleeps (review-log 663).
    let answer_after = args.iter().any(|a| a == "--answer-after");
    // 9.3: a reading has to name the size it was taken at, and the live loop draws to whatever console
    // it is in. `--size WxH` hands it a fixed-size test backend instead - the same loop, the same keys
    // and the same clock, with the frame going nowhere, which is what a measurement wants
    // (review-log 661).
    if let Some(spec) = args
        .iter()
        .position(|a| a == "--size")
        .map(|i| args.get(i + 1).cloned().unwrap_or_else(|| "200x60".into()))
    {
        let (w, h) = parse_size(&spec);
        let mut terminal = ratatui::Terminal::new(ratatui::backend::TestBackend::new(w, h))
            .map_err(std::io::Error::other)?;
        let out = run(
            &mut terminal,
            &mut app,
            side,
            script_keys,
            key_time,
            key_times,
            answer_after,
            dump_size.is_some() || cells.is_some(),
            answers,
        );
        if let Some((size, path)) = cells.as_ref() {
            dump_cells(size, path, &app)?;
        }
        return out;
    }
    let mut terminal = ratatui::init();
    // ratatui's own hook gives the screen back and knows nothing of the background, so this goes in
    // front of it. a release build aborts on a panic, so nothing after `run` could do it instead.
    let restore = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        backdrop::change(String::new());
        restore(info);
    }));
    // A paste is bracketed from here on. The terminal then wraps pasted text in markers, crossterm
    // reports it as one `Event::Paste`, and `keymap::paste` puts it where the keys would have put it
    // - which is what stops a pasted three-line block from typing its own newlines and sending the
    // first line (review-log 424, 425, 426). Restored on the way out with the rest of the terminal.
    let _ = ratatui::crossterm::execute!(
        std::io::stdout(),
        ratatui::crossterm::event::EnableBracketedPaste
    );
    // here and not in `run`, which a `--size` harness runs too. a dump can come this way as well,
    // with `--script`, and it has no frames to wait for.
    if !dumped {
        fine_clock();
    }
    let result = run(
        &mut terminal,
        &mut app,
        side,
        script_keys,
        key_time,
        key_times,
        answer_after,
        dump_size.is_some() || cells.is_some(),
        answers.clone(),
    );
    if let Some(size) = dump_size.as_deref() {
        dump_frame(size, &app)?;
    }
    if let Some((size, path)) = cells.as_ref() {
        dump_cells(size, path, &app)?;
    }
    let _ = ratatui::crossterm::execute!(
        std::io::stdout(),
        ratatui::crossterm::event::DisableBracketedPaste
    );
    // every way out of `run` comes past here, an error included. if nothing was asked for, this
    // says nothing.
    backdrop::change(String::new());
    ratatui::restore();
    result
}

/// while something moves on its own there is a frame this often. a key does not wait for it
const FRAME: Duration = Duration::from_micros(16_667);
/// a terminal that cannot take that many is given fewer, but never fewer than this
const SLOWEST: Duration = Duration::from_millis(50);
/// what the scenery is given in a terminal that is a page in an app. what a key does is still
/// drawn at once
const PAGE: Duration = Duration::from_millis(66);
/// with nothing moving there is nothing to draw until something happens
const STILL: Duration = Duration::from_secs(60);
/// the longest the loop waits whatever the frame clock says. only a key wakes the poll: the
/// sidecar's lines, the draft clock and a respawn are looked at when the loop turns, so a wait of
/// `STILL` would leave a reply unread for a minute
const LISTEN: Duration = Duration::from_millis(80);

/// windows wakes a program up 64 times a second unless it is asked for better, which is too
/// coarse to wait for a frame with
#[cfg(windows)]
fn fine_clock() {
    #[link(name = "winmm")]
    extern "system" {
        fn timeBeginPeriod(ms: u32) -> u32;
    }
    // SAFETY: it takes a number, and what it sets ends with the process
    unsafe {
        timeBeginPeriod(1);
    }
}

#[cfg(not(windows))]
fn fine_clock() {}

/// how long from one frame to the next, when one takes this long to make and to hand over: a
/// third of the time is left for everything else
fn pace(cost: Duration) -> Duration {
    (cost * 3 / 2).clamp(FRAME, SLOWEST)
}

/// when the next frame is due. counted from when the last one was due and not from when it came,
/// or every wait that is a little long would make all of the rest late
fn next_due(
    due: std::time::Instant,
    started: std::time::Instant,
    every: Duration,
) -> std::time::Instant {
    (due + every).max(started + every / 2).min(started + every)
}

fn run<B>(
    terminal: &mut ratatui::Terminal<B>,
    app: &mut oblak_tui::App,
    mut side: sidecar::Sidecar,
    script_keys: Vec<String>,
    key_time: bool,
    key_times: bool,
    answer_after: bool,
    stop_when_script_ends: bool,
    answers: Vec<(String, oblak_protocol::Line)>,
) -> std::io::Result<()>
where
    B: ratatui::backend::Backend,
    // A backend's own error is not `io::Error` - the test backend's is `Infallible` - so the loop
    // turns whichever one it gets into an `io::Error` and keeps one error type for its caller
    // (review-log 661).
    B::Error: std::error::Error + Send + Sync + 'static,
{
    let mut done = Connected::default();
    let mut last_typing: Option<std::time::Instant> = None;
    // The moment of the last keystroke that asked to be shown as typing: the gap to the next one is
    // what makes a new burst a new start (review-log 585).
    let mut last_key: Option<std::time::Instant> = None;
    let mut dirty_since: Option<std::time::Instant> = None;
    // 9.3: key to paint, measured in the loop that has to meet it. `--script` feeds keys into this
    // loop one per iteration - not `--keys`, which runs before the loop starts and so cannot time a
    // paint - and `--key-time` stamps the clock when a key is taken and again when the frame that
    // answers it has been drawn and flushed. A harness that has to change the frame it measures is
    // measuring the wrong thing (review-log 659).
    let mut script: Vec<String> = script_keys;
    let mut key_at: Option<std::time::Instant> = None;
    let mut pending_answer: Option<Action> = None;
    let mut key_samples: Vec<f32> = Vec::new();
    // Which key each sample belongs to, so a scripted run can say what one key cost instead of
    // leaving it to be inferred from a median over several (review-log 669).
    let mut key_names: Vec<String> = Vec::new();
    let mut pending_name: Option<String> = None;
    let mut cost = Duration::ZERO;
    let mut frame_due = std::time::Instant::now();
    let page = backdrop::page_here();
    while !app.quit {
        // Replies first, so the frame that follows shows what just arrived.
        let mut sidecar_dead = false;
        if let Some(c) = side.ipc() {
            loop {
                match c.next() {
                    ipc::Drain::Line(line) => oblak_tui::apply_line(app, &line),
                    ipc::Drain::Empty => break,
                    // The reader thread ends when the sidecar's stdout closes, which is
                    // what a sidecar that died looks like from here.
                    ipc::Drain::Closed => {
                        sidecar_dead = true;
                        break;
                    }
                }
            }
            // A saved file is handed to the desktop's own opener, which is what a
            // terminal client can do: it cannot draw the picture itself.
            if let Some(path) = app.last_saved.take() {
                app.raise_toast(format!("saved to {}", path));
                let _ = open::with_desktop(&path);
            }
            // Connect once a stored workspace is known, then ask for the sidebar once
            // the session says it is live - asking earlier answers no_such_workspace,
            // because nothing is connected yet.
            for (cmd, args) in connect_requests(app, &mut done) {
                let _ = c.send(cmd, args);
            }
        }
        // 477: the channel that was open last time comes back on the first connect. It is done
        // here rather than in the boot list because the rows have to exist before a row can be
        // opened, and this is the first point where they do.
        if app.open_channel.is_none() {
            if let Some(id) = app.last_channel() {
                if let Some(at) = app.rows.iter().position(|r| r.id == id) {
                    app.open(at);
                    // the page this asks for no longer moves the keys, and after a workspace switch
                    // they can still be in the message list (review-log 700).
                    app.composer_focus = true;
                    done.reopen = true;
                }
            }
        }
        // A write into a closed pipe is an error the 57 call sites throw away. The failure is
        // taken here, once a frame, so the person hears about it from one place instead of
        // every caller growing a branch - and a closed pipe with a live process is exactly the
        // case the process check cannot see. Taking it rather than comparing a count is what
        // makes a respawn safe: a fresh connection starts at zero, and a comparison with the
        // old count would stay quiet through its first failure.
        if let Some(c) = side.ipc() {
            if let Some(cmd) = c.take_failure() {
                app.status = format!("could not send `{}`: the sidecar's pipe is closed", cmd);
            }
            // A dropped line is not always an event: it can be the reply the loop is waiting
            // for, and then a pane never fills and paging never asks again. Saying so and
            // clearing the in-flight state is the difference between a hiccup and a wedged
            // channel - the same lesson as a respawn, from the other end of the pipe.
            let dropped = c.take_dropped();
            if dropped > 0 {
                app.status = dropped_status(dropped);
                app.history_asked = false;
                app.upload_name = None;
                app.upload_percent = 0;
                // the lost line can be a join's answer. its words are still in the composer, and with
                // nothing waiting the next enter asks again (review-log 716).
                app.joining.clear();
            }
            // A line the reader could not read costs that line and says so. It is not a
            // disconnect: the frame boundary is the newline, so the stream after it is sound.
            let skipped = c.take_skipped();
            if skipped > 0 {
                app.status = skipped_status(skipped);
            }
        }
        if sidecar_dead {
            // Say it, then start the wait: every send from here would fail silently, and a
            // status line that says when the next try is coming is the truth the person can
            // act on. The messages are still in memory, so a respawn costs one connect and the
            // boot commands, not a reload.
            app.state = oblak_protocol::SessionState::Dead;
            app.status = side.died();
            // 479: ids restart with the new process, so nothing from the old one may keep waiting.
            app.connection_lost();
        }
        // The wait, and the spawn when it is over. A fresh process knows nothing about the team,
        // the sidebar or the channel that was open, so every boot question is asked again.
        if let Some(said) = side.tick() {
            // A fresh process knows nothing about the team, the sidebar or the channel that
            // was open, so every boot question is asked again - with the channel reopened.
            done = Connected {
                reopen: true,
                ..Connected::default()
            };
            app.state = oblak_protocol::SessionState::Connecting;
            app.status = said;
        }
        // A sidecar that has gone live is one that started, so the count of failed spawns
        // starts again from zero.
        if app.state == oblak_protocol::SessionState::Live {
            side.live();
        }
        // A preview is asked for when the message being read has an image and there is no
        // picture on disk yet, then decoded once. Nothing here runs for a message nobody is
        // looking at: a preview is memory, and memory is spent on what is on screen.
        preview_step(app, side.ipc());
        // Older messages are asked for when the cursor is on the first one: the person has
        // read to the top, which is the only moment a page is worth a request.
        history_step(app, side.ipc());
        // The composer's text is written back as a cloud draft two seconds after the
        // last keystroke, not per key: drafts.create is a Slack call and a keystroke is
        // not worth one. An emptied composer deletes the draft instead.
        // The timer has to survive the frame: this used to shadow `dirty_since`, so every frame
        // started the two seconds again and a dirty draft was never written (review-log 559).
        let (next_dirty, due) =
            draft_clock(app.draft_dirty, dirty_since, std::time::Instant::now());
        dirty_since = next_dirty;
        if due {
            if let Some((channel_id, text)) = app.draft_to_save() {
                if let Some(c) = side.ipc() {
                    let _ = c.send(
                        "save_draft",
                        serde_json::json!({
                            "team_id": app.team_id,
                            "channel_id": channel_id,
                            "text": text,
                        }),
                    );
                }
            } else if let Some(draft_id) = app.draft_to_delete() {
                if let Some(c) = side.ipc() {
                    let _ = c.send(
                        "delete_draft",
                        serde_json::json!({
                            "team_id": app.team_id,
                            "draft_id": draft_id,
                        }),
                    );
                }
            }
            app.draft_dirty = false;
        }
        // A mention somewhere else rings the terminal's bell once: a status line alone is
        // easy to miss, and the bell is the only sound a terminal client has.
        if app.mention_notice.take().is_some() {
            use std::io::Write;
            let mut out = std::io::stdout();
            let _ = out.write_all(b"\x07");
            let _ = out.flush();
        }
        // Whatever the last copy or permalink put in hand goes to the clipboard here, so
        // the keys stay non-blocking.
        if let Some(text) = app.pending_copy.take() {
            match copy(&text) {
                Ok(()) => app.raise_toast(format!("copied {}", text)),
                Err(e) => app.status = format!("no clipboard: {}", e),
            }
        }
        // A reply that changed read state makes the sidebar stale; one ask brings it
        // back in line with Slack.
        // The picker asks for the workspace's own emoji the first time it opens, and the table is
        // kept for the session (ui-spec 10.6).
        if app.emoji_wanted {
            app.emoji_wanted = false;
            app.emoji_asked = true;
            if let Some(c) = side.ipc() {
                let _ = c.send("emoji", serde_json::json!({ "team_id": app.team_id }));
            }
        }
        if app.sidebar_wanted {
            app.sidebar_wanted = false;
            if let Some(c) = side.ipc() {
                let _ = c.send("sidebar", serde_json::json!({ "team_id": app.team_id }));
            }
        }
        // slack has said which channel a dm is, so its page is asked for (review-log 699).
        if let Some(id) = app.open_wanted.take() {
            ask_open(app, side.ipc(), id);
        }
        // words whose channel he has just been let into (review-log 716).
        for j in std::mem::take(&mut app.join_sends) {
            send_joined(app, side.ipc(), j);
        }
        // Cloud drafts are asked for once per open: one request, and the reply fills
        // the composer if Slack has something half-written for that channel.
        if app.drafts_wanted {
            app.drafts_wanted = false;
            if let Some(c) = side.ipc() {
                let _ = c.send("drafts", serde_json::json!({ "team_id": app.team_id }));
            }
        }
        // A page whose authors nobody has named asks for their names once. The
        // sidecar caches what it has resolved, and refuses a call with more than fifty ids
        // whole, which a page and a thread together can be, so they go fifty at a time.
        if app.names_wanted {
            let ids = app.unnamed();
            app.names_wanted = false;
            if let Some(c) = side.ipc() {
                for some in ids.chunks(50) {
                    let _ = c.send(
                        "people",
                        serde_json::json!({
                            "team_id": app.team_id,
                            "user_ids": some,
                        }),
                    );
                }
            }
        }
        // A typing notice nobody refreshed is stale: six seconds of silence means
        // they stopped typing or sent, and the hint goes back to the key help.
        if app
            .typing_at
            .map_or(false, |at| at.elapsed() >= Duration::from_secs(6))
        {
            app.typing.clear();
            app.thread_typing.clear();
            app.typing_at = None;
        }
        // the same for the status line: a sentence nobody replaced used to stay for hours
        // (review-log 713).
        app.tend_status(std::time::Instant::now());
        // the look's paper, asked for when it changes and only then. the two slack palettes ask for
        // nothing, which gives back what a look before them asked for: `app.theme` is the default
        // look under them, and its paper is not theirs (review-log 688).
        backdrop::change(if app.theme.fill || !palette::wearing_look() {
            String::new()
        } else {
            backdrop::wear(&app.theme)
        });
        let started = std::time::Instant::now();
        terminal
            .draw(|f| ui::draw(f, app))
            .map_err(std::io::Error::other)?;
        // Key to paint is the promise this client is measured by, so it is measured: the draw and its
        // flush, not the loop around it (review-log 451).
        app.frame_ms = started.elapsed().as_secs_f32() * 1000.0;
        // one slow frame is an accident and a row of them is a slow terminal
        cost = (cost * 7 + started.elapsed()) / 8;
        // The frame that answers a key has just been drawn and flushed: that is the interval 9.1
        // budgets, and it is taken here rather than around the draw alone (9.3).
        if let Some(at) = key_at.take() {
            key_samples.push(at.elapsed().as_secs_f32() * 1000.0);
            key_names.push(pending_name.take().unwrap_or_default());
        }
        // The held answer lands here, after the paint the key caused, so the frame that follows is
        // the first one that can show its data (review-log 663).
        if let Some(action) = pending_answer.take() {
            answer_action(app, &action, &answers);
        }
        // The terminal's title, written only when it changes: a title written every frame is a
        // write per frame, and a title nobody reads is not worth one (review-log 450).
        let title = app.title();
        if title != app.title_sent {
            print!("\u{1b}]2;{}\u{7}", title);
            let _ = std::io::Write::flush(&mut std::io::stdout());
            app.title_sent = title;
        }
        // A scripted key is handled here, in the live loop, and the iteration ends without polling:
        // the next turn of the loop draws, which is exactly the frame a real key would cause.
        // A script that has run out ends the run when a frame was asked for: the alternative is a
        // loop that polls for keys nobody will press and a dump that never happens (review-log 664).
        if script.is_empty() && stop_when_script_ends {
            break;
        }
        if !script.is_empty() {
            let tok = script.remove(0);
            match key_event(&tok) {
                Some(k) => {
                    key_at = Some(std::time::Instant::now());
                    pending_name = Some(tok.clone());
                    let action = handle(app, k);
                    if matches!(action, Action::Quit) {
                        break;
                    }
                    // A scripted key is answered from the same canned replies a `--keys` run gets, so
                    // a scripted channel open actually completes inside the loop and the clock covers
                    // the store read it causes rather than only the keypress (review-log 662).
                    if !matches!(action, Action::None) {
                        if answer_after {
                            pending_answer = Some(action);
                        } else {
                            answer_action(app, &action, &answers);
                        }
                    }
                }
                None => eprintln!("no such key: {}", tok),
            }
            continue;
        }
        if key_time && script.is_empty() {
            if let Some(line) = key_summary(&key_samples) {
                println!("{}", line);
            }
            if key_times {
                for (name, ms) in key_names.iter().zip(key_samples.iter()) {
                    println!("key {} {:.3}ms", name, ms);
                }
            }
            return Ok(());
        }
        // the same question `ui::draw` asks before it paints a scene: the two slack palettes have
        // none, whatever the look under them says
        let scenery = app.theme.scenery && palette::wearing_look() && app.motion.on();
        let every = if app.motion.wait() < FRAME {
            pace(cost).max(if page { FRAME * 2 } else { FRAME })
        } else if scenery {
            pace(cost).max(if page { PAGE } else { FRAME })
        } else {
            STILL
        };
        frame_due = next_due(frame_due, started, every);
        let wait = frame_due
            .saturating_duration_since(std::time::Instant::now())
            .min(LISTEN);
        if event::poll(wait)? {
            match event::read()? {
                // A paste arrives as text, and used to be dropped: the loop answered key presses
                // only (review-log 424, 425). It goes to whichever line has the keys and sends
                // nothing.
                Event::Paste(text) => oblak_tui::keymap::paste(app, &text),
                Event::Key(key) if key.kind == KeyEventKind::Press => match handle(app, key) {
                    Action::Quit => break,
                    Action::Send(text) => {
                        // The words go to the open channel; with none open there is
                        // nowhere to send and the status line says so rather than
                        // silently dropping what was typed.
                        // With a thread open, the words go into it: that is what the
                        // composer is pointing at while the pane is on screen.
                        match send_args(&app, &text) {
                            Ok(args) => {
                                let place = app.words_key();
                                send_words(app, side.ipc(), "send", args, text, place);
                            }
                            Err(why) => app.send_failed(&text, &why),
                        }
                    }
                    Action::SendToThread(text, channel, root) => {
                        // The thread is named by the action rather than by the pane, which is
                        // what makes `Alt+Enter` work with the pane closed (review-log 398).
                        let args = reply_args(&app, &text, &channel, &root);
                        let place = Some(app.reply_key(&channel, &root));
                        send_words(app, side.ipc(), "send", args, text, place);
                    }
                    Action::OpenChannel(id) => ask_open(app, side.ipc(), id),
                    Action::Search(query) => match side.ipc() {
                        Some(c) => {
                            let kind = app.search_kind.clone();
                            let _ = c.send(
                                "search",
                                serde_json::json!({
                                    "team_id": app.team_id,
                                    "query": query,
                                    "kind": kind,
                                    "page": 1,
                                }),
                            );
                        }
                        None => app.status = "no sidecar".into(),
                    },
                    Action::SaveFile(file_id, name) => {
                        match side.ipc() {
                            Some(c) => {
                                // Where the settings say: Downloads\oblak unless the person
                                // chose somewhere else. The sidecar answers the path it wrote,
                                // and the loop hands that to the opener. The name came from the
                                // other side of the wire, so it is reduced to one plain
                                // component before it is joined onto the directory.
                                let name = open::safe_name(&name);
                                let mut dir = std::path::PathBuf::from(app.save_dir());
                                let _ = std::fs::create_dir_all(&dir);
                                dir.push(if name.is_empty() {
                                    file_id.clone()
                                } else {
                                    name.clone()
                                });
                                let _ = c.send(
                                    "save_file",
                                    serde_json::json!({
                                        "team_id": app.team_id,
                                        "file_id": file_id,
                                        "path": dir.to_string_lossy(),
                                    }),
                                );
                            }
                            None => app.status = "no sidecar".into(),
                        }
                    }
                    Action::Upload(path) => {
                        match (upload_args(&app, &path), side.ipc()) {
                            (Ok(args), Some(c)) => {
                                app.upload_name = Some(path.clone());
                                app.upload_percent = 0;
                                let _ = c.send("upload", args);
                            }
                            (Err(why), _) => app.status = why.into(),
                            (_, None) => app.status = "no sidecar".into(),
                        }
                    }
                    Action::OpenThread(channel_id, root_ts) => match side.ipc() {
                        Some(c) => {
                            // Which root the next page is for: a page naming another is one nobody
                            // is waiting for (review-log 677).
                            app.thread_asked = Some(root_ts.clone());
                            let sent = c.send(
                                "thread",
                                serde_json::json!({
                                    "team_id": app.team_id,
                                    "channel_id": channel_id,
                                    "root_ts": root_ts,
                                }),
                            );
                            app.thread_request = sent.ok().map(|id| (id, channel_id, root_ts));
                        }
                        None => app.status = "no sidecar".into(),
                    },
                    Action::ThreadOlder(channel_id, root_ts, cursor) => {
                        ask_thread_older(app, side.ipc(), &channel_id, &root_ts, &cursor)
                    }
                    Action::Join(channel_id) => ask_join(app, side.ipc(), &channel_id),
                    Action::Logout(team) => match side.ipc() {
                        Some(c) => {
                            let _ = c.send("logout", serde_json::json!({ "team_id": team }));
                        }
                        None => app.status = "no sidecar".into(),
                    },
                    Action::SearchPage(page) => match side.ipc() {
                        Some(c) => {
                            let _ = c.send(
                                "search",
                                serde_json::json!({
                                    "team_id": app.team_id,
                                    "query": app.search_query,
                                    "kind": app.search_kind,
                                    "page": page,
                                }),
                            );
                        }
                        None => app.status = "no sidecar".into(),
                    },
                    Action::Typing => {
                        // 10.13: a start goes out on the first keystroke after a second of no
                        // input, and never more than one every four seconds after that - Slack
                        // rate-limits it. The gap is measured between the keystrokes that asked to
                        // be shown as typing, which is what the rule is about (review-log 585).
                        let now = std::time::Instant::now();
                        let gap = last_key.map(|t| now.duration_since(t));
                        last_key = Some(now);
                        let due = typing_due(last_typing, gap, now);
                        if due && !app.draft.is_empty() {
                            if let (Ok(mut args), Some(c)) = (destination(&app), side.ipc()) {
                                args["start"] = serde_json::json!(true);
                                let _ = c.send("typing", args);
                                last_typing = Some(now);
                            }
                        }
                    }
                    Action::ConnectAll => match side.ipc() {
                        Some(c) => {
                            let _ = c.send("connect_all", serde_json::json!({}));
                            // The picker draws each workspace's state, so it is asked again
                            // once the connections have been made.
                            let _ =
                                c.send("workspaces", serde_json::json!({ "team_id": app.team_id }));
                            app.status = "connecting every workspace".into();
                        }
                        None => app.status = "no sidecar".into(),
                    },
                    Action::Directory => match side.ipc() {
                        Some(c) => {
                            let _ = c.send(
                                "directory",
                                serde_json::json!({ "team_id": app.team_id, "limit": 200 }),
                            );
                            // The groups come with the people, because both feed the one
                            // `@` list and a mention of a group is a different thing from a
                            // mention of a person.
                            let _ =
                                c.send("usergroups", serde_json::json!({ "team_id": app.team_id }));
                        }
                        None => app.status = "no sidecar".into(),
                    },
                    Action::Reactions(ts) => {
                        let open = app
                            .open_channel
                            .and_then(|i| app.rows.get(i).map(|r| r.id.clone()));
                        match (open, side.ipc()) {
                            (Some(channel_id), Some(c)) => {
                                let _ = c.send(
                                    "reactions",
                                    serde_json::json!({
                                        "team_id": app.team_id,
                                        "channel_id": channel_id,
                                        "ts": ts,
                                    }),
                                );
                            }
                            (None, _) => app.status = "open a channel first".into(),
                            (_, None) => app.status = "no sidecar".into(),
                        }
                    }
                    Action::Copy(text) => match copy(&text) {
                        Ok(()) => app.raise_toast("copied"),
                        Err(e) => app.status = format!("no clipboard: {}", e),
                    },
                    Action::Permalink(ts) => {
                        let open = app
                            .open_channel
                            .and_then(|i| app.rows.get(i).map(|r| r.id.clone()));
                        match (open, side.ipc()) {
                            (Some(channel_id), Some(c)) => {
                                let _ = c.send(
                                    "permalink",
                                    serde_json::json!({
                                        "team_id": app.team_id,
                                        "channel_id": channel_id,
                                        "ts": ts,
                                    }),
                                );
                            }
                            (None, _) => app.status = "open a channel first".into(),
                            (_, None) => app.status = "no sidecar".into(),
                        }
                    }
                    Action::Drafts => match side.ipc() {
                        Some(c) => {
                            let _ = c.send("drafts", serde_json::json!({ "team_id": app.team_id }));
                        }
                        None => app.status = "no sidecar".into(),
                    },
                    Action::Browse(cursor) => match side.ipc() {
                        Some(c) => {
                            let mut args = serde_json::json!({
                                "team_id": app.team_id,
                                "limit": 200,
                            });
                            if !cursor.is_empty() {
                                args["cursor"] = serde_json::Value::String(cursor);
                            }
                            let _ = c.send("channels", args);
                        }
                        None => app.status = "no sidecar".into(),
                    },
                    // 10.21: the open channel's files, twenty to a page, with the cursor the last
                    // answer carried when there is one (review-log 641).
                    Action::Files(cursor) => match side.ipc() {
                        Some(c) => {
                            let channel_id = app
                                .open_channel
                                .and_then(|i| app.rows.get(i))
                                .map(|r| r.id.clone())
                                .unwrap_or_default();
                            let mut args = serde_json::json!({
                                "team_id": app.team_id,
                                "channel_id": channel_id,
                                "limit": 20,
                            });
                            if !cursor.is_empty() {
                                args["cursor"] = serde_json::Value::String(cursor);
                            }
                            let _ = c.send("files", args);
                        }
                        None => app.status = "no sidecar".into(),
                    },
                    Action::JoinChannel(channel_id) => match side.ipc() {
                        Some(c) => {
                            let _ = c.send(
                                "join",
                                serde_json::json!({
                                    "team_id": app.team_id,
                                    "channel_id": channel_id,
                                }),
                            );
                            // The sidebar does not hold a channel the user just joined.
                            app.sidebar_wanted = true;
                        }
                        None => app.status = "no sidecar".into(),
                    },
                    Action::MarkAllRead => match side.ipc() {
                        Some(c) => {
                            let _ = c.send(
                                "mark_all_read",
                                serde_json::json!({ "team_id": app.team_id }),
                            );
                        }
                        None => app.status = "no sidecar".into(),
                    },
                    Action::Activity => match side.ipc() {
                        Some(c) => {
                            let _ =
                                c.send("activity", serde_json::json!({ "team_id": app.team_id }));
                        }
                        None => app.status = "no sidecar".into(),
                    },
                    Action::Person(user_id) => match side.ipc() {
                        Some(c) => {
                            let _ = c.send(
                                "person",
                                serde_json::json!({
                                    "team_id": app.team_id,
                                    "user_id": user_id,
                                }),
                            );
                        }
                        None => app.status = "no sidecar".into(),
                    },
                    Action::Groups => {
                        // The pane opens on the key; this asks the session for the list if nobody has
                        // yet. A second open uses the answer already held, which is the same reply
                        // that feeds `@` completion (review-log 651).
                        if !app.groups_asked {
                            app.groups_asked = true;
                            if let Some(c) = side.ipc() {
                                let _ = c.send(
                                    "usergroups",
                                    serde_json::json!({ "team_id": app.team_id }),
                                );
                            }
                        }
                    }
                    Action::OpenLink(link) => {
                        // The desktop's own opener, the same way a saved file is handed
                        // over: a terminal cannot draw a web page. A message can hold any
                        // link it likes, so the scheme is checked before Windows sees it.
                        if !open::link_allowed(&link) {
                            app.status = "not a link this will open".into();
                        } else {
                            match open::with_desktop(&link) {
                                Ok(()) => app.status = format!("opened {}", link),
                                Err(e) => app.status = format!("could not open that: {}", e),
                            }
                        }
                    }
                    Action::Bookmarks => {
                        let open = app
                            .open_channel
                            .and_then(|i| app.rows.get(i).map(|r| r.id.clone()));
                        match (open, side.ipc()) {
                            (Some(channel_id), Some(c)) => {
                                let _ = c.send(
                                    "bookmarks",
                                    serde_json::json!({
                                        "team_id": app.team_id,
                                        "channel_id": channel_id,
                                    }),
                                );
                            }
                            (None, _) => app.status = "open a channel first".into(),
                            (_, None) => app.status = "no sidecar".into(),
                        }
                    }
                    Action::Pins => {
                        let open = app
                            .open_channel
                            .and_then(|i| app.rows.get(i).map(|r| r.id.clone()));
                        match (open, side.ipc()) {
                            (Some(channel_id), Some(c)) => {
                                let _ = c.send(
                                    "pins",
                                    serde_json::json!({
                                        "team_id": app.team_id,
                                        "channel_id": channel_id,
                                    }),
                                );
                            }
                            (None, _) => app.status = "open a channel first".into(),
                            (_, None) => app.status = "no sidecar".into(),
                        }
                    }
                    Action::Edit(channel, ts, text) => {
                        // the message's own channel, here and in the three below: the open one is
                        // not it when the message is in the thread pane (review-log 698).
                        let home = Some(channel).filter(|c| !c.is_empty());
                        match home {
                            Some(channel_id) => {
                                let args = serde_json::json!({
                                    "team_id": app.team_id,
                                    "channel_id": channel_id,
                                    "ts": ts,
                                    "text": text,
                                });
                                let place = Some(app.edit_key(&channel_id, &ts));
                                send_words(app, side.ipc(), "edit", args, text, place);
                            }
                            None => app.send_failed(&text, "open a channel first"),
                        }
                    }
                    Action::Delete(channel, ts) => {
                        let home = Some(channel).filter(|c| !c.is_empty());
                        match (home, side.ipc()) {
                            (Some(channel_id), Some(c)) => {
                                let _ = c.send(
                                    "delete",
                                    serde_json::json!({
                                        "team_id": app.team_id,
                                        "channel_id": channel_id,
                                        "ts": ts,
                                    }),
                                );
                            }
                            (None, _) => app.status = "open a channel first".into(),
                            (_, None) => app.status = "no sidecar".into(),
                        }
                    }
                    Action::Unreact(channel, ts, emoji) => {
                        let home = Some(channel).filter(|c| !c.is_empty());
                        match (home, side.ipc()) {
                            (Some(channel_id), Some(c)) => {
                                let _ = c.send(
                                    "unreact",
                                    serde_json::json!({
                                        "team_id": app.team_id,
                                        "channel_id": channel_id,
                                        "ts": ts,
                                        "emoji": emoji,
                                    }),
                                );
                            }
                            (None, _) => app.status = "open a channel first".into(),
                            (_, None) => app.status = "no sidecar".into(),
                        }
                    }
                    Action::React(channel, ts, emoji) => {
                        let home = Some(channel).filter(|c| !c.is_empty());
                        match (home, side.ipc()) {
                            (Some(channel_id), Some(c)) => {
                                let _ = c.send(
                                    "react",
                                    serde_json::json!({
                                        "team_id": app.team_id,
                                        "channel_id": channel_id,
                                        "ts": ts,
                                        "emoji": emoji,
                                    }),
                                );
                            }
                            (None, _) => app.status = "open a channel first".into(),
                            (_, None) => app.status = "no sidecar".into(),
                        }
                    }
                    Action::SetPresence(state) => match side.ipc() {
                        Some(c) => {
                            let _ = c.send(
                                "set_presence",
                                serde_json::json!({
                                    "team_id": app.team_id,
                                    "state": state,
                                }),
                            );
                        }
                        None => app.status = "no sidecar".into(),
                    },
                    Action::Dnd(on) => match side.ipc() {
                        Some(c) => {
                            // An hour, because it is the length Slack offers first and
                            // the one a person means by "not now".
                            let _ = if on {
                                c.send(
                                    "snooze",
                                    serde_json::json!({
                                        "team_id": app.team_id,
                                        "minutes": 60,
                                    }),
                                )
                            } else {
                                c.send("unsnooze", serde_json::json!({ "team_id": app.team_id }))
                            };
                        }
                        None => app.status = "no sidecar".into(),
                    },
                    Action::SetPref { name, on } => match side.ipc() {
                        Some(c) => {
                            let _ = c.send(
                                "set_pref",
                                serde_json::json!({
                                    "team_id": app.team_id,
                                    "name": name,
                                    "value": on,
                                }),
                            );
                            app.status = format!("{} {}", name, if on { "on" } else { "off" });
                        }
                        None => app.status = "no sidecar".into(),
                    },
                    Action::CancelUpload(upload_id) => match side.ipc() {
                        Some(c) => {
                            // The sidecar stops the transfer as well as dropping the ticket, so a
                            // big file stops going out now (review-log 377).
                            let _ = c.send(
                                "upload_cancel",
                                serde_json::json!({
                                    "team_id": app.team_id,
                                    "upload_id": upload_id,
                                }),
                            );
                        }
                        None => app.status = "no sidecar".into(),
                    },
                    Action::Workspaces => ask_stored(app, side.ipc(), &mut done),
                    Action::SwitchWorkspace(team_id) => {
                        // The whole client moves: forget the old workspace's state first, so
                        // a frame drawn before the new sidebar arrives cannot show one
                        // workspace's channels under another's name.
                        app.leave_workspace();
                        app.team_id = team_id.clone();
                        app.state = oblak_protocol::SessionState::Connecting;
                        app.ui.set("workspace", &team_id);
                        app.save_ui();
                        match side.ipc() {
                            Some(c) => {
                                let _ = c
                                    .send("connect", serde_json::json!({ "team_id": app.team_id }));
                                let _ = c
                                    .send("sidebar", serde_json::json!({ "team_id": app.team_id }));
                            }
                            None => app.status = "no sidecar".into(),
                        }
                    }
                    Action::ChannelInfo => match side.ipc() {
                        Some(c) => {
                            let open = app
                                .open_channel
                                .and_then(|i| app.rows.get(i).map(|r| r.id.clone()));
                            match open {
                                Some(channel_id) => {
                                    let _ = c.send(
                                        "channel_info",
                                        serde_json::json!({
                                            "team_id": app.team_id,
                                            "channel_id": channel_id,
                                        }),
                                    );
                                }
                                None => app.status = "no channel open".into(),
                            }
                        }
                        None => app.status = "no sidecar".into(),
                    },
                    // 10.1's `r`: ask the sidecar to connect again. It re-runs the same `connect`
                    // the boot does, which is what starts a fresh socket (review-log 611).
                    Action::Retry => ask_retry(app, side.ipc(), &mut done),
                    Action::Diagnostics => match side.ipc() {
                        Some(c) => {
                            let _ = c
                                .send("diagnostics", serde_json::json!({ "team_id": app.team_id }));
                        }
                        None => app.status = "no sidecar".into(),
                    },
                    Action::Settings => match side.ipc() {
                        Some(c) => {
                            let _ = c.send("dnd", serde_json::json!({ "team_id": app.team_id }));
                            // The notification switches are the workspace's own: they come back
                            // from `prefs` and nowhere else (review-log 374).
                            let _ = c.send("prefs", serde_json::json!({ "team_id": app.team_id }));
                            if !app.self_id.is_empty() {
                                let _ = c.send(
                                    "presence",
                                    serde_json::json!({
                                        "team_id": app.team_id,
                                        "users": [app.self_id],
                                    }),
                                );
                            }
                        }
                        None => app.status = "no sidecar".into(),
                    },
                    Action::Invite(user_id) => match invite_commands(&app, &user_id) {
                        Ok(cmds) => match side.ipc() {
                            Some(c) => {
                                for (cmd, args) in cmds {
                                    let _ = c.send(cmd, args);
                                }
                                app.status = "invited".into();
                            }
                            None => app.status = "no sidecar".into(),
                        },
                        Err(why) => app.status = why.into(),
                    },
                    Action::Kick(user_id) => match kick_commands(&app, &user_id) {
                        Ok(cmds) => match side.ipc() {
                            Some(c) => {
                                for (cmd, args) in cmds {
                                    let _ = c.send(cmd, args);
                                }
                                app.status = "removed from the channel".into();
                            }
                            None => app.status = "no sidecar".into(),
                        },
                        Err(why) => app.status = why.into(),
                    },
                    Action::Members => match side.ipc() {
                        Some(c) => {
                            let open = app
                                .open_channel
                                .and_then(|i| app.rows.get(i).map(|r| r.id.clone()));
                            match open {
                                Some(channel_id) => {
                                    let _ = c.send(
                                        "members",
                                        serde_json::json!({
                                            "team_id": app.team_id,
                                            "channel_id": channel_id,
                                            "limit": 200,
                                        }),
                                    );
                                }
                                None => app.status = "no channel open".into(),
                            }
                        }
                        None => app.status = "no sidecar".into(),
                    },
                    Action::MoreMembers => match side.ipc() {
                        Some(c) => {
                            let open = app
                                .open_channel
                                .and_then(|i| app.rows.get(i).map(|r| r.id.clone()));
                            match (open, app.members_next.clone()) {
                                (Some(channel_id), Some(cursor)) => {
                                    // The flag is what tells the reply to add to the list rather
                                    // than replace it: the first page and a page asked for with a
                                    // cursor are the same command.
                                    app.members_paging = true;
                                    let _ = c.send(
                                        "members",
                                        serde_json::json!({
                                            "team_id": app.team_id,
                                            "channel_id": channel_id,
                                            "cursor": cursor,
                                            "limit": 200,
                                        }),
                                    );
                                }
                                _ => app.status = "no more members".into(),
                            }
                        }
                        None => app.status = "no sidecar".into(),
                    },
                    Action::CreateChannel(name) => match side.ipc() {
                        Some(c) => {
                            for (cmd, args) in create_channel_commands(&app, &name) {
                                let _ = c.send(cmd, args);
                            }
                            app.status = format!("made #{}", name);
                        }
                        None => app.status = "no sidecar".into(),
                    },
                    Action::Archive(channel_id) => match side.ipc() {
                        Some(c) => {
                            for (cmd, args) in archive_commands(&app, &channel_id) {
                                let _ = c.send(cmd, args);
                            }
                            app.status = "archived".into();
                        }
                        None => app.status = "no sidecar".into(),
                    },
                    Action::Leave(channel_id) => match side.ipc() {
                        Some(c) => {
                            for (cmd, args) in leave_commands(&app, &channel_id) {
                                let _ = c.send(cmd, args);
                            }
                            app.status = "left the channel".into();
                        }
                        None => app.status = "no sidecar".into(),
                    },
                    Action::Rename(name) => match rename_commands(&app, &name) {
                        Ok(cmds) => match side.ipc() {
                            Some(c) => {
                                for (cmd, args) in cmds {
                                    let _ = c.send(cmd, args);
                                }
                                app.status = "renamed".into();
                            }
                            None => app.status = "no sidecar".into(),
                        },
                        Err(why) => app.status = why.into(),
                    },
                    Action::SetTopic(topic) => match topic_commands(&app, &topic) {
                        Ok(cmds) => match side.ipc() {
                            Some(c) => {
                                for (cmd, args) in cmds {
                                    let _ = c.send(cmd, args);
                                }
                                app.status = "topic set".into();
                            }
                            None => app.status = "no sidecar".into(),
                        },
                        Err(why) => app.status = why.into(),
                    },
                    Action::ExpandUnread(channel_id) => {
                        // The read cursor is what "unread" means, so the page starts just after
                        // it. A channel with no cursor yet asks from its oldest message.
                        let after = app
                            .rows
                            .iter()
                            .find(|r| r.id == channel_id)
                            .map(|r| r.last_read.clone())
                            .unwrap_or_default();
                        match side.ipc() {
                            Some(c) => {
                                let mut args = serde_json::json!({
                                    "team_id": app.team_id,
                                    "channel_id": channel_id,
                                    "limit": app.history_page(),
                                });
                                if !after.is_empty() {
                                    args["after"] = serde_json::Value::String(after);
                                }
                                let _ = c.send("history", args);
                                app.activity_asked = true;
                            }
                            None => app.status = "no sidecar".into(),
                        }
                    }
                    Action::SetStatus(text) => match side.ipc() {
                        Some(c) => {
                            let _ = c.send(
                                "set_status",
                                serde_json::json!({
                                    "team_id": app.team_id,
                                    "text": text,
                                    "emoji": "",
                                    "expires_at": 0,
                                }),
                            );
                            app.status = if text.is_empty() {
                                "status cleared".into()
                            } else {
                                "status set".into()
                            };
                        }
                        None => app.status = "no sidecar".into(),
                    },
                    Action::FollowThread(channel, root_ts, on) => {
                        let home = Some(channel).filter(|c| !c.is_empty());
                        match (home, side.ipc()) {
                            (Some(channel_id), Some(c)) => {
                                let _ = c.send(
                                    "follow_thread",
                                    serde_json::json!({
                                        "team_id": app.team_id,
                                        "channel_id": channel_id,
                                        "root_ts": root_ts,
                                        "on": on,
                                    }),
                                );
                                app.status = if on {
                                    "following".into()
                                } else {
                                    "not following".into()
                                };
                            }
                            (None, _) => app.status = "open a channel first".into(),
                            (_, None) => app.status = "no sidecar".into(),
                        }
                    }
                    Action::OpenDm(user_id) => ask_dm(app, side.ipc(), user_id),
                    Action::Pin(ts, on) => {
                        // The spec calls this a toggle with a toast: pin when the client does
                        // not hold the message as pinned, unpin when it does. Slack's own answer
                        // is what settles it if the client was wrong, and a refusal now reaches
                        // the status line instead of vanishing.
                        let open = app
                            .open_channel
                            .and_then(|i| app.rows.get(i).map(|r| r.id.clone()));
                        match (open, side.ipc()) {
                            (Some(channel_id), Some(c)) => {
                                let _ = c.send(
                                    if on { "pin" } else { "unpin" },
                                    serde_json::json!({
                                        "team_id": app.team_id,
                                        "channel_id": channel_id,
                                        "ts": ts,
                                    }),
                                );
                                app.status = if on {
                                    "pinned".into()
                                } else {
                                    "unpinned".into()
                                };
                            }
                            (None, _) => app.status = "open a channel first".into(),
                            (_, None) => app.status = "no sidecar".into(),
                        }
                    }
                    Action::MarkRead(channel_id) => match mark_read_args(app, &channel_id) {
                        Ok(args) => match side.ipc() {
                            Some(c) => {
                                let _ = c.send("mark_read", args);
                            }
                            None => app.status = "no sidecar".into(),
                        },
                        Err(why) => app.status = why.into(),
                    },
                    Action::None => {}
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

/// The variant name of an action, which is what `--answers` keys its replies by: `OpenThread`,
/// `Person`, `Activity`. A frame harness answers the action and not the command, because the
/// command a key sends is the live loop's business and this file must not grow a second copy of
/// that mapping (review-log 354).
fn action_name(action: &Action) -> String {
    let text = format!("{:?}", action);
    text.split(['(', ' ']).next().unwrap_or("").to_string()
}

/// Apply every reply that names this action, and answer how many landed. The action is what the
/// file keys on, so a key that produces an action nobody wrote a reply for changes nothing and
/// says nothing.
fn answer_action(
    app: &mut oblak_tui::App,
    action: &Action,
    answers: &[(String, oblak_protocol::Line)],
) -> usize {
    let name = action_name(action);
    // A reply can name the channel it is for - `OpenChannel:C1` - so two channels can hold
    // different pages in one file. Without it every open got the same page, and a switch back to a
    // held channel could not be told apart from a first open (review-log 668).
    let keyed = match action {
        Action::OpenChannel(id) => Some(format!("{}:{}", name, id)),
        _ => None,
    };
    // A line that names the channel is the one meant: when the file has one for this channel, the
    // plain `OpenChannel` line is not applied as well, or a two-channel file would answer both
    // channels with the same page (review-log 668).
    let named = keyed
        .as_deref()
        .is_some_and(|k| answers.iter().any(|(want, _)| want == k));
    let mut applied = 0;
    for (want, reply) in answers {
        let hit = if named {
            Some(want.as_str()) == keyed.as_deref()
        } else {
            *want == name
        };
        if hit {
            // the loop notes which channel it asked for, and a page nobody asked for does not open. a
            // plain line answers any channel with its own page, so the id is the page's
            // (review-log 699).
            if let (Action::OpenChannel(_), oblak_protocol::Line::Reply(r)) = (action, reply) {
                app.opening = r
                    .data
                    .as_ref()
                    .and_then(|d| d["channel"]["id"].as_str())
                    .map(str::to_string);
            }
            oblak_tui::apply_line(app, reply);
            applied += 1;
        }
    }
    applied
}

/// The name `--answers` keys a boot request by: `conversation_open` is `ConversationOpen`, so a
/// reply file names a command the same way it names an action (review-log 389).
fn command_name(command: &str) -> String {
    command
        .split('_')
        .map(|part| {
            let mut chars = part.chars();
            match chars.next() {
                Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
                None => String::new(),
            }
        })
        .collect()
}

/// Apply every reply that names this boot request, and answer how many landed. The live loop sends
/// these before any key is pressed, so a frame drawn without them showed a state a real session
/// never shows - an empty workspace list behind a picker that then refused to open (review-log 389).
fn answer_command(
    app: &mut oblak_tui::App,
    command: &str,
    answers: &[(String, oblak_protocol::Line)],
) -> usize {
    let name = command_name(command);
    let mut applied = 0;
    for (want, reply) in answers {
        if *want == name {
            oblak_tui::apply_line(app, reply);
            applied += 1;
        }
    }
    applied
}

/// Replies to apply when an action fires. The file holds one JSON object per line:
/// `{"action":"OpenThread","reply":{...a protocol line, exactly as the sidecar sends it...}}`.
/// Several lines may name the same action, and they are applied in file order, because one ask
/// can be answered more than once (a thread, then the sidebar again).
fn answers_from_str(text: &str, path: &str) -> Vec<(String, oblak_protocol::Line)> {
    let mut out = Vec::new();
    for line in text.lines().filter(|l| !l.trim().is_empty()) {
        let value: serde_json::Value = match serde_json::from_str(line) {
            Ok(v) => v,
            Err(e) => {
                eprintln!("bad line in {}: {}", path, e);
                continue;
            }
        };
        let action = value
            .get("action")
            .and_then(|a| a.as_str())
            .unwrap_or("")
            .to_string();
        let reply = value
            .get("reply")
            .cloned()
            .unwrap_or(serde_json::Value::Null);
        match ipc::parse_line(&reply.to_string()) {
            Ok(parsed) => out.push((action, parsed)),
            Err(e) => eprintln!("bad reply for {} in {}: {}", action, path, e),
        }
    }
    out
}

fn answers_from_file(path: &str) -> std::io::Result<Vec<(String, oblak_protocol::Line)>> {
    let text = std::fs::read_to_string(path)?;
    Ok(answers_from_str(&text, path))
}

/// Setting a channel's topic is two commands, in order: the topic, then the sidebar again, because
/// the header draws the topic and a header that keeps the old one is a lie about the channel.
fn topic_commands(
    app: &oblak_tui::App,
    topic: &str,
) -> Result<[(&'static str, serde_json::Value); 2], &'static str> {
    let channel_id = app
        .open_channel
        .and_then(|i| app.rows.get(i).map(|r| r.id.clone()))
        .ok_or("open a channel first")?;
    Ok([
        (
            "set_topic",
            serde_json::json!({
                "team_id": app.team_id,
                "channel_id": channel_id,
                "topic": topic,
            }),
        ),
        ("sidebar", serde_json::json!({ "team_id": app.team_id })),
    ])
}

/// Renaming a channel is two commands, in order: the new name, then the sidebar again,
/// because both the header and the sidebar draw the name and a row that keeps the old one
/// is a lie about which channel is on screen.
fn rename_commands(
    app: &oblak_tui::App,
    name: &str,
) -> Result<[(&'static str, serde_json::Value); 2], &'static str> {
    let channel_id = app
        .open_channel
        .and_then(|i| app.rows.get(i).map(|r| r.id.clone()))
        .ok_or("open a channel first")?;
    Ok([
        (
            "rename_channel",
            serde_json::json!({
                "team_id": app.team_id,
                "channel_id": channel_id,
                "name": name,
            }),
        ),
        ("sidebar", serde_json::json!({ "team_id": app.team_id })),
    ])
}

/// Leaving a channel is two commands and their order matters: the leave, then the sidebar again,
/// because the sidebar is what shows a channel and a row that stays after leaving is a lie about
/// where the person is.
fn leave_commands(
    app: &oblak_tui::App,
    channel_id: &str,
) -> [(&'static str, serde_json::Value); 2] {
    [
        (
            "leave",
            serde_json::json!({ "team_id": app.team_id, "channel_id": channel_id }),
        ),
        ("sidebar", serde_json::json!({ "team_id": app.team_id })),
    ]
}

/// Inviting someone is two commands: the invite, then the member list again, for the same
/// reason a kick is followed by one - the list is what says who is in the channel.
fn invite_commands(
    app: &oblak_tui::App,
    user_id: &str,
) -> Result<[(&'static str, serde_json::Value); 2], &'static str> {
    let channel_id = app
        .open_channel
        .and_then(|i| app.rows.get(i).map(|r| r.id.clone()))
        .ok_or("open a channel first")?;
    Ok([
        (
            "invite",
            serde_json::json!({
                "team_id": app.team_id,
                "channel_id": channel_id,
                "users": [user_id],
            }),
        ),
        (
            "members",
            serde_json::json!({
                "team_id": app.team_id,
                "channel_id": channel_id,
                "limit": 200,
            }),
        ),
    ])
}

/// Removing someone from a channel is two commands: the kick, then the member list again,
/// because a list that still shows the person is a lie about who is in the channel.
fn kick_commands(
    app: &oblak_tui::App,
    user_id: &str,
) -> Result<[(&'static str, serde_json::Value); 2], &'static str> {
    let channel_id = app
        .open_channel
        .and_then(|i| app.rows.get(i).map(|r| r.id.clone()))
        .ok_or("open a channel first")?;
    Ok([
        (
            "kick",
            serde_json::json!({
                "team_id": app.team_id,
                "channel_id": channel_id,
                "user_id": user_id,
            }),
        ),
        (
            "members",
            serde_json::json!({
                "team_id": app.team_id,
                "channel_id": channel_id,
                "limit": 200,
            }),
        ),
    ])
}

/// A new channel is the create then the sidebar, for the reason a rename is: the sidebar is
/// where a channel appears, and one that is missing from it looks like it was not made.
fn create_channel_commands(
    app: &oblak_tui::App,
    name: &str,
) -> [(&'static str, serde_json::Value); 2] {
    [
        (
            "create_channel",
            serde_json::json!({
                "team_id": app.team_id,
                "name": name,
                "private": false,
            }),
        ),
        ("sidebar", serde_json::json!({ "team_id": app.team_id })),
    ]
}

/// Archiving is a leave's shape with a different verb: the archive, then the sidebar again,
/// because an archived channel that stays in the sidebar is a lie about where the person can
/// still go.
fn archive_commands(
    app: &oblak_tui::App,
    channel_id: &str,
) -> [(&'static str, serde_json::Value); 2] {
    [
        (
            "archive_channel",
            serde_json::json!({ "team_id": app.team_id, "channel_id": channel_id }),
        ),
        ("sidebar", serde_json::json!({ "team_id": app.team_id })),
    ]
}

/// Where the composer points, as every command that goes there says it: the team and the channel,
/// plus the thread when one is open - with a thread on screen the composer is pointing at it. No
/// channel is an answer of its own rather than a command with a blank channel in it. One body for a
/// send, a typing notice and an upload, so none of them can go somewhere else (review-log 698).
///
/// A reply takes the thread's channel and not the open one: a thread opened from Activity can be in
/// another channel. A thread that does not know its channel is refused, because guessing the open
/// one is how a reply went to the wrong place (review-log 693).
fn destination(app: &oblak_tui::App) -> Result<serde_json::Value, &'static str> {
    let channel_id = app
        .open_channel
        .and_then(|i| app.rows.get(i).map(|r| r.id.clone()))
        .ok_or("open a channel first")?;
    if let Some(root) = app.thread_root.as_deref() {
        let home = app
            .thread_channel
            .as_deref()
            .filter(|c| !c.is_empty())
            .ok_or("this thread's channel is not known, open it again")?;
        return Ok(serde_json::json!({
            "team_id": app.team_id,
            "channel_id": home,
            "thread_ts": root,
        }));
    }
    Ok(serde_json::json!({
        "team_id": app.team_id,
        "channel_id": channel_id,
    }))
}

/// What a message send puts on the wire: where the composer points, and the words.
fn send_args(app: &oblak_tui::App, text: &str) -> Result<serde_json::Value, &'static str> {
    let mut args = destination(app)?;
    args["text"] = serde_json::json!(text);
    Ok(args)
}

/// What an upload puts on the wire: where the composer points, and the file.
fn upload_args(app: &oblak_tui::App, path: &str) -> Result<serde_json::Value, &'static str> {
    let mut args = destination(app)?;
    args["paths"] = serde_json::json!([path]);
    Ok(args)
}

/// A reply on the wire. The channel and the root are taken together, so neither can be filled in
/// from somewhere else (review-log 693).
fn reply_args(app: &oblak_tui::App, text: &str, channel_id: &str, root: &str) -> serde_json::Value {
    serde_json::json!({
        "team_id": app.team_id,
        "channel_id": channel_id,
        "text": text,
        "thread_ts": root,
    })
}

/// Send words somebody typed: a message, a reply or an edit. The request id is kept with the words and
/// the place they were for, so a refusal can put them back there after he has gone somewhere else
/// (474, review-log 698). Words that never left go back the same way (473). One body for the three,
/// because the reply and the edit had neither (699).
fn send_words(
    app: &mut oblak_tui::App,
    conn: Option<&mut ipc::Ipc>,
    cmd: &str,
    args: serde_json::Value,
    text: String,
    place: Option<String>,
) {
    match conn.map(|c| c.send(cmd, args)) {
        Some(Ok(id)) => app.send_wait.push((id, text, place)),
        Some(Err(why)) => app.send_refused(place, &text, &why.to_string()),
        None => app.send_refused(place, &text, "no sidecar"),
    }
}

/// Ask for the page of the open thread before the one it has. The id is kept, because a refusal names
/// nothing else, and an ask that never left is not one to wait for (review-log 718).
fn ask_thread_older(
    app: &mut oblak_tui::App,
    conn: Option<&mut ipc::Ipc>,
    channel_id: &str,
    root_ts: &str,
    cursor: &str,
) {
    let args = serde_json::json!({
        "team_id": app.team_id,
        "channel_id": channel_id,
        "root_ts": root_ts,
        "cursor": cursor,
    });
    app.thread_older = match conn {
        Some(c) => c.send("thread", args).ok(),
        None => {
            app.status = "no sidecar".into();
            None
        }
    };
    app.thread_paging = app.thread_older.is_some();
}

/// Ask to join a channel. The id is kept with the words that wait for the answer, if any do; a join that
/// never left says so and leaves them where they are (review-log 716).
fn ask_join(app: &mut oblak_tui::App, conn: Option<&mut ipc::Ipc>, channel_id: &str) {
    let args = serde_json::json!({ "team_id": app.team_id, "channel_id": channel_id });
    let sent = match conn {
        Some(c) => c.send("join", args).map_err(|e| e.to_string()),
        None => Err("no sidecar".to_string()),
    };
    app.join_asked(channel_id, sent);
}

/// Send the words that waited for a join. The place is the one they were typed in and not the open one,
/// because he can have gone somewhere else since; a refusal goes back there too (review-log 716).
fn send_joined(
    app: &mut oblak_tui::App,
    mut conn: Option<&mut ipc::Ipc>,
    j: oblak_tui::app::Joining,
) {
    // the loop deletes the cloud draft of the channel on screen. for one he has left it would stay, and
    // come back as an unsent message the next time he opens it.
    let elsewhere = app.words_key().as_deref() != Some(j.place.as_str());
    if elsewhere && j.team == app.team_id {
        if let (Some((draft_id, _)), Some(c)) = (app.cloud_draft(&j.channel), conn.as_deref_mut()) {
            let _ = c.send(
                "delete_draft",
                serde_json::json!({ "team_id": j.team, "draft_id": draft_id }),
            );
        }
    }
    let args = serde_json::json!({
        "team_id": j.team,
        "channel_id": j.channel,
        "text": j.text,
    });
    send_words(app, conn, "send", args, j.text, Some(j.place));
}

/// Ask for a channel he opened, from a key or from the answer that names a dm's channel.
fn ask_open(app: &mut oblak_tui::App, conn: Option<&mut ipc::Ipc>, id: String) {
    // The composer's text belongs to the place it was typed for, which can be a thread or an edit, so
    // it is kept before the open replaces it.
    app.stash_words();
    // Which channel the next open reply should be for: a reply naming another channel is one nobody
    // is waiting for (review-log 676).
    app.opening = Some(id.clone());
    match conn {
        Some(c) => {
            let _ = c.send(
                "conversation_open",
                serde_json::json!({ "team_id": app.team_id, "channel_id": id }),
            );
        }
        None => app.status = "no sidecar".into(),
    }
}

/// Ask for the dm with a person. The answer names the channel and carries no page, so `opening` holds
/// the person until it comes: an open he makes meanwhile replaces it, and a page from before it does
/// not land (review-log 699).
fn ask_dm(app: &mut oblak_tui::App, conn: Option<&mut ipc::Ipc>, user_id: String) {
    match conn {
        Some(c) => {
            let _ = c.send(
                "open_dm",
                serde_json::json!({ "team_id": app.team_id, "user_id": user_id }),
            );
            app.opening = Some(user_id);
        }
        None => app.status = "no sidecar".into(),
    }
}

/// How long the composer waits after the last keystroke before the cloud draft is written:
/// `save_draft` is a Slack call and a keystroke is not worth one.
const DRAFT_SAVE_AFTER: Duration = Duration::from_secs(2);

/// The clock a dirty draft runs on. It starts on the first frame that finds the draft dirty and
/// stops the moment the draft is clean, so the write lands two seconds after the last keystroke
/// rather than two seconds after the first. Returns the timer to keep and whether the write is due.
fn draft_clock(
    dirty: bool,
    since: Option<std::time::Instant>,
    now: std::time::Instant,
) -> (Option<std::time::Instant>, bool) {
    let since = match (dirty, since) {
        (false, _) => None,
        (true, None) => Some(now),
        (true, Some(at)) => Some(at),
    };
    let due = since.map_or(false, |at| now.duration_since(at) >= DRAFT_SAVE_AFTER);
    (since, due)
}

/// Typing is sent at most once every three seconds while there is something in the composer:
/// Slack rate limits it, and one frame every few seconds shows as typing without looking like a
/// stuck key.
const TYPING_EVERY: Duration = Duration::from_secs(4);

/// 10.13: the first keystroke after a second of no input is a new burst and says so.
const TYPING_PAUSE: Duration = Duration::from_secs(1);

fn typing_due(
    last_start: Option<std::time::Instant>,
    gap_since_last_key: Option<Duration>,
    now: std::time::Instant,
) -> bool {
    if !last_start.map_or(true, |t| now.duration_since(t) >= TYPING_EVERY) {
        return false;
    }
    gap_since_last_key.map_or(true, |gap| gap >= TYPING_PAUSE)
}

/// What a fresh connection asks for, and whether each has been asked. One sequence for a first
/// connect and for a respawn, because they are the same questions: a reconnect that forgets the
/// sidebar is a client that looks connected and is not.
///
/// Nothing but `connect` is asked before the session says it is live - asking earlier answers
/// `no_such_workspace`, because nothing is connected yet - and `connect` waits for a stored
/// workspace, because it is the workspace that makes the connection.
#[derive(Default)]
struct Connected {
    connect: bool,
    sidebar: bool,
    workspaces: bool,
    /// Set by a respawn: the messages are still in memory, but the process has never heard of the
    /// channel that was open, so it is opened once more.
    reopen: bool,
}

/// What `r` asks for in a dead session: the same workspace again, or after a sign-out the stored list,
/// because that workspace is gone. The list's answer picks the next one, and every boot question is
/// asked again for it, as after a restart (review-log 713).
fn retry_request(app: &oblak_tui::App, done: &mut Connected) -> (&'static str, serde_json::Value) {
    if app.is_signed_out() {
        return stored_request(done);
    }
    ("connect", serde_json::json!({ "team_id": app.team_id }))
}

/// The question whose answer picks a workspace, with everything that follows a pick to be asked again.
/// `workspaces` only fills the picker's list.
fn stored_request(done: &mut Connected) -> (&'static str, serde_json::Value) {
    *done = Connected {
        reopen: true,
        ..Connected::default()
    };
    ("session", serde_json::json!({}))
}

/// `r` in a dead session.
fn ask_retry(app: &mut oblak_tui::App, conn: Option<&mut ipc::Ipc>, done: &mut Connected) {
    match conn {
        Some(c) => {
            let (cmd, args) = retry_request(app, done);
            let _ = c.send(cmd, args);
        }
        // nothing was asked, so nothing is connecting: the pane that offers `r` stays.
        None => {
            app.state = oblak_protocol::SessionState::Dead;
            app.status = "no sidecar".into();
        }
    }
}

/// `⏎` on the first-run screen. It asked for the picker's list, which connects to nothing, so a login
/// made in a terminal meanwhile was found and not used until oblak was started again (review-log 714).
fn ask_stored(app: &mut oblak_tui::App, conn: Option<&mut ipc::Ipc>, done: &mut Connected) {
    match conn {
        Some(c) => {
            let (cmd, args) = stored_request(done);
            let _ = c.send(cmd, args);
        }
        None => app.status = "no sidecar".into(),
    }
}

fn connect_requests(
    app: &oblak_tui::App,
    done: &mut Connected,
) -> Vec<(&'static str, serde_json::Value)> {
    let mut out = Vec::new();
    let live = app.state == oblak_protocol::SessionState::Live;
    // a workspace he signed out of cannot be connected to. the stored list, asked for when the sidecar
    // starts, names the one that comes instead (review-log 707).
    if !done.connect && !app.team_id.is_empty() && !app.is_signed_out() {
        out.push(("connect", serde_json::json!({ "team_id": app.team_id })));
        done.connect = true;
    }
    if done.connect && !done.sidebar && live {
        out.push(("sidebar", serde_json::json!({ "team_id": app.team_id })));
        done.sidebar = true;
    }
    // After a respawn the pane would come back empty until the person moved off the channel and
    // back, because a live message or a read mark from here would go to a process that has never
    // heard of it. One request puts it back.
    if done.connect && done.reopen && live {
        if let Some(args) = reopen_args(app) {
            out.push(("conversation_open", args));
        }
        done.reopen = false;
    }
    // Which workspaces exist is not part of the four things startup loads: it is asked once the
    // session is live, and it is what the picker lists. It does not wait for `connect`, because a
    // login that found none leaves no team to connect to - and that is exactly the case the
    // first-run pane has a sentence for (review-log 613, 614).
    // Asked even before a connection: `workspaces` is a question about what the sidecar has
    // stored, and the answer is what tells the first-run pane whether a login found anything. A
    // dead or expired session is the one case not worth asking (review-log 619).
    if !done.workspaces
        && app.state != oblak_protocol::SessionState::Dead
        && app.state != oblak_protocol::SessionState::Expired
    {
        out.push(("workspaces", serde_json::json!({})));
        done.workspaces = true;
    }
    out
}

/// What the status line says when the reader had to drop lines. Pulled out so the wording is
/// tested rather than typed into the loop.
fn dropped_status(n: u64) -> String {
    if n == 1 {
        "the ui fell behind: 1 reply dropped".to_string()
    } else {
        format!("the ui fell behind: {} replies dropped", n)
    }
}

/// What the status line says about lines the client could not read.
fn skipped_status(n: u64) -> String {
    if n == 1 {
        "the sidecar sent a line this client could not read".to_string()
    } else {
        format!("the sidecar sent {} lines this client could not read", n)
    }
}

/// The request that puts the open channel back after a respawn, if a channel is open.
fn reopen_args(app: &oblak_tui::App) -> Option<serde_json::Value> {
    let id = app
        .open_channel
        .and_then(|i| app.rows.get(i).map(|r| r.id.clone()))?;
    Some(serde_json::json!({ "team_id": app.team_id, "channel_id": id }))
}

/// Ask for the page above the list when the cursor has reached the first message.
///
/// Once per channel: `history_asked` is cleared when the page lands (or when a page for
/// another channel is dropped), so a loop that runs every frame does not become a loop that
/// asks Slack every frame. `before` is always sent - a `history` call without a bound is
/// answered from the sidecar's page cache and would hand back the page already on screen.
fn history_step(app: &mut oblak_tui::App, conn: Option<&mut ipc::Ipc>) {
    if app.reached_start || app.history_asked || app.msg_cursor > 0 {
        return;
    }
    let Some(c) = conn else {
        return;
    };
    let Some(channel_id) = app
        .open_channel
        .and_then(|i| app.rows.get(i).map(|r| r.id.clone()))
    else {
        return;
    };
    let Some(oldest) = app.messages().first().map(|m| m.ts.clone()) else {
        return;
    };
    let sent = c.send(
        "history",
        serde_json::json!({
            "team_id": app.team_id,
            "channel_id": channel_id,
            "before": oldest,
            "limit": app.history_page(),
        }),
    );
    app.history_before = sent.ok().map(|id| (id, oldest));
    app.history_asked = true;
    // 9.2 rule 3 asks the list to offer `load more` rather than fetching silently. The fetch
    // is automatic - the cursor reaching the top is the offer - but it says so, because a
    // pause with nothing on screen reads as a client that has stopped working.
    app.status = "loading older messages".into();
}

/// The arguments for `mark_read`, or why there are none.
///
/// Slack marks read up to a ts, and the sidecar refuses a call without one, so the ts is the
/// newest message held. Messages are only held for the channel that is open, which is why a
/// row marked from the sidebar has nothing to send: saying so is better than sending a ts
/// that belongs to another channel, and better than a badge that stays lit with no reason
/// given.
fn mark_read_args(
    app: &oblak_tui::App,
    channel_id: &str,
) -> Result<serde_json::Value, &'static str> {
    let open = app
        .open_channel
        .and_then(|i| app.rows.get(i).map(|r| r.id.clone()));
    // Where to mark up to: the newest message held, for the channel on screen; for any other
    // row, the newest ts the sidebar last reported for it, because that is the only ts the
    // client has for a channel it is not holding messages for.
    let ts = if open.as_deref() == Some(channel_id) {
        app.messages().iter().map(|m| m.ts.clone()).max()
    } else {
        app.rows
            .iter()
            .find(|r| r.id == channel_id)
            .map(|r| r.latest.clone())
            .filter(|ts| !ts.is_empty())
    };
    let Some(ts) = ts else {
        return Err("nothing to mark read there yet");
    };
    Ok(serde_json::json!({
        "team_id": app.team_id,
        "channel_id": channel_id,
        "ts": ts,
    }))
}

#[cfg(test)]
mod tests {
    // The join command, through the pipe: the wire line carries the three things the sidecar's own
    // case reads, and its `accepted` reply lands without inventing a channel row, because the
    // membership flag comes back on `channel_upsert` instead (rule 3, review-log 509).
    #[test]
    fn the_join_command_carries_the_team_and_the_channel() {
        let (mut c, _reply_tx, written) = ipc::Ipc::without_a_process();
        let mut app = oblak_tui::App::new("oblak");
        app.team_id = "T1".to_string();
        let _ = c
            .send(
                "join",
                serde_json::json!({ "team_id": app.team_id, "channel_id": "C9" }),
            )
            .expect("sent");
        let out = String::from_utf8(written.lock().expect("the buffer").clone()).expect("utf8");
        let line = out.lines().next().expect("one line");
        match ipc::parse_line(line).expect("a line") {
            oblak_protocol::Line::Cmd(cmd) => {
                let wire = serde_json::to_string(&cmd).expect("json");
                assert!(wire.contains("\"join\""), "the command names join: {wire}");
                // The keys, not only the values: a value under a renamed key is a command the
                // sidecar's own case reads as empty and answers with nothing.
                assert!(
                    wire.contains("\"team_id\""),
                    "the key the sidecar reads: {wire}"
                );
                assert!(wire.contains("\"T1\""), "and the team: {wire}");
                assert!(wire.contains("\"channel_id\""), "the channel key: {wire}");
                assert!(wire.contains("\"C9\""), "and the channel: {wire}");
            }
            other => panic!("a command, not {:?}", other),
        }
        let reply =
            ipc::parse_line(r#"{"kind":"reply","id":1,"ok":true,"data":{"accepted":true}}"#)
                .expect("a reply parses");
        let before = app.rows.len();
        oblak_tui::apply_line(&mut app, &reply);
        assert_eq!(app.rows.len(), before, "the reply is not a channel list");
    }

    // The dump can press the keys the spec gives with two modifiers, which is what the diagnostics
    // screen needs.
    #[test]
    fn a_key_token_can_carry_two_modifiers() {
        let k = key_event("ctrl+shift+d").expect("a token");
        // Uppercase, because that is what a terminal sends for shift+d, and the diagnostics arm
        // reads `Char('D')` (review-log 522).
        assert_eq!(k.code, KeyCode::Char('D'));
        assert!(k.modifiers.contains(KeyModifiers::CONTROL));
        assert!(k.modifiers.contains(KeyModifiers::SHIFT));
        let k = key_event("alt+up").expect("a token");
        assert_eq!(k.code, KeyCode::Up);
        assert!(k.modifiers.contains(KeyModifiers::ALT));
        assert!(
            key_event("hyper+x").is_none(),
            "an unknown modifier is not a key"
        );
    }

    use super::*;

    // A session's worth of traffic on the same pipe: every command gets its own id, the queue
    // hands the replies back in the order they arrived, an empty queue is `Empty` and not
    // `Closed`, and a connection with no process behind it stops without panicking.
    #[test]
    fn the_pipe_carries_a_sessions_worth_of_traffic() {
        let (mut c, reply_tx, written) = ipc::Ipc::without_a_process();
        assert!(
            matches!(c.next(), ipc::Drain::Empty),
            "nothing yet is empty, not closed"
        );
        for cmd in ["session", "channels", "history"] {
            let _ = c.send(cmd, serde_json::json!({})).expect("sent");
        }
        let out = String::from_utf8(written.lock().expect("the buffer").clone()).expect("utf8");
        let ids: Vec<u64> = out
            .lines()
            .map(|l| match ipc::parse_line(l).expect("a line") {
                oblak_protocol::Line::Cmd(cmd) => cmd.id,
                other => panic!("a command, not a reply: {:?}", other),
            })
            .collect();
        assert_eq!(ids, vec![1, 2, 3], "each command has its own id");

        for (n, name) in [(1u64, "hackclub"), (2, "pxl"), (3, "general")] {
            let line = format!(
                r#"{{"kind":"reply","id":{},"ok":true,"data":{{"sessions":[{{"team_id":"T{}","team_name":"{}","user_id":"U1"}}]}}}}"#,
                n, n, name
            );
            reply_tx
                .send(ipc::parse_line(&line).expect("a reply parses"))
                .expect("queued");
        }
        let mut app = oblak_tui::App::new("oblak");
        for want in ["hackclub", "pxl", "general"] {
            // a stored list names the workspace only while there is none (review-log 697).
            app.team_id.clear();
            match c.next() {
                ipc::Drain::Line(line) => oblak_tui::apply_line(&mut app, &line),
                other => panic!("a line, not {:?}", other),
            }
            assert_eq!(app.team, want, "the replies arrive in order");
        }
        assert!(
            matches!(c.next(), ipc::Drain::Empty),
            "and then it is empty again"
        );

        // No process behind it: stopping is not a panic.
        c.stop();
    }

    // The transport without a process behind it: the command the client writes lands in a buffer
    // the test can read, and a reply the test pushes comes back through the same queue the reader
    // thread fills. Nothing here depends on what cargo has built - which is what the process
    // version of this test got wrong, going red in a tree where the fake sidecar had never been
    // compiled because no test target depended on it.
    #[test]
    fn a_command_is_framed_and_its_reply_comes_back() {
        let (mut c, reply_tx, written) = ipc::Ipc::without_a_process();
        let id = c.send("session", serde_json::json!({})).expect("sent");
        assert_eq!(id, 1, "the first command is id 1");

        // What went out is one line, and it is a line the sidecar can parse.
        let out = String::from_utf8(written.lock().expect("the buffer").clone()).expect("utf8");
        assert!(out.ends_with('\n'), "a command is one line: {:?}", out);
        assert_eq!(out.matches('\n').count(), 1, "and not two: {:?}", out);
        match ipc::parse_line(out.trim_end()).expect("the client writes a line the sidecar parses")
        {
            oblak_protocol::Line::Cmd(cmd) => {
                assert_eq!(cmd.id, 1, "the id on the wire");
                assert_eq!(cmd.cmd, "session", "the command on the wire");
                assert_eq!(cmd.args, serde_json::json!({}), "and its arguments");
            }
            other => panic!("a command, not a reply: {:?}", other),
        }

        // The answer comes back through the queue, and reaches the state.
        let answer = r#"{"kind":"reply","id":1,"ok":true,"data":{"sessions":[{"team_id":"T1","team_name":"hackclub","user_id":"U1"}]}}"#;
        reply_tx
            .send(ipc::parse_line(answer).expect("a reply parses"))
            .expect("queued");
        let mut app = oblak_tui::App::new("oblak");
        match c.next() {
            ipc::Drain::Line(line) => oblak_tui::apply_line(&mut app, &line),
            other => panic!("a line, not {:?}", other),
        }
        assert_eq!(app.team, "hackclub", "the reply reached the state");

        // A closed queue is not silence: the loop can tell it from empty, which is the whole
        // reason `Drain` exists.
        drop(reply_tx);
        assert!(
            matches!(c.next(), ipc::Drain::Closed),
            "a closed queue says so"
        );
    }

    // Paging back says what it is doing: `loading older messages` when the request goes out,
    // and `beginning of the channel` when a short page closes the door. Walked on the session
    // script, which is the only fixture that puts a real page in front of the cursor.
    #[test]
    fn paging_back_says_so() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/session.jsonl");
        let text = std::fs::read_to_string(path).expect("the script reads");
        let mut app = oblak_tui::App::new("oblak");
        let mut acts = text
            .lines()
            .filter(|l| !l.trim().is_empty())
            .map(|l| ipc::parse_line(l).expect("a line of the script parses"));
        // The first five acts: refused sign-in, session, channel list, opening one, history.
        for _ in 0..5 {
            oblak_tui::apply_line(&mut app, &acts.next().expect("an act"));
        }
        assert!(!app.messages().is_empty(), "the history act loaded a page");
        app.msg_cursor = 0;
        app.reached_start = false;
        app.history_asked = false;
        let (mut c, _reply_tx, written) = ipc::Ipc::without_a_process();
        history_step(&mut app, Some(&mut c));
        assert!(app.history_asked, "it asked");
        assert_eq!(app.status, "loading older messages");
        let out = String::from_utf8(written.lock().expect("the buffer").clone()).expect("utf8");
        assert!(out.contains("\"history\""), "the command went out: {}", out);
        assert!(
            out.contains("\"before\""),
            "bounded by the oldest ts: {}",
            out
        );
    }

    // The sidecar greets before it answers, so `--ask` must skip the greeting. This is the
    // rule the first version got wrong for about a minute (review-log 302): it printed the
    // first line, which on a real sidecar is a `hello` event.
    #[test]
    fn a_greeting_is_not_the_answer() {
        let hello =
            ipc::parse_line(r#"{"kind":"event","seq":1,"event":"hello","data":{"protocol":1}}"#)
                .expect("the greeting parses");
        let reply = ipc::parse_line(r#"{"kind":"reply","id":1,"ok":true,"data":{"prefs":[]}}"#)
            .expect("the reply parses");
        let greeting_reply = ipc::parse_line(
            r#"{"kind":"reply","id":1,"ok":true,"data":{"protocol":1,"sidecar":"0.1.0"}}"#,
        )
        .expect("the greeting's reply parses");
        assert!(!is_the_answer(&hello, 7), "a greeting is not an answer");
        assert!(is_the_answer(&reply, 1), "a reply to our id is");
        assert!(
            !is_the_answer(&reply, 2),
            "and a reply to another id is not: the handshake has an id of its own"
        );
        assert!(
            !is_the_answer(&greeting_reply, 7),
            "the hello reply is not the answer to a command sent after it"
        );
    }

    // `--ask` is a tool for a live session, and a tool that hangs when there is no sidecar is
    // worse than no tool: with nothing at the path it says so and returns.
    #[test]
    fn ask_without_a_sidecar_says_so_and_returns() {
        let start = std::time::Instant::now();
        ask_once(
            "prefs",
            serde_json::json!({}),
            "no-such-sidecar-anywhere.exe",
        )
        .expect("no panic");
        assert!(
            start.elapsed() < std::time::Duration::from_secs(30),
            "it returns rather than spinning out the whole deadline"
        );
    }

    // The brief has to name every key the build binds, or a rewrite from the spec drops one
    // silently (review-log 306). Single letters are skipped on purpose: "m" is in prose
    // somewhere, so an assertion on it would pass without meaning anything. The named keys -
    // the ones with a modifier, and enter/esc/tab/space - are the ones that can go missing.
    #[test]
    fn every_named_key_is_in_the_spec() {
        // The spec draws arrows and returns as glyphs and writes `Alt+↑ Alt+↓`, the client
        // writes `alt+up / alt+down`. Both sides are normalised to words before the check,
        // and a token that names two keys is split: each half has to be named on its own.
        fn norm(s: &str) -> String {
            s.to_lowercase()
                .replace('↑', "up")
                .replace('↓', "down")
                .replace('⏎', "enter")
                .replace('⌫', "backspace")
                .replace('⇥', "tab")
                .chars()
                .filter(|c| !c.is_whitespace())
                .collect()
        }
        let spec = norm(include_str!("../../../docs/ui-spec.md"));
        let named = ["enter", "esc", "tab", "space"];
        let mut missing: Vec<&str> = Vec::new();
        for (key, _) in oblak_tui::app::KEYS {
            let k = norm(key);
            if !(k.contains('+') || named.contains(&k.as_str())) {
                continue;
            }
            for part in k.split('/') {
                if !part.is_empty() && !spec.contains(part) {
                    missing.push(key);
                    break;
                }
            }
        }
        assert!(
            missing.is_empty(),
            "keys the build binds and the brief never names: {:?}",
            missing
        );
    }

    // 9.2 rule 3: never fetch to fill a list. `history_step` is called every frame the cursor
    // sits on the oldest message, and it must ask once - not once per frame - and not again
    // until the answer has landed and the person has walked to the top of the new page.
    #[test]
    fn test_no_prefetch() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/session.jsonl");
        let text = std::fs::read_to_string(path).expect("the script reads");
        let mut app = oblak_tui::App::new("oblak");
        let mut acts = text
            .lines()
            .filter(|l| !l.trim().is_empty())
            .map(|l| ipc::parse_line(l).expect("a line of the script parses"));
        for _ in 0..5 {
            oblak_tui::apply_line(&mut app, &acts.next().expect("an act"));
        }
        app.msg_cursor = 0;
        app.reached_start = false;
        app.history_asked = false;
        let (mut c, _reply_tx, written) = ipc::Ipc::without_a_process();
        let count = |written: &std::sync::Arc<std::sync::Mutex<Vec<u8>>>| {
            String::from_utf8(written.lock().expect("the buffer").clone())
                .expect("utf8")
                .matches("\"history\"")
                .count()
        };
        // Ten frames with the cursor on the oldest message: one request, not ten.
        for _ in 0..10 {
            history_step(&mut app, Some(&mut c));
        }
        assert_eq!(count(&written), 1, "one page was asked for, once");
        // A person who has not moved: still one.
        history_step(&mut app, Some(&mut c));
        assert_eq!(
            count(&written),
            1,
            "and asking again while it is in flight is a no"
        );
        // The answer lands, the cursor walks off the top and back: that is a new ask.
        oblak_tui::apply_line(
            &mut app,
            &ipc::parse_line(r#"{"kind":"reply","id":9,"ok":true,"data":{"channel_id":"C1","messages":[{"ts":"0.5","text":"older"}],"next_cursor":"abc","reached_start":false}}"#)
                .expect("a reply parses"),
        );
        assert!(!app.history_asked, "the answer clears the in-flight flag");
        assert!(app.reached_start == false, "there is more to come");
        app.msg_cursor = 0;
        history_step(&mut app, Some(&mut c));
        assert_eq!(count(&written), 2, "a second page is a second request");
        // And once the beginning is reached, nothing more is asked for, ever.
        oblak_tui::apply_line(
            &mut app,
            &ipc::parse_line(r#"{"kind":"reply","id":10,"ok":true,"data":{"channel_id":"C1","messages":[{"ts":"0.1","text":"first"}],"next_cursor":"","reached_start":true}}"#)
                .expect("a reply parses"),
        );
        app.msg_cursor = 0;
        for _ in 0..5 {
            history_step(&mut app, Some(&mut c));
        }
        assert_eq!(
            count(&written),
            2,
            "the beginning is the end of the fetching"
        );
    }

    // 9.2 rule 4: the only timers are the four the spec allows, and a `sleep(100ms)` redraw
    // loop is a bug. Every `sleep(` in the three crates is a finding unless it sits after the
    // test module's own marker, which is where a test's wait for a pipe or a retry belongs.
    #[test]
    fn test_no_timers() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let dirs = [
            root.join("src"),
            root.join("../oblak-tui/src"),
            root.join("../oblak-store/src"),
        ];
        let mut findings: Vec<String> = Vec::new();
        let mut seen = 0;
        for dir in dirs {
            let Ok(entries) = std::fs::read_dir(&dir) else {
                continue;
            };
            for entry in entries.flatten() {
                let path = entry.path();
                if path.extension().and_then(|e| e.to_str()) != Some("rs") {
                    continue;
                }
                let Ok(text) = std::fs::read_to_string(&path) else {
                    continue;
                };
                seen += 1;
                let tests_at = text.find("mod tests").unwrap_or(text.len());
                for (at, _) in text.match_indices("sleep(") {
                    if at > tests_at {
                        continue;
                    }
                    findings.push(format!("{} at byte {}", path.display(), at));
                }
            }
        }
        assert!(seen >= 8, "the walk found the sources: {} files", seen);
        assert!(
            findings.is_empty(),
            "a sleep outside a test module is the redraw loop 9.2 rule 4 forbids: {:?}",
            findings
        );
    }

    // The whole session on one script, in the order a person walks it: a sign-in that is refused,
    // the session that follows, the channel list, opening one, its history, a thread on the last
    // message, a search, and the answer to each. Every line is the sidecar's own shape, so this is
    // the client walked the way a real session walks it - the panes are proven together, not one at
    // a time.
    #[test]
    fn a_whole_session_on_one_script() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/session.jsonl");
        let text = std::fs::read_to_string(path).expect("the script reads");
        let mut app = oblak_tui::App::new("oblak");
        let mut acts = text
            .lines()
            .filter(|l| !l.trim().is_empty())
            .map(|l| ipc::parse_line(l).expect("a line of the script parses"));

        // 1. sign-in refused: the status line carries the sidecar's own sentence.
        oblak_tui::apply_line(&mut app, &acts.next().expect("act 1"));
        assert!(
            app.status.contains("oblak-sidecar.exe login"),
            "the refusal reaches the status line: {}",
            app.status
        );

        // 2. the session that follows it.
        oblak_tui::apply_line(&mut app, &acts.next().expect("act 2"));
        assert_eq!(app.team, "hackclub", "the team is named");
        assert_eq!(
            app.team_id, "T1",
            "and its id, which every later call sends"
        );

        // 3. the channel list.
        oblak_tui::apply_line(&mut app, &acts.next().expect("act 3"));
        assert_eq!(app.rows.len(), 2, "two channels in the sidebar");
        assert!(
            app.rows.iter().any(|r| r.name == "general"),
            "general is one of them"
        );

        // 4. opening one: the pane fills, and the cursor is on it.
        oblak_tui::apply_line(&mut app, &acts.next().expect("act 4"));
        assert!(app.open_channel.is_some(), "a channel is open");
        assert_eq!(app.messages().len(), 2, "its history is on screen");

        // 5. the thread under the newest message. The client asks for it first, which is what makes
        // the page one it is waiting for (review-log 677).
        app.thread_asked = Some("110.0".into());
        oblak_tui::apply_line(&mut app, &acts.next().expect("act 5"));
        assert!(app.thread_open, "the thread is open");
        assert_eq!(
            app.thread_root.as_deref(),
            Some("110.0"),
            "on the message asked for"
        );
        assert_eq!(app.thread_messages.len(), 2, "the root and its reply");
        assert_eq!(app.thread_participants.len(), 2, "and who is in it");

        // 6. a search, which takes the pane and counts what it found. The key opens the pane before
        // it asks, which is what makes the answer one to apply (review-log 679).
        app.search_open = true;
        oblak_tui::apply_line(&mut app, &acts.next().expect("act 6"));
        assert!(app.search_open, "the answer opens the pane");
        assert_eq!(app.search_total, 1, "the total the header draws");
        assert_eq!(app.search_hits.len(), 1, "and the row it draws it from");
        assert!(acts.next().is_none(), "the script ends where the walk does");
    }

    // The frame-time harness draws the count it was asked for and hands back sorted samples:
    // the numbers are only worth reading if the harness counted what it said it counted.
    #[test]
    fn the_size_flag_reads_what_it_is_given() {
        assert_eq!(parse_size("200x60"), (200, 60));
        assert_eq!(parse_size("24x14"), (24, 14));
        // Anything that is not two numbers falls back to the size 9.1's budgets name rather than to
        // whatever the console happens to be.
        assert_eq!(parse_size("nonsense"), (200, 60));
        assert_eq!(parse_size("0x0"), (1, 1), "a zero is clamped, not drawn");
    }

    #[test]
    fn the_key_time_line_says_what_the_keys_cost() {
        assert_eq!(key_summary(&[]), None, "no keys is not a result");
        let line = key_summary(&[4.0, 1.0, 3.0, 2.0]).expect("a line");
        assert_eq!(
            line, "keys=4 p50=3.000ms p99=4.000ms max=4.000ms",
            "{}",
            line
        );
        // One sample is its own median, p99 and maximum: a harness that panicked on a single key
        // would be a harness nobody could use on a one-key script.
        assert_eq!(
            key_summary(&[7.5]).expect("a line"),
            "keys=1 p50=7.500ms p99=7.500ms max=7.500ms"
        );
    }

    #[test]
    fn the_frame_time_harness_draws_what_it_counts() {
        let app = oblak_tui::fixture::app();
        let (samples, w, h) = frame_samples(32, "80x20", &app);
        assert_eq!(samples.len(), 32, "one sample per frame");
        assert_eq!((w, h), (80, 20), "the size it was asked for");
        assert!(
            samples.windows(2).all(|w| w[0] <= w[1]),
            "sorted, so a percentile is an index"
        );
        assert!(
            samples.iter().all(|s| *s >= 0.0),
            "milliseconds are not negative"
        );
    }

    // Setting a topic is two commands, and the second one is why the header changes: the topic, then
    // the sidebar again. With no channel open there is nothing to set.
    #[test]
    fn setting_a_topic_is_a_set_then_a_sidebar() {
        let app = oblak_tui::fixture::app();
        let (mut c, _reply_tx, written) = ipc::Ipc::without_a_process();
        for (cmd, args) in topic_commands(&app, "ship on friday").expect("a channel is open") {
            let _ = c.send(cmd, args).expect("sent");
        }
        let out = String::from_utf8(written.lock().expect("the buffer").clone()).expect("utf8");
        let sent: Vec<(String, serde_json::Value)> = out
            .lines()
            .map(|l| match ipc::parse_line(l).expect("a line") {
                oblak_protocol::Line::Cmd(cmd) => (cmd.cmd, cmd.args),
                other => panic!("a command, not a reply: {:?}", other),
            })
            .collect();
        assert_eq!(sent.len(), 2, "a topic is two commands");
        assert_eq!(sent[0].0, "set_topic", "the topic goes first");
        assert_eq!(sent[0].1["topic"], serde_json::json!("ship on friday"));
        assert_eq!(
            sent[1].0, "sidebar",
            "then the sidebar, which the header is drawn from"
        );

        let mut app = oblak_tui::fixture::app();
        app.open_channel = None;
        assert_eq!(
            topic_commands(&app, "nowhere").unwrap_err(),
            "open a channel first"
        );
    }

    // An invite is the invite then the member list again, so the list says who is in the
    // channel straight away.
    #[test]
    fn inviting_is_an_invite_then_the_member_list_again() {
        let app = oblak_tui::fixture::app();
        let (mut c, _reply_tx, written) = ipc::Ipc::without_a_process();
        for (cmd, args) in invite_commands(&app, "U3").expect("a channel is open") {
            let _ = c.send(cmd, args).expect("sent");
        }
        let out = String::from_utf8(written.lock().expect("the buffer").clone()).expect("utf8");
        let sent: Vec<(String, serde_json::Value)> = out
            .lines()
            .map(|l| match ipc::parse_line(l).expect("a line") {
                oblak_protocol::Line::Cmd(cmd) => (cmd.cmd, cmd.args),
                other => panic!("a command, not a reply: {:?}", other),
            })
            .collect();
        assert_eq!(sent.len(), 2, "an invite is two commands");
        assert_eq!(sent[0].0, "invite", "the invite goes first");
        assert_eq!(sent[0].1["users"], serde_json::json!(["U3"]));
        assert_eq!(sent[1].0, "members", "then the list, so it is true again");
        let mut app = oblak_tui::fixture::app();
        app.open_channel = None;
        assert_eq!(
            invite_commands(&app, "U3").unwrap_err(),
            "open a channel first"
        );
    }

    // A kick is the kick then the member list again: a list that still shows the person is a
    // lie about who is in the channel.
    #[test]
    fn kicking_is_a_kick_then_the_member_list_again() {
        let app = oblak_tui::fixture::app();
        let (mut c, _reply_tx, written) = ipc::Ipc::without_a_process();
        for (cmd, args) in kick_commands(&app, "U2").expect("a channel is open") {
            let _ = c.send(cmd, args).expect("sent");
        }
        let out = String::from_utf8(written.lock().expect("the buffer").clone()).expect("utf8");
        let sent: Vec<(String, serde_json::Value)> = out
            .lines()
            .map(|l| match ipc::parse_line(l).expect("a line") {
                oblak_protocol::Line::Cmd(cmd) => (cmd.cmd, cmd.args),
                other => panic!("a command, not a reply: {:?}", other),
            })
            .collect();
        assert_eq!(sent.len(), 2, "a kick is two commands");
        assert_eq!(sent[0].0, "kick", "the kick goes first");
        assert_eq!(sent[0].1["user_id"], serde_json::json!("U2"));
        assert_eq!(sent[1].0, "members", "then the list, so it is true again");
        let mut app = oblak_tui::fixture::app();
        app.open_channel = None;
        assert_eq!(
            kick_commands(&app, "U2").unwrap_err(),
            "open a channel first"
        );
    }

    // A new channel is the create then the sidebar: one that is missing from the sidebar
    // looks like it was never made.
    #[test]
    fn creating_a_channel_is_a_create_then_a_sidebar() {
        let app = oblak_tui::fixture::app();
        let (mut c, _reply_tx, written) = ipc::Ipc::without_a_process();
        for (cmd, args) in create_channel_commands(&app, "launch-2027") {
            let _ = c.send(cmd, args).expect("sent");
        }
        let out = String::from_utf8(written.lock().expect("the buffer").clone()).expect("utf8");
        let sent: Vec<(String, serde_json::Value)> = out
            .lines()
            .map(|l| match ipc::parse_line(l).expect("a line") {
                oblak_protocol::Line::Cmd(cmd) => (cmd.cmd, cmd.args),
                other => panic!("a command, not a reply: {:?}", other),
            })
            .collect();
        assert_eq!(sent.len(), 2, "a create is two commands");
        assert_eq!(sent[0].0, "create_channel", "the create goes first");
        assert_eq!(sent[0].1["name"], serde_json::json!("launch-2027"));
        assert_eq!(
            sent[0].1["private"],
            serde_json::json!(false),
            "a public channel unless someone says otherwise"
        );
        assert_eq!(sent[1].0, "sidebar", "then the sidebar");
    }

    // Archiving is the archive then the sidebar, because a channel that stays in the sidebar
    // after being archived is a lie about where the person can still go.
    #[test]
    fn archiving_a_channel_is_an_archive_then_a_sidebar() {
        let app = oblak_tui::fixture::app();
        let (mut c, _reply_tx, written) = ipc::Ipc::without_a_process();
        for (cmd, args) in archive_commands(&app, "C1") {
            let _ = c.send(cmd, args).expect("sent");
        }
        let out = String::from_utf8(written.lock().expect("the buffer").clone()).expect("utf8");
        let sent: Vec<(String, serde_json::Value)> = out
            .lines()
            .map(|l| match ipc::parse_line(l).expect("a line") {
                oblak_protocol::Line::Cmd(cmd) => (cmd.cmd, cmd.args),
                other => panic!("a command, not a reply: {:?}", other),
            })
            .collect();
        assert_eq!(sent.len(), 2, "an archive is two commands");
        assert_eq!(sent[0].0, "archive_channel", "the archive goes first");
        assert_eq!(sent[0].1["channel_id"], serde_json::json!("C1"));
        assert_eq!(sent[1].0, "sidebar", "then the sidebar");
    }

    // Renaming is a rename then a sidebar, for the same reason a topic is: the sidebar and
    // the header both draw the name, and a row that keeps the old one is a lie.
    #[test]
    fn renaming_a_channel_is_a_rename_then_a_sidebar() {
        let app = oblak_tui::fixture::app();
        let (mut c, _reply_tx, written) = ipc::Ipc::without_a_process();
        for (cmd, args) in rename_commands(&app, "general-renamed").expect("a channel is open") {
            let _ = c.send(cmd, args).expect("sent");
        }
        let out = String::from_utf8(written.lock().expect("the buffer").clone()).expect("utf8");
        let sent: Vec<(String, serde_json::Value)> = out
            .lines()
            .map(|l| match ipc::parse_line(l).expect("a line") {
                oblak_protocol::Line::Cmd(cmd) => (cmd.cmd, cmd.args),
                other => panic!("a command, not a reply: {:?}", other),
            })
            .collect();
        assert_eq!(sent.len(), 2, "a rename is two commands");
        assert_eq!(sent[0].0, "rename_channel", "the name goes first");
        assert_eq!(
            sent[0].1["name"],
            serde_json::json!("general-renamed"),
            "the name the prompt held"
        );
        assert!(
            sent[0].1["channel_id"]
                .as_str()
                .is_some_and(|s| !s.is_empty()),
            "and the channel it is for: {:?}",
            sent[0].1
        );
        assert_eq!(sent[1].0, "sidebar", "then the sidebar");

        let mut app = oblak_tui::fixture::app();
        app.open_channel = None;
        assert_eq!(
            rename_commands(&app, "nowhere").unwrap_err(),
            "open a channel first"
        );
    }

    // Leaving a channel is two commands, and the order is the point: the leave, then the sidebar
    // again. A sidebar asked for first would show the row the leave is about to remove.
    #[test]
    fn leaving_a_channel_is_a_leave_then_a_sidebar() {
        let app = oblak_tui::fixture::app();
        let (mut c, _reply_tx, written) = ipc::Ipc::without_a_process();
        for (cmd, args) in leave_commands(&app, "C1") {
            let _ = c.send(cmd, args).expect("sent");
        }
        let out = String::from_utf8(written.lock().expect("the buffer").clone()).expect("utf8");
        let sent: Vec<(String, serde_json::Value)> = out
            .lines()
            .map(|l| match ipc::parse_line(l).expect("a line") {
                oblak_protocol::Line::Cmd(cmd) => (cmd.cmd, cmd.args),
                other => panic!("a command, not a reply: {:?}", other),
            })
            .collect();
        assert_eq!(sent.len(), 2, "a leave is two commands");
        assert_eq!(sent[0].0, "leave", "the leave goes first");
        assert_eq!(
            sent[0].1["channel_id"],
            serde_json::json!("C1"),
            "for the channel asked for"
        );
        assert_eq!(
            sent[0].1["team_id"],
            serde_json::json!(app.team_id),
            "in this team"
        );
        assert_eq!(
            sent[1].0, "sidebar",
            "and the sidebar is asked for after it"
        );
        assert_eq!(
            sent[1].1["team_id"],
            serde_json::json!(app.team_id),
            "for the same team"
        );
    }

    // What a message send puts on the wire: the team, the channel and the words, plus the thread
    // when one is open, and an answer rather than a command when no channel is.
    #[test]
    fn a_send_carries_the_channel_and_the_thread() {
        let mut app = oblak_tui::fixture::app();
        let at = app.open_channel.expect("the fixture opens a channel");
        let want = app.rows[at].id.clone();
        let args = send_args(&app, "hello there").expect("a channel is open");
        assert_eq!(
            args["team_id"],
            serde_json::json!(app.team_id),
            "the team goes with it"
        );
        assert_eq!(
            args["channel_id"],
            serde_json::json!(want),
            "and the channel"
        );
        assert_eq!(
            args["text"],
            serde_json::json!("hello there"),
            "and the words"
        );
        assert!(
            args.get("thread_ts").is_none(),
            "no thread open, no thread_ts"
        );

        app.thread_open = true;
        app.thread_root = Some("110.0".to_string());
        assert!(
            send_args(&app, "in the thread").is_err(),
            "a thread with no channel is refused, not sent to the open one"
        );
        app.thread_channel = Some(want.clone());
        let args = send_args(&app, "in the thread").expect("a channel is open");
        assert_eq!(
            args["thread_ts"],
            serde_json::json!("110.0"),
            "a reply goes into the thread, not the channel"
        );

        app.open_channel = None;
        assert_eq!(
            send_args(&app, "nowhere").unwrap_err(),
            "open a channel first",
            "no channel is an answer, not a command with a blank channel"
        );
    }

    // Open the thread of the message under the cursor with the key a person uses.
    fn with_a_thread_open() -> (oblak_tui::App, String) {
        let mut app = fixture::app();
        let root = app.messages()[app.msg_cursor].ts.clone();
        let t = KeyEvent::new(KeyCode::Char('t'), KeyModifiers::NONE);
        assert_eq!(
            handle(&mut app, t),
            Action::OpenThread("C2".into(), root.clone())
        );
        (app, root)
    }

    // Type a line, press Enter, and build the command the loop builds from that action.
    fn sent_by_enter(app: &mut oblak_tui::App, words: &str) -> serde_json::Value {
        app.composer_focus = true;
        app.draft = words.to_string();
        match handle(app, KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE)) {
            Action::Send(text) => send_args(app, &text).expect("there is somewhere to send it"),
            other => panic!("expected a send, got {:?}", other),
        }
    }

    // A reply carries the thread's own channel and ts whatever channel is open. The open channel is
    // moved by hand here, because a real switch also closes the thread and this half has to hold
    // on its own if one ever does not (review-log 693).
    #[test]
    fn a_reply_goes_to_the_threads_channel_and_not_the_open_one() {
        let (mut app, root) = with_a_thread_open();
        app.open_channel = Some(0);
        assert_eq!(app.open_channel_id(), "C1", "another channel is open");
        let args = sent_by_enter(&mut app, "for the thread");
        assert_eq!(args["channel_id"], serde_json::json!("C2"));
        assert_eq!(args["thread_ts"], serde_json::json!(root));
        assert_eq!(args["text"], serde_json::json!("for the thread"));
    }

    // Both ways a channel changes close the thread: the open reply, and Enter in the sidebar, which
    // moves before any reply. The next send is then a plain message to the new channel, and a
    // thread page that was still on its way does not bring the pane back (review-log 693).
    #[test]
    fn a_change_of_channel_closes_the_thread() {
        let line = |data: serde_json::Value| {
            let reply = serde_json::json!({ "kind": "reply", "id": 1, "ok": true, "data": data });
            ipc::parse_line(&reply.to_string()).expect("a reply line")
        };
        let page = |id: &str| {
            line(serde_json::json!({
                "channel": { "id": id },
                "messages": [{ "ts": "1.0", "text": "one" }],
            }))
        };
        for by_sidebar in [false, true] {
            let (mut app, root) = with_a_thread_open();
            // the loop notes this when it asks for the page.
            app.thread_asked = Some(root.clone());
            oblak_tui::apply_line(&mut app, &page("C2"));
            assert!(app.thread_open, "a reopen of the same channel keeps it");

            if by_sidebar {
                app.composer_focus = false;
                app.focus = oblak_tui::app::Focus::Sidebar;
                app.cursor = 0;
                let enter = KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE);
                assert_eq!(handle(&mut app, enter), Action::OpenChannel("C1".into()));
            } else {
                app.opening = Some("C1".into());
                oblak_tui::apply_line(&mut app, &page("C1"));
            }
            assert_eq!(app.open_channel_id(), "C1");
            assert!(!app.thread_open, "the pane is closed");
            assert!(app.thread_root.is_none(), "so the composer is not a reply");
            assert!(app.thread_channel.is_none(), "and no channel is left over");

            let late = line(serde_json::json!({
                "channel_id": "C2",
                "root_ts": root,
                "replies": [{ "ts": "1.0", "text": "root" }],
                "participants": [],
                "next_cursor": "",
            }));
            oblak_tui::apply_line(&mut app, &late);
            assert!(!app.thread_open, "a late page does not reopen it");

            let args = sent_by_enter(&mut app, "for the channel");
            assert_eq!(args["channel_id"], serde_json::json!("C1"));
            assert!(args.get("thread_ts").is_none(), "and carries no thread");
        }
    }

    // Words typed in one channel stay with it when Enter in the sidebar opens another: the composer
    // takes the new channel's own draft, and the old one's comes back with it (review-log 694).
    #[test]
    fn a_draft_stays_with_the_channel_it_was_typed_in() {
        let enter_on = |app: &mut oblak_tui::App, cursor: usize, id: &str| {
            app.composer_focus = false;
            app.focus = oblak_tui::app::Focus::Sidebar;
            app.cursor = cursor;
            let enter = KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE);
            assert_eq!(handle(app, enter), Action::OpenChannel(id.into()));
            // the loop stashes after the key, and by then the channel has moved.
            let open = app.open_channel_id();
            assert_eq!(open, id);
            app.stash_words();
            // then the page lands.
            let reply = serde_json::json!({
                "kind": "reply", "id": 1, "ok": true,
                "data": { "channel": { "id": id }, "messages": [{ "ts": "1.0", "text": "one" }] },
            });
            let page = ipc::parse_line(&reply.to_string()).expect("a reply line");
            oblak_tui::apply_line(app, &page);
        };
        let mut app = fixture::app();
        assert_eq!(app.open_channel_id(), "C2");
        app.drafts = vec![("C1".to_string(), "for pxl".to_string())];
        app.cloud_drafts = vec![("Dr1".to_string(), "D1".to_string(), "cloud".to_string())];
        app.draft = "for general".to_string();
        app.draft_dirty = true;

        // the fixture's first section is C1, C2, D1.
        enter_on(&mut app, 2, "D1");
        assert_eq!(app.draft, "", "nothing was typed for alice");
        assert_eq!(app.kept_draft("C2"), "for general");
        assert!(
            app.draft_to_delete().is_none(),
            "the empty composer does not delete alice's cloud draft"
        );
        enter_on(&mut app, 0, "C1");
        assert_eq!(app.draft, "for pxl", "a channel's own draft comes back");
        enter_on(&mut app, 1, "C2");
        assert_eq!(app.draft, "for general");
        assert_eq!(app.kept_draft("C1"), "for pxl");
        assert_eq!(app.kept_draft("D1"), "");
    }

    // Words in the composer stay in the workspace they were typed in. Both workspaces have a C2
    // here, as they do when a channel is shared, so the id alone cannot keep them apart
    // (review-log 695).
    #[test]
    fn a_workspace_switch_leaves_the_words_behind() {
        let switch = |app: &mut oblak_tui::App, at: usize, team: &str| {
            app.ws_open = true;
            app.ws_cursor = at;
            let enter = KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE);
            assert_eq!(handle(app, enter), Action::SwitchWorkspace(team.into()));
            // the loop's own two lines, repeated because the loop cannot be called from here.
            app.leave_workspace();
            app.team_id = team.to_string();
        };
        let sidebar = |app: &mut oblak_tui::App| {
            let reply = serde_json::json!({
                "kind": "reply", "id": 1, "ok": true,
                "data": {
                    "sections": [{ "name": "Channels", "channel_ids": ["C2"] }],
                    "channels": [{ "id": "C2", "name": "general", "kind": "channel" }],
                    "me": { "user_name": "a", "user_id": "a" },
                },
            });
            let line = ipc::parse_line(&reply.to_string()).expect("a reply line");
            oblak_tui::apply_line(app, &line);
        };
        let mut app = fixture::app();
        app.team_id = "T1".to_string();
        app.workspaces = ["T1", "T2"]
            .iter()
            .map(|id| oblak_tui::app::Workspace {
                team_id: id.to_string(),
                ..Default::default()
            })
            .collect();
        assert_eq!(app.open_channel_id(), "C2");
        app.draft = "for the first".to_string();
        app.draft_dirty = true;

        switch(&mut app, 1, "T2");
        assert_eq!(app.draft, "", "no channel is open and no words wait for one");
        assert!(!app.draft_dirty, "so no cloud draft is written or deleted");
        sidebar(&mut app);
        app.open(0);
        assert_eq!(app.open_channel_id(), "C2");
        assert_eq!(app.draft, "", "nor do they come back under the same id");
        assert!(!app.has_draft("C2"), "the sidebar does not mark it");
        assert!(app.draft_rows().is_empty(), "the drafts list has none");
        app.draft = "for the second".to_string();

        switch(&mut app, 0, "T1");
        assert_eq!(app.kept_draft("C2"), "for the first");
        assert_eq!(app.draft_rows()[0].channel, "C2", "listed by its own id");
        sidebar(&mut app);
        app.open(0);
        assert_eq!(app.draft, "for the first", "the channel still has them");

        switch(&mut app, 1, "T2");
        assert_eq!(app.kept_draft("C2"), "for the second");
    }

    // A refresh replaces the rows, and the open channel is a place in them. A new channel above it
    // moves it down one, and a refresh without it must not hand its place to another channel; the
    // send carries the same id through both (review-log 694).
    #[test]
    fn a_sidebar_refresh_does_not_change_where_a_send_goes() {
        let refresh = |app: &mut oblak_tui::App, ids: &[&str]| {
            let channels: Vec<serde_json::Value> = ids
                .iter()
                .map(|id| serde_json::json!({ "id": id, "name": id, "kind": "channel" }))
                .collect();
            let reply = serde_json::json!({
                "kind": "reply", "id": 1, "ok": true,
                "data": {
                    "sections": [{ "name": "Channels", "channel_ids": ids }],
                    "channels": channels,
                    "me": { "user_name": "a", "user_id": "a" },
                },
            });
            let line = ipc::parse_line(&reply.to_string()).expect("a reply line");
            oblak_tui::apply_line(app, &line);
        };
        let mut app = fixture::app();
        assert_eq!(app.open_channel_id(), "C2");

        refresh(&mut app, &["C1", "C0", "C2", "C3"]);
        assert_eq!(app.rows[1].id, "C0", "the new channel took the old place");
        let args = sent_by_enter(&mut app, "still for general");
        assert_eq!(args["channel_id"], serde_json::json!("C2"));

        refresh(&mut app, &["C1", "C0", "C3"]);
        let args = sent_by_enter(&mut app, "the pane still shows general");
        assert_eq!(args["channel_id"], serde_json::json!("C2"));
        assert!(
            app.sections.iter().all(|s| s.rows.len() == 3),
            "and the sidebar does not list it"
        );
    }

    // A good answer from the sidecar, applied the way the loop applies it. Requests are numbered from
    // one, so this one is never taken for the answer to a send (review-log 699).
    fn answer(app: &mut oblak_tui::App, data: serde_json::Value) {
        let reply = serde_json::json!({ "kind": "reply", "id": 0, "ok": true, "data": data });
        let line = ipc::parse_line(&reply.to_string()).expect("a reply line");
        oblak_tui::apply_line(app, &line);
    }

    // The page of a channel, with one message of our own in it.
    fn page_of(id: &str) -> serde_json::Value {
        serde_json::json!({
            "channel": { "id": id, "name": "faraway", "kind": "private" },
            "messages": [{ "ts": "100.0", "user_id": "aarav", "text": "on it" }],
        })
    }

    // He opens a channel and its page lands.
    fn opens(app: &mut oblak_tui::App, id: &str) {
        app.opening = Some(id.to_string());
        answer(app, page_of(id));
    }

    // Slack refuses the request with this id.
    fn refuse(app: &mut oblak_tui::App, id: u64) {
        let refusal = serde_json::json!({
            "kind": "reply", "id": id, "ok": false,
            "error": { "code": "msg_too_long", "message": "message too long" },
        });
        let line = ipc::parse_line(&refusal.to_string()).expect("a reply line");
        oblak_tui::apply_line(app, &line);
    }

    // C2 is open and the pane shows a thread of C9, as Activity can leave it.
    fn with_a_thread_from_elsewhere() -> oblak_tui::App {
        let mut app = fixture::app();
        app.self_id = "aarav".to_string();
        app.thread_asked = Some("100.0".to_string());
        answer(
            &mut app,
            serde_json::json!({
                "channel_id": "C9",
                "root_ts": "100.0",
                "replies": [{ "ts": "100.0", "user_id": "aarav", "text": "root" }],
                "participants": [],
                "next_cursor": "",
            }),
        );
        assert_eq!(app.open_channel_id(), "C2");
        assert_eq!(app.thread_channel.as_deref(), Some("C9"));
        app
    }

    fn press(app: &mut oblak_tui::App, code: KeyCode) -> Action {
        handle(app, KeyEvent::new(code, KeyModifiers::NONE))
    }

    // 694's first fault: the pane showed a channel the sidebar does not list, and the sends went to
    // the one before it. A page from a workspace that was left opens nothing (review-log 698).
    #[test]
    fn a_channel_the_sidebar_does_not_list_takes_the_sends() {
        let mut app = fixture::app();
        app.draft = "for general".to_string();
        app.opening = Some("C9".to_string());
        answer(&mut app, page_of("C9"));
        assert_eq!(app.open_channel_id(), "C9");
        assert_eq!(app.draft, "", "general's words did not come along");
        assert_eq!(app.kept_draft("C2"), "for general");
        let args = sent_by_enter(&mut app, "for the far one");
        assert_eq!(args["channel_id"], serde_json::json!("C9"));

        app.opening = Some("C8".to_string());
        app.leave_workspace();
        answer(&mut app, page_of("C8"));
        assert!(app.open_channel.is_none(), "a late page opens nothing");
        assert!(app.rows.is_empty(), "and adds no row");
    }

    // 694's second: an edit left open went on after a change of channel, so the next message there
    // was sent as an edit (review-log 698).
    #[test]
    fn an_edit_ends_with_the_change_of_channel() {
        let mut app = fixture::app();
        app.self_id = "aarav".to_string();
        answer(&mut app, page_of("C2"));
        app.composer_focus = false;
        app.draft = "half a thought".to_string();
        press(&mut app, KeyCode::Char('e'));
        assert_eq!(app.draft, "on it");
        app.draft = "on it now".to_string();

        opens(&mut app, "C1");
        assert!(app.editing.is_none());
        assert_eq!(app.draft, "", "the edit's words are not C1's");
        let args = sent_by_enter(&mut app, "a message");
        assert_eq!(args["channel_id"], serde_json::json!("C1"));

        opens(&mut app, "C2");
        assert_eq!(app.draft, "half a thought", "the channel's own draft");
        app.composer_focus = false;
        press(&mut app, KeyCode::Char('e'));
        assert_eq!(app.draft, "on it now", "the edit goes on where it stopped");
        assert_eq!(
            press(&mut app, KeyCode::Enter),
            Action::Edit("C2".into(), "100.0".into(), "on it now".into())
        );
        assert_eq!(app.draft, "half a thought", "and gives the composer back");
    }

    // 694's third: these took the open channel's id with the ts of a message somewhere else
    // (review-log 698).
    #[test]
    fn a_message_in_the_thread_pane_is_named_by_its_own_channel() {
        let mut app = with_a_thread_from_elsewhere();
        let to_the_pane = |app: &mut oblak_tui::App| {
            app.focus = oblak_tui::app::Focus::Thread;
            app.composer_focus = false;
        };
        to_the_pane(&mut app);
        press(&mut app, KeyCode::Char('e'));
        assert_eq!(
            press(&mut app, KeyCode::Enter),
            Action::Edit("C9".into(), "100.0".into(), "root".into())
        );
        to_the_pane(&mut app);
        press(&mut app, KeyCode::Char('d'));
        assert_eq!(
            press(&mut app, KeyCode::Char('d')),
            Action::Delete("C9".into(), "100.0".into())
        );
        press(&mut app, KeyCode::Char('r'));
        match press(&mut app, KeyCode::Enter) {
            Action::React(channel, ts, _) => assert_eq!((&*channel, &*ts), ("C9", "100.0")),
            other => panic!("expected a reaction, got {:?}", other),
        }
        press(&mut app, KeyCode::Char('r'));
        match press(&mut app, KeyCode::Backspace) {
            Action::Unreact(channel, ts, _) => assert_eq!((&*channel, &*ts), ("C9", "100.0")),
            other => panic!("expected an unreact, got {:?}", other),
        }
    }

    // 694's fourth and seventh: follow and typing paired the thread's root with the open channel, and
    // an upload had no thread at all, so a file meant for a thread went to everybody
    // (review-log 698).
    #[test]
    fn follow_typing_and_an_upload_go_where_the_composer_points() {
        let mut app = with_a_thread_from_elsewhere();
        app.focus = oblak_tui::app::Focus::Thread;
        app.composer_focus = false;
        assert_eq!(
            press(&mut app, KeyCode::Char('f')),
            Action::FollowThread("C9".into(), "100.0".into(), !app.thread_following)
        );
        // typing sends this as it is, with `start` added.
        let typing = destination(&app).expect("a thread is open");
        let upload = upload_args(&app, "a.png").expect("a thread is open");
        for args in [&typing, &upload] {
            assert_eq!(args["channel_id"], serde_json::json!("C9"));
            assert_eq!(args["thread_ts"], serde_json::json!("100.0"));
        }
        assert_eq!(upload["paths"], serde_json::json!(["a.png"]));

        app.thread_channel = None;
        assert!(upload_args(&app, "a.png").is_err(), "not a guess");
        app.close_thread();
        let upload = upload_args(&app, "a.png").expect("a channel is open");
        assert_eq!(upload["channel_id"], serde_json::json!("C2"));
        assert!(upload.get("thread_ts").is_none());
    }

    // 694's fifth: a half-written reply became the channel's draft, one enter from everybody. The
    // same for a reply Slack keeps as a cloud draft (review-log 698).
    #[test]
    fn a_reply_draft_stays_with_its_thread() {
        let mut app = fixture::app();
        app.draft = "for everybody".to_string();
        press(&mut app, KeyCode::Char('t'));
        assert!(app.thread_root.is_some());
        assert_eq!(app.draft, "", "the channel's words are not a reply");
        assert!(app.draft_to_delete().is_none());
        app.draft = "a reply".to_string();
        app.draft_dirty = true;
        assert!(app.draft_to_save().is_none(), "not the channel's on Slack");
        app.stash_words();
        let listed = app.draft_rows();
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].channel, "C2");

        app.close_thread();
        assert_eq!(app.draft, "for everybody");
        app.focus = oblak_tui::app::Focus::Main;
        app.composer_focus = false;
        press(&mut app, KeyCode::Char('t'));
        assert_eq!(app.draft, "a reply", "it waited with the thread");

        let mut app = fixture::app();
        let cloud = |thread: &str| {
            serde_json::json!({
                "drafts": [{
                    "id": "Dr1", "channel_id": "C2", "text": "cloud", "thread_ts": thread,
                }],
                "available": true,
            })
        };
        answer(&mut app, cloud("100.0"));
        assert_eq!(app.draft, "", "a reply is not restored into the channel");
        answer(&mut app, cloud(""));
        assert_eq!(app.draft, "cloud", "the channel's own is");
    }

    // 694's sixth: a refusal that came after a change of channel put the words in the new one's
    // composer (review-log 698).
    #[test]
    fn a_refused_send_goes_back_to_where_it_was_typed() {
        let mut app = fixture::app();
        app.send_wait = vec![(7, "for general".to_string(), app.words_key())];
        opens(&mut app, "C1");
        refuse(&mut app, 7);
        assert_eq!(app.draft, "", "C1 does not get them");
        assert!(app.status.starts_with("message too long"), "{}", app.status);
        assert_eq!(app.kept_draft("C2"), "for general");
        opens(&mut app, "C2");
        assert_eq!(app.draft, "for general", "they are where they were typed");
    }

    // An `Alt+Enter` reply is written in the channel's composer and is for the thread, so that is
    // where a refusal puts it: back in the channel it would be one enter from everybody
    // (review-log 699).
    #[test]
    fn a_refused_alt_enter_reply_waits_with_its_thread() {
        let (mut c, _reply_tx, _written) = ipc::Ipc::without_a_process();
        for connected in [true, false] {
            let mut app = fixture::app();
            app.composer_focus = true;
            app.draft = "a reply".to_string();
            let alt_enter = KeyEvent::new(KeyCode::Enter, KeyModifiers::ALT);
            let (text, channel, root) = match handle(&mut app, alt_enter) {
                Action::SendToThread(text, channel, root) => (text, channel, root),
                other => panic!("expected a reply, got {:?}", other),
            };
            // the loop's own lines, repeated because the loop cannot be called from here.
            let args = reply_args(&app, &text, &channel, &root);
            let place = Some(app.reply_key(&channel, &root));
            let conn = if connected { Some(&mut c) } else { None };
            send_words(&mut app, conn, "send", args, text, place);
            if connected {
                let id = app.send_wait.last().expect("the send is waited for").0;
                refuse(&mut app, id);
            }
            assert_eq!(app.draft, "", "the channel's composer does not get it");
            assert!(app.status.contains("with their thread"), "{}", app.status);
            app.composer_focus = false;
            press(&mut app, KeyCode::Char('t'));
            assert_eq!(app.draft, "a reply", "the thread has it");
        }
    }

    // An edit has left the composer by the time it is refused. Its words wait with the message, and a
    // message sent just before it is still waited for (review-log 699).
    #[test]
    fn a_refused_edit_waits_with_its_message() {
        let (mut c, _reply_tx, _written) = ipc::Ipc::without_a_process();
        let mut app = fixture::app();
        app.self_id = "aarav".to_string();
        answer(&mut app, page_of("C2"));
        let args = send_args(&app, "hello").expect("a channel is open");
        let place = app.words_key();
        send_words(&mut app, Some(&mut c), "send", args, "hello".into(), place);
        let sent = app.send_wait.last().expect("the send is waited for").0;

        app.composer_focus = false;
        press(&mut app, KeyCode::Char('e'));
        app.draft = "on it now".to_string();
        let (channel, ts, text) = match press(&mut app, KeyCode::Enter) {
            Action::Edit(channel, ts, text) => (channel, ts, text),
            other => panic!("expected an edit, got {:?}", other),
        };
        let place = Some(app.edit_key(&channel, &ts));
        let args = serde_json::json!({ "channel_id": channel, "ts": ts, "text": text });
        send_words(&mut app, Some(&mut c), "edit", args, text, place);
        let edited = app.send_wait.last().expect("the edit is waited for").0;

        opens(&mut app, "C1");
        refuse(&mut app, edited);
        assert_eq!(app.draft, "", "C1 does not get them");
        assert!(app.status.contains("with their message"), "{}", app.status);
        refuse(&mut app, sent);
        assert_eq!(app.kept_draft("C2"), "hello", "nor is the send forgotten");

        opens(&mut app, "C2");
        app.composer_focus = false;
        press(&mut app, KeyCode::Char('e'));
        assert_eq!(app.draft, "on it now", "`e` on the message brings them back");
    }

    // `open_dm` answers with a channel and no page, and nothing handled it. The channel it names is
    // asked for and opens like any other, unless he has opened something else since
    // (review-log 699).
    #[test]
    fn message_on_a_person_card_opens_the_dm() {
        let dm = || {
            serde_json::json!({
                "channel_id": "D9", "name": "", "kind": "dm", "users": ["U9"],
            })
        };
        let (mut c, _reply_tx, written) = ipc::Ipc::without_a_process();
        let mut app = fixture::app();
        app.draft = "for general".to_string();
        ask_dm(&mut app, Some(&mut c), "U9".into());
        answer(&mut app, dm());
        assert_eq!(app.open_channel_id(), "C2", "there is no page to show yet");
        // the loop's own two lines.
        let id = app.open_wanted.take().expect("the page is wanted");
        ask_open(&mut app, Some(&mut c), id);
        let out = String::from_utf8(written.lock().expect("the buffer").clone()).expect("utf8");
        let last = out.lines().last().expect("a command went out");
        assert!(last.contains("\"conversation_open\""), "{}", last);
        assert!(last.contains("\"D9\""), "{}", last);
        answer(&mut app, page_of("D9"));
        assert_eq!(app.open_channel_id(), "D9");
        let args = sent_by_enter(&mut app, "hi");
        assert_eq!(args["channel_id"], serde_json::json!("D9"));
        assert_eq!(app.kept_draft("C2"), "for general");

        let mut app = fixture::app();
        ask_dm(&mut app, Some(&mut c), "U9".into());
        ask_open(&mut app, Some(&mut c), "C1".into());
        answer(&mut app, dm());
        assert!(app.open_wanted.is_none(), "he went somewhere else");
        answer(&mut app, page_of("C1"));
        assert_eq!(app.open_channel_id(), "C1");
    }

    // The two clocks the composer runs on, which are the parts of the loop nothing could test
    // while they lived inside it: a draft is written two seconds after the last keystroke, and
    // typing is sent on the first keystroke after a second of silence, then at most once every
    // four seconds (review-log 585).
    #[test]
    fn a_draft_waits_for_the_last_keystroke_and_typing_waits_four_seconds() {
        let t0 = std::time::Instant::now();

        // A clean composer has no clock and nothing to write.
        let (since, due) = draft_clock(false, Some(t0), t0 + Duration::from_secs(9));
        assert!(since.is_none(), "a clean draft has no clock");
        assert!(!due, "and nothing is due");

        // The first dirty frame starts the clock and does not write.
        let (since, due) = draft_clock(true, None, t0);
        assert_eq!(since, Some(t0), "the clock starts on the first dirty frame");
        assert!(!due, "and the first frame does not write");

        // One second later: still waiting, and the clock has not restarted.
        let (since, due) = draft_clock(true, since, t0 + Duration::from_secs(1));
        assert_eq!(since, Some(t0), "the clock keeps its start");
        assert!(!due, "one second is not two");

        // Two seconds after the first keystroke: due.
        let (_, due) = draft_clock(true, since, t0 + Duration::from_secs(2));
        assert!(
            due,
            "two seconds after the last keystroke, the draft is written"
        );

        // Typing: the first keystroke is due, then not for four seconds.
        assert!(typing_due(None, None, t0), "the first keystroke is sent");
        assert!(
            !typing_due(Some(t0), None, t0 + Duration::from_secs(3)),
            "three seconds later, no"
        );
        assert!(
            typing_due(Some(t0), None, t0 + Duration::from_secs(4)),
            "four seconds later, yes"
        );
        // A pause of a second is a new burst, even inside the four.
        assert!(
            typing_due(
                Some(t0),
                Some(Duration::from_secs(1)),
                t0 + Duration::from_secs(4)
            ),
            "a keystroke after a second of silence says so"
        );
        // Continuous typing waits for the four seconds to pass.
        assert!(
            !typing_due(
                Some(t0),
                Some(Duration::from_millis(200)),
                t0 + Duration::from_secs(2)
            ),
            "a fast run of keys does not send twice"
        );
    }

    // a frame cannot show how it was paced, so the arithmetic is held here (review-log 690)
    #[test]
    fn the_pace_follows_what_a_frame_costs_between_two_ends() {
        let ms = Duration::from_millis;
        assert_eq!(pace(Duration::ZERO), FRAME, "nothing drawn yet");
        assert_eq!(pace(ms(5)), FRAME, "a fast terminal gets no more than this");
        assert_eq!(pace(ms(20)), ms(30), "a third of the time is left over");
        assert_eq!(pace(ms(40)), SLOWEST, "a slow one gets no fewer than this");
        assert_eq!(pace(Duration::from_secs(5)), SLOWEST);
    }

    #[test]
    fn a_late_frame_is_made_up_for_and_an_early_one_is_not_waited_for_twice() {
        let ms = Duration::from_millis;
        let every = ms(20);
        let due = std::time::Instant::now();
        assert_eq!(next_due(due, due, every), due + ms(20), "on time");
        // a little late: the one after it keeps to the beat
        assert_eq!(next_due(due, due + ms(5), every), due + ms(20));
        // very late: half a wait at least, so the lost frames do not all come at once
        assert_eq!(next_due(due, due + ms(50), every), due + ms(60));
        // early, because a key was pressed: a whole wait from when it came, and no longer
        assert_eq!(next_due(due + ms(8), due, every), due + ms(20));
        // something starts to move after a rest: the far end of `STILL` is not waited for
        assert_eq!(next_due(due + STILL, due, every), due + ms(20));
    }

    // a sidecar that starts again after a sign-out connects to the first workspace still stored, and the
    // one signed out of is not asked for. signed in to again, it is; with none stored the client is where
    // a first run starts (review-log 707).
    #[test]
    fn a_restart_after_a_sign_out_connects_to_what_is_still_stored() {
        for (stored, team_id, team) in [
            (vec![("T2", "other"), ("T3", "third")], "T2", "other"),
            (vec![("T2", "other"), ("T1", "first")], "T1", "first"),
            (vec![], "", ""),
        ] {
            let mut app = fixture::app();
            app.team_id = "T1".to_string();
            app.team = "first".to_string();
            app.draft = "half a thought".to_string();
            answer(&mut app, serde_json::json!({ "forgotten": "T1" }));
            assert_eq!(app.state, oblak_protocol::SessionState::Dead);
            assert_eq!(app.team_id, "T1", "its rows are still on screen");

            // the loop's own lines for a process that has started again.
            let mut done = Connected {
                reopen: true,
                ..Connected::default()
            };
            app.state = oblak_protocol::SessionState::Connecting;
            assert_eq!(
                connect_requests(&app, &mut done),
                vec![("workspaces", serde_json::json!({}))],
                "nothing is connected to before the list is back"
            );
            let sessions: Vec<serde_json::Value> = stored
                .iter()
                .map(|(id, name)| serde_json::json!({ "team_id": id, "team_name": name }))
                .collect();
            answer(
                &mut app,
                serde_json::json!({ "sessions": sessions, "unreadable": 0 }),
            );
            assert_eq!(app.team_id, team_id);
            assert_eq!(app.team, team);
            let connect = connect_requests(&app, &mut done);
            if team_id.is_empty() {
                assert!(connect.is_empty(), "{:?}", connect);
                assert_eq!(
                    app.status,
                    "no workspace stored: run oblak-sidecar.exe login"
                );
                assert!(!app.sidebar_wanted);
            } else {
                let args = serde_json::json!({ "team_id": team_id });
                assert_eq!(connect, vec![("connect", args)]);
            }
            if team_id == "T1" {
                assert_eq!(app.open_channel_id(), "C2");
                assert_eq!(app.draft, "half a thought");
            } else {
                assert!(app.rows.is_empty(), "the old workspace's channels are gone");
                assert_eq!(app.draft, "");
                assert_eq!(
                    app.drafts,
                    vec![("T1/C2".to_string(), "half a thought".to_string())]
                );
            }
        }
    }

    // `r` after a sign-out asks what is stored and goes to the first of it, and never for the workspace
    // that is gone. with none stored it is where a first run starts. a session that is only dead is asked
    // for again (review-log 713).
    #[test]
    fn r_after_a_sign_out_asks_for_what_is_still_stored() {
        // the loop has been connected all along, so its boot questions count as asked.
        let asked = || Connected {
            connect: true,
            sidebar: true,
            workspaces: true,
            reopen: false,
        };
        for (sessions, team_id, connect) in [
            (
                serde_json::json!([{ "team_id": "T2", "team_name": "other" }]),
                "T2",
                vec![("connect", serde_json::json!({ "team_id": "T2" }))],
            ),
            (serde_json::json!([]), "", vec![]),
        ] {
            let mut app = fixture::app();
            app.team_id = "T1".to_string();
            let mut done = asked();
            answer(&mut app, serde_json::json!({ "forgotten": "T1" }));
            assert_eq!(press(&mut app, KeyCode::Char('r')), Action::Retry);
            assert_eq!(
                retry_request(&app, &mut done),
                ("session", serde_json::json!({}))
            );
            assert_eq!(
                connect_requests(&app, &mut done),
                vec![("workspaces", serde_json::json!({}))],
                "nothing is connected to before the list is back"
            );
            answer(
                &mut app,
                serde_json::json!({ "sessions": sessions, "unreadable": 0 }),
            );
            assert_eq!(app.team_id, team_id);
            assert_eq!(connect_requests(&app, &mut done), connect);
        }

        let mut app = fixture::app();
        app.team_id = "T1".to_string();
        app.state = oblak_protocol::SessionState::Dead;
        let mut done = asked();
        assert_eq!(press(&mut app, KeyCode::Char('r')), Action::Retry);
        assert_eq!(
            retry_request(&app, &mut done),
            ("connect", serde_json::json!({ "team_id": "T1" }))
        );
        assert!(done.connect && done.sidebar && done.workspaces);
    }

    // he is in #general without having joined it, has typed `hello` and presses enter: the join is on its
    // way as request 1 and the words are still in the composer.
    fn joins_with_words(conn: Option<&mut ipc::Ipc>) -> oblak_tui::App {
        let mut app = fixture::app();
        app.team_id = "T1".to_string();
        app.composer_focus = true;
        app.rows[1].member = false;
        app.draft_set("hello");
        assert_eq!(
            press(&mut app, KeyCode::Enter),
            Action::Join("C2".to_string())
        );
        ask_join(&mut app, conn, "C2");
        assert_eq!(app.draft, "hello");
        app
    }

    // the join with id 1 worked, and the loop's own lines after it.
    fn lets_him_in(app: &mut oblak_tui::App, c: &mut ipc::Ipc) {
        let line = ipc::parse_line(r#"{"kind":"reply","id":1,"ok":true,"data":{"accepted":true}}"#)
            .expect("a reply line");
        oblak_tui::apply_line(app, &line);
        for j in std::mem::take(&mut app.join_sends) {
            send_joined(app, Some(&mut *c), j);
        }
    }

    // one enter joins and sends. the words leave the composer when the join has worked and not before,
    // and a send slack refuses then brings them back like any other (review-log 716).
    #[test]
    fn enter_sends_once_the_join_works() {
        let (mut c, _reply_tx, written) = ipc::Ipc::without_a_process();
        let mut app = joins_with_words(Some(&mut c));
        assert_eq!(app.status, "joining #general, then sending");
        lets_him_in(&mut app, &mut c);
        assert_eq!(app.draft, "");
        assert_eq!(app.status, "joined #general");
        assert!(app.rows[1].member);
        assert_eq!(
            sent(&written),
            vec![
                (
                    "join".to_string(),
                    serde_json::json!({ "team_id": "T1", "channel_id": "C2" })
                ),
                (
                    "send".to_string(),
                    serde_json::json!({ "team_id": "T1", "channel_id": "C2", "text": "hello" })
                ),
            ]
        );
        refuse(&mut app, 2);
        assert_eq!(app.draft, "hello");
        assert_eq!(app.status, "message too long");
    }

    // he has gone to another channel before the join is answered: the words go to the one they were
    // typed in, the composer on screen is left alone, and no draft of them stays behind
    // (review-log 716).
    #[test]
    fn words_that_waited_for_a_join_go_where_they_were_typed() {
        let (mut c, _reply_tx, written) = ipc::Ipc::without_a_process();
        let mut app = joins_with_words(Some(&mut c));
        opens(&mut app, "C1");
        app.draft_set("for pxl");
        app.cloud_drafts = vec![("Dr1".to_string(), "C2".to_string(), "hello".to_string())];
        lets_him_in(&mut app, &mut c);
        assert_eq!(app.open_channel_id(), "C1");
        assert_eq!(app.draft, "for pxl");
        assert_eq!(app.kept_draft("C2"), "");
        assert_eq!(
            sent(&written)[1..],
            [
                (
                    "delete_draft".to_string(),
                    serde_json::json!({ "team_id": "T1", "draft_id": "Dr1" })
                ),
                (
                    "send".to_string(),
                    serde_json::json!({ "team_id": "T1", "channel_id": "C2", "text": "hello" })
                ),
            ]
        );
    }

    // words he went on typing in after enter are not the ones he sent, so they wait for another enter
    // (review-log 716).
    #[test]
    fn words_changed_during_a_join_are_not_sent() {
        let (mut c, _reply_tx, written) = ipc::Ipc::without_a_process();
        let mut app = joins_with_words(Some(&mut c));
        app.draft_set("hello and");
        lets_him_in(&mut app, &mut c);
        assert_eq!(sent(&written).len(), 1, "only the join went out");
        assert_eq!(app.draft, "hello and");
        assert_eq!(
            app.status,
            "joined #general · the words have changed, enter sends them"
        );
        assert_eq!(
            press(&mut app, KeyCode::Enter),
            Action::Send("hello and".to_string())
        );
    }

    // a join that fails, never leaves or dies with the sidecar sends nothing and costs no words. enter
    // asks again (review-log 716).
    #[test]
    fn a_join_that_fails_leaves_the_words() {
        let still = "could not join #general: message too long · the words are still in the composer";
        let kept =
            "could not join #general: message too long · the words are kept where they were typed";
        for (moved, said) in [(false, still), (true, kept)] {
            let (mut c, _reply_tx, _written) = ipc::Ipc::without_a_process();
            let mut app = joins_with_words(Some(&mut c));
            if moved {
                opens(&mut app, "C1");
            }
            refuse(&mut app, 1);
            assert_eq!(app.status, said);
            if moved {
                assert_eq!(app.draft, "", "pxl does not get them");
                opens(&mut app, "C2");
            }
            assert_eq!(app.draft, "hello");
            assert_eq!(app.join_sends, vec![]);
            assert_eq!(
                press(&mut app, KeyCode::Enter),
                Action::Join("C2".to_string())
            );
        }

        let mut app = joins_with_words(None);
        assert_eq!(
            app.status,
            "could not join #general: no sidecar · the words are still in the composer"
        );
        assert_eq!(app.joining, vec![]);

        let (mut c, _reply_tx, _written) = ipc::Ipc::without_a_process();
        app = joins_with_words(Some(&mut c));
        app.connection_lost();
        assert_eq!(app.draft, "hello");
        assert_eq!(app.joining, vec![]);
    }

    // the ask for an older page keeps its own id and the ts it asked the page to end before
    // (review-log 716).
    #[test]
    fn the_older_page_is_known_by_its_request() {
        let (mut c, _reply_tx, _written) = ipc::Ipc::without_a_process();
        let mut app = fixture::app();
        app.msg_cursor = 0;
        history_step(&mut app, Some(&mut c));
        assert_eq!(
            app.history_before,
            Some((1, "1766000000.000100".to_string()))
        );
    }

    // the ask for an older page of a thread keeps its id. one that never left, or that died with its
    // sidecar, is not waited for (review-log 718).
    #[test]
    fn an_older_page_of_a_thread_is_waited_for_only_while_it_is_on_its_way() {
        let (mut c, _reply_tx, written) = ipc::Ipc::without_a_process();
        let mut app = fixture::app();
        app.team_id = "T1".to_string();
        app.thread_paging = true;
        ask_thread_older(&mut app, Some(&mut c), "C2", "1.0", "abc");
        assert_eq!((app.thread_paging, app.thread_older), (true, Some(1)));
        assert_eq!(
            sent(&written),
            vec![(
                "thread".to_string(),
                serde_json::json!({
                    "team_id": "T1",
                    "channel_id": "C2",
                    "root_ts": "1.0",
                    "cursor": "abc",
                })
            )]
        );
        app.connection_lost();
        assert_eq!((app.thread_paging, app.thread_older), (false, None));

        app.thread_paging = true;
        ask_thread_older(&mut app, None, "C2", "1.0", "abc");
        assert_eq!((app.thread_paging, app.thread_older), (false, None));
        assert_eq!(app.status, "no sidecar");
    }

    // the commands a connection was given, by name and arguments.
    fn sent(written: &std::sync::Mutex<Vec<u8>>) -> Vec<(String, serde_json::Value)> {
        let out = String::from_utf8(written.lock().expect("the buffer").clone()).expect("utf8");
        out.lines()
            .map(|l| match ipc::parse_line(l).expect("a line") {
                oblak_protocol::Line::Cmd(cmd) => (cmd.cmd, cmd.args),
                other => panic!("a command, not {:?}", other),
            })
            .collect()
    }

    // `⏎` on the first-run screen connects to a login made since, without a new start. with still none
    // it stays where it was, and the key works again (review-log 714).
    #[test]
    fn enter_on_the_first_run_screen_connects_to_a_new_login() {
        let mut app = oblak_tui::App::new("oblak");
        let mut done = Connected::default();
        assert_eq!(
            connect_requests(&app, &mut done),
            vec![("workspaces", serde_json::json!({}))]
        );
        let none = serde_json::json!({ "sessions": [], "unreadable": 0 });
        answer(&mut app, none.clone());
        answer(
            &mut app,
            serde_json::json!({ "workspaces": [], "unreadable": 0 }),
        );
        let one = serde_json::json!({
            "sessions": [{ "team_id": "T1", "team_name": "hackclub" }],
            "unreadable": 0,
        });
        for (stored, team_id, connect) in [
            (none, "", vec![]),
            (
                one,
                "T1",
                vec![("connect", serde_json::json!({ "team_id": "T1" }))],
            ),
        ] {
            assert_eq!(press(&mut app, KeyCode::Enter), Action::Workspaces);
            let (mut c, _reply_tx, written) = ipc::Ipc::without_a_process();
            ask_stored(&mut app, Some(&mut c), &mut done);
            assert_eq!(
                sent(&written),
                vec![("session".to_string(), serde_json::json!({}))]
            );
            // the picker's list was read before the login too.
            assert_eq!(
                connect_requests(&app, &mut done),
                vec![("workspaces", serde_json::json!({}))]
            );
            answer(&mut app, stored);
            assert_eq!(app.team_id, team_id);
            assert_eq!(connect_requests(&app, &mut done), connect);
        }
        assert_eq!(app.team, "hackclub");
        app.state = oblak_protocol::SessionState::Live;
        assert_eq!(
            connect_requests(&app, &mut done),
            vec![("sidebar", serde_json::json!({ "team_id": "T1" }))]
        );
    }

    // `r` with no sidecar running asks nobody, so the client is not connecting and the pane that offers
    // `r` stays. with one it is asked to connect (review-log 713, 714).
    #[test]
    fn r_with_no_sidecar_stays_dead_and_says_so() {
        let mut app = fixture::app();
        app.team_id = "T1".to_string();
        app.state = oblak_protocol::SessionState::Dead;
        let mut done = Connected::default();
        assert_eq!(press(&mut app, KeyCode::Char('r')), Action::Retry);
        assert_eq!(app.state, oblak_protocol::SessionState::Connecting);
        ask_retry(&mut app, None, &mut done);
        assert_eq!(app.state, oblak_protocol::SessionState::Dead);
        assert_eq!(app.status, "no sidecar");

        assert_eq!(press(&mut app, KeyCode::Char('r')), Action::Retry);
        let (mut c, _reply_tx, written) = ipc::Ipc::without_a_process();
        ask_retry(&mut app, Some(&mut c), &mut done);
        assert_eq!(app.state, oblak_protocol::SessionState::Connecting);
        assert_eq!(
            sent(&written),
            vec![(
                "connect".to_string(),
                serde_json::json!({ "team_id": "T1" })
            )]
        );
    }

    // the loop itself ages the status line. one turn of it takes down a sentence that was first seen
    // eight seconds ago and leaves one it has not seen before (review-log 714).
    #[test]
    fn a_turn_of_the_loop_takes_an_old_status_down() {
        for (seen, left) in [(true, ""), (false, "marked read")] {
            let mut app = fixture::app();
            app.status = "marked read".to_string();
            if seen {
                let then = std::time::Instant::now()
                    .checked_sub(oblak_tui::App::STATUS_STAYS)
                    .expect("the machine has been up for eight seconds");
                app.tend_status(then);
            }
            let mut terminal =
                ratatui::Terminal::new(ratatui::backend::TestBackend::new(80, 24)).expect("a size");
            // a script with no keys in it ends after the first frame.
            run(
                &mut terminal,
                &mut app,
                sidecar::Sidecar::new(String::new()),
                Vec::new(),
                false,
                false,
                false,
                true,
                Vec::new(),
            )
            .expect("the loop ends");
            assert_eq!(app.status, left);
        }
    }

    // The reader drops a line when the queue is full, and the loop has to hear about it: a
    // dropped line can be the reply a pane is waiting for. The wording is its own function so it
    // can be tested without a flood.
    #[test]
    fn a_dropped_line_is_said_on_the_status_line() {
        assert_eq!(dropped_status(1), "the ui fell behind: 1 reply dropped");
        assert_eq!(
            dropped_status(7),
            "the ui fell behind: 7 replies dropped",
            "more than one is plural"
        );
        assert_eq!(
            skipped_status(1),
            "the sidecar sent a line this client could not read"
        );
        assert_eq!(
            skipped_status(4),
            "the sidecar sent 4 lines this client could not read"
        );
        let (quiet, _tx, _written) = crate::ipc::Ipc::without_a_process();
        assert_eq!(
            quiet.take_dropped(),
            0,
            "a quiet connection dropped nothing"
        );
        assert_eq!(quiet.take_skipped(), 0, "and read every line it was sent");
    }

    // A connection asks for four things, in order, and a respawn asks again from the top with the
    // channel reopened. Asking for the sidebar before the session is live answers
    // `no_such_workspace`, and a reconnect that forgets it is a client that looks connected and is
    // not.
    #[test]
    fn a_connection_asks_in_order_and_a_respawn_asks_again() {
        fn names(list: &[(&'static str, serde_json::Value)]) -> Vec<&'static str> {
            list.iter().map(|(cmd, _)| *cmd).collect()
        }
        let mut app = oblak_tui::fixture::app();
        // A stored workspace is what makes a connection: without one there is nothing to connect to.
        app.team_id = "T1".to_string();
        app.state = oblak_protocol::SessionState::Connecting;
        let mut done = Connected::default();

        // The workspaces first, then the connect: what the sidecar has stored is a question that
        // does not need a connection, and it is the answer the first-run pane needs (review-log
        // 619). The connect still carries the workspace, and the sidebar still waits for live.
        let first = connect_requests(&app, &mut done);
        assert_eq!(names(&first), vec!["connect", "workspaces"]);
        assert_eq!(
            first[0].1["team_id"],
            serde_json::json!(app.team_id),
            "and it carries the workspace"
        );
        assert!(
            connect_requests(&app, &mut done).is_empty(),
            "not live yet, so nothing more is asked"
        );

        // Live: the sidebar, then the workspaces. No channel to reopen on a first connect.
        app.state = oblak_protocol::SessionState::Live;
        let live = connect_requests(&app, &mut done);
        assert_eq!(names(&live), vec!["sidebar"]);
        assert!(
            connect_requests(&app, &mut done).is_empty(),
            "asked once, not on every frame"
        );

        // A respawn: every boot question again, with the open channel between them.
        done = Connected {
            reopen: true,
            ..Connected::default()
        };
        app.state = oblak_protocol::SessionState::Connecting;
        assert_eq!(
            names(&connect_requests(&app, &mut done)),
            vec!["connect", "workspaces"],
            "the connect and the workspace list go again"
        );
        app.state = oblak_protocol::SessionState::Live;
        let rest = connect_requests(&app, &mut done);
        assert_eq!(
            names(&rest),
            vec!["sidebar", "conversation_open"],
            "and the channel is reopened after the sidebar"
        );
        let want = app.rows[app.open_channel.expect("the fixture opens a channel")]
            .id
            .clone();
        assert_eq!(
            rest[1].1["channel_id"],
            serde_json::json!(want),
            "the channel that was open is the one reopened"
        );
    }

    // Paging up is asked for once per channel, and the page above is named by its bound: a
    // `history` call without `before` is answered from the sidecar's page cache and hands back the
    // page already on screen, so the loop would ask forever and show nothing new.
    #[test]
    fn paging_up_asks_once_for_the_page_above() {
        let mut app = oblak_tui::fixture::app();
        let (mut c, _reply_tx, written) = ipc::Ipc::without_a_process();
        // The cursor on the first message is what asks for the page above it.
        app.msg_cursor = 0;
        app.reached_start = false;
        app.history_asked = false;
        let oldest = app
            .messages()
            .first()
            .map(|m| m.ts.clone())
            .expect("the fixture holds messages");
        let channel = app.rows[app.open_channel.expect("the fixture opens a channel")]
            .id
            .clone();

        history_step(&mut app, Some(&mut c));
        let out = String::from_utf8(written.lock().expect("the buffer").clone()).expect("utf8");
        match ipc::parse_line(out.trim_end()).expect("a line") {
            oblak_protocol::Line::Cmd(cmd) => {
                assert_eq!(cmd.cmd, "history", "the page above is a history call");
                assert_eq!(
                    cmd.args["before"],
                    serde_json::json!(oldest),
                    "bounded by the oldest message held, not unbounded"
                );
                assert_eq!(
                    cmd.args["channel_id"],
                    serde_json::json!(channel),
                    "for the channel that is open"
                );
            }
            other => panic!("a command, not a reply: {:?}", other),
        }

        // Asked once: the next frame asks for nothing.
        let sent = written.lock().expect("the buffer").len();
        history_step(&mut app, Some(&mut c));
        assert_eq!(
            written.lock().expect("the buffer").len(),
            sent,
            "asked once, not on every frame"
        );

        // At the start of the channel there is no page above to ask for.
        app.history_asked = false;
        app.reached_start = true;
        history_step(&mut app, Some(&mut c));
        assert_eq!(
            written.lock().expect("the buffer").len(),
            sent,
            "nothing above the start of the channel"
        );

        // And with no connection nothing is asked at all.
        app.reached_start = false;
        history_step(&mut app, None);
        assert_eq!(
            written.lock().expect("the buffer").len(),
            sent,
            "no sidecar, no request"
        );
    }

    // Every action the keymap can produce is named in the loop that handles them. A key that emits
    // an action nothing handles is a key that does nothing, which is the thing the polish pass was
    // for, and this finds it without anyone reading the whole match.
    #[test]
    fn every_action_the_keymap_emits_is_handled() {
        let keymap = include_str!("../../oblak-tui/src/keymap.rs");
        let main = include_str!("main.rs");
        let mut missing: Vec<String> = Vec::new();
        let mut rest = keymap;
        while let Some(at) = rest.find("Action::") {
            rest = &rest[at + "Action::".len()..];
            let name: String = rest
                .chars()
                .take_while(|c| c.is_alphanumeric() || *c == '_')
                .collect();
            // `None` is the action that says nothing happened, so nothing handles it on purpose.
            if name.is_empty() || name == "None" {
                continue;
            }
            if !main.contains(&format!("Action::{}", name)) && !missing.contains(&name) {
                missing.push(name);
            }
        }
        missing.sort();
        assert!(missing.is_empty(), "actions nothing handles: {:?}", missing);
    }

    // Every command the sidecar answers is a row on its coverage page. That page is what a person
    // reads to find out what the process can do, so a command that exists and is not on it is a
    // feature nobody can find - and the page cannot be kept true by reading it.
    #[test]
    fn every_sidecar_command_is_in_the_coverage_page() {
        let go = include_str!("../../../sidecar/ipc.go");
        let doc = include_str!("../../../docs/sidecar-coverage.md");
        let mut missing: Vec<String> = Vec::new();
        for line in go.lines() {
            if !line.trim_start().starts_with("case ") {
                continue;
            }
            let mut rest = line;
            while let Some(at) = rest.find('"') {
                rest = &rest[at + 1..];
                let Some(end) = rest.find('"') else { break };
                let name = &rest[..end];
                rest = &rest[end + 1..];
                let looks_like_a_command = !name.is_empty()
                    && name
                        .chars()
                        .all(|c| c.is_ascii_lowercase() || c == '_' || c.is_ascii_digit());
                if !looks_like_a_command {
                    continue;
                }
                if !doc.contains(&format!("`{}`", name)) && !missing.iter().any(|m| m == name) {
                    missing.push(name.to_string());
                }
            }
        }
        missing.sort();
        assert!(
            missing.is_empty(),
            "commands missing from docs/sidecar-coverage.md: {:?}",
            missing
        );
    }

    // The coverage page is titled "The screens, 10.1 to 10.16", so a screen the spec numbers
    // and the page does not is the drift the page exists to stop. Keys are not in this: 8.x is
    // `key-audit.md`'s job, and its own test holds it.
    #[test]
    fn every_numbered_screen_has_a_coverage_row() {
        let spec = include_str!("../../../docs/ui-spec.md");
        let page = include_str!("../../../docs/ui-coverage.md");
        let mut missing: Vec<String> = Vec::new();
        for line in spec.lines() {
            let Some(rest) = line.strip_prefix("### 10.") else {
                continue;
            };
            let number: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
            if number.is_empty() {
                continue;
            }
            let id = format!("10.{}", number);
            if !page.contains(&format!("| {} |", id)) {
                missing.push(id);
            }
        }
        missing.sort();
        missing.dedup();
        assert!(
            missing.is_empty(),
            "numbered screens with no coverage row: {:?}",
            missing
        );
    }

    // The third of the coverage page's greps: every `case "..."` in the sidecar is either a
    // command the client sends or a row on the parity page. A command in neither is a door
    // nobody has said is closed.
    #[test]
    fn every_sidecar_command_is_sent_or_listed() {
        let go = include_str!("../../../sidecar/ipc.go");
        let main = include_str!("main.rs");
        let page = include_str!("../../../docs/ui-parity-gaps.md");
        let mut missing: Vec<String> = Vec::new();
        let mut at = 0usize;
        while let Some(found) = go[at..].find("case \"") {
            let start = at + found + "case \"".len();
            let rest = &go[start..];
            let Some(end) = rest.find('"') else { break };
            let name = &rest[..end];
            at = start + end;
            if name.is_empty() || !name.chars().all(|c| c.is_alphanumeric() || c == '_') {
                continue;
            }
            // `hello` is the handshake, not a command: the sidecar answers it and also emits
            // it as an event when the pipe opens, so the client has never needed to ask.
            if name == "hello" {
                continue;
            }
            // The page writes commands in backticks and the loop writes them in quotes, so
            // both count as named.
            let quoted = format!("\"{}\"", name);
            let ticked = format!("`{}`", name);
            if !main.contains(&quoted) && !page.contains(&quoted) && !page.contains(&ticked) {
                missing.push(name.to_string());
            }
        }
        missing.sort();
        missing.dedup();
        assert!(
            missing.is_empty(),
            "sidecar commands neither sent nor listed: {:?}",
            missing
        );
    }

    // The coverage page says the three greps that produced it will catch drift. This is the
    // first of them as a test: every `fn draw_` in `ui.rs` is a surface, and a surface with no
    // row on the page is a screen nobody has said what it is for.
    #[test]
    fn every_surface_has_a_coverage_row() {
        let page = include_str!("../../../docs/ui-coverage.md");
        let ui = include_str!("../../oblak-tui/src/ui.rs");
        let production = ui.split("mod tests").next().unwrap_or_default();
        let mut missing: Vec<String> = Vec::new();
        let mut at = 0usize;
        while let Some(found) = production[at..].find("fn draw_") {
            let start = at + found + "fn ".len();
            let rest = &production[start..];
            let end = rest
                .find(|c: char| !(c.is_alphanumeric() || c == '_'))
                .unwrap_or(rest.len());
            let name = &rest[..end];
            at = start + end;
            if !page.contains(&format!("`{}`", name)) {
                missing.push(name.to_string());
            }
        }
        missing.sort();
        missing.dedup();
        assert!(
            missing.is_empty(),
            "surfaces with no coverage row: {:?}",
            missing
        );
    }

    // The key audit says a test walks the keymap's own source and fails when a bound key has
    // no row there. This is that test: a key cannot arrive unlisted, which is the whole point
    // of the page, and the claim in `key-audit.md` is only true while this runs.
    #[test]
    fn every_bound_key_has_an_audit_row() {
        let audit = include_str!("../../../docs/key-audit.md");
        let keymap = include_str!("../../oblak-tui/src/keymap.rs");
        let production = keymap.split("mod tests").next().unwrap_or_default();
        let mut missing: Vec<String> = Vec::new();
        let mut at = 0usize;
        while let Some(found) = production[at..].find("KeyCode::Char('") {
            let start = at + found + "KeyCode::Char('".len();
            let rest = &production[start..];
            let Some(end) = rest.find('\'') else { break };
            let ch = &rest[..end];
            at = start + end;
            if ch.chars().count() != 1 {
                continue;
            }
            // The space key is written `Space` in the page, because a row of a table cannot
            // hold a blank one.
            let name = if ch == " " {
                "Space".to_string()
            } else {
                ch.to_string()
            };
            let row = format!("| `{}` |", name);
            if !audit.contains(&row) {
                missing.push(ch.to_string());
            }
        }
        missing.sort();
        missing.dedup();
        assert!(
            missing.is_empty(),
            "bound keys with no audit row: {:?}",
            missing
        );
    }

    // The parity page lists what the client never sends, and stays true in both directions: every
    // command on it is a real case in the sidecar, and none of them is named in the loop that
    // sends commands - so the day one is wired, this fails and the page has to change with it.
    #[test]
    fn the_parity_page_lists_what_the_client_never_sends() {
        let page = include_str!("../../../docs/ui-parity-gaps.md");
        let go = include_str!("../../../sidecar/ipc.go");
        let main = include_str!("main.rs");
        let mut wrong: Vec<String> = Vec::new();
        for line in page.lines() {
            // Rows are `| `command` | ... |`, and a row may name more than one command. Only the
            // first cell is read: the other cells are prose, and a command named there is a
            // sentence about it, not a row.
            let trimmed = line.trim_start();
            if !trimmed.starts_with("| `") {
                continue;
            }
            let mut rest = trimmed
                .trim_start_matches('|')
                .split('|')
                .next()
                .unwrap_or("");
            while let Some(at) = rest.find('`') {
                rest = &rest[at + 1..];
                let Some(end) = rest.find('`') else { break };
                let name = &rest[..end];
                rest = &rest[end + 1..];
                if name.is_empty() {
                    continue;
                }
                if !go.contains(&format!("\"{}\"", name)) {
                    wrong.push(format!("{} is not a sidecar command", name));
                } else if main.contains(&format!("\"{}\"", name)) {
                    wrong.push(format!("{} is sent by the client already", name));
                }
            }
        }
        assert!(
            wrong.is_empty(),
            "the parity page disagrees with the tree: {:?}",
            wrong
        );
    }

    // A row that is not open is marked up to the newest ts the sidebar reported for it, which
    // is the only ts the client has for a channel it is not holding messages for.
    #[test]
    fn a_sidebar_row_is_marked_read_up_to_its_latest() {
        let mut app = oblak_tui::fixture::app();
        let at = app.open_channel.expect("the fixture opens a channel");
        let other = (0..app.rows.len())
            .find(|i| *i != at)
            .expect("the fixture has more than one row");
        app.rows[other].latest = "9.9".to_string();
        let id = app.rows[other].id.clone();
        let args = mark_read_args(&app, &id).expect("a row with a latest ts");
        assert_eq!(args["ts"], serde_json::Value::String("9.9".to_string()));
        app.rows[other].latest = String::new();
        assert!(
            mark_read_args(&app, &id).is_err(),
            "no latest, nothing to send"
        );
    }

    // A respawned sidecar is told which channel was open, so the pane is not empty until the
    // person moves off it and back.
    #[test]
    fn a_respawn_asks_for_the_open_channel_again() {
        let mut app = oblak_tui::fixture::app();
        let at = app.open_channel.expect("the fixture opens a channel");
        let want = app.rows[at].id.clone();
        let args = reopen_args(&app).expect("an open channel is reopened");
        assert_eq!(args["channel_id"], serde_json::Value::String(want));
        app.open_channel = None;
        assert!(
            reopen_args(&app).is_none(),
            "nothing open, nothing to reopen"
        );
    }

    // The draft clock keeps its timer across frames: the loop shadowed the binding, so every
    // frame started the two seconds again and a cloud draft was never written after the last
    // keystroke (review-log 559).
    #[test]
    fn the_draft_clock_keeps_its_timer_across_frames() {
        let start = std::time::Instant::now();
        let mut since = None;
        let mut fired = 0;
        for step in 1..=4u32 {
            let now = start + std::time::Duration::from_millis(900 * step as u64);
            let (next, due) = draft_clock(true, since, now);
            since = next;
            if due {
                fired += 1;
            }
        }
        assert_eq!(
            fired, 1,
            "two seconds of quiet writes once: not never, and not once a frame"
        );
    }

    // The rule is the same whatever the fixture holds: a channel that is not open has no ts
    // held for it, so it is refused rather than sent with someone else's ts; the open channel
    // sends the newest ts it holds.
    #[test]
    fn mark_read_needs_an_open_channel_and_a_ts() {
        let app = oblak_tui::fixture::app();
        assert!(mark_read_args(&app, "C-not-open").is_err());
        let at = app.open_channel.expect("the fixture opens a channel");
        let id = app.rows[at].id.clone();
        match app.messages().iter().map(|m| m.ts.clone()).max() {
            Some(ts) => {
                let args = mark_read_args(&app, &id).expect("the open channel with messages");
                assert_eq!(args["ts"], serde_json::Value::String(ts));
                assert_eq!(args["channel_id"], serde_json::Value::String(id));
            }
            None => assert!(mark_read_args(&app, &id).is_err()),
        }
    }
}

/// Put text on the desktop's clipboard. A terminal client cannot set the clipboard
/// itself, so this is `cmd /C clip` with the text on stdin - the same route a saved file
/// takes to its opener.
fn copy(text: &str) -> std::io::Result<()> {
    use std::io::Write;
    let mut child = std::process::Command::new("cmd")
        .args(["/C", "clip"])
        .stdin(std::process::Stdio::piped())
        .spawn()?;
    if let Some(mut pipe) = child.stdin.take() {
        pipe.write_all(text.as_bytes())?;
    }
    child.wait()?;
    Ok(())
}

/// Ask for the thumbnail of the picture being read, and decode it when it lands.
///
/// The sidecar is the only thing that can turn a thumbnail url into bytes (the url needs the
/// session cookie), so the file is written to the cache directory and decoded from there.
/// A file Slack has no thumbnail for is recorded as empty and not asked for again.
fn preview_step(app: &mut oblak_tui::App, conn: Option<&mut ipc::Ipc>) {
    if !app.previews_on() {
        return;
    }
    let Some(ts) = app.expanded.clone() else {
        return;
    };
    let Some(message) = app.messages().iter().find(|m| m.ts == ts).cloned() else {
        return;
    };
    let Some((file_id, _name)) = app.image_file(&message) else {
        return;
    };
    let (cols, rows) = (oblak_tui::app::PREVIEW_COLS, oblak_tui::app::PREVIEW_ROWS);
    if app.previews.peek(&file_id, cols, rows).is_some() {
        return;
    }
    match app.thumb_path(&file_id).map(|p| p.to_string()) {
        Some(path) if !path.is_empty() => {
            if let Some(picture) = oblak_tui::preview::read(std::path::Path::new(&path), cols, rows)
            {
                app.previews.set_budget(app.preview_budget());
                app.previews.put(&file_id, cols, rows, picture);
            }
        }
        Some(_) => {}
        None => {
            if app.thumb_asks.iter().any(|(_, id)| id == &file_id) {
                return;
            }
            let Some(c) = conn else { return };
            let mut dir = std::env::temp_dir();
            dir.push("oblak");
            dir.push("thumbs");
            let _ = std::fs::create_dir_all(&dir);
            dir.push(format!("{}.png", file_id));
            if let Ok(id) = c.send(
                "save_thumb",
                serde_json::json!({
                    "team_id": app.team_id,
                    "file_id": file_id,
                    "path": dir.to_string_lossy(),
                }),
            ) {
                app.thumb_asks.push((id, file_id));
            }
        }
    }
}

/// Where the settings file lives: beside the sidecar's session directory, which is the one
/// place this client is allowed to keep anything.
fn ui_state_path() -> std::path::PathBuf {
    let base = std::env::var("LOCALAPPDATA")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|_| std::path::PathBuf::from("."));
    base.join("oblak").join("ui_state.json")
}

/// `--size WxH`, as the harness reads it. Anything that is not two numbers is 200x60, which is the size
/// 9.1's budgets name, and a harness that silently measured a different size would be worse than one
/// that refused (review-log 661).
fn parse_size(spec: &str) -> (u16, u16) {
    let (w, h) = spec.split_once('x').unwrap_or(("200", "60"));
    let w = w.trim().parse::<u16>().unwrap_or(200).max(1);
    let h = h.trim().parse::<u16>().unwrap_or(60).max(1);
    (w, h)
}

/// 9.3's line: what the keys cost, from the key being taken to the frame that answered it drawn and
/// flushed. `None` when no key was measured, because `keys=0` reads like a result and is not one.
fn key_summary(samples: &[f32]) -> Option<String> {
    if samples.is_empty() {
        return None;
    }
    let mut sorted = samples.to_vec();
    sorted.sort_by(|a, b| a.total_cmp(b));
    let pick = |p: f64| sorted[((sorted.len() as f64 - 1.0) * p).round() as usize];
    Some(format!(
        "keys={} p50={:.3}ms p99={:.3}ms max={:.3}ms",
        sorted.len(),
        pick(0.50),
        pick(0.99),
        sorted[sorted.len() - 1]
    ))
}

/// One key from a `--keys` token: `ctrl+o`, `enter`, `esc`, `backspace`, `up`,
/// `down`, `tab`, or a single character.
fn key_event(tok: &str) -> Option<KeyEvent> {
    // A token is `modifier+modifier+key` or a bare key: `ctrl+shift+d`, `alt+up`, `esc`. The last
    // segment is the key and everything before it is a modifier, so the screen the spec reaches
    // with two of them - diagnostics, the browser alias - can be pressed on the built exe. An
    // unknown modifier is a token this cannot press, not a key that quietly does nothing.
    let mut mods = KeyModifiers::NONE;
    let mut parts: Vec<&str> = tok.split('+').collect();
    let name = parts.pop()?;
    for part in parts {
        mods |= match part {
            "ctrl" => KeyModifiers::CONTROL,
            "shift" => KeyModifiers::SHIFT,
            "alt" => KeyModifiers::ALT,
            _ => return None,
        };
    }
    let code = match name {
        "enter" => KeyCode::Enter,
        "esc" => KeyCode::Esc,
        "tab" => KeyCode::Tab,
        "backspace" => KeyCode::Backspace,
        "up" => KeyCode::Up,
        "down" => KeyCode::Down,
        "left" => KeyCode::Left,
        "right" => KeyCode::Right,
        "space" => KeyCode::Char(' '),
        // A comma is a key of its own: `--keys` splits its list on commas, so the
        // settings key could not be pressed on the built exe without a name for it.
        "comma" => KeyCode::Char(','),
        other => {
            let mut it = other.chars();
            match (it.next(), it.next()) {
                (Some(c), None) => {
                    // A terminal sends shift+d as `D`, so a shift token has to as well: `--keys
                    // "ctrl+shift+d"` used to arrive as a lowercase `d`, which no arm matched, so
                    // the diagnostics pane the coverage page says was photographed could not be
                    // opened from the exe at all (review-log 522).
                    let c = if mods.contains(KeyModifiers::SHIFT) && c.is_ascii_lowercase() {
                        c.to_ascii_uppercase()
                    } else {
                        c
                    };
                    KeyCode::Char(c)
                }
                _ => return None,
            }
        }
    };
    Some(KeyEvent::new(code, mods))
}

/// The whole frame drawn `frames` times into a test backend, with each draw timed. One warm
/// frame first: the first draw allocates the buffers, and a p99 that includes it measures
/// startup rather than painting. Returns the samples in milliseconds, sorted, with the size
/// they were drawn at.
fn frame_samples(frames: usize, size: &str, app: &oblak_tui::App) -> (Vec<f64>, u16, u16) {
    let (w, h) = size
        .split_once('x')
        .and_then(|(w, h)| Some((w.parse::<u16>().ok()?, h.parse::<u16>().ok()?)))
        .unwrap_or((200, 60));
    let backend = ratatui::backend::TestBackend::new(w, h);
    let mut terminal = match ratatui::Terminal::new(backend) {
        Ok(t) => t,
        Err(_) => return (Vec::new(), w, h),
    };
    let _ = terminal.draw(|f| ui::draw(f, app));
    let mut samples: Vec<f64> = Vec::with_capacity(frames);
    for _ in 0..frames {
        let start = std::time::Instant::now();
        let _ = terminal.draw(|f| ui::draw(f, app));
        samples.push(start.elapsed().as_secs_f64() * 1000.0);
    }
    samples.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    (samples, w, h)
}

/// The frame as styled runs, one line per run: `row<TAB>col<TAB>fg<TAB>bg<TAB>text`. A screenshot
/// has to come from the cells the client drew, because the colours are the theme and a text dump
/// loses them (review-log 682).
fn dump_cells(size: &str, path: &str, app: &oblak_tui::App) -> std::io::Result<()> {
    let (w, h) = size
        .split_once('x')
        .and_then(|(w, h)| Some((w.parse::<u16>().ok()?, h.parse::<u16>().ok()?)))
        .unwrap_or((150, 40));
    let backend = ratatui::backend::TestBackend::new(w, h);
    let mut terminal = ratatui::Terminal::new(backend).map_err(std::io::Error::other)?;
    terminal
        .draw(|f| ui::draw(f, app))
        .map_err(std::io::Error::other)?;
    let buf = terminal.backend().buffer().clone();
    let mut out = String::new();
    for y in 0..h {
        let mut x = 0;
        while x < w {
            let cell = &buf[(x, y)];
            let (fg, bg) = (cell.fg, cell.bg);
            let mut text = String::new();
            let mut xx = x;
            while xx < w {
                let c = &buf[(xx, y)];
                if c.fg != fg || c.bg != bg {
                    break;
                }
                text.push_str(c.symbol());
                xx += 1;
            }
            out.push_str(&format!(
                "{}\t{}\t{}\t{}\t{}\n",
                y,
                x,
                hex_colour(fg),
                hex_colour(bg),
                text
            ));
            x = xx;
        }
    }
    std::fs::write(path, out)
}

/// A colour as `#rrggbb`, `i<N>` for an ANSI index (the client draws in the terminal's own 256
/// colours, which is what a terminal theme can recolour), or `-` for a colour nobody set - the
/// renderer fills that from the palette it knows rather than guessing black.
fn hex_colour(c: ratatui::style::Color) -> String {
    match c {
        ratatui::style::Color::Rgb(r, g, b) => format!("#{:02x}{:02x}{:02x}", r, g, b),
        ratatui::style::Color::Indexed(n) => format!("i{}", n),
        _ => "-".to_string(),
    }
}

fn dump_frame(size: &str, app: &oblak_tui::App) -> std::io::Result<()> {
    let (w, h) = size
        .split_once('x')
        .and_then(|(w, h)| Some((w.parse::<u16>().ok()?, h.parse::<u16>().ok()?)))
        .unwrap_or((100, 30));
    let backend = ratatui::backend::TestBackend::new(w, h);
    let mut terminal = ratatui::Terminal::new(backend).map_err(std::io::Error::other)?;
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

/// Whether a line off the wire is the answer to the command `--ask` sent.
///
/// Two things arrive before the answer and neither is one. A sidecar opens with its own `hello`
/// event, and the client's own `start` sends a `hello` of its own, whose *reply* carries the
/// protocol and the version - so "any reply" is not the rule either. Review-log 302 fixed the
/// first and this fixes the second: `--ask prefs` printed `{"protocol":1,"sidecar":"0.1.0"}` for
/// every command, which is exactly the kind of plausible-looking answer this tool exists to
/// avoid.
fn is_the_answer(line: &oblak_protocol::Line, id: u64) -> bool {
    match line {
        oblak_protocol::Line::Reply(reply) => reply.id == id,
        _ => false,
    }
}

/// One command to a real sidecar, one reply printed, then out. This is a tool for a person
/// with a live session, not a feature of the client: it takes the arguments as JSON so the
/// caller says exactly what is sent, and it prints the reply as JSON so nothing is lost in
/// translation.
///
/// The wait is a spin with `yield_now` rather than a sleep on purpose: `test_no_timers`
/// forbids a `sleep(` anywhere in these crates outside a test module, and a debug flag is not
/// a good enough reason to weaken a rule about the frame loop.
fn ask_once(cmd: &str, payload: serde_json::Value, path: &str) -> std::io::Result<()> {
    let mut side = sidecar::Sidecar::new(path.to_string());
    if let Err(e) = side.start() {
        eprintln!("no sidecar at {}: {}", path, e);
        return Ok(());
    }
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(25);
    let mut sent = false;
    // The id the command was sent with, kept outside the loop: the answer arrives on a later
    // turn of it, and an id declared inside would be zero by then and match nothing.
    let mut wanted = 0u64;
    while std::time::Instant::now() < deadline {
        let Some(c) = side.ipc() else {
            std::thread::yield_now();
            continue;
        };
        if !sent {
            match c.send(cmd, payload.clone()) {
                Ok(id) => wanted = id,
                Err(_) => {
                    eprintln!("the sidecar would not take {}", cmd);
                    return Ok(());
                }
            }
            sent = true;
        }
        match c.next() {
            crate::ipc::Drain::Line(line) => {
                // The answer is the first *reply*. A sidecar opens with its own greeting -
                // a `hello` event - and printing that instead would answer a question
                // nobody asked, which is exactly what this tool exists to avoid.
                if is_the_answer(&line, wanted) {
                    if let Ok(text) = serde_json::to_string(&line) {
                        println!("{}", text);
                    }
                    return Ok(());
                }
            }
            crate::ipc::Drain::Closed => {
                eprintln!("the sidecar closed the pipe before answering {}", cmd);
                return Ok(());
            }
            _ => std::thread::yield_now(),
        }
    }
    eprintln!("no reply to {} within 25s", cmd);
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

#[cfg(test)]
mod answers {
    use super::*;

    fn pool() -> Vec<(String, oblak_protocol::Line)> {
        answers_from_str(
            r#"{"action":"OpenThread","reply":{"kind":"reply","id":1,"ok":true,"data":{"channel_id":"C2","root_ts":"1.0","replies":[{"ts":"1.0","user_id":"alice","text":"root"}],"participants":["alice"],"next_cursor":""}}}"#,
            "test",
        )
    }

    // A key's action is answered from the pool, and only by the lines naming that action. The
    // thread pane, the person card, activity and the channel info rows are all behind an ask that
    // a `--fake` dump has no sidecar to answer, which is why they had no photograph until this
    // harness existed (review-log 354).
    #[test]
    fn an_action_is_answered_by_the_lines_that_name_it() {
        let answers = pool();
        let mut app = oblak_tui::App::new("x");
        let none = answer_action(&mut app, &Action::Pins, &answers);
        assert_eq!(
            none, 0,
            "an action nobody wrote a reply for changes nothing"
        );
        assert!(!app.thread_open);
        // The client asks before a page can arrive, so the test says so: a page nobody asked for is
        // dropped (review-log 677).
        app.thread_asked = Some("1.0".into());
        let one = answer_action(
            &mut app,
            &Action::OpenThread("C2".into(), "1.0".into()),
            &answers,
        );
        assert_eq!(one, 1);
        assert!(app.thread_open, "the thread pane is filled by the answer");
        assert_eq!(app.thread_root.as_deref(), Some("1.0"));
    }

    // Two channels can hold different pages in one file, and the line that names the channel is the
    // one that answers: without that, every open got the same page and a switch back to a held
    // channel could not be told from a first open (review-log 668).
    #[test]
    fn a_channel_keyed_reply_answers_only_its_channel() {
        let answers = answers_from_str(
            r#"{"action":"OpenChannel:C1","reply":{"kind":"reply","id":1,"ok":true,"data":{"channel":{"id":"C1","topic":"the C1 page"},"messages":[{"ts":"1.0","text":"in pxl"}]}}}
{"action":"OpenChannel:C2","reply":{"kind":"reply","id":2,"ok":true,"data":{"channel":{"id":"C2","topic":"the C2 page"},"messages":[{"ts":"2.0","text":"in general"},{"ts":"3.0","text":"second"}]}}}
{"action":"OpenChannel","reply":{"kind":"reply","id":3,"ok":true,"data":{"channel":{"id":"C9","topic":"the plain page"},"messages":[{"ts":"4.0","text":"the plain line"}]}}}"#,
            "test",
        );
        let mut app = oblak_tui::App::new("x");
        assert_eq!(
            answer_action(&mut app, &Action::OpenChannel("C1".into()), &answers),
            1,
            "only the line naming C1 answers C1, not C2 and not the plain line"
        );
        assert_eq!(
            app.head_topic, "the C1 page",
            "the page that landed is the one naming C1, not the plain line"
        );
        assert_eq!(
            answer_action(&mut app, &Action::OpenChannel("C2".into()), &answers),
            1,
            "and the C2 line answers C2"
        );
        assert_eq!(app.head_topic, "the C2 page");
        // A channel with no line of its own still gets the plain one, which is what keeps a
        // single-channel file working.
        assert_eq!(
            answer_action(&mut app, &Action::OpenChannel("C7".into()), &answers),
            1,
            "a channel nobody named falls back to the plain line"
        );
    }

    // The variant name is what the file keys on, so a tuple action must not come out as
    // `OpenThread("C2"`.
    #[test]
    fn the_action_name_is_the_variant() {
        assert_eq!(action_name(&Action::Pins), "Pins");
        assert_eq!(
            action_name(&Action::OpenThread("C2".into(), "1.0".into())),
            "OpenThread"
        );
    }

    // A line that is not a reply costs itself and not the file beside it.
    #[test]
    fn a_bad_line_costs_itself() {
        let parsed = answers_from_str(
            "not json\n{\"action\":\"Pins\",\"reply\":{\"kind\":\"reply\",\"id\":1,\"ok\":true,\"data\":{}}}",
            "test",
        );
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].0, "Pins");
    }
}
