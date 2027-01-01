//! oblak: Slack in a terminal.
//!
//! This binary owns the terminal, the event loop and the store. It talks to the
//! sidecar over stdin/stdout and never to Slack itself.

mod ipc;
mod kept;

use ipc::{Input, Ipc};
use oblak_tui::app::Effect;
use oblak_tui::theme::{self, Dissolve, Theme};
use oblak_tui::{App, Look, backdrop, fixture, handle, ui};
use ratatui::backend::CrosstermBackend;
use ratatui::crossterm::event::{self, Event, KeyEventKind, MouseButton, MouseEventKind};
use ratatui::crossterm::{execute, queue, terminal as term};
use std::hash::{BuildHasher, RandomState};
use std::io::Write;
use std::sync::mpsc::{Receiver, RecvTimeoutError, SyncSender};
use std::time::{Duration, Instant};

const HELP: &str = "\
oblak: slack in a terminal

  oblak                  open it. signing in is on its first screen
  oblak --demo           the same with a made-up workspace, nothing leaves this computer
  oblak --theme NAME     wear a theme for this run
  oblak --fixture        one still screen of made-up messages
  oblak --fake FILE      draw a file of protocol lines
  oblak --dump-frame WxH print one frame and leave
  oblak --sidecar PATH   the program that talks to slack, when it is not beside this one
  oblak translucent      add a see-through profile to Windows Terminal, --remove takes it away
";

fn main() -> std::io::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let has = |flag: &str| args.iter().any(|arg| arg == flag);
    if args.first().is_some_and(|a| a == "translucent") {
        return translucent(has("--remove"));
    }
    if has("--help") || has("-h") {
        print!("{HELP}");
        return Ok(());
    }
    let dumped = has("--dump-frame");
    let demo = has("--demo");
    let mut app = match arg_value(&args, "--fake") {
        Some(path) => app_from_fake(&path)?,
        None if has("--fixture") || dumped => fixture::app(),
        None => App::new("oblak"),
    };
    let still = dumped || has("--fixture") || has("--fake");
    let lot = RandomState::new().hash_one(0u8);
    let warnings = dress(&mut app, &args, if dumped { None } else { Some(lot) })?;
    if dumped {
        let size = arg_value(&args, "--dump-frame").unwrap_or_else(|| "100x30".into());
        return dump_frame(&size, &app);
    }

    let (tx, rx) = std::sync::mpsc::sync_channel(ipc::QUEUE_DEPTH);
    let mut wire = Wire { path: sidecar_path(&args), demo, still, tx, ipc: None, turn: 0 };
    // what is made up is not kept, and what is kept is not shown to it
    let mut kept = if demo || still { kept::Kept::nowhere() } else { kept::Kept::load(&mut app) };
    wire.start(&mut app);
    if let Some(warning) = warnings.into_iter().next() {
        app.status = warning;
    }

    app.arrange((lot >> 32) as usize % 1000);
    app.motion.set(app.theme.motion);
    ratatui::init();
    let out = std::io::BufWriter::with_capacity(256 * 1024, std::io::stdout());
    let mut terminal = ratatui::Terminal::new(CrosstermBackend::new(out))?;
    // a panic gives the terminal back as well as leaving does
    let loud = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |about| {
        give_back();
        loud(about);
    }));
    let result = execute!(
        std::io::stdout(),
        event::EnableMouseCapture,
        event::EnableBracketedPaste,
        event::EnableFocusChange
    )
    .and_then(|()| {
        listen(wire.tx.clone());
        run(&mut terminal, &mut app, &mut wire, &rx, &mut kept)
    });
    app.leave();
    // the terminal is about to be given back, so the status line is no use here
    if let Some(said) = kept.save(&app) {
        eprintln!("{said}");
    }
    give_back();
    ratatui::restore();
    result
}

/// The sidecar, and what it takes to start it again.
struct Wire {
    path: String,
    demo: bool,
    /// There is none, and there is not meant to be.
    still: bool,
    tx: SyncSender<Input>,
    ipc: Option<Ipc>,
    /// Which sidecar this is, so the last words of the one before are not taken for its.
    turn: u64,
}

impl Wire {
    fn start(&mut self, app: &mut App) {
        if self.still {
            app.status = "this is a picture of oblak. there is nobody on the other end".into();
            return;
        }
        self.turn += 1;
        self.ipc = None;
        match Ipc::spawn(&self.path, self.demo, self.turn, self.tx.clone()) {
            Ok(ipc) => {
                self.ipc = Some(ipc);
                app.begin();
            }
            Err(why) => app.cut_off(&format!("could not start {}: {why}", self.path)),
        }
    }

    /// Hand over what has been asked for.
    fn pump(&mut self, app: &mut App) {
        let Some(ipc) = &mut self.ipc else { return app.refuse() };
        for ask in std::mem::take(&mut app.outbox) {
            let id = ipc.send(ask.cmd, &ask.args);
            app.sent(id, ask);
        }
    }
}

