//! Slack's own colours, as a terminal palette. See docs/ui-spec.md 4.2.

use ratatui::style::Color;

pub const GROUND: Color = Color::Rgb(0x1a, 0x1d, 0x21);
pub const PANEL: Color = Color::Rgb(0x22, 0x25, 0x29);
pub const RAISED: Color = Color::Rgb(0x2c, 0x2d, 0x30);
pub const LINE: Color = Color::Rgb(0x35, 0x37, 0x3b);
pub const TEXT: Color = Color::Rgb(0xd1, 0xd2, 0xd3);
pub const DIM: Color = Color::Rgb(0x9b, 0x9c, 0x9e);
pub const FAINT: Color = Color::Rgb(0x6b, 0x6d, 0x70);
pub const ACCENT: Color = Color::Rgb(0x36, 0xc5, 0xf0);
pub const MENTION: Color = Color::Rgb(0xe0, 0x1e, 0x5a);
pub const OK: Color = Color::Rgb(0x2e, 0xb6, 0x7d);
pub const WARN: Color = Color::Rgb(0xec, 0xb2, 0x2e);
pub const DANGER: Color = Color::Rgb(0xe0, 0x1e, 0x5a);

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
    pub const COLLAPSED: &str = "▸";
    pub const EXPANDED: &str = "▾";
    pub const MUTED: &str = "⌦";
    pub const PINNED: &str = "⚑";
    pub const SYNCING: &str = "⟳";
    pub const FAILED: &str = "✕";
    pub const WARN: &str = "⚠";
}
