//! The sidebar: the workspace's name, then sections and what is in them.

use super::pill;
use crate::app::{App, Focus, Hit, Presence, Row, RowKind, Stop, Tab, View};
use crate::paint;
use crate::text::{fit, width};
use crate::theme::Token;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::Span;

/// What says which kind of place a name is, and the colour it says it in.
pub fn sign(app: &App, row: &Row) -> (&'static str, Token) {
    let icons = &app.theme.icons;
    match row.kind {
        RowKind::Channel => (icons.text_channel, Token::Faint),
        RowKind::Private => (icons.locked, Token::Faint),
        RowKind::GroupDm => ("\u{229e}", Token::Faint),
        RowKind::Dm => match row.presence {
            Presence::Active => (icons.online, Token::Ok),
            Presence::Dnd => (icons.dnd, Token::Danger),
            Presence::Away | Presence::Unknown => (icons.offline, Token::Faint),
        },
    }
}

pub fn draw(buf: &mut Buffer, app: &App, area: Rect) {
    let theme = &app.theme;
    let title = match app.tab {
        Tab::Home => app.team.as_str(),
        tab => tab.name(),
    };
    let said = fit(title, area.width as usize - 3);
    paint::write(buf, area.x + 2, area.y, area.right(), &[Span::styled(said, theme.bold(Token::TextStrong))]);
    paint::rule(buf, theme, area.x, area.y + 1, area.right());

    let list = Rect { y: area.y + 2, height: area.height.saturating_sub(2), ..area };
    if app.order.is_empty() {
        let said = if app.rows.is_empty() { "waiting for channels" } else { "nothing here" };
        paint::write(buf, list.x + 2, list.y + 1, list.right(), &[Span::styled(said, theme.style(Token::Faint))]);
        return;
    }

    // a section has a line of air over it, which is nowhere the cursor can be
    let mut lines: Vec<Option<usize>> = Vec::with_capacity(app.order.len() + app.sections.len());
    for (at, stop) in app.order.iter().enumerate() {
        if at > 0 && matches!(stop, Stop::Section(_)) {
            lines.push(None);
        }
        lines.push(Some(at));
    }
    let rows = list.height as usize;
    let mut from = app.side_scroll.get().min(lines.len().saturating_sub(rows));
    if app.side_seen.replace(Some(app.cursor)) != Some(app.cursor) {
        let at = lines.iter().position(|line| *line == Some(app.cursor)).unwrap_or(0);
        from = paint::window(Some(from), at, lines.len(), rows);
    }
    app.side_scroll.set(from);

    for (y, at) in (list.y..list.bottom()).zip(&lines[from..]) {
        let Some(at) = *at else { continue };
        let line = Rect { y, height: 1, ..list };
        let here = app.focus == Focus::Sidebar && at == app.cursor;
        app.mark(line, Hit::Stop(app.order[at]));
        match app.order[at] {
            Stop::Section(section) => heading(buf, app, line, section, here),
            Stop::Row(row) => place(buf, app, line, row, here),
            Stop::View(what) => view(buf, app, line, what, here),
        }
    }
    paint::thumb(buf, theme, list, from, lines.len(), 0.0);
}

/// One of the lists over the sections.
fn view(buf: &mut Buffer, app: &App, line: Rect, view: View, here: bool) {
    let theme = &app.theme;
    let news = view == View::Threads && app.threads_unread;
    let icon = match view {
        View::Threads => app.theme.icons.thread,
        View::Later => "\u{25c7}",
        View::Scheduled => "\u{25d4}",
        View::Activity => "@",
    };
    let slab = Rect { x: line.x + 1, width: line.width - 2, ..line };
    let mut style = if news { theme.bold(Token::TextStrong) } else { theme.style(Token::Muted) };
    if here {
        paint::fill(buf, slab, theme.lit());
        style = style.fg(theme.color(Token::TextStrong)).bg(theme.lit());
    }
    let said = fit(view.name(), slab.width as usize - 4);
    paint::write(buf, slab.x + 1, line.y, slab.right(), &[Span::styled(format!("{icon} {said}"), style)]);
    if here {
        edge(buf, app, line, Token::Accent);
    }
}

