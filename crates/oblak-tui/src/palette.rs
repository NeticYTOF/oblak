//! Slack's own colours, as a terminal palette. See docs/ui-spec.md 4.2.

use crate::looks::Look;
use ratatui::style::Color;
use std::sync::atomic::{AtomicU8, Ordering};

/// One theme's colours. Two of these exist and nothing else reads a colour directly, so
/// the settings list can change the whole screen by choosing one.
#[derive(Clone, Copy)]
pub struct Palette {
    pub ground: Color,
    pub panel: Color,
    pub raised: Color,
    pub line: Color,
    pub text: Color,
    pub dim: Color,
    pub faint: Color,
    pub accent: Color,
    pub mention: Color,
    pub ok: Color,
    pub warn: Color,
    pub danger: Color,
}

/// Slack's dark theme, the default.
pub const DARK: Palette = Palette {
    ground: Color::Rgb(0x1a, 0x1d, 0x21),
    panel: Color::Rgb(0x22, 0x25, 0x29),
    raised: Color::Rgb(0x2c, 0x2d, 0x30),
    line: Color::Rgb(0x35, 0x37, 0x3b),
    text: Color::Rgb(0xd1, 0xd2, 0xd3),
    dim: Color::Rgb(0x9b, 0x9c, 0x9e),
    faint: Color::Rgb(0x6b, 0x6d, 0x70),
    accent: Color::Rgb(0x36, 0xc5, 0xf0),
    mention: Color::Rgb(0xe0, 0x1e, 0x5a),
    ok: Color::Rgb(0x2e, 0xb6, 0x7d),
    warn: Color::Rgb(0xec, 0xb2, 0x2e),
    danger: Color::Rgb(0xe0, 0x1e, 0x5a),
};

/// Slack's light theme. Not a filter over the dark one: every value is Slack's own light
/// grey, because an inverted palette reads as a different app.
pub const LIGHT: Palette = Palette {
    ground: Color::Rgb(0xff, 0xff, 0xff),
    panel: Color::Rgb(0xf8, 0xf8, 0xf8),
    raised: Color::Rgb(0xeb, 0xea, 0xeb),
    line: Color::Rgb(0xdd, 0xdd, 0xdd),
    text: Color::Rgb(0x1d, 0x1c, 0x1d),
    dim: Color::Rgb(0x61, 0x60, 0x61),
    faint: Color::Rgb(0x86, 0x86, 0x86),
    accent: Color::Rgb(0x12, 0x64, 0xa3),
    mention: Color::Rgb(0xe0, 0x1e, 0x5a),
    ok: Color::Rgb(0x2b, 0xac, 0x76),
    warn: Color::Rgb(0xe8, 0xa1, 0x00),
    danger: Color::Rgb(0xe0, 0x1e, 0x5a),
};

/// The theme in force. One word, read on every colour ask: a draw asks for a colour tens of
/// times a frame, and an atomic load is cheaper than threading a palette through every
/// drawing function in the file.
static THEME: AtomicU8 = AtomicU8::new(0);

/// The two built-in palettes, which the settings row cycles first. The looks come after them,
/// so a value of `THEME` past the end of this list is a place in `Look::ALL`.
pub const THEMES: [&str; 2] = ["slack dark", "slack light"];

/// Choose a theme by name. An unknown name is dark rather than nothing: a settings file
/// edited by hand must never leave the screen colourless.
pub fn set_theme(name: &str) {
    let i = THEMES.iter().position(|t| *t == name).unwrap_or(0);
    THEME.store(i as u8, Ordering::Relaxed);
}

/// Tests that change the theme take turns. The theme is one global read on every colour
/// ask, so two tests running at once flip the colours under each other: the suite went red
/// on a theme assertion for a reason that had nothing to do with the code (267). Nothing
/// in production takes this lock.
#[cfg(test)]
pub mod test_lock {
    use std::sync::{Mutex, MutexGuard, OnceLock};

