//! Keys. One function, no global state, so a test can drive it. See ui-spec 8.

use crate::app::{App, Focus, SettingKind};
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    None,
    Quit,
    /// Retry a dead session: 10.1's `r`.
    Retry,
    Send(String),
    OpenChannel(String),
    MarkRead(String),
    /// Pin or unpin the selected message: the ts, and whether it should end up pinned.
    Pin(String, bool),
    /// Open (or create) the DM with a person, from their card.
    OpenDm(String),
    /// Follow or unfollow a thread: its own channel, the root ts, and whether it should end up
    /// followed.
    FollowThread(String, String, bool),
    /// Set our own status, from the settings prompt. Empty clears it.
    SetStatus(String),
    /// Set the topic of the channel on screen, from the prompt. Empty clears it.
    SetTopic(String),
    /// Open an unread row in Activity into the messages since its read cursor.
    ExpandUnread(String),
    /// Leave a channel, after the confirm in the sidebar.
    Leave(String),
    Search(String),
    SearchPage(u64),
    OpenThread(String, String),
    /// An older page of the open thread: channel, root, cursor (review-log 504).
    ThreadOlder(String, String, String),
    /// Join the channel on screen, which 6's state table offers when this user is not in it
    /// (review-log 509).
    Join(String),
    Upload(String),
    SaveFile(String, String),
    /// Stop an upload that is moving, by the file id the progress line carried (review-log 377).
    CancelUpload(String),
    /// These four name the message by its own channel first, then its ts: a message in the thread pane
    /// can be in another channel than the open one (review-log 698).
    React(String, String, String),
    Typing,
    Unreact(String, String, String),
    Edit(String, String, String),
    Delete(String, String),
    Pins,
    Bookmarks,
    OpenLink(String),
    /// 10.24: the user-groups pane. The pane opens on the key; this is what the loop hears so it can
    /// ask `usergroups` when the session has not answered yet.
    Groups,
    Person(String),
    Activity,
    MarkAllRead,
    Browse(String),
    /// 10.21: ask for the open channel's files, with the cursor the next page carries (empty for
    /// the first page).
    Files(String),
    /// Send the draft into a thread without opening its pane: `Alt+Enter` on a message, with the
    /// channel and the root ts it belongs to (review-log 398, 693).
    SendToThread(String, String, String),
    JoinChannel(String),
    Drafts,
    Copy(String),
    Permalink(String),
    /// Sign out of this workspace: the session record goes, the history stays (10.15).
    Logout(String),
    Directory,
    Reactions(String),
    /// Change our own presence on Slack, from settings.
    SetPresence(String),
    /// Turn do not disturb on or off, from settings.
    Dnd(bool),
    /// Set one of Slack's own preferences, from the settings list: the name is the workspace's,
    /// and the value is a switch here (review-log 374).
    SetPref {
        name: String,
        on: bool,
    },
    /// Settings was opened: ask Slack for the account facts it shows.
    Settings,
    /// Ask the sidecar which workspaces it holds, for the picker.
    Workspaces,
    /// Show another workspace: the whole client moves, not one pane.
    SwitchWorkspace(String),
    /// Diagnostics was opened: ask the sidecar what it knows about itself.
    Diagnostics,
    /// The channel info pane was opened: the channel on screen's own details, which is
    /// what `channel_info` answers. Read-only, so nothing here changes anything on Slack.
    ChannelInfo,
    /// Rename the channel on screen to this name, from the prompt.
    Rename(String),
    /// Archive a channel, after the confirm in the sidebar.
    Archive(String),
    /// Create a channel with this name, from the prompt.
    CreateChannel(String),
    /// Connect every workspace the sidecar holds sessions for, from the picker.
    ConnectAll,
    /// The channel info pane's member list was asked for: send `members`.
    Members,
    /// The member list is on its last row and the sidecar said there is another page: ask for it
    /// with the cursor it gave, so a long channel does not look like a short one.
    MoreMembers,
    /// Remove this person from the channel on screen, after the confirm in the member list.
    Kick(String),
    /// Invite this person to the channel on screen, from the picker.
    Invite(String),
}

/// 10.12's menu: j/k or the arrows move, enter runs the row, esc closes. Running a row presses the
/// key that row names, which is the same key the message list binds for that action - one body for
/// both, so the menu cannot say one thing and do another (review-log 437).
fn menu_keys(app: &mut App, key: KeyEvent) -> Action {
    let rows = app.menu_rows().len().max(1);
    let cursor = app.menu.unwrap_or(0).min(rows - 1);
    match key.code {
        KeyCode::Esc => {
            app.menu = None;
            Action::None
        }
        KeyCode::Down | KeyCode::Char('j') => {
            app.menu = Some((cursor + 1) % rows);
            Action::None
        }
        KeyCode::Up | KeyCode::Char('k') => {
            app.menu = Some((cursor + rows - 1) % rows);
            Action::None
        }
        KeyCode::Enter => {
            let row = app.menu_rows().get(cursor).map(|(_, k)| *k);
            app.menu = None;
            match row {
                Some(k) => handle(app, KeyEvent::new(KeyCode::Char(k), KeyModifiers::NONE)),
                None => Action::None,
            }
        }
        _ => Action::None,
    }
}

/// One key, and then the words that waited for the composer to be empty (review-log 707).
pub fn handle(app: &mut App, key: KeyEvent) -> Action {
    // he is at the keys, so what the line says about a lost send has been in front of him.
    app.lost_read = true;
    let action = dispatch(app, key);
    if app.give_back() && key.code == KeyCode::Backspace {
        // the key that cleared the line may still be held down, and at the end of these words it would
        // go on and delete them. at the start there is nothing before the caret to delete.
        app.caret = Some(0);
    }
    action
}

fn dispatch(app: &mut App, key: KeyEvent) -> Action {
    // The detail overlay is read-only, so any key closes it: there is nothing to move in it and a
    // person closing it should not have to find the one key that does (review-log 446).
    if app.detail_open {
        app.detail_open = false;
        return Action::None;
    }
    // 10.12's action list takes the keys while it is open, the way every other overlay here does
    // (review-log 437).
    if app.menu.is_some() {
        return menu_keys(app, key);
    }
    // 10.12: `Ctrl+Enter` on the selected message opens it. `⋯` is the glyph the spec draws beside
    // the row, not a key a terminal reports.
    if key.modifiers.contains(KeyModifiers::CONTROL)
        && key.code == KeyCode::Enter
        && !app.composer_focus
    {
        app.menu = Some(0);
        return Action::None;
    }
    let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
    let shift = key.modifiers.contains(KeyModifiers::SHIFT);
    // 10.1: with no workspace stored and an empty answer behind it, `⏎` asks the sidecar for the
    // workspaces again - the key the first-run pane names (review-log 613).
    if app.team_id.is_empty() && app.workspaces_answered && key.code == KeyCode::Enter {
        app.status = "asking again".into();
        return Action::Workspaces;
    }
    // 10.1: a dead session takes the keys, because nothing in the panes behind it can do anything.
    // `r` retries and `ctrl+q` quits; every other key says so (review-log 611, 713).
    if app.state == oblak_protocol::SessionState::Dead {
        if key.code == KeyCode::Char('r') && !ctrl && !shift {
            app.state = oblak_protocol::SessionState::Connecting;
            // the workspace signed out of cannot be connected to: the loop asks which are stored.
            app.status = if app.is_signed_out() {
                "looking for another workspace".into()
            } else {
                "connecting".into()
            };
            return Action::Retry;
        }
        if key.code == KeyCode::Char('q') && ctrl {
            return Action::Quit;
        }
        no_key_here(app);
        return Action::None;
    }
    // 5.4's resize keys come first: they are about the frame rather than about whichever pane has
    // the keys, and they must win over the composer's own shift+arrow handling (review-log 505).
    if let Some(action) = resize_key(app, key) {
        return action;
    }

    // The emoji picker takes the keys while it is open: it sits over the composer, where a
    // printable key would otherwise be a word.
    if app.emoji_picking {
        return emoji_keys(app, key);
    }

    // An upload that is moving stops on esc, before anything else takes the key: a transfer you
    // cannot stop is the one thing about uploads that genuinely hurts, and the id is on the line
    // the composer is already drawing (review-log 377).

    if key.code == KeyCode::Esc && !app.upload_id.is_empty() {
        let id = std::mem::take(&mut app.upload_id);
        app.status = "stopping the upload".into();
        return Action::CancelUpload(id);
    }

    // 463: alt+u marks the channel unread from the selected message, which is the inverse of `u`
    // and of `m`, and the thing a person wants after reading something they have to come back to.
    // It sits before the global match because that one is keyed on ctrl, and this one is alt.
    if key.code == KeyCode::Char('u')
        && key.modifiers.contains(KeyModifiers::ALT)
        && !text_prompt(app)
    {
        app.mark_unread_from_cursor();
        return Action::None;
    }

    // Global keys first.
    match (key.code, ctrl) {
        // 461: 7.4 says `Ctrl+G` jumps to the mention the toast announced. It works from the
        // composer too, because the toast is about a message in another channel and the keys
        // are usually in the draft when it arrives.
        (KeyCode::Char('g'), true) => match app.toast_jump.clone() {
            Some((channel, ts)) => {
                app.land_ts = if ts.is_empty() { None } else { Some(ts) };
                app.toast = None;
                app.toast_jump = None;
                return Action::OpenChannel(channel);
            }
            None => {
                app.status = "nothing to jump to".into();
                return Action::None;
            }
        },
        (KeyCode::Char('q'), true) => {
            app.quit = true;
            return Action::Quit;
        }
        (KeyCode::Char('b'), true) => {
            app.focus = match app.focus {
                Focus::Sidebar => Focus::Main,
                // From the thread pane, `Ctrl+B` is what it says: the sidebar, not one step back.
                Focus::Main | Focus::Thread => Focus::Sidebar,
            };
            return Action::None;
        }
        // `C` browses every channel in the workspace, not only the ones in the sidebar.
        // `D` lists every cloud draft, so a message started on another machine is
        // findable without opening each channel.
        // Ctrl+Shift+D is diagnostics: what the sidecar knows about itself, which is what
        // a person needs when the thing in front of them is not working.
        // Ctrl+N is a new channel, which is Slack's own binding for it: one line for the
        // name, then the sidebar again so the channel is there to open.
        (KeyCode::Char('n'), true) if !prompting(app) => {
            app.path_prompt = true;
            app.create_prompt = true;
            app.path_input.clear();
            return Action::None;
        }
        (KeyCode::Char('D'), true) if !text_prompt(app) => {
            if app.diag_open {
                app.diag_open = false;
                return Action::None;
            }
            app.diag_open = true;
            return Action::Diagnostics;
        }
        // `I` is the channel's own details: its topic, its purpose, how many people are in
        // it, pins and bookmarks. A pane rather than a line because purpose is prose.
        (KeyCode::Char('I'), false) if !prompting(app) && !typing_now(app) => {
            if app.info_open {
                app.info_open = false;
                return Action::None;
            }
            app.info_open = true;
            // The last answer is not shown for another channel.
            app.info.clear();
            return Action::ChannelInfo;
        }
        (KeyCode::Char('D'), false) if !prompting(app) && !typing_now(app) => {
            if app.drafts_open {
                app.drafts_open = false;
                app.drafts_pane_wanted = false;
                return Action::None;
            }
            app.drafts_pane_wanted = true;
            // The last answer is not shown under `loading`.
            app.cloud_drafts.clear();
            app.draft_cursor = 0;
            return Action::Drafts;
        }
        // The channel browser is Ctrl+Shift+L in the spec; `C` stays as the one-key
        // alias because the browser is a place people go often.
        (KeyCode::Char('L'), true) if !prompting(app) => {
            if app.browse_open {
                app.browse_open = false;
                return Action::None;
            }
            app.browse.clear();
            app.browse_next.clear();
            app.browse_more = false;
            // Open on the press and say `loading`: waiting for the reply with nothing on the
            // screen is what makes a key look broken.
            app.browse_open = true;
            app.browse_asked = false;
            return Action::Browse(String::new());
        }
        // The plain-letter globals stay out of the way of anything that is typing into
        // a prompt of its own; the path prompt takes every key while it is open.
        (KeyCode::Char('C'), false) if !prompting(app) && !typing_now(app) => {
            if app.browse_open {
                app.browse_open = false;
                return Action::None;
            }
            app.browse.clear();
            app.browse_next.clear();
            app.browse_more = false;
            // Open on the press and say `loading`: waiting for the reply with nothing on the
            // screen is what makes a key look broken.
            app.browse_open = true;
            app.browse_asked = false;
            return Action::Browse(String::new());
        }
        // `F` opens 10.21's channel file list and closes it on a second press, the way the channel
        // browser does. It is global because the list belongs to the channel, not to the cursor.
        (KeyCode::Char('F'), false) if !prompting(app) && !typing_now(app) => {
            if app.files_open {
                app.files_open = false;
                return Action::None;
            }
            app.files.clear();
            app.files_next.clear();
            app.files_more = false;
            app.files_error = None;
            app.files_open = true;
            app.files_asked = false;
            return Action::Files(String::new());
        }
        // Ctrl+Shift+G opens 10.24's user groups and closes it on a second press. Global for the same
        // reason `F` is: a group belongs to the workspace, not to the row under the cursor, and `G`
        // alone already jumps to the end of the list (review-log 651).
        (KeyCode::Char('G'), true) if !prompting(app) => {
            if app.groups_open {
                app.groups_open = false;
                return Action::None;
            }
            app.groups_cursor = 0;
            app.groups_open = true;
            return Action::Groups;
        }
        // `M` marks every unread channel read, on a second press only, and it is global
        // because clearing every badge is not a per-pane action.
        (KeyCode::Char('M'), false) if !prompting(app) && !typing_now(app) => {
            if app.mark_armed {
                app.mark_armed = false;
                return Action::MarkAllRead;
            }
            app.mark_armed = true;
            app.status = "press M again to mark every unread channel read".into();
            return Action::None;
        }
        // ctrl+k is the quick switcher, and it has to be answered here: the plain
        // `k` arms below match the key with any modifiers and would swallow it.
        (KeyCode::Char('k'), true) => {
            app.switching = true;
            app.switch_query.clear();
            app.switch_cursor = 0;
            return Action::None;
        }
        _ => {}
    }

    // Alt+up and Alt+down are `N` and `n` for a hand on the arrows (8.3), so they need the sidebar's
    // keys: its cursor is drawn only then, and moving it unseen looks like a dead key. elsewhere they
    // stop here, because a plain up in an empty composer edits the last message (review-log 704).
    if key.modifiers.contains(KeyModifiers::ALT) && matches!(key.code, KeyCode::Up | KeyCode::Down)
    {
        if app.focus == Focus::Sidebar {
            app.move_unread(key.code == KeyCode::Down);
        } else {
            app.status = "alt with the arrows is for the sidebar: ctrl+b first".into();
        }
        return Action::None;
    }

    // Ctrl+, is settings, from anywhere a person can be: it is about the app rather than
    // the pane, so it opens over an open list (the list is still there when it closes) and
    // it works from the composer, where a printable key would be a word. Only a prompt
    // that is taking text keeps it, because there the keystroke is part of what is typed.
    if key.code == KeyCode::Char(',') && ctrl && !text_prompt(app) {
        if app.settings_open {
            app.settings_open = false;
            return Action::None;
        }
        app.settings_open = true;
        // 462: the cursor lands on the row that was changed last. The list is long and the rows
        // a person actually uses are near the bottom, so reopening on row zero meant arrowing
        // down the whole list every time.
        let last = app.ui.get("settings row").unwrap_or_default().to_string();
        app.settings_cursor = app
            .settings()
            .iter()
            .position(|r| !last.is_empty() && r.label == last)
            .unwrap_or(0);
        return Action::Settings;
    }

    // `?` is the keymap itself, from anywhere that is not a prompt.
    if key.code == KeyCode::Char('?') && !prompting(app) && !typing_now(app) {
        if app.help_open {
            app.help_open = false;
        } else {
            app.help_open = true;
            app.help_page = 0;
        }
        return Action::None;
    }

    // An armed mark-all-read is called off by esc wherever the focus is, before any
    // pane gets the key.
    if key.code == KeyCode::Esc && app.mark_armed {
        app.mark_armed = false;
        app.status = "mark all read cancelled".into();
        return Action::None;
    }

    // The search line takes every key while it is open, the way a prompt does.
    if app.searching {
        return search_keys(app, key);
    }
    if app.settings_open {
        return settings_keys(app, key);
    }
    if app.ws_open {
        return ws_keys(app, key);
    }
    if app.diag_open {
        return diag_keys(app, key);
    }
    // The channel info pane is a report too: esc or `I` closes it, and nothing inside it
    // moves, because there is nothing in it to move.
    if app.info_open {
        return info_keys(app, key);
    }
    if app.help_open {
        return help_keys(app, key);
    }
    if app.reactions_open {
        return reactions_keys(app, key);
    }
    if app.drafts_open {
        return drafts_keys(app, key);
    }
    if app.files_open {
        return files_keys(app, key);
    }
    if app.groups_open {
        return groups_keys(app, key);
    }
    if app.browse_open {
        return browse_keys(app, key);
    }
    if app.activity_open {
        return activity_keys(app, key);
    }
    if app.person_open {
        return person_keys(app, key);
    }
    if app.switching {
        return switch_keys(app, key);
    }
    if app.bookmarks_open {
        return bookmark_keys(app, key);
    }
    if app.pins_open {
        return pin_keys(app, key);
    }
    if app.reacting {
        return react_keys(app, key);
    }
    if app.picking {
        return pick_keys(app, key);
    }
    if app.path_prompt {
        return path_keys(app, key);
    }
    match app.focus {
        Focus::Sidebar => sidebar_keys(app, key),
        Focus::Main => main_keys(app, key, shift),
        Focus::Thread => thread_keys(app, key),
    }
}

/// A key pressed in a dead session: say why it did nothing. When the connection is what is gone the
/// reason already on the line stays behind it, because it says when the next try is (review-log 713).
fn no_key_here(app: &mut App) {
    if app.is_signed_out() {
        let team = if app.team.is_empty() {
            &app.team_id
        } else {
            &app.team
        };
        app.status = format!(
            "signed out of {}: r looks for another workspace, ctrl+q quits",
            team
        );
        return;
    }
    let why = "not connected: only r and ctrl+q work";
    if app.status.is_empty() {
        app.status = why.to_string();
    } else if !app.status.starts_with(why) {
        app.status = format!("{} · {}", why, app.status);
    }
}

/// 10.24's keys: the list moves, enter puts `@handle ` in the draft and closes, and esc closes
/// without touching what was already typed (review-log 651).
fn groups_keys(app: &mut App, key: KeyEvent) -> Action {
    let last = app.groups.len().saturating_sub(1);
    match key.code {
        KeyCode::Esc => {
            app.groups_open = false;
            Action::None
        }
        KeyCode::Char('j') | KeyCode::Down => {
            if app.groups_cursor < last {
                app.groups_cursor += 1;
            }
            Action::None
        }
        KeyCode::Char('k') | KeyCode::Up => {
            app.groups_cursor = app.groups_cursor.saturating_sub(1);
            Action::None
        }
        KeyCode::Enter => {
            let handle = app
                .groups
                .get(app.groups_cursor)
                .map(|(_, handle, _)| handle.clone());
            app.groups_open = false;
            if let Some(handle) = handle {
                // The trailing space is the point: a handle that runs into the next word is not a
                // mention, and the draft keeps whatever was in it.
                app.draft.push_str(&format!("@{} ", handle));
                app.focus = crate::app::Focus::Main;
                app.composer_focus = true;
            }
            Action::None
        }
        _ => Action::None,
    }
}

/// 10.21's keys: the list moves, `\u{23ce}` opens the file's link, `y` copies it, `\u2193` past the last
/// row asks for the next page, `r` retries a failed ask, and `esc` closes (review-log 641).
fn files_keys(app: &mut App, key: KeyEvent) -> Action {
    let last = app.files.len().saturating_sub(1);
    match key.code {
        KeyCode::Esc => {
            app.files_open = false;
            Action::None
        }
        KeyCode::Char('j') | KeyCode::Down => {
            if app.files_cursor < last {
                app.files_cursor += 1;
                Action::None
            } else if !app.files_next.is_empty() && !app.files_loading {
                app.files_loading = true;
                app.files_more = true;
                Action::Files(app.files_next.clone())
            } else {
                Action::None
            }
        }
        KeyCode::Char('k') | KeyCode::Up => {
            app.files_cursor = app.files_cursor.saturating_sub(1);
            Action::None
        }
        KeyCode::Enter => match app.files.get(app.files_cursor) {
            Some(f) if !f.permalink.is_empty() => Action::OpenLink(f.permalink.clone()),
            _ => Action::None,
        },
        KeyCode::Char('y') => match app.files.get(app.files_cursor) {
            Some(f) if !f.permalink.is_empty() => Action::Copy(f.permalink.clone()),
            _ => Action::None,
        },
        KeyCode::Char('r') if app.files_error.is_some() => {
            app.files_error = None;
            app.files_asked = false;
            Action::Files(String::new())
        }
        _ => Action::None,
    }
}

/// Whether something else on screen is taking the keys: a prompt or a pane with its own
/// key handling. The plain-letter global keys must not fire while one is open.
/// Whether the composer is the thing taking the keys right now. The plain-letter global
/// keys must not fire while it is: typing "About" is a word, not the activity view.
fn typing_now(app: &App) -> bool {
    app.focus == Focus::Main && app.composer_focus
}

/// A prompt that is taking text, as opposed to a pane that is only taking keys. Settings
/// opens over a pane and not over a prompt.
fn text_prompt(app: &App) -> bool {
    app.searching
        || app.switching
        || app.path_prompt
        || app.picking
        || app.reacting
        || app.editing.is_some()
}

fn prompting(app: &App) -> bool {
    app.searching
        || app.switching
        || app.path_prompt
        || app.picking
        || app.reacting
        || app.pins_open
        || app.bookmarks_open
        || app.person_open
        || app.activity_open
        || app.browse_open
        || app.settings_open
        || app.editing.is_some()
}

/// The composer, which has the keys by default. Every printable key is a word, enter
/// sends, tab or esc hands the keys to the message list and keeps what was written, and
/// the control keys that are not text still work.
/// A completion in the composer: letters narrow it, up/down or j/k move, tab or enter
/// takes the name, esc drops it and leaves what was typed.
fn completion_keys(app: &mut App, key: KeyEvent) -> Action {
    match key.code {
        KeyCode::Esc => {
            app.completing = None;
            app.complete_query.clear();
            app.complete_cursor = 0;
            Action::None
        }
        KeyCode::Up | KeyCode::Char('k') => {
            app.complete_cursor = app.complete_cursor.saturating_sub(1);
            Action::None
        }
        KeyCode::Down | KeyCode::Char('j') => {
            let count = match app.completing {
                Some('@') => app.mention_hits().len(),
                _ => app.complete_hits().len(),
            };
            if app.complete_cursor + 1 < count {
                app.complete_cursor += 1;
            }
            Action::None
        }
        KeyCode::Tab | KeyCode::Enter => {
            let name = app.completion_name(app.complete_cursor);
            match name {
                Some(name) => {
                    app.accept_completion(&name);
                    Action::Typing
                }
                None => {
                    // Nothing matches: the `#` and its letters stay as typed, because
                    // deleting a person's words for them is worse than a dead completion.
                    app.completing = None;
                    app.complete_query.clear();
                    Action::None
                }
            }
        }
        KeyCode::Backspace => {
            if app.complete_query.is_empty() {
                app.completing = None;
                app.draft_backspace();
                Action::Typing
            } else {
                app.complete_query.pop();
                app.draft_backspace();
                app.complete_cursor = 0;
                Action::Typing
            }
        }
        KeyCode::Char(c) => {
            app.complete_query.push(c);
            app.draft_insert_char(c);
            app.complete_cursor = 0;
            Action::Typing
        }
        _ => Action::None,
    }
}

/// Open the file picker on the directory the sidecar was started from. One body for the key,
/// which is global: attach is asked for from the composer and from the list, and it is the same
/// picker either way.
fn open_picker(app: &mut App) {
    app.picking = true;
    // Where the last attach happened, if it is still there, otherwise the sidecar's own directory.
    app.pick_dir = app
        .pick_last
        .clone()
        .filter(|d| std::path::Path::new(d).is_dir())
        .unwrap_or_else(|| {
            std::env::current_dir()
                .map(|p| p.to_string_lossy().into_owned())
                .unwrap_or_default()
        });
    app.pick_entries = crate::app::pick_entries(&app.pick_dir);
    app.pick_cursor = 0;
}

/// Fill the composer with the last message you sent, in edit mode. One body for two keys - `Ctrl+E`
/// from the list and `\u{2191}` on an empty composer - so the two cannot drift (review-log 397).
fn edit_last_message(app: &mut App) -> Action {
    // a deleted one is passed over: there is nothing left of it to edit (review-log 704).
    let mut own = app.messages().iter().rev().filter(|m| app.mine(m));
    let last = own.find(|m| !m.is_deleted).cloned();
    match last {
        Some(m) => {
            app.begin_edit(&m);
            app.status = "editing your last message".into();
        }
        None => app.status = "you have not sent anything here".into(),
    }
    Action::None
}

/// Enter while editing. One body for the composer and the list.
fn save_edit(app: &mut App, ts: String) -> Action {
    // 472: an edit is a message too, so the 4000-character refusal applies to it and
    // leaves the edit armed rather than stranding the words.
    let n = app.draft.chars().count();
    if n > MAX_MESSAGE_CHARS {
        app.status = format!("{} characters, the limit is {}", n, MAX_MESSAGE_CHARS);
        return Action::None;
    }
    let channel = app.editing_channel.clone().unwrap_or_default();
    let text = std::mem::take(&mut app.draft);
    app.end_edit();
    app.status = String::new();
    Action::Edit(channel, ts, text)
}

/// Slack's own limit on a message, in characters. 471.
pub(crate) const MAX_MESSAGE_CHARS: usize = 4000;

fn composer_keys(app: &mut App, key: KeyEvent) -> Action {
    // `Alt+Enter` sends into the thread of the message under the cursor without opening the pane,
    // which is 8.5's "send to thread". The other half of that line - quoting the selection - is not
    // built, and `functional-gaps.md` says so (review-log 398).
    if key.modifiers.contains(KeyModifiers::ALT) && key.code == KeyCode::Enter {
        // the channel is the message's own, as it is when `t` opens the thread: the pane may be
        // showing a thread from another channel (review-log 693).
        let (channel, root) = match app.messages().get(app.msg_cursor) {
            Some(m) => (
                m.channel_id.clone(),
                m.thread_ts.clone().unwrap_or_else(|| m.ts.clone()),
            ),
            None => {
                app.status = "open a channel first".into();
                return Action::None;
            }
        };
        // 8.5's other half, quoting the selection: the selected words go above the message as
        // `> ` lines, which is Slack's own syntax and the reason the composer has no toolbar
        // (review-log 435). The selection is taken out of the words and put back as the quote.
        let sel = app.selection();
        let quote = sel.map(|(from, to)| {
            app.draft[from..to]
                .lines()
                .map(|l| format!("> {}\n", l))
                .collect::<String>()
        });
        let mut text = std::mem::take(&mut app.draft);
        app.caret = None;
        app.anchor = None;
        if let (Some((from, to)), Some(q)) = (sel, quote) {
            text.replace_range(from..to, "");
            text = format!("{}\n{}", q.trim_end(), text.trim_start_matches('\n'));
        }
        let text = text.trim_end().to_string();
        if text.trim().is_empty() {
            return Action::None;
        }
        // 471: the same limit as the channel send, and the same refusal: a reply that Slack
        // rejects took the words with it.
        let n = text.chars().count();
        if n > MAX_MESSAGE_CHARS {
            app.draft = text;
            app.status = format!("{} characters, the limit is {}", n, MAX_MESSAGE_CHARS);
            return Action::None;
        }
        app.draft_dirty = true;
        app.status = format!("sent into the thread {}", root);
        return Action::SendToThread(text, channel, root);
    }
    if key.modifiers.contains(KeyModifiers::CONTROL) {
        return match key.code {
            KeyCode::Char('o') => {
                // One body for both ways in: the picker opens where the last attach ended
                // (review-log 444).
                open_picker(app);
                Action::None
            }
            KeyCode::Char('f') => {
                app.searching = true;
                app.search_open = false;
                app.search_query.clear();
                Action::None
            }
            // Ctrl+J is the newline for a terminal that does not report `Shift+Enter` as Enter
            // with SHIFT set, which 8.5 has promised since it was written. The printable-key arm
            // below said so in a comment and nothing pushed the newline, so the key did nothing
            // at all: the words after it were lost (review-log 401).
            KeyCode::Char('j') => {
                app.draft_insert("\n");
                app.draft_dirty = true;
                Action::Typing
            }
            _ => Action::None,
        };
    }
    // A completion open in the composer takes the keys until it is accepted or dropped.
    if app.completing.is_some() {
        return completion_keys(app, key);
    }
    match key.code {
        // An edit open in the composer is cancelled by the first esc and the keys stay where they
        // are: one press must not both throw the edit away and take the composer out from under it.
        // The second esc leaves (his call, 31 dec, review-log 746).
        KeyCode::Esc if app.editing.is_some() => {
            app.draft.clear();
            app.caret = None;
            app.anchor = None;
            app.end_edit();
            app.status = "edit cancelled".into();
            Action::None
        }
        // Out of the composer and into the message list: the words stay where they are.
        KeyCode::Esc | KeyCode::Tab => {
            app.composer_focus = false;
            app.status = String::new();
            Action::None
        }
        // `:` opens the emoji picker on an empty draft and types a colon otherwise. A key that can
        // only ever open a picker in a composer is a key that steals a character; on an empty draft
        // it costs a person nothing, and `:` is how every other client starts a shortcode by hand
        // (review-log 534). 8.5 and the keymap both say the condition.
        KeyCode::Char(':') if app.draft.is_empty() => {
            app.emoji_picking = true;
            app.react_cursor = 0;
            app.emoji_query.clear();
            if !app.emoji_asked {
                app.emoji_wanted = true;
            }
            Action::None
        }
        // `Shift+Enter` is a newline in the draft, which 8.5 has promised all along and the composer
        // did not do: Enter with SHIFT fell into the send arm below, so a person writing a second
        // line sent the first one instead (review-log 400). Most terminals report it as Enter with
        // SHIFT set, which is what this reads.
        KeyCode::Enter if key.modifiers.contains(KeyModifiers::SHIFT) => {
            app.draft_insert("\n");
            app.draft_dirty = true;
            Action::Typing
        }
        KeyCode::Enter => {
            if let Some(ts) = app.editing.clone() {
                return save_edit(app, ts);
            }
            // 471: Slack refuses anything over 4000 characters, and the client sent it anyway:
            // the refusal came back as an error and the words were gone with the draft. The
            // send is refused here instead, with the count, and the draft stays where it is.
            // before the join, because a channel is not joined for words that cannot go to it (716).
            let n = app.draft.chars().count();
            if n > MAX_MESSAGE_CHARS && !app.draft.trim().is_empty() {
                app.status = format!("{} characters, the limit is {}", n, MAX_MESSAGE_CHARS);
                return Action::None;
            }
            // the pane says that this key joins, and opening a channel puts the keys here and not in the
            // list. slack takes no words from somebody who is not in the channel, so they go once the
            // join has worked, and stay in the composer until then. a reply goes to the thread's own
            // channel, which can be another one (review-log 714, 716).
            if app.thread_root.is_none() && !app.open_member() {
                if let Some(id) = app.open_row().map(|r| r.id.clone()) {
                    if app.draft.trim().is_empty() || app.join_then_send(&id) {
                        return Action::Join(id);
                    }
                    return Action::None;
                }
            }
            // the event that says he is in can come before the join's own answer. what is sent by hand
            // in between must not be sent again by that answer (review-log 716).
            if let Some(place) = app.words_key() {
                app.joining.retain(|j| j.place != place);
            }
            let text = std::mem::take(&mut app.draft);
            if text.trim().is_empty() {
                return Action::None;
            }
            // Sending empties the composer, which is the loop's cue to delete the cloud
            // draft this message came from.
            app.draft_dirty = true;
            Action::Send(text)
        }
        KeyCode::Backspace => {
            app.draft_backspace();
            app.draft_dirty = true;
            Action::Typing
        }
        // `@` opens a mention completion; the directory is asked for once and kept.
        KeyCode::Char('@') => {
            app.draft_insert_char('@');
            app.draft_dirty = true;
            app.completing = Some('@');
            app.complete_query.clear();
            app.complete_cursor = 0;
            if app.directory.is_empty() {
                return Action::Directory;
            }
            Action::Typing
        }
        // `#` opens channel completion on what follows it, which is how a person names
        // a channel without leaving the words they are writing.
        KeyCode::Char('#') => {
            app.draft_insert_char('#');
            app.draft_dirty = true;
            app.completing = Some('#');
            app.complete_query.clear();
            app.complete_cursor = 0;
            Action::Typing
        }
        // `\u{2191}` on an empty composer edits the last message you sent, which is Slack's own
        // behaviour and what 8.5 promised - the key was in the spec and not in the tree until
        // review-log 397. Only when the draft is empty: a draft with lines in it needs the arrows for
        // the cursor, and one key that means two things is what 8.6 forbids.
        KeyCode::Up if app.draft.is_empty() => edit_last_message(app),
        // A draft with lines in it needs the arrows for the caret, which is what 8.5's own comment
        // on `↑` says: up and down move between the lines and keep the column (review-log 443).
        KeyCode::Up => {
            app.caret_up();
            Action::None
        }
        KeyCode::Down => {
            app.caret_down();
            Action::None
        }
        // The caret. Until review-log 433 the draft was append-only and the arrows did nothing, so
        // a typo in the middle could only be fixed by retyping everything after it. 8.5's own
        // comment on `\u{2191}` already says a draft with lines in it needs the arrows for the cursor.
        // Shift and an arrow grows a selection; a plain arrow drops it, which is what a person
        // expects after they have stopped selecting (review-log 434).
        KeyCode::Left if key.modifiers.contains(KeyModifiers::SHIFT) => {
            app.caret_shift_left();
            Action::None
        }
        KeyCode::Right if key.modifiers.contains(KeyModifiers::SHIFT) => {
            app.caret_shift_right();
            Action::None
        }
        KeyCode::Left => {
            app.anchor = None;
            app.caret_left();
            Action::None
        }
        KeyCode::Right => {
            app.anchor = None;
            app.caret_right();
            Action::None
        }
        KeyCode::Home => {
            app.anchor = None;
            app.caret = Some(0);
            Action::None
        }
        KeyCode::End => {
            app.anchor = None;
            app.caret = None;
            Action::None
        }
        KeyCode::Char(c) => {
            app.draft_insert_char(c);
            app.draft_dirty = true;
            Action::Typing
        }
        _ => Action::None,
    }
}

/// The quick switcher: letters narrow the list, arrows move, enter opens the row
/// under the cursor, esc closes without opening anything.
/// The person card closes on esc or a second `i`; there is nothing to move in it.
/// The activity view: j/k or the arrows move, enter opens that channel, esc or `A`
/// closes.
/// The channel browser: j/k or the arrows move, enter opens a channel the user is in
/// and joins one they are not, and moving past the last row asks for the next page.
/// The drafts list: j/k or the arrows move, enter opens that channel with its draft in
/// the composer, esc or `D` closes.
/// The reaction detail closes on esc or a second `R`; there is nothing to move in it.
/// The workspace picker: j/k or the arrows move, enter switches the whole client to the
/// workspace under the cursor, esc or the settings row closes it.
fn ws_keys(app: &mut App, key: KeyEvent) -> Action {
    let last = app.workspaces.len().saturating_sub(1);
    match key.code {
        KeyCode::Esc => {
            app.ws_open = false;
            Action::None
        }
        KeyCode::Down | KeyCode::Char('j') => {
            if app.ws_cursor < last {
                app.ws_cursor += 1;
            }
            Action::None
        }
        KeyCode::Up | KeyCode::Char('k') => {
            app.ws_cursor = app.ws_cursor.saturating_sub(1);
            Action::None
        }
        // `a` connects every workspace at once: the picker switches one at a time, and a
        // person with four workspaces signed in should not have to open each one to make it
        // live. The sidecar answers with what it connected and what it could not.
        KeyCode::Char('a') => {
            app.ws_open = false;
            Action::ConnectAll
        }
        KeyCode::Enter => {
            let Some(ws) = app.workspaces.get(app.ws_cursor) else {
                return Action::None;
            };
            let id = ws.team_id.clone();
            if id.is_empty() || id == app.team_id {
                // Already here: nothing moves, and the picker closes rather than looking
                // like the key did nothing.
                app.ws_open = false;
                return Action::None;
            }
            app.ws_open = false;
            Action::SwitchWorkspace(id)
        }
        _ => Action::None,
    }
}

/// The diagnostics pane: it is a report, so esc or ctrl+shift+d closes it and nothing
/// inside it moves.
fn diag_keys(app: &mut App, key: KeyEvent) -> Action {
    match key.code {
        KeyCode::Esc => {
            app.diag_open = false;
            Action::None
        }
        KeyCode::Char('D') if key.modifiers.contains(KeyModifiers::CONTROL) => {
            app.diag_open = false;
            Action::None
        }
        // `y` copies the whole report, which 10.16 asks for: this is the screen a person pastes into
        // a bug report, and retyping nine rows is not copying (review-log 412).
        KeyCode::Char('y') if !key.modifiers.contains(KeyModifiers::CONTROL) => {
            let mut out = String::new();
            // The same rows the pane draws, the image cache line included: a paste that leaves out
            // a line the screen showed is a paste somebody has to correct (review-log 420).
            for (label, value) in &app.diag_lines() {
                out.push_str(&format!("{}: {}\n", label.trim(), value.trim()));
            }
            if out.is_empty() {
                app.status = "nothing to copy yet".into();
                return Action::None;
            }
            Action::Copy(out)
        }
        _ => Action::None,
    }
}

/// The invite picker: a query line, the people it matches, j/k to move, enter to invite.
/// An empty result is not an error - it is a query that matched nobody - so enter does
/// nothing rather than inviting whoever happens to be first in the directory.
fn invite_keys(app: &mut App, key: KeyEvent) -> Action {
    match key.code {
        KeyCode::Esc => {
            app.invite_open = false;
            Action::None
        }
        KeyCode::Enter => {
            let list = app.invite_list();
            match list.get(app.invite_cursor).map(|(id, _)| id.clone()) {
                Some(id) => {
                    app.invite_open = false;
                    app.invite_query.clear();
                    app.invite_cursor = 0;
                    Action::Invite(id)
                }
                None => Action::None,
            }
        }
        KeyCode::Char('j') | KeyCode::Down => {
            let last = app.invite_list().len().saturating_sub(1);
            if app.invite_cursor < last {
                app.invite_cursor += 1;
            }
            Action::None
        }
        KeyCode::Char('k') | KeyCode::Up => {
            app.invite_cursor = app.invite_cursor.saturating_sub(1);
            Action::None
        }
        KeyCode::Backspace => {
            app.invite_query.pop();
            app.invite_cursor = 0;
            Action::None
        }
        KeyCode::Char(c) if !key.modifiers.contains(KeyModifiers::CONTROL) => {
            app.invite_query.push(c);
            app.invite_cursor = 0;
            Action::None
        }
        _ => Action::None,
    }
}

/// The channel info pane: a report, so esc or `I` closes it and nothing inside moves
/// except the member list, which `m` opens and closes.
fn info_keys(app: &mut App, key: KeyEvent) -> Action {
    // The invite picker takes the keys while it is open: a letter there is a search.
    if app.invite_open {
        return invite_keys(app, key);
    }
    match key.code {
        KeyCode::Esc | KeyCode::Char('I') => {
            app.info_open = false;
            app.members_open = false;
            app.kick_armed = None;
            Action::None
        }
        // `a` is add: a picker over the workspace's people, with the ones already in the
        // channel left out. The picker takes the keys while it is open, because a letter
        // there is a search, not a command.
        KeyCode::Char('a') if app.members_open => {
            app.invite_open = true;
            app.invite_query.clear();
            app.invite_cursor = 0;
            Action::None
        }
        // Inside the list, j/k move the cursor and `x` removes the person under it. `x`
        // takes two presses because a removal is the one thing here that the other person
        // cannot undo; esc disarms it.
        KeyCode::Char('j') | KeyCode::Down if app.members_open => {
            if app.members_cursor + 1 < app.members.len() {
                app.members_cursor += 1;
            } else if app.members_next.is_some() {
                // The last row with another page behind it: ask, rather than sit on the end of a
                // list that is not the whole list.
                return Action::MoreMembers;
            }
            app.kick_armed = None;
            Action::None
        }
        KeyCode::Char('k') | KeyCode::Up if app.members_open => {
            app.members_cursor = app.members_cursor.saturating_sub(1);
            app.kick_armed = None;
            Action::None
        }
        KeyCode::Char('x') if app.members_open => {
            let Some(user_id) = app.members.get(app.members_cursor).cloned() else {
                return Action::None;
            };
            if app.kick_armed.as_deref() == Some(user_id.as_str()) {
                app.kick_armed = None;
                return Action::Kick(user_id);
            }
            app.kick_armed = Some(user_id.clone());
            app.status = format!(
                "remove {} from this channel? x again, esc cancels",
                app.name_of(&user_id)
            );
            Action::None
        }
        // `m` is the member list: the ids the sidecar pages, drawn with the names the
        // people reply gave them. Opening it asks; closing it keeps the answer, so a
        // second `m` does not spend another request.
        KeyCode::Char('m') => {
            if app.members_open {
                app.members_open = false;
                return Action::None;
            }
            app.members_open = true;
            if app.members.is_empty() {
                return Action::Members;
            }
            Action::None
        }
        _ => Action::None,
    }
}

/// The settings list: j/k or the arrows move, enter or left/right changes the row under
/// the cursor, esc or ctrl+, closes. A row that only reads says nothing back.
fn settings_keys(app: &mut App, key: KeyEvent) -> Action {
    let last = app.settings().len().saturating_sub(1);
    match key.code {
        KeyCode::Esc => {
            app.settings_open = false;
            app.sign_out_armed = false;
            Action::None
        }
        KeyCode::Char(',') if key.modifiers.contains(KeyModifiers::CONTROL) => {
            app.settings_open = false;
            app.sign_out_armed = false;
            Action::None
        }
        KeyCode::Down | KeyCode::Char('j') => {
            if app.settings_cursor < last {
                app.settings_cursor += 1;
            }
            // Moving off the row is the same as saying no: a confirm that survives a move is a
            // confirm aimed at the wrong row.
            app.sign_out_armed = false;
            Action::None
        }
        KeyCode::Up | KeyCode::Char('k') => {
            app.settings_cursor = app.settings_cursor.saturating_sub(1);
            app.sign_out_armed = false;
            Action::None
        }
        KeyCode::Enter
        | KeyCode::Right
        | KeyCode::Char('l')
        | KeyCode::Left
        | KeyCode::Char('h') => settings_change(app),
        _ => Action::None,
    }
}

/// What changing the row under the cursor does. Presence has two states, so either
/// direction gives the other one; an unknown presence counts as active, because that is
/// Slack's default and a first press should land somewhere the account can be.
/// Asking to save a file remembers which file it was: the answer carries a path and not an id, so
/// the card that asked is the only thing that can show `✓ path` when it lands (review-log 379).
fn save_action(app: &mut App, file: &oblak_store::FileRef) -> Action {
    app.save_asked = Some((file.id.clone(), file.name.clone()));
    Action::SaveFile(file.id.clone(), file.name.clone())
}

fn settings_change(app: &mut App) -> Action {
    let rows = app.settings();
    let Some(row) = rows.get(app.settings_cursor) else {
        return Action::None;
    };
    // 462: remember which row this was, for the next time the pane opens.
    let label = row.label.clone();
    app.ui.set("settings row", &label);
    app.save_ui();
    match row.kind {
        SettingKind::Presence => {
            let next = if app.own_presence == "away" {
                "active"
            } else {
                "away"
            };
            app.own_presence = next.to_string();
            Action::SetPresence(next.to_string())
        }
        SettingKind::Dnd => {
            let on = !app.dnd_on;
            app.dnd_on = on;
            if !on {
                app.dnd_minutes_left = 0;
            }
            Action::Dnd(on)
        }
        SettingKind::Status => {
            // A status is free text on one line, which is the shape the save-to prompt already
            // has, so it is that prompt with what is set now already in it.
            app.path_prompt = true;
            app.status_prompt = true;
            app.path_input = app.own_status.clone();
            app.settings_open = false;
            Action::None
        }
        SettingKind::ThreadWidth => {
            // The widths a person picks, the 45% default among them: with the default outside the
            // list the row could never come back to it, and the first press from 45 jumped to the
            // widest (review-log 592).
            const WIDTHS: [i64; 4] = [45, 50, 62, 75];
            let now = app.thread_pct() as i64;
            let at = WIDTHS.iter().position(|w| *w == now).unwrap_or(0);
            let next = WIDTHS[(at + 1) % WIDTHS.len()];
            app.ui.set_i64("thread pane width", next);
            app.save_ui();
            Action::None
        }
        SettingKind::CollapseLines => {
            const LINES: [i64; 4] = [6, 12, 24, 40];
            let now = app.collapse_lines() as i64;
            let at = LINES.iter().position(|n| *n == now).unwrap_or(1);
            let next = LINES[(at + 1) % LINES.len()];
            app.ui.set_i64("collapse long messages", next);
            app.save_ui();
            Action::None
        }
        SettingKind::HistoryWindow => {
            // The sizes the budget table names, the 200 default at one end and the 2000 hard cap at
            // the other (review-log 591).
            const WINDOWS: [i64; 4] = [200, 500, 1000, 2000];
            let now = app.history_window() as i64;
            let at = WINDOWS.iter().position(|w| *w == now).unwrap_or(0);
            let next = WINDOWS[(at + 1) % WINDOWS.len()];
            app.ui.set_i64("history window", next);
            app.store.set_cap(next as usize);
            app.save_ui();
            Action::None
        }
        SettingKind::HistoryPage => {
            // The page sizes a person actually picks: the default, twice it, and a long scroll.
            const PAGES: [i64; 4] = [50, 100, 200, 500];
            let now = app.history_page() as i64;
            let at = PAGES.iter().position(|p| *p == now).unwrap_or(0);
            let next = PAGES[(at + 1) % PAGES.len()];
            app.ui.set_i64("history page", next);
            app.save_ui();
            Action::None
        }
        SettingKind::SaveTo => {
            // The same one-line path prompt the attach key uses, with the current folder
            // already in it: a person changing a path should be editing one, not typing a
            // whole path from nothing.
            app.path_prompt = true;
            app.save_to_prompt = true;
            app.path_input = app.save_dir();
            // The list closes behind the prompt: the prompt is the thing taking the keys
            // now, and a pane still open would keep them.
            app.settings_open = false;
            Action::None
        }
        SettingKind::Notify => {
            const MODES: [&str; 4] = ["mentions", "dms", "all", "nothing"];
            let now = app.notify_mode();
            let at = MODES.iter().position(|m| *m == now).unwrap_or(0);
            let next = MODES[(at + 1) % MODES.len()];
            app.ui.set("notify", next);
            app.save_ui();
            app.status = format!("notify: {}", next);
            Action::None
        }
        SettingKind::QuietHours => {
            // The same one-line prompt, with the window already in it.
            app.path_prompt = true;
            app.quiet_prompt = true;
            app.path_input = app.ui.get("quiet hours").unwrap_or_default().to_string();
            app.settings_open = false;
            Action::None
        }
        SettingKind::Keywords => {
            // The same one-line prompt the attach key and `save to` use, with the list that is
            // stored already in it: a person changing keywords is editing a list, not typing
            // one from nothing.
            app.path_prompt = true;
            app.keywords_prompt = true;
            app.path_input = app.ui.get("keywords").unwrap_or_default().to_string();
            app.settings_open = false;
            Action::None
        }
        SettingKind::Workspaces => {
            // One workspace is a fact, not a choice: the row says how many there are and
            // only opens the picker when there is something to pick.
            if app.workspaces.is_empty() {
                app.status = "no workspaces stored. run oblak-sidecar.exe login".into();
                return Action::None;
            }
            if app.workspaces.len() == 1 {
                app.status = "one workspace connected".into();
                return Action::None;
            }
            // The list closes behind the picker: the picker takes the keys now, and a list
            // still open would keep them - the same ordering that bit the save-to prompt.
            app.settings_open = false;
            app.ws_open = true;
            app.ws_cursor = app
                .workspaces
                .iter()
                .position(|w| w.team_id == app.team_id)
                .unwrap_or(0);
            Action::None
        }
        SettingKind::ShowPresence => {
            let on = !app.show_presence();
            app.ui
                .set_i64("show presence in sidebar", if on { 1 } else { 0 });
            app.save_ui();
            Action::None
        }
        SettingKind::Previews => {
            let on = !app.previews_on();
            app.ui.set_bool("image previews", on);
            if !on {
                // Turning previews off gives the memory back now rather than at the next
                // restart: the budget is a promise about this process.
                app.previews.clear();
            }
            app.save_ui();
            Action::None
        }
        SettingKind::CacheBudget => {
            const MIB: [i64; 4] = [16, 32, 64, 128];
            let now = (app.preview_budget() / (1024 * 1024)) as i64;
            let at = MIB.iter().position(|m| *m == now).unwrap_or(1);
            let next = MIB[(at + 1) % MIB.len()];
            app.ui.set_i64("image cache budget", next);
            app.previews.set_budget(next as usize * 1024 * 1024);
            app.save_ui();
            Action::None
        }
        SettingKind::Density => {
            const MODES: [&str; 2] = ["comfortable", "compact"];
            let at = MODES.iter().position(|m| *m == app.density()).unwrap_or(0);
            let next = MODES[(at + 1) % MODES.len()];
            app.ui.set("density", next);
            app.save_ui();
            Action::None
        }
        SettingKind::Timestamps => {
            const MODES: [&str; 3] = ["auto", "clock", "date"];
            let at = MODES
                .iter()
                .position(|m| *m == app.timestamp_mode())
                .unwrap_or(0);
            let next = MODES[(at + 1) % MODES.len()];
            app.ui.set("timestamps", next);
            app.save_ui();
            Action::None
        }
        SettingKind::Theme => {
            // The two built-in palettes, then the thirteen looks. `wear` is the path start-up takes,
            // so the colours, the scenery and the motion all change on the frame after the key.
            let next = crate::palette::next_theme();
            app.wear(next);
            app.ui.set("theme", next);
            app.save_ui();
            Action::None
        }
        SettingKind::Diagnostics => {
            // The spec reaches diagnostics from here as well as from ctrl+shift+d: a person
            // looking for it in a list should not have to know a key.
            app.diag_open = true;
            app.settings_open = false;
            Action::Diagnostics
        }
        SettingKind::SignOut => {
            // Signing out throws a stored session away and nothing in the client can undo it, so
            // it is the same press-twice confirm as leaving a channel (7.3).
            if app.team_id.is_empty() {
                app.status = "no workspace to sign out of".into();
                return Action::None;
            }
            if !app.sign_out_armed {
                app.sign_out_armed = true;
                app.status = format!("sign out of {}? enter again, esc cancels", app.team);
                return Action::None;
            }
            app.sign_out_armed = false;
            Action::Logout(app.team_id.clone())
        }
        SettingKind::Pref => {
            // A preference is Slack's dotted name and a JSON value; the ones this list draws are
            // switches, so the new value is the old one flipped. The row flips in place as well,
            // because the answer to `set_pref` carries nothing to draw (review-log 374).
            let Some(name) = row.pref.clone() else {
                return Action::None;
            };
            let mut on = true;
            for pref in app.prefs.iter_mut() {
                if pref.0 == name {
                    pref.1 = !pref.1;
                    on = pref.1;
                }
            }
            Action::SetPref { name, on }
        }
        SettingKind::ReadOnly => Action::None,
    }
}

/// A paste, as text rather than as keys. The event loop answered key presses only, so a terminal
/// that reports a paste as `Event::Paste` had its text dropped on the floor; this puts it where the
/// keys would have put it. One-line fields take the paste with its breaks flattened, because a path
/// or a query with a newline in it is not a path or a query; the composer keeps them, because a
/// pasted list is a list. It sends nothing: a paste is not an Enter, which is the whole point
/// (review-log 424, 425). Dormant until the terminal is asked for bracketed paste, which is a change
/// to every paste on the machine and not this item's to make.
pub fn paste(app: &mut App, text: &str) {
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    let flat = text.replace('\n', " ");
    if app.searching {
        app.search_query.push_str(&flat);
        return;
    }
    if app.filtering {
        app.filter.push_str(&flat);
        app.filter_settle();
        return;
    }
    if app.help_searching {
        app.help_query.push_str(&flat);
        app.help_page = 0;
        return;
    }
    if app.path_prompt {
        app.path_input.push_str(&flat);
        return;
    }
    if app.picking {
        app.pick_query.push_str(&flat);
        app.pick_cursor = 0;
        return;
    }
    if app.emoji_picking || app.reacting {
        app.emoji_query.push_str(&flat);
        app.react_cursor = 0;
        return;
    }
    app.draft_insert(&text);
}

/// The keymap: j/k or the arrows page it, `/` searches it, esc or `?` closes.
fn help_keys(app: &mut App, key: KeyEvent) -> Action {
    let pages = app.help_lines().len().div_ceil(app.help_rows.get().max(1));
    // The search line takes the keys while it is open, the way every other prompt in this client
    // does (review-log 419).
    if app.help_searching {
        return match key.code {
            KeyCode::Esc => {
                app.help_searching = false;
                app.help_query.clear();
                app.help_page = 0;
                Action::None
            }
            KeyCode::Enter => {
                app.help_searching = false;
                Action::None
            }
            KeyCode::Backspace => {
                app.help_query.pop();
                app.help_page = 0;
                Action::None
            }
            KeyCode::Char(c) if !key.modifiers.contains(KeyModifiers::CONTROL) => {
                app.help_query.push(c);
                app.help_page = 0;
                Action::None
            }
            _ => Action::None,
        };
    }
    match key.code {
        // Esc takes the query back before it closes the pane: a filtered list left behind is a
        // list a person has to explain to themselves the next time they open it.
        KeyCode::Esc if !app.help_query.is_empty() => {
            app.help_query.clear();
            app.help_page = 0;
            Action::None
        }
        KeyCode::Esc | KeyCode::Char('?') => {
            app.help_open = false;
            Action::None
        }
        // 10.16: the keymap is searchable with `/`, and the pane only paged it (review-log 419).
        KeyCode::Char('/') => {
            app.help_searching = true;
            Action::None
        }
        KeyCode::Down | KeyCode::Char('j') => {
            if app.help_page + 1 < pages {
                app.help_page += 1;
            }
            Action::None
        }
        KeyCode::Up | KeyCode::Char('k') => {
            app.help_page = app.help_page.saturating_sub(1);
            Action::None
        }
        _ => Action::None,
    }
}

fn reactions_keys(app: &mut App, key: KeyEvent) -> Action {
    match key.code {
        KeyCode::Esc | KeyCode::Char('R') => {
            app.reactions_open = false;
            Action::None
        }
        _ => Action::None,
    }
}

fn drafts_keys(app: &mut App, key: KeyEvent) -> Action {
    match key.code {
        KeyCode::Esc | KeyCode::Char('D') => {
            app.drafts_open = false;
            app.drafts_pane_wanted = false;
            Action::None
        }
        KeyCode::Up | KeyCode::Char('k') => {
            app.draft_cursor = app.draft_cursor.saturating_sub(1);
            Action::None
        }
        KeyCode::Down | KeyCode::Char('j') => {
            if app.draft_cursor + 1 < app.draft_rows().len() {
                app.draft_cursor += 1;
            }
            Action::None
        }
        KeyCode::Enter => {
            let channel = app
                .draft_rows()
                .get(app.draft_cursor)
                .map(|row| row.channel.clone());
            app.drafts_open = false;
            app.drafts_pane_wanted = false;
            match channel {
                Some(id) if !id.is_empty() => Action::OpenChannel(id),
                _ => Action::None,
            }
        }
        _ => Action::None,
    }
}

fn browse_keys(app: &mut App, key: KeyEvent) -> Action {
    match key.code {
        KeyCode::Esc | KeyCode::Char('C') => {
            app.browse_open = false;
            Action::None
        }
        KeyCode::Up | KeyCode::Char('k') => {
            app.browse_cursor = app.browse_cursor.saturating_sub(1);
            Action::None
        }
        KeyCode::Down | KeyCode::Char('j') => {
            if app.browse_cursor + 1 < app.browse.len() {
                app.browse_cursor += 1;
                return Action::None;
            }
            // The last row and more pages behind it: ask for the next page instead of
            // sitting at the bottom.
            if !app.browse_next.is_empty() {
                app.browse_more = true;
                return Action::Browse(app.browse_next.clone());
            }
            Action::None
        }
        KeyCode::Enter => match app.browse.get(app.browse_cursor) {
            Some(row) if row.member => {
                let id = row.id.clone();
                app.browse_open = false;
                Action::OpenChannel(id)
            }
            Some(row) => {
                let id = row.id.clone();
                let name = row.name.clone();
                app.status = format!("joining #{}", name);
                Action::JoinChannel(id)
            }
            None => Action::None,
        },
        _ => Action::None,
    }
}

fn activity_keys(app: &mut App, key: KeyEvent) -> Action {
    match key.code {
        KeyCode::Esc | KeyCode::Char('A') => {
            app.activity_open = false;
            Action::None
        }
        // With a row expanded the arrows walk its messages, which is the only thing on screen the
        // reader is looking at (review-log 449).
        KeyCode::Up | KeyCode::Char('k') if app.activity_msg.is_some() => {
            app.activity_msg = app.activity_msg.map(|i| i.saturating_sub(1));
            Action::None
        }
        KeyCode::Down | KeyCode::Char('j') if app.activity_msg.is_some() => {
            let last = app.activity_messages.len().saturating_sub(1);
            app.activity_msg = app.activity_msg.map(|i| (i + 1).min(last));
            Action::None
        }
        KeyCode::Up | KeyCode::Char('k') => {
            app.activity_cursor = app.activity_cursor.saturating_sub(1);
            Action::None
        }
        KeyCode::Down | KeyCode::Char('j') => {
            // The cursor walks what the filter lets through, not the whole list: a row the
            // person cannot see is not a row the cursor should be able to stand on.
            if app.activity_cursor + 1 < app.activity_visible().len() {
                app.activity_cursor += 1;
            }
            Action::None
        }
        // Enter expands the row into the messages since the read cursor, which is what 10.11
        // asks for and what keeps Activity cheap: nothing is fetched until a row is opened.
        // `f` cycles the filter: all, threads, unreads. The cursor goes back to the top,
        // because it was pointing at a row in a list that is no longer there.
        KeyCode::Char('f') => {
            app.activity_filter = app.activity_filter.next();
            app.activity_cursor = 0;
            Action::None
        }
        // Enter opens what the row is about: a thread row opens that thread in its channel,
        // which is what 10.11 says a reply row does; an unread row expands into the messages
        // since its read cursor, because that is what "unread" means.
        // Enter on a selected message inside an expansion opens its channel with the cursor on that
        // message: reading a mention here and answering it should not mean finding it again
        // (review-log 449).
        // 10.11 says an unread row "expands with →", and only Enter was bound: the arrow is the
        // gesture the spec draws on the row, so it is the one a person tries first (review-log 484).
        // A thread row is opened, not expanded, so the arrow does nothing on one.
        KeyCode::Right => {
            let row = app
                .activity_visible()
                .get(app.activity_cursor)
                .map(|r| (*r).clone());
            match row {
                Some(row) if row.kind != crate::app::ActivityKind::Thread => {
                    let id = row.channel_id.clone();
                    // Already open: the arrow asks for it open, and it is. Nothing to ask the
                    // sidecar for, and no second page of history for the same row.
                    if app.activity_expanded.as_deref() == Some(id.as_str()) {
                        return Action::None;
                    }
                    app.activity_expanded = Some(id.clone());
                    app.activity_messages.clear();
                    app.activity_msg = Some(0);
                    Action::ExpandUnread(id)
                }
                _ => Action::None,
            }
        }
        KeyCode::Enter if app.activity_msg.is_some() => {
            let picked = app
                .activity_msg
                .and_then(|i| app.activity_messages.get(i))
                .map(|m| m.ts.clone());
            let id = app.activity_expanded.clone();
            match (id, picked) {
                (Some(id), Some(ts)) => {
                    app.land_ts = Some(ts);
                    app.activity_open = false;
                    app.activity_msg = None;
                    Action::OpenChannel(id)
                }
                _ => Action::None,
            }
        }
        KeyCode::Enter => {
            let row = app
                .activity_visible()
                .get(app.activity_cursor)
                .map(|r| (*r).clone());
            match row {
                Some(row) if row.kind == crate::app::ActivityKind::Thread => {
                    app.activity_open = false;
                    Action::OpenThread(row.channel_id, row.root_ts)
                }
                Some(row) => {
                    let id = row.channel_id.clone();
                    if app.activity_expanded.as_deref() == Some(id.as_str()) {
                        app.activity_expanded = None;
                        app.activity_messages.clear();
                        app.activity_msg = None;
                        return Action::None;
                    }
                    app.activity_expanded = Some(id.clone());
                    app.activity_messages.clear();
                    app.activity_msg = Some(0);
                    Action::ExpandUnread(id)
                }
                None => Action::None,
            }
        }
        // `o` opens the channel itself, which is what Enter used to do before a row could
        // expand: both are useful, and one of them had to move.
        KeyCode::Char('o') => match app.activity_visible().get(app.activity_cursor) {
            Some(row) => {
                let id = row.channel_id.clone();
                app.activity_open = false;
                Action::OpenChannel(id)
            }
            None => Action::None,
        },
        // `m` marks the row's channel read, which 10.11 names in the same breath as Enter and `o`.
        // The sidebar has had `m` for the same job since it existed; Activity is the other place a
        // person is looking at the thing they want gone (review-log 409).
        KeyCode::Char('m') => match app.activity_visible().get(app.activity_cursor) {
            Some(row) => Action::MarkRead(row.channel_id.clone()),
            None => Action::None,
        },
        _ => Action::None,
    }
}

fn person_keys(app: &mut App, key: KeyEvent) -> Action {
    match key.code {
        KeyCode::Esc | KeyCode::Char('i') => {
            app.person_open = false;
            Action::None
        }
        // Enter on a person is the DM with them, which is what the card's `enter message`
        // line has promised since 10.9. Slack creates the conversation if there is not one
        // yet, so this is one command and no special case for "no history".
        KeyCode::Enter => match app.person.as_ref().map(|p| p.id.clone()) {
            Some(id) if !id.is_empty() => {
                app.person_open = false;
                Action::OpenDm(id)
            }
            _ => Action::None,
        },
        // `@` puts a mention of this person into the composer, which is the card's other line
        // from 10.9. The composer takes the keys afterwards, because that is where the next
        // keystroke belongs once a name has been dropped into a sentence.
        KeyCode::Char('@') => match app.person.as_ref().map(|p| p.id.clone()) {
            Some(id) if !id.is_empty() => {
                app.draft_insert(&format!("<@{}> ", id));
                app.person_open = false;
                app.composer_focus = true;
                Action::Typing
            }
            _ => Action::None,
        },
        _ => Action::None,
    }
}

fn switch_keys(app: &mut App, key: KeyEvent) -> Action {
    match key.code {
        KeyCode::Esc => {
            app.switching = false;
            Action::None
        }
        KeyCode::Up => {
            app.switch_cursor = app.switch_cursor.saturating_sub(1);
            Action::None
        }
        KeyCode::Down => {
            if app.switch_cursor + 1 < app.switch_hits().len() {
                app.switch_cursor += 1;
            }
            Action::None
        }
        KeyCode::Backspace => {
            app.switch_query.pop();
            app.switch_cursor = 0;
            Action::None
        }
        KeyCode::Enter => {
            let id = app
                .switch_hits()
                .get(app.switch_cursor)
                .and_then(|i| app.rows.get(*i).map(|r| r.id.clone()));
            app.switching = false;
            match id {
                Some(id) => Action::OpenChannel(id),
                None => {
                    app.status = "nothing matches".into();
                    Action::None
                }
            }
        }
        KeyCode::Char(c) if !key.modifiers.contains(KeyModifiers::CONTROL) => {
            app.switch_query.push(c);
            app.switch_cursor = 0;
            Action::None
        }
        _ => Action::None,
    }
}

/// The bookmarks list: j/k or the arrows move, enter hands the link to the desktop's
/// opener, esc or `b` closes.
fn bookmark_keys(app: &mut App, key: KeyEvent) -> Action {
    match key.code {
        KeyCode::Esc | KeyCode::Char('b') => {
            app.bookmarks_open = false;
            Action::None
        }
        KeyCode::Up | KeyCode::Char('k') => {
            app.bookmark_cursor = app.bookmark_cursor.saturating_sub(1);
            Action::None
        }
        KeyCode::Down | KeyCode::Char('j') => {
            if app.bookmark_cursor + 1 < app.bookmarks.len() {
                app.bookmark_cursor += 1;
            }
            Action::None
        }
        KeyCode::Enter => {
            let link = app
                .bookmarks
                .get(app.bookmark_cursor)
                .map(|b| b.link.clone())
                .unwrap_or_default();
            if link.is_empty() {
                app.status = "that bookmark has no link".into();
                Action::None
            } else {
                Action::OpenLink(link)
            }
        }
        _ => Action::None,
    }
}

/// The pins list: j/k or the arrows move, enter jumps to that message when it is in
/// the page on screen, esc or `p` closes the list.
fn pin_keys(app: &mut App, key: KeyEvent) -> Action {
    match key.code {
        KeyCode::Esc | KeyCode::Char('p') => {
            app.pins_open = false;
            Action::None
        }
        KeyCode::Up | KeyCode::Char('k') => {
            app.pin_cursor = app.pin_cursor.saturating_sub(1);
            Action::None
        }
        KeyCode::Down | KeyCode::Char('j') => {
            if app.pin_cursor + 1 < app.pins.len() {
                app.pin_cursor += 1;
            }
            Action::None
        }
        KeyCode::Enter => {
            let ts = app.pins.get(app.pin_cursor).map(|p| p.ts.clone());
            app.pins_open = false;
            match ts.and_then(|ts| app.messages().iter().position(|m| m.ts == ts)) {
                Some(i) => {
                    app.msg_cursor = i;
                    app.focus = Focus::Main;
                    app.composer_focus = false;
                    Action::None
                }
                None => {
                    app.status = "that pin is not in the page on screen".into();
                    Action::None
                }
            }
        }
        _ => Action::None,
    }
}

/// The reaction picker: arrows or hjkl move by one and by a row, Enter adds the
/// emoji under the cursor to the message it was opened on, backspace removes it,
/// Esc cancels.
/// The composer's emoji picker. The grid is the reaction picker's, the keys are the same, and
/// only what enter does differs: it writes the shortcode into the draft.
fn emoji_keys(app: &mut App, key: KeyEvent) -> Action {
    let rows = app.emoji_rows();
    let last = rows.len().saturating_sub(1);
    match key.code {
        KeyCode::Esc => {
            app.emoji_picking = false;
            app.emoji_query.clear();
            Action::None
        }
        // `1`-`6` pick a skin tone for the emoji under the cursor, and the choice is remembered for
        // the session (10.6). The digits come before the typing arm, because a tone is the one thing
        // a digit means here (review-log 428).
        KeyCode::Char(c @ '1'..='6') if !key.modifiers.contains(KeyModifiers::CONTROL) => {
            app.emoji_tone = c as u8 - b'0';
            Action::None
        }
        // Typing narrows the grid, which 10.6 asks for and the overlay had no line for. The
        // letters that used to walk the cursor now type, and the arrows move: the footer has
        // always said `arrows move`, so this is the reading the screen already promised
        // (review-log 418).
        KeyCode::Char(c) if !key.modifiers.contains(KeyModifiers::CONTROL) => {
            app.emoji_query.push(c);
            app.react_cursor = 0;
            Action::None
        }
        KeyCode::Backspace => {
            app.emoji_query.pop();
            app.react_cursor = 0;
            Action::None
        }
        KeyCode::Left => {
            app.react_cursor = app.react_cursor.saturating_sub(1);
            Action::None
        }
        KeyCode::Right => {
            if app.react_cursor < last {
                app.react_cursor += 1;
            }
            Action::None
        }
        KeyCode::Up => {
            app.react_cursor = app.react_cursor.saturating_sub(crate::app::EMOJI_COLS);
            Action::None
        }
        KeyCode::Down => {
            app.react_cursor = (app.react_cursor + crate::app::EMOJI_COLS).min(last);
            Action::None
        }
        KeyCode::Enter => {
            if let Some((name, _)) = rows.get(app.react_cursor) {
                // The workspace's own emoji are already `:name:` and take no tone; the built-ins go
                // through the session's tone (review-log 428).
                let shortcode = if name.starts_with(':') {
                    format!("{} ", name)
                } else {
                    format!("{} ", app.emoji_shortcode(name))
                };
                app.draft_insert(&shortcode);
            }
            app.emoji_picking = false;
            Action::Typing
        }
        _ => Action::None,
    }
}

fn react_keys(app: &mut App, key: KeyEvent) -> Action {
    let rows = app.emoji_rows();
    let last = rows.len().saturating_sub(1);
    match key.code {
        KeyCode::Esc => {
            app.reacting = false;
            app.emoji_query.clear();
            Action::None
        }
        // The same query line as the composer's picker, because 10.6 says the two modes share
        // the overlay (review-log 418).
        // `1`-`6` pick a skin tone, the same key and the same session memory as the composer's
        // picker, because 10.6 says the two modes share the overlay (review-log 428).
        KeyCode::Char(c @ '1'..='6') if !key.modifiers.contains(KeyModifiers::CONTROL) => {
            app.emoji_tone = c as u8 - b'0';
            Action::None
        }
        KeyCode::Char(c) if !key.modifiers.contains(KeyModifiers::CONTROL) => {
            app.emoji_query.push(c);
            app.react_cursor = 0;
            Action::None
        }
        KeyCode::Left => {
            app.react_cursor = app.react_cursor.saturating_sub(1);
            Action::None
        }
        KeyCode::Right => {
            if app.react_cursor < last {
                app.react_cursor += 1;
            }
            Action::None
        }
        KeyCode::Up => {
            app.react_cursor = app.react_cursor.saturating_sub(crate::app::EMOJI_COLS);
            Action::None
        }
        KeyCode::Down => {
            app.react_cursor = (app.react_cursor + crate::app::EMOJI_COLS).min(last);
            Action::None
        }
        // Backspace takes back a character while there is one to take back, and takes the
        // reaction away once the line is empty: the same key, the narrower meaning first, which
        // is the rule the file picker already follows (review-log 418).
        KeyCode::Backspace if !app.emoji_query.is_empty() => {
            app.emoji_query.pop();
            app.react_cursor = 0;
            Action::None
        }
        // Enter adds the reaction under the cursor; backspace takes it away, for
        // when the reaction is already there and the user wants it gone.
        KeyCode::Enter | KeyCode::Backspace => {
            let name = rows.get(app.react_cursor).map(|(n, _)| n.clone());
            // The message the picker was opened for. The fallback is for the paths that open the
            // overlay without going through a list, and keeps them working (review-log 490).
            let on = app.react_channel.clone().zip(app.react_ts.clone());
            let on = on.or_else(|| {
                app.messages()
                    .get(app.msg_cursor)
                    .map(|m| (m.channel_id.clone(), m.ts.clone()))
            });
            let remove = key.code == KeyCode::Backspace;
            app.reacting = false;
            match (on, name) {
                (Some((channel, ts)), Some(name)) if remove => {
                    Action::Unreact(channel, ts, app.emoji_reaction(&name))
                }
                (Some((channel, ts)), Some(name)) => {
                    Action::React(channel, ts, app.emoji_reaction(&name))
                }
                _ => Action::None,
            }
        }
        _ => Action::None,
    }
}

/// The file picker: arrows move, Enter takes a file (or walks into a folder),
/// Backspace goes up a directory, Esc leaves it alone.
fn pick_keys(app: &mut App, key: KeyEvent) -> Action {
    let join = |app: &App, name: &str| {
        let mut p = std::path::PathBuf::from(&app.pick_dir);
        p.push(name);
        p.to_string_lossy().into_owned()
    };
    match key.code {
        KeyCode::Esc => {
            app.picking = false;
            app.pick_entries.clear();
            app.pick_query.clear();
            Action::None
        }
        // Typing narrows the list, which 10.19 asks for and the picker did not do: it listed the
        // whole directory and a keystroke went nowhere (review-log 415).
        KeyCode::Char(c) if !key.modifiers.contains(KeyModifiers::CONTROL) => {
            app.pick_query.push(c);
            app.pick_cursor = 0;
            Action::None
        }
        KeyCode::Up => {
            app.pick_cursor = app.pick_cursor.saturating_sub(1);
            Action::None
        }
        KeyCode::Down => {
            if app.pick_cursor + 1 < app.pick_visible().len() {
                app.pick_cursor += 1;
            }
            Action::None
        }
        // Backspace takes back a character while there is one to take back, and walks up a
        // directory once the line is empty - the same key, and the narrower meaning first.
        KeyCode::Backspace => {
            if !app.pick_query.is_empty() {
                app.pick_query.pop();
                app.pick_cursor = 0;
                return Action::None;
            }
            let mut p = std::path::PathBuf::from(&app.pick_dir);
            if p.pop() {
                app.pick_dir = p.to_string_lossy().into_owned();
                app.pick_entries = crate::app::pick_entries(&app.pick_dir);
                app.pick_query.clear();
                app.pick_cursor = 0;
            }
            Action::None
        }
        KeyCode::Enter => {
            let name = match app
                .pick_visible()
                .get(app.pick_cursor)
                .and_then(|i| app.pick_entries.get(*i))
            {
                Some(n) => n.clone(),
                None => return Action::None,
            };
            if name.ends_with('/') {
                app.pick_dir = join(app, &name);
                app.pick_entries = crate::app::pick_entries(&app.pick_dir);
                app.pick_query.clear();
                app.pick_cursor = 0;
                Action::None
            } else {
                let path = join(app, &name);
                // The next `Ctrl+O` opens where this one ended (review-log 444).
                app.pick_last = Some(app.pick_dir.clone());
                app.picking = false;
                app.pick_entries.clear();
                Action::Upload(path)
            }
        }
        _ => Action::None,
    }
}

/// The path prompt: one line, a path, Enter. Esc leaves the composer as it was.
fn path_keys(app: &mut App, key: KeyEvent) -> Action {
    match key.code {
        KeyCode::Esc => {
            app.path_prompt = false;
            app.save_to_prompt = false;
            app.keywords_prompt = false;
            app.quiet_prompt = false;
            app.status_prompt = false;
            app.topic_prompt = false;
            app.name_prompt = false;
            app.create_prompt = false;
            app.path_input.clear();
            Action::None
        }
        KeyCode::Enter => {
            let path = app.path_input.trim().to_string();
            app.path_prompt = false;
            app.path_input.clear();
            if app.status_prompt {
                app.status_prompt = false;
                app.own_status = path.clone();
                // An empty status is a cleared one, which is a thing Slack understands.
                return Action::SetStatus(path);
            }
            if app.topic_prompt {
                app.topic_prompt = false;
                // An empty topic is a cleared one, which is a thing Slack understands.
                return Action::SetTopic(path);
            }
            if app.create_prompt {
                app.create_prompt = false;
                if path.is_empty() {
                    app.status = "a channel needs a name".into();
                    return Action::None;
                }
                return Action::CreateChannel(path);
            }
            if app.name_prompt {
                app.name_prompt = false;
                // Slack will not take an empty name, so an empty line is not sent: it says
                // so instead of asking and having the sidecar refuse.
                if path.is_empty() {
                    app.status = "a channel needs a name".into();
                    return Action::None;
                }
                return Action::Rename(path);
            }
            if app.quiet_prompt {
                app.quiet_prompt = false;
                // An empty line is no quiet hours, which is what `off` means on the row.
                app.ui.set("quiet hours", &path);
                app.save_ui();
                app.status = match app.quiet_hours() {
                    Some((from, to)) => format!(
                        "quiet {}:{:02} to {}:{:02}",
                        from / 60,
                        from % 60,
                        to / 60,
                        to % 60
                    ),
                    None if path.trim().is_empty() => "quiet hours off".into(),
                    None => "quiet hours need a window like 22:00-08:00".into(),
                };
                return Action::None;
            }
            if app.keywords_prompt {
                app.keywords_prompt = false;
                // An empty line is an empty list, which is a thing a person may want: it turns
                // keyword matching off without leaving a stray word behind.
                app.ui.set("keywords", &path);
                app.save_ui();
                app.status = if app.keywords().is_empty() {
                    "no keywords".into()
                } else {
                    format!("keywords: {}", app.keywords().join(", "))
                };
                return Action::None;
            }
            if app.save_to_prompt {
                app.save_to_prompt = false;
                if path.is_empty() {
                    return Action::None;
                }
                app.ui.set("save to", &path);
                app.save_ui();
                return Action::None;
            }
            if path.is_empty() {
                Action::None
            } else {
                Action::Upload(path)
            }
        }
        KeyCode::Backspace => {
            app.path_input.pop();
            Action::None
        }
        KeyCode::Char(c) => {
            app.path_input.push(c);
            Action::None
        }
        _ => Action::None,
    }
}

/// The results box opens on the key that asks, with the old answer cleared: it used to stay shut,
/// so a search typed into the input row answered into nothing and the box was a state only the
/// tests ever set (review-log 564).
fn open_search(app: &mut App) {
    app.searching = false;
    // The box takes the keys, so the composer gives them up: with the draft still focused every
    // key went to the draft and the box's own hint - `esc close` - was a promise nothing kept
    // (review-log 565).
    app.composer_focus = false;
    if app.focus != Focus::Main {
        app.focus = Focus::Main;
    }
    app.search_open = true;
    // 10.8's `searching` state keeps the previous answer on screen and dims it. Clearing it here
    // made the pane empty on every ask, which reads as a search that failed (review-log 581).
    app.search_cursor = 0;
    app.search_page = 1;
    // the two local kinds are drawn from what is loaded, so there is nothing to wait for (review-log
    // 578, 745).
    app.search_pending = search_asks(&app.search_kind);
}

/// whether a kind is asked of slack. people and channels are filters over what the client holds
/// (review-log 569).
fn search_asks(kind: &str) -> bool {
    kind == "messages" || kind == "files"
}

/// 10.8's four kinds, in the order the spec lists them: messages, files, people, channels. The two
/// local ones are filters over the directory the client holds, so only the first two are asked of
/// the server (review-log 569). The cycle is a function of its own so a test can walk it without
/// going through the key handling.
fn next_search_kind(kind: &str) -> &'static str {
    match kind {
        "messages" => "files",
        "files" => "people",
        "people" => "channels",
        _ => "messages",
    }
}

fn search_keys(app: &mut App, key: KeyEvent) -> Action {
    match key.code {
        KeyCode::Esc => {
            app.searching = false;
            app.search_query.clear();
            Action::None
        }
        KeyCode::Enter => {
            let q = app.search_query.trim().to_string();
            if q.is_empty() {
                app.searching = false;
                Action::None
            } else {
                open_search(app);
                Action::Search(q)
            }
        }
        KeyCode::Backspace => {
            app.search_query.pop();
            Action::None
        }
        // Tab flips between messages and files, which the sidecar takes as one command
        // with a kind (`search{query, kind}`). A query already typed is asked again under
        // the new kind: the header says which kind the list is, and a list of message hits
        // under `files` is an answer to a question nobody asked.
        KeyCode::Tab => {
            // 10.8's four kinds, in the order the spec lists them. The two local ones - people and
            // channels - are filters over the directory the client already holds, so Tab asks the
            // server only for the two it answers (review-log 569).
            app.search_kind = next_search_kind(&app.search_kind).to_string();
            let q = app.search_query.trim().to_string();
            if q.is_empty() || (app.search_kind != "messages" && app.search_kind != "files") {
                Action::None
            } else {
                app.search_page = 1;
                app.search_pending = true;
                Action::Search(q)
            }
        }
        KeyCode::Char(c) => {
            app.search_query.push(c);
            Action::None
        }
        _ => Action::None,
    }
}

/// `t` and Enter on a message open its thread, and close the one that is open. The
/// root ts is the message's own `thread_ts` when it is a reply, so opening a reply
/// lands in the thread it belongs to rather than in a thread rooted at itself.
fn open_or_close_thread(app: &mut App) -> Action {
    // 6's state table: in a channel this user is not in, the key offers to join it rather than
    // opening a thread in a conversation they cannot take part in (review-log 509).
    if !app.open_member() {
        if let Some(id) = app.open_row().map(|r| r.id.clone()) {
            return Action::Join(id);
        }
    }
    if app.thread_open {
        app.close_thread();
        return Action::None;
    }
    let m = match app.messages().get(app.msg_cursor) {
        Some(m) => m,
        None => return Action::None,
    };
    let root = m.thread_ts.clone().unwrap_or_else(|| m.ts.clone());
    let channel = m.channel_id.clone();
    // Open the pane now, empty, rather than when the reply lands: the second press of
    // `t` closes it, and until the page arrives it says there are no replies yet.
    // words typed for the channel are not a reply, so they wait there (review-log 698).
    app.move_words(|app| {
        app.thread_root = Some(root.clone());
        // with the root and not when the page lands: a reply can be sent before then (review-log 693).
        app.thread_channel = Some(channel.clone());
    });
    app.thread_messages.clear();
    app.thread_participants.clear();
    app.thread_to(0);
    app.new_replies = 0;
    app.thread_open = true;
    Action::OpenThread(channel, root)
}

/// The thread pane's own keys, once `Tab` has put the focus in it (5.3). It is a list, so it moves
/// like the main list - `j`/`k`, the page keys, `g g` and `G` - over its own cursor, which is the
/// whole point of giving it focus: a thread longer than the pane needs a cursor that is not the
/// message selection behind it (review-log 486).
/// 5.4's resize keys: `Ctrl+Shift+←`/`→` for the sidebar and `Ctrl+Shift+↑`/`↓` for the thread
/// pane, in two-column steps, persisted. `↑` and `→` give the pane more room, `↓` and `←` less.
/// `None` when the key is not one of them, so the rest of the dispatch is untouched.
fn resize_key(app: &mut App, key: KeyEvent) -> Option<Action> {
    let both = key.modifiers.contains(KeyModifiers::CONTROL)
        && key.modifiers.contains(KeyModifiers::SHIFT);
    if !both {
        return None;
    }
    const STEP: i64 = 2;
    match key.code {
        KeyCode::Left | KeyCode::Right => {
            let now = app.sidebar_cols() as i64;
            let want = if matches!(key.code, KeyCode::Right) {
                now + STEP
            } else {
                now - STEP
            };
            let clamped = want.clamp(App::SIDEBAR_MIN_W as i64, App::SIDEBAR_MAX_W as i64);
            app.ui.set_i64("sidebar width", clamped);
            Some(Action::None)
        }
        KeyCode::Up | KeyCode::Down => {
            let now = app.thread_pct() as i64;
            let want = if matches!(key.code, KeyCode::Up) {
                now + STEP
            } else {
                now - STEP
            };
            let clamped = want.clamp(30, 80);
            app.ui.set_i64("thread pane width", clamped);
            Some(Action::None)
        }
        _ => None,
    }
}

/// The older page of the open thread, when the sidecar said there is one: 10.4's "replies page
/// upward like the main list", which the pane never asked for until review-log 504. One ask at a
/// time, so a held `k` cannot queue a page per keystroke.
fn thread_older(app: &mut App) -> Action {
    if app.thread_paging {
        return Action::None;
    }
    let (Some(channel), Some(root), Some(cursor)) = (
        app.thread_channel.clone(),
        app.thread_root.clone(),
        app.thread_next.clone(),
    ) else {
        return Action::None;
    };
    app.thread_paging = true;
    Action::ThreadOlder(channel, root, cursor)
}

/// Follow the open thread, or stop. The thread's own channel goes with its root (review-log 698).
fn follow_thread(app: &App) -> Action {
    match (app.thread_channel.clone(), app.thread_root.clone()) {
        (Some(channel), Some(root)) => Action::FollowThread(channel, root, !app.thread_following),
        _ => Action::None,
    }
}

fn thread_keys(app: &mut App, key: KeyEvent) -> Action {
    // `g g` is read from the same pending flag the main list uses. The two panes never have the
    // keys at once, so one flag is enough and a second one would be a second thing to reset.
    let pending_g = app.pending_g;
    app.pending_g = false;
    match key.code {
        // A delete waiting for its second press is cancelled by `esc` before `esc` means "leave the
        // pane", which is the order the message list uses (review-log 489).
        KeyCode::Esc if app.deleting.is_some() => {
            app.deleting = None;
            Action::None
        }
        // Out of the pane, with the thread still open: 5.3's rule, and the reason `Esc` here is not
        // the `Esc` that closes things.
        KeyCode::Tab | KeyCode::Esc => {
            app.focus = Focus::Main;
            Action::None
        }
        // a message taller than the pane is read by line before the cursor leaves it. the counts move
        // here too, so keys that arrive between two frames each move one line.
        KeyCode::Up | KeyCode::Char('k') if app.thread_line.get() > 0 => {
            app.thread_line.set(app.thread_line.get() - 1);
            app.thread_below.set(app.thread_below.get() + 1);
            Action::None
        }
        KeyCode::Down | KeyCode::Char('j') if app.thread_below.get() > 0 => {
            app.thread_line.set(app.thread_line.get() + 1);
            app.thread_below.set(app.thread_below.get() - 1);
            Action::None
        }
        // Walking up past the first loaded reply asks for the page before it (review-log 504).
        KeyCode::Up | KeyCode::Char('k') => {
            if app.thread_cursor == 0 {
                return thread_older(app);
            }
            app.thread_to(app.thread_cursor.saturating_sub(1));
            // reading upward, the line above is the last one of the message above (review-log 704).
            app.thread_end.set(true);
            Action::None
        }
        KeyCode::Down | KeyCode::Char('j') => {
            // on the last message there is nowhere to go, and a scrolled one stays where it is.
            if app.thread_cursor + 1 < app.thread_messages.len() {
                app.thread_to(app.thread_cursor + 1);
            }
            // Walking to the end is being at the end: the count is of replies you have not reached.
            if app.thread_cursor + 1 >= app.thread_messages.len() {
                app.new_replies = 0;
            }
            Action::None
        }
        KeyCode::Char('g') => {
            if pending_g {
                app.thread_to(0);
            } else {
                app.pending_g = true;
            }
            Action::None
        }
        KeyCode::Char('G') => {
            app.thread_to(app.thread_messages.len().saturating_sub(1));
            app.new_replies = 0;
            Action::None
        }
        KeyCode::Char('d') if key.modifiers.contains(KeyModifiers::CONTROL) => {
            let last = app.thread_messages.len().saturating_sub(1);
            let to = (app.thread_cursor + app.history_page()).min(last);
            if to != app.thread_cursor {
                app.thread_to(to);
            }
            Action::None
        }
        KeyCode::Char('u') if key.modifiers.contains(KeyModifiers::CONTROL) => {
            // from the middle of a long root the top of it comes first.
            if app.thread_cursor == 0 && app.thread_line.get() == 0 {
                return thread_older(app);
            }
            app.thread_to(app.thread_cursor.saturating_sub(app.history_page()));
            Action::None
        }
        // `d` or `⌫` deletes the reply under the cursor, on a second press, which is 10.4's key and
        // the list's rule. It is the same two-press confirm, keyed on the pane's cursor rather than
        // on the message selection behind it (review-log 489).
        KeyCode::Char('d') | KeyCode::Backspace
            if !key.modifiers.contains(KeyModifiers::CONTROL) =>
        {
            let mine = app
                .thread_messages
                .get(app.thread_cursor)
                .map(|m| app.mine(m));
            let on = match mine {
                Some(true) => app
                    .thread_messages
                    .get(app.thread_cursor)
                    .map(|m| (m.channel_id.clone(), m.ts.clone())),
                Some(false) => {
                    app.status = "not your message".into();
                    return Action::None;
                }
                None => None,
            };
            match (on, app.deleting.clone()) {
                (Some((channel, ts)), Some(pending)) if pending == ts => {
                    app.deleting = None;
                    return Action::Delete(channel, ts);
                }
                (Some((_, ts)), _) => {
                    app.deleting = Some(ts);
                    app.status = "press d again to delete this message".into();
                }
                (None, _) => app.status = "no message to delete".into(),
            }
            Action::None
        }
        // `r` reacts to the reply under the cursor: 10.4 names it, and the picker remembers which
        // message it was opened for, so choosing an emoji cannot land on the list behind the pane
        // (review-log 490).
        KeyCode::Char('r') if !key.modifiers.contains(KeyModifiers::CONTROL) => {
            let Some(m) = app.thread_messages.get(app.thread_cursor) else {
                app.status = "no message to react to".into();
                return Action::None;
            };
            app.react_ts = Some(m.ts.clone());
            app.react_channel = Some(m.channel_id.clone());
            app.reacting = true;
            app.react_cursor = 0;
            app.emoji_query.clear();
            if !app.emoji_asked {
                app.emoji_wanted = true;
            }
            Action::None
        }
        // 10.4: `Enter` jumps to the replies that arrived while the pane was not at its end, which
        // is what the `↓ N new replies` line promises (review-log 499).
        KeyCode::Enter if app.new_replies > 0 => {
            app.thread_to(app.thread_messages.len().saturating_sub(1));
            app.new_replies = 0;
            Action::None
        }
        // `f` follows or unfollows the thread from inside the pane too. 485 wrote 10.4's line as
        // "from either focus" and only the list's arm existed, so the key did nothing with the keys
        // in the pane (review-log 496).
        KeyCode::Char('f') => follow_thread(app),
        // `e` edits the reply under the cursor. The words go into the composer, so the keys go with
        // them: editing from a pane that does not take typing would leave the composer focused and
        // every keystroke still going to the pane (review-log 488).
        KeyCode::Char('e') => match app.thread_messages.get(app.thread_cursor).cloned() {
            Some(m) if !app.mine(&m) => {
                app.status = "not your message".into();
                Action::None
            }
            // its row withholds the words, so the composer must not show them (review-log 704).
            Some(m) if m.is_deleted => {
                app.status = "this message was deleted".into();
                Action::None
            }
            Some(m) => {
                app.begin_edit(&m);
                app.focus = Focus::Main;
                app.status = "editing · ⏎ saves · esc cancels".into();
                Action::None
            }
            None => {
                app.status = "no message to edit".into();
                Action::None
            }
        },
        // `i` is the person card for the reply the cursor is on. 10.4's key list names it, and with
        // the pane focused that reply is the message the keys are about - asking for the card of
        // whatever is selected in the list behind the pane is answering about something else
        // (review-log 487).
        KeyCode::Char('i') => match app
            .thread_messages
            .get(app.thread_cursor)
            .and_then(|m| m.user_id.clone())
        {
            Some(id) if !id.is_empty() => {
                // Open on the press and say `loading`, the same as the list: waiting with nothing on
                // the screen is what makes a key look broken.
                app.person_open = true;
                app.person_asked = false;
                app.person = None;
                Action::Person(id)
            }
            _ => {
                app.status = "no author on this message".into();
                Action::None
            }
        },
        // `t` closes the thread from inside it too, which is 10.4's key and the one a person
        // presses when they are done reading.
        KeyCode::Char('t') => open_or_close_thread(app),
        _ => Action::None,
    }
}

/// The activity view: what Slack says is unread, across channels. It is the audit's sidebar key
/// and it used to answer only from the message list, so the pane whose own key list names `A` did
/// nothing on it (review-log 563).
fn open_activity(app: &mut App) -> Action {
    if app.activity_open {
        app.activity_open = false;
        return Action::None;
    }
    // Open on the press and say `loading`: waiting for the reply with nothing on the screen is what
    // makes a key look broken.
    app.activity_open = true;
    app.activity_loaded = false;
    // The last answer is not shown under `loading`: a stale row beside a waiting line is two claims
    // at once, and the reader cannot tell which one is current.
    app.activity.clear();
    app.activity_cursor = 0;
    // The old warning about stale counts goes with the old counts.
    app.activity_stale = false;
    Action::Activity
}

fn sidebar_keys(app: &mut App, key: KeyEvent) -> Action {
    match key.code {
        KeyCode::Up | KeyCode::Char('k') => {
            app.move_cursor(-1);
            Action::None
        }
        KeyCode::Down | KeyCode::Char('j') => {
            app.move_cursor(1);
            Action::None
        }
        // The audit names `A` on the sidebar, and the sidebar answered nothing on it (review-log 563).
        KeyCode::Char('A') => open_activity(app),
        // 469: left closes the section under the cursor and right opens it, and the client
        // remembers which ones it closed: the next sidebar reply used to open them all again.
        KeyCode::Left | KeyCode::Char('h') => {
            let name = app.section_at_cursor();
            if !name.is_empty() && !app.is_section_collapsed(&name) {
                app.toggle_section(&name);
            }
            Action::None
        }
        KeyCode::Right | KeyCode::Char('l') => {
            // With every row closed the cursor has nothing under it, so right opens the section
            // that was closed last rather than doing nothing at all.
            let at = app.section_at_cursor();
            let name = if !at.is_empty() && app.is_section_collapsed(&at) {
                at
            } else {
                // The cursor is on an open section, or on no row at all because closing took the
                // last one: open the section that was closed last.
                app.last_section()
            };
            if !name.is_empty() && app.is_section_collapsed(&name) {
                app.toggle_section(&name);
            }
            Action::None
        }
        // `n` and `N` jump to the next and previous row with something unread.
        KeyCode::Char('n') => {
            app.move_unread(true);
            Action::None
        }
        KeyCode::Char('N') => {
            app.move_unread(false);
            Action::None
        }
        KeyCode::Enter => {
            let row = app.current_row().map(|r| (r.id.clone(), r.name.clone()));
            match row {
                Some((id, _)) => {
                    if let Some(idx) = app.order.get(app.cursor).copied() {
                        app.open(idx);
                    }
                    Action::OpenChannel(id)
                }
                None => Action::None,
            }
        }
        KeyCode::Char('m') => match app.current_row() {
            Some(r) => Action::MarkRead(r.id.clone()),
            None => Action::None,
        },
        // `x` leaves the channel under the cursor, and it takes two presses: leaving is the one
        // thing in this pane that pressing something else cannot undo. A DM is not a channel you
        // leave - hiding it is a different thing, and this is not it.
        KeyCode::Char('x') => match app
            .current_row()
            .map(|r| (r.id.clone(), r.name.clone(), r.kind))
        {
            Some((id, name, kind)) => {
                if kind == crate::app::RowKind::Dm || kind == crate::app::RowKind::GroupDm {
                    app.status = "a DM is hidden, not left".into();
                    return Action::None;
                }
                if app.leave_armed.as_deref() == Some(id.as_str()) {
                    app.leave_armed = None;
                    Action::Leave(id)
                } else {
                    app.leave_armed = Some(id);
                    app.status = format!("leave #{}? x again to confirm, esc cancels", name);
                    Action::None
                }
            }
            None => Action::None,
        },
        // `X` archives the channel under the cursor. It takes two presses like `x` does,
        // because archiving takes the channel away from everyone in it, and a DM has
        // nothing to archive: hiding it is a different thing and this is not it.
        KeyCode::Char('X') => match app
            .current_row()
            .map(|r| (r.id.clone(), r.name.clone(), r.kind))
        {
            Some((id, name, kind)) => {
                if kind == crate::app::RowKind::Dm || kind == crate::app::RowKind::GroupDm {
                    app.status = "a DM is hidden, not archived".into();
                    return Action::None;
                }
                if app.archive_armed.as_deref() == Some(id.as_str()) {
                    app.archive_armed = None;
                    Action::Archive(id)
                } else {
                    app.archive_armed = Some(id);
                    app.status = format!("archive #{}? X again to confirm, esc cancels", name);
                    Action::None
                }
            }
            None => Action::None,
        },
        KeyCode::Esc | KeyCode::Tab => {
            app.leave_armed = None;
            app.archive_armed = None;
            app.focus = Focus::Main;
            app.composer_focus = false;
            app.composer_focus = true;
            Action::None
        }
        _ => Action::None,
    }
}

fn main_keys(app: &mut App, key: KeyEvent, shift: bool) -> Action {
    // The composer has focus by default, so every printable key is text. Tab or esc
    // moves to the message list, where the command letters live.

    if app.composer_focus {
        return composer_keys(app, key);
    }
    // While a search answer is up, the pane has the keys: Enter opens the channel the
    // selected row came from, which is what a result is for.
    if app.search_open {
        // A files answer is a list of files: the same keys move through it, and enter saves
        // the file, which is what a file row promises. A message hit opens its channel; a
        // file hit has no channel to open.
        if app.search_kind == "files" {
            match key.code {
                KeyCode::Up | KeyCode::Char('k') => {
                    app.search_cursor = app.search_cursor.saturating_sub(1);
                    return Action::None;
                }
                KeyCode::Down | KeyCode::Char('j') => {
                    if app.search_cursor + 1 < app.file_hits.len() {
                        app.search_cursor += 1;
                    } else if (app.file_hits.len() as u64) < app.search_total {
                        return Action::SearchPage(app.search_page + 1);
                    }
                    return Action::None;
                }
                KeyCode::Enter => {
                    // The rows on screen are the previous query's until the new answer lands, so
                    // enter opens nothing while an ask is out (review-log 581).
                    if app.search_pending {
                        return Action::None;
                    }
                    if let Some(hit) = app.file_hits.get(app.search_cursor) {
                        let (id, name) = (hit.id.clone(), hit.name.clone());
                        app.search_open = false;
                        if !id.is_empty() {
                            let file = oblak_store::FileRef {
                                id,
                                name,
                                ..Default::default()
                            };
                            return save_action(app, &file);
                        }
                    }
                    return Action::None;
                }
                _ => {}
            }
        }
        match key.code {
            KeyCode::Up | KeyCode::Char('k') => {
                app.search_cursor = app.search_cursor.saturating_sub(1);
                return Action::None;
            }
            KeyCode::Down | KeyCode::Char('j') => {
                // The local kinds count what the directory gives, so the cursor stops there.
                if app.search_cursor + 1 < app.search_count() as usize {
                    app.search_cursor += 1;
                } else if app.search_kind == "messages"
                    && (app.search_hits.len() as u64) < app.search_total
                {
                    // The end of the page is not the end of the results.
                    return Action::SearchPage(app.search_page + 1);
                }
                return Action::None;
            }
            KeyCode::Tab => {
                // 10.8's Tab cycles the kinds with the answer up, which is when a person wants it.
                // The box had no Tab arm, so the kind could only be changed before the first ask
                // (review-log 570).
                app.search_kind = next_search_kind(&app.search_kind).to_string();
                app.search_cursor = 0;
                app.search_page = 1;
                let q = app.search_query.trim().to_string();
                let asks = search_asks(&app.search_kind) && !q.is_empty();
                // it was set for all four kinds, and nothing answers a kind that asks nobody: people and
                // channels kept `⟳` in the head, dimmed rows and a dead enter (review-log 745).
                app.search_pending = asks;
                return if asks {
                    Action::Search(q)
                } else {
                    Action::None
                };
            }
            KeyCode::Enter => {
                // 10.8's searching state: the rows are the previous answer's while an ask is out,
                // and the dim is the only thing saying so, so enter opens nothing until the new
                // answer lands (review-log 581).
                if app.search_pending {
                    return Action::None;
                }
                // The two local kinds act on their own row: a channel opens, a person opens the
                // same card the message list opens for its author. Without this the cursor moved
                // and the row did nothing (review-log 570).
                if app.search_kind == "channels" || app.search_kind == "people" {
                    let people = app.search_kind == "people";
                    let hit = if people {
                        app.people_hits().into_iter().nth(app.search_cursor)
                    } else {
                        app.channel_hits().into_iter().nth(app.search_cursor)
                    };
                    if let Some((id, _name)) = hit {
                        app.search_open = false;
                        if !id.is_empty() {
                            return if people {
                                Action::Person(id)
                            } else {
                                Action::OpenChannel(id)
                            };
                        }
                    }
                    return Action::None;
                }
                if let Some(hit) = app.search_hits.get(app.search_cursor) {
                    let id = hit.channel_id.clone();
                    // 454: the hit is a message, so entering on it lands there. Opening the
                    // channel and leaving the cursor wherever it was meant searching again by
                    // eye for the line the search had just found.
                    if !hit.ts.is_empty() {
                        app.land_ts = Some(hit.ts.clone());
                    }
                    app.search_open = false;
                    if !id.is_empty() {
                        return Action::OpenChannel(id);
                    }
                }
                return Action::None;
            }
            _ => {}
        }
        // 10.8's answer keeps the keys while it is up. Everything that was not one of the pane's
        // own keys fell through to the list behind it: `d` said `not your message`, `shift+a`
        // opened the activity pane and closed the answer, and a plain letter moved the focus to
        // the composer and typed into the draft while the answer was still on screen (review-log
        // 577).
        if key.code == KeyCode::Esc {
            // 10.8: esc returns to where you were, not to the top. The list's cursor was never
            // moved while the answer was up, and the query stays for the next `ctrl+f`.
            app.search_open = false;
        }
        return Action::None;
    }
    // 452: the filter line takes the keys while it is open, the way every other prompt in this
    // client does. It filters what is already loaded and sends nothing, so enter only puts the
    // keys back on the list.
    if app.filtering {
        return match key.code {
            KeyCode::Esc => {
                app.filtering = false;
                app.filter.clear();
                app.filter_settle();
                Action::None
            }
            KeyCode::Enter => {
                app.filtering = false;
                app.filter_settle();
                Action::None
            }
            KeyCode::Backspace => {
                app.filter.pop();
                app.filter_settle();
                Action::None
            }
            KeyCode::Char(c) if !key.modifiers.contains(KeyModifiers::CONTROL) => {
                app.filter.push(c);
                app.filter_settle();
                Action::None
            }
            _ => Action::None,
        };
    }
    match key.code {
        // Esc drops an edit or a pending delete before anything else.
        KeyCode::Esc if app.editing.is_some() => {
            app.draft_set("");
            app.end_edit();
            app.status = "edit cancelled".into();
            Action::None
        }
        KeyCode::Esc if app.deleting.is_some() => {
            app.deleting = None;
            app.status = "delete cancelled".into();
            Action::None
        }
        // Esc closes an open result pane before it moves the focus.
        KeyCode::Esc if app.search_open => {
            app.search_open = false;
            Action::None
        }
        // 452: esc takes a filter back before it moves the focus, the same way the help search
        // gives up its query first. A filter left running is a list a person has to explain to
        // themselves the next time they look at it.
        KeyCode::Esc if app.filter_on() => {
            app.filter.clear();
            app.filter_settle();
            Action::None
        }
        // 5.3: while a thread is open, `Tab` moves the keys into it and the cursor starts on the
        // newest reply, which is the one a person opened the pane to read. Only while a thread is
        // open: with none, `Tab` keeps whatever it did before (review-log 486).
        KeyCode::Tab if app.thread_open => {
            app.focus = Focus::Thread;
            app.thread_to(app.thread_messages.len().saturating_sub(1));
            Action::None
        }
        // Esc from the message list goes back to the composer, which is where the keys
        // type; a second esc moves the focus to the sidebar.
        KeyCode::Esc => {
            app.composer_focus = true;
            Action::None
        }
        // 453: alt+m mutes the open channel. The spec puts mute on `m`, but `m` is mark-read
        // in both the sidebar and this list, so the mnemonic moves and the spec line follows
        // (review-log 453).
        KeyCode::Char('m') if key.modifiers.contains(KeyModifiers::ALT) => {
            app.toggle_mute_open();
            Action::None
        }
        // 452: `/` narrows what is already loaded, offline and instantly. `ctrl+f` asks the
        // server; this one is the list on the screen.
        KeyCode::Char('/') => {
            app.filtering = true;
            Action::None
        }
        KeyCode::Up | KeyCode::Char('k') => {
            app.move_message(-1);
            Action::None
        }
        KeyCode::Down | KeyCode::Char('j') => {
            app.move_message(1);
            Action::None
        }
        // 457: while a filter is running, n and N walk the matches. A filter that lists the
        // matches but cannot be walked leaves the arrow keys doing the work, and in a long
        // channel most of them are on rows that are not drawn.
        KeyCode::Char('n') if app.filter_on() => {
            match (app.msg_cursor + 1..app.messages().len()).find(|i| app.filter_keeps(*i)) {
                Some(i) => app.msg_cursor = i,
                None => app.status = "no more matches".into(),
            }
            Action::None
        }
        KeyCode::Char('N') if app.filter_on() => {
            match (0..app.msg_cursor).rev().find(|i| app.filter_keeps(*i)) {
                Some(i) => app.msg_cursor = i,
                None => app.status = "no earlier match".into(),
            }
            Action::None
        }
        // `g g` is the first loaded message and `G` the last, and Ctrl+U / Ctrl+D move by a
        // screen, as 8.4 has promised since the spec was written.
        KeyCode::Char('g') if !key.modifiers.contains(KeyModifiers::CONTROL) => {
            if app.pending_g {
                app.pending_g = false;
                // 465: with a filter running, `g g` is the first match and `G` the last, not the
                // first and last loaded message. Landing on a row the filter hides is the same
                // fault `n` and `N` were fixed for: the cursor goes somewhere nobody can see.
                app.msg_cursor = if app.filter_on() {
                    (0..app.messages().len())
                        .find(|i| app.filter_keeps(*i))
                        .unwrap_or(0)
                } else {
                    0
                };
            } else {
                app.pending_g = true;
            }
            Action::None
        }
        KeyCode::Char('G') => {
            app.msg_cursor = if app.filter_on() {
                (0..app.messages().len())
                    .rev()
                    .find(|i| app.filter_keeps(*i))
                    .unwrap_or_else(|| app.messages().len().saturating_sub(1))
            } else {
                app.messages().len().saturating_sub(1)
            };
            Action::None
        }
        KeyCode::Char('u') if key.modifiers.contains(KeyModifiers::CONTROL) => {
            app.msg_cursor = app.msg_cursor.saturating_sub(app.msg_page.get().max(1));
            Action::None
        }
        KeyCode::Char('d') if key.modifiers.contains(KeyModifiers::CONTROL) => {
            let last = app.messages().len().saturating_sub(1);
            app.msg_cursor = (app.msg_cursor + app.msg_page.get().max(1)).min(last);
            Action::None
        }
        // Ctrl+E edits the last message you sent, which is Slack's own key for it.
        KeyCode::Char('e') if key.modifiers.contains(KeyModifiers::CONTROL) => {
            edit_last_message(app)
        }
        // `T` sets the topic of the channel on screen: the header draws it, and this is the pane a
        // person is in when they want to change it. Seeded with what it is now, so a small edit is
        // small - and an empty line clears it.
        KeyCode::Char('T') => match app.open_channel {
            Some(_) => {
                app.path_prompt = true;
                app.topic_prompt = true;
                app.path_input = app.head_topic.clone();
                Action::None
            }
            None => {
                app.status = "open a channel first".into();
                Action::None
            }
        },
        // `E` renames the channel on screen. The header and the sidebar both draw the name,
        // so it is the same prompt shape as `T`, seeded with the name it has now. It is one
        // press rather than two: a rename is not something a person loses messages to.
        KeyCode::Char('E') => match app
            .open_channel
            .and_then(|i| app.rows.get(i).map(|r| r.name.clone()))
        {
            Some(name) => {
                app.path_prompt = true;
                app.name_prompt = true;
                app.path_input = name;
                Action::None
            }
            None => {
                app.status = "open a channel first".into();
                Action::None
            }
        },
        KeyCode::Char('t') => open_or_close_thread(app),
        // `o` on a message with a file saves it and hands it to the opener; a
        // message with no file says so rather than doing nothing.
        KeyCode::Char('o') if !key.modifiers.contains(KeyModifiers::CONTROL) => {
            match app
                .messages()
                .get(app.msg_cursor)
                .and_then(|m| m.files.first().cloned())
            {
                Some(file) => save_action(app, &file),
                None => {
                    app.status = "no file on this message".into();
                    Action::None
                }
            }
        }
        // 10.22: `w` opens the first card's link, through the same `OpenLink` the files pane uses -
        // the desktop's own opener, scheme-checked on the way out. A card with no link is not a card
        // worth a key, and a message with no card says so rather than doing nothing (review-log 646).
        KeyCode::Char('w') => {
            match app
                .messages()
                .get(app.msg_cursor)
                .and_then(|m| m.cards.iter().find(|c| !c.link.is_empty()))
                .map(|c| c.link.clone())
            {
                Some(link) => Action::OpenLink(link),
                None => {
                    app.status = "no link on this message".into();
                    Action::None
                }
            }
        }
        // `f` follows the thread on screen, or stops following it. Only inside a thread: on
        // the message list `f` would be a key that does something to a pane nobody is looking
        // at, which is how a key becomes a mystery.
        // ctrl+o lists the files in the directory the sidecar was started from, so a
        // file can be picked without typing a path at all.
        KeyCode::Char('o') if key.modifiers.contains(KeyModifiers::CONTROL) => {
            open_picker(app);
            Action::None
        }
        KeyCode::Char('f') if app.thread_open => follow_thread(app),
        // `b` lists the channel's bookmarks; enter opens one in the browser, since a
        // terminal cannot draw what a link points at.
        KeyCode::Char('b') if !key.modifiers.contains(KeyModifiers::CONTROL) => {
            if app.bookmarks_open {
                app.bookmarks_open = false;
                return Action::None;
            }
            match app
                .open_channel
                .and_then(|i| app.rows.get(i).map(|r| r.id.clone()))
            {
                Some(_) => {
                    app.bookmarks_open = true;
                    app.bookmarks_loaded = false;
                    Action::Bookmarks
                }
                None => {
                    app.status = "open a channel first".into();
                    Action::None
                }
            }
        }
        // `p` pins the selected message, or unpins it when the client already holds it as
        // pinned. The spec's 8.4 has said pin/unpin all along; the list of pins moved to `P`,
        // because the spec never named a key for the list and the code had taken this one.
        // `u` is the first unread message. The divider was drawn above it and nothing could reach
        // it, so the one thing a person wants on opening a busy channel - where I left off - was
        // the one thing the keys could not get to (review-log 439).
        KeyCode::Char('u') if !key.modifiers.contains(KeyModifiers::CONTROL) => {
            match app.divider_at() {
                Some(i) => {
                    // 466: with a filter running, `u` lands on the first unread message the filter
                    // keeps, or says there is none, rather than on a row the filter hides.
                    let at = if app.filter_on() {
                        (i..app.messages().len()).find(|k| app.filter_keeps(*k))
                    } else {
                        Some(i)
                    };
                    match at {
                        Some(k) => {
                            app.msg_cursor = k;
                            app.status = "first unread".into();
                        }
                        None => app.status = "no unread match under this filter".into(),
                    }
                }
                // The count and the page can disagree: the unread messages may be older than the
                // window that is loaded. Saying `nothing unread here` over a row that says three is
                // the client calling the person wrong (review-log 442).
                None => {
                    let unread = app
                        .open_channel
                        .and_then(|i| app.rows.get(i))
                        .map(|r| r.unread + r.mention)
                        .unwrap_or(0);
                    if unread > 0 {
                        // Going there rather than describing it: the cursor to the top is what makes
                        // the loop ask for an older page, and `apply_history` lands on the divider
                        // when that page arrives (review-log 447).
                        app.jump_unread = true;
                        app.msg_cursor = 0;
                        app.status = format!("{} unread, paging back to them", unread);
                    } else {
                        app.status = "nothing unread here".into();
                    }
                }
            }
            Action::None
        }
        // `v` shows the message's own facts, which the list does not draw (review-log 446).
        KeyCode::Char('v') if !key.modifiers.contains(KeyModifiers::CONTROL) => {
            app.detail_open = true;
            Action::None
        }
        // `m` marks the channel being read, without a trip to the sidebar to find its row: reading a
        // channel is when a person wants it marked, and the key only worked from the sidebar
        // (review-log 442).
        KeyCode::Char('m') if !key.modifiers.contains(KeyModifiers::CONTROL) => {
            match app
                .open_channel
                .and_then(|i| app.rows.get(i))
                .map(|r| r.id.clone())
            {
                Some(id) => {
                    app.status = "marked read".into();
                    Action::MarkRead(id)
                }
                None => Action::None,
            }
        }
        KeyCode::Char('p') if !key.modifiers.contains(KeyModifiers::CONTROL) => {
            let Some(ts) = app.messages().get(app.msg_cursor).map(|m| m.ts.clone()) else {
                app.status = "nothing selected".into();
                return Action::None;
            };
            let pinned = app.pins.iter().any(|p| p.ts == ts);
            Action::Pin(ts, !pinned)
        }
        // `P` lists the channel's pinned messages; a second `P` or esc closes the list.
        KeyCode::Char('P') => {
            if app.pins_open {
                app.pins_open = false;
                return Action::None;
            }
            match app
                .open_channel
                .and_then(|i| app.rows.get(i).map(|r| r.id.clone()))
            {
                Some(_) => {
                    // The pane opens on the press: a key that waits for the answer to show
                    // anything looks like a key that does nothing.
                    app.pins_open = true;
                    app.pins_loaded = false;
                    Action::Pins
                }
                None => {
                    app.status = "open a channel first".into();
                    Action::None
                }
            }
        }
        // `A` is the activity view: what Slack says is unread, across channels.
        KeyCode::Char('A') => open_activity(app),
        // `i` shows who wrote the message under the cursor: the card is one request
        // and says what the row cannot, like the title and the timezone.
        KeyCode::Char('i') if !key.modifiers.contains(KeyModifiers::CONTROL) => {
            match app
                .messages()
                .get(app.msg_cursor)
                .and_then(|m| m.user_id.clone())
            {
                Some(id) if !id.is_empty() => {
                    // Open on the press and say `loading`: waiting for the reply with nothing on the
                    // screen is what makes a key look broken.
                    app.person_open = true;
                    app.person_asked = false;
                    app.person = None;
                    Action::Person(id)
                }
                _ => {
                    app.status = "no author on this message".into();
                    Action::None
                }
            }
        }
        // `e` edits the message under the cursor: its text goes into the composer and
        // Enter saves it back, so the edit is visible before it is sent.
        KeyCode::Char('e') if !key.modifiers.contains(KeyModifiers::CONTROL) => {
            let row = app.messages().get(app.msg_cursor).cloned();
            match row {
                Some(m) if !app.mine(&m) => app.status = "not your message".into(),
                // its row withholds the words, so the composer must not show them (review-log 704).
                Some(m) if m.is_deleted => app.status = "this message was deleted".into(),
                Some(m) => {
                    app.begin_edit(&m);
                    app.status = "editing · ⏎ saves · esc cancels".into();
                }
                None => app.status = "no message to edit".into(),
            }
            Action::None
        }
        // `y` copies the message's text, which is the one thing a terminal client must
        // still be able to do for a message it cannot render.
        KeyCode::Char('y') if !key.modifiers.contains(KeyModifiers::CONTROL) => {
            match app.messages().get(app.msg_cursor) {
                // its row withholds the words, so the clipboard must not have them (review-log 705).
                Some(m) if m.is_deleted => {
                    app.status = "this message was deleted".into();
                    Action::None
                }
                Some(m) if !m.text.trim().is_empty() => Action::Copy(m.text.clone()),
                Some(_) => {
                    app.status = "nothing to copy on this message".into();
                    Action::None
                }
                None => {
                    app.status = "no message selected".into();
                    Action::None
                }
            }
        }
        // Space draws the selected message in full, or folds it back to one row.
        KeyCode::Char(' ') => match app.messages().get(app.msg_cursor) {
            Some(m) if app.expanded.as_deref() == Some(m.ts.as_str()) => {
                app.expanded = None;
                Action::None
            }
            Some(m) if !m.ts.is_empty() => {
                app.expanded = Some(m.ts.clone());
                Action::None
            }
            _ => Action::None,
        },
        // `R` shows who reacted with what: the sidecar resolves the names, so the pane
        // does not have to look them up.
        KeyCode::Char('R') => match app.messages().get(app.msg_cursor).cloned() {
            Some(m) if !m.ts.is_empty() => {
                // Open on the press: a pane that waits for the answer to appear is a key that
                // looks dead on a slow sidecar.
                app.reactions_open = true;
                app.reactions_asked = false;
                app.reactions_detail.clear();
                Action::Reactions(m.ts.clone())
            }
            _ => {
                app.status = "no message selected".into();
                Action::None
            }
        },
        // `l` asks for the message's canonical link and copies it: the sidecar's
        // `permalink` command, which is one request and the link Slack itself would give.
        KeyCode::Char('l') if !key.modifiers.contains(KeyModifiers::CONTROL) => {
            match app.messages().get(app.msg_cursor) {
                Some(m) if !m.ts.is_empty() => Action::Permalink(m.ts.clone()),
                _ => {
                    app.status = "no message selected".into();
                    Action::None
                }
            }
        }
        // `d` deletes the message under the cursor, but only on a second press: one
        // key that erases a message for everyone should never be a slip. Backspace is
        // the same key in the spec's terms, so it does the same thing.
        KeyCode::Char('d') | KeyCode::Backspace
            if !key.modifiers.contains(KeyModifiers::CONTROL) =>
        {
            let mine = app.messages().get(app.msg_cursor).map(|m| app.mine(m));
            let on = match mine {
                Some(true) => app
                    .messages()
                    .get(app.msg_cursor)
                    .map(|m| (m.channel_id.clone(), m.ts.clone())),
                Some(false) => {
                    app.status = "not your message".into();
                    return Action::None;
                }
                None => None,
            };
            match (on, app.deleting.clone()) {
                (Some((channel, ts)), Some(pending)) if pending == ts => {
                    app.deleting = None;
                    return Action::Delete(channel, ts);
                }
                (Some((_, ts)), _) => {
                    app.deleting = Some(ts);
                    app.status = "press d again to delete this message".into();
                }
                (None, _) => app.status = "no message to delete".into(),
            }
            Action::None
        }
        // `r` picks a reaction for the message under the cursor.
        KeyCode::Char('r') if !key.modifiers.contains(KeyModifiers::CONTROL) => {
            if app.messages().get(app.msg_cursor).is_none() {
                app.status = "no message to react to".into();
                return Action::None;
            }
            app.reacting = true;
            let on = app.messages().get(app.msg_cursor).cloned();
            app.react_ts = on.as_ref().map(|m| m.ts.clone());
            app.react_channel = on.map(|m| m.channel_id);
            app.react_cursor = 0;
            app.emoji_query.clear();
            if !app.emoji_asked {
                app.emoji_wanted = true;
            }
            Action::None
        }
        // `a` attaches by typed path, for a file the picker cannot reach.
        KeyCode::Char('a') if !key.modifiers.contains(KeyModifiers::CONTROL) => {
            app.path_prompt = true;
            app.path_input.clear();
            Action::None
        }
        KeyCode::Char('f') if key.modifiers.contains(KeyModifiers::CONTROL) => {
            app.searching = true;
            app.search_open = false;
            app.search_query.clear();
            Action::None
        }
        KeyCode::Enter => {
            // An edit in progress sends the edit, not a new message.
            if let Some(ts) = app.editing.clone() {
                return save_edit(app, ts);
            }
            // A card on screen takes the key before the thread does: 10.7 says `Enter` on a card
            // opens it, and a card is only on screen when the message is read in full, so this
            // cannot take the thread key away from a message nobody opened (review-log 377).
            let card = app
                .messages()
                .get(app.msg_cursor)
                .filter(|m| app.expanded.as_deref() == Some(m.ts.as_str()))
                .and_then(|m| m.files.first().cloned());
            if let Some(file) = card {
                return save_action(app, &file);
            }
            // In the list, enter opens the thread the selected message belongs to, which
            // is what the spec says and what Slack does. Sending is the composer's key.
            open_or_close_thread(app)
        }
        KeyCode::Char(c) => {
            // Shift+Enter is reported as Enter with SHIFT by most terminals; the
            // fallback newline key is Ctrl+J.
            let _ = shift;
            // A printable letter with the list focused starts a message, and the composer
            // takes the keys from here: before this the letter went into the draft while the
            // list kept them, so `h` typed and the next `i` opened a person card over it.
            app.composer_focus = true;
            // The key is then handed to the composer's own rules rather than pushed straight into
            // the draft, so `:` on an empty draft opens the picker and `#`/`@` open completion here
            // exactly as they do when the composer already has the keys. Pushing it meant the list
            // could type a character the composer would have treated as a key (review-log 541).
            let _ = c;
            composer_keys(app, key)
        }
        // There is no arm for `Backspace` here: the delete-message arm above matches every
        // Backspace without CONTROL and returns on every branch, so an arm here could never run.
        // One was here until 542, popping a draft the person was not looking at, and it was dead
        // the whole time - which is worth saying rather than leaving a reader to wonder.
        _ => Action::None,
    }
}

#[cfg(test)]
mod tests {
    // Ctrl+O is attach from either focus - the composer's ctrl block has it and so does the list -
    // and neither path puts an `o` in the draft, which is 8.2's and 8.5's line for it.
    #[test]
    fn ctrl_o_opens_the_picker_from_the_composer_and_from_the_list() {
        let mut app = crate::fixture::app();
        let ctrl_o = KeyEvent::new(KeyCode::Char('o'), KeyModifiers::CONTROL);
        app.composer_focus = true;
        handle(&mut app, ctrl_o);
        assert!(app.picking, "ctrl+o in the composer opens the picker");
        assert_eq!(app.draft, "", "and types nothing");
        app.picking = false;
        app.composer_focus = false;
        handle(&mut app, ctrl_o);
        assert!(app.picking, "ctrl+o from the list opens it too");
        assert_eq!(app.draft, "");
    }

    // Ctrl+J is the newline for a terminal that swallows `Shift+Enter`, which 8.5 says it is
    // (review-log 401).
    #[test]
    fn ctrl_j_is_a_newline() {
        let mut app = crate::fixture::app();
        app.composer_focus = true;
        handle(&mut app, key(KeyCode::Char('a')));
        handle(
            &mut app,
            KeyEvent::new(KeyCode::Char('j'), KeyModifiers::CONTROL),
        );
        handle(&mut app, key(KeyCode::Char('b')));
        assert_eq!(app.draft, "a\nb", "the words are on two lines");
    }

    // The caret: left and right move it and a character lands where it is, which the composer could
    // not do while the draft was append-only - a typo in the middle meant retyping the rest
    // (review-log 433). `None` is the end, so a draft nobody has moved in still appends.
    #[test]
    fn the_caret_moves_and_typing_lands_where_it_is() {
        let mut app = crate::fixture::app();
        app.composer_focus = true;
        for c in "helo".chars() {
            handle(&mut app, key(KeyCode::Char(c)));
        }
        assert_eq!(
            app.caret, None,
            "a draft nobody has moved in types at the end"
        );
        handle(&mut app, key(KeyCode::Left));
        handle(&mut app, key(KeyCode::Char('l')));
        assert_eq!(app.draft, "hello", "the letter lands where the caret is");
        handle(&mut app, key(KeyCode::Backspace));
        assert_eq!(app.draft, "helo", "and backspace takes the one behind it");
        handle(&mut app, key(KeyCode::Home));
        handle(&mut app, key(KeyCode::Char('>')));
        assert_eq!(app.draft, ">helo", "home is the front");
        handle(&mut app, key(KeyCode::End));
        handle(&mut app, key(KeyCode::Char('!')));
        assert_eq!(app.draft, ">helo!", "and end is the back");
    }

    // 8.5: `Alt+Enter` sends to the thread and quotes the selection, the selected words going above
    // the message as `> ` lines (review-log 435).
    #[test]
    fn alt_enter_quotes_the_selection_into_the_thread_message() {
        let mut app = crate::fixture::app();
        app.composer_focus = true;
        for c in "hi there".chars() {
            handle(&mut app, key(KeyCode::Char(c)));
        }
        handle(&mut app, key(KeyCode::Home));
        for _ in 0..3 {
            handle(&mut app, KeyEvent::new(KeyCode::Right, KeyModifiers::SHIFT));
        }
        assert_eq!(
            app.selection(),
            Some((0, 3)),
            "the first three are selected"
        );
        match handle(&mut app, KeyEvent::new(KeyCode::Enter, KeyModifiers::ALT)) {
            Action::SendToThread(text, _, _) => {
                assert_eq!(text, "> hi\nthere", "the quote sits above the words");
            }
            other => panic!("not a thread send: {:?}", other),
        }
        assert_eq!(app.draft, "", "and the composer is empty");
        assert_eq!(app.selection(), None, "with nothing selected");
    }

    // 10.12: `Ctrl+Enter` opens the action list, it lists only what the message under the cursor can
    // do, and a row runs the same key the list binds (review-log 437).
    #[test]
    fn the_action_menu_lists_and_runs_the_keys() {
        let mut app = crate::fixture::app();
        app.composer_focus = false;
        handle(
            &mut app,
            KeyEvent::new(KeyCode::Enter, KeyModifiers::CONTROL),
        );
        assert_eq!(app.menu, Some(0), "the menu is open on its first row");
        let rows = app.menu_rows();
        assert!(
            rows.iter().any(|(l, _)| l == "react"),
            "react is listed: {:?}",
            rows
        );
        assert!(
            rows.iter().any(|(l, k)| l == "react" && *k == 'r'),
            "and says which key does it"
        );
        // The first row is `react`, and running it opens the picker, which is what `r` does.
        handle(&mut app, key(KeyCode::Enter));
        assert_eq!(app.menu, None, "running a row closes the menu");
        assert!(app.reacting, "and react opened the picker");
        // `esc` closes without running anything.
        handle(
            &mut app,
            KeyEvent::new(KeyCode::Enter, KeyModifiers::CONTROL),
        );
        handle(&mut app, key(KeyCode::Esc));
        assert_eq!(app.menu, None, "esc closes it");
    }

    // `u` goes to the first unread message, the one under the `new` divider. The divider was drawn
    // and no key reached it (review-log 439).
    #[test]
    fn u_jumps_to_the_first_unread_message() {
        let mut app = crate::fixture::app();
        let open = app.open_channel.expect("a channel is open");
        let first = app.messages()[0].ts.clone();
        app.rows[open].last_read = first;
        app.msg_cursor = 0;
        assert_eq!(
            app.divider_at(),
            Some(1),
            "the divider is above the second message"
        );
        handle(&mut app, key(KeyCode::Char('u')));
        assert_eq!(app.msg_cursor, 1, "u lands on the first unread");
        // Nothing new: it says so rather than moving the cursor somewhere that is not unread. The
        // count is zeroed too, because the fixture's row carries an unread and a mention of its own
        // and a row that says four with no divider is the other branch (review-log 442).
        app.rows[open].last_read = String::new();
        app.rows[open].unread = 0;
        app.rows[open].mention = 0;
        app.msg_cursor = 0;
        handle(&mut app, key(KeyCode::Char('u')));
        assert_eq!(
            app.msg_cursor, 0,
            "and it does not move when nothing is new"
        );
        assert!(
            app.status.contains("nothing unread"),
            "it says why instead: {}",
            app.status
        );
    }

    // 454: enter on a search hit lands on the message, not just in the channel.
    // 10.8: after `ctrl+f` the keys are the query, not a message. The pane draws no box - it turns
    // the composer line into `⏎ search · tab messages or files · esc cancel` - so a test that looks
    // for a box sees nothing and the frame is the wrong instrument (review-log 546).
    #[test]
    fn typing_after_ctrl_f_goes_into_the_query() {
        let mut app = fixture::app();
        app.composer_focus = true;
        handle(
            &mut app,
            KeyEvent::new(KeyCode::Char('f'), KeyModifiers::CONTROL),
        );
        assert!(
            app.searching,
            "ctrl+f starts a search, which is the typing phase"
        );
        assert!(!app.search_open, "the results pane is not open yet");
        handle(&mut app, key(KeyCode::Char('d')));
        assert_eq!(app.search_query, "d", "the letter is the query");
        assert!(app.draft.is_empty(), "and not a message");
    }

    #[test]
    fn a_search_hit_opens_its_message() {
        let mut app = crate::fixture::app();
        app.composer_focus = false;
        app.search_open = true;
        app.search_hits = vec![crate::app::SearchHit {
            channel_id: "C9".to_string(),
            channel_name: "random".to_string(),
            user_id: Some("U2".to_string()),
            ts: "1700000000.000100".to_string(),
            text: "the deploy went out".to_string(),
        }];
        app.search_cursor = 0;
        let action = handle(&mut app, key(KeyCode::Enter));
        assert!(
            matches!(action, Action::OpenChannel(ref id) if id == "C9"),
            "it opens the channel: {:?}",
            action
        );
        assert_eq!(
            app.land_ts.as_deref(),
            Some("1700000000.000100"),
            "and lands on the message the hit names"
        );
    }

    // 456: the title carries the mention count in front, as 10.13 asks, and a muted channel
    // does not add to it.
    #[test]
    fn the_title_carries_the_mention_count() {
        let mut app = crate::fixture::app();
        let open = app.open_channel.expect("a channel is open");
        for r in app.rows.iter_mut() {
            r.mention = 0;
        }
        app.rows[open].mention = 2;
        let title = app.title();
        assert!(
            title.starts_with("(2) oblak"),
            "the mention count leads: {:?}",
            title
        );
        let id = app.rows[open].id.clone();
        app.toggle_mute(&id);
        assert!(
            !app.title().starts_with("(2)"),
            "a muted channel does not raise it: {:?}",
            app.title()
        );
    }

    // 473: a send that never left the client puts the words back in the composer.
    #[test]
    fn a_send_that_failed_keeps_the_words() {
        let mut app = crate::fixture::app();
        app.draft_set("");
        app.send_failed("the words I wrote", "no sidecar");
        assert_eq!(app.draft, "the words I wrote", "the words come back");
        assert_eq!(app.status, "no sidecar", "and the line says why");
        // A draft already typed is newer than the message that failed, so it stays.
        app.draft_set("something newer");
        app.send_failed("the words I wrote", "no sidecar");
        assert_eq!(
            app.draft, "something newer",
            "a newer draft is not overwritten"
        );
        assert_eq!(
            app.status, "no sidecar · 1 unsent waiting in #general",
            "and the older words wait for it"
        );
    }

    // words that could not be sent come back one at a time as the composer empties, oldest first, and
    // each enter sends one message (review-log 707).
    #[test]
    fn unsent_words_come_back_when_the_composer_is_empty() {
        let mut app = crate::fixture::app();
        app.composer_focus = true;
        app.cloud_drafts = vec![("Dr1".to_string(), "C2".to_string(), "newer".to_string())];
        app.draft_set("newer");
        app.send_failed("first", "no sidecar");
        app.send_failed("second", "no sidecar");
        assert_eq!(app.draft, "newer");
        assert_eq!(app.status, "no sidecar · 2 unsent waiting in #general");

        // a key that leaves words in the composer gives nothing back.
        handle(&mut app, key(KeyCode::Left));
        assert_eq!(app.draft, "newer");

        assert_eq!(
            handle(&mut app, key(KeyCode::Enter)),
            Action::Send("newer".to_string())
        );
        assert_eq!(app.draft, "first");
        assert_eq!(
            app.status,
            "words that were not sent are back in the composer · 1 more waiting in #general"
        );
        // the cloud draft of the message that went is deleted, and the returned words are not saved.
        assert_eq!(app.draft_to_save(), None);
        assert_eq!(app.draft_to_delete(), Some("Dr1".to_string()));

        assert_eq!(
            handle(&mut app, key(KeyCode::Enter)),
            Action::Send("first".to_string())
        );
        assert_eq!(app.draft, "second");
        assert_eq!(
            app.status,
            "words that were not sent are back in the composer"
        );
        // words he has changed are his draft like any other.
        handle(&mut app, key(KeyCode::Char('!')));
        assert_eq!(
            app.draft_to_save(),
            Some(("C2".to_string(), "second!".to_string()))
        );
        assert_eq!(app.draft_to_delete(), None);
        assert_eq!(
            handle(&mut app, key(KeyCode::Enter)),
            Action::Send("second!".to_string())
        );
        assert_eq!(app.draft, "", "none are left");
    }

    // a send that fails after it made room for waiting words joins the end of the line, and keeps its
    // cloud draft because it did not go (review-log 707).
    #[test]
    fn a_failed_send_waits_behind_the_words_it_made_room_for() {
        let mut app = crate::fixture::app();
        app.composer_focus = true;
        app.cloud_drafts = vec![("Dr1".to_string(), "C2".to_string(), "newer".to_string())];
        app.draft_set("newer");
        app.send_failed("first", "no sidecar");
        handle(&mut app, key(KeyCode::Enter));
        assert_eq!(app.draft, "first");
        // the loop's own answer to the send, with no sidecar to take it.
        app.send_refused(Some("C2".to_string()), "newer", "no sidecar");
        assert_eq!(app.draft, "first");
        assert_eq!(app.status, "no sidecar · 1 unsent waiting in #general");
        assert_eq!(app.draft_to_delete(), None);
        handle(&mut app, key(KeyCode::Enter));
        assert_eq!(app.draft, "newer");
    }

    // clearing the line with backspace brings waiting words back, and a backspace still held down does
    // not delete them (review-log 707).
    #[test]
    fn a_held_backspace_does_not_delete_the_words_that_came_back() {
        let mut app = crate::fixture::app();
        app.composer_focus = true;
        app.draft_set("ab");
        app.send_failed("first", "no sidecar");
        for _ in 0..5 {
            handle(&mut app, key(KeyCode::Backspace));
        }
        assert_eq!(app.draft, "first");
        assert_eq!(app.caret, Some(0));
    }

    // two refused edits of one message: the first is the edit's own words, the second waits for it, and
    // `e` brings them back in turn before the message's own (review-log 707).
    #[test]
    fn unsent_edits_come_back_with_their_message() {
        let mut app = crate::fixture::app();
        app.self_id = "aarav".to_string();
        let place = "C2/edit/1766000300.000400".to_string();
        app.send_refused(Some(place.clone()), "one", "ratelimited");
        assert_eq!(
            app.status,
            "ratelimited · the words are kept with their message"
        );
        app.send_refused(Some(place), "two", "ratelimited");
        assert_eq!(
            app.status,
            "ratelimited · 1 unsent waiting in an edit in #general"
        );
        assert_eq!(app.draft, "", "the channel's composer gets neither");
        for words in ["one", "two", "on it"] {
            app.composer_focus = false;
            handle(&mut app, key(KeyCode::Char('e')));
            assert_eq!(app.draft, words);
            assert_eq!(
                handle(&mut app, key(KeyCode::Enter)),
                Action::Edit(
                    "C2".to_string(),
                    "1766000300.000400".to_string(),
                    words.to_string()
                )
            );
            assert_eq!(app.draft, "");
        }
    }

    // his call, 31 dec: the first esc cancels the edit and leaves the composer where it is, the
    // second leaves the composer. one press never both drops an edit and takes the keys away.
    #[test]
    fn the_first_esc_cancels_an_edit_and_the_second_leaves_the_composer() {
        let mut app = crate::fixture::app();
        app.composer_focus = true;
        app.editing = Some("100.0".to_string());
        app.draft_set("changed words");
        let _ = handle(&mut app, key(KeyCode::Esc));
        assert_eq!(app.editing, None, "the edit is cancelled");
        assert!(app.composer_focus, "the composer keeps the keys");
        let _ = handle(&mut app, key(KeyCode::Esc));
        assert!(!app.composer_focus, "the second press leaves the composer");
    }

    // 472: the same limit on an edit, and the edit stays armed so the words are not stranded in
    // a composer that has forgotten what it was editing.
    #[test]
    fn an_edit_over_the_limit_is_refused() {
        let mut app = crate::fixture::app();
        app.composer_focus = true;
        app.editing = Some("100.0".to_string());
        app.draft_set(&"x".repeat(4001));
        let action = handle(&mut app, key(KeyCode::Enter));
        assert!(
            matches!(action, Action::None),
            "nothing was sent: {:?}",
            action
        );
        assert_eq!(
            app.draft.chars().count(),
            4001,
            "the words are still in the composer"
        );
        assert_eq!(
            app.editing.as_deref(),
            Some("100.0"),
            "and the edit is still armed"
        );
        assert!(app.status.contains("limit is 4000"), "{}", app.status);
    }

    // 471: a message over the limit is not sent, the draft keeps the words, and the status says
    // how many characters there are. At the limit it sends.
    #[test]
    fn a_message_over_the_limit_is_not_sent() {
        let mut app = crate::fixture::app();
        app.composer_focus = true;
        app.draft_set(&"x".repeat(4001));
        let action = handle(&mut app, key(KeyCode::Enter));
        assert!(
            matches!(action, Action::None),
            "nothing was sent: {:?}",
            action
        );
        assert_eq!(
            app.draft.chars().count(),
            4001,
            "and the words are still in the composer"
        );
        assert!(
            app.status.contains("4001"),
            "with the count: {}",
            app.status
        );
        app.draft_set(&"x".repeat(4000));
        let action = handle(&mut app, key(KeyCode::Enter));
        assert!(
            matches!(action, Action::Send(_)),
            "the limit itself is allowed: {:?}",
            action
        );
    }

    // 479: a dead connection forgets the send that was waiting on it, because the next process
    // numbers its requests from zero again.
    #[test]
    fn a_lost_connection_forgets_the_waiting_send() {
        let mut app = crate::fixture::app();
        app.send_wait = vec![(3, "words from the old process".to_string(), None)];
        app.connection_lost();
        assert!(
            app.send_wait.is_empty(),
            "the waiting send goes with the connection"
        );
        assert_eq!(app.draft, "", "and is not given back");
        assert_eq!(app.drafts, Vec::<(String, String)>::new());
    }

    // a send that was on its way when the connection died is not sent again and not given back, and the
    // line says that it may not have gone and where it was for (review-log 713).
    #[test]
    fn a_send_lost_with_the_connection_is_said() {
        let edit = "C2/edit/1766000300.000400";
        for (places, said) in [
            (vec![Some("C2")], "a send to #general may not have gone"),
            (
                vec![Some("C2/1766000000.000100")],
                "a send to a thread in #general may not have gone",
            ),
            (vec![Some(edit)], "an edit in #general may not have gone"),
            (vec![Some("D1")], "a send to alice may not have gone"),
            (vec![None], "a send may not have gone"),
            (
                vec![Some("C2"), Some("C1"), Some("C2")],
                "3 sends may not have gone: #general, #pxl",
            ),
            (vec![], ""),
        ] {
            let mut app = crate::fixture::app();
            app.send_wait = places
                .iter()
                .map(|p| (3, "hello".to_string(), p.map(str::to_string)))
                .collect();
            app.status.clear();
            app.connection_lost();
            assert_eq!(app.status_line(), said);
            assert_eq!(app.draft, "");
        }
    }

    // the lines about the restart do not take its place, and it stays until he has been at the keys on a
    // connection that works (review-log 713).
    #[test]
    fn a_lost_send_is_said_until_he_is_back_at_the_keys() {
        use oblak_protocol::SessionState::{Connecting, Dead, Live};
        let t0 = std::time::Instant::now();
        let at = |secs: u64| t0 + std::time::Duration::from_secs(secs);
        let mut app = crate::fixture::app();
        app.send_wait = vec![(3, "hello".to_string(), Some("C2".to_string()))];
        app.state = Dead;
        app.status = "sidecar stopped, retrying in 1s".to_string();
        app.connection_lost();
        app.tend_status(at(0));
        assert_eq!(
            app.status_line(),
            "a send to #general may not have gone · sidecar stopped, retrying in 1s"
        );
        handle(&mut app, key(KeyCode::Char('j')));
        app.state = Connecting;
        app.status = "waiting for the sidecar".to_string();
        app.tend_status(at(20));
        assert_eq!(
            app.status_line(),
            "a send to #general may not have gone · waiting for the sidecar"
        );
        app.state = Live;
        app.tend_status(at(21));
        app.tend_status(at(3600));
        assert_eq!(
            app.status_line(),
            "a send to #general may not have gone",
            "no key has come since the connection did"
        );
        handle(&mut app, key(KeyCode::Char('j')));
        app.tend_status(at(3601));
        assert_eq!(app.status_line(), "");
    }

    // a sentence is on the status line for eight seconds, and a new one has eight of its own
    // (review-log 713).
    #[test]
    fn a_status_goes_after_eight_seconds() {
        let t0 = std::time::Instant::now();
        let at = |secs: u64| t0 + std::time::Duration::from_secs(secs);
        let mut app = crate::fixture::app();
        app.status = "marked read".to_string();
        app.tend_status(at(0));
        app.tend_status(at(7));
        assert_eq!(app.status, "marked read");
        app.status = "nothing unread".to_string();
        app.tend_status(at(8));
        app.tend_status(at(15));
        assert_eq!(app.status, "nothing unread");
        app.tend_status(at(16));
        assert_eq!(app.status, "");
        // the same words again are a new sentence.
        app.status = "nothing unread".to_string();
        app.tend_status(at(17));
        app.tend_status(at(24));
        assert_eq!(app.status, "nothing unread");
        app.tend_status(at(25));
        assert_eq!(app.status, "");
    }

    // the same sentence said again while it is still up has eight seconds from then, also when another
    // one came between them before the loop looked. looking at it is not saying it (review-log 714).
    #[test]
    fn a_status_said_again_starts_its_eight_seconds_again() {
        let t0 = std::time::Instant::now();
        let at = |secs: u64| t0 + std::time::Duration::from_secs(secs);
        let says: [fn(&mut App); 3] = [
            |app| app.status = "nothing unread".into(),
            |app| app.status = format!("nothing {}", "unread"),
            |app| {
                app.status = "marked read".into();
                app.status = "nothing unread".into();
            },
        ];
        for (i, say) in says.into_iter().enumerate() {
            let mut app = crate::fixture::app();
            say(&mut app);
            app.tend_status(at(0));
            app.tend_status(at(5));
            say(&mut app);
            app.tend_status(at(6));
            app.tend_status(at(13));
            assert_eq!(app.status, "nothing unread", "{}", i);
            app.tend_status(at(14));
            assert_eq!(app.status, "", "{}", i);
        }
    }

    // a line that says what a second press does stays while the press is waited for, and so does the
    // reason there is no connection. once it is settled the eight seconds start (review-log 713).
    #[test]
    fn a_status_that_is_still_true_stays() {
        use oblak_protocol::SessionState::{Connecting, Dead, Expired, Live, Offline};
        let t0 = std::time::Instant::now();
        let at = |secs: u64| t0 + std::time::Duration::from_secs(secs);
        let arms: [fn(&mut App, bool); 5] = [
            |app, on| app.mark_armed = on,
            |app, on| app.sign_out_armed = on,
            |app, on| app.leave_armed = on.then(|| "C2".to_string()),
            |app, on| app.archive_armed = on.then(|| "C2".to_string()),
            |app, on| app.deleting = on.then(|| "1766000300.000400".to_string()),
        ];
        for (i, arm) in arms.into_iter().enumerate() {
            let mut app = crate::fixture::app();
            app.status = "press it again".to_string();
            arm(&mut app, true);
            app.tend_status(at(0));
            app.tend_status(at(3600));
            assert_eq!(app.status, "press it again", "{}", i);
            arm(&mut app, false);
            app.tend_status(at(3607));
            assert_eq!(app.status, "press it again", "{}", i);
            app.tend_status(at(3608));
            assert_eq!(app.status, "", "{}", i);
        }
        for (state, left) in [
            (Connecting, "why"),
            (Dead, "why"),
            (Expired, "why"),
            (Offline, ""),
            (Live, ""),
        ] {
            let mut app = crate::fixture::app();
            app.state = state;
            app.status = "why".to_string();
            app.tend_status(at(0));
            app.tend_status(at(3600));
            assert_eq!(app.status, left, "{:?}", state);
        }
    }

    // 477: opening a channel remembers it, so the next launch can start there.
    #[test]
    fn opening_a_channel_remembers_it() {
        let mut app = crate::fixture::app();
        assert!(app.rows.len() >= 2, "the fixture has two rows");
        app.open(1);
        let want = app.rows[1].id.clone();
        assert_eq!(
            app.last_channel().as_deref(),
            Some(want.as_str()),
            "the id is remembered"
        );
        app.open(0);
        let first = app.rows[0].id.clone();
        assert_eq!(
            app.last_channel().as_deref(),
            Some(first.as_str()),
            "and it follows the reader"
        );
    }

    // 469: left closes the section under the cursor, it stays closed through a rebuild, and
    // right opens it again even when the closed section took the last row with it.
    #[test]
    fn a_section_closed_here_stays_closed() {
        let mut app = crate::fixture::app();
        assert!(!app.sections.is_empty(), "the fixture has a section");
        let name = app.sections[0].name.clone();
        let rows = app.sections[0].rows.len();
        let total = app.rows.len();
        app.cursor = 0;
        // The sidebar keys only reach the sidebar when it has the keys.
        app.focus = crate::app::Focus::Sidebar;
        app.composer_focus = false;
        handle(&mut app, key(KeyCode::Left));
        assert!(app.is_section_collapsed(&name), "the section is closed");
        assert_eq!(
            app.order.len(),
            total - rows,
            "and its rows leave the cursor order"
        );
        app.rebuild_order();
        assert!(
            app.is_section_collapsed(&name),
            "a rebuild does not reopen it, which is the whole point"
        );
        handle(&mut app, key(KeyCode::Right));
        assert!(!app.is_section_collapsed(&name), "right opens it again");
        assert_eq!(app.order.len(), total, "and the rows come back");
    }

    // 466: `u` lands on the first unread message the filter keeps, and says so when there is
    // none rather than moving the cursor to a row that is not on the screen.
    #[test]
    fn u_follows_a_running_filter() {
        let mut app = crate::fixture::app();
        app.composer_focus = false;
        let open = app.open_channel.expect("a channel is open");
        // Three messages with ts the divider can compare: the read marker sits on the first, so
        // the unread ones are 1 and 2, and the filter keeps 0 and 2.
        let base = app.messages()[0].clone();
        let mut a = base.clone();
        a.ts = "100.0".to_string();
        a.text = "deploy one".to_string();
        let mut b = base.clone();
        b.ts = "200.0".to_string();
        b.text = "lunch at one".to_string();
        let mut c = base.clone();
        c.ts = "300.0".to_string();
        c.text = "deploy three".to_string();
        app.set_messages(vec![a, b, c]);
        app.rows[open].last_read = "100.0".to_string();
        app.rows[open].unread = 2;
        app.rows[open].mention = 0;
        assert_eq!(app.divider_at(), Some(1), "the divider is above message 1");
        app.filter = "deploy".to_string();
        handle(&mut app, key(KeyCode::Char('u')));
        assert_eq!(
            app.msg_cursor, 2,
            "the unread row is hidden, so u lands on the first match it keeps"
        );
        app.filter = "nothing-like-this".to_string();
        handle(&mut app, key(KeyCode::Char('u')));
        assert!(
            app.status.contains("no unread match"),
            "and it says so rather than moving: {}",
            app.status
        );
    }

    // 465: with a filter running, `g g` and `G` are the first and last match, not the first and
    // last loaded message.
    #[test]
    fn g_and_shift_g_are_the_first_and_last_match_under_a_filter() {
        let mut app = crate::fixture::app();
        app.composer_focus = false;
        assert!(app.messages().len() >= 2, "the fixture has two messages");
        app.messages_mut()[0].text = "lunch at one".to_string();
        app.messages_mut()[1].text = "the deploy went out".to_string();
        app.filter = "deploy".to_string();
        app.msg_cursor = 0;
        handle(&mut app, key(KeyCode::Char('g')));
        handle(&mut app, key(KeyCode::Char('g')));
        assert_eq!(
            app.msg_cursor, 1,
            "g g lands on the match, not on message 0"
        );
        app.msg_cursor = 0;
        handle(&mut app, key(KeyCode::Char('G')));
        assert_eq!(app.msg_cursor, 1, "and G lands on the last match");
        // Without a filter they are still the ends of what is loaded.
        app.filter.clear();
        app.msg_cursor = 1;
        handle(&mut app, key(KeyCode::Char('g')));
        handle(&mut app, key(KeyCode::Char('g')));
        assert_eq!(app.msg_cursor, 0, "no filter, the first loaded message");
        handle(&mut app, key(KeyCode::Char('G')));
        assert_eq!(
            app.msg_cursor,
            app.messages().len() - 1,
            "and the last loaded message"
        );
    }

    // 464: `n` skips a channel that is muted, by Slack or by alt+m.
    #[test]
    fn n_skips_a_muted_channel() {
        let mut app = crate::fixture::app();
        assert!(app.rows.len() >= 2, "the fixture has two rows");
        for r in app.rows.iter_mut() {
            r.unread = 0;
            r.mention = 0;
            r.muted = false;
        }
        // Three rows with the cursor on the first: the walk starts at the second, so the muted
        // row has to be the one in the middle or the test proves nothing about the skip.
        let mut third = app.rows[1].clone();
        third.id = "C99".to_string();
        third.name = "third".to_string();
        app.rows.push(third);
        app.rows[0].unread = 0;
        app.rows[1].unread = 3;
        app.rows[2].unread = 3;
        app.cursor = 0;
        app.move_unread(true);
        // the cursor is a place in the sidebar's order and not in `rows` (review-log 700).
        let on = |app: &App| app.current_row().unwrap().id.clone();
        assert_eq!(
            on(&app),
            app.rows[1].id,
            "the next unread row is where n goes"
        );
        app.cursor = 0;
        let middle = app.rows[1].id.clone();
        app.toggle_mute(&middle);
        app.move_unread(true);
        assert_eq!(on(&app), app.rows[2].id, "a muted row in between is skipped");
        // The same with Slack's own mute, which arrives on the row rather than in the local list.
        app.muted_local.clear();
        app.rows[1].muted = true;
        app.cursor = 0;
        app.move_unread(true);
        assert_eq!(on(&app), app.rows[2].id, "a row Slack muted is skipped too");
    }

    // 463: alt+u marks the open channel unread from the selected message.
    #[test]
    fn alt_u_marks_unread_from_the_selected_message() {
        let mut app = crate::fixture::app();
        app.composer_focus = false;
        assert!(app.messages().len() >= 2, "the fixture has two messages");
        let open = app.open_channel.expect("a channel is open");
        app.rows[open].unread = 0;
        app.rows[open].mention = 3;
        app.msg_cursor = 1;
        handle(
            &mut app,
            KeyEvent::new(KeyCode::Char('u'), KeyModifiers::ALT),
        );
        assert_eq!(
            app.rows[open].last_read,
            app.messages()[0].ts,
            "the read cursor moves to the message before the selection"
        );
        assert_eq!(
            app.rows[open].unread,
            (app.messages().len() - 1) as u32,
            "and the count is what is left on the screen"
        );
        assert_eq!(
            app.rows[open].mention, 0,
            "a mention is spent by reading it"
        );
        assert_eq!(app.divider_at(), Some(1), "the divider lands on it");
        assert!(
            app.status.contains("unread from here"),
            "and it says so: {}",
            app.status
        );
    }

    // 462: the settings pane opens on the row that was changed last.
    #[test]
    fn the_settings_pane_reopens_on_the_last_row_changed() {
        let mut app = crate::fixture::app();
        handle(
            &mut app,
            KeyEvent::new(KeyCode::Char(','), KeyModifiers::CONTROL),
        );
        assert!(app.settings_open, "the pane opened");
        let at = app
            .settings()
            .iter()
            .position(|r| r.label == "notify me")
            .expect("the notify row exists");
        app.settings_cursor = at;
        let before = app.notify_mode();
        handle(&mut app, key(KeyCode::Right));
        assert_ne!(app.notify_mode(), before, "the value changed");
        handle(
            &mut app,
            KeyEvent::new(KeyCode::Char(','), KeyModifiers::CONTROL),
        );
        assert!(!app.settings_open, "it closed");
        handle(
            &mut app,
            KeyEvent::new(KeyCode::Char(','), KeyModifiers::CONTROL),
        );
        let again = app
            .settings()
            .iter()
            .position(|r| r.label == "notify me")
            .expect("still there");
        assert_eq!(
            app.settings_cursor, again,
            "and it opens on the row that was changed"
        );
    }

    // 461: ctrl+g jumps to the message the toast announced, and says so when there is none.
    #[test]
    fn ctrl_g_jumps_to_what_the_toast_announced() {
        let mut app = crate::fixture::app();
        let action = handle(
            &mut app,
            KeyEvent::new(KeyCode::Char('g'), KeyModifiers::CONTROL),
        );
        assert!(matches!(action, Action::None), "nothing to jump to yet");
        assert!(
            app.status.contains("nothing to jump to"),
            "and it says so: {}",
            app.status
        );
        app.toast_jump = Some(("C7".to_string(), "1700000000.000200".to_string()));
        app.raise_toast("alice mentioned you in #pxl");
        let action = handle(
            &mut app,
            KeyEvent::new(KeyCode::Char('g'), KeyModifiers::CONTROL),
        );
        assert!(
            matches!(action, Action::OpenChannel(ref id) if id == "C7"),
            "it opens the channel the toast named: {:?}",
            action
        );
        assert_eq!(
            app.land_ts.as_deref(),
            Some("1700000000.000200"),
            "and lands on the message"
        );
        assert!(app.toast.is_none(), "the toast goes away with the jump");
    }

    // 460: the quiet window wraps midnight, a window inside one day works, and a malformed line
    // is no window at all rather than a guess that silences the wrong hours.
    #[test]
    fn quiet_hours_are_a_window_that_wraps_midnight() {
        let mut app = crate::fixture::app();
        assert!(!app.quiet_at(12 * 60), "no window, no quiet");
        app.ui.set("quiet hours", "22:00-08:00");
        assert!(app.quiet_at(23 * 60), "late evening is inside");
        assert!(app.quiet_at(7 * 60 + 30), "early morning is inside");
        assert!(!app.quiet_at(12 * 60), "midday is not");
        assert!(
            !app.quiet_at(8 * 60),
            "the end of the window is not inside it"
        );
        app.ui.set("quiet hours", "09:00-17:00");
        assert!(app.quiet_at(10 * 60), "a window inside one day works too");
        assert!(!app.quiet_at(18 * 60), "and its end is outside");
        app.ui.set("quiet hours", "not a window");
        assert_eq!(app.quiet_hours(), None, "a malformed line is no window");
        assert!(!app.quiet_at(12 * 60), "and it silences nothing");
    }

    // 458: a keyword counts as a mention, on word boundaries and case-insensitively, and the
    // settings row stores the list the prompt types.
    #[test]
    fn a_keyword_counts_as_a_mention() {
        let mut app = crate::fixture::app();
        app.self_id = "U9".to_string();
        assert!(!app.mentions_me("nothing here"), "no keyword, no mention");
        app.ui.set("keywords", "Deploy, on call");
        assert!(
            app.mentions_me("please deploy tonight"),
            "a keyword matches"
        );
        assert!(
            app.mentions_me("the DEPLOY is late"),
            "and it is case-insensitive"
        );
        assert!(
            !app.mentions_me("deployment is fine"),
            "but not inside a longer word"
        );
        assert!(
            app.mentions_me("are you on call?"),
            "a two-word keyword matches across punctuation"
        );
        assert!(
            app.mentions_me("<@U9> look"),
            "and the user's own id still counts"
        );
        // The settings row opens the same one-line prompt, with the list already in it, and
        // enter stores what was typed.
        app.settings_open = true;
        app.settings_cursor = app
            .settings()
            .iter()
            .position(|r| r.kind == crate::app::SettingKind::Keywords)
            .expect("the keywords row exists");
        let _ = handle(&mut app, key(KeyCode::Enter));
        assert!(app.keywords_prompt, "the prompt is open");
        assert_eq!(app.path_input, "Deploy, on call", "with the list in it");
        app.path_input = "release, outage".to_string();
        let _ = handle(&mut app, key(KeyCode::Enter));
        assert!(!app.keywords_prompt, "enter closes it");
        assert_eq!(
            app.keywords(),
            vec!["release".to_string(), "outage".to_string()],
            "and the list is what was typed"
        );
    }

    // 457: n and N walk the matches while a filter runs, and say so at the ends.
    #[test]
    fn n_walks_the_filter_matches() {
        let mut app = crate::fixture::app();
        app.composer_focus = false;
        assert!(app.messages().len() >= 2, "the fixture has two messages");
        app.messages_mut()[0].text = "deploy one".to_string();
        app.messages_mut()[1].text = "deploy two".to_string();
        app.filter = "deploy".to_string();
        app.msg_cursor = 0;
        handle(&mut app, key(KeyCode::Char('n')));
        assert_eq!(app.msg_cursor, 1, "n goes to the next match");
        handle(&mut app, key(KeyCode::Char('n')));
        assert_eq!(app.msg_cursor, 1, "and stays put at the end");
        assert!(
            app.status.contains("no more matches"),
            "saying why: {}",
            app.status
        );
        handle(&mut app, key(KeyCode::Char('N')));
        assert_eq!(app.msg_cursor, 0, "N goes back to the previous match");
    }

    // 453: alt+m mutes the open channel, and a muted channel stops counting towards the total
    // the title reads. It is alt+m because `m` is mark-read in both places.
    #[test]
    fn alt_m_mutes_the_open_channel() {
        let mut app = crate::fixture::app();
        app.composer_focus = false;
        let open = app.open_channel.expect("a channel is open");
        app.rows[open].unread = 5;
        app.rows[open].mention = 0;
        let before = app.unread_total();
        assert!(before >= 5, "the fixture channel counts: {}", before);
        handle(
            &mut app,
            KeyEvent::new(KeyCode::Char('m'), KeyModifiers::ALT),
        );
        let id = app.rows[open].id.clone();
        assert!(app.is_muted(&id), "the open channel is muted");
        assert!(
            app.unread_total() < before,
            "and it stops counting: {} was {}",
            app.unread_total(),
            before
        );
        assert!(!app.title().contains("5 unread"), "the title drops it too");
        handle(
            &mut app,
            KeyEvent::new(KeyCode::Char('m'), KeyModifiers::ALT),
        );
        assert!(!app.is_muted(&id), "and alt+m again unmutes it");
        assert_eq!(app.unread_total(), before, "the count comes back");
    }

    // 452: `/` in the message list opens the filter line, the keys go to the query and not to
    // the draft, enter keeps the filter and esc takes it back.
    #[test]
    fn slash_filters_the_loaded_messages() {
        let mut app = crate::fixture::app();
        app.composer_focus = false;
        assert!(app.messages().len() >= 2, "the fixture has two messages");
        app.messages_mut()[0].text = "the deploy went out".to_string();
        app.messages_mut()[1].text = "lunch at one".to_string();
        app.msg_cursor = 0;
        handle(&mut app, key(KeyCode::Char('/')));
        assert!(app.filtering, "the filter line is open");
        let mut action = Action::None;
        for c in "lunch".chars() {
            action = handle(&mut app, key(KeyCode::Char(c)));
        }
        assert_eq!(app.filter, "lunch", "the letters went to the filter");
        assert!(
            matches!(action, Action::None),
            "and nothing was sent: {:?}",
            action
        );
        assert_eq!(app.filter_hits(), 1, "one message matches");
        assert!(!app.filter_keeps(0), "the other one does not");
        assert!(app.filter_keeps(1), "the match is kept");
        assert_eq!(app.msg_cursor, 1, "the cursor settled on the match");
        handle(&mut app, key(KeyCode::Enter));
        assert!(!app.filtering, "enter puts the keys back on the list");
        assert!(app.filter_on(), "and keeps the filter");
        handle(&mut app, key(KeyCode::Esc));
        assert!(!app.filter_on(), "esc takes the filter back");
        assert_eq!(app.filter_hits(), app.messages().len());
    }

    // The picker opens where the last attach happened, not in the sidecar's own directory, and falls
    // back to that directory when the remembered one is gone (review-log 444).
    #[test]
    fn the_picker_opens_where_the_last_attach_happened() {
        let dir = std::env::temp_dir().join("oblak-pick-last");
        std::fs::create_dir_all(&dir).expect("a directory to remember");
        let mut app = crate::fixture::app();
        app.composer_focus = true;
        app.pick_last = Some(dir.to_string_lossy().into_owned());
        handle(
            &mut app,
            KeyEvent::new(KeyCode::Char('o'), KeyModifiers::CONTROL),
        );
        assert!(app.picking, "the picker opened");
        assert_eq!(
            app.pick_dir,
            dir.to_string_lossy(),
            "in the folder the last attach came from"
        );
        // A folder that is gone falls back to the sidecar's own directory rather than opening
        // nothing.
        app.picking = false;
        app.pick_last = Some("C:/a/folder/that/is/not/there".to_string());
        handle(
            &mut app,
            KeyEvent::new(KeyCode::Char('o'), KeyModifiers::CONTROL),
        );
        assert_ne!(
            app.pick_dir, "C:/a/folder/that/is/not/there",
            "a remembered folder that is gone is not opened"
        );
        assert!(app.picking, "and the picker still opens");
    }

    // Up and down move the caret between the lines of a draft and keep the column. The draft is
    // multi-line since 400 and only the sideways arrows moved in it (review-log 443).
    #[test]
    fn up_and_down_move_the_caret_between_lines() {
        let mut app = crate::fixture::app();
        app.composer_focus = true;
        for c in "abc\ndef".chars() {
            handle(&mut app, key(KeyCode::Char(c)));
        }
        assert_eq!(app.caret, None, "the caret is at the end");
        handle(&mut app, key(KeyCode::Up));
        assert_eq!(
            app.caret,
            Some(3),
            "up lands at the same column on the line above"
        );
        handle(&mut app, key(KeyCode::Down));
        assert_eq!(app.caret, None, "and down comes back to the end");
        // A shorter line takes the caret to its end rather than past it.
        app.draft_set("abcdef\nxy".to_string());
        app.caret = Some(6);
        handle(&mut app, key(KeyCode::Down));
        assert_eq!(
            app.caret, None,
            "the shorter line takes the caret to its end"
        );
        assert_eq!(app.caret_pos(), 9, "which is the end of the draft");
    }

    // An activity row expands into its messages, and one of them can be picked and opened in its
    // channel (review-log 449).
    #[test]
    fn an_expanded_activity_row_can_be_walked_and_opened_on_a_message() {
        let mut app = crate::fixture::app();
        app.activity_open = true;
        app.activity_expanded = Some("C2".to_string());
        app.activity_messages = app.messages().iter().take(3).cloned().collect();
        app.activity_msg = Some(0);
        let want = app.activity_messages[1].ts.clone();
        handle(&mut app, key(KeyCode::Char('j')));
        assert_eq!(
            app.activity_msg,
            Some(1),
            "j walks the messages in the expansion"
        );
        handle(&mut app, key(KeyCode::Char('j')));
        handle(&mut app, key(KeyCode::Char('j')));
        assert_eq!(app.activity_msg, Some(2), "and stops at the last one");
        handle(&mut app, key(KeyCode::Char('k')));
        assert_eq!(app.activity_msg, Some(1), "k comes back up");
        match handle(&mut app, key(KeyCode::Enter)) {
            Action::OpenChannel(id) => assert_eq!(id, "C2", "enter opens the row's channel"),
            other => panic!("not an open: {:?}", other),
        }
        assert_eq!(
            app.land_ts.as_deref(),
            Some(want.as_str()),
            "and asks to land on the message that was picked"
        );
    }

    // The diagnostics pane shows how long the last frame took, which is the number this client is
    // measured by and the one thing in that pane only this side can know (review-log 451).
    #[test]
    fn the_diagnostics_say_how_long_the_frame_took() {
        let mut app = crate::fixture::app();
        app.diag = vec![("protocol".to_string(), "1".to_string())];
        app.frame_ms = 3.25;
        let rows = app.diag_lines();
        let frame = rows.iter().find(|(k, _)| k == "frame");
        let (_, what) = frame.unwrap_or_else(|| {
            panic!(
                "no frame row: {:?}",
                rows.iter().map(|(k, _)| k).collect::<Vec<_>>()
            )
        });
        assert!(
            what.contains("3.2 ms") && what.contains("16"),
            "the row says the time and the promise: {}",
            what
        );
    }

    // The terminal's title says where the reader is and what is unread, and leaves out what the
    // client does not have rather than showing it empty (review-log 450).
    #[test]
    fn the_title_says_where_you_are_and_what_is_unread() {
        let mut app = crate::fixture::app();
        let open = app.open_channel.expect("a channel is open");
        let name = app.rows[open].name.clone();
        // Every row zeroed first: the title counts the whole sidebar, and the fixture carries unreads
        // of its own on other rows.
        for r in app.rows.iter_mut() {
            r.unread = 0;
            r.mention = 0;
        }
        app.rows[open].unread = 2;
        app.rows[open].mention = 1;
        app.team = "hackclub".to_string();
        let title = app.title();
        // 456: the mention count leads the title, so the name is no longer the first thing.
        assert!(
            title.starts_with("(1) oblak"),
            "it says what this is, with the mention count in front: {}",
            title
        );
        assert!(title.contains("hackclub"), "and the team: {}", title);
        assert!(
            title.contains(&format!("#{}", name)),
            "and the channel: {}",
            title
        );
        assert!(title.contains("3 unread"), "and the count: {}", title);
        // Nothing unread: no count, rather than `0 unread`.
        for r in app.rows.iter_mut() {
            r.unread = 0;
            r.mention = 0;
        }
        let quiet = app.title();
        assert!(
            !quiet.contains("unread"),
            "a quiet title has no count: {}",
            quiet
        );
        // Nothing open: no channel.
        app.open_channel = None;
        assert!(
            !app.title().contains('#'),
            "and no channel when none is open"
        );
    }

    // `v` opens the message detail and any key closes it (review-log 446).
    #[test]
    fn v_opens_the_message_detail_and_a_key_closes_it() {
        let mut app = crate::fixture::app();
        app.composer_focus = false;
        handle(&mut app, key(KeyCode::Char('v')));
        assert!(app.detail_open, "v opens it");
        handle(&mut app, key(KeyCode::Char('z')));
        assert!(!app.detail_open, "and any key closes it");
        assert_eq!(app.draft, "", "without typing the key into the draft");
    }

    // `m` marks the channel being read, from the message list: the key only worked from the sidebar,
    // which meant a trip to the sidebar to mark the channel you were looking at (review-log 442).
    #[test]
    fn m_marks_the_channel_being_read() {
        let mut app = crate::fixture::app();
        let open = app.open_channel.expect("a channel is open");
        let id = app.rows[open].id.clone();
        app.composer_focus = false;
        match handle(&mut app, key(KeyCode::Char('m'))) {
            Action::MarkRead(marked) => assert_eq!(marked, id, "the channel on screen"),
            other => panic!("not a mark read: {:?}", other),
        }
        // With no channel open it does nothing rather than marking somebody else's.
        app.open_channel = None;
        assert!(
            matches!(handle(&mut app, key(KeyCode::Char('m'))), Action::None),
            "nothing to mark when nothing is open"
        );
    }

    // `u` does not claim there is nothing unread while the row says there is: the unread messages
    // can be older than the page that is loaded (review-log 442).
    #[test]
    fn u_says_when_the_unread_is_further_back() {
        let mut app = crate::fixture::app();
        let open = app.open_channel.expect("a channel is open");
        // No read marker to compare against, and a count that says three.
        app.rows[open].last_read = String::new();
        app.rows[open].unread = 3;
        app.rows[open].mention = 0;
        app.composer_focus = false;
        app.msg_cursor = 0;
        handle(&mut app, key(KeyCode::Char('u')));
        assert_eq!(app.msg_cursor, 0, "the cursor does not move");
        assert!(
            app.status.contains("3 unread") && app.status.contains("paging back"),
            "and the line says what it is doing: {}",
            app.status
        );
        assert!(app.jump_unread, "and it is on its way to them");
        assert_eq!(
            app.msg_cursor, 0,
            "with the cursor at the top, which asks for a page"
        );
    }

    // The detail says the things the list does not: the exact ts, the author id and where it sits
    // (review-log 446).
    // 10.22 counts a link preview on the detail row, and only when there is one: `0 cards` on every
    // message would be noise on the box a person opened to see what is actually there
    // (review-log 645).
    // The store's workspace keys belong to one workspace: what T1 remembers must not open in T2, and
    // a value written before the partition is moved to whichever workspace is named first
    // (review-log 655).
    #[test]
    fn a_store_key_belongs_to_one_workspace() {
        let mut app = fixture::app();
        app.team_id = "T1".into();
        app.toggle_section("Priority");
        assert_eq!(app.collapsed_sections(), vec!["Priority".to_string()]);
        // A value a client from before the partition left behind.
        app.ui.set("last channel", "C1");
        app.adopt_workspace_keys();
        assert_eq!(
            app.last_channel().as_deref(),
            Some("C1"),
            "the old value is adopted by the workspace that is open"
        );
        assert!(
            app.ui.get("last channel").is_none(),
            "and the bare key is gone, so no other workspace can fall through to it"
        );
        app.team_id = "T2".into();
        assert!(
            app.collapsed_sections().is_empty(),
            "another workspace has its own sections"
        );
        assert_eq!(app.last_channel(), None, "and its own last channel");
        app.team_id = "T1".into();
        assert_eq!(
            app.collapsed_sections(),
            vec!["Priority".to_string()],
            "and the first workspace kept its own"
        );
    }

    // A workspace switch forgets the workspace: its names, its groups and the answers that came
    // from it. A pane that thinks it has already asked never asks the new workspace, and a mention
    // would resolve to somebody in the other one (review-log 652).
    #[test]
    fn leaving_a_workspace_forgets_its_names_and_groups() {
        let mut app = fixture::app();
        app.names = vec![("U1".into(), "Alice Mehta".into())];
        app.custom_emoji = vec![("partyparrot".into(), "https://example.test/p.gif".into())];
        app.emoji_asked = true;
        app.prefs = vec![("notifications.thread_replies".into(), true)];
        app.muted_local = vec!["C2".into()];
        app.directory = vec![("U2".into(), "Bob Chen".into())];
        app.groups = vec![("S1".into(), "design".into(), "Design team".into())];
        app.groups_asked = true;
        app.groups_open = true;
        app.read_pos.insert("C2".into(), "1766000000.000100".into());
        app.files_asked = true;
        app.pins_loaded = true;
        app.bookmarks_loaded = true;
        app.activity_loaded = true;
        app.activity_expanded = Some("C2".into());
        app.leave_workspace();
        assert!(app.names.is_empty(), "the other workspace's names are gone");
        assert!(
            app.custom_emoji.is_empty() && !app.emoji_asked,
            "and its custom emoji, and the picker asks again"
        );
        assert!(app.prefs.is_empty(), "and its notification switches");
        assert!(
            app.muted_local.is_empty(),
            "and a mute cannot silence the same id in the next workspace"
        );
        assert!(app.directory.is_empty(), "and its directory");
        assert!(app.groups.is_empty(), "and its groups");
        assert!(
            !app.groups_asked,
            "so the pane asks the new workspace for its own"
        );
        assert!(!app.groups_open, "and a pane from the old one is closed");
        assert!(
            app.read_pos.is_empty(),
            "where the reader was is per workspace"
        );
        assert!(!app.files_asked && !app.pins_loaded && !app.bookmarks_loaded);
        assert!(!app.activity_loaded && app.activity_expanded.is_none());
        assert!(
            app.messages().is_empty(),
            "and nothing of the old one is on screen"
        );
    }

    // 10.24: ctrl+shift+g opens the groups pane, `j` moves, `enter` puts the handle and a space in
    // the draft without losing what was typed, and `esc` closes without touching the draft
    // (review-log 651).
    #[test]
    fn the_groups_pane_mentions_a_handle_on_enter() {
        let mut app = fixture::app();
        app.focus = Focus::Main;
        app.composer_focus = false;
        app.groups = vec![
            ("S1".into(), "design".into(), "Design team".into()),
            ("S2".into(), "oncall".into(), "On call".into()),
        ];
        app.draft = "ping ".into();
        assert!(matches!(
            handle(
                &mut app,
                KeyEvent::new(
                    KeyCode::Char('G'),
                    KeyModifiers::CONTROL | KeyModifiers::SHIFT
                )
            ),
            Action::Groups
        ));
        assert!(app.groups_open, "the pane opens on the press");
        handle(&mut app, key(KeyCode::Char('j')));
        assert_eq!(app.groups_cursor, 1, "j moves down the list");
        handle(&mut app, key(KeyCode::Enter));
        assert_eq!(app.draft, "ping @oncall ", "the handle joins the draft");
        assert!(!app.groups_open, "and the pane closes behind it");
        assert!(app.composer_focus, "with the keys back in the composer");
        // esc closes and leaves the draft exactly as it was
        handle(
            &mut app,
            KeyEvent::new(
                KeyCode::Char('G'),
                KeyModifiers::CONTROL | KeyModifiers::SHIFT,
            ),
        );
        app.draft = "half a sentence".into();
        handle(&mut app, key(KeyCode::Esc));
        assert!(!app.groups_open, "esc closes it");
        assert_eq!(app.draft, "half a sentence", "and the draft is untouched");
    }

    // 10.22: `w` hands the first card's link to the same `OpenLink` the files pane uses, skips a card
    // that has no link, and says so on the status line when there is nothing to open (review-log 646).
    #[test]
    fn w_opens_the_link_on_the_first_card() {
        let mut app = fixture::app();
        app.focus = Focus::Main;
        app.composer_focus = false;
        let plain = oblak_store::Message::text("C2", "1766700030.000100", "alice", "no card");
        let mut with = oblak_store::Message::text("C2", "1766700031.000100", "alice", "the deck");
        with.cards.push(oblak_store::Card {
            title: "Deck final (PDF)".into(),
            link: "https://files.example.com/deck-final.pdf".into(),
            text: String::new(),
            service: "files.example.com".into(),
        });
        with.cards.push(oblak_store::Card {
            title: "no link here".into(),
            link: String::new(),
            text: String::new(),
            service: String::new(),
        });
        app.set_messages(vec![plain, with]);
        app.msg_cursor = 0;
        match handle(&mut app, key(KeyCode::Char('w'))) {
            Action::None => assert_eq!(app.status, "no link on this message"),
            other => panic!("expected no action on a cardless message, got {:?}", other),
        }
        app.msg_cursor = 1;
        match handle(&mut app, key(KeyCode::Char('w'))) {
            Action::OpenLink(link) => assert_eq!(link, "https://files.example.com/deck-final.pdf"),
            other => panic!("expected the card's link, got {:?}", other),
        }
    }

    #[test]
    fn the_message_detail_counts_the_cards_a_message_carries() {
        let mut app = crate::fixture::app();
        let plain = oblak_store::Message::text("C2", "1766700020.000100", "alice", "no preview");
        let mut with = oblak_store::Message::text("C2", "1766700021.000100", "alice", "the deck");
        with.cards.push(oblak_store::Card {
            title: "Deck final (PDF)".into(),
            link: "https://files.example.com/deck-final.pdf".into(),
            text: String::new(),
            service: "files.example.com".into(),
        });
        app.set_messages(vec![plain, with]);
        app.msg_cursor = 0;
        let first = app.detail_lines().join("\n");
        assert!(
            first.contains("0 reactions \u{00b7} 0 files") && !first.contains("cards"),
            "a message with no preview counts only what it has:\n{}",
            first
        );
        app.msg_cursor = 1;
        let second = app.detail_lines().join("\n");
        assert!(
            second.contains("1 cards"),
            "the preview is counted:\n{}",
            second
        );
    }

    #[test]
    fn the_message_detail_names_the_ts_and_the_author() {
        let mut app = crate::fixture::app();
        let ts = app.messages()[0].ts.clone();
        app.msg_cursor = 0;
        let lines = app.detail_lines();
        let text = lines.join("\n");
        assert!(text.contains(&ts), "the exact ts is there:\n{}", text);
        assert!(text.contains("author"), "and who wrote it:\n{}", text);
        assert!(text.contains("reactions"), "and what it carries:\n{}", text);
    }

    // A selection: shift+right twice takes two characters, and typing replaces them rather than
    // landing beside them (review-log 434).
    #[test]
    fn a_selection_is_replaced_by_what_is_typed() {
        let mut app = crate::fixture::app();
        app.composer_focus = true;
        for c in "abcd".chars() {
            handle(&mut app, key(KeyCode::Char(c)));
        }
        handle(&mut app, key(KeyCode::Home));
        for _ in 0..2 {
            handle(&mut app, KeyEvent::new(KeyCode::Right, KeyModifiers::SHIFT));
        }
        assert_eq!(app.selection(), Some((0, 2)), "the first two are selected");
        handle(&mut app, key(KeyCode::Char('X')));
        assert_eq!(app.draft, "Xcd", "and typing replaces them");
        assert_eq!(app.selection(), None, "the selection is gone");
        // Shift+right then shift+left comes back to nothing, not to an empty highlight.
        handle(&mut app, key(KeyCode::Home));
        handle(&mut app, KeyEvent::new(KeyCode::Right, KeyModifiers::SHIFT));
        assert_eq!(app.selection(), Some((0, 1)), "one character is selected");
        handle(&mut app, KeyEvent::new(KeyCode::Left, KeyModifiers::SHIFT));
        assert_eq!(app.selection(), None, "an empty range is no selection");
    }

    // Backspace takes a character off the picker's line before it walks up a directory: the
    // narrower meaning first, one key (review-log 415).
    #[test]
    fn backspace_takes_the_picker_query_back_first() {
        let mut app = crate::fixture::app();
        app.picking = true;
        app.pick_dir = "C:/tmp".to_string();
        app.pick_entries = vec!["a.txt".to_string()];
        app.pick_query = "a".to_string();
        handle(&mut app, key(KeyCode::Char('b')));
        assert_eq!(app.pick_query, "ab");
        handle(&mut app, key(KeyCode::Backspace));
        assert_eq!(app.pick_query, "a");
        assert_eq!(app.pick_dir, "C:/tmp", "still in the same directory");
        handle(&mut app, key(KeyCode::Backspace));
        assert_eq!(app.pick_query, "");
        handle(&mut app, key(KeyCode::Backspace));
        assert_ne!(
            app.pick_dir, "C:/tmp",
            "the line is empty, so now it walks up"
        );
    }

    // `y` in diagnostics copies the whole report, which 10.16 promises (review-log 412).
    #[test]
    fn y_copies_the_diagnostics_report() {
        let mut app = crate::fixture::app();
        app.diag_open = true;
        app.diag = vec![
            ("sidecar".to_string(), "0.1.0".to_string()),
            ("rss".to_string(), "42 MiB".to_string()),
        ];
        match handle(&mut app, key(KeyCode::Char('y'))) {
            Action::Copy(text) => {
                assert!(text.contains("sidecar: 0.1.0"), "{:?}", text);
                assert!(text.contains("rss: 42 MiB"), "{:?}", text);
            }
            _ => panic!("y should copy the report"),
        }
    }

    // `m` marks the activity row's channel read, which 10.11 names beside Enter and `o`
    // (review-log 409).
    #[test]
    fn m_marks_the_activity_row_read() {
        let mut app = crate::fixture::app();
        app.activity = vec![crate::app::ActivityRow {
            kind: crate::app::ActivityKind::Unread,
            channel_id: "C2".to_string(),
            channel_name: "general".to_string(),
            mentions: 1,
            muted: false,
            last_read: "1.0".to_string(),
            root_ts: String::new(),
            last_ts: "2.0".to_string(),
        }];
        app.activity_open = true;
        app.activity_loaded = true;
        app.activity_cursor = 0;
        match handle(&mut app, key(KeyCode::Char('m'))) {
            Action::MarkRead(id) => assert_eq!(id, "C2"),
            _ => panic!("m should mark the activity row read"),
        }
    }

    // 10.11 draws `→` on an unread row and only Enter was bound, so the arrow a person tries
    // first did nothing (review-log 484).
    #[test]
    fn right_expands_the_unread_row_under_the_cursor() {
        let mut app = crate::fixture::app();
        app.activity = vec![crate::app::ActivityRow {
            kind: crate::app::ActivityKind::Unread,
            channel_id: "C2".to_string(),
            channel_name: "general".to_string(),
            mentions: 1,
            muted: false,
            last_read: "1.0".to_string(),
            root_ts: String::new(),
            last_ts: "2.0".to_string(),
        }];
        app.activity_open = true;
        app.activity_loaded = true;
        app.activity_cursor = 0;
        match handle(&mut app, key(KeyCode::Right)) {
            Action::ExpandUnread(id) => assert_eq!(id, "C2"),
            other => panic!("right should expand the row, got {other:?}"),
        }
        assert_eq!(app.activity_expanded.as_deref(), Some("C2"));
        assert_eq!(
            app.activity_msg,
            Some(0),
            "the cursor lands on its first message"
        );
        // Asking again asks for nothing: the row is already open, and a second history call for
        // the same row is a page of messages nobody asked for.
        assert_eq!(handle(&mut app, key(KeyCode::Right)), Action::None);
        // A thread row is opened with Enter, not expanded: the arrow leaves it alone.
        app.activity = vec![crate::app::ActivityRow {
            kind: crate::app::ActivityKind::Thread,
            channel_id: "C3".to_string(),
            channel_name: "pxl".to_string(),
            mentions: 0,
            muted: false,
            last_read: String::new(),
            root_ts: "3.0".to_string(),
            last_ts: "4.0".to_string(),
        }];
        app.activity_cursor = 0;
        assert_eq!(handle(&mut app, key(KeyCode::Right)), Action::None);
    }

    // 5.3: `Tab` puts the keys in the thread pane and the cursor starts on the newest reply, and
    // walking the thread leaves the message selection behind it alone (review-log 486).
    #[test]
    fn tab_puts_the_keys_in_the_thread_pane() {
        let mut app = crate::fixture::app();
        app.thread_open = true;
        app.thread_root = Some("1.1".to_string());
        app.thread_messages = app.messages().iter().take(4).cloned().collect();
        app.msg_cursor = 0;
        app.composer_focus = false;
        assert_eq!(handle(&mut app, key(KeyCode::Tab)), Action::None);
        assert_eq!(app.focus, Focus::Thread);
        assert_eq!(app.thread_cursor, 3, "the newest reply is where it starts");
        handle(&mut app, key(KeyCode::Char('k')));
        assert_eq!(app.thread_cursor, 2);
        assert_eq!(app.msg_cursor, 0, "the message selection did not move");
        handle(&mut app, key(KeyCode::Char('G')));
        assert_eq!(app.thread_cursor, 3, "G is the last reply");
        handle(&mut app, key(KeyCode::Char('g')));
        handle(&mut app, key(KeyCode::Char('g')));
        assert_eq!(app.thread_cursor, 0, "g g is the first");
        // The page keys move by the page the main list uses, and stop at the ends.
        handle(
            &mut app,
            KeyEvent::new(KeyCode::Char('d'), KeyModifiers::CONTROL),
        );
        assert!(app.thread_cursor > 0, "ctrl+d is a page down");
        handle(
            &mut app,
            KeyEvent::new(KeyCode::Char('u'), KeyModifiers::CONTROL),
        );
        assert_eq!(
            app.thread_cursor, 0,
            "ctrl+u is a page up, and stops at the top"
        );
        // Esc leaves the pane with the thread still open, which is 5.3's rule.
        assert_eq!(handle(&mut app, key(KeyCode::Esc)), Action::None);
        assert_eq!(app.focus, Focus::Main);
        assert!(app.thread_open, "the thread stays open");
        // And closing it from inside the pane cannot leave the keys in a pane that is gone.
        handle(&mut app, key(KeyCode::Tab));
        assert_eq!(app.focus, Focus::Thread);
        handle(&mut app, key(KeyCode::Char('t')));
        assert!(!app.thread_open);
        assert_eq!(app.focus, Focus::Main);
    }

    // The count is of one opening of the pane: opening or closing a thread clears it, so a thread
    // opened fresh never says replies are waiting (review-log 500).
    #[test]
    fn the_new_reply_count_belongs_to_one_opening_of_the_pane() {
        let mut app = crate::fixture::app();
        app.thread_open = true;
        app.thread_root = Some("1.1".to_string());
        app.thread_messages = app.messages().iter().take(3).cloned().collect();
        app.new_replies = 2;
        app.composer_focus = false;
        app.focus = Focus::Main;
        // `t` closes the open thread.
        handle(&mut app, key(KeyCode::Char('t')));
        assert!(!app.thread_open);
        assert_eq!(app.new_replies, 0, "closing forgets what was waiting");
        // And opening one starts at zero.
        app.new_replies = 3;
        app.msg_cursor = 0;
        handle(&mut app, key(KeyCode::Char('t')));
        assert!(app.thread_open);
        assert_eq!(app.new_replies, 0, "a new thread has nothing waiting");
    }

    // 10.4's `↓ N new replies` line promises that Enter jumps to them (review-log 499).
    #[test]
    fn enter_jumps_to_the_new_replies_and_clears_the_count() {
        let mut app = crate::fixture::app();
        app.thread_open = true;
        app.thread_root = Some("1.1".to_string());
        app.thread_messages = app.messages().iter().take(6).cloned().collect();
        app.thread_cursor = 1;
        app.new_replies = 3;
        app.focus = Focus::Thread;
        app.composer_focus = false;
        let last = app.thread_messages.len() - 1;
        assert!(last > 1, "the fixture has replies to jump to");
        assert_eq!(handle(&mut app, key(KeyCode::Enter)), Action::None);
        assert_eq!(app.thread_cursor, last, "the cursor is on the newest reply");
        assert_eq!(app.new_replies, 0, "and the line is gone");
    }

    // `f` follows and unfollows from inside the thread pane, which is what 10.4 says now that the
    // pane takes the keys (review-log 496).
    #[test]
    fn f_in_the_thread_pane_toggles_following() {
        let mut app = crate::fixture::app();
        app.thread_open = true;
        app.thread_root = Some("1.1".to_string());
        // not the open channel, as for a thread opened from Activity (review-log 698).
        app.thread_channel = Some("C9".to_string());
        app.thread_messages = app.messages().iter().take(3).cloned().collect();
        app.focus = Focus::Thread;
        app.composer_focus = false;
        app.thread_following = false;
        match handle(&mut app, key(KeyCode::Char('f'))) {
            Action::FollowThread(channel, root, follow) => {
                assert_eq!(channel, "C9", "the thread's own channel");
                assert_eq!(root, "1.1");
                assert!(follow, "it asks to follow when it is not following");
            }
            other => panic!("f should follow the thread, got {other:?}"),
        }
        app.thread_following = true;
        match handle(&mut app, key(KeyCode::Char('f'))) {
            Action::FollowThread(_, _, follow) => assert!(!follow, "and to unfollow when it is"),
            other => panic!("f should unfollow the thread, got {other:?}"),
        }
    }

    // opening a channel puts the keys in the composer, and enter joins from there too, as the pane says.
    // what was typed is not sent to a channel that would refuse it, and waits in the composer for the
    // join. a second enter does not join twice, and one after we are in sends by hand (review-log 714,
    // 716).
    #[test]
    fn enter_in_the_composer_of_a_channel_you_are_not_in_joins_it() {
        let mut app = crate::fixture::app();
        app.composer_focus = true;
        app.rows[1].member = false;
        assert_eq!(
            handle(&mut app, key(KeyCode::Enter)),
            Action::Join("C2".to_string())
        );
        assert_eq!(app.status, "3 unread · 1 mention");
        app.draft_set("hello");
        assert_eq!(
            handle(&mut app, key(KeyCode::Enter)),
            Action::Join("C2".to_string())
        );
        assert_eq!(app.draft, "hello");
        assert_eq!(app.status, "joining #general, then sending");
        app.draft_set("hello all");
        assert_eq!(handle(&mut app, key(KeyCode::Enter)), Action::None);
        assert_eq!(app.draft, "hello all");
        assert_eq!(app.joining.len(), 1);
        assert_eq!(app.joining[0].text, "hello all");
        app.rows[1].member = true;
        assert_eq!(
            handle(&mut app, key(KeyCode::Enter)),
            Action::Send("hello all".to_string())
        );
        assert_eq!(
            app.joining,
            vec![],
            "the join's answer has nothing left to send"
        );
    }

    // words that are too long to send do not join a channel on their way to being refused
    // (review-log 716).
    #[test]
    fn words_over_the_limit_do_not_join() {
        let mut app = crate::fixture::app();
        app.composer_focus = true;
        app.rows[1].member = false;
        app.draft_set("a".repeat(4001));
        assert_eq!(handle(&mut app, key(KeyCode::Enter)), Action::None);
        assert_eq!(app.status, "4001 characters, the limit is 4000");
        assert_eq!(app.draft.len(), 4001);
        assert_eq!(app.joining, vec![]);
    }

    // 6's state table: enter in a channel this user is not in asks to join it, and in one they are
    // in it still opens the thread, which is what it has always done (review-log 509).
    #[test]
    fn enter_in_a_channel_you_are_not_in_asks_to_join() {
        let mut app = crate::fixture::app();
        app.open_channel = Some(0);
        let id = app.rows[0].id.clone();
        app.rows[0].member = false;
        match handle(&mut app, key(KeyCode::Enter)) {
            Action::Join(channel) => assert_eq!(channel, id),
            other => panic!("expected a join, got {other:?}"),
        }
        // A row that says it is a member never asks to join. What the same key does then is the
        // thread, which `t_opens_the_thread_a_message_belongs_to` already pins.
        app.rows[0].member = true;
        assert!(
            !matches!(handle(&mut app, key(KeyCode::Enter)), Action::Join(_)),
            "a channel you are in never asks to join"
        );
    }

    // Walking up past the first loaded reply asks for the page before it, once, and carries what the
    // sidecar needs to find it (review-log 504).
    #[test]
    fn walking_up_past_the_first_reply_asks_for_the_older_page() {
        let mut app = crate::fixture::app();
        app.thread_open = true;
        app.thread_root = Some("1.1".to_string());
        app.thread_channel = Some("C2".to_string());
        app.thread_next = Some("100.0".to_string());
        app.thread_messages = app.messages().iter().take(3).cloned().collect();
        app.thread_cursor = 1;
        app.focus = Focus::Thread;
        app.composer_focus = false;
        // A step from inside the page stays a step.
        assert!(matches!(handle(&mut app, key(KeyCode::Up)), Action::None));
        assert_eq!(app.thread_cursor, 0);
        match handle(&mut app, key(KeyCode::Char('k'))) {
            Action::ThreadOlder(channel, root, cursor) => {
                assert_eq!(channel, "C2");
                assert_eq!(root, "1.1");
                assert_eq!(cursor, "100.0");
            }
            other => panic!("expected the older page, got {other:?}"),
        }
        assert!(app.thread_paging, "the pane knows a page is on its way");
        // One ask at a time, so a held key cannot queue a page per press.
        assert!(
            matches!(handle(&mut app, key(KeyCode::Char('k'))), Action::None),
            "a second press while a page is coming asks for nothing"
        );
    }

    // A thread the sidecar has all of stops at its first reply instead of asking for nothing.
    #[test]
    fn the_top_of_a_whole_thread_asks_for_nothing() {
        let mut app = crate::fixture::app();
        app.thread_open = true;
        app.thread_root = Some("1.1".to_string());
        app.thread_channel = Some("C2".to_string());
        app.thread_messages = app.messages().iter().take(3).cloned().collect();
        app.thread_cursor = 0;
        app.focus = Focus::Thread;
        app.composer_focus = false;
        assert!(matches!(
            handle(&mut app, key(KeyCode::Char('k'))),
            Action::None
        ));
        assert!(!app.thread_paging, "nothing was asked for");
    }

    // `r` in the thread pane reacts to the reply under its cursor, and the picker remembers that
    // message rather than asking the list behind the pane (review-log 490).
    #[test]
    fn r_in_the_thread_pane_reacts_to_the_reply_under_its_cursor() {
        let mut app = crate::fixture::app();
        app.thread_open = true;
        app.thread_root = Some("1.1".to_string());
        app.thread_messages = app.messages().iter().take(4).cloned().collect();
        app.msg_cursor = 0;
        app.thread_cursor = 2;
        app.focus = Focus::Thread;
        app.composer_focus = false;
        let want = app.thread_messages[2].ts.clone();
        assert_eq!(handle(&mut app, key(KeyCode::Char('r'))), Action::None);
        assert!(app.reacting, "the picker is open");
        assert_eq!(
            app.react_ts.as_deref(),
            Some(want.as_str()),
            "on the pane's reply"
        );
        // Choosing an emoji reacts to that reply, not to the list's selection.
        match handle(&mut app, key(KeyCode::Enter)) {
            Action::React(_, ts, _) => assert_eq!(ts, want),
            other => panic!("enter should react, got {other:?}"),
        }
    }

    // `d` in the thread pane deletes the reply under its cursor on a second press, and `esc` cancels
    // the confirm before it means "leave the pane" (review-log 489).
    #[test]
    fn d_in_the_thread_pane_deletes_the_reply_under_its_cursor() {
        let mut app = crate::fixture::app();
        app.thread_open = true;
        app.thread_root = Some("1.1".to_string());
        app.thread_messages = app.messages().iter().take(4).cloned().collect();
        app.self_id = "U9".to_string();
        app.thread_messages[2].user_id = Some("U9".to_string());
        app.thread_messages[1].user_id = Some("U7".to_string());
        app.msg_cursor = 0;
        app.thread_cursor = 1;
        app.focus = Focus::Thread;
        app.composer_focus = false;
        handle(&mut app, key(KeyCode::Char('d')));
        assert_eq!(app.status, "not your message", "someone else's reply");
        assert!(app.deleting.is_none());
        app.thread_cursor = 2;
        let want = app.thread_messages[2].ts.clone();
        assert_eq!(handle(&mut app, key(KeyCode::Backspace)), Action::None);
        assert_eq!(
            app.deleting.as_deref(),
            Some(want.as_str()),
            "the first press arms"
        );
        // `esc` cancels the confirm and leaves the pane alone.
        assert_eq!(handle(&mut app, key(KeyCode::Esc)), Action::None);
        assert!(app.deleting.is_none());
        assert_eq!(app.focus, Focus::Thread, "the keys stayed in the pane");
        // The second press deletes, and the pane stays open.
        handle(&mut app, key(KeyCode::Char('d')));
        match handle(&mut app, key(KeyCode::Char('d'))) {
            Action::Delete(_, ts) => assert_eq!(ts, want),
            other => panic!("the second press should delete, got {other:?}"),
        }
    }

    // `e` in the thread pane edits the reply under its cursor, and the keys go to the composer with
    // the words, because that is where they now belong (review-log 488).
    #[test]
    fn e_in_the_thread_pane_edits_the_reply_under_its_cursor() {
        let mut app = crate::fixture::app();
        app.thread_open = true;
        app.thread_root = Some("1.1".to_string());
        app.thread_messages = app.messages().iter().take(4).cloned().collect();
        app.self_id = "U9".to_string();
        app.thread_messages[2].user_id = Some("U9".to_string());
        app.thread_messages[2].text = "mine to fix".to_string();
        // Someone else's reply above it: the pane's cursor is on the one that is mine.
        app.thread_messages[1].user_id = Some("U7".to_string());
        app.thread_cursor = 1;
        app.focus = Focus::Thread;
        app.composer_focus = false;
        handle(&mut app, key(KeyCode::Char('e')));
        assert_eq!(
            app.status, "not your message",
            "someone else's reply is not mine"
        );
        assert!(app.editing.is_none());
        app.thread_cursor = 2;
        handle(&mut app, key(KeyCode::Char('e')));
        assert_eq!(
            app.editing.as_deref(),
            Some(app.thread_messages[2].ts.as_str())
        );
        assert_eq!(app.draft, "mine to fix");
        assert_eq!(app.focus, Focus::Main, "the keys go where the words are");
        assert!(app.composer_focus);
    }

    // a deleted message of ours is not put back in the composer, from the list or the thread, and
    // `ctrl+e` passes over it to the last one still there (review-log 704).
    #[test]
    fn a_deleted_message_is_not_edited() {
        let mut app = crate::fixture::app();
        app.self_id = "U9".to_string();
        for (at, m) in app.messages_mut().iter_mut().enumerate() {
            m.user_id = Some(if at == 0 || at == 3 { "U9" } else { "U7" }.to_string());
        }
        app.messages_mut()[0].text = "still here".to_string();
        app.messages_mut()[3].text = "gone words".to_string();
        app.messages_mut()[3].is_deleted = true;
        app.thread_messages = app.messages().to_vec();
        app.thread_open = true;
        app.thread_root = Some("1.1".to_string());
        app.msg_cursor = 3;
        app.thread_cursor = 3;
        for focus in [Focus::Main, Focus::Thread] {
            app.focus = focus;
            app.status.clear();
            handle(&mut app, key(KeyCode::Char('e')));
            assert_eq!(app.status, "this message was deleted");
            assert_eq!(app.draft, "");
            assert_eq!(app.editing, None);
            assert_eq!(app.focus, focus, "the keys stay in the pane");
            assert!(!app.composer_focus);
        }
        app.focus = Focus::Main;
        handle(
            &mut app,
            KeyEvent::new(KeyCode::Char('e'), KeyModifiers::CONTROL),
        );
        assert_eq!(app.draft, "still here");
    }

    // 10.4 lists `i` among the thread pane's keys, and with the pane focused it is the reply under
    // the cursor that the card is about (review-log 487).
    #[test]
    fn i_in_the_thread_pane_asks_about_the_reply_under_its_cursor() {
        let mut app = crate::fixture::app();
        app.thread_open = true;
        app.thread_root = Some("1.1".to_string());
        app.thread_messages = app.messages().iter().take(4).cloned().collect();
        app.thread_messages[2].user_id = Some("U9".to_string());
        // The list's selection is on another message, which is the mistake this guards against.
        app.msg_cursor = 0;
        app.thread_cursor = 2;
        app.focus = Focus::Thread;
        app.composer_focus = false;
        match handle(&mut app, key(KeyCode::Char('i'))) {
            Action::Person(id) => assert_eq!(id, "U9", "the reply under the pane's cursor"),
            other => panic!("i should ask for the card, got {other:?}"),
        }
        assert!(app.person_open, "the card opens on the press");
        assert!(!app.person_asked, "and says loading until the answer lands");
    }

    // `Shift+Enter` is a newline and plain `Enter` still sends, which is 8.5's two lines
    // (review-log 400).
    #[test]
    fn shift_enter_is_a_newline_and_enter_still_sends() {
        let mut app = fixture::app();
        app.composer_focus = true;
        app.draft = "first line".to_string();
        assert_eq!(
            handle(&mut app, KeyEvent::new(KeyCode::Enter, KeyModifiers::SHIFT)),
            Action::Typing
        );
        assert_eq!(app.draft, "first line\n");
        app.draft.push_str("second line");
        assert_eq!(
            handle(&mut app, KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE)),
            Action::Send("first line\nsecond line".to_string())
        );
    }

    // `Shift+Enter` puts a newline in the draft instead of sending, which 8.5 promised and the
    // composer did not do: it fell into the send arm (review-log 400).
    #[test]
    fn alt_enter_sends_into_the_thread_of_the_message_under_the_cursor() {
        let mut app = fixture::app();
        app.composer_focus = true;
        // A reply: the action names the root it belongs to, not the reply's own ts.
        app.messages_mut()[0].thread_ts = Some("100.0".to_string());
        app.msg_cursor = 0;
        app.draft = "in the thread".to_string();
        match handle(&mut app, KeyEvent::new(KeyCode::Enter, KeyModifiers::ALT)) {
            Action::SendToThread(text, channel, root) => {
                assert_eq!(text, "in the thread");
                assert_eq!(channel, "C2", "the message's own channel goes with it");
                assert_eq!(root, "100.0");
            }
            other => panic!("expected SendToThread, got {:?}", other),
        }
        assert!(app.draft.is_empty(), "the draft goes with it");
        // A root message: the thread it starts.
        let mut app = fixture::app();
        app.composer_focus = true;
        app.msg_cursor = 0;
        app.draft = "a new thread".to_string();
        let ts = app.messages()[0].ts.clone();
        match handle(&mut app, KeyEvent::new(KeyCode::Enter, KeyModifiers::ALT)) {
            Action::SendToThread(_, _, root) => assert_eq!(root, ts),
            other => panic!("expected SendToThread, got {:?}", other),
        }
        // An empty draft sends nothing.
        let mut app = fixture::app();
        app.composer_focus = true;
        app.msg_cursor = 0;
        assert_eq!(
            handle(&mut app, KeyEvent::new(KeyCode::Enter, KeyModifiers::ALT)),
            Action::None
        );
    }

    // `↑` on an empty composer edits the last message you sent, which 8.5 has promised since the
    // spec was written and the tree did not do until review-log 397.
    #[test]
    fn up_on_an_empty_composer_edits_the_last_message() {
        let mut app = fixture::app();
        app.composer_focus = true;
        app.self_id = "U1".to_string();
        app.messages_mut()[0].user_id = Some("U1".to_string());
        app.messages_mut()[0].text = "mine".to_string();
        let ts = app.messages_mut()[0].ts.clone();
        assert!(app.draft.is_empty(), "the composer starts empty");
        handle(&mut app, KeyEvent::new(KeyCode::Up, KeyModifiers::NONE));
        assert_eq!(app.editing.as_deref(), Some(ts.as_str()));
        assert_eq!(app.draft, "mine");
        // With words in the draft the arrow is the cursor's, not this key.
        let mut app = fixture::app();
        app.composer_focus = true;
        app.self_id = "U1".to_string();
        app.messages_mut()[0].user_id = Some("U1".to_string());
        app.draft = "half a thought".to_string();
        handle(&mut app, KeyEvent::new(KeyCode::Up, KeyModifiers::NONE));
        assert!(app.editing.is_none(), "a draft keeps the arrow");
        assert_eq!(app.draft, "half a thought");
    }

    // Ctrl+E fills the draft with the last message you sent and puts the composer in edit mode.
    #[test]
    fn ctrl_e_edits_the_last_message_you_sent() {
        let mut app = fixture::app();
        app.focus = Focus::Main;
        app.composer_focus = false;
        app.self_id = "U1".to_string();
        app.messages_mut()[0].user_id = Some("U1".to_string());
        app.messages_mut()[0].text = "mine".to_string();
        let ts = app.messages_mut()[0].ts.clone();
        handle(
            &mut app,
            KeyEvent::new(KeyCode::Char('e'), KeyModifiers::CONTROL),
        );
        assert_eq!(app.editing.as_deref(), Some(ts.as_str()));
        assert_eq!(app.draft, "mine");
        assert!(app.composer_focus, "the composer takes the keys");
    }

    // The history page size is a setting, not a constant: the row changes it, and what the client
    // asks Slack for follows.
    #[test]
    fn the_history_page_size_is_a_setting() {
        let mut app = fixture::app();
        app.settings_open = true;
        assert_eq!(
            app.history_page(),
            crate::app::HISTORY_PAGE,
            "the default is the old constant"
        );
        let at = app
            .settings()
            .iter()
            .position(|s| s.label == "history page")
            .expect("the row is in the list");
        assert_eq!(app.settings()[at].value, "50");
        app.settings_cursor = at;
        handle(&mut app, key(KeyCode::Enter));
        assert_eq!(app.history_page(), 100, "one press takes the next size");
    }

    // `g g` and `G` are the ends of the list, and Ctrl+D moves by the screen the list last drew:
    // 8.4 named all three from the start.
    #[test]
    fn the_paging_keys_move_by_what_is_on_screen() {
        let mut app = fixture::app();
        let base = app.messages_mut()[0].clone();
        app.set_messages(
            (0..30)
                .map(|i| {
                    let mut m = base.clone();
                    m.ts = format!("{}.0", i + 1);
                    m
                })
                .collect(),
        );
        app.focus = Focus::Main;
        app.composer_focus = false;
        app.msg_cursor = 15;
        app.msg_page = std::cell::Cell::new(8);
        handle(
            &mut app,
            KeyEvent::new(KeyCode::Char('d'), KeyModifiers::CONTROL),
        );
        assert_eq!(app.msg_cursor, 23, "Ctrl+D moves down one screen");
        app.msg_cursor = 3;
        handle(&mut app, key(KeyCode::Char('G')));
        assert_eq!(app.msg_cursor, 29, "G is the last loaded message");
        handle(&mut app, key(KeyCode::Char('g')));
        handle(&mut app, key(KeyCode::Char('g')));
        assert_eq!(app.msg_cursor, 0, "g g is the first");
    }

    // `:` opens the emoji picker in the composer, and enter writes the shortcode into the draft
    // rather than sending a reaction: 8.5 has promised the key since the spec was written.
    #[test]
    fn colon_opens_the_emoji_picker_and_enter_writes_the_shortcode() {
        let mut app = fixture::app();
        app.composer_focus = true;
        assert!(matches!(
            handle(&mut app, key(KeyCode::Char(':'))),
            Action::None
        ));
        assert!(app.emoji_picking, "the picker is open");
        let name = crate::app::EMOJI[0].0;
        assert!(matches!(
            handle(&mut app, key(KeyCode::Enter)),
            Action::Typing
        ));
        assert!(!app.emoji_picking, "and closes once it has inserted");
        assert_eq!(app.draft, format!(":{}: ", name));
    }

    // `:` is a character as well as a key: on a draft with words in it, it types a colon and the
    // picker stays shut, so nobody loses a character to a picker they did not ask for (review-log
    // 534).
    #[test]
    fn a_colon_in_a_draft_is_a_colon_and_not_the_picker() {
        let mut app = fixture::app();
        app.composer_focus = true;
        app.draft = "hello ".to_string();
        assert!(matches!(
            handle(&mut app, key(KeyCode::Char(':'))),
            Action::Typing
        ));
        assert!(!app.emoji_picking, "the picker stays shut");
        assert_eq!(app.draft, "hello :");
    }

    // Ctrl+N opens an empty prompt for a new channel's name, and enter hands the name back
    // as the action that makes it. An empty line is refused here, not sent to Slack.
    #[test]
    fn ctrl_n_opens_an_empty_prompt_for_a_new_channel() {
        let mut app = crate::fixture::app();
        let ctrl_n = KeyEvent::new(KeyCode::Char('n'), KeyModifiers::CONTROL);
        assert_eq!(handle(&mut app, ctrl_n), Action::None);
        assert!(app.path_prompt && app.create_prompt, "the prompt opens");
        assert_eq!(app.path_input, "", "empty, not seeded with anything");
        app.path_input = "launch-2027".to_string();
        assert_eq!(
            handle(&mut app, key(KeyCode::Enter)),
            Action::CreateChannel("launch-2027".to_string())
        );
        assert!(!app.path_prompt && !app.create_prompt, "and it closes");

        let mut app = crate::fixture::app();
        handle(&mut app, ctrl_n);
        app.path_input = "   ".to_string();
        assert_eq!(handle(&mut app, key(KeyCode::Enter)), Action::None);
        assert_eq!(app.status, "a channel needs a name");

        // Esc closes it and nothing is made.
        let mut app = crate::fixture::app();
        handle(&mut app, ctrl_n);
        handle(&mut app, key(KeyCode::Esc));
        assert!(!app.path_prompt && !app.create_prompt, "esc closes it");
    }

    // `a` in the workspace picker connects every workspace at once and closes the picker:
    // switching is one at a time, connecting everything is one key.
    #[test]
    fn a_in_the_workspace_picker_connects_every_workspace() {
        let mut app = crate::fixture::app();
        app.ws_open = true;
        assert_eq!(
            handle(&mut app, key(KeyCode::Char('a'))),
            Action::ConnectAll
        );
        assert!(!app.ws_open, "the picker closes behind the answer");
    }

    // `a` in the member list opens a picker over the workspace's people with the ones
    // already in the channel left out, a typed query narrows it, and enter invites.
    #[test]
    fn a_opens_the_invite_picker_and_enter_invites() {
        let mut app = crate::fixture::app();
        app.info_open = true;
        app.members_open = true;
        app.members = vec!["U1".to_string()];
        app.directory = vec![
            ("U1".to_string(), "alice".to_string()),
            ("U2".to_string(), "bob".to_string()),
            ("U3".to_string(), "carol".to_string()),
        ];
        assert_eq!(handle(&mut app, key(KeyCode::Char('a'))), Action::None);
        assert!(app.invite_open, "the picker opens");
        assert_eq!(
            app.invite_list().len(),
            2,
            "alice is already in the channel, so she is not offered"
        );
        // A typed query narrows it, and it matches inside a name, not only at the start.
        handle(&mut app, key(KeyCode::Char('r')));
        handle(&mut app, key(KeyCode::Char('o')));
        assert_eq!(app.invite_query, "ro");
        assert_eq!(
            app.invite_list(),
            vec![("U3".to_string(), "carol".to_string())]
        );
        assert_eq!(
            handle(&mut app, key(KeyCode::Enter)),
            Action::Invite("U3".to_string())
        );
        assert!(!app.invite_open, "and the picker closes");

        // A query that matches nobody invites nobody.
        let mut app = crate::fixture::app();
        app.info_open = true;
        app.members_open = true;
        app.directory = vec![("U2".to_string(), "bob".to_string())];
        handle(&mut app, key(KeyCode::Char('a')));
        handle(&mut app, key(KeyCode::Char('z')));
        assert_eq!(handle(&mut app, key(KeyCode::Enter)), Action::None);
        handle(&mut app, key(KeyCode::Esc));
        assert!(!app.invite_open, "esc closes the picker");
    }

    // In the member list j/k move the cursor and `x` takes two presses to remove the person
    // under it: a kick is the one thing here the other person cannot undo.
    #[test]
    fn x_twice_in_the_member_list_kicks_the_person_under_the_cursor() {
        let mut app = crate::fixture::app();
        app.info_open = true;
        app.members_open = true;
        app.members = vec!["U1".to_string(), "U2".to_string(), "U3".to_string()];
        assert_eq!(handle(&mut app, key(KeyCode::Char('j'))), Action::None);
        assert_eq!(app.members_cursor, 1, "j moves down the list");
        assert_eq!(handle(&mut app, key(KeyCode::Char('j'))), Action::None);
        assert_eq!(handle(&mut app, key(KeyCode::Char('j'))), Action::None);
        assert_eq!(app.members_cursor, 2, "and stops at the last row");
        assert_eq!(handle(&mut app, key(KeyCode::Char('k'))), Action::None);
        assert_eq!(app.members_cursor, 1, "k moves back up");
        // The first press arms and says whose removal it is; the second hands it back.
        assert_eq!(handle(&mut app, key(KeyCode::Char('x'))), Action::None);
        assert_eq!(app.kick_armed.as_deref(), Some("U2"));
        assert!(
            app.status.contains("x again"),
            "the first press says what the second does: {}",
            app.status
        );
        assert_eq!(
            handle(&mut app, key(KeyCode::Char('x'))),
            Action::Kick("U2".to_string())
        );
        assert_eq!(app.kick_armed, None, "the confirm is used up");
        // Moving the cursor disarms it: the confirm is about the row it was armed on.
        handle(&mut app, key(KeyCode::Char('x')));
        assert!(app.kick_armed.is_some());
        handle(&mut app, key(KeyCode::Char('j')));
        assert_eq!(app.kick_armed, None, "moving disarms the confirm");
    }

    // `m` inside the channel info pane opens the member list and asks once: a second press
    // closes it without spending another request, and esc closes the pane and the list.
    #[test]
    fn m_in_the_info_pane_opens_the_member_list() {
        let mut app = crate::fixture::app();
        app.info_open = true;
        assert_eq!(handle(&mut app, key(KeyCode::Char('m'))), Action::Members);
        assert!(app.members_open, "the list opens");
        // The answer arrives, then a second press closes it without asking again.
        app.members = vec!["U1".to_string()];
        assert_eq!(handle(&mut app, key(KeyCode::Char('m'))), Action::None);
        assert!(!app.members_open, "the second press closes it");
        assert_eq!(handle(&mut app, key(KeyCode::Char('m'))), Action::None);
        assert!(app.members_open, "and a third reopens it with what it has");
        handle(&mut app, key(KeyCode::Esc));
        assert!(!app.info_open && !app.members_open, "esc closes both");
    }

    // The last row of a member list with another page behind it asks for that page, so a long
    // channel does not look like a short one; with no cursor it stays put (review-log 340).
    #[test]
    fn the_last_row_of_the_member_list_asks_for_the_next_page() {
        let mut app = crate::fixture::app();
        app.info_open = true;
        app.members_open = true;
        app.members = vec!["U1".to_string()];
        app.members_next = Some("abc".to_string());
        assert_eq!(
            handle(&mut app, key(KeyCode::Char('j'))),
            Action::MoreMembers
        );
        app.members_next = None;
        assert_eq!(handle(&mut app, key(KeyCode::Char('j'))), Action::None);
        assert_eq!(
            app.members_cursor, 0,
            "and the cursor stays on the last row"
        );
    }

    // `X` archives the channel under the cursor and it takes two presses, like `x` leaving:
    // the first arms it and says so, the second hands back the action. Esc disarms it.
    #[test]
    fn x_twice_archives_the_channel_under_the_cursor() {
        let mut app = crate::fixture::app();
        // The key lives in the sidebar, so the sidebar has to have the keys: the fixture
        // starts with the composer focused, where a capital is a letter in a message.
        app.focus = crate::app::Focus::Sidebar;
        app.composer_focus = false;
        let (id, kind) = app
            .current_row()
            .map(|r| (r.id.clone(), r.kind))
            .expect("the fixture has a row under the cursor");
        assert_ne!(
            kind,
            crate::app::RowKind::Dm,
            "the fixture row is a channel"
        );
        assert_eq!(handle(&mut app, key(KeyCode::Char('X'))), Action::None);
        assert_eq!(app.archive_armed.as_deref(), Some(id.as_str()));
        assert!(
            app.status.contains("X again"),
            "the first press says what the second will do: {}",
            app.status
        );
        assert_eq!(
            handle(&mut app, key(KeyCode::Char('X'))),
            Action::Archive(id.clone())
        );
        assert_eq!(app.archive_armed, None, "the confirm is used up");

        // Esc disarms it: a confirm that survives esc is a confirm nobody asked for.
        handle(&mut app, key(KeyCode::Char('X')));
        assert!(app.archive_armed.is_some());
        handle(&mut app, key(KeyCode::Esc));
        assert_eq!(app.archive_armed, None, "esc disarms the confirm");
    }

    // `I` is the channel info pane and `E` renames the channel: both open, both close on a
    // second press or on esc, and both say why when there is no channel to talk about.
    #[test]
    fn i_and_e_are_the_channel_info_and_rename_keys() {
        let mut app = crate::fixture::app();
        assert_eq!(
            handle(&mut app, key(KeyCode::Char('I'))),
            Action::ChannelInfo
        );
        assert!(app.info_open, "the info pane opens");
        app.info.push(("channel".into(), "general".into()));
        assert_eq!(handle(&mut app, key(KeyCode::Char('I'))), Action::None);
        assert!(!app.info_open, "the second press closes it");
        assert!(app.info.is_empty() || !app.info_open);

        let mut app = crate::fixture::app();
        let name = app
            .open_channel
            .and_then(|i| app.rows.get(i).map(|r| r.name.clone()))
            .expect("the fixture has a channel open");
        assert_eq!(handle(&mut app, key(KeyCode::Char('E'))), Action::None);
        assert!(app.path_prompt && app.name_prompt, "the name prompt opens");
        assert_eq!(app.path_input, name, "seeded with the name it has now");
        app.path_input = "general-renamed".to_string();
        assert_eq!(
            handle(&mut app, key(KeyCode::Enter)),
            Action::Rename("general-renamed".to_string())
        );
        assert!(
            !app.path_prompt && !app.name_prompt,
            "and the prompt closes"
        );

        // An empty name is refused here, not sent to Slack to be refused there.
        handle(&mut app, key(KeyCode::Char('E')));
        app.path_input = "  ".to_string();
        assert_eq!(handle(&mut app, key(KeyCode::Enter)), Action::None);
        assert_eq!(app.status, "a channel needs a name");

        // Esc closes it and changes nothing.
        handle(&mut app, key(KeyCode::Char('E')));
        handle(&mut app, key(KeyCode::Esc));
        assert!(!app.path_prompt && !app.name_prompt, "esc closes it");
    }

    // `T` opens the topic prompt with the channel's topic in it, and Enter hands the words back as
    // the action that sends them. Esc closes it without changing anything.
    #[test]
    fn t_opens_the_topic_prompt_with_the_topic_in_it() {
        let mut app = crate::fixture::app();
        app.head_topic = "ship on friday".to_string();
        handle(&mut app, key(KeyCode::Char('T')));
        assert!(
            app.path_prompt && app.topic_prompt,
            "the prompt opens, and it is the topic one"
        );
        assert_eq!(
            app.path_input, "ship on friday",
            "seeded with what the topic is now"
        );

        app.path_input = "ship on monday".to_string();
        match handle(&mut app, key(KeyCode::Enter)) {
            Action::SetTopic(t) => assert_eq!(t, "ship on monday", "the words go to the topic"),
            other => panic!("the topic, not {:?}", other),
        }
        assert!(
            !app.path_prompt && !app.topic_prompt,
            "and the prompt closes"
        );

        handle(&mut app, key(KeyCode::Char('T')));
        handle(&mut app, key(KeyCode::Esc));
        assert!(!app.path_prompt && !app.topic_prompt, "esc closes it too");
        assert_eq!(app.path_input, "", "and leaves nothing behind");
    }

    // Every character key bound in this file has a row in docs/key-audit.md: a key nobody wrote
    // down is a key the person cannot find, and the audit is only worth having if it cannot drift.
    #[test]
    fn every_bound_key_has_an_audit_row() {
        let audit = include_str!("../../../docs/key-audit.md");
        let source = include_str!("keymap.rs");
        let production = source.split("mod tests").next().unwrap_or_default();
        let mut missing: Vec<char> = Vec::new();
        let mut rest = production;
        while let Some(i) = rest.find("KeyCode::Char('") {
            rest = &rest[i + "KeyCode::Char('".len()..];
            let c = match rest.chars().next() {
                Some(c) if rest.chars().nth(1) == Some('\'') => c,
                _ => continue,
            };
            let label = if c == ' ' {
                "Space".to_string()
            } else {
                c.to_string()
            };
            if !audit.contains(&format!("| `{}` |", label)) && !missing.contains(&c) {
                missing.push(c);
            }
        }
        assert!(
            missing.is_empty(),
            "keys bound but not in docs/key-audit.md: {:?}",
            missing
        );
    }

    use super::*;
    use crate::fixture;

    fn key(code: KeyCode) -> KeyEvent {
        KeyEvent::new(code, KeyModifiers::NONE)
    }

    // Opening the person pane asks again, so the card already in hand is not shown as the
    // answer: the pane says `loading` until this reply lands. That is also why a fixture
    // replay cannot photograph an answered card - the key clears it after the fixture's
    // lines have been applied, and no fake sidecar answers afterwards.
    #[test]
    fn opening_the_person_pane_asks_again() {
        let mut app = fixture::app();
        app.composer_focus = false;
        app.person = Some(crate::app::Person::default());
        app.person_asked = true;
        let action = handle(&mut app, key(KeyCode::Char('i')));
        assert!(
            matches!(action, Action::Person(_)),
            "the key asks for the card: {:?}",
            action
        );
        assert!(!app.person_asked, "and the old card is not the answer");
    }

    // A printable letter with the message list focused starts a message, and the composer
    // takes the keys with it. The letter used to land in the draft while the list kept the
    // keys, so `h` typed and `i` opened a person card on top of it - a draft nobody was
    // looking at, with a list key firing over it.
    #[test]
    fn a_letter_in_the_list_starts_a_message() {
        let mut app = fixture::app();
        app.composer_focus = false;
        let action = handle(&mut app, key(KeyCode::Char('h')));
        assert!(matches!(action, Action::Typing), "it types: {:?}", action);
        assert_eq!(app.draft, "h");
        assert!(app.composer_focus, "and the composer has the keys again");
        let second = handle(&mut app, key(KeyCode::Char('i')));
        assert!(
            matches!(second, Action::Typing),
            "the next letter is text: {:?}",
            second
        );
        assert_eq!(app.draft, "hi", "not a person card over a draft");
    }

    // The list hands the first character of a message to the composer's own rules, so a key the
    // composer treats specially is not typed as text from the list (review-log 541).
    #[test]
    fn a_colon_in_the_list_opens_the_picker_on_an_empty_draft() {
        let mut app = fixture::app();
        app.composer_focus = false;
        handle(&mut app, key(KeyCode::Char(':')));
        assert!(app.emoji_picking, "the picker opens, not a colon");
        assert!(app.draft.is_empty(), "and the draft is still empty");
    }

    // Tab on the search line cycles 10.8's four kinds and asks again for the two the server
    // answers: the pane's header names the kind, so leaving the old results under the new name
    // would say they are something they are not (review-log 569).
    #[test]
    fn tab_in_search_asks_again_under_the_new_kind() {
        let mut app = fixture::app();
        app.searching = true;
        app.search_query = "deploy".to_string();
        app.search_kind = "messages".to_string();
        let action = handle(&mut app, key(KeyCode::Tab));
        assert_eq!(app.search_kind, "files");
        assert_eq!(action, Action::Search("deploy".into()), "it asks again");
        assert_eq!(app.search_page, 1, "from the first page");
        // The cycle is four kinds long, and the two local ones ask the server nothing.
        assert_eq!(next_search_kind("messages"), "files");
        assert_eq!(next_search_kind("files"), "people");
        assert_eq!(next_search_kind("people"), "channels");
        assert_eq!(next_search_kind("channels"), "messages", "and round again");
        // With nothing typed there is nothing to ask, and no request goes out.
        app.search_query.clear();
        assert_eq!(handle(&mut app, key(KeyCode::Tab)), Action::None);
        assert_eq!(app.search_kind, "people", "and the kind still flips");
    }

    // Enter on a people or channels row acts on it, and Tab cycles the kinds with the answer up:
    // the box had no Tab arm, so the kind could only be changed before the first ask (review-log
    // 570).
    #[test]
    fn enter_on_a_local_hit_opens_it_and_tab_cycles_in_the_box() {
        let mut app = fixture::app();
        app.composer_focus = false;
        app.search_open = true;
        app.search_query = "al".to_string();
        app.names = vec![("U1".to_string(), "Alice Mehta".to_string())];
        app.search_kind = "people".to_string();
        assert_eq!(
            handle(&mut app, key(KeyCode::Enter)),
            Action::Person("U1".into()),
            "a person row opens the card"
        );
        assert!(!app.search_open, "and the answer steps out of the way");
        // Tab in the box cycles the kind, and asks again only for the kinds the server answers.
        app.search_open = true;
        app.search_kind = "people".to_string();
        assert_eq!(handle(&mut app, key(KeyCode::Tab)), Action::None);
        assert_eq!(app.search_kind, "channels");
        app.search_kind = "messages".to_string();
        assert_eq!(
            handle(&mut app, key(KeyCode::Tab)),
            Action::Search("al".into())
        );
    }

    // Enter on a file hit saves the file: a file row has no channel to open, and saving is
    // what 10.7 says a file row does.
    #[test]
    fn enter_on_a_file_hit_saves_it() {
        let mut app = fixture::app();
        app.composer_focus = false;
        app.search_open = true;
        app.search_kind = "files".to_string();
        app.search_total = 1;
        app.file_hits = vec![crate::app::FileHit {
            id: "F1".into(),
            name: "runbook.pdf".into(),
            bytes: 412000,
        }];
        let action = handle(&mut app, key(KeyCode::Enter));
        assert_eq!(
            action,
            Action::SaveFile("F1".into(), "runbook.pdf".into()),
            "the file is saved, not a channel opened"
        );
        assert!(!app.search_open, "and the pane gets out of the way");
    }

    #[test]
    fn typing_goes_into_the_draft() {
        let mut app = fixture::app();
        app.focus = Focus::Main;
        app.composer_focus = false;
        handle(&mut app, key(KeyCode::Char('h')));
        handle(&mut app, key(KeyCode::Char('z')));
        assert_eq!(app.draft, "hz");
        // A keystroke asks the loop for one typing frame, which is what shows as
        // typing to everyone else.
        assert!(matches!(
            handle(&mut app, key(KeyCode::Char('!'))),
            Action::Typing
        ));
    }

    #[test]
    fn enter_sends_and_clears_the_draft() {
        let mut app = fixture::app();
        app.focus = Focus::Main;
        app.composer_focus = false;
        app.draft = "hello".into();
        app.composer_focus = true;
        let action = handle(&mut app, key(KeyCode::Enter));
        assert_eq!(action, Action::Send("hello".into()));
        assert!(app.draft.is_empty());
    }

    // Ctrl+F opens the search line, and the line takes the keys until it is answered:
    // a query typed into the composer would otherwise be sent as a message.
    // Enter on a result opens the channel it came from and puts the pane away; the
    // result is only useful if it leads somewhere.
    // `o` on a message with a file saves that file; on a message without one it says
    // so instead of doing nothing at all.
    #[test]
    fn o_saves_the_file_on_the_selected_message() {
        let mut app = App::new("x");
        app.composer_focus = false;
        let mut m = oblak_store::Message::text("C1", "5.0", "bob", "here");
        m.files.push(oblak_store::FileRef {
            id: "F1".into(),
            name: "notes.txt".into(),
            ..Default::default()
        });
        app.set_messages(vec![m]);
        app.msg_cursor = 0;
        let o = KeyEvent::new(KeyCode::Char('o'), KeyModifiers::NONE);
        assert_eq!(
            handle(&mut app, o),
            Action::SaveFile("F1".into(), "notes.txt".into())
        );
        app.messages_mut()[0].files.clear();
        assert_eq!(handle(&mut app, o), Action::None);
        assert_eq!(app.status, "no file on this message");
    }

    // Every key the help list names has a binding in this file. The list is what a person
    // reads, so a key that is renamed or removed has to change the list with it.
    #[test]
    fn every_key_in_the_help_list_is_bound() {
        // Only the code, not the tests: a letter that appears in a fixture is not a
        // binding, and this check is worth nothing if a test's own text can satisfy it.
        let source = include_str!("keymap.rs")
            .split("#[cfg(test)]")
            .next()
            .unwrap_or_default();
        for (key, _) in crate::app::KEYS.iter() {
            if key.is_empty() || *key == "any key" {
                continue;
            }
            let first = key.split(" / ").next().unwrap_or(key);
            let token = match first {
                k if k.starts_with("ctrl+shift+") => format!(
                    "KeyCode::Char('{}')",
                    k.chars().last().unwrap().to_ascii_uppercase()
                ),
                k if k.starts_with("ctrl+") => {
                    format!("KeyCode::Char('{}')", k.chars().last().unwrap())
                }
                "alt+down" => "KeyCode::Down".to_string(),
                "alt+up" => "KeyCode::Up".to_string(),
                "enter" => "KeyCode::Enter".to_string(),
                // The help list spells it out; the binding is the same key with ctrl held.
                "ctrl+enter" => "KeyCode::Enter".to_string(),
                "left" => "KeyCode::Left".to_string(),
                "right" => "KeyCode::Right".to_string(),
                "home" => "KeyCode::Home".to_string(),
                "end" => "KeyCode::End".to_string(),
                // The help list spells it out; the binding is the same key with shift held.
                "shift+enter" => "KeyCode::Enter".to_string(),
                "esc" => "KeyCode::Esc".to_string(),
                "tab" => "KeyCode::Tab".to_string(),
                "space" => "KeyCode::Char(' ')".to_string(),
                "backspace" => "KeyCode::Backspace".to_string(),
                "up" => "KeyCode::Up".to_string(),
                "down" => "KeyCode::Down".to_string(),
                other => format!("KeyCode::Char('{}')", other.chars().next().unwrap()),
            };
            assert!(
                source.contains(&token),
                "the help list names {} but nothing binds {}",
                key,
                token
            );
        }
    }

    // A mention in another channel is noticed: the status line names the channel and the
    // loop rings once. A mention in the open channel is just a message.
    #[test]
    fn a_mention_somewhere_else_is_noticed() {
        let mut app = fixture::app();
        app.self_id = "U1".to_string();
        app.open_channel = Some(0);
        app.set_messages(Vec::new());
        let open = app.rows[0].id.clone();
        let line: oblak_protocol::Line = serde_json::from_str(&format!(
            r#"{{"kind":"event","seq":1,"event":"message_new","data":{{"channel_id":"C2","ts":"200.0","user_id":"U2","text":"hey <@U1> look"}}}}"#,
        ))
        .unwrap();
        crate::apply::apply_line(&mut app, &line);
        assert_eq!(app.mention_notice.as_deref(), Some("general"));
        assert_eq!(app.status, "mentioned in #general");
        assert!(
            app.messages().is_empty(),
            "the row still belongs to its own channel"
        );
        // A mention in the channel on screen is a row, not a notice.
        app.mention_notice = None;
        let here: oblak_protocol::Line = serde_json::from_str(&format!(
            r#"{{"kind":"event","seq":2,"event":"message_new","data":{{"channel_id":"{}","ts":"201.0","user_id":"U2","text":"hey <@U1> here"}}}}"#,
            open
        ))
        .unwrap();
        crate::apply::apply_line(&mut app, &here);
        assert!(app.mention_notice.is_none());
        assert_eq!(app.messages().len(), 1);
    }

    // `@` asks for the directory once and then completes from it; the name goes into the
    // draft the same way a channel name does.
    #[test]
    fn at_completes_a_person_from_the_directory() {
        let mut app = fixture::app();
        app.focus = Focus::Main;
        app.composer_focus = true;
        app.draft = "ask ".to_string();
        assert!(matches!(
            handle(&mut app, key(KeyCode::Char('@'))),
            Action::Directory
        ));
        let line: oblak_protocol::Line = serde_json::from_str(
            r#"{"kind":"reply","id":19,"ok":true,"data":{"people":[{"id":"U1","display_name":"alice"},{"id":"U2","display_name":"bob","real_name":"Bob Ray"}],"next_cursor":""}}"#,
        )
        .unwrap();
        crate::apply::apply_line(&mut app, &line);
        assert_eq!(app.directory.len(), 2);
        for c in "ali".chars() {
            handle(&mut app, key(KeyCode::Char(c)));
        }
        assert_eq!(app.mention_hits().len(), 1);
        handle(&mut app, key(KeyCode::Tab));
        assert_eq!(app.draft, "ask @alice ");
        assert!(app.completing.is_none());
        // A second `@` with the directory already in hand asks for nothing.
        assert!(matches!(
            handle(&mut app, key(KeyCode::Char('@'))),
            Action::Typing
        ));
    }

    // `#` opens channel completion: the letters narrow it, tab puts the name in the
    // draft in place of what was typed, and esc drops it without touching the words.
    #[test]
    fn hash_completes_a_channel_name() {
        let mut app = fixture::app();
        app.focus = Focus::Main;
        app.composer_focus = true;
        app.draft = "see ".to_string();
        for c in "#gen".chars() {
            handle(&mut app, key(KeyCode::Char(c)));
        }
        assert_eq!(app.draft, "see #gen");
        assert_eq!(app.complete_query, "gen");
        let hits = app.complete_hits();
        assert_eq!(hits.len(), 1, "one channel holds gen");
        handle(&mut app, key(KeyCode::Tab));
        assert_eq!(app.draft, "see #general ");
        assert!(app.completing.is_none());
        // Esc drops a completion and leaves the typed words alone.
        for c in "#ann".chars() {
            handle(&mut app, key(KeyCode::Char(c)));
        }
        assert!(app.completing.is_some());
        handle(&mut app, key(KeyCode::Esc));
        assert!(app.completing.is_none());
        assert_eq!(app.draft, "see #general #ann");
    }

    // `?` opens the keymap and `?` closes it again; j pages forward and stops at the end,
    // k comes back.
    #[test]
    fn question_mark_opens_the_keymap() {
        let mut app = fixture::app();
        app.focus = Focus::Sidebar;
        handle(&mut app, key(KeyCode::Char('?')));
        assert!(app.help_open);
        // A question mark typed into a message is a question mark, not this list.
        app.help_open = false;
        app.focus = Focus::Main;
        app.composer_focus = true;
        handle(&mut app, key(KeyCode::Char('?')));
        assert!(!app.help_open);
        assert_eq!(app.draft, "?");
        app.draft.clear();
        app.focus = Focus::Sidebar;
        handle(&mut app, key(KeyCode::Char('?')));
        assert!(app.help_open, "opened again for the paging half");
        assert_eq!(app.help_page, 0);
        for _ in 0..40 {
            handle(&mut app, key(KeyCode::Char('j')));
        }
        let pages = crate::app::KEYS.len().div_ceil(crate::app::HELP_ROWS);
        assert_eq!(app.help_page + 1, pages, "paging stops on the last page");
        handle(&mut app, key(KeyCode::Char('k')));
        assert_eq!(app.help_page + 2, pages);
        handle(&mut app, key(KeyCode::Char('?')));
        assert!(!app.help_open);
    }

    // Ctrl+, opens settings from either focus, because it is about the app rather than
    // the pane the keys are in. Enter changes the row under the cursor through the real
    // key path, a read-only row sends nothing, and esc closes.
    #[test]
    fn ctrl_comma_opens_settings_and_changes_a_row() {
        let mut app = fixture::app();
        let comma = KeyEvent::new(KeyCode::Char(','), KeyModifiers::CONTROL);
        app.focus = Focus::Sidebar;
        let a = handle(&mut app, comma);
        assert!(app.settings_open);
        assert_eq!(
            a,
            Action::Settings,
            "opening asks Slack for the account facts"
        );
        // From the composer, where a printable key is a word, ctrl+, is still settings.
        app.settings_open = false;
        app.focus = Focus::Main;
        app.composer_focus = true;
        handle(&mut app, comma);
        assert!(app.settings_open);
        assert!(app.draft.is_empty(), "nothing was typed into the message");
        // The cursor walks the rows and stops at the last one.
        for _ in 0..20 {
            handle(&mut app, key(KeyCode::Char('j')));
        }
        assert_eq!(app.settings_cursor, app.settings().len() - 1);
        handle(&mut app, key(KeyCode::Char('k')));
        assert_eq!(app.settings_cursor, app.settings().len() - 2);
        // Presence first: enter moves it off active and asks Slack to change it.
        app.settings_cursor = 0;
        app.own_presence = "active".to_string();
        assert_eq!(
            handle(&mut app, key(KeyCode::Enter)),
            Action::SetPresence("away".to_string())
        );
        assert_eq!(app.own_presence, "away");
        // A second press comes back, so the row is never stuck.
        assert_eq!(
            handle(&mut app, key(KeyCode::Enter)),
            Action::SetPresence("active".to_string())
        );
        // Do not disturb toggles, and turning it off drops the minutes with it.
        app.settings_cursor = 1;
        app.dnd_on = false;
        app.dnd_minutes_left = 0;
        assert_eq!(handle(&mut app, key(KeyCode::Enter)), Action::Dnd(true));
        assert!(app.dnd_on);
        assert_eq!(handle(&mut app, key(KeyCode::Enter)), Action::Dnd(false));
        assert!(!app.dnd_on);
        // The about row reads: it takes the cursor and sends nothing.
        app.settings_cursor = app.settings().len() - 1;
        assert_eq!(handle(&mut app, key(KeyCode::Enter)), Action::None);
        // A list on screen does not keep it away: settings opens over the activity view
        // and the list is still there when it closes.
        app.settings_open = false;
        app.activity_open = true;
        handle(&mut app, comma);
        assert!(app.settings_open, "opens over an open list");
        handle(&mut app, key(KeyCode::Esc));
        assert!(!app.settings_open);
        assert!(app.activity_open, "the list it opened over is still open");
        app.activity_open = false;
        // Esc closes it and the words in the composer are still there.
        app.draft = "half a thought".to_string();
        handle(&mut app, key(KeyCode::Esc));
        assert!(!app.settings_open);
        assert_eq!(app.draft, "half a thought");
    }

    // 5.4's resize keys step each pane by two columns, persist what they set, work from any focus,
    // and stop at the ends instead of squeezing a pane out of existence (review-log 505).
    #[test]
    fn ctrl_shift_arrows_resize_the_panes_in_two_column_steps() {
        let mut app = crate::fixture::app();
        let resize = |code| KeyEvent::new(code, KeyModifiers::CONTROL | KeyModifiers::SHIFT);
        // The composer has the keys, and the frame still resizes: these keys are about the frame.
        app.composer_focus = true;
        assert_eq!(app.sidebar_cols(), crate::app::App::SIDEBAR_DEFAULT_W);
        assert!(matches!(
            handle(&mut app, resize(KeyCode::Right)),
            Action::None
        ));
        assert_eq!(
            app.sidebar_cols(),
            crate::app::App::SIDEBAR_DEFAULT_W + 2,
            "one step right is two more columns, stored rather than derived"
        );
        assert_eq!(app.draft, "", "and it types nothing into the composer");
        assert!(matches!(
            handle(&mut app, resize(KeyCode::Left)),
            Action::None
        ));
        assert_eq!(app.sidebar_cols(), crate::app::App::SIDEBAR_DEFAULT_W);
        // The ends are ends: a held key cannot collapse the sidebar or eat the channel.
        for _ in 0..20 {
            handle(&mut app, resize(KeyCode::Left));
        }
        assert_eq!(app.sidebar_cols(), crate::app::App::SIDEBAR_MIN_W);
        for _ in 0..40 {
            handle(&mut app, resize(KeyCode::Right));
        }
        assert_eq!(app.sidebar_cols(), crate::app::App::SIDEBAR_MAX_W);
        // The thread pane takes the vertical pair, and up is more room.
        let before = app.thread_pct();
        assert!(matches!(
            handle(&mut app, resize(KeyCode::Up)),
            Action::None
        ));
        assert_eq!(app.thread_pct(), before + 2, "up widens the thread pane");
        handle(&mut app, resize(KeyCode::Down));
        assert_eq!(app.thread_pct(), before, "and down narrows it again");
        for _ in 0..40 {
            handle(&mut app, resize(KeyCode::Up));
        }
        assert_eq!(app.thread_pct(), 80, "the thread pane stops at the clamp");
        for _ in 0..40 {
            handle(&mut app, resize(KeyCode::Down));
        }
        assert_eq!(app.thread_pct(), 30);
        // A shift+arrow without ctrl is still the composer's own key.
        app.composer_focus = true;
        app.thread_messages = app.messages().iter().take(2).cloned().collect();
        let plain = KeyEvent::new(KeyCode::Left, KeyModifiers::SHIFT);
        assert_eq!(app.thread_pct(), 30, "the plain pair resized nothing");
        let _ = handle(&mut app, plain);
        assert_eq!(app.thread_pct(), 30);
    }

    // Ctrl+Shift+D opens diagnostics from either focus, and esc closes it. A read-only
    // report does not care where the keys are.
    #[test]
    fn ctrl_shift_d_opens_diagnostics() {
        let mut app = fixture::app();
        let d = KeyEvent::new(KeyCode::Char('D'), KeyModifiers::CONTROL);
        app.focus = Focus::Sidebar;
        assert_eq!(handle(&mut app, d), Action::Diagnostics);
        assert!(app.diag_open);
        handle(&mut app, key(KeyCode::Esc));
        assert!(!app.diag_open);
        // From the composer too, and it does not eat the half-written message.
        app.focus = Focus::Main;
        app.composer_focus = true;
        app.draft = "still here".to_string();
        assert_eq!(handle(&mut app, d), Action::Diagnostics);
        assert!(app.diag_open);
        assert_eq!(app.draft, "still here");
        // The same key closes it again.
        handle(&mut app, d);
        assert!(!app.diag_open);
    }

    // The thread pane width is a real setting: it reads from `ui_state`, cycles through
    // three widths, wraps, and is written back when the app has a file to write to.
    #[test]
    fn thread_pane_width_cycles_and_is_kept() {
        let mut app = fixture::app();
        assert_eq!(
            app.thread_pct(),
            45,
            "the default is the width the spec draws (219)"
        );
        app.settings_open = true;
        let row = app
            .settings()
            .iter()
            .position(|s| s.label == "thread pane width")
            .expect("the row is in the list");
        app.settings_cursor = row;
        // The default is a step, so the cycle starts from it and comes back to it.
        handle(&mut app, key(KeyCode::Enter));
        assert_eq!(app.thread_pct(), 50);
        assert_eq!(app.ui.get("thread pane width"), Some("50"));
        handle(&mut app, key(KeyCode::Enter));
        assert_eq!(app.thread_pct(), 62);
        handle(&mut app, key(KeyCode::Enter));
        assert_eq!(app.thread_pct(), 75);
        handle(&mut app, key(KeyCode::Enter));
        assert_eq!(app.thread_pct(), 45, "and back to the default");
        // A value typed into the file by hand is clamped rather than obeyed: 5% would
        // leave the channel a sliver and 100% would hide the thread.
        app.ui.set_i64("thread pane width", 5);
        assert_eq!(app.thread_pct(), 30);
        app.ui.set_i64("thread pane width", 100);
        assert_eq!(app.thread_pct(), 80);
    }

    // The workspace row opens a picker only when there is something to pick, the cursor
    // starts on the workspace on screen, and enter asks for a switch to another one.
    #[test]
    fn the_workspace_row_switches_the_whole_client() {
        let mut app = fixture::app();
        app.team_id = "T1".to_string();
        app.workspaces = vec![
            crate::app::Workspace {
                team_id: "T1".to_string(),
                name: "hackclub".to_string(),
                ..Default::default()
            },
            crate::app::Workspace {
                team_id: "T2".to_string(),
                name: "other".to_string(),
                ..Default::default()
            },
        ];
        app.settings_open = true;
        let row = app
            .settings()
            .iter()
            .position(|s| s.label == "workspaces")
            .expect("the row is in the list");
        app.settings_cursor = row;
        assert_eq!(handle(&mut app, key(KeyCode::Enter)), Action::None);
        assert!(app.ws_open, "the picker opens");
        assert_eq!(app.ws_cursor, 0, "the cursor starts on the one on screen");
        // Esc leaves without moving anything.
        handle(&mut app, key(KeyCode::Esc));
        assert!(!app.ws_open);
        // Down, then enter: a switch to the other workspace. The list has to be opened
        // again first, because opening the picker closed it.
        app.settings_open = true;
        app.settings_cursor = row;
        handle(&mut app, key(KeyCode::Enter));
        assert!(app.ws_open, "the picker opens again");
        handle(&mut app, key(KeyCode::Char('j')));
        assert_eq!(
            handle(&mut app, key(KeyCode::Enter)),
            Action::SwitchWorkspace("T2".to_string())
        );
        assert!(!app.ws_open);
        // Enter on the workspace already on screen does nothing and closes the picker.
        app.ws_open = true;
        app.settings_open = false;
        app.ws_cursor = 0;
        assert_eq!(handle(&mut app, key(KeyCode::Enter)), Action::None);
        assert!(!app.ws_open);
        // One workspace is a fact, not a choice: the row says so instead of opening.
        app.workspaces.truncate(1);
        app.settings_open = true;
        app.settings_cursor = row;
        assert_eq!(handle(&mut app, key(KeyCode::Enter)), Action::None);
        assert!(!app.ws_open);
        assert_eq!(app.status, "one workspace connected");
    }

    // The two picture rows: previews off gives the memory back at once, and the budget
    // cycles through the sizes the spec offers and applies the one chosen.
    #[test]
    fn the_picture_rows_change_the_cache_now() {
        let mut app = fixture::app();
        assert!(app.previews_on(), "on by default");
        app.previews
            .put("F1", 4, 2, crate::preview::Preview { lines: Vec::new() });
        app.settings_open = true;
        let row = app
            .settings()
            .iter()
            .position(|s| s.label == "image previews")
            .expect("the row is in the list");
        app.settings_cursor = row;
        handle(&mut app, key(KeyCode::Enter));
        assert!(!app.previews_on());
        assert_eq!(app.ui.get_bool("image previews"), Some(false));
        assert!(
            app.previews.is_empty(),
            "the cache is emptied, not just ignored"
        );
        handle(&mut app, key(KeyCode::Enter));
        assert!(app.previews_on());
        // The budget row cycles 16, 32, 64, 128 MiB and applies each at once.
        let row = app
            .settings()
            .iter()
            .position(|s| s.label == "image cache budget")
            .expect("the row is in the list");
        app.settings_cursor = row;
        assert_eq!(app.preview_budget(), 32 * 1024 * 1024);
        handle(&mut app, key(KeyCode::Enter));
        assert_eq!(app.preview_budget(), 64 * 1024 * 1024);
        assert_eq!(app.previews.budget(), 64 * 1024 * 1024, "the cache follows");
        handle(&mut app, key(KeyCode::Enter));
        assert_eq!(app.preview_budget(), 128 * 1024 * 1024);
        handle(&mut app, key(KeyCode::Enter));
        assert_eq!(app.preview_budget(), 16 * 1024 * 1024, "and back round");
        // A budget typed into the file by hand is clamped: a gigabyte is not a setting.
        app.ui.set_i64("image cache budget", 4096);
        assert_eq!(app.preview_budget(), 256 * 1024 * 1024);
    }

    // The save folder is a real setting: the default is oblak's own folder inside
    // Downloads, the row opens a prompt with the current folder in it, and what is typed is
    // kept and used instead.
    #[test]
    fn the_save_folder_row_is_a_path_you_can_change() {
        let mut app = fixture::app();
        let default = app.save_dir();
        assert!(
            default.ends_with("oblak"),
            "a folder of its own, got {}",
            default
        );
        if std::env::var("USERPROFILE")
            .map(|p| !p.trim().is_empty())
            .unwrap_or(false)
        {
            assert!(
                default.to_lowercase().contains("downloads"),
                "under Downloads when the system says where that is, got {}",
                default
            );
        }
        app.settings_open = true;
        let row = app
            .settings()
            .iter()
            .position(|s| s.label == "save to")
            .expect("the row is in the list");
        app.settings_cursor = row;
        assert_eq!(handle(&mut app, key(KeyCode::Enter)), Action::None);
        assert!(app.path_prompt, "the prompt opens");
        assert_eq!(app.path_input, default, "with the current folder in it");
        // Typing replaces it, and Enter keeps it without uploading anything.
        app.path_input.clear();
        for c in "D:\\shots".chars() {
            handle(&mut app, key(KeyCode::Char(c)));
        }
        assert_eq!(handle(&mut app, key(KeyCode::Enter)), Action::None);
        assert!(!app.path_prompt);
        assert!(!app.save_to_prompt);
        assert_eq!(app.save_dir(), "D:\\shots");
        assert_eq!(app.ui.get("save to"), Some("D:\\shots"));
        // Esc leaves the folder alone.
        app.settings_cursor = row;
        handle(&mut app, key(KeyCode::Enter));
        handle(&mut app, key(KeyCode::Esc));
        assert_eq!(app.save_dir(), "D:\\shots");
        assert!(!app.path_prompt);
    }

    // Density is a real setting: compact is kept in `ui_state` and cycles back.
    #[test]
    fn the_density_row_cycles_and_is_kept() {
        let mut app = fixture::app();
        assert_eq!(app.density(), "comfortable");
        app.settings_open = true;
        let row = app
            .settings()
            .iter()
            .position(|s| s.label == "density")
            .expect("the row is in the list");
        app.settings_cursor = row;
        handle(&mut app, key(KeyCode::Enter));
        assert_eq!(app.density(), "compact");
        assert_eq!(app.ui.get("density"), Some("compact"));
        handle(&mut app, key(KeyCode::Enter));
        assert_eq!(app.density(), "comfortable");
        // A word the file does not name reads as comfortable rather than as nothing.
        app.ui.set("density", "cramped");
        assert_eq!(app.density(), "comfortable");
    }

    // The theme row is a real setting: it changes the colours in force as well as the value
    // that is kept, and it cycles back round to the one it started on.
    #[test]
    fn the_theme_row_changes_the_screen_and_is_kept() {
        let _turn = crate::palette::test_lock::take();
        let mut app = fixture::app();
        crate::palette::set_theme("slack dark");
        app.settings_open = true;
        let row = app
            .settings()
            .iter()
            .position(|s| s.label == "theme")
            .expect("the row is in the list");
        app.settings_cursor = row;
        handle(&mut app, key(KeyCode::Enter));
        assert_eq!(crate::palette::theme_name(), "slack light");
        assert_eq!(app.ui.get("theme"), Some("slack light"));
        assert_ne!(crate::palette::ground(), crate::palette::DARK.ground);
        assert_eq!(
            app.settings()[row].value,
            "slack light",
            "the row says what it did"
        );
        // Then every look in turn, each one worn whole: the name on the row, the value that is
        // kept, the look the scenery is drawn from and the paper under it all.
        for look in crate::Look::ALL {
            handle(&mut app, key(KeyCode::Enter));
            assert_eq!(app.settings()[row].value, look.name());
            assert_eq!(app.ui.get("theme"), Some(look.name()));
            assert_eq!(app.theme.look(), look);
            assert!(crate::palette::wearing_look());
            assert_eq!(crate::palette::current().ground, app.theme.paper());
            assert!(!app.motion.on(), "nothing moves until the loop allows it");
        }
        handle(&mut app, key(KeyCode::Enter));
        assert_eq!(crate::palette::theme_name(), "slack dark");
        assert!(!crate::palette::wearing_look(), "the look came off");
        // In the live loop the same key brings the theme's motion with it.
        app.may_move = true;
        handle(&mut app, key(KeyCode::Enter));
        assert_eq!(app.motion.on(), app.theme.motion);
        // Leave the palette as the rest of the tests expect it.
        crate::palette::set_theme("slack dark");
    }

    // The diagnostics row opens the diagnostics pane and closes the list, because the pane
    // it opens is what the person was looking for.
    #[test]
    fn the_diagnostics_row_opens_the_pane() {
        let mut app = fixture::app();
        app.settings_open = true;
        let row = app
            .settings()
            .iter()
            .position(|s| s.label == "diagnostics")
            .expect("the row is in the list");
        app.settings_cursor = row;
        assert_eq!(handle(&mut app, key(KeyCode::Enter)), Action::Diagnostics);
        assert!(app.diag_open);
        assert!(!app.settings_open, "the list closes behind it");
        // Esc comes back to where the person was, not to nothing.
        handle(&mut app, key(KeyCode::Esc));
        assert!(!app.diag_open);
    }

    // Space opens the selected message in full and a second press folds it back, so
    // reading does not need a different key from opening.
    #[test]
    fn space_opens_a_message_in_full() {
        let mut app = fixture::app();
        app.msg_cursor = 0;
        let ts = app.messages_mut()[0].ts.clone();
        handle(&mut app, key(KeyCode::Char(' ')));
        assert_eq!(app.expanded.as_deref(), Some(ts.as_str()));
        handle(&mut app, key(KeyCode::Char(' ')));
        assert!(app.expanded.is_none());
    }

    // `R` asks for who reacted with what, and the reply fills the pane with the names the
    // sidecar already resolved.
    #[test]
    fn r_shows_who_reacted_with_what() {
        let mut app = fixture::app();
        app.msg_cursor = 0;
        let ts = app.messages_mut()[0].ts.clone();
        match handle(&mut app, key(KeyCode::Char('R'))) {
            Action::Reactions(t) => assert_eq!(t, ts),
            other => panic!("expected reactions, got {:?}", other),
        }
        let line: oblak_protocol::Line = serde_json::from_str(
            r#"{"kind":"reply","id":18,"ok":true,"data":{"channel_id":"C1","ts":"100.0","reactions":[{"name":"tada","count":2,"users":["alice","bob"]},{"name":"heart","count":1,"users":[]},{"name":"","count":1,"users":["x"]}]}}"#,
        )
        .unwrap();
        crate::apply::apply_line(&mut app, &line);
        assert!(app.reactions_open);
        assert_eq!(
            app.reactions_detail.len(),
            2,
            "the row with no emoji is dropped"
        );
        assert_eq!(app.reactions_detail[0].0, "tada");
        assert_eq!(app.reactions_detail[0].1, vec!["alice", "bob"]);
        assert!(app.reactions_detail[1].1.is_empty());
        handle(&mut app, key(KeyCode::Esc));
        assert!(!app.reactions_open);
    }

    // `l` asks the sidecar for the message's canonical link; the reply puts it in hand for
    // the loop to copy, and an empty answer says so instead of copying nothing.
    #[test]
    fn l_asks_for_the_permalink() {
        let mut app = fixture::app();
        app.msg_cursor = 0;
        let ts = app.messages_mut()[0].ts.clone();
        match handle(&mut app, key(KeyCode::Char('l'))) {
            Action::Permalink(t) => assert_eq!(t, ts),
            other => panic!("expected a permalink, got {:?}", other),
        }
        let line: oblak_protocol::Line = serde_json::from_str(
            r#"{"kind":"reply","id":16,"ok":true,"data":{"permalink":"https://hackclub.slack.com/archives/C1/p100"}}"#,
        )
        .unwrap();
        crate::apply::apply_line(&mut app, &line);
        assert_eq!(
            app.pending_copy.as_deref(),
            Some("https://hackclub.slack.com/archives/C1/p100")
        );
        let empty: oblak_protocol::Line =
            serde_json::from_str(r#"{"kind":"reply","id":17,"ok":true,"data":{"permalink":""}}"#)
                .unwrap();
        crate::apply::apply_line(&mut app, &empty);
        assert_eq!(app.status, "no link came back");
    }

    // `y` copies the selected message's text, and says so when there is nothing to copy
    // rather than copying an empty string over whatever was on the clipboard.
    #[test]
    fn y_copies_the_message_text() {
        let mut app = fixture::app();
        app.msg_cursor = 0;
        let text = app.messages_mut()[0].text.clone();
        match handle(&mut app, key(KeyCode::Char('y'))) {
            Action::Copy(copied) => assert_eq!(copied, text),
            other => panic!("expected a copy, got {:?}", other),
        }
        app.messages_mut()[0].text = "   ".to_string();
        assert!(matches!(
            handle(&mut app, key(KeyCode::Char('y'))),
            Action::None
        ));
        assert_eq!(app.status, "nothing to copy on this message");
        app.set_messages(Vec::new());
        assert!(matches!(
            handle(&mut app, key(KeyCode::Char('y'))),
            Action::None
        ));
        assert_eq!(app.status, "no message selected");
    }

    // the row of a deleted message withholds its words, so the clipboard does not get them either
    // (review-log 705).
    #[test]
    fn y_does_not_copy_a_deleted_message() {
        let mut app = fixture::app();
        app.msg_cursor = 3;
        app.messages_mut()[3].is_deleted = true;
        assert_eq!(app.messages()[3].text, "on it", "the words are still held");
        assert!(matches!(
            handle(&mut app, key(KeyCode::Char('y'))),
            Action::None
        ));
        assert_eq!(app.status, "this message was deleted");
    }

    // `D` asks for every cloud draft and the reply opens the list; enter opens that
    // channel, and a list asked for is not a restore.
    #[test]
    fn d_lists_the_cloud_drafts() {
        let mut app = fixture::app();
        app.focus = Focus::Sidebar;
        assert!(matches!(
            handle(&mut app, key(KeyCode::Char('D'))),
            Action::Drafts
        ));
        assert!(app.drafts_pane_wanted);
        let line: oblak_protocol::Line = serde_json::from_str(
            r#"{"kind":"reply","id":15,"ok":true,"data":{"drafts":[{"id":"D1","channel_id":"C1","text":"half written"},{"id":"D2","channel_id":"C2","text":"elsewhere"}],"available":true}}"#,
        )
        .unwrap();
        crate::apply::apply_line(&mut app, &line);
        assert!(app.drafts_open);
        assert!(!app.drafts_pane_wanted);
        assert!(
            app.draft.is_empty(),
            "a listed draft is not put in the composer"
        );
        handle(&mut app, key(KeyCode::Char('j')));
        assert_eq!(app.draft_cursor, 1);
        match handle(&mut app, key(KeyCode::Enter)) {
            Action::OpenChannel(id) => assert_eq!(id, "C2"),
            other => panic!("expected an open, got {:?}", other),
        }
        assert!(!app.drafts_open);
    }

    // Alt+down and Alt+up walk the unread channels while the sidebar has the keys. from the list, the
    // composer and the thread its cursor is not drawn, so it stays and the status line says why
    // (review-log 704).
    #[test]
    fn alt_down_walks_the_unread_channels() {
        let mut app = fixture::app();
        app.focus = Focus::Sidebar;
        app.cursor = 0;
        for (code, id) in [
            (KeyCode::Down, "C2"),
            (KeyCode::Down, "D1"),
            (KeyCode::Up, "C2"),
        ] {
            handle(&mut app, KeyEvent::new(code, KeyModifiers::ALT));
            assert_eq!(app.current_row().unwrap().id, id);
        }

        // a message of ours, so an alt+up that fell through to the composer would edit it.
        app.self_id = "U9".to_string();
        app.messages_mut()[0].user_id = Some("U9".to_string());
        for (focus, composing) in [
            (Focus::Main, false),
            (Focus::Main, true),
            (Focus::Thread, false),
        ] {
            for code in [KeyCode::Down, KeyCode::Up] {
                app.focus = focus;
                app.composer_focus = composing;
                app.status.clear();
                handle(&mut app, KeyEvent::new(code, KeyModifiers::ALT));
                assert_eq!(app.current_row().unwrap().id, "C2");
                assert_eq!(app.editing, None);
                assert_eq!(
                    app.status,
                    "alt with the arrows is for the sidebar: ctrl+b first"
                );
            }
        }
    }

    // Backspace on a message arms the same confirm `d` does, because that is the key the
    // spec names for deleting.
    #[test]
    fn backspace_arms_the_delete_confirm() {
        let mut app = fixture::app();
        app.msg_cursor = 0;
        app.focus = Focus::Main;
        app.composer_focus = false;
        app.self_id = app.messages_mut()[0].user_id.clone().unwrap_or_default();
        let ts = app.messages_mut()[0].ts.clone();
        handle(&mut app, key(KeyCode::Backspace));
        assert_eq!(app.deleting.as_deref(), Some(ts.as_str()));
        match handle(&mut app, key(KeyCode::Backspace)) {
            Action::Delete(_, t) => assert_eq!(t, ts),
            other => panic!("expected a delete, got {:?}", other),
        }
    }

    // Focus, not a mode: the composer has the keys by default, so typing is typing; tab
    // hands them to the message list, where the command letters work and enter opens the
    // thread; esc comes back to the composer with the words untouched.
    #[test]
    fn the_composer_has_the_keys_until_tab_takes_them_away() {
        let mut app = fixture::app();
        app.focus = Focus::Main;
        app.composer_focus = false;
        app.msg_cursor = 0;
        app.composer_focus = true;
        assert!(app.composer_focus, "the composer is focused by default");
        for c in "the mock".chars() {
            let action = handle(&mut app, key(KeyCode::Char(c)));
            if c == ' ' {
                continue;
            }
            assert!(matches!(action, Action::Typing), "{} was a command", c);
        }
        assert_eq!(app.draft, "the mock");
        assert!(!app.thread_open, "the t did not open a thread");
        assert!(
            app.messages_mut()[0].reactions.is_empty(),
            "the r did not react"
        );
        // Tab: the list has the keys, so the letters are commands again.
        handle(&mut app, key(KeyCode::Tab));
        assert!(!app.composer_focus);
        handle(&mut app, key(KeyCode::Char('t')));
        assert!(
            app.thread_open,
            "t opens the thread once the list has the keys"
        );
        // Esc comes back to the composer and leaves the words alone. the thread is closed with the
        // key, because closing it is what puts the channel's words back (review-log 698).
        handle(&mut app, key(KeyCode::Char('t')));
        assert!(!app.thread_open, "t closes the thread it opened");
        handle(&mut app, key(KeyCode::Esc));
        assert!(app.composer_focus);
        assert_eq!(app.draft, "the mock");
        // Enter in the list opens the thread on the selected message, which is the spec.
        handle(&mut app, key(KeyCode::Tab));
        match handle(&mut app, key(KeyCode::Enter)) {
            Action::OpenThread(_, _) => {}
            other => panic!("expected a thread, got {:?}", other),
        }
        // A control key that is not text still works from the composer.
        app.composer_focus = true;
        handle(
            &mut app,
            KeyEvent::new(KeyCode::Char('f'), KeyModifiers::CONTROL),
        );
        assert!(
            app.searching,
            "ctrl+f still opens search while the composer has the keys"
        );
    }

    // `C` asks for every channel; enter opens one the user is in, joins one they are
    // not, and moving past the last row asks for the next page instead of stopping.
    #[test]
    fn c_browses_channels_and_joins_the_ones_outside() {
        let mut app = fixture::app();
        app.focus = Focus::Sidebar;
        match handle(&mut app, key(KeyCode::Char('C'))) {
            Action::Browse(cursor) => assert!(cursor.is_empty()),
            other => panic!("expected a browse, got {:?}", other),
        }
        assert!(
            app.browse_open,
            "the browser is open before the answer lands"
        );
        assert!(
            !app.browse_asked,
            "and it does not claim the workspace has no channels"
        );
        let line: oblak_protocol::Line = serde_json::from_str(
            r#"{"kind":"reply","id":14,"ok":true,"data":{"channels":[{"id":"C1","name":"general","member":true},{"id":"C9","name":"random","member":false},{"id":"C8","name":"old","member":true,"archived":true},{"id":"","name":"nameless","member":true}],"next_cursor":"p2"}}"#,
        )
        .unwrap();
        crate::apply::apply_line(&mut app, &line);
        assert!(app.browse_open);
        assert_eq!(app.browse.len(), 3, "the row with no id is dropped");
        assert_eq!(app.browse_next, "p2");
        match handle(&mut app, key(KeyCode::Enter)) {
            Action::OpenChannel(id) => assert_eq!(id, "C1"),
            other => panic!("expected an open, got {:?}", other),
        }
        handle(&mut app, key(KeyCode::Char('C')));
        crate::apply::apply_line(&mut app, &line);
        handle(&mut app, key(KeyCode::Char('j')));
        match handle(&mut app, key(KeyCode::Enter)) {
            Action::JoinChannel(id) => assert_eq!(id, "C9"),
            other => panic!("expected a join, got {:?}", other),
        }
        assert_eq!(app.status, "joining #random");
        // Past the last row with a cursor in hand: the next page is asked for.
        app.browse_open = true;
        app.browse_cursor = app.browse.len() - 1;
        match handle(&mut app, key(KeyCode::Char('j'))) {
            Action::Browse(cursor) => assert_eq!(cursor, "p2"),
            other => panic!("expected a page, got {:?}", other),
        }
        assert!(app.browse_more, "the next page is appended, not swapped in");
    }

    // `M` marks everything read only on the second press, esc calls it off, and the
    // reply says what it skipped instead of pretending it all worked.
    #[test]
    fn m_needs_a_second_press_to_mark_everything_read() {
        let mut app = fixture::app();
        app.focus = Focus::Sidebar;
        assert!(matches!(
            handle(&mut app, key(KeyCode::Char('M'))),
            Action::None
        ));
        assert!(app.mark_armed);
        handle(&mut app, key(KeyCode::Esc));
        assert!(!app.mark_armed);
        assert_eq!(app.status, "mark all read cancelled");
        handle(&mut app, key(KeyCode::Char('M')));
        assert!(matches!(
            handle(&mut app, key(KeyCode::Char('M'))),
            Action::MarkAllRead
        ));
        assert!(!app.mark_armed);
        let line: oblak_protocol::Line = serde_json::from_str(
            r#"{"kind":"reply","id":13,"ok":true,"data":{"marked":["C1","C2"],"skipped":["C9"],"failed":[{"channel_id":"C3","error":"no messages to mark"}]}}"#,
        )
        .unwrap();
        crate::apply::apply_line(&mut app, &line);
        assert_eq!(app.status, "marked 2 · skipped 1 · failed 1");
        assert!(app.sidebar_wanted, "the sidebar has to be asked again");
    }

    // `A` asks for the activity view; the reply fills it with the unread channels, a
    // count that arrives as a string still counts, and a row with no channel is dropped.
    // 10.1's `r`: a dead session takes the keys, `r` retries it, and every other key is nothing
    // (review-log 611).
    // 10.1's `⏎` on the no-workspaces pane asks the sidecar again (review-log 613).
    #[test]
    fn enter_asks_for_the_workspaces_again() {
        let mut app = fixture::app();
        app.team_id.clear();
        app.workspaces.clear();
        app.workspaces_answered = true;
        assert!(matches!(
            handle(&mut app, key(KeyCode::Enter)),
            Action::Workspaces
        ));
        // Before the answer there is nothing to ask again for.
        let mut app = fixture::app();
        app.team_id.clear();
        app.workspaces.clear();
        app.workspaces_answered = false;
        assert!(!matches!(
            handle(&mut app, key(KeyCode::Enter)),
            Action::Workspaces
        ));
    }

    #[test]
    fn a_dead_session_retries_on_r() {
        let mut app = fixture::app();
        app.state = oblak_protocol::SessionState::Dead;
        assert!(matches!(
            handle(&mut app, key(KeyCode::Char('r'))),
            Action::Retry
        ));
        assert_eq!(app.state, oblak_protocol::SessionState::Connecting);
        let mut app = fixture::app();
        app.state = oblak_protocol::SessionState::Dead;
        assert!(matches!(
            handle(&mut app, key(KeyCode::Char('j'))),
            Action::None
        ));
        assert_eq!(
            app.status,
            "not connected: only r and ctrl+q work · 3 unread · 1 mention"
        );
        // a second one does not say it twice.
        handle(&mut app, key(KeyCode::Char('j')));
        assert_eq!(
            app.status,
            "not connected: only r and ctrl+q work · 3 unread · 1 mention"
        );
        app.status.clear();
        handle(&mut app, key(KeyCode::Enter));
        assert_eq!(app.status, "not connected: only r and ctrl+q work");
        // A live session's `r` is the react picker, not a retry.
        let mut app = fixture::app();
        app.state = oblak_protocol::SessionState::Live;
        app.focus = Focus::Main;
        app.composer_focus = false;
        assert!(!matches!(
            handle(&mut app, key(KeyCode::Char('r'))),
            Action::Retry
        ));
    }

    // signed out, a key that does nothing says why, and `r` does not say it is connecting to the
    // workspace that is gone (review-log 713).
    #[test]
    fn after_a_sign_out_the_keys_say_what_works() {
        let mut app = fixture::app();
        app.team_id = "T1".to_string();
        app.state = oblak_protocol::SessionState::Dead;
        app.signed_out = Some("T1".to_string());
        for code in [KeyCode::Char('j'), KeyCode::Enter, KeyCode::Esc] {
            app.status = "signed out of T1; the history stays".to_string();
            assert_eq!(handle(&mut app, key(code)), Action::None);
            assert_eq!(
                app.status,
                "signed out of hackclub: r looks for another workspace, ctrl+q quits"
            );
        }
        assert_eq!(handle(&mut app, key(KeyCode::Char('r'))), Action::Retry);
        assert_eq!(app.status, "looking for another workspace");
        assert_eq!(app.state, oblak_protocol::SessionState::Connecting);
    }

    #[test]
    fn a_opens_the_activity_view() {
        let mut app = fixture::app();
        app.focus = Focus::Main;
        app.composer_focus = false;
        assert!(matches!(
            handle(&mut app, key(KeyCode::Char('A'))),
            Action::Activity
        ));
        let line: oblak_protocol::Line = serde_json::from_str(
            r#"{"kind":"reply","id":12,"ok":true,"data":{"channels":[{"channel_id":"C2","mentions":"2","muted":false},{"channel_id":"C3","mentions":0,"muted":true},{"channel_id":"","mentions":4}],"unread_channels":3,"mentions":2,"threads":[],"stale":true}}"#,
        )
        .unwrap();
        crate::apply::apply_line(&mut app, &line);
        assert!(app.activity_open);
        assert!(
            app.activity_stale,
            "the reply said the counts may be behind"
        );
        assert_eq!(app.activity.len(), 2, "the row with no channel is dropped");
        assert_eq!(app.activity[0].mentions, 2);
        assert!(app.activity[1].muted);
        handle(&mut app, key(KeyCode::Char('j')));
        assert_eq!(app.activity_cursor, 1);
        // Enter opens the row into its messages, which is what 10.11 asks for; `o` is what
        // opens the channel itself, and it closes the pane as Enter used to.
        match handle(&mut app, key(KeyCode::Enter)) {
            Action::ExpandUnread(id) => assert_eq!(id, "C3"),
            other => panic!("expected an expansion, got {:?}", other),
        }
        assert!(app.activity_open, "expanding does not close the view");
        assert_eq!(app.activity_expanded.as_deref(), Some("C3"));
        match handle(&mut app, key(KeyCode::Char('o'))) {
            Action::OpenChannel(id) => assert_eq!(id, "C3"),
            other => panic!("expected an open, got {:?}", other),
        }
        assert!(!app.activity_open);
    }

    // Sending leaves the composer empty and marked changed, so the draft that became a
    // message is deleted rather than left behind.
    #[test]
    fn sending_marks_the_draft_for_deletion() {
        let mut app = fixture::app();
        app.open_channel = Some(0);
        app.cloud_drafts = vec![("D1".to_string(), "C1".to_string(), "old".to_string())];
        app.focus = Focus::Main;
        app.composer_focus = false;
        app.draft = "a message".to_string();
        app.composer_focus = true;
        assert!(matches!(
            handle(&mut app, key(KeyCode::Enter)),
            Action::Send(_)
        ));
        assert!(app.draft.is_empty());
        assert!(app.draft_dirty);
        assert_eq!(app.draft_to_delete(), Some("D1".to_string()));
    }

    // What goes back to Slack: the text once the composer has something in it, and the
    // draft's id to delete once it is emptied again.
    #[test]
    fn the_composer_decides_what_goes_back_to_slack() {
        let mut app = fixture::app();
        app.open_channel = Some(0);
        assert!(
            app.draft_to_save().is_none(),
            "nothing typed, nothing to save"
        );
        app.draft = "half a thought".to_string();
        app.draft_dirty = true;
        assert_eq!(
            app.draft_to_save(),
            Some(("C1".to_string(), "half a thought".to_string()))
        );
        app.draft = "   ".to_string();
        assert!(app.draft_to_save().is_none(), "whitespace is not a draft");
        app.cloud_drafts = vec![("D1".to_string(), "C1".to_string(), "old".to_string())];
        app.draft.clear();
        assert_eq!(app.draft_to_delete(), Some("D1".to_string()));
        app.draft = "typing again".to_string();
        assert!(
            app.draft_to_delete().is_none(),
            "no delete while there is text"
        );
        app.draft_dirty = false;
        assert!(
            app.draft_to_save().is_none(),
            "nothing changed, nothing to write"
        );
    }

    // Slack's own cloud draft comes back into an empty composer, and never over words
    // already typed; a refused drafts call says which code refused it.
    #[test]
    fn a_cloud_draft_fills_an_empty_composer() {
        let mut app = fixture::app();
        app.open_channel = Some(0);
        let line: oblak_protocol::Line = serde_json::from_str(
            r#"{"kind":"reply","id":10,"ok":true,"data":{"drafts":[{"id":"D1","channel_id":"C1","text":"half written on the laptop"},{"id":"D2","channel_id":"C2","text":"elsewhere"}],"available":true}}"#,
        )
        .unwrap();
        crate::apply::apply_line(&mut app, &line);
        assert_eq!(app.draft, "half written on the laptop");
        assert_eq!(app.status, "cloud draft restored");
        assert_eq!(
            app.cloud_draft("C1").map(|(_, t)| t),
            Some("half written on the laptop".to_string())
        );
        assert_eq!(
            app.cloud_draft("C2").map(|(id, _)| id),
            Some("D2".to_string())
        );
        app.draft = "typed here".to_string();
        crate::apply::apply_line(&mut app, &line);
        assert_eq!(app.draft, "typed here", "a draft never overwrites typing");
        let refused: oblak_protocol::Line = serde_json::from_str(
            r#"{"kind":"reply","id":11,"ok":true,"data":{"drafts":[],"available":false,"error":"invalid_arguments"}}"#,
        )
        .unwrap();
        crate::apply::apply_line(&mut app, &refused);
        assert_eq!(app.status, "cloud drafts unavailable (invalid_arguments)");
    }

    // A half-written message survives switching away and back, and an empty composer
    // leaves no draft behind.
    #[test]
    fn a_draft_survives_a_channel_switch() {
        let mut app = fixture::app();
        app.open_channel = Some(0);
        app.draft = "half a thought".to_string();
        app.stash_draft("C1");
        app.draft.clear();
        assert_eq!(app.kept_draft("C1"), "half a thought");
        let line: oblak_protocol::Line = serde_json::from_str(
            r#"{"kind":"reply","id":9,"ok":true,"data":{"channel":{"id":"C1"},"messages":[],"reached_start":true}}"#,
        )
        .unwrap();
        crate::apply::apply_line(&mut app, &line);
        assert_eq!(app.draft, "half a thought");
        app.draft.clear();
        app.stash_draft("C1");
        assert_eq!(app.kept_draft("C1"), "", "an empty composer keeps nothing");
        assert!(app.drafts.is_empty());
    }

    // Names come off the people reply: a row draws the name it has and the id it does
    // not, and the unnamed list is what the loop asks about.
    #[test]
    fn people_reply_names_the_page() {
        let mut app = fixture::app();
        app.open_channel = Some(0);
        // An open reply tells the loop to ask for the names of that page.
        let open: oblak_protocol::Line = serde_json::from_str(
            r#"{"kind":"reply","id":8,"ok":true,"data":{"channel":{"id":"C1"},"messages":[{"ts":"100.0","user_id":"U1","text":"hi"}],"reached_start":true}}"#,
        )
        .unwrap();
        crate::apply::apply_line(&mut app, &open);
        assert!(app.names_wanted);
        app.set_messages(Vec::new());
        for (ts, id) in [("100.0", "U1"), ("101.0", "U2"), ("102.0", "U1")] {
            app.push_message(oblak_store::Message::text("C1", ts, id, "hi"));
        }
        assert_eq!(app.unnamed(), vec!["U1".to_string(), "U2".to_string()]);
        let line: oblak_protocol::Line = serde_json::from_str(
            r#"{"kind":"reply","id":7,"ok":true,"data":{"people":[{"id":"U1","display_name":"alice","real_name":"Alice Chen"},{"id":"U2","display_name":7,"real_name":"Bob Ray"}]}}"#,
        )
        .unwrap();
        crate::apply::apply_line(&mut app, &line);
        assert_eq!(app.name_of("U1"), "alice");
        assert_eq!(
            app.name_of("U2"),
            "Bob Ray",
            "a name sent as a number falls back"
        );
        assert_eq!(app.name_of("U9"), "U9", "an unknown id draws as itself");
        assert!(app.unnamed().is_empty());
    }

    // `i` asks for the author of the selected message and the reply opens the card;
    // esc closes it and a message with no author says so.
    #[test]
    fn i_opens_the_person_card_for_the_author() {
        let mut app = fixture::app();
        app.msg_cursor = 0;
        app.focus = Focus::Main;
        app.composer_focus = false;
        let who = app.messages_mut()[0].user_id.clone().unwrap_or_default();
        match handle(&mut app, key(KeyCode::Char('i'))) {
            Action::Person(id) => assert_eq!(id, who),
            other => panic!("expected a person, got {:?}", other),
        }
        assert!(app.person_open, "the card is open before the answer lands");
        assert!(
            !app.person_asked,
            "and it does not claim to know who it is yet"
        );
        let line: oblak_protocol::Line = serde_json::from_str(
            r#"{"kind":"reply","id":6,"ok":true,"data":{"id":"U1","name":"alice","display_name":"alice","real_name":"Alice Chen","title":"designer","email":"alice@example.test","is_bot":false,"deleted":false,"timezone":"IST","status_emoji":":palm_tree:","status_text":"out friday","avatar":"https://example.test/a.png"}}"#,
        )
        .unwrap();
        crate::apply::apply_line(&mut app, &line);
        assert!(app.person_open);
        let person = app.person.clone().unwrap();
        assert_eq!(person.display_name, "alice");
        assert_eq!(person.title, "designer");
        assert_eq!(person.status, "\u{1f334} out friday");
        assert!(!person.is_bot);
        handle(&mut app, key(KeyCode::Esc));
        assert!(!app.person_open);
        app.messages_mut()[0].user_id = None;
        assert!(matches!(
            handle(&mut app, key(KeyCode::Char('i'))),
            Action::None
        ));
        assert_eq!(app.status, "no author on this message");
    }

    // The unread divider lands on the first message past the read marker, and goes
    // away when there is no marker or nothing newer than it.
    #[test]
    fn the_divider_lands_on_the_first_unread_message() {
        let mut app = fixture::app();
        app.open_channel = Some(0);
        app.rows[0].last_read = "105.0".to_string();
        app.set_messages(Vec::new());
        for (ts, text) in [
            ("100.0", "old"),
            ("105.0", "read to here"),
            ("110.0", "new"),
        ] {
            let mut m = oblak_store::Message::text("C1", ts, "bob", text);
            m.channel_id = "C1".to_string();
            app.push_message(m);
        }
        assert_eq!(app.divider_at(), Some(2));
        app.rows[0].last_read = "999.0".to_string();
        assert_eq!(app.divider_at(), None, "nothing newer than the marker");
        app.rows[0].last_read = String::new();
        assert_eq!(app.divider_at(), None, "no marker, no divider");
        app.rows[0].last_read = "not a ts".to_string();
        assert_eq!(
            app.divider_at(),
            None,
            "a marker that is not a ts is no marker"
        );
    }

    // ctrl+k narrows to what has been typed and enter opens the row under the cursor;
    // a query that matches nothing says so instead of opening the wrong channel.
    #[test]
    fn ctrl_k_jumps_to_a_channel_by_name() {
        let mut app = fixture::app();
        let ctrl_k = KeyEvent::new(KeyCode::Char('k'), KeyModifiers::CONTROL);
        handle(&mut app, ctrl_k);
        assert!(app.switching);
        for c in "gen".chars() {
            handle(&mut app, key(KeyCode::Char(c)));
        }
        assert_eq!(app.switch_query, "gen");
        let hits = app.switch_hits();
        assert_eq!(hits.len(), 1, "only one row holds gen");
        match handle(&mut app, key(KeyCode::Enter)) {
            Action::OpenChannel(id) => assert_eq!(id, app.rows[hits[0]].id),
            other => panic!("expected an open, got {:?}", other),
        }
        assert!(!app.switching);
        handle(&mut app, ctrl_k);
        for c in "zzz".chars() {
            handle(&mut app, key(KeyCode::Char(c)));
        }
        assert!(matches!(
            handle(&mut app, key(KeyCode::Enter)),
            Action::None
        ));
        assert_eq!(app.status, "nothing matches");
    }

    // The open reply's header counts land on the app, a count sent as a string still
    // counts, and one that is not a number at all costs only itself.
    #[test]
    fn the_header_counts_come_off_the_open_reply() {
        let mut app = fixture::app();
        app.opening = Some("C1".into());
        let line: oblak_protocol::Line = serde_json::from_str(
            r#"{"kind":"reply","id":4,"ok":true,"data":{"channel":{"id":"C1","name":"general","pins":3,"bookmarks":"2","topic":"deploys and noise"},"messages":[{"ts":"100.0","text":"hi"}]}}"#,
        )
        .unwrap();
        crate::apply::apply_line(&mut app, &line);
        assert_eq!(app.head_pins, 3);
        assert_eq!(app.head_bookmarks, 2);
        assert_eq!(app.head_topic, "deploys and noise");
        let bad: oblak_protocol::Line = serde_json::from_str(
            r#"{"kind":"reply","id":5,"ok":true,"data":{"channel":{"id":"C1","pins":"lots","bookmarks":7},"messages":[{"ts":"101.0","text":"still here"}]}}"#,
        )
        .unwrap();
        crate::apply::apply_line(&mut app, &bad);
        assert_eq!(app.head_pins, -1, "a count that is not a number is unknown");
        assert_eq!(app.head_bookmarks, 7);
        assert_eq!(app.messages().len(), 1, "the page still opened");
        assert_eq!(app.messages_mut()[0].text, "still here");
    }

    // `b` asks for the channel's bookmarks; enter hands the link to the opener, and a
    // bookmark with no link says so instead of opening nothing.
    #[test]
    fn b_lists_bookmarks_and_enter_opens_one() {
        let mut app = fixture::app();
        app.open_channel = Some(0);
        app.focus = Focus::Main;
        app.composer_focus = false;
        assert!(matches!(
            handle(&mut app, key(KeyCode::Char('b'))),
            Action::Bookmarks
        ));
        let line: oblak_protocol::Line = serde_json::from_str(
            r#"{"kind":"reply","id":3,"ok":true,"data":{"channel_id":"C1","bookmarks":[{"id":"Bk1","title":"runbook","link":"https://example.test/runbook","type":"link"},{"id":"Bk2","title":"no link","link":7,"type":"link"}]}}"#,
        )
        .unwrap();
        crate::apply::apply_line(&mut app, &line);
        assert!(app.bookmarks_open);
        assert_eq!(app.bookmarks.len(), 2);
        match handle(&mut app, key(KeyCode::Enter)) {
            Action::OpenLink(link) => assert_eq!(link, "https://example.test/runbook"),
            other => panic!("expected a link, got {:?}", other),
        }
        handle(&mut app, key(KeyCode::Char('j')));
        assert_eq!(app.bookmark_cursor, 1);
        assert!(matches!(
            handle(&mut app, key(KeyCode::Enter)),
            Action::None
        ));
        assert_eq!(app.status, "that bookmark has no link");
        handle(&mut app, key(KeyCode::Esc));
        assert!(!app.bookmarks_open);
    }

    // Enter on a person card is the DM with them: the card's `enter message` line, and one
    // command rather than a special case for a conversation that does not exist yet.
    #[test]
    fn enter_on_a_person_opens_their_dm() {
        let mut app = crate::fixture::app();
        app.person = Some(crate::app::Person {
            id: "U9".to_string(),
            display_name: "Alice".to_string(),
            real_name: "Alice Chen".to_string(),
            title: String::new(),
            email: String::new(),
            timezone: String::new(),
            status: String::new(),
            is_bot: false,
            deleted: false,
        });
        app.person_open = true;
        match handle(&mut app, key(KeyCode::Enter)) {
            Action::OpenDm(id) => assert_eq!(id, "U9"),
            other => panic!("expected the DM with U9, got {:?}", other),
        }
        assert!(!app.person_open, "the card closes behind the DM");
    }

    // `f` follows the thread on screen and the same key stops following it; outside a thread
    // it is a letter, not a command.
    // The pins list opens on the press, not on the answer: a key that waits for the reply to
    // show anything at all looks like a key that does nothing.
    #[test]
    fn the_pins_list_opens_on_the_press() {
        let mut app = fixture::app();
        app.focus = Focus::Main;
        app.composer_focus = false;
        app.open_channel = Some(0);
        assert!(!app.pins_open);
        assert!(matches!(
            handle(&mut app, key(KeyCode::Char('P'))),
            Action::Pins
        ));
        assert!(app.pins_open, "the pane is on screen before the reply");
        assert!(
            !app.pins_loaded,
            "and it does not claim to know what is in it"
        );
    }

    // `x` in the sidebar leaves a channel and it takes two presses: the first arms and says so,
    // the second sends. A DM is hidden rather than left, and this key does not do that.
    #[test]
    fn x_leaves_a_channel_after_a_confirm() {
        let mut app = fixture::app();
        app.focus = Focus::Sidebar;
        let at = app
            .order
            .iter()
            .position(|i| app.rows[*i].kind == crate::app::RowKind::Channel)
            .expect("a channel row");
        app.cursor = at;
        let id = app.rows[app.order[at]].id.clone();
        assert!(matches!(
            handle(&mut app, key(KeyCode::Char('x'))),
            Action::None
        ));
        assert_eq!(app.leave_armed.as_deref(), Some(id.as_str()));
        assert!(
            app.status.contains("again to confirm"),
            "the confirm says what to press"
        );
        match handle(&mut app, key(KeyCode::Char('x'))) {
            Action::Leave(got) => assert_eq!(got, id),
            other => panic!("expected a leave, got {:?}", other),
        }
        assert_eq!(app.leave_armed, None, "the confirm is used up");
    }

    // `f` cycles the filter and puts the cursor back at the top of the list it is now looking
    // at, because the row it was on may not be in that list any more.
    // `F` opens 10.21's file list, `esc` closes it, and `j` on the last row asks for the next page
    // with the cursor the answer carried (review-log 641).
    #[test]
    fn f_opens_the_channel_files_and_the_last_row_pages() {
        let mut app = crate::fixture::app();
        match handle(&mut app, key(KeyCode::Char('F'))) {
            Action::Files(cursor) => assert!(cursor.is_empty()),
            other => panic!("{:?}", other),
        }
        assert!(app.files_open, "the pane opens on the press");
        assert!(!app.files_asked, "and says it is asking");
        app.files_asked = true;
        app.files = vec![
            crate::app::ChannelFile {
                id: "F1".into(),
                name: "one".into(),
                ..Default::default()
            },
            crate::app::ChannelFile {
                id: "F2".into(),
                name: "two".into(),
                ..Default::default()
            },
        ];
        app.files_next = "p2".into();
        app.files_cursor = 0;
        handle(&mut app, key(KeyCode::Char('j')));
        assert_eq!(app.files_cursor, 1, "j moves the cursor");
        match handle(&mut app, key(KeyCode::Char('j'))) {
            Action::Files(cursor) => assert_eq!(cursor, "p2"),
            other => panic!("{:?}", other),
        }
        assert!(app.files_more && app.files_loading);
        handle(&mut app, key(KeyCode::Esc));
        assert!(!app.files_open, "esc closes it");
    }

    #[test]
    fn f_cycles_the_activity_filter() {
        let mut app = fixture::app();
        app.activity_open = true;
        app.activity_cursor = 3;
        assert_eq!(app.activity_filter, crate::app::ActivityFilter::All);
        handle(&mut app, key(KeyCode::Char('f')));
        assert_eq!(app.activity_filter, crate::app::ActivityFilter::Threads);
        assert_eq!(app.activity_cursor, 0, "the cursor goes back to the top");
        handle(&mut app, key(KeyCode::Char('f')));
        assert_eq!(app.activity_filter, crate::app::ActivityFilter::Unreads);
        handle(&mut app, key(KeyCode::Char('f')));
        assert_eq!(app.activity_filter, crate::app::ActivityFilter::All);
    }

    // A thread row in Activity opens the thread in its channel, which is what 10.11 says a
    // reply row does; an unread row expands instead.
    // The audit names `A` on the sidebar and the sidebar answered nothing on it: the key worked
    // only from the message list (review-log 563).
    // The box takes the keys when it opens: with the draft still focused every key went to the
    // draft and the box's own `esc close` did nothing (review-log 565).
    #[test]
    fn the_search_box_takes_the_keys_when_it_opens() {
        let mut app = crate::fixture::app();
        app.composer_focus = true;
        app.searching = true;
        app.search_query = "z".to_string();
        let _ = handle(&mut app, key(KeyCode::Enter));
        assert!(!app.composer_focus, "the draft gives the keys up");
        assert!(app.search_open, "and the box has them");
        assert_eq!(handle(&mut app, key(KeyCode::Esc)), Action::None);
        assert!(!app.search_open, "esc closes it");
    }

    // Enter on a query opens the results box: it used to return the command and leave the box
    // shut, so the answer had nowhere to land and `search_open` was a state only tests set
    // (review-log 564).
    #[test]
    fn enter_opens_the_search_box() {
        let mut app = crate::fixture::app();
        app.searching = true;
        app.search_query = "deploy".to_string();
        app.search_hits.clear();
        assert_eq!(
            handle(&mut app, key(KeyCode::Enter)),
            Action::Search("deploy".to_string())
        );
        assert!(app.search_open, "the box is open to take the answer");
        assert!(!app.searching, "and the input row has handed over");
    }

    #[test]
    fn a_opens_the_activity_view_from_the_sidebar() {
        let mut app = crate::fixture::app();
        app.focus = crate::app::Focus::Sidebar;
        assert_eq!(
            handle(&mut app, key(KeyCode::Char('A'))),
            Action::Activity,
            "the sidebar opens the view"
        );
        assert!(app.activity_open, "and says it is open");
    }

    #[test]
    fn a_thread_row_in_activity_opens_the_thread() {
        let mut app = fixture::app();
        app.activity_open = true;
        app.activity = vec![crate::app::ActivityRow {
            kind: crate::app::ActivityKind::Thread,
            channel_id: "C2".to_string(),
            channel_name: "pxl".to_string(),
            mentions: 0,
            muted: false,
            last_read: String::new(),
            root_ts: "100.0".to_string(),
            last_ts: "120.0".to_string(),
        }];
        app.activity_cursor = 0;
        match handle(&mut app, key(KeyCode::Enter)) {
            Action::OpenThread(channel, root) => {
                assert_eq!(channel, "C2");
                assert_eq!(root, "100.0");
            }
            other => panic!("expected the thread, got {:?}", other),
        }
        assert!(!app.activity_open, "opening a thread closes the list");
    }

    // The status row opens the same one-line prompt the save-to path uses, with what is set
    // now already in it, and Enter sends it as the status.
    #[test]
    fn the_status_row_sets_a_status() {
        let mut app = crate::fixture::app();
        app.own_status = "shipping".to_string();
        app.settings_open = true;
        app.settings_cursor = app
            .settings()
            .iter()
            .position(|s| matches!(s.kind, SettingKind::Status))
            .expect("a status row");
        assert!(matches!(settings_change(&mut app), Action::None));
        assert!(app.path_prompt && app.status_prompt, "the prompt opens");
        assert_eq!(
            app.path_input, "shipping",
            "the current status is in the prompt"
        );
        assert!(!app.settings_open, "the list closes behind the prompt");
        app.path_input = "on holiday".to_string();
        match handle(&mut app, key(KeyCode::Enter)) {
            Action::SetStatus(text) => assert_eq!(text, "on holiday"),
            other => panic!("expected a status, got {:?}", other),
        }
        assert_eq!(app.own_status, "on holiday");
        assert!(!app.status_prompt);
    }

    #[test]
    fn f_follows_the_thread_on_screen() {
        let mut app = crate::fixture::app();
        app.focus = Focus::Main;
        app.composer_focus = false;
        app.thread_open = true;
        app.thread_root = Some("100.0".to_string());
        app.thread_channel = Some("C9".to_string());
        match handle(&mut app, key(KeyCode::Char('f'))) {
            Action::FollowThread(channel, root, on) => {
                assert_eq!(channel, "C9", "the thread's own channel");
                assert_eq!(root, "100.0");
                assert!(on, "a thread that is not followed is followed");
            }
            other => panic!("expected a follow, got {:?}", other),
        }
        app.thread_following = true;
        match handle(&mut app, key(KeyCode::Char('f'))) {
            Action::FollowThread(_, _, on) => assert!(!on, "a followed thread is unfollowed"),
            other => panic!("expected an unfollow, got {:?}", other),
        }
        app.thread_open = false;
        assert!(
            !matches!(
                handle(&mut app, key(KeyCode::Char('f'))),
                Action::FollowThread(..)
            ),
            "outside a thread f is not a command"
        );
    }

    // `@` on a person card drops a mention of them into the composer and hands the keys back
    // to it, which is the card's `@ mention` line.
    #[test]
    fn at_on_a_person_card_mentions_them() {
        let mut app = crate::fixture::app();
        app.person = Some(crate::app::Person {
            id: "U9".to_string(),
            display_name: "Alice".to_string(),
            real_name: "Alice Chen".to_string(),
            title: String::new(),
            email: String::new(),
            timezone: String::new(),
            status: String::new(),
            is_bot: false,
            deleted: false,
        });
        app.person_open = true;
        app.draft.clear();
        assert!(matches!(
            handle(&mut app, key(KeyCode::Char('@'))),
            Action::Typing
        ));
        assert_eq!(app.draft, "<@U9> ");
        assert!(!app.person_open);
        assert!(app.composer_focus, "the composer takes the next keystroke");
    }

    // `p` pins the message under the cursor: the ts is the selected one, and a message the
    // client does not already hold as pinned is pinned.
    #[test]
    fn p_pins_the_selected_message() {
        let mut app = crate::fixture::app();
        let want = app.row_under_cursor().unwrap().ts.clone();
        match handle(&mut app, key(KeyCode::Char('p'))) {
            Action::Pin(ts, on) => {
                assert_eq!(ts, want);
                assert!(on, "a message the client does not hold as pinned is pinned");
            }
            other => panic!("expected a pin, got {:?}", other),
        }
    }

    // `P` asks for the channel's pins, and the reply opens the list; enter jumps to a pin that
    // is in the page on screen and says so when it is not.
    #[test]
    fn shift_p_lists_pins_and_enter_jumps_to_one() {
        let mut app = fixture::app();
        app.focus = Focus::Main;
        app.composer_focus = false;
        assert!(matches!(
            handle(&mut app, key(KeyCode::Char('P'))),
            Action::Pins
        ));
        let ts = app.messages_mut()[0].ts.clone();
        let line: oblak_protocol::Line = serde_json::from_str(&format!(
            r#"{{"kind":"reply","id":2,"ok":true,"data":{{"channel_id":"C1","pins":[{{"created":1,"created_by":"U1","ts":"{}","text":"pinned text","user_id":"U1"}},{{"created":2,"created_by":"U2","ts":7,"text":"bad row"}}]}}}}"#,
            ts
        ))
        .unwrap();
        crate::apply::apply_line(&mut app, &line);
        assert!(app.pins_open);
        assert_eq!(
            app.pins.len(),
            1,
            "the row with a number for a ts is dropped"
        );
        assert_eq!(app.pins[0].text, "pinned text");
        app.msg_cursor = app.messages().len() - 1;
        handle(&mut app, key(KeyCode::Enter));
        assert!(!app.pins_open);
        assert_eq!(app.row_under_cursor().unwrap().ts, ts);
    }

    // `n` jumps to a row with something unread and `N` comes back to it; with
    // nothing unread anywhere the status line says so instead of moving.
    #[test]
    fn n_jumps_to_the_next_unread_row() {
        let mut app = fixture::app();
        app.cursor = 0;
        app.focus = Focus::Sidebar;
        handle(&mut app, key(KeyCode::Char('n')));
        assert!(app.current_row().unwrap().unread > 0);
        let first = app.cursor;
        handle(&mut app, key(KeyCode::Char('n')));
        assert_ne!(app.cursor, first);
        handle(&mut app, key(KeyCode::Char('N')));
        assert_eq!(app.cursor, first);
        for row in app.rows.iter_mut() {
            row.unread = 0;
            row.mention = 0;
        }
        app.status.clear();
        handle(&mut app, key(KeyCode::Char('n')));
        assert_eq!(app.status, "nothing unread");
    }

    // the fixture's sections list the channels in another order than `rows` does, and a closed section
    // takes its rows out of the cursor's order: `n` and `N` follow what is on screen (review-log 700).
    #[test]
    fn n_follows_the_order_on_screen() {
        let mut app = fixture::app();
        app.focus = Focus::Sidebar;
        let on = |app: &App| app.current_row().unwrap().id.clone();
        let put = |app: &mut App, id: &str| {
            let at = app.order.iter().position(|i| app.rows[*i].id == id);
            app.cursor = at.expect("the row is on screen");
        };
        put(&mut app, "D1");
        handle(&mut app, key(KeyCode::Char('n')));
        assert_eq!(on(&app), "C3", "the next unread row below alice");
        handle(&mut app, key(KeyCode::Char('N')));
        assert_eq!(on(&app), "D1", "and back");

        put(&mut app, "C3");
        handle(&mut app, key(KeyCode::Left));
        put(&mut app, "D1");
        handle(&mut app, key(KeyCode::Char('n')));
        assert_eq!(on(&app), "C2", "a closed section is passed over");

        for r in app.rows.iter_mut().filter(|r| r.id != "C3") {
            r.unread = 0;
            r.mention = 0;
        }
        handle(&mut app, key(KeyCode::Char('n')));
        assert_eq!(on(&app), "C2", "the cursor stays");
        assert_eq!(app.status, "nothing unread in the open sections");
    }

    // A message written by someone else is not ours to edit or delete: with the
    // session's own id known, the keys say so instead of acting on a stranger's text.
    #[test]
    fn other_peoples_messages_are_not_ours_to_change() {
        let mut app = fixture::app();
        app.msg_cursor = 0;
        app.focus = Focus::Main;
        app.composer_focus = false;
        app.self_id = "U-someone-else".to_string();
        handle(&mut app, key(KeyCode::Char('e')));
        assert!(app.editing.is_none());
        assert_eq!(app.status, "not your message");
        handle(&mut app, key(KeyCode::Char('d')));
        assert!(app.deleting.is_none());
        assert_eq!(app.status, "not your message");
    }

    // `e` puts the message's own text in the composer and Enter sends it back as an
    // edit of that message, not as a new message.
    #[test]
    fn e_edits_the_message_under_the_cursor() {
        let mut app = fixture::app();
        app.msg_cursor = 0;
        app.focus = Focus::Main;
        app.composer_focus = false;
        app.self_id = app.messages_mut()[0].user_id.clone().unwrap_or_default();
        let ts = app.messages_mut()[0].ts.clone();
        let text = app.messages_mut()[0].text.clone();
        handle(&mut app, key(KeyCode::Char('e')));
        assert_eq!(app.draft, text);
        assert_eq!(app.editing.as_deref(), Some(ts.as_str()));
        match handle(&mut app, key(KeyCode::Enter)) {
            Action::Edit(_, t, body) => {
                assert_eq!(t, ts);
                assert_eq!(body, text);
            }
            other => panic!("expected an edit, got {:?}", other),
        }
        assert!(app.editing.is_none());
        assert!(app.draft.is_empty());
    }

    // `d` deletes on the second press and never on the first, and Esc calls it off.
    #[test]
    fn d_needs_a_second_press_to_delete() {
        let mut app = fixture::app();
        app.msg_cursor = 0;
        app.focus = Focus::Main;
        app.composer_focus = false;
        app.self_id = app.messages_mut()[0].user_id.clone().unwrap_or_default();
        let ts = app.messages_mut()[0].ts.clone();
        assert!(matches!(
            handle(&mut app, key(KeyCode::Char('d'))),
            Action::None
        ));
        assert_eq!(app.deleting.as_deref(), Some(ts.as_str()));
        handle(&mut app, key(KeyCode::Esc));
        assert!(app.deleting.is_none());
        handle(&mut app, key(KeyCode::Char('d')));
        match handle(&mut app, key(KeyCode::Char('d'))) {
            Action::Delete(_, t) => assert_eq!(t, ts),
            other => panic!("expected a delete, got {:?}", other),
        }
        assert!(app.deleting.is_none());
    }

    // `r` opens the picker and Enter sends the emoji under the cursor for the message
    // the picker was opened on.
    #[test]
    fn the_react_picker_sends_a_reaction() {
        let mut app = fixture::app();
        app.msg_cursor = 0;
        let ts = app.messages_mut()[0].ts.clone();
        handle(
            &mut app,
            KeyEvent::new(KeyCode::Char('r'), KeyModifiers::NONE),
        );
        assert!(app.reacting);
        match handle(&mut app, KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE)) {
            Action::React(_, t, name) => {
                assert_eq!(t, ts);
                assert_eq!(name, "thumbsup");
            }
            other => panic!("expected a reaction, got {:?}", other),
        }
        assert!(!app.reacting);
    }

    // Backspace in the picker takes the reaction off instead of adding it.
    #[test]
    fn backspace_in_the_react_picker_unreacts() {
        let mut app = fixture::app();
        app.msg_cursor = 0;
        let ts = app.messages_mut()[0].ts.clone();
        handle(
            &mut app,
            KeyEvent::new(KeyCode::Char('r'), KeyModifiers::NONE),
        );
        handle(&mut app, KeyEvent::new(KeyCode::Right, KeyModifiers::NONE));
        match handle(
            &mut app,
            KeyEvent::new(KeyCode::Backspace, KeyModifiers::NONE),
        ) {
            Action::Unreact(_, t, name) => {
                assert_eq!(t, ts);
                assert_eq!(name, "heart");
            }
            other => panic!("expected an unreact, got {:?}", other),
        }
        assert!(!app.reacting);
    }

    // The picker moves by one across and by a row down, and stops at the ends.
    #[test]
    fn the_react_picker_moves_by_a_row() {
        let mut app = fixture::app();
        handle(
            &mut app,
            KeyEvent::new(KeyCode::Char('r'), KeyModifiers::NONE),
        );
        handle(&mut app, KeyEvent::new(KeyCode::Down, KeyModifiers::NONE));
        assert_eq!(app.react_cursor, crate::app::EMOJI_COLS);
        handle(&mut app, KeyEvent::new(KeyCode::Left, KeyModifiers::NONE));
        assert_eq!(app.react_cursor, crate::app::EMOJI_COLS - 1);
        handle(&mut app, KeyEvent::new(KeyCode::Up, KeyModifiers::NONE));
        handle(&mut app, KeyEvent::new(KeyCode::Up, KeyModifiers::NONE));
        assert_eq!(app.react_cursor, 0);
        handle(&mut app, KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
        assert!(!app.reacting);
    }

    // Typing narrows the grid, which 10.6 asks for and the overlay had no line for: the letters
    // that used to walk the cursor now type, and the arrows move (review-log 418).
    #[test]
    fn typing_narrows_the_emoji_grid() {
        let mut app = fixture::app();
        app.composer_focus = true;
        handle(&mut app, key(KeyCode::Char(':')));
        assert!(app.emoji_picking, "the picker is open");
        let all = app.emoji_rows().len();
        for c in "heart".chars() {
            handle(&mut app, key(KeyCode::Char(c)));
        }
        assert_eq!(app.emoji_query, "heart");
        let rows = app.emoji_rows();
        assert!(!rows.is_empty(), "something matches");
        assert!(
            rows.len() < all,
            "and fewer than everything: {} of {}",
            rows.len(),
            all
        );
        assert!(rows.iter().all(|(n, _)| n.contains("heart")), "{:?}", rows);
        // Backspace takes the line back and the grid widens again.
        handle(&mut app, key(KeyCode::Backspace));
        assert_eq!(app.emoji_query, "hear");
        assert!(app.emoji_rows().len() >= rows.len(), "and the grid widens");
    }

    // Typing reaches past the first page, the closest name is the one enter takes, and what the
    // search adds stays inside a grid that does not scroll (review-log 689).
    #[test]
    fn typing_finds_an_emoji_the_first_page_does_not_have() {
        let mut app = fixture::app();
        app.emoji_query = "palm_tree".to_string();
        assert_eq!(app.emoji_rows()[0].0, "palm_tree");
        app.emoji_query = "ear".to_string();
        assert_eq!(app.emoji_rows()[0].0, "ear", "not the heart it is inside");
        app.emoji_query = "thumbsup".to_string();
        assert_eq!(app.emoji_rows().len(), 1, "one glyph is one row");
        app.emoji_query = "a".to_string();
        assert!(app.emoji_rows().len() <= crate::app::EMOJI.len() + 12);
    }

    // A workspace's own emoji takes no tone though a built-in has its name, and a glyph is sent as
    // the name Slack takes (review-log 689).
    #[test]
    fn a_tone_is_for_the_built_in_ones() {
        let mut app = fixture::app();
        app.emoji_tone = 3;
        assert_eq!(app.emoji_reaction(":wave:"), "wave");
        assert_eq!(app.emoji_reaction("\u{1F44B}"), "wave::skin-tone-3");
        app.emoji_tone = 1;
        assert_eq!(app.emoji_reaction("\u{2764}"), "heart");
    }

    // In react mode backspace takes the query back first and the reaction away only once the line
    // is empty: the narrower meaning first, which is the rule the file picker already follows
    // (review-log 418).
    #[test]
    fn react_backspace_takes_the_query_back_first() {
        let mut app = fixture::app();
        handle(&mut app, key(KeyCode::Char('r')));
        assert!(app.reacting, "the picker is open");
        handle(&mut app, key(KeyCode::Char('s')));
        assert_eq!(app.emoji_query, "s");
        let action = handle(&mut app, key(KeyCode::Backspace));
        assert!(matches!(action, Action::None), "{:?}", action);
        assert!(app.emoji_query.is_empty(), "the line gives way first");
        assert!(app.reacting, "and the picker is still open");
        let action = handle(&mut app, key(KeyCode::Backspace));
        assert!(matches!(action, Action::Unreact(..)), "{:?}", action);
    }

    // 10.16: the keymap is searchable with `/`, and it only ever paged (review-log 419).
    #[test]
    fn help_searches_the_keymap() {
        let mut app = fixture::app();
        handle(&mut app, key(KeyCode::Char('?')));
        assert!(app.help_open);
        handle(&mut app, key(KeyCode::Char('/')));
        assert!(app.help_searching, "the line is open");
        for c in "search".chars() {
            handle(&mut app, key(KeyCode::Char(c)));
        }
        assert_eq!(app.help_query, "search");
        assert_eq!(app.help_page, 0, "a new query starts at the first page");
        let rows = app.help_lines();
        assert!(!rows.is_empty(), "something matches");
        assert!(
            rows.len() < crate::app::KEYS.len(),
            "and fewer than the whole table: {} of {}",
            rows.len(),
            crate::app::KEYS.len()
        );
        assert!(
            rows.iter().all(|(k, d)| k.is_empty()
                || k.to_lowercase().contains("search")
                || d.to_lowercase().contains("search")),
            "{:?}",
            rows
        );
        // Enter keeps the answer and hands the keys back to paging.
        handle(&mut app, key(KeyCode::Enter));
        assert!(!app.help_searching);
        assert_eq!(app.help_query, "search", "the query stays");
        // Esc takes the query back before it closes the pane.
        handle(&mut app, key(KeyCode::Esc));
        assert!(app.help_query.is_empty(), "the query goes first");
        assert!(app.help_open, "and the pane is still open");
        handle(&mut app, key(KeyCode::Esc));
        assert!(!app.help_open);
    }

    // 10.18: the switcher matches fuzzily and puts what moved last at the top, so the list answers
    // "where was that channel" rather than reading alphabetically (review-log 423).
    #[test]
    fn the_switcher_ranks_by_match_then_recency() {
        let mut app = fixture::app();
        let base = app.rows[0].clone();
        let row = |id: &str, name: &str, latest: &str| {
            let mut r = base.clone();
            r.id = id.to_string();
            r.name = name.to_string();
            r.latest = latest.to_string();
            r
        };
        app.rows = vec![
            row("C1", "gen", "100.0"),
            row("C2", "general", "900.0"),
            row("C3", "backend-gen", "999.0"),
        ];
        // A prefix beats a substring, and inside a score the newer row comes first: `backend-gen`
        // is the newest of the three and still sorts last because its match is weaker.
        app.switch_query = "gen".to_string();
        assert_eq!(app.switch_hits(), vec![1, 0, 2]);
        // Nothing typed is everything, most recent first.
        app.switch_query.clear();
        assert_eq!(app.switch_hits(), vec![2, 1, 0]);
        // Letters with a gap still find the name: `gnrl` is `general`.
        app.switch_query = "gnrl".to_string();
        assert_eq!(app.switch_hits(), vec![1]);
    }

    // A paste lands as text in whatever line has the keys, and sends nothing: the loop dropped
    // `Event::Paste` on the floor before (review-log 425).
    #[test]
    fn a_paste_lands_where_the_keys_would() {
        let mut app = fixture::app();
        app.composer_focus = true;
        paste(&mut app, "one\ntwo\nthree");
        assert_eq!(
            app.draft, "one\ntwo\nthree",
            "the composer keeps the breaks"
        );
        app.draft.clear();
        app.path_prompt = true;
        paste(&mut app, "C:\\a\\b.txt\r\n");
        assert_eq!(app.path_input, "C:\\a\\b.txt ", "a path is one line");
        app.path_prompt = false;
        app.searching = true;
        paste(&mut app, "deploy\n");
        assert_eq!(app.search_query, "deploy ");
        app.searching = false;
        app.picking = true;
        paste(&mut app, "car");
        assert_eq!(app.pick_query, "car");
        assert_eq!(app.pick_cursor, 0);
        app.picking = false;
        app.emoji_picking = true;
        paste(&mut app, "heart");
        assert_eq!(app.emoji_query, "heart");
        assert_eq!(app.react_cursor, 0);
    }

    // A pasted three-line block lands as three lines and nothing is sent: the paste puts the words
    // in the draft, and the only thing that sends is Enter (review-log 426).
    #[test]
    fn a_pasted_block_is_three_lines_and_no_send() {
        let mut app = fixture::app();
        app.composer_focus = true;
        paste(&mut app, "one\ntwo\nthree\n");
        assert_eq!(
            app.draft, "one\ntwo\nthree\n",
            "all three lines, and the last break"
        );
        // Nothing went out; Enter is still the only thing that sends. The frame side is already
        // held: `a_draft_with_lines_shows_the_line_being_typed` draws a multi-line draft as its last
        // line behind a marker (review-log 400).
        let sent = handle(&mut app, key(KeyCode::Enter));
        match sent {
            Action::Send(text) => assert!(text.contains("one\ntwo\nthree"), "{:?}", text),
            other => panic!("expected a send, got {:?}", other),
        }
    }

    // The drafts cursor walks both halves of the list, and Enter on a local draft opens its
    // channel, which is what puts the words back in the composer (review-log 427).
    #[test]
    fn the_drafts_cursor_walks_both_halves() {
        let mut app = fixture::app();
        app.drafts_open = true;
        app.cloud_drafts = vec![("D1".to_string(), "C1".to_string(), "a".to_string())];
        app.drafts = vec![("C2".to_string(), "b".to_string())];
        handle(&mut app, key(KeyCode::Down));
        assert_eq!(app.draft_cursor, 1, "the local draft is a row too");
        match handle(&mut app, key(KeyCode::Enter)) {
            Action::OpenChannel(id) => assert_eq!(id, "C2"),
            other => panic!("expected an open, got {:?}", other),
        }
        assert!(!app.drafts_open);
    }

    // 10.6: `1`-`6` pick a skin tone for the emoji under the cursor, the choice is remembered for
    // the session, and it reaches the glyph, the shortcode and the reaction name (review-log 428).
    #[test]
    fn a_skin_tone_is_picked_and_remembered() {
        let mut app = fixture::app();
        app.composer_focus = true;
        handle(&mut app, key(KeyCode::Char(':')));
        assert!(app.emoji_picking, "the picker is open");
        assert_eq!(
            crate::app::EMOJI[0].0,
            "thumbsup",
            "the cursor starts on a toneable one"
        );
        handle(&mut app, key(KeyCode::Char('3')));
        assert_eq!(app.emoji_tone, 3);
        assert_eq!(app.emoji_query, "", "a digit is a tone, not a query");
        let glyph = app.emoji_glyph("thumbsup", "\u{1F44D}");
        assert!(
            glyph.ends_with('\u{1F3FC}'),
            "skin-tone-3 is the third modifier: {:?}",
            glyph
        );
        assert_eq!(app.emoji_shortcode("thumbsup"), ":thumbsup::skin-tone-3:");
        assert_eq!(app.emoji_reaction("thumbsup"), "thumbsup::skin-tone-3");
        // An emoji Unicode gives no tone keeps its glyph and its plain shortcode.
        assert_eq!(app.emoji_glyph("tada", "\u{1F389}"), "\u{1F389}");
        assert_eq!(app.emoji_shortcode("tada"), ":tada:");
        // Enter writes the toned shortcode into the draft.
        handle(&mut app, key(KeyCode::Enter));
        assert_eq!(app.draft, ":thumbsup::skin-tone-3: ");
        // And the choice is still there in the other grid: 10.6 says it lasts the session.
        app.emoji_picking = false;
        app.reacting = true;
        assert_eq!(app.emoji_tone, 3);
    }

    // `y` pastes what the pane showed, the image cache row included: a paste that leaves out a
    // line the screen showed is one somebody has to correct (review-log 420).
    #[test]
    fn the_diagnostics_copy_carries_the_image_cache_row() {
        let mut app = fixture::app();
        app.diag_open = true;
        app.diag = vec![("version".to_string(), "0.1".to_string())];
        match handle(&mut app, key(KeyCode::Char('y'))) {
            Action::Copy(text) => {
                assert!(text.contains("version: 0.1"), "{:?}", text);
                assert!(text.contains("image cache:"), "{:?}", text);
                assert!(text.contains("KB of"), "{:?}", text);
            }
            other => panic!("expected a copy, got {:?}", other),
        }
    }

    // Esc closes an open result pane and leaves the focus where it was; the plain
    // Esc arm used to sit above the guarded one, so the guard never ran.
    #[test]
    fn esc_closes_the_result_pane_first() {
        let mut app = fixture::app();
        app.search_open = true;
        app.focus = crate::app::Focus::Main;
        handle(&mut app, KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
        assert!(!app.search_open);
        assert!(matches!(app.focus, crate::app::Focus::Main));
    }

    // The picker lists folders before files, each group sorted, so a folder is
    // never hidden under a long list of files.
    #[test]
    fn the_picker_lists_folders_first() {
        let root = std::env::temp_dir().join("oblak-pick-order");
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::create_dir_all(root.join("zdir"));
        let _ = std::fs::write(root.join("afile"), b"x");
        let _ = std::fs::write(root.join("mfile"), b"x");
        let entries = crate::app::pick_entries(&root.to_string_lossy());
        assert_eq!(
            entries,
            vec![
                "zdir/".to_string(),
                "afile".to_string(),
                "mfile".to_string()
            ]
        );
    }

    // ctrl+o lists a directory; Enter on a folder walks into it, Enter on a file
    // returns the upload for that path.
    #[test]
    fn the_picker_walks_and_takes_a_file() {
        let mut app = App::new("x");
        app.composer_focus = false;
        let dir = std::env::temp_dir();
        let sub = dir.join("oblak-pick-test");
        let _ = std::fs::create_dir_all(&sub);
        let _ = std::fs::write(sub.join("a.txt"), b"x");
        app.picking = true;
        app.pick_dir = sub.to_string_lossy().into_owned();
        app.pick_entries = vec!["a.txt".to_string()];
        app.pick_cursor = 0;
        let enter = KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE);
        match handle(&mut app, enter) {
            Action::Upload(p) => assert!(p.ends_with("a.txt"), "got {}", p),
            other => panic!("expected an upload, got {:?}", other),
        }
        assert!(!app.picking);
    }

    // `a` takes a typed path and returns an upload; the path is never typed into the
    // composer, where it would be sent as a message. ctrl+o is the picker instead.
    #[test]
    fn ctrl_o_takes_a_path_and_returns_an_upload() {
        let mut app = App::new("x");
        app.composer_focus = false;
        let open = KeyEvent::new(KeyCode::Char('a'), KeyModifiers::NONE);
        assert_eq!(handle(&mut app, open), Action::None);
        assert!(app.path_prompt);
        for c in "C:/tmp/a.png".chars() {
            handle(
                &mut app,
                KeyEvent::new(KeyCode::Char(c), KeyModifiers::NONE),
            );
        }
        assert_eq!(app.draft, "");
        let enter = KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE);
        assert_eq!(
            handle(&mut app, enter),
            Action::Upload("C:/tmp/a.png".into())
        );
        assert!(!app.path_prompt);
    }

    // `t` on a reply opens the thread it belongs to, not a thread rooted at the reply.
    #[test]
    fn t_opens_the_thread_a_message_belongs_to() {
        let mut app = App::new("x");
        app.composer_focus = false;
        app.rows.push(crate::app::Row {
            id: "C1".into(),
            name: "general".into(),
            user: String::new(),
            kind: crate::app::RowKind::Channel,
            unread: 0,
            mention: 0,
            muted: false,
            presence: crate::app::Presence::Unknown,
            last_read: String::new(),
            latest: String::new(),
            member: true,
            archived: false,
        });
        app.open_channel = Some(0);
        app.push_message(oblak_store::Message {
            channel_id: "C1".into(),
            ts: "111.0".into(),
            thread_ts: Some("100.0".into()),
            user_id: Some("bob".into()),
            text: "a reply".into(),
            reply_count: 0,
            is_deleted: false,
            is_system: false,
            blocks: 0,
            cards: Vec::new(),
            edited_ts: None,
            reactions: Vec::new(),
            files: Vec::new(),
        });
        app.msg_cursor = 0;
        let t = KeyEvent::new(KeyCode::Char('t'), KeyModifiers::NONE);
        assert_eq!(
            handle(&mut app, t),
            Action::OpenThread("C1".into(), "100.0".into())
        );
        // And again closes it.
        assert_eq!(handle(&mut app, t), Action::None);
        assert!(!app.thread_open);
    }

    // The end of a page is not the end of the results: the last row asks for the next
    // page instead of stopping the scroll.
    // The answer is the thing the keys are about while it is up. Before this, a letter typed into
    // the composer and `d` acted on the message list behind the pane (review-log 577).
    // 10.8's searching state: the rows on screen belong to the old query, and the dim is the only
    // thing saying so, so enter opens nothing until the new answer lands (review-log 581).
    // 10.12: an archived channel has no pin row, and another user's message has no own-only row
    // (review-log 583).
    #[test]
    fn the_action_list_keeps_only_what_the_session_can_do() {
        assert!(
            !App::menu_keeps(false, false, true, true),
            "no pin when archived"
        );
        assert!(App::menu_keeps(false, false, true, false), "pin otherwise");
        assert!(
            !App::menu_keeps(true, false, false, false),
            "no edit on someone else's"
        );
        assert!(
            App::menu_keeps(true, true, false, false),
            "edit on your own"
        );
    }

    // The row over the store's window moves the window in hand, and the old page-size key is not
    // read for it (review-log 591).
    #[test]
    fn the_history_window_row_moves_the_store() {
        let mut app = crate::fixture::app();
        app.ui.set_i64("history per channel", 500);
        assert_eq!(
            app.history_window(),
            oblak_store::DEFAULT_CAP,
            "the old key is a page size, not the window"
        );
        let at = app
            .settings()
            .iter()
            .position(|s| s.label == "history per channel")
            .expect("the row is there");
        app.settings_open = true;
        app.settings_cursor = at;
        assert_eq!(handle(&mut app, key(KeyCode::Enter)), Action::None);
        assert_eq!(app.history_window(), 500, "the row steps to the next size");
        assert_eq!(
            app.store.channel_mut("C1").cap(),
            500,
            "and the windows in hand move with it"
        );
    }

    #[test]
    fn enter_waits_for_the_new_answer() {
        let mut app = App::new("x");
        app.composer_focus = false;
        app.search_open = true;
        app.search_kind = "messages".into();
        app.search_pending = true;
        app.search_hits = vec![crate::app::SearchHit {
            channel_id: "C1".into(),
            channel_name: "general".into(),
            user_id: None,
            ts: "1.0".into(),
            text: "the old answer".into(),
        }];
        assert_eq!(handle(&mut app, key(KeyCode::Enter)), Action::None);
        assert!(app.search_open, "and the answer stays up");
        app.search_pending = false;
        assert_eq!(
            handle(&mut app, key(KeyCode::Enter)),
            Action::OpenChannel("C1".into()),
            "once the answer lands the row opens again"
        );
    }

    #[test]
    fn the_answer_keeps_the_keys() {
        let mut app = App::new("x");
        app.composer_focus = false;
        app.search_open = true;
        app.search_kind = "messages".into();
        assert_eq!(handle(&mut app, key(KeyCode::Char('d'))), Action::None);
        assert!(app.search_open, "the answer stays up");
        assert!(!app.composer_focus, "no letter reached the draft");
        assert_eq!(handle(&mut app, key(KeyCode::Char('A'))), Action::None);
        assert!(
            app.search_open,
            "a command letter does not close the answer"
        );
        assert_eq!(handle(&mut app, key(KeyCode::Esc)), Action::None);
        assert!(!app.search_open, "esc closes it");
    }

    #[test]
    fn down_at_the_end_asks_for_the_next_page() {
        let mut app = App::new("x");
        app.composer_focus = false;
        app.search_open = true;
        app.search_total = 5;
        app.search_page = 1;
        app.search_hits = vec![crate::app::SearchHit {
            channel_id: "C1".into(),
            channel_name: "general".into(),
            user_id: None,
            ts: "1.0".into(),
            text: "one".into(),
        }];
        let down = KeyEvent::new(KeyCode::Down, KeyModifiers::NONE);
        assert_eq!(handle(&mut app, down), Action::SearchPage(2));
    }

    #[test]
    fn enter_on_a_result_opens_that_channel() {
        let mut app = App::new("x");
        app.composer_focus = false;
        app.search_open = true;
        app.search_hits = vec![
            crate::app::SearchHit {
                channel_id: "C1".into(),
                channel_name: "general".into(),
                user_id: None,
                ts: "1.0".into(),
                text: "one".into(),
            },
            crate::app::SearchHit {
                channel_id: "C2".into(),
                channel_name: "pxl".into(),
                user_id: None,
                ts: "2.0".into(),
                text: "two".into(),
            },
        ];
        let down = KeyEvent::new(KeyCode::Down, KeyModifiers::NONE);
        assert_eq!(handle(&mut app, down), Action::None);
        assert_eq!(app.search_cursor, 1);
        let enter = KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE);
        assert_eq!(handle(&mut app, enter), Action::OpenChannel("C2".into()));
        assert!(!app.search_open);
    }

    #[test]
    fn ctrl_f_takes_the_keys_and_returns_a_search() {
        let mut app = App::new("x");
        app.composer_focus = false;
        let open = KeyEvent::new(KeyCode::Char('f'), KeyModifiers::CONTROL);
        assert_eq!(handle(&mut app, open), Action::None);
        assert!(app.searching);
        for c in "deploy".chars() {
            handle(
                &mut app,
                KeyEvent::new(KeyCode::Char(c), KeyModifiers::NONE),
            );
        }
        assert_eq!(app.draft, "");
        let enter = KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE);
        assert_eq!(handle(&mut app, enter), Action::Search("deploy".into()));
    }

    #[test]
    fn ctrl_b_moves_focus_to_the_sidebar() {
        let mut app = fixture::app();
        app.focus = Focus::Main;
        app.composer_focus = false;
        handle(
            &mut app,
            KeyEvent::new(KeyCode::Char('b'), KeyModifiers::CONTROL),
        );
        assert_eq!(app.focus, Focus::Sidebar);
    }

    #[test]
    fn ctrl_q_quits() {
        let mut app = fixture::app();
        handle(
            &mut app,
            KeyEvent::new(KeyCode::Char('q'), KeyModifiers::CONTROL),
        );
        assert!(app.quit);
    }

    // The picker asks for the workspace's own emoji the first time it opens and not again, because
    // Slack's list does not change under a running client (ui-spec 10.6).
    #[test]
    fn opening_the_picker_asks_for_the_workspace_emoji_once() {
        let mut app = crate::fixture::app();
        app.focus = Focus::Main;
        app.composer_focus = true;
        handle(&mut app, key(KeyCode::Char(':')));
        assert!(app.emoji_picking, "the picker is open");
        assert!(app.emoji_wanted, "the first open asks");
        app.emoji_asked = true;
        app.emoji_wanted = false;
        app.emoji_picking = false;
        handle(&mut app, key(KeyCode::Char(':')));
        assert!(!app.emoji_wanted, "and the second open does not ask again");
    }

    // 8.1: esc always means back one level, and from the composer that level is the message list.
    // That is what makes the sidebar reachable at all - and the next letter being text is 265's
    // rule, not a lost shortcut (review-log 359).
    #[test]
    fn esc_in_the_composer_hands_the_keyboard_to_the_list() {
        let mut app = crate::fixture::app();
        app.focus = Focus::Main;
        app.composer_focus = true;
        handle(&mut app, key(KeyCode::Esc));
        assert!(!app.composer_focus, "the composer lets go");
        let action = handle(&mut app, key(KeyCode::Char('x')));
        assert!(
            matches!(action, Action::Typing),
            "a letter with the list focused is text, not a shortcut"
        );
        assert!(app.draft.ends_with('x'));
    }

    // Signing out is a press-twice confirm, because it throws a stored session away and nothing in
    // the client can undo it (10.15, and 7.3's shape).
    #[test]
    fn signing_out_takes_two_presses() {
        let mut app = crate::fixture::app();
        // The fixture builds its rows by hand, so it has no session event to set the team id from;
        // a sign-out needs one, because that is what the command takes.
        app.team_id = "T1".to_string();
        app.settings_open = true;
        let at = app
            .settings()
            .iter()
            .position(|s| matches!(s.kind, SettingKind::SignOut))
            .expect("the row is in the list");
        app.settings_cursor = at;
        let first = handle(&mut app, key(KeyCode::Enter));
        assert!(
            matches!(first, Action::None),
            "the first press only asks, got {:?}",
            first
        );
        assert!(
            app.sign_out_armed,
            "armed after the first press; status {:?}",
            app.status
        );
        assert!(
            app.status.contains("sign out of"),
            "and says so: {}",
            app.status
        );
        let second = handle(&mut app, key(KeyCode::Enter));
        match second {
            Action::Logout(team) => assert_eq!(team, "T1"),
            other => panic!("expected a logout, got {:?}", other),
        }
        assert!(!app.sign_out_armed, "the confirm is used up");
        // A move away from the row is the same as saying no.
        app.settings_cursor = at;
        handle(&mut app, key(KeyCode::Enter));
        assert!(app.sign_out_armed);
        handle(&mut app, key(KeyCode::Char('k')));
        assert!(!app.sign_out_armed, "moving off the row disarms it");
    }
    // Changing a preference row sends the preference back with the value flipped, and the row says
    // so at once, because the answer carries nothing to draw (review-log 374).
    #[test]
    fn a_preference_row_flips_and_sends_the_preference() {
        let mut app = crate::fixture::app();
        app.prefs = vec![("notifications.mentions".to_string(), false)];
        let at = app
            .settings()
            .iter()
            .position(|s| matches!(s.kind, SettingKind::Pref))
            .expect("the preference row is in the list");
        app.settings_cursor = at;
        assert_eq!(
            settings_change(&mut app),
            Action::SetPref {
                name: "notifications.mentions".to_string(),
                on: true,
            }
        );
        assert!(app.prefs[0].1, "and the row says on");
    }
    // 10.7 says `Enter` on a card opens it, and `o` opens the first attachment. Enter reaches the
    // card only when the message is read in full: a message nobody opened still opens its thread,
    // which is the key's other job (review-log 377).
    #[test]
    fn enter_on_a_card_saves_it_and_enter_on_a_row_opens_the_thread() {
        let mut app = crate::fixture::app();
        let mut m = oblak_store::Message::text("C2", "1766700020.000100", "alice", "look");
        m.files.push(oblak_store::FileRef {
            id: "F9".into(),
            name: "runbook.pdf".into(),
            size: 412000,
            mimetype: "application/pdf".into(),
            ..Default::default()
        });
        app.set_messages(vec![m]);
        app.msg_cursor = 0;
        // Collapsed: the key belongs to the thread.
        assert!(
            !matches!(
                handle(&mut app, key(KeyCode::Enter)),
                Action::SaveFile(_, _)
            ),
            "a collapsed row does not save"
        );
        // Read in full: the card is on screen, so the key saves the first file.
        app.expanded = Some("1766700020.000100".to_string());
        assert_eq!(
            handle(&mut app, key(KeyCode::Enter)),
            Action::SaveFile("F9".into(), "runbook.pdf".into())
        );
    }

    // Esc while an upload is moving stops it, and esc with nothing going out is the key it was
    // before: back to the composer (review-log 377).
    #[test]
    fn esc_stops_an_upload_and_is_otherwise_itself() {
        let mut app = crate::fixture::app();
        app.upload_name = Some("big.iso".to_string());
        app.upload_percent = 40;
        app.upload_id = "F7".to_string();
        assert_eq!(
            handle(&mut app, key(KeyCode::Esc)),
            Action::CancelUpload("F7".to_string())
        );
        assert!(app.upload_id.is_empty(), "the id is spent on the cancel");
        assert_eq!(app.status, "stopping the upload");
        // Nothing moving: esc goes back to the composer and says nothing.
        app.status.clear();
        assert_eq!(handle(&mut app, key(KeyCode::Esc)), Action::None);
        assert!(app.status.is_empty(), "no cancel was announced");
    }
}
