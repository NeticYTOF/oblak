//! Keys and the mouse. Functions of the app and nothing else, so a test can
//! drive them. See ui-spec 8.
//!
//! What comes of a key is in the app: what is asked of the sidecar in its outbox,
//! and what is asked of the terminal in its effects.

use crate::app::{App, At, Focus, Hit, OverlayKind, Place, Scroll, Stop, Tab};
use crate::cards::{Do, Show, Then};
use crate::markup;
use oblak_protocol::SessionState;
use oblak_store::{Message, Sending};
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use serde_json::json;

/// How many lines a page key moves.
const PAGE: isize = 12;

/// The help overlay reads this, so it cannot say anything the code does not do
/// without somebody writing it here.
pub const HELP: &[(&str, &[(&str, &str)])] = &[
    (
        "anywhere",
        &[
            ("ctrl k", "jump to a channel or person"),
            ("ctrl f", "search messages"),
            ("ctrl p", "everything there is to do"),
            ("f4", "this channel: topic, members, pins"),
            ("ctrl b", "sidebar, and back"),
            ("alt 1 2 3", "home, DMs, activity"),
            ("alt \u{2191} \u{2193}", "next unread, either way"),
            ("alt \u{2190} \u{2192}", "back, and forward again"),
            ("f5", "fetch it all again"),
            ("f6", "the next workspace"),
            ("f2  ctrl t", "next theme, try them on"),
            ("f3", "scenery on or off"),
            ("f1", "this"),
            ("ctrl q", "quit"),
        ],
    ),
    (
        "writing",
        &[
            ("\u{23ce}", "send"),
            ("shift \u{23ce}  ctrl j", "new line"),
            ("alt \u{23ce}", "reply, and to the channel too"),
            ("@ # : /", "people, channels, emoji, commands"),
            ("+:tada:", "react to the last message"),
            ("ctrl o", "send a file"),
            ("ctrl \u{2191}", "change what you said last"),
            ("ctrl w  ctrl u", "delete a word, a line"),
            ("esc  \u{2191}", "to the messages"),
        ],
    ),
    (
        "messages",
        &[
            ("j k  g G", "down, up, first, last"),
            ("t  \u{23ce}", "open the thread"),
            ("r  1-9", "react, toggle one that is there"),
            ("e  d", "edit, delete"),
            ("y  l", "copy the text, the link"),
            ("s  R", "save for later, remind me"),
            ("f  p", "forward, pin"),
            ("u", "unread from here"),
            ("o", "open its links and files"),
            ("w", "who reacted"),
            (".", "all of these, in a menu"),
            ("\u{2190} \u{2192}", "the channel, the thread beside it"),
            ("esc", "close the thread, back to writing"),
        ],
    ),
    (
        "sidebar",
        &[
            ("\u{23ce}", "open, or fold a section"),
            ("m", "mark it read"),
            (".", "what can be done with it"),
        ],
    ),
];

pub fn handle(app: &mut App, key: KeyEvent) {
    let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
    let alt = key.modifiers.contains(KeyModifiers::ALT);
    // AltGr is reported as both, and it types a character
    let typed = ctrl == alt;
    let ctrl = ctrl && !alt;
    // a line that was said is there until the next key, unless it is about something that is
    // still going on: a retry behind a rate limit must not be wiped by a keystroke
    if !app.hold_status {
        app.status.clear();
    }

    match key.code {
        KeyCode::Char('q') if ctrl => {
            app.quit = true;
            return;
        }
        KeyCode::F(2) if app.overlay.is_none() => return app.next_look(),
        KeyCode::F(3) => return app.toggle_scenery(),
        _ => {}
    }
    if app.overlay.is_some() {
        return overlay_keys(app, key, typed);
    }
    match key.code {
        KeyCode::Char('k') if ctrl => app.open_overlay(OverlayKind::Switcher),
        KeyCode::Char('t') if ctrl => app.open_overlay(OverlayKind::Themes),
        KeyCode::Char('p') if ctrl => app.show_card(Show::Everything),
        KeyCode::Char('f') if ctrl => app.show_card(Show::Search),
        KeyCode::Char('o') if ctrl => app.run(Do::Write(Then::Upload)),
        KeyCode::F(1) => app.open_overlay(OverlayKind::Help),
        KeyCode::F(4) => channel_card(app),
        KeyCode::F(5) => refresh(app),
        KeyCode::F(6) => app.next_team(),
        KeyCode::Char('b') if ctrl => {
            app.focus = if app.focus == Focus::Sidebar { Focus::Composer } else { Focus::Sidebar };
        }
        KeyCode::Char(c @ '1'..='3') if alt && !typed => app.show(Tab::ALL[c as usize - '1' as usize]),
        KeyCode::Up if alt => next_unread(app, false),
        KeyCode::Down if alt => next_unread(app, true),
        KeyCode::Left if alt => app.retrace(true),
        KeyCode::Right if alt => app.retrace(false),
        KeyCode::PageUp => scroll(app, PAGE),
        KeyCode::PageDown => scroll(app, -PAGE),
        _ if app.sign_in.is_some() => sign_in_keys(app, key),
        _ => match app.focus {
            Focus::Sidebar => sidebar_keys(app, key),
            Focus::Main | Focus::Replies => main_keys(app, key, typed),
            Focus::Composer => composer_keys(app, key, typed),
        },
    }
}