    pub fn take() -> MutexGuard<'static, ()> {
        static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
        LOCK.get_or_init(|| Mutex::new(()))
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

/// The name at a place in the settings row's ring: the two built-in palettes, then every look,
/// then round to the first again.
fn name_at(at: usize) -> &'static str {
    let at = at % (THEMES.len() + Look::ALL.len());
    match at.checked_sub(THEMES.len()) {
        Some(look) => Look::ALL[look].name(),
        None => THEMES[at],
    }
}

/// The theme in force, by name.
pub fn theme_name() -> &'static str {
    name_at(THEME.load(Ordering::Relaxed) as usize)
}

/// The name after the one in force, which is what the settings row changes to.
pub fn next_theme() -> &'static str {
    name_at(THEME.load(Ordering::Relaxed) as usize + 1)
}

/// A palette made from a look, when one is worn. Nothing here is a look's own business:
/// a look says which of its colours is the paper, the text and the accent, and this is
/// the mapping the rest of the drawing already speaks.
static LOOKED: std::sync::RwLock<Option<Palette>> = std::sync::RwLock::new(None);

/// Wear a theme from `looks.rs`. The panels become the paper the terminal was asked to be,
/// which is what lets the scenery show through them.
pub fn wear(theme: &crate::theme::Theme) {
    use crate::theme::Token;
    // no look names a colour for `raised`, and the paper in its place hid every selected row, open
    // channel and box. `near` is the theme's own tone for the row the cursor is on.
    let raised = match theme.color(Token::SurfaceAlt) {
        Color::Reset => theme.near(),
        chosen => chosen,
    };
    let worn = Palette {
        ground: theme.paper(),
        panel: theme.ground(Token::Surface),
        raised,
        line: theme.color(Token::Border),
        text: theme.color(Token::Text),
        dim: theme.color(Token::Muted),
        faint: theme.color(Token::Faint),
        accent: theme.color(Token::Accent),
        mention: theme.color(Token::Accent),
        ok: theme.color(Token::Ok),
        warn: theme.color(Token::Warn),
        danger: theme.color(Token::Danger),
    };
    *LOOKED.write().unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(worn);
    // Which look and not only that there is one: with a bare flag here the settings row read
    // `slack light` whatever was worn. The looks are declared in the order `Look::ALL` lists them.
    THEME.store(THEMES.len() as u8 + theme.look() as u8, Ordering::Relaxed);
}

/// Whether a look is being worn, rather than one of the two built-in palettes.
pub fn wearing_look() -> bool {
    THEME.load(Ordering::Relaxed) as usize >= THEMES.len()
}

pub fn current() -> Palette {
    if wearing_look() {
        if let Ok(worn) = LOOKED.read() {
            if let Some(worn) = *worn {
                return worn;
            }
        }
    }
    match THEME.load(Ordering::Relaxed) {
        1 => LIGHT,
        _ => DARK,
    }
}

/// How many colours the terminal on the other end of the pipe can draw. The design is written in
/// RGB because that is what the colours are; a terminal that cannot draw 24-bit colour gets the
/// nearest colour it has, rather than escape codes it will print as text (review-log 381).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Depth {
    True,
    Ansi256,
    Ansi16,
}

static DEPTH: AtomicU8 = AtomicU8::new(0);

pub fn set_depth(d: Depth) {
    DEPTH.store(
        match d {
            Depth::True => 0,
            Depth::Ansi256 => 1,
            Depth::Ansi16 => 2,
        },
        Ordering::Relaxed,
    );
}

pub fn depth() -> Depth {
    match DEPTH.load(Ordering::Relaxed) {
        1 => Depth::Ansi256,
        2 => Depth::Ansi16,
        _ => Depth::True,
    }
}

