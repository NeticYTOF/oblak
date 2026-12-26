//! Slack's own colours, as a terminal palette. See docs/ui-spec.md 4.2.

use ratatui::style::Color;
use std::sync::atomic::{AtomicU8, Ordering};

/// One theme's colours. Two of these exist and nothing else reads a colour directly, so
/// the settings list can change the whole screen by choosing one.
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

/// The theme names, in the order the settings row cycles them.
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

/// The theme in force, by name.
pub fn theme_name() -> &'static str {
    THEMES[(THEME.load(Ordering::Relaxed) as usize).min(THEMES.len() - 1)]
}

pub fn current() -> &'static Palette {
    match THEME.load(Ordering::Relaxed) {
        1 => &LIGHT,
        _ => &DARK,
    }
}

pub fn ground() -> Color {
    current().ground
}
pub fn panel() -> Color {
    current().panel
}
pub fn raised() -> Color {
    current().raised
}
pub fn line() -> Color {
    current().line
}
pub fn text() -> Color {
    current().text
}
pub fn dim() -> Color {
    current().dim
}
pub fn faint() -> Color {
    current().faint
}
pub fn accent() -> Color {
    current().accent
}
pub fn mention() -> Color {
    current().mention
}
pub fn ok() -> Color {
    current().ok
}
pub fn warn() -> Color {
    current().warn
}
pub fn danger() -> Color {
    current().danger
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
}

/// Glyphs allowed in chrome. Single width only; see ui-spec 4.3.
pub mod glyph {
    pub const ACTIVE: &str = "●";
    pub const AWAY: &str = "○";
    pub const DND: &str = "◌";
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