fn channel_card(app: &mut App) {
    if let Some(channel) = app.open_id().map(str::to_owned) {
        app.show_card(Show::Channel(channel));
    }
}

fn refresh(app: &mut App) {
    if matches!(app.state, SessionState::Dead | SessionState::Expired) || !app.live {
        return app.run(Do::Restart);
    }
    app.status = "fetching it again".into();
    app.ask("sidebar", json!({}));
    app.reload();
    if let (Some(channel), Some(root)) = (app.open_id().map(str::to_owned), app.thread.clone()) {
        app.ask("thread", json!({"channel_id": channel, "root_ts": root}));
    }
}

fn sign_in_keys(app: &mut App, key: KeyEvent) {
    let open = app.sign_in.as_ref().is_some_and(|sign_in| sign_in.open);
    match key.code {
        KeyCode::Enter if !open => app.run(Do::SignIn),
        KeyCode::Esc if open => app.ask("login_cancel", json!({})),
        // somebody who was only adding another goes back to the one they have
        KeyCode::Esc if app.open_channel.is_some() => app.sign_in = None,
        _ => {}
    }
}

fn overlay_keys(app: &mut App, key: KeyEvent, typed: bool) {
    let list = app.overlay.as_ref().is_some_and(|open| open.kind == OverlayKind::List);
    match key.code {
        KeyCode::Esc => app.close_overlay(),
        KeyCode::Up => app.move_overlay(-1),
        KeyCode::Down | KeyCode::Tab => app.move_overlay(1),
        KeyCode::PageUp => app.move_overlay(-PAGE),
        KeyCode::PageDown => app.move_overlay(PAGE),
        KeyCode::Enter => choose(app),
        KeyCode::Delete if list => app.drop_item(),
        KeyCode::Char('w') if !typed => app.edit_query(|query| query.back(true)),
        KeyCode::Char('u') if !typed => app.edit_query(|query| query.back_line()),
        KeyCode::Char(c) if typed => app.edit_query(|query| query.push(c)),
        _ => app.edit_query(|query| {
            edit_keys(query, key);
        }),
    }
}

/// The keys that move in a line of text or take from it, the same everywhere.
fn edit_keys(draft: &mut crate::draft::Draft, key: KeyEvent) -> bool {
    let word = key.modifiers.contains(KeyModifiers::CONTROL);
    match key.code {
        KeyCode::Left => draft.left(word),
        KeyCode::Right => draft.right(word),
        KeyCode::Home => draft.home(),
        KeyCode::End => draft.end(),
        KeyCode::Backspace => draft.back(word),
        KeyCode::Delete => draft.delete(word),
        _ => return false,
    }
    true
}

fn choose(app: &mut App) {
    let Some(open) = &app.overlay else { return };
    let at = open.selected;
    match open.kind {
        OverlayKind::Themes => {
            if let Some(look) = app.themes().get(at).copied() {
                app.overlay = None;
                app.keep_look(look);
            }
        }
        OverlayKind::Switcher => {
            if let Some(place) = app.places().get(at).cloned() {
                app.overlay = None;
                match place {
                    Place::Row(row) => go(app, row),
                    Place::Person(user) => app.run(Do::Dm(vec![user])),
                }
            }
        }
        OverlayKind::Help => app.close_overlay(),
        OverlayKind::List => app.choose_item(),
        OverlayKind::Prompt => app.choose_prompt(),
    }
}

fn go(app: &mut App, row: usize) {
    let channel = app.rows[row].id.clone();
    app.go(&channel);
}

/// The next channel with something new, in the order the sidebar has them.
fn next_unread(app: &mut App, down: bool) {
    let all: Vec<usize> = app.sections.iter().flat_map(|section| section.rows.iter().copied()).collect();
    if all.is_empty() {
        return;
    }
    let here = app.open_channel.and_then(|open| all.iter().position(|i| *i == open)).unwrap_or(0);
    let len = all.len();
    let found = (1..len)
        .map(|by| all[if down { here + by } else { here + len - by } % len])
        .find(|i| app.rows.get(*i).is_some_and(|row| !row.muted && (row.unread > 0 || row.mention > 0)));
    match found {
        Some(row) => go(app, row),
        None => app.status = "nothing else is unread".into(),
    }
}

fn sidebar_keys(app: &mut App, key: KeyEvent) {
    match key.code {
        KeyCode::Up | KeyCode::Char('k') => app.move_cursor(-1),
        KeyCode::Down | KeyCode::Char('j') => app.move_cursor(1),
        KeyCode::Char('g') | KeyCode::Home => app.move_cursor(isize::MIN),
        KeyCode::Char('G') | KeyCode::End => app.move_cursor(isize::MAX),
        KeyCode::Enter | KeyCode::Char(' ') => enter(app),
        KeyCode::Left | KeyCode::Right => {
            let shut = key.code == KeyCode::Left;
            if let Some(Stop::Section(at)) = app.current_stop()
                && app.sections[at].collapsed != shut
            {
                app.fold(at);
            }
        }
        KeyCode::Char('m') => {
            if let Some(Stop::Row(row)) = app.current_stop() {
                // Slack's own clock, not this one: a machine that is ahead would leave the read
                // position in the future and the channel unreadable until the next message
                let channel = app.rows[row].id.clone();
                let newest = app
                    .messages
                    .iter()
                    .rev()
                    .find(|message| message.channel_id == channel && message.sending == Sending::Done)
                    .map(|message| message.ts.clone());
                let ts = newest.unwrap_or_else(|| format!("{}.000000", chrono::Utc::now().timestamp()));
                app.mark_row(row, &ts);
            }
        }
        KeyCode::Char('.') => {
            if let Some(channel) = app.current_row().map(|row| row.id.clone()) {
                app.show_card(Show::Channel(channel));
            }
        }
        KeyCode::Char('?') => app.open_overlay(OverlayKind::Help),
        KeyCode::Char('C') => app.open_overlay(OverlayKind::Themes),
        KeyCode::Esc | KeyCode::Tab => app.focus = Focus::Composer,
        _ => {}
    }
}

