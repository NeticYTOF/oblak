//! The message as the UI needs it, and the two numbers that bound how much of it is held.
//!
//! This crate used to describe itself as the store: a `Store` holding a bounded window per
//! channel, with `ChannelWindow::insert` as the only way a message could get in. Nothing ever
//! called either of them. The lists the client draws live in `App` - `messages` and
//! `replies.messages` - and `apply.rs` has its own `insert` with a dedupe by `client_id` that
//! `ChannelWindow` never had. So the documented code was the dead one and the live code was the
//! undocumented one, and the two had already drifted.
//!
//! Both are gone as of section 34 of `docs/audits.md`, which is where the reasoning, the grep
//! that showed it, and the alternative are written down. Read that before adding a store back.
//!
//! What is left is what the client actually uses: the types a message and its pieces are made
//! of, and the two caps `docs/memory.md` rule 1 names. If a real store is ever worth having - one
//! window per channel, holding the dedupe and the caps in one place - that is a change to the
//! shape of the UI's state, and it waits until oblak has touched a real workspace. Section 34
//! says what it would take.
//!
//! There is no second copy of any message anywhere: a redraw reads the app's own lists.

pub mod message;

pub use message::{FileRef, Message, Reaction, Sending};

/// How many messages a channel holds before the oldest is let go.
pub const DEFAULT_CAP: usize = 200;
/// The most any channel may be asked to hold, whatever it is given.
pub const HARD_CAP: usize = 2000;