/// What the environment says the terminal can draw. `OBLAK_COLOR` names the depth outright and wins;
/// a terminal that says 256 and does not say 24-bit gets 256; anything else gets 24-bit, which is
/// what a terminal that says nothing has been getting until now, so nobody's screen changes by
/// accident (review-log 381).
pub fn depth_for(forced: &str, colorterm: &str, term: &str) -> Depth {
    let forced = forced.trim().to_ascii_lowercase();
    match forced.as_str() {
        "24bit" | "truecolor" | "true" => return Depth::True,
        "256" | "ansi256" => return Depth::Ansi256,
        "16" | "ansi16" | "ansi" => return Depth::Ansi16,
        _ => {}
    }
    let colorterm = colorterm.to_ascii_lowercase();
    let term = term.to_ascii_lowercase();
    let says_true = colorterm.contains("truecolor")
        || colorterm.contains("24bit")
        || term.contains("truecolor")
        || term.contains("24bit")
        || term.contains("direct");
    if says_true {
        return Depth::True;
    }
    if term.contains("256") || colorterm.contains("256") {
        return Depth::Ansi256;
    }
    Depth::True
}

pub fn depth_from_env() -> Depth {
    depth_for(
        &std::env::var("OBLAK_COLOR").unwrap_or_default(),
        &std::env::var("COLORTERM").unwrap_or_default(),
        &std::env::var("TERM").unwrap_or_default(),
    )
}

/// The nearest colour this terminal can draw. Anything that is not an RGB value passes through: a
/// named colour or an index is already something every terminal understands.
fn fit(c: Color) -> Color {
    match (depth(), c) {
        (Depth::True, _) => c,
        (Depth::Ansi256, Color::Rgb(r, g, b)) => Color::Indexed(nearest_256(r, g, b)),
        (Depth::Ansi16, Color::Rgb(r, g, b)) => Color::Indexed(nearest_16(r, g, b)),
        (_, other) => other,
    }
}

/// A colour from a picture, through the same fallback as the palette: a preview on a 256-colour
/// terminal must not be the one thing on screen still asking for 24-bit colour (review-log 381).
pub fn rgb(r: u8, g: u8, b: u8) -> Color {
    fit(Color::Rgb(r, g, b))
}

const LEVELS: [u8; 6] = [0, 95, 135, 175, 215, 255];

fn dist(a: (u8, u8, u8), b: (u8, u8, u8)) -> i32 {
    let d = |x: u8, y: u8| (x as i32 - y as i32) * (x as i32 - y as i32);
    d(a.0, b.0) + d(a.1, b.1) + d(a.2, b.2)
}

/// The nearest of the 256-colour space's two halves: the 6x6x6 cube and the 24-step grey ramp. A
/// grey that only ever went through the cube comes out with a colour cast, which on a dark theme is
/// the whole screen (review-log 381).
fn nearest_256(r: u8, g: u8, b: u8) -> u8 {
    let step = |v: u8| -> usize {
        let mut best = 0usize;
        let mut best_d = i32::MAX;
        for (i, level) in LEVELS.iter().enumerate() {
            let d = (*level as i32 - v as i32).abs();
            if d < best_d {
                best_d = d;
                best = i;
            }
        }
        best
    };
    let (ri, gi, bi) = (step(r), step(g), step(b));
    let cube_rgb = (LEVELS[ri], LEVELS[gi], LEVELS[bi]);
    let cube = (16 + 36 * ri as i32 + 6 * gi as i32 + bi as i32) as u8;

    let avg = (r as i32 + g as i32 + b as i32) / 3;
    let grey_i = ((avg - 8).clamp(0, 230) + 5) / 10;
    let grey_level = (8 + 10 * grey_i) as u8;
    let grey_rgb = (grey_level, grey_level, grey_level);
    let grey = (232 + grey_i) as u8;

    if dist((r, g, b), grey_rgb) < dist((r, g, b), cube_rgb) {
        grey
    } else {
        cube
    }
}