fn enter(app: &mut App) {
    match app.current_stop() {
        Some(Stop::Row(row)) => go(app, row),
        Some(Stop::Section(at)) => app.fold(at),
        Some(Stop::View(view)) => app.show_card(view.show()),
        None => {}
    }
}

fn at_of(message: &Message) -> At {
    At { channel: message.channel_id.clone(), ts: message.ts.clone() }
}

fn main_keys(app: &mut App, key: KeyEvent, typed: bool) {
    let replies = app.focus == Focus::Replies;
    let step = |app: &mut App, by: isize| if replies { app.move_reply(by) } else { app.move_message(by) };
    let last = if replies { app.reply_cursor + 1 >= app.thread_page().len() } else { app.msg_cursor + 1 >= app.messages.len() };
    match key.code {
        KeyCode::Esc if app.thread.is_some() => app.close_thread(),
        KeyCode::Esc | KeyCode::Char('i') => app.focus = Focus::Composer,
        KeyCode::Tab => app.focus = Focus::Sidebar,
        KeyCode::Up | KeyCode::Char('k') => step(app, -1),
        KeyCode::Down if last => app.focus = Focus::Composer,
        KeyCode::Down | KeyCode::Char('j') => step(app, 1),
        KeyCode::Char('g') | KeyCode::Home => step(app, isize::MIN),
        KeyCode::Char('G') | KeyCode::End if !replies => newest(app),
        KeyCode::Char('G') | KeyCode::End => step(app, isize::MAX),
        KeyCode::Left if replies => {
            app.focus = Focus::Main;
            app.follow.set(true);
        }
        KeyCode::Right if !replies && app.thread.is_some() => {
            app.focus = Focus::Replies;
            app.follow.set(true);
        }
        KeyCode::Char('?') => app.open_overlay(OverlayKind::Help),
        KeyCode::Char('C') => app.open_overlay(OverlayKind::Themes),
        KeyCode::Enter | KeyCode::Char(_) if app.picked().is_some() && message_keys(app, key, typed) => {}
        // anything else that types is somebody who has started to write
        KeyCode::Char(_) if typed => {
            app.focus = Focus::Composer;
            composer_keys(app, key, typed);
        }
        _ => {}
    }
}

/// The keys that do something to the message they are on.
fn message_keys(app: &mut App, key: KeyEvent, typed: bool) -> bool {
    let Some(message) = app.picked().cloned() else { return false };
    let at = at_of(&message);
    let here = json!({"channel_id": at.channel, "ts": at.ts});
    if message.sending != Sending::Done {
        if matches!(key.code, KeyCode::Enter | KeyCode::Char('.' | 'd')) {
            app.show_card(Show::Message(at));
            return true;
        }
        return false;
    }
    let does = match key.code {
        KeyCode::Enter | KeyCode::Char('t') => Do::Reply(at),
        KeyCode::Char(_) if !typed => return false,
        KeyCode::Char('r') => Do::Show(Show::Emoji(at)),
        KeyCode::Char('e') => Do::Edit(at),
        KeyCode::Char('d') => app.delete(&at),
        KeyCode::Char('y') => Do::Copy(markup::whole(app, &message.text), "copied the text"),
        KeyCode::Char('l') => Do::CopyLink(at),
        KeyCode::Char('p') => Do::Pin(at),
        KeyCode::Char('s') => Do::Ask("save", here, "saved. it is under Later".into()),
        KeyCode::Char('R') => Do::Show(Show::Remind(at)),
        KeyCode::Char('u') => Do::MarkUnread(at),
        KeyCode::Char('f') => Do::Show(Show::Forward(at)),
        KeyCode::Char('o') => Do::Show(Show::Links(at)),
        KeyCode::Char('w') if !message.reactions.is_empty() => Do::Show(Show::Who(at)),
        KeyCode::Char('.') => Do::Show(Show::Message(at)),
        KeyCode::Char(c @ '1'..='9') => match message.reactions.get(c as usize - '1' as usize) {
            Some(reaction) => Do::React(at, reaction.name.clone()),
            None => return false,
        },
        _ => return false,
    };
    app.run(does);
    true
}

/// To the live end of the channel, wherever that is.
fn newest(app: &mut App) {
    if app.newer {
        app.reload();
    }
    app.scroll.up.set(0);
    app.move_message(isize::MAX);
}