/// Read the terminal from a thread of its own, so that one queue has everything
/// that can happen in it.
fn listen(tx: SyncSender<Input>) {
    std::thread::spawn(move || {
        while let Ok(event) = event::read() {
            if tx.send(Input::Term(event)).is_err() {
                return;
            }
        }
    });
}

fn give_back() {
    let _ = execute!(
        std::io::stdout(),
        event::DisableFocusChange,
        event::DisableBracketedPaste,
        event::DisableMouseCapture
    );
    backdrop::send(backdrop::GIVE_BACK);
}

/// Put a theme on: the one that was asked for, or the one that was kept, or, for
/// somebody who has kept none, a different one each time.
fn dress(app: &mut App, args: &[String], lot: Option<u64>) -> std::io::Result<Vec<String>> {
    let path = theme::default_path();
    let (mut worn, warnings) = path.as_deref().map(Theme::load).unwrap_or_default();
    if let Some(name) = arg_value(args, "--theme") {
        let look = Look::named(&name).ok_or_else(|| {
            let known = Look::ALL.map(Look::name).join(", ");
            std::io::Error::other(format!("there is no theme called {name}, there are {known}"))
        })?;
        worn.wear(look);
    } else if let Some(lot) = lot {
        worn.surprise(lot);
    }
    worn.fill |= backdrop::deaf_here();
    worn.coarse = !backdrop::fine_here();
    app.theme = worn;
    app.theme_path = path;
    Ok(warnings)
}

/// While something moves on its own there is a frame this often. A key does not
/// wait for it.
const FRAME: Duration = Duration::from_micros(16_667);
/// A terminal that cannot take that many is given fewer, but never fewer than this.
const SLOWEST: Duration = Duration::from_millis(50);
/// What the scenery is given in a terminal that is a page in an app. What a key does is
/// still drawn at once.
const PAGE: Duration = Duration::from_millis(66);
/// With nothing moving there is nothing to draw until something happens.
const STILL: Duration = Duration::from_secs(60);

/// A frame is thousands of small writes, which reach the terminal as one.
type Screen = ratatui::Terminal<CrosstermBackend<std::io::BufWriter<std::io::Stdout>>>;

/// Windows wakes a program up 64 times a second unless it is asked for better, which
/// is too coarse to wait for a frame with.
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

/// How long from one frame to the next, when one takes this long to make and to hand
/// over: a third of the time is left for everything else.
fn pace(cost: Duration) -> Duration {
    (cost * 3 / 2).clamp(FRAME, SLOWEST)
}

/// How often a draft that is not on disk is written, at most. The whole state file is
/// rewritten each time, so this is a throttle and not a debounce.
const DRAFT_EVERY: Duration = Duration::from_secs(3);

fn run(
    terminal: &mut Screen,
    app: &mut App,
    wire: &mut Wire,
    rx: &Receiver<Input>,
    kept: &mut kept::Kept,
) -> std::io::Result<()> {
    let mut worn = String::new();
    let mut title = String::new();
    let mut dissolve = Dissolve::default();
    let mut cost = Duration::ZERO;
    let mut due = Instant::now();
    let mut since_kept = Instant::now();
    let page = backdrop::page_here();
    fine_clock();
    while !app.quit {
        let started = Instant::now();
        app.tick();
        wire.pump(app);
        effects(app, wire, &mut title)?;
        queue!(terminal.backend_mut(), term::BeginSynchronizedUpdate)?;
        dissolve.during(app, |app| {
            let paper = backdrop::wear(&app.theme);
            if paper != worn {
                Write::flush(terminal.backend_mut())?;
                backdrop::send(&paper);
                worn = paper;
            }
            terminal.draw(|f| ui::draw(f, app)).map(|_| ())
        })?;
        execute!(terminal.backend_mut(), term::EndSynchronizedUpdate)?;
        // one slow frame is an accident and a row of them is a slow terminal
        cost = (cost * 7 + started.elapsed()) / 8;
        // the frame says which pictures it is missing, and which page comes next
        app.tick();
        wire.pump(app);

        // a window nobody is looking at stands still, and costs nothing
        let scenery = app.focused && app.theme.scenery && app.motion.on();
        let every = match () {
            () if dissolve.moving() || app.motion.wait() < FRAME => pace(cost).max(if page { FRAME * 2 } else { FRAME }),
            () if scenery => pace(cost).max(if page { PAGE } else { FRAME }),
            () => STILL,
        };
        // counted from when the last one was due and not from when it came, or every
        // wait that is a little long would make all of the rest late
        due = (due + every).max(started + every / 2).min(started + every);
        let wait = due.saturating_duration_since(Instant::now()).min(app.wait().unwrap_or(STILL));
        let first = match rx.recv_timeout(wait) {
            Ok(first) => first,
            Err(RecvTimeoutError::Timeout) => continue,
            Err(RecvTimeoutError::Disconnected) => return Ok(()),
        };
        // everything that is waiting is dealt with before the next frame
        let was = app.open_channel;
        for input in std::iter::once(first).chain(rx.try_iter().take(512)) {
            match input {
                Input::Term(event) => {
                    if matches!(event, Event::FocusLost) {
                        if let Some(said) = kept.save(app) {
                            app.status = said;
                        }
                    }
                    take(app, event);
                }
                Input::Line(turn, line) if turn == wire.turn => oblak_tui::apply_line(app, &line),
                Input::Gone(turn, why) if turn == wire.turn => {
                    wire.ipc = None;
                    app.cut_off(&format!("the sidecar stopped{why}. f5 starts it again"));
                }
                Input::Line(..) | Input::Gone(..) => {}
            }
        }
        if app.open_channel != was {
            if let Some(said) = kept.save(app) {
                app.status = said;
            }
        }
        // a draft is worth keeping and the whole file is written each time, so this is a
        // throttle at three seconds rather than a save per keystroke: the most a crash can
        // cost is what was typed in the last three seconds
        if since_kept.elapsed() >= DRAFT_EVERY && kept.drafts_differ(app) {
            if let Some(said) = kept.save(app) {
                app.status = said;
            }
            since_kept = Instant::now();
        }
    }
    Ok(())
}

