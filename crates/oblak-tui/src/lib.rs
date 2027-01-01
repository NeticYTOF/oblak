//! The terminal interface: state, theme, painting, keys.
//!
//! Nothing in this crate talks to Slack or spawns a process, and the only file
//! it knows is the theme's. It draws what it is given, and it is given `App`.
//!
//! `looks`, `theme`, `scenery`, `motion`, `backdrop`, `icons`, `emoji` and
//! `paint` are janem's, brought over as they are. Keep them that way: a look
//! fixed in one of the two should be a copy away from being fixed in the other.

#![forbid(unsafe_code)]

pub mod app;
pub mod apply;
pub mod backdrop;
pub mod cards;
pub mod cloud;
pub mod complete;
pub mod draft;
pub mod emoji;
pub mod fixture;
pub mod icons;
pub mod keymap;
pub mod looks;
pub mod markup;
pub mod motion;
pub mod paint;
pub mod scenery;
pub mod text;
pub mod theme;
pub mod ui;
pub mod when;

pub use app::App;
pub use apply::apply_line;
pub use keymap::{click, handle, paste, right_click, wheel};
pub use looks::Look;
pub use theme::Theme;