fn composer_keys(app: &mut App, key: KeyEvent, typed: bool) {
    let shift = key.modifiers.contains(KeyModifiers::SHIFT);
    let alt = key.modifiers.contains(KeyModifiers::ALT);
    let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
    if app.complete.is_some() {
        match key.code {
            KeyCode::Up => return app.move_choice(-1),
            KeyCode::Down => return app.move_choice(1),
            KeyCode::Esc => {
                app.complete = None;
                return;
            }
            KeyCode::Tab => return app.take_choice(),
            // a command that is already whole is done, not finished again
            KeyCode::Enter if !shift && !alt && !finished(app) => return app.take_choice(),
            _ => {}
        }
    }
    // a channel one is not in is looked at, and joined before it is written in
    let outside = app.open_row().filter(|row| !row.member).map(|row| row.id.clone());
    match key.code {
        KeyCode::Esc if app.editing.is_some() => app.stop_editing(),
        KeyCode::Esc if app.thread.is_some() => app.close_thread(),
        KeyCode::Esc => {
            app.focus = Focus::Main;
            app.follow.set(true);
        }
        KeyCode::Tab => app.focus = Focus::Sidebar,
        KeyCode::Up if ctrl => edit_last(app),
        KeyCode::Up if app.writing().is_empty() => {
            app.focus = if app.thread.is_some() { Focus::Replies } else { Focus::Main };
            app.follow.set(true);
        }
        KeyCode::Up => drop(app.draft_mut().go(false)),
        KeyCode::Down => drop(app.draft_mut().go(true)),
        KeyCode::Enter if shift => app.write(|draft| draft.push('\n')),
        KeyCode::Enter => match outside {
            // joining is not private: everybody in the channel sees somebody arrive, so it is
            // asked for by name before it is done
            Some(channel) => {
                let title = app.open_row().map_or_else(|| channel.clone(), |row| row.title());
                let join = Do::Ask("join", json!({"channel_id": channel}), format!("you are in {title}"));
                app.run(Do::Confirm(format!("Join {title}? everybody in it will see you join"), join.into()));
            }
            None => app.send(alt),
        },
        KeyCode::Char('j') if !typed => app.write(|draft| draft.push('\n')),
        KeyCode::Char('w') if !typed => app.write(|draft| draft.back(true)),
        KeyCode::Char('u') if !typed => app.write(|draft| draft.back_line()),
        KeyCode::Char('a') if !typed => app.write(|draft| draft.home()),
        KeyCode::Char('e') if !typed => app.write(|draft| draft.end()),
        // a draft is not thrown away by a key: section 8.6 wants a confirm or an undo behind
        // anything destructive, and there is no undo here, so ctrl c cancels an edit and stops
        KeyCode::Char('c') if !typed && app.editing.is_some() => {
            app.complete = None;
            app.stop_editing();
        }
        KeyCode::Char('c') if !typed => {
            app.complete = None;
            app.status = "ctrl q quits".into();
        }
        KeyCode::Char(c) if typed => app.write(|draft| draft.push(c)),
        _ => app.write(|draft| {
            edit_keys(draft, key);
        }),
    }
}

/// A slash command that is written out, with the keys on it.
fn finished(app: &App) -> bool {
    let Some(open) = &app.complete else { return false };
    let word = &app.writing().before()[open.from..];
    word.starts_with('/') && open.items.get(open.selected).is_some_and(|item| item.with.trim_end() == word)
}

/// Change what we said last, here.
fn edit_last(app: &mut App) {
    let ours = |message: &&Message| message.user_id.as_ref() == Some(&app.me) && message.sending == Sending::Done;
    let last = if app.thread.is_some() { app.replies.messages.iter().rfind(ours) } else { app.messages.iter().rfind(ours) };
    match last.map(at_of) {
        Some(at) => app.edit(&at),
        None => app.status = "you have said nothing here yet".into(),
    }
}

/// Text that was pasted goes in whole: a newline in it is not a send.
pub fn paste(app: &mut App, pasted: &str) {
    let clean: String = pasted.replace("\r\n", "\n").replace('\r', "\n");
    let clean: String = clean.chars().filter(|c| *c == '\n' || *c == '\t' || !c.is_control()).collect();
    if app.overlay.is_some() {
        app.edit_query(|query| query.push_str(&clean.replace('\n', " ")));
    } else if app.sign_in.is_none() {
        app.focus = Focus::Composer;
        app.write(|draft| draft.push_str(&clean));
        // a paste is not somebody looking for a name
        app.complete = None;
    }
}

fn scroll_by(scroll: &Scroll, lines: isize) {
    scroll.up.set(scroll.up.get().saturating_add_signed(lines).min(scroll.most.get()));
}

/// Scroll whatever is being read. The selection stays where it was.
fn scroll(app: &mut App, lines: isize) {
    scroll_by(if app.thread.is_some() { &app.thread_scroll } else { &app.scroll }, lines);
}

/// The wheel, over a point. `lines` is positive going back in time.
pub fn wheel(app: &mut App, x: u16, y: u16, lines: isize) {
    if app.overlay.is_some() {
        app.move_overlay(-lines.signum());
        return;
    }
    match app.hit(x, y) {
        Some(Hit::Stop(_)) => {
            let to = app.side_scroll.get().saturating_add_signed(-lines);
            app.side_scroll.set(to);
        }
        Some(Hit::Choice(_)) => app.move_choice(-lines.signum()),
        Some(
            Hit::Message(_)
            | Hit::Thread(_)
            | Hit::Newest
            | Hit::Reaction { thread: false, .. }
            | Hit::React { thread: false, .. }
            | Hit::File { thread: false, .. }
            | Hit::Person { thread: false, .. },
        ) => scroll_by(&app.scroll, lines),
        _ => scroll(app, lines),
    }
}

