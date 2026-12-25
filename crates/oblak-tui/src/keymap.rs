//! Keys. One function, no global state, so a test can drive it. See ui-spec 8.

use crate::app::{App, Focus};
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    None,
    Quit,
    Send(String),
    OpenChannel(String),
    MarkRead(String),
    Search(String),
}

pub fn handle(app: &mut App, key: KeyEvent) -> Action {
    let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
    let shift = key.modifiers.contains(KeyModifiers::SHIFT);

    // Global keys first.
    match (key.code, ctrl) {
        (KeyCode::Char('q'), true) => {
            app.quit = true;
            return Action::Quit;
        }
        (KeyCode::Char('b'), true) => {
            app.focus = match app.focus {
                Focus::Sidebar => Focus::Main,
                Focus::Main => Focus::Sidebar,
            };
            return Action::None;
        }
        _ => {}
    }

    // The search line takes every key while it is open, the way a prompt does.
    if app.searching {
        return search_keys(app, key);
    }
    match app.focus {
        Focus::Sidebar => sidebar_keys(app, key),
        Focus::Main => main_keys(app, key, shift),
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
                Action::Search(q)
            }
        }
        KeyCode::Backspace => {
            app.search_query.pop();
            Action::None
        }
        KeyCode::Char(c) => {
            app.search_query.push(c);
            Action::None
        }
        _ => Action::None,
    }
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
        KeyCode::Esc | KeyCode::Tab => {
            app.focus = Focus::Main;
            Action::None
        }
        _ => Action::None,
    }
}

fn main_keys(app: &mut App, key: KeyEvent, shift: bool) -> Action {
    match key.code {
        KeyCode::Esc => {
            app.focus = Focus::Sidebar;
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
        KeyCode::Char('t') => {
            app.thread_open = !app.thread_open;
            Action::None
        }
        KeyCode::Char('f') if key.modifiers.contains(KeyModifiers::CONTROL) => {
            app.searching = true;
            app.search_open = false;
            app.search_query.clear();
            Action::None
        }
        // Esc closes an open result pane before it moves the focus.
        KeyCode::Esc if app.search_open => {
            app.search_open = false;
            Action::None
        }
        KeyCode::Enter => {
            if app.draft.is_empty() {
                app.thread_open = !app.thread_open;
                Action::None
            } else {
                let text = std::mem::take(&mut app.draft);
                Action::Send(text)
            }
        }
        KeyCode::Char(c) => {
            // Shift+Enter is reported as Enter with SHIFT by most terminals; the
            // fallback newline key is Ctrl+J.
            let _ = shift;
            app.draft.push(c);
            Action::None
        }
        KeyCode::Backspace => {
            app.draft.pop();
            Action::None
        }
        _ => Action::None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture;

    fn key(code: KeyCode) -> KeyEvent {
        KeyEvent::new(code, KeyModifiers::NONE)
    }

    #[test]
    fn typing_goes_into_the_draft() {
        let mut app = fixture::app();
        app.focus = Focus::Main;
        handle(&mut app, key(KeyCode::Char('h')));
        handle(&mut app, key(KeyCode::Char('i')));
        assert_eq!(app.draft, "hi");
    }

    #[test]
    fn enter_sends_and_clears_the_draft() {
        let mut app = fixture::app();
        app.focus = Focus::Main;
        app.draft = "hello".into();
        let action = handle(&mut app, key(KeyCode::Enter));
        assert_eq!(action, Action::Send("hello".into()));
        assert!(app.draft.is_empty());
    }

    // Ctrl+F opens the search line, and the line takes the keys until it is answered:
    // a query typed into the composer would otherwise be sent as a message.
    #[test]
    fn ctrl_f_takes_the_keys_and_returns_a_search() {
        let mut app = App::new("x");
        let open = KeyEvent::new(KeyCode::Char('f'), KeyModifiers::CONTROL);
        assert_eq!(handle(&mut app, open), Action::None);
        assert!(app.searching);
        for c in "deploy".chars() {
            handle(&mut app, KeyEvent::new(KeyCode::Char(c), KeyModifiers::NONE));
        }
        assert_eq!(app.draft, "");
        let enter = KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE);
        assert_eq!(handle(&mut app, enter), Action::Search("deploy".into()));
    }

    #[test]
    fn ctrl_b_moves_focus_to_the_sidebar() {
        let mut app = fixture::app();
        app.focus = Focus::Main;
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
}