/// The nearest of the sixteen colours every terminal has, from their standard RGB values.
fn nearest_16(r: u8, g: u8, b: u8) -> u8 {
    const SIXTEEN: [(u8, u8, u8); 16] = [
        (0x00, 0x00, 0x00),
        (0x80, 0x00, 0x00),
        (0x00, 0x80, 0x00),
        (0x80, 0x80, 0x00),
        (0x00, 0x00, 0x80),
        (0x80, 0x00, 0x80),
        (0x00, 0x80, 0x80),
        (0xc0, 0xc0, 0xc0),
        (0x80, 0x80, 0x80),
        (0xff, 0x00, 0x00),
        (0x00, 0xff, 0x00),
        (0xff, 0xff, 0x00),
        (0x00, 0x00, 0xff),
        (0xff, 0x00, 0xff),
        (0x00, 0xff, 0xff),
        (0xff, 0xff, 0xff),
    ];
    let mut best = 0u8;
    let mut best_d = i32::MAX;
    for (i, c) in SIXTEEN.iter().enumerate() {
        let d = dist((r, g, b), *c);
        if d < best_d {
            best_d = d;
            best = i as u8;
        }
    }
    best
}

pub fn ground() -> Color {
    fit(current().ground)
}
pub fn panel() -> Color {
    fit(current().panel)
}
pub fn raised() -> Color {
    fit(current().raised)
}
pub fn line() -> Color {
    fit(current().line)
}
pub fn text() -> Color {
    fit(current().text)
}
pub fn dim() -> Color {
    fit(current().dim)
}
pub fn faint() -> Color {
    fit(current().faint)
}
pub fn accent() -> Color {
    fit(current().accent)
}
pub fn mention() -> Color {
    fit(current().mention)
}
pub fn ok() -> Color {
    fit(current().ok)
}
pub fn warn() -> Color {
    fit(current().warn)
}
pub fn danger() -> Color {
    fit(current().danger)
}

#[cfg(test)]
mod tests {
    use super::*;

    // The two themes are different screens, and a name nobody knows is dark rather than
    // nothing: a hand-edited settings file must not leave the screen colourless.
    #[test]
    fn a_theme_changes_the_colours_and_an_unknown_one_is_dark() {
        let _turn = test_lock::take();
        set_theme("slack light");
        assert_eq!(theme_name(), "slack light");
        assert_eq!(ground(), LIGHT.ground);
        assert_ne!(ground(), DARK.ground);
        set_theme("slack dark");
        assert_eq!(ground(), DARK.ground);
        set_theme("chartreuse");
        assert_eq!(theme_name(), "slack dark");
        assert_eq!(text(), DARK.text);
    }
    // a selected row is told from its neighbours by `raised` and its edge and nothing else, so a
    // look where `raised` is the paper has next to no selection to see.
    #[test]
    fn every_look_has_a_raised_that_is_not_its_paper() {
        let _turn = test_lock::take();
        for look in Look::ALL {
            wear(&crate::theme::Theme::of(look));
            assert_ne!(raised(), panel(), "{}", look.name());
            assert_ne!(raised(), ground(), "{}", look.name());
        }
        set_theme("slack dark");
    }

    // `line` is behind a code span, on a plain row and on a selected one, so it has to be neither of
    // their colours and has to leave the words readable.
    #[test]
    fn a_code_span_reads_on_both_rows_in_every_theme() {
        let _turn = test_lock::take();
        let check = |name: &str| {
            assert_ne!(line(), panel(), "{}", name);
            assert_ne!(line(), raised(), "{}", name);
            assert!(crate::paint::contrast(text(), line()) >= 4.5, "{}", name);
        };
        for name in THEMES {
            set_theme(name);
            check(name);
        }
        for look in Look::ALL {
            wear(&crate::theme::Theme::of(look));
            check(look.name());
        }
        set_theme("slack dark");
    }