/// A message by where it was drawn.
fn drawn(app: &App, message: usize, thread: bool) -> Option<Message> {
    if thread { app.thread_page().get(message).map(|m| (*m).clone()) } else { app.messages.get(message).cloned() }
}

pub fn click(app: &mut App, x: u16, y: u16) {
    let hit = app.hit(x, y);
    app.status.clear();
    if app.overlay.is_some() {
        match hit {
            Some(Hit::Item(at)) => {
                app.point_overlay(at);
                choose(app);
            }
            Some(Hit::Nothing) => {}
            _ => app.close_overlay(),
        }
        return;
    }
    match hit {
        Some(Hit::Tab(tab)) => app.show(tab),
        Some(Hit::Stop(stop)) => {
            if let Some(at) = app.order.iter().position(|had| *had == stop) {
                app.cursor = at;
            }
            enter(app);
        }
        Some(Hit::Message(at)) => {
            app.msg_cursor = at;
            app.focus = Focus::Main;
        }
        Some(Hit::Reply(at)) => {
            app.reply_cursor = at;
            app.focus = Focus::Replies;
        }
        Some(Hit::Thread(at)) => {
            app.msg_cursor = at;
            app.open_thread(at);
        }
        Some(Hit::Reaction { message, which, thread }) => {
            if let Some(message) = drawn(app, message, thread)
                && let Some(reaction) = message.reactions.get(which)
            {
                app.toggle_reaction(&at_of(&message), &reaction.name);
            }
        }
        Some(Hit::React { message, thread }) => {
            if let Some(message) = drawn(app, message, thread) {
                app.show_card(Show::Emoji(at_of(&message)));
            }
        }
        Some(Hit::File { message, which, thread }) => {
            if let Some(file) = drawn(app, message, thread).and_then(|message| message.files.get(which).cloned()) {
                app.run(Do::Ask("save_file", json!({"file_id": file.id}), "saving\u{2026}".into()));
            }
        }
        Some(Hit::Person { message, thread }) => {
            if let Some(user) = drawn(app, message, thread).and_then(|message| message.user_id) {
                app.show_card(Show::Person(user));
            }
        }
        Some(Hit::Channel) => channel_card(app),
        Some(Hit::Newest) => newest(app),
        Some(Hit::Choice(at)) => {
            if let Some(open) = &mut app.complete {
                open.selected = at;
            }
            app.take_choice();
        }
        Some(Hit::More) => app.show_card(Show::Everything),
        Some(Hit::Teams) => app.show_card(Show::Teams),
        Some(Hit::Me) => app.show_card(Show::Person(app.me.clone())),
        Some(Hit::CloseThread) => app.close_thread(),
        Some(Hit::Composer) => app.focus = Focus::Composer,
        Some(Hit::Send) => app.send(false),
        Some(Hit::SignIn) => app.run(Do::SignIn),
        Some(Hit::Switcher) => app.open_overlay(OverlayKind::Switcher),
        Some(Hit::Themes) => app.open_overlay(OverlayKind::Themes),
        Some(Hit::Item(_) | Hit::Nothing) | None => {}
    }
}

