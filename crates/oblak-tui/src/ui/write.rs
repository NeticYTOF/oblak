//! The box that is written in, the names it offers, and the line under it that
//! says who else is writing.

use crate::app::{App, Hit};
use crate::complete::Complete;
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
        let said = Span::styled(draft.text()[line.clone()].replace('\t', " "), theme.style(Token::TextStrong));
        paint::write(buf, x, card.y + 1 + row as u16, end, &[said]);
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

/// Who is writing here, in a few words.
pub fn typing(app: &App) -> String {
    let name = |at: usize| app.name_of(&app.typing[at].0);
    match app.typing.len() {
        0 => String::new(),
        1 => format!("{} is typing\u{2026}", name(0)),
        2 => format!("{} and {} are typing\u{2026}", name(0), name(1)),
        _ => "several people are typing\u{2026}".into(),
    }
}

/// The names that would finish the word, standing on the box.
pub fn choices(buf: &mut Buffer, app: &App, open: &Complete, over: Rect, bottom: u16) {
    let theme = &app.theme;
    let most = bottom.saturating_sub(over.y).saturating_sub(2).min(8) as usize;
    if most == 0 || over.width < 16 {
        return;
    }
    let shown = open.items.len().min(most);
    let wide = open.items.iter().map(|item| width(&item.name) + width(&item.note) + 9).max().unwrap_or(0).clamp(30, 72);
    let card = Rect {
        x: over.x + 1,
        y: bottom - shown as u16 - 2,
        width: (wide as u16).min(over.width - 2),
        height: shown as u16 + 2,
    };
    paint::frame(buf, theme, card, theme.color(Token::BorderFocus));
    app.mark(card, Hit::Nothing);
    let from = paint::window(None, open.selected, open.items.len(), shown);
    for (row, (at, item)) in open.items.iter().enumerate().skip(from).take(shown).enumerate() {
        let line = Rect { x: card.x + 1, y: card.y + 1 + row as u16, width: card.width - 2, height: 1 };
        let mut style = theme.style(Token::Text);
        if at == open.selected {
            paint::fill(buf, line, theme.lit());
            style = theme.bold(Token::TextStrong).bg(theme.lit());
        }
        app.mark(line, Hit::Choice(at));
        let quiet = Style { fg: Some(theme.color(Token::Muted)), ..style }.remove_modifier(Modifier::BOLD);
        let end = line.right() - 1;
        paint::write(buf, line.x + 1, line.y, end, &[Span::styled(item.glyph.clone(), quiet)]);
        // a command is one word with its mark, and the others have a column of marks
        let from = line.x + if item.glyph == "/" { 2 } else { 4 };
        let to = paint::write(buf, from, line.y, end, &[Span::styled(item.name.clone(), style)]);
        if end > to + 4 {
            let note = fit(&item.note, (end - to - 2) as usize);
            paint::write(buf, to + 2, line.y, end, &[Span::styled(note, quiet)]);
        }
    }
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
