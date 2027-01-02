//! The terminal interface: state, palette, painting, keys.
//!
//! Nothing in this crate talks to Slack, reads a file or spawns a process. It
//! draws what it is given, and it is given `App`.

#[cfg(test)]
mod alloc_probe;
pub mod backdrop;
pub mod cards;
pub mod cloud;
pub mod complete;
pub mod draft;
pub mod emoji;
pub mod icons;
pub mod looks;
pub mod markup;
pub mod motion;
pub mod paint;
pub mod theme;
pub mod when;
pub mod app;
pub mod apply;
pub mod fixture;
pub mod imgcache;
pub mod keymap;
pub mod mrkdwn;
pub mod palette;
pub mod preview;
pub mod scenery;
pub mod rss;
pub mod text;
pub mod ui;

pub use app::App;
pub use apply::{apply_line, WAITING};
pub use keymap::{click, handle, right_click, wheel, Action};
pub use looks::Look;
