//! The terminal interface: state, palette, painting, keys.
//!
//! Nothing in this crate talks to Slack, reads a file or spawns a process. It
//! draws what it is given, and it is given `App`.

#[cfg(test)]
mod alloc_probe;
pub mod app;
pub mod apply;
pub mod emoji;
pub mod fixture;
pub mod imgcache;
pub mod keymap;
pub mod mrkdwn;
pub mod palette;
pub mod preview;
pub mod rss;
pub mod text;
pub mod ui;

pub use app::App;
pub use apply::apply_line;
pub use keymap::{handle, Action};
pub mod backdrop;
pub mod icons;
pub mod looks;
pub mod motion;
pub mod paint;
pub mod scenery;
pub mod theme;
pub use looks::Look;
pub use theme::Theme;