    // The terminal's depth comes from what it says about itself, and an explicit `OBLAK_COLOR` wins
    // over all of it (review-log 381).
    #[test]
    fn the_depth_follows_the_terminal_and_the_override() {
        assert_eq!(depth_for("", "truecolor", "xterm-256color"), Depth::True);
        assert_eq!(depth_for("", "", "xterm-256color"), Depth::Ansi256);
        assert_eq!(depth_for("", "", "screen-256color"), Depth::Ansi256);
        assert_eq!(depth_for("", "", "xterm-direct"), Depth::True);
        // A terminal that says nothing keeps what it has always had.
        assert_eq!(depth_for("", "", ""), Depth::True);
        // The override is the last word, in either direction.
        assert_eq!(
            depth_for("256", "truecolor", "xterm-direct"),
            Depth::Ansi256
        );
        assert_eq!(depth_for("24bit", "", "xterm-256color"), Depth::True);
        assert_eq!(depth_for("16", "", ""), Depth::Ansi16);
    }

    // A grey stays grey on a 256-colour terminal: the grey ramp is half of that space, and a grey
    // pushed through the cube alone comes out with a colour cast over the whole screen
    // (review-log 381).
    #[test]
    fn a_grey_stays_grey_in_256_colours() {
        for (r, g, b) in [
            (0x1a, 0x1d, 0x21),
            (0x22, 0x25, 0x29),
            (0x9b, 0x9c, 0x9e),
            (0xd1, 0xd2, 0xd3),
        ] {
            let i = nearest_256(r, g, b);
            let back = if i >= 232 {
                let v = 8 + 10 * (i as i32 - 232);
                (v as u8, v as u8, v as u8)
            } else {
                let n = (i - 16) as usize;
                (LEVELS[n / 36], LEVELS[(n % 36) / 6], LEVELS[n % 6])
            };
            let d = dist((r, g, b), back);
            assert!(d < 400, "{:?} came back as {:?} ({})", (r, g, b), back, d);
        }
    }

    // Sixteen colours still pick a red for a red, and the palette asks for no 24-bit colour when the
    // terminal cannot draw one (review-log 381).
    #[test]
    fn sixteen_colours_pick_the_nearest_and_the_palette_obeys_the_depth() {
        let red = nearest_16(0xe0, 0x1e, 0x5a);
        assert!(red == 1 || red == 9, "red came back as {}", red);

        let _guard = test_lock::take();
        let before = depth();
        set_depth(Depth::Ansi256);
        assert!(
            matches!(text(), Color::Indexed(_)),
            "the palette asks for an index: {:?}",
            text()
        );
        assert!(matches!(rgb(0x36, 0xc5, 0xf0), Color::Indexed(_)));
        set_depth(Depth::True);
        assert!(matches!(text(), Color::Rgb(..)), "and for RGB when it can");
        set_depth(before);
    }
}

/// Glyphs allowed in chrome. Single width only; see ui-spec 4.3.
pub mod glyph {
    pub const ACTIVE: &str = "●";
    pub const AWAY: &str = "○";
    pub const DND: &str = "◌";
    pub const UNKNOWN: &str = "?";
    pub const CHANNEL: &str = "#";
    pub const PRIVATE: &str = "⌗";
    pub const PERSON: &str = "@";
    pub const GROUP_DM: &str = "⊞";
    pub const UNREAD: &str = "⊙";
    pub const DOT: &str = "•";
    pub const FOCUS: &str = "▌";
    /// Half a cell, filled from the top: the top pixel of a preview as the foreground and
    /// the bottom as the background, so two pixels fit in one character.
    pub const BLOCK: &str = "▀";
    pub const COLLAPSED: &str = "▸";
    pub const EXPANDED: &str = "▾";
    pub const MUTED: &str = "⌦";
    pub const PINNED: &str = "⚑";
    pub const SYNCING: &str = "⟳";
    pub const FAILED: &str = "✕";
    pub const WARN: &str = "⚠";
}
