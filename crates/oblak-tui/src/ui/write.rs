//! The box that is written in, the names it offers, and the line under it that
//! says who else is writing.

use crate::app::{App, Hit};
use crate::draft::Draft;
use crate::paint;
use crate::text::{fit, width};
use crate::theme::Token;
use ratatui::buffer::Buffer;
use ratatui::layout::{Position, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::Span;

/// The most lines of a draft that show at once.
const MOST: usize = 8;

fn columns(area: Rect) -> usize {
    area.width.saturating_sub(6) as usize
}

/// How tall the box and the line under it are for this draft.
pub fn height(draft: &Draft, area: Rect) -> u16 {
    let room = (area.height as usize / 3).clamp(1, MOST);
    let lines = draft.lines(columns(area)).0.len().clamp(1, room) as u16;
    // the marks go when there is not the room for them
    lines + if area.height >= 16 { 4 } else { 3 }
}

/// What the box is for just now.
pub struct Box<'a> {
    pub hint: &'a str,
    /// The keys are in it.
    pub writing: bool,
    /// A message is being changed in it.
    pub editing: bool,
    pub typing: &'a str,
    /// The bytes of the draft that are selected.
    pub selected: Option<(usize, usize)>,
}

pub fn draw(buf: &mut Buffer, app: &App, area: Rect, draft: &Draft, what: &Box) -> Option<Position> {
    let theme = &app.theme;
    if area.height < 4 {
        return None;
    }
    let card = Rect { x: area.x + 1, width: area.width - 2, height: area.height - 1, ..area };
    let edge = if what.writing { Token::Accent } else { Token::BorderFocus };
    paint::frame(buf, theme, card, theme.color(edge));
    app.mark(card, Hit::Composer);

    let tools = card.height >= 4;
    let rows = (card.height - 2 - u16::from(tools)) as usize;
    let (lines, on) = draft.lines(columns(area));
    // the line the caret is on is in sight, and as much as there is room for over it
    let from = (on + 1).saturating_sub(rows);
    let (x, end) = (card.x + 2, card.right() - 2);
    if draft.is_empty() {
        let said = fit(what.hint, (end - x) as usize);
        paint::write(buf, x, card.y + 1, end, &[Span::styled(said, theme.style(Token::Faint))]);
    }
    for (row, line) in lines.iter().skip(from).take(rows).enumerate() {
        let ink = theme.style(Token::TextStrong);
        let part = |from: usize, to: usize, style| Span::styled(draft.text()[from..to].replace('\t', " "), style);
        let (from, to) = what.selected.map_or((line.end, line.end), |(from, to)| {
            (from.clamp(line.start, line.end), to.clamp(line.start, line.end))
        });
        let said = [part(line.start, from, ink), part(from, to, ink.bg(theme.lit())), part(to, line.end, ink)];
        paint::write(buf, x, card.y + 1 + row as u16, end, &said);
    }
    let along = width(&draft.text()[lines[on].start..draft.caret()]) as u16;
    let caret = Position { x: (x + along).min(end), y: card.y + 1 + (on - from) as u16 };
    let mut said = String::new();
    if what.editing {
        said.push_str(" changing a message. \u{23ce} keeps it, esc leaves it as it was ");
    } else if from > 0 {
        said = format!(" \u{2191} {from} more ");
    }
    paint::write(buf, x, card.y, end, &[Span::styled(fit(&said, (end - x) as usize), theme.style(Token::Accent))]);
    let below = lines.len().saturating_sub(from + rows);
    if below > 0 {
        let said = format!(" \u{2193} {below} more ");
        paint::write(buf, x, card.bottom() - 1, end, &[Span::styled(said, theme.style(Token::Muted))]);
    }

    let y = card.bottom() - 2;
    // the button is as solid as what it would send
    let ready = !draft.text().trim().is_empty();
    let send = if what.editing { " \u{23ce} save " } else { " \u{23ce} send " };
    let at = Rect { x: end - width(send) as u16, y, width: width(send) as u16, height: 1 };
    if tools {
        let style = if ready {
            theme.on(Token::Bg, Token::Accent).add_modifier(Modifier::BOLD)
        } else {
            theme.style(Token::Faint)
        };
        marks(buf, app, x, y, at.x.saturating_sub(1));
        paint::write(buf, at.x, y, at.right(), &[Span::styled(send, style)]);
        app.mark(at, Hit::Send);
    }
    if !what.typing.is_empty() {
        let said = fit(what.typing, (end - x) as usize);
        paint::write(buf, x, card.bottom(), end, &[Span::styled(said, theme.style(Token::Muted))]);
    }
    what.writing.then_some(caret)
}

