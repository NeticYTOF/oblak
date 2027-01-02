//! The sidebar: the workspace's name, then sections and what is in them.

use super::pill;
use crate::app::{App, Focus, Hit, Presence, Row, RowKind, Stop, Tab};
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
        RowKind::Dm if !app.show_presence() => ("@", Token::Faint),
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
    let stops = app.stops();
    if stops.is_empty() {
        let said = if app.rows.is_empty() { "waiting for channels" } else { "nothing here" };
        paint::write(buf, list.x + 2, list.y + 1, list.right(), &[Span::styled(said, theme.style(Token::Faint))]);
        return;
    }

    // a section has a line of air over it, which is nowhere the cursor can be
    let mut lines: Vec<Option<(Stop, Option<usize>)>> = Vec::with_capacity(stops.len() + app.sections.len());
    for (at, stop) in stops.into_iter().enumerate() {
        if at > 0 && matches!(stop.0, Stop::Section(_)) {
            lines.push(None);
        }
        lines.push(Some(stop));
    }
    let rows = list.height as usize;
    let mut from = app.side_scroll.get().min(lines.len().saturating_sub(rows));
    if app.side_seen.replace(Some(app.cursor)) != Some(app.cursor) {
        let at = lines.iter().position(|line| line.is_some_and(|(_, at)| at == Some(app.cursor))).unwrap_or(0);
        from = paint::window(Some(from), at, lines.len(), rows);
    }
    app.side_scroll.set(from);

    for (y, at) in (list.y..list.bottom()).zip(&lines[from..]) {
        let Some((stop, at)) = *at else { continue };
        let line = Rect { y, height: 1, ..list };
        let here = app.focus == Focus::Sidebar && at == Some(app.cursor);
        app.mark(line, Hit::Stop(stop));
        match stop {
            Stop::Section(section) => heading(buf, app, line, section),
            Stop::Row(row) => place(buf, app, line, row, here),
        }
    }
    paint::thumb(buf, theme, list, from, lines.len(), 0.0);
}

fn heading(buf: &mut Buffer, app: &App, line: Rect, at: usize) {
    let theme = &app.theme;
    let section = &app.sections[at];
    let shut = section.collapsed || app.is_section_collapsed(&section.name);
    let fold = if shut { "\u{25b8}" } else { "\u{25be}" };
    let said = fit(&section.name, line.width as usize - 8);
    paint::write(buf, line.x + 2, line.y, line.right(), &[Span::styled(format!("{fold} {said}"), theme.bold(Token::Muted))]);
    if shut {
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
    let muted = row.muted || app.is_muted(&row.id);
    // a mute hides what is unread and never a mention: that would be the wrong trade
    let news = row.mention > 0 || !muted && row.unread > 0;
    let slab = Rect { x: line.x + 1, width: line.width - 2, ..line };

    let mut name = theme.style(match () {
        () if news => Token::TextStrong,
        () if muted => Token::Faint,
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
    let badge = (row.mention > 0).then(|| pill(app, row.mention));
    let half = !open && app.has_draft(&row.id);
    let room = slab.width as usize - 4 - if half { 2 } else { 0 } - badge.as_ref().map_or(0, |badge| width(&badge.content) + 1);
    let mut said = vec![Span::styled(format!("{glyph} "), mark), Span::styled(fit(&row.name, room), name)];
    // what somebody is doing, beside who they are
    let status = app.people.get(&row.user).and_then(|person| app.glyph(person.emoji.as_deref()?));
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