/// The other button opens what can be done with the thing it is on.
pub fn right_click(app: &mut App, x: u16, y: u16) {
    if app.overlay.is_some() {
        return app.close_overlay();
    }
    let (message, thread) = match app.hit(x, y) {
        Some(Hit::Stop(Stop::Row(row))) => {
            let channel = app.rows[row].id.clone();
            return app.show_card(Show::Channel(channel));
        }
        Some(Hit::Message(at) | Hit::Thread(at)) => (at, false),
        Some(Hit::Reply(at)) => (at, true),
        Some(
            Hit::Reaction { message, thread, .. }
            | Hit::React { message, thread }
            | Hit::File { message, thread, .. }
            | Hit::Person { message, thread },
        ) => (message, thread),
        _ => return,
    };
    if let Some(message) = drawn(app, message, thread) {
        app.show_card(Show::Message(at_of(&message)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture;
    use crate::looks::Look;

    fn key(code: KeyCode) -> KeyEvent {
        KeyEvent::new(code, KeyModifiers::NONE)
    }

    fn with(code: KeyCode, modifiers: KeyModifiers) -> KeyEvent {
        KeyEvent::new(code, modifiers)
    }

    fn say(app: &mut App, text: &str) {
        for c in text.chars() {
            handle(app, key(KeyCode::Char(c)));
        }
    }

    /// The open channel, with nobody in it.
    fn an_outsider(app: &mut App) -> String {
        let at = app.open_channel.expect("a channel is open");
        app.rows[at].member = false;
        app.rows[at].title()
    }

    #[test]
    fn enter_in_a_channel_you_are_not_in_asks_before_it_joins() {
        let mut app = fixture::app();
        let title = an_outsider(&mut app);
        let channel = app.rows[app.open_channel.unwrap()].id.clone();
        app.focus = Focus::Composer;

        handle(&mut app, key(KeyCode::Enter));

        assert!(
            app.outbox.is_empty(),
            "nothing is asked of slack yet: {:?}",
            app.outbox.iter().map(|ask| ask.cmd).collect::<Vec<_>>()
        );
        let card = app.overlay.as_ref().expect("a card asks first");
        assert!(card.card.title.contains(&title), "the card names the channel: {:?}", card.card.title);

        // the cursor starts on "No, leave it", so joining is a deliberate move
        handle(&mut app, key(KeyCode::Up));
        handle(&mut app, key(KeyCode::Enter));

        let asked: Vec<&str> = app.outbox.iter().map(|ask| ask.cmd).collect();
        assert_eq!(asked, ["join"], "and only then is it joined");
        assert_eq!(app.outbox[0].args["channel_id"], channel.as_str());
    }

    #[test]
    fn escape_on_the_join_card_joins_nothing_and_leaves_the_channel_open() {
        let mut app = fixture::app();
        an_outsider(&mut app);
        app.focus = Focus::Composer;
        handle(&mut app, key(KeyCode::Enter));
        assert!(app.overlay.is_some(), "the card is up");

        handle(&mut app, key(KeyCode::Esc));

        assert!(app.overlay.is_none(), "the card is gone");
        assert!(app.outbox.is_empty(), "and nothing was asked");
        assert!(app.open_channel.is_some(), "and the channel is still open where it was");
    }

    #[test]
    fn enter_in_a_channel_you_are_in_still_sends_without_a_card() {
        let mut app = fixture::app();
        app.focus = Focus::Composer;
        say(&mut app, "hi");

        handle(&mut app, key(KeyCode::Enter));

        assert!(app.overlay.is_none(), "no card for a channel you are in");
        assert_eq!(app.outbox.last().map(|ask| ask.cmd), Some("send"));
    }

    #[test]
    fn a_line_about_a_rate_limit_survives_a_key() {
        let mut app = fixture::app();
        app.ask("history", json!({"channel_id": "C1"}));
        let ask = app.outbox.pop().unwrap();
        app.sent(9, ask);
        let reply: oblak_protocol::Line = serde_json::from_value(json!({
            "kind": "reply", "id": 9, "ok": false,
            "error": {"code": "ratelimited", "message": "", "retry_after": 12}
        }))
        .unwrap();
        crate::apply::apply_line(&mut app, &reply);
        assert!(app.status.contains("rate limiting"), "the sentence is up: {}", app.status);

        handle(&mut app, key(KeyCode::Char('x')));

        assert!(app.status.contains("rate limiting"), "and a key does not wipe it: {}", app.status);
    }

    #[test]
    fn every_letter_can_be_written() {
        let mut app = fixture::app();
        say(&mut app, "just think, quit? GC");
        assert_eq!(app.draft.text(), "just think, quit? GC");
        assert!(app.thread.is_none() && app.overlay.is_none());
    }

    #[test]
    fn writing_can_be_started_from_the_messages() {
        let mut app = fixture::app();
        app.focus = Focus::Main;
        say(&mut app, "hi");
        assert_eq!((app.draft.text(), app.focus), ("hi", Focus::Composer));
    }

    #[test]
    fn enter_sends_and_clears_the_draft_and_shift_enter_does_not() {
        let mut app = fixture::app();
        say(&mut app, "one");
        handle(&mut app, with(KeyCode::Enter, KeyModifiers::SHIFT));
        say(&mut app, "two");
        handle(&mut app, key(KeyCode::Enter));
        let sent = app.outbox.pop().unwrap();
        assert_eq!((sent.cmd, sent.args["text"].as_str()), ("send", Some("one\ntwo")));
        assert!(app.draft.is_empty());
        handle(&mut app, key(KeyCode::Enter));
        assert!(app.outbox.is_empty());
    }

    #[test]
    fn a_thread_has_a_draft_of_its_own_and_leaves_the_other_alone() {
        let mut app = fixture::app();
        say(&mut app, "for everyone");
        app.focus = Focus::Main;
        handle(&mut app, key(KeyCode::Char('t')));
        let root = app.thread.clone().expect("a thread");
        say(&mut app, "for one");
        handle(&mut app, with(KeyCode::Enter, KeyModifiers::ALT));
        let sent = app.outbox.pop().unwrap().args;
        assert_eq!((&sent["text"], &sent["thread_ts"], &sent["broadcast"]), (&json!("for one"), &json!(root), &json!(true)));
        handle(&mut app, key(KeyCode::Esc));
        assert!(app.thread.is_none());
        assert_eq!(app.draft.text(), "for everyone");
    }

    #[test]
    fn ctrl_b_goes_to_the_sidebar_and_back() {
        let mut app = fixture::app();
        let b = with(KeyCode::Char('b'), KeyModifiers::CONTROL);
        handle(&mut app, b);
        assert_eq!(app.focus, Focus::Sidebar);
        handle(&mut app, b);
        assert_eq!(app.focus, Focus::Composer);
    }

    #[test]
    fn ctrl_q_quits_from_anywhere() {
        let mut app = fixture::app();
        app.open_overlay(OverlayKind::Switcher);
        handle(&mut app, with(KeyCode::Char('q'), KeyModifiers::CONTROL));
        assert!(app.quit);
    }

    #[test]
    fn f2_turns_the_look_over_and_the_picker_keeps_what_is_chosen() {
        let mut app = fixture::app();
        app.theme.wear(Look::Creme);
        handle(&mut app, key(KeyCode::F(2)));
        assert_eq!(app.theme.look(), Look::Marble);
        handle(&mut app, with(KeyCode::Char('t'), KeyModifiers::CONTROL));
        say(&mut app, "koi");
        handle(&mut app, key(KeyCode::Enter));
        assert_eq!(app.theme.look(), Look::Koi);
        assert!(app.overlay.is_none());
    }

    #[test]
    fn alt_down_goes_through_the_unread_ones_and_not_the_muted() {
        let mut app = fixture::app();
        let down = with(KeyCode::Down, KeyModifiers::ALT);
        let mut seen = Vec::new();
        for _ in 0..4 {
            handle(&mut app, down);
            seen.push(app.open_id().unwrap().to_owned());
            // there it is read, and the next one is somewhere else
            let open = app.open_channel.unwrap();
            app.mark_row(open, "1999999999.0");
        }
        // general was read when we wrote in it, so there is nowhere left to go
        assert_eq!(seen, ["C3", "C5", "D1", "D1"]);
        assert!(app.status.contains("nothing else"));
    }

    #[test]
    fn a_paste_is_not_a_send() {
        let mut app = fixture::app();
        paste(&mut app, "a\r\nb\x07");
        assert_eq!(app.draft.text(), "a\nb");
    }

    #[test]
    fn a_reaction_goes_on_and_off_and_is_taken_back_when_slack_will_not_have_it() {
        let mut app = fixture::app();
        app.focus = Focus::Main;
        app.msg_cursor = 4;
        let count = |app: &App| app.messages[4].reactions.iter().map(|had| (had.name.clone(), had.count)).collect::<Vec<_>>();
        let before = count(&app);
        handle(&mut app, key(KeyCode::Char('2')));
        assert_eq!(count(&app)[1], ("rocket".into(), 3));
        let ask = app.outbox.pop().unwrap();
        assert_eq!((ask.cmd, &ask.args["emoji"]), ("react", &json!("rocket")));
        app.sent(9, ask);
        let no = json!({"kind": "reply", "id": 9, "ok": false, "error": {"code": "too_many_emoji", "message": ""}});
        crate::apply_line(&mut app, &serde_json::from_value(no).unwrap());
        assert_eq!(count(&app), before);
        assert!(app.status.contains("no more reactions"));
        handle(&mut app, key(KeyCode::Char('1')));
        assert_eq!((app.outbox[0].cmd, count(&app)[0].1), ("unreact", 3));

        handle(&mut app, key(KeyCode::Char('r')));
        say(&mut app, "partying");
        handle(&mut app, key(KeyCode::Enter));
        assert!(app.overlay.is_none());
        assert_eq!(app.messages[4].reactions.len(), 3);
        assert_eq!((app.outbox[1].cmd, app.outbox[2].cmd), ("emoji", "react"));
        assert_eq!(app.outbox.len(), 3, "and the workspace's own were asked for: {:?}", app.outbox);
    }

    #[test]
    fn a_message_of_ours_can_be_changed_and_the_draft_comes_back_after() {
        let mut app = fixture::app();
        say(&mut app, "half a thought");
        handle(&mut app, with(KeyCode::Up, KeyModifiers::CONTROL));
        assert_eq!((app.draft.text(), app.editing.is_some()), ("on it", true));
        say(&mut app, "!");
        handle(&mut app, key(KeyCode::Enter));
        let ask = app.outbox.pop().unwrap();
        assert_eq!((ask.cmd, &ask.args["text"]), ("edit", &json!("on it!")));
        assert_eq!((app.draft.text(), app.editing.is_none()), ("half a thought", true));
        // and nobody else's can
        app.focus = Focus::Main;
        app.msg_cursor = 0;
        handle(&mut app, key(KeyCode::Char('e')));
        assert!(app.editing.is_none());
    }

    #[test]
    fn letting_go_of_a_change_keeps_what_was_there_before_it() {
        let mut app = fixture::app();
        say(&mut app, "half a thought");
        handle(&mut app, with(KeyCode::Up, KeyModifiers::CONTROL));
        assert!(app.editing.is_some());
        handle(&mut app, with(KeyCode::Char('c'), KeyModifiers::CONTROL));
        assert!(app.editing.is_none(), "the change is let go");
        assert_eq!(app.draft.text(), "half a thought", "and the draft is back");
        assert!(app.outbox.is_empty(), "letting go asks slack for nothing");

        // a second ctrl c, with nothing being changed, does not throw the draft away
        // either: ui-spec 8.6 wants a confirm or an undo behind anything destructive, and
        // there is no undo here
        handle(&mut app, with(KeyCode::Char('c'), KeyModifiers::CONTROL));
        assert_eq!(app.draft.text(), "half a thought", "the draft survives ctrl c: {}", app.draft.text());
        assert!(app.status.contains("ctrl q quits"), "and it says how to quit: {}", app.status);
    }


    #[test]
    fn ctrl_c_does_not_throw_a_draft_away() {
        let mut app = fixture::app();
        say(&mut app, "a thought worth keeping");

        handle(&mut app, with(KeyCode::Char('c'), KeyModifiers::CONTROL));

        assert_eq!(app.draft.text(), "a thought worth keeping", "the draft is still there");
        assert!(app.status.contains("ctrl q quits"), "it says how to quit instead: {}", app.status);
        assert!(app.outbox.is_empty(), "and nothing is asked of slack");
    }

    #[test]
    fn drafts_are_listed_gone_to_and_thrown_away() {
        let mut app = fixture::app();
        say(&mut app, "here");
        app.drafts.insert("C1".into(), "over\nthere".into());
        app.drafts.insert("C1:1.0".into(), "in a thread".into());
        app.drafts.insert("C_OF_ANOTHER_TEAM".into(), "elsewhere".into());
        app.show_card(Show::Drafts);
        let items = app.shown_items();
        assert_eq!(items.len(), 3);
        let at = |app: &App, about: &str| app.shown_items().iter().position(|item| item.about == about).unwrap();
        app.point_overlay(at(&app, "here"));
        app.drop_item();
        assert!(app.draft.is_empty() && !app.has_draft("C2") && app.shown_items().len() == 2);
        app.point_overlay(at(&app, "in a thread"));
        app.choose_item();
        assert_eq!((app.open_id(), app.reply_draft.text(), app.draft.text()), (Some("C1"), "in a thread", "over\nthere"));
    }

    #[test]
    fn an_emoji_that_was_used_is_offered_first() {
        let mut app = fixture::app();
        app.used("rocket");
        app.used("bird");
        app.used("rocket");
        app.show_card(Show::Emoji(At { channel: "C2".into(), ts: app.messages[0].ts.clone() }));
        let names: Vec<String> = app.shown_items().into_iter().map(|item| item.name).collect();
        assert_eq!(names[..2], [":rocket:", ":bird:"]);
        assert_eq!(names.iter().filter(|name| *name == ":rocket:").count(), 1);
    }

    #[test]
    fn the_new_commands_ask_for_what_they_say() {
        let mut app = fixture::app();
        for (words, cmd, key, want) in [
            ("/notify nothing", "notify", "name", "nothing"),
            ("/keywords ferry, notes", "set_keywords", "text", "ferry, notes"),
            ("/date 2020-01-02", "history", "show", "yes"),
        ] {
            say(&mut app, words);
            app.complete = None;
            app.send(false);
            let ask = app.outbox.last().unwrap();
            assert_eq!((ask.cmd, ask.args[key].as_str()), (cmd, Some(want)), "{words}");
            app.focus = Focus::Composer;
        }
        say(&mut app, "/notify loudly");
        app.complete = None;
        app.send(false);
        assert!(app.status.starts_with("say how much"));
        app.show_card(Show::SearchIn("C1".into()));
        assert_eq!(app.overlay.as_ref().unwrap().query.text(), "in:#pxl ");
    }

    #[test]
    fn leaving_a_change_half_way_brings_back_what_was_being_written() {
        for leave in [|app: &mut App| app.go("C1"), |app: &mut App| app.open_thread(3), App::forget, |app: &mut App| {
            handle(app, with(KeyCode::Up, KeyModifiers::CONTROL));
            app.stop_editing();
            app.keep_drafts();
        }] {
            let mut app = fixture::app();
            say(&mut app, "half a thought");
            handle(&mut app, with(KeyCode::Up, KeyModifiers::CONTROL));
            leave(&mut app);
            assert!(app.editing.is_none());
            assert!(app.draft.text() == "half a thought" || app.drafts["C2"] == "half a thought");
        }
    }

    #[test]
    fn deleting_asks_first_and_no_is_what_enter_says() {
        let mut app = fixture::app();
        app.focus = Focus::Main;
        app.msg_cursor = app.messages.len() - 1;
        handle(&mut app, key(KeyCode::Char('d')));
        handle(&mut app, key(KeyCode::Enter));
        assert!(app.overlay.is_none() && app.outbox.is_empty());
        handle(&mut app, key(KeyCode::Char('d')));
        handle(&mut app, key(KeyCode::Up));
        handle(&mut app, key(KeyCode::Enter));
        assert_eq!(app.outbox[0].cmd, "delete");
    }

    #[test]
    fn every_menu_opens_and_every_line_in_it_can_be_chosen() {
        let shows = |app: &App| {
            let message = &app.messages[6];
            let at = at_of(message);
            vec![
                Show::Everything, Show::Channel("C2".into()), Show::Channel("D1".into()), Show::Message(at.clone()),
                Show::Emoji(at.clone()), Show::Who(at_of(&app.messages[4])), Show::Forward(at.clone()), Show::Remind(at.clone()),
                Show::Links(at), Show::Person("U1".into()), Show::Person("U4".into()), Show::Members("C2".into()),
                Show::Invite("C2".into()), Show::Sections("C2".into()), Show::Pins("C2".into()), Show::Bookmarks("C2".into()),
                Show::Files(None), Show::FilesOf("U1".into()), Show::Threads, Show::Activity, Show::Later, Show::Scheduled,
                Show::Reminders, Show::Search, Show::SearchFiles, Show::Channels, Show::People, Show::Teams, Show::Status, Show::Snooze,
            ]
        };
        for which in 0..shows(&fixture::app()).len() {
            for line in 0.. {
                let mut app = fixture::app();
                app.live = true;
                let show = shows(&app).swap_remove(which);
                app.show_card(show.clone());
                if line >= app.overlay_len().min(40) {
                    break;
                }
                app.point_overlay(line);
                handle(&mut app, key(KeyCode::Enter));
                handle(&mut app, key(KeyCode::Delete));
                for ask in std::mem::take(&mut app.outbox) {
                    assert!(ask.args.is_object(), "{show:?} line {line}: {ask:?}");
                }
            }
        }
    }
}