fn heading(buf: &mut Buffer, app: &App, line: Rect, at: usize, here: bool) {
    let theme = &app.theme;
    let section = &app.sections[at];
    let token = if here { Token::Accent } else { Token::Muted };
    let fold = if section.collapsed { "\u{25b8}" } else { "\u{25be}" };
    let said = fit(&section.name, line.width as usize - 8);
    paint::write(buf, line.x + 2, line.y, line.right(), &[Span::styled(format!("{fold} {said}"), theme.bold(token))]);
    if here {
        edge(buf, app, line, Token::Accent);
    }
    if section.collapsed {
        // what is folded away still says that somebody wants something in there
        let mentions: u32 = section.rows.iter().filter_map(|i| app.rows.get(*i)).map(|row| row.mention).sum();
        if mentions > 0 {
            right(buf, line, pill(app, mentions));
        }
    }
}

fn place(buf: &mut Buffer, app: &App, line: Rect, at: usize, here: bool) {
    let theme = &app.theme;
    let Some(row) = app.rows.get(at) else { return };
    let open = app.open_channel == Some(at);
    let news = !row.muted && (row.unread > 0 || row.mention > 0);
    let slab = Rect { x: line.x + 1, width: line.width - 2, ..line };

    let mut name = theme.style(match () {
        () if row.muted => Token::Faint,
        () if news => Token::TextStrong,
        () => Token::Muted,
    });
    let (glyph, token) = sign(app, row);
    let mut mark = theme.style(token);
    if open {
        paint::fill(buf, slab, theme.color(Token::Accent));
        let on = theme.on(Token::Bg, Token::Accent);
        (name, mark) = (on, on);
    } else if here {
        paint::fill(buf, slab, theme.lit());
        let on = Style::default().bg(theme.lit());
        name = on.fg(theme.color(Token::TextStrong));
        mark = on.fg(theme.color(Token::TextStrong));
    }
    if news || open {
        name = name.add_modifier(Modifier::BOLD);
    }
    let badge = (row.mention > 0 && !row.muted).then(|| pill(app, row.mention));
    let half = !open && app.has_draft(&row.id);
    let room = slab.width as usize - 4 - if half { 2 } else { 0 } - badge.as_ref().map_or(0, |badge| width(&badge.content) + 1);
    let mut said = vec![Span::styled(format!("{glyph} "), mark), Span::styled(fit(&row.name, room), name)];
    // what somebody is doing, beside who they are
    let status = row.user_id.as_ref().and_then(|id| app.people.get(id)).and_then(|person| app.glyph(&person.emoji));
    if let Some(status) = status
        && width(&row.name) + 3 <= room
    {
        said.push(Span::styled(format!(" {status}"), name));
    }
    if half {
        said.push(Span::styled(" \u{270e}", name));
    }
    paint::write(buf, slab.x + 1, line.y, slab.right(), &said);
    if let Some(mut badge) = badge {
        if open {
            // on the accent it is turned inside out, or on a red theme it would be gone
            badge.style = theme.bold(Token::Accent).bg(theme.paper());
        }
        right(buf, line, badge);
    }
    if here {
        edge(buf, app, line, Token::Accent);
    }
}

fn right(buf: &mut Buffer, line: Rect, span: Span<'static>) {
    let x = line.right() - 1 - width(&span.content) as u16;
    paint::write(buf, x, line.y, line.right(), &[span]);
}

/// Where the keys are, which a colour on its own does not say to everybody.
fn edge(buf: &mut Buffer, app: &App, line: Rect, token: Token) {
    buf[(line.x, line.y)].set_symbol("\u{258c}").set_fg(app.theme.color(token));
}