/// What is being written, with the caret where the keys have it.
pub fn draft(app: &App) -> Draft {
    let mut draft = app.draft.clone();
    draft.move_to(app.caret_pos());
    draft
}

/// The names that would finish the word, standing on the box.
pub fn choices(buf: &mut Buffer, app: &App, over: Rect, bottom: u16) {
    let Some(mark) = app.completing else { return };
    let count = if mark == '@' { app.mention_hits().len() } else { app.complete_hits().len() };
    let names: Vec<String> = (0..count).filter_map(|at| app.completion_name(at)).collect();
    let theme = &app.theme;
    let most = bottom.saturating_sub(over.y).saturating_sub(3).min(8) as usize;
    if most == 0 || over.width < 16 {
        return;
    }
    let none = if mark == '@' { "nobody by that name" } else { "no channel by that name" };
    let keys = "tab takes the name  esc drops it";
    let shown = names.len().clamp(1, most);
    let wide = names.iter().map(|name| width(name) + 6).max().unwrap_or(0).clamp(keys.len() + 4, 72);
    let card = Rect {
        x: over.x + 1,
        y: bottom - shown as u16 - 3,
        width: (wide as u16).min(over.width - 2),
        height: shown as u16 + 3,
    };
    paint::frame(buf, theme, card, theme.color(Token::BorderFocus));
    app.mark(card, Hit::Nothing);
    let end = card.right() - 2;
    let from = paint::window(None, app.complete_cursor, names.len(), shown);
    for (row, (at, name)) in names.iter().enumerate().skip(from).take(shown).enumerate() {
        let line = Rect { x: card.x + 1, y: card.y + 1 + row as u16, width: card.width - 2, height: 1 };
        let mut style = theme.style(Token::Text);
        if at == app.complete_cursor {
            paint::fill(buf, line, theme.lit());
            style = theme.bold(Token::TextStrong).bg(theme.lit());
        }
        app.mark(line, Hit::Choice(at));
        let quiet = Style { fg: Some(theme.color(Token::Muted)), ..style }.remove_modifier(Modifier::BOLD);
        let name = name.trim_start_matches(mark);
        let room = end.saturating_sub(line.x + 3) as usize;
        paint::write(buf, line.x + 1, line.y, end, &[Span::styled(format!("{mark} "), quiet), Span::styled(fit(name, room), style)]);
    }
    if names.is_empty() {
        paint::write(buf, card.x + 2, card.y + 1, end, &[Span::styled(none, theme.style(Token::Muted))]);
    }
    paint::write(buf, card.x + 2, card.bottom() - 2, end, &paint::keys(theme, keys));
}

/// Slack's row of buttons, as what to type instead of what to press: each mark
/// is written in the style it makes.
fn marks(buf: &mut Buffer, app: &App, x: u16, y: u16, end: u16) {
    let quiet = app.theme.style(Token::Faint);
    let code = app.theme.style(Token::Code);
    let all: [(&str, Style); 5] = [
        ("*bold*", quiet.add_modifier(Modifier::BOLD)),
        ("_italic_", quiet.add_modifier(Modifier::ITALIC)),
        ("~strike~", quiet.add_modifier(Modifier::CROSSED_OUT)),
        ("`code`", code),
        ("> quote", quiet),
    ];
    let mut x = x;
    for (text, style) in all {
        let wide = width(text) as u16;
        if x + wide > end {
            return;
        }
        paint::write(buf, x, y, end, &[Span::styled(text, style)]);
        x += wide + 2;
    }
}
