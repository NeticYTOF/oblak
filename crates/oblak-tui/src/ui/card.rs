//! The cards that open over the room: the themes, the switcher, the keys.

use super::{pill, side};
use crate::app::{App, Hit, Overlay, OverlayKind, Place};
use crate::keymap::HELP;
use crate::paint;
use crate::text::{fit, pad, width};
use crate::theme::Token;
use ratatui::buffer::Buffer;
use ratatui::layout::{Position, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::Span;

pub fn draw(buf: &mut Buffer, app: &App, open: &Overlay, area: Rect) -> Option<Position> {
    match open.kind {
        OverlayKind::Themes => themes(buf, app, open, area),
        OverlayKind::Switcher => switcher(buf, app, open, area),
        OverlayKind::Help => {
            help(buf, app, area);
            None
        }
        OverlayKind::List => items(buf, app, open, area),
        OverlayKind::Prompt => prompt(buf, app, open, area),
    }
}

fn middle(area: Rect, wide: u16, tall: u16) -> Rect {
    let (wide, tall) = (wide.min(area.width - 2), tall.min(area.height - 2));
    Rect { x: area.x + (area.width - wide) / 2, y: area.y + (area.height - tall) / 3, width: wide, height: tall }
}

/// The card, with the line that is typed in at its head and its keys at its foot.
/// Gives back where the rows go and where the caret is.
fn list(buf: &mut Buffer, app: &App, open: &Overlay, card: Rect, hint: &str, keys: &str) -> (Rect, Position) {
    let theme = &app.theme;
    paint::frame(buf, theme, card, theme.color(Token::BorderFocus));
    app.mark(card, Hit::Nothing);
    let (x, end) = (card.x + 2, card.right() - 2);
    let caret = field(buf, app, open, x, card.y + 1, end, hint);
    paint::rule(buf, theme, card.x + 1, card.y + 2, card.right() - 1);
    paint::write(buf, x, card.bottom() - 2, end, &paint::keys(theme, keys));
    let rows = Rect { x: card.x + 1, y: card.y + 3, width: card.width - 2, height: card.height.saturating_sub(5) };
    (rows, caret)
}

/// The line that is typed in, as much of it as there is room for round the caret.
fn field(buf: &mut Buffer, app: &App, open: &Overlay, x: u16, y: u16, end: u16, hint: &str) -> Position {
    let theme = &app.theme;
    if open.query.is_empty() {
        let hint = fit(hint, end.saturating_sub(x) as usize);
        paint::write(buf, x, y, end, &[Span::styled(hint, theme.style(Token::Faint))]);
        return Position { x, y };
    }
    let room = end.saturating_sub(x) as usize;
    let text = open.query.text();
    let mut from = 0;
    while width(&text[from..open.query.caret()]) >= room.max(1) {
        from += text[from..].chars().next().map_or(1, char::len_utf8);
    }
    paint::write(buf, x, y, end, &[Span::styled(text[from..].to_owned(), theme.style(Token::TextStrong))]);
    Position { x: x + width(&text[from..open.query.caret()]) as u16, y }
}

/// A list of anything: a sign, a name, a note at the right, and under them what
/// there is to say about it when any line in the list has that.
fn items(buf: &mut Buffer, app: &App, open: &Overlay, area: Rect) -> Option<Position> {
    let theme = &app.theme;
    let items = app.shown_items();
    let deep = 1 + u16::from(open.card.items.iter().any(|item| !item.about.is_empty()));
    let most = (area.height * 2 / 3).max(8);
    let asks = !matches!(open.card.source, crate::cards::Source::Held);
    let rows = if asks { 24 } else { (open.card.items.len().max(1) as u16 * deep).max(2) };
    let card = middle(area, 76, (rows + 5).min(most));
    let drops = items.get(open.selected).is_some_and(|item| item.drop != crate::cards::Do::Nothing);
    let keys = if drops { "\u{2191}\u{2193} move  \u{23ce} choose  del remove  esc close" } else { "\u{2191}\u{2193} move  \u{23ce} choose  esc close" };
    let (space, caret) = list(buf, app, open, card, &open.card.hint, keys);
    title(buf, app, card, &open.card.title);
    if items.is_empty() {
        let said = if open.card.waiting { "one moment\u{2026}" } else { open.card.none.as_str() };
        paint::write(buf, space.x + 1, space.y, space.right(), &[Span::styled(fit(said, space.width as usize - 2), theme.style(Token::Muted))]);
        return Some(caret);
    }
    let shown = (space.height / deep).max(1) as usize;
    let from = paint::window(None, open.selected, items.len(), shown);
    for (at, item) in items.iter().enumerate().skip(from).take(shown) {
        let line = Rect { y: space.y + (at - from) as u16 * deep, height: deep.min(space.height), ..space };
        let mut style = theme.style(Token::Text);
        if at == open.selected {
            paint::fill(buf, line, theme.lit());
            style = theme.bold(Token::TextStrong).bg(theme.lit());
            for y in line.top()..line.bottom() {
                buf[(line.x, y)].set_symbol("\u{258c}").set_fg(theme.color(Token::Accent));
            }
        }
        app.mark(line, Hit::Item(at));
        let quiet = Style { fg: Some(theme.color(Token::Muted)), ..style }.remove_modifier(Modifier::BOLD);
        let (x, end) = (line.x + 2, line.right() - 1);
        let tint = item.tint.map_or(quiet, |token| Style { fg: Some(theme.color(token)), ..style });
        paint::write(buf, x, line.y, end, &[Span::styled(item.glyph.clone(), tint)]);
        let x = x + 3;
        let room = end.saturating_sub(x) as usize;
        let note = fit(&item.note, room / 2);
        let gap = if note.is_empty() { 0 } else { width(&note) + 2 };
        paint::write(buf, x, line.y, end, &[Span::styled(fit(&item.name, room.saturating_sub(gap)), style)]);
        paint::write(buf, end - width(&note) as u16, line.y, end, &[Span::styled(note, quiet)]);
        if line.height > 1 {
            paint::write(buf, x, line.y + 1, end, &[Span::styled(fit(&item.about, room), quiet)]);
        }
    }
    let track = Rect { height: shown as u16, ..space };
    if deep == 1 {
        paint::thumb(buf, theme, track, from, items.len(), 0.0);
    }
    Some(caret)
}

/// What a card is for, in the line round it.
fn title(buf: &mut Buffer, app: &App, card: Rect, said: &str) {
    if !said.is_empty() {
        let said = format!(" {} ", fit(said, card.width as usize - 8));
        paint::write(buf, card.x + 2, card.y, card.right() - 2, &[Span::styled(said, app.theme.bold(Token::Accent))]);
    }
}

fn prompt(buf: &mut Buffer, app: &App, open: &Overlay, area: Rect) -> Option<Position> {
    let theme = &app.theme;
    let card = middle(area, 64, 5);
    paint::frame(buf, theme, card, theme.color(Token::BorderFocus));
    app.mark(card, Hit::Nothing);
    title(buf, app, card, &open.card.title);
    let (x, end) = (card.x + 2, card.right() - 2);
    let caret = field(buf, app, open, x, card.y + 1, end, &open.card.hint);
    if open.card.none.is_empty() {
        paint::write(buf, x, card.bottom() - 2, end, &paint::keys(theme, "\u{23ce} do it  esc leave it"));
    } else {
        let why = fit(&open.card.none, (end - x) as usize);
        paint::write(buf, x, card.bottom() - 2, end, &[Span::styled(why, theme.style(Token::Danger))]);
    }
    Some(caret)
}

/// Draw the rows that fit, with the one the keys are on in sight.
fn rows(buf: &mut Buffer, app: &App, area: Rect, selected: usize, total: usize, none: &str, mut row: impl FnMut(&mut Buffer, Rect, usize, Style)) {
    let theme = &app.theme;
    if total == 0 {
        paint::write(buf, area.x + 1, area.y, area.right(), &[Span::styled(none.to_owned(), theme.style(Token::Faint))]);
        return;
    }
    let from = paint::window(None, selected, total, area.height as usize);
    for (y, at) in (area.y..area.bottom()).zip(from..total) {
        let line = Rect { y, height: 1, ..area };
        let mut style = theme.style(Token::Text);
        if at == selected {
            paint::fill(buf, line, theme.lit());
            style = theme.bold(Token::TextStrong).bg(theme.lit());
            buf[(line.x, y)].set_symbol("\u{258c}").set_fg(theme.color(Token::Accent));
        }
        row(buf, line, at, style);
        app.mark(line, Hit::Item(at));
    }
}

/// The themes stand to one side, because what they are for is behind them.
fn themes(buf: &mut Buffer, app: &App, open: &Overlay, area: Rect) -> Option<Position> {
    let theme = &app.theme;
    let looks = app.themes();
    let wide = 42.min(area.width - 2);
    // a line for what the one that is on is about, over the keys
    let tall = (crate::Look::ALL.len() as u16 + 8).min(area.height - 2);
    let card = Rect { x: area.right() - wide - 1, y: area.y + 1, width: wide, height: tall };
    let (mut space, caret) = list(buf, app, open, card, "find a theme", "\u{2191}\u{2193} try on  \u{23ce} keep  esc put back");
    space.height = space.height.saturating_sub(3);
    rows(buf, app, space, open.selected, looks.len(), "no theme by that name", |buf, line, at, style| {
        let recipe = looks[at].recipe();
        let mark = Style { fg: Some(crate::looks::hex(recipe.pigments[0])), ..style };
        let to = paint::write(
            buf,
            line.x + 2,
            line.y,
            line.right(),
            &[Span::styled(format!("{} ", recipe.mark), mark), Span::styled(pad(recipe.name, 12), style)],
        );
        // its own paper, with its ink, its accent and its pigments on it
        let paper = crate::looks::hex(recipe.paper);
        let mut chip = vec![Span::styled(" Aa ", Style::default().fg(crate::looks::hex(recipe.inks[0])).bg(paper))];
        chip.extend([recipe.accent].iter().chain(&recipe.pigments).map(|pigment| {
            Span::styled("\u{25a0} ", Style::default().fg(crate::looks::hex(*pigment)).bg(paper))
        }));
        paint::write(buf, to + 1, line.y, line.right(), &chip);
    });
    let about = theme.look().recipe().about;
    let lines = crate::markup::wrap(&[(about.to_owned(), theme.style(Token::Muted))], card.width as usize - 4, true);
    for (y, line) in (space.bottom()..).zip(lines.iter().take(2)) {
        paint::write(buf, card.x + 2, y, card.right() - 1, line);
    }
    Some(caret)
}

fn switcher(buf: &mut Buffer, app: &App, open: &Overlay, area: Rect) -> Option<Position> {
    let theme = &app.theme;
    let places = app.places();
    let card = middle(area, 62, 14 + 5);
    let (space, caret) = list(buf, app, open, card, "a channel or a person", "\u{2191}\u{2193} move  \u{23ce} go  esc close");
    rows(buf, app, space, open.selected, places.len(), "nobody and nowhere by that name", |buf, line, at, style| {
        let end = line.right() - 1;
        let row = match &places[at] {
            Place::Row(row) => &app.rows[*row],
            Place::Person(id) => {
                let person = app.people.get(id).cloned().unwrap_or_default();
                let (glyph, token) = crate::cards::presence_sign(person.presence);
                let sign = Style { fg: Some(theme.color(token)), ..style };
                let quiet = Style { fg: Some(theme.color(Token::Muted)), ..style }.remove_modifier(Modifier::BOLD);
                let mut said = vec![Span::styled(format!("{glyph} "), sign), Span::styled(person.shown.clone(), style)];
                if person.real != person.shown {
                    said.push(Span::styled(format!("  {}", person.real), quiet));
                }
                paint::write(buf, line.x + 2, line.y, end, &said);
                return;
            }
        };
        let (glyph, token) = side::sign(app, row);
        let sign = Style { fg: Some(theme.color(token)), ..style };
        let to = paint::write(
            buf,
            line.x + 2,
            line.y,
            end,
            &[Span::styled(format!("{glyph} "), sign), Span::styled(row.name.clone(), style)],
        );
        if row.mention > 0 {
            let pill = pill(app, row.mention);
            paint::write(buf, end - width(&pill.content) as u16, line.y, end, &[pill]);
        } else if row.unread > 0 && !row.muted {
            let said = "new";
            let faint = Style { fg: Some(theme.color(Token::Muted)), ..style };
            paint::write(buf, end - said.len() as u16, line.y, end, &[Span::styled(said, faint)]);
        }
        if !row.topic.is_empty() && end > to + 16 {
            let room = (end - to - 12) as usize;
            let faint = Style { fg: Some(theme.color(Token::Faint)), ..style }.remove_modifier(Modifier::BOLD);
            paint::write(buf, to + 2, line.y, end, &[Span::styled(fit(&crate::markup::plain(app, &row.topic), room), faint)]);
        }
    });
    Some(caret)
}

/// The keys, in as many columns as it takes and there is room for.
fn help(buf: &mut Buffer, app: &App, area: Rect) {
    const COLUMN: u16 = 50;
    let theme = &app.theme;
    let mut left: Vec<&(&str, &[(&str, &str)])> = HELP.iter().collect();
    let all: usize = HELP.iter().map(|(_, keys)| keys.len() + 2).sum();
    let columns = if all as u16 + 2 > area.height - 2 && area.width >= COLUMN * 2 + 4 { 2 } else { 1 };
    // the sections stay whole, so the split is where the two sides are nearest
    let tall = |sections: &[&(&str, &[(&str, &str)])]| sections.iter().map(|(_, keys)| keys.len() + 2).sum::<usize>();
    let split = if columns == 1 { left.len() } else { (1..left.len()).min_by_key(|at| tall(&left[..*at]).max(tall(&left[*at..]))).unwrap_or(1) };
    let right = left.split_off(split);
    let rows = tall(&left).max(tall(&right)) as u16;
    let card = middle(area, COLUMN * columns + 2, rows + 1);
    paint::frame(buf, theme, card, theme.color(Token::BorderFocus));
    app.mark(card, Hit::Nothing);
    let last = card.bottom() - 1;
    for (column, sections) in [left, right].iter().enumerate() {
        let x = card.x + 3 + column as u16 * COLUMN;
        let end = (x + COLUMN - 3).min(card.right() - 2);
        let mut y = card.y + 1;
        for (title, keys) in sections {
            let mut line = |spans: &[Span]| {
                if y < last {
                    paint::write(buf, x, y, end, spans);
                }
                y += 1;
            };
            line(&[Span::styled(*title, theme.bold(Token::Accent))]);
            for (key, does) in *keys {
                let key = Span::styled(pad(key, 16), theme.style(Token::TextStrong));
                line(&[key, Span::styled(*does, theme.style(Token::Muted))]);
            }
            line(&[]);
        }
    }
}