/// What the terminal or the system does for us.
fn effects(app: &mut App, wire: &mut Wire, title: &mut String) -> std::io::Result<()> {
    let mut out = std::io::stdout();
    for effect in std::mem::take(&mut app.effects) {
        match effect {
            Effect::Open(url) => {
                if let Err(why) = open(&url) {
                    app.status = format!("could not open it: {why}");
                }
            }
            Effect::Copy(text) => write!(out, "{}", oblak_tui::text::clip(&text))?,
            Effect::Bell => write!(out, "\x07")?,
            Effect::Restart => {
                app.forget();
                wire.start(app);
                wire.pump(app);
            }
        }
    }
    let news = app.mention_total() + app.waiting_elsewhere().mention;
    let place = app.open_row().map(|row| format!("{} - ", row.title())).unwrap_or_default();
    let now = format!("{}{place}{}", if news > 0 { format!("({news}) ") } else { String::new() }, app.team);
    let now: String = now.chars().filter(|c| !c.is_control()).collect();
    if now != *title {
        execute!(out, term::SetTitle(&now))?;
        *title = now;
    }
    out.flush()
}

/// Hand a link to whatever opens links here. Only ever a web or mail address: the
/// interface lets nothing else through.
fn open(url: &str) -> std::io::Result<()> {
    let (program, first) = if cfg!(windows) {
        ("rundll32", Some("url.dll,FileProtocolHandler"))
    } else if cfg!(target_os = "macos") {
        ("open", None)
    } else {
        ("xdg-open", None)
    };
    let quiet = std::process::Stdio::null;
    std::process::Command::new(program).args(first).arg(url).stdin(quiet()).stdout(quiet()).stderr(quiet()).spawn().map(|_| ())
}

fn take(app: &mut App, event: Event) {
    match event {
        Event::Key(key) if key.kind != KeyEventKind::Release => handle(app, key),
        Event::Paste(text) => oblak_tui::paste(app, &text),
        Event::FocusGained => app.look(true),
        Event::FocusLost => app.look(false),
        Event::Mouse(mouse) => match mouse.kind {
            MouseEventKind::Down(MouseButton::Left) => oblak_tui::click(app, mouse.column, mouse.row),
            MouseEventKind::Down(MouseButton::Right) => oblak_tui::right_click(app, mouse.column, mouse.row),
            MouseEventKind::ScrollUp => oblak_tui::wheel(app, mouse.column, mouse.row, 3),
            MouseEventKind::ScrollDown => oblak_tui::wheel(app, mouse.column, mouse.row, -3),
            _ => {}
        },
        _ => {}
    }
}

/// Write, or take away, oblak's own see-through Windows Terminal profile. A
/// program cannot ask for a see-through window itself.
fn translucent(remove: bool) -> std::io::Result<()> {
    let path = backdrop::profile_path()
        .ok_or_else(|| std::io::Error::other("this is only for Windows Terminal, on Windows"))?;
    if remove {
        std::fs::remove_file(&path)?;
        println!("removed. restart Windows Terminal to see it go.");
        return Ok(());
    }
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder)?;
    }
    std::fs::write(&path, backdrop::profile(&std::env::current_exe()?.to_string_lossy()))?;
    println!("added a see-through profile called oblak: {}", path.display());
    println!("restart Windows Terminal and pick oblak from the menu beside the tabs.");
    println!("`oblak translucent --remove` takes it away.");
    Ok(())
}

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

/// Render one frame to stdout with ratatui's test backend, so a layout can be
/// checked without a terminal. `examples/look` does the same in colour.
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

const SIDECAR: &str = if cfg!(windows) { "oblak-sidecar.exe" } else { "oblak-sidecar" };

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
        let next_to = exe.with_file_name(SIDECAR);
        if next_to.exists() {
            return next_to.to_string_lossy().into_owned();
        }
    }
    SIDECAR.to_string()
}
