//! What was said: the open channel, and a thread beside it.
//!
//! Messages are laid out from the newest back, and only until the window is
//! full, so a channel costs what is on screen and not what is held.

use super::{side, write};
use crate::app::{App, Focus, Hit, Scroll};
use crate::markup::{self, Drawn};
use crate::paint;
use crate::text::{fit, pad, size, width};
use crate::theme::Token;
use crate::when;
use oblak_store::{FileRef, Message, Sending};
use ratatui::buffer::Buffer;
use ratatui::layout::{Position, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::Span;

/// Messages this close together from one person are one breath.
const GROUP: i64 = 5 * 60;
/// Where the words start: an avatar, and air either side of it.
const GUTTER: u16 = 7;
/// Lines laid out past the window, so there is somewhere to scroll to.
const AHEAD: usize = 80;
/// The most cells a picture takes, across and down.
const PICTURE: (u16, u16) = (40, 11);

enum Line {
    Blank,
    Day(String),
    New,
    /// The first line of a group: whose it is and when.
    Head,
    Words(Drawn),
    /// A quiet line under the words, or over them.
    Aside(Vec<Span<'static>>),
    /// Reactions, and which one each of them is. The button after them is none.
    Pills(Vec<(Span<'static>, Option<usize>)>),
    /// A line of the card of a file.
    File(usize, Vec<Span<'static>>),
    /// A line of a picture: which file, its size in cells, and which line of it.
    Picture { which: usize, size: (u16, u16), row: u16 },
    /// The summary of a thread, which opens it.
    Replies(Vec<Span<'static>>),
}

pub fn channel(buf: &mut Buffer, app: &App, area: Rect) -> Option<Position> {
    let theme = &app.theme;
    let mut left = Vec::new();
    let mut right = Vec::new();
    match app.open_row() {
        Some(row) => {
            let (glyph, token) = side::sign(app, row);
            left.push(Span::styled(format!("{glyph} "), theme.style(token)));
            left.push(Span::styled(row.name.clone(), theme.bold(Token::TextStrong)));
            let person = row.user_id.as_ref().and_then(|id| app.people.get(id));
            let about = match person {
                Some(person) if !person.status.is_empty() || !person.emoji.is_empty() => {
                    format!("{} {}", app.glyph(&person.emoji).unwrap_or(""), person.status).trim().to_owned()
                }
                Some(person) => person.title.clone(),
                None => markup::plain(app, &row.topic),
            };
            if !about.is_empty() {
                left.push(Span::styled(format!("   {about}"), theme.style(Token::Faint)));
            }
            if let Some(count) = row.member_count {
                right.push(Span::styled(format!("{count} {}", if count == 1 { "member" } else { "members" }), theme.style(Token::Muted)));
            }
        }
        None => left.push(Span::styled("no channel open", theme.style(Token::Muted))),
    }
    header(buf, app, area, &left, &right);
    app.mark(Rect { height: 1, ..area }, Hit::Channel);

    let box_height = write::height(&app.draft, area);
    let list = Rect { y: area.y + 2, height: area.height.saturating_sub(2 + box_height), ..area };
    app.mark(list, Hit::Message(app.msg_cursor));
    if app.messages.is_empty() {
        let (title, rest) = match app.open_row() {
            Some(row) if app.loaded => (format!("this is {}", row.name), "nothing here yet. say something."),
            Some(row) => (row.name.clone(), "waiting for its messages"),
            None => (app.team.clone(), "ctrl+k to jump to a channel or person"),
        };
        empty(buf, app, list, &title, rest);
    } else {
        let page: Vec<&Message> = app.messages.iter().collect();
        messages(buf, app, list, &page, &app.scroll, false);
    }
    newest(buf, app, list);

    let hint = match app.open_row() {
        Some(row) if !row.member => format!("You are looking at {}. \u{23ce} joins it", row.title()),
        Some(row) => format!("Message {}", row.title()),
        None => "Nowhere to write to".into(),
    };
    let foot = Rect { y: list.bottom(), height: area.bottom() - list.bottom(), ..area };
    let writing = app.thread.is_none() && app.focus == Focus::Composer;
    let typing = if app.thread.is_none() { write::typing(app) } else { String::new() };
    let what = write::Box { hint: &hint, writing, editing: app.editing.is_some() && app.thread.is_none(), typing: &typing };
    let caret = write::draw(buf, app, foot, &app.draft, &what);
    if let Some(open) = app.complete.as_ref().filter(|_| writing) {
        write::choices(buf, app, open, area, foot.y);
    }
    caret
}

/// The way back down, while what is said last is not on screen.
fn newest(buf: &mut Buffer, app: &App, list: Rect) {
    let up = app.scroll.up.get();
    if (up < 4 && !app.newer) || list.height < 4 {
        return;
    }
    let last = app.messages.last().map(Message::order_key).unwrap_or(0.0);
    let read = app.open_row().and_then(|row| row.last_read.parse().ok()).unwrap_or(f64::MAX);
    let said = if app.newer || last <= read { " \u{2193} to the newest " } else { " \u{2193} new messages " };
    let wide = width(said) as u16;
    if list.width <= wide + 4 {
        return;
    }
    let at = Rect { x: list.x + (list.width - wide) / 2, y: list.bottom() - 1, width: wide, height: 1 };
    let style = app.theme.on(Token::Bg, Token::Accent).add_modifier(Modifier::BOLD);
    paint::fill(buf, at, app.theme.color(Token::Accent));
    paint::write(buf, at.x, at.y, at.right(), &[Span::styled(said, style)]);
    app.mark(at, Hit::Newest);
}

pub fn thread(buf: &mut Buffer, app: &App, area: Rect) -> Option<Position> {
    let theme = &app.theme;
    app.thread.as_ref()?;
    let place = app.open_row().map(crate::app::Row::title).unwrap_or_default();
    let left = [
        Span::styled("Thread", theme.bold(Token::TextStrong)),
        Span::styled(format!("   {place}{}", if app.replies.subscribed { ", following" } else { "" }), theme.style(Token::Faint)),
    ];
    let shut = [Span::styled("esc ", theme.style(Token::Faint)), Span::styled("\u{2715}", theme.style(Token::Muted))];
    header(buf, app, area, &left, &shut);
    app.mark(Rect { x: area.right().saturating_sub(7), width: 7, height: 1, ..area }, Hit::CloseThread);

    let foot = write::height(&app.reply_draft, area);
    let list = Rect { y: area.y + 2, height: area.height.saturating_sub(2 + foot), ..area };
    let page = app.thread_page();
    let tall = messages(buf, app, list, &page, &app.thread_scroll, true);
    if app.replies.messages.is_empty() {
        let waiting = !app.replies.loaded && app.replies.root.as_ref().is_none_or(|root| root.reply_count > 0);
        let said = if waiting { "waiting for the replies" } else { "no replies yet" };
        let y = (list.y + tall as u16 + 1).min(list.bottom().saturating_sub(1));
        paint::write(buf, area.x + GUTTER, y, area.right(), &[Span::styled(said, theme.style(Token::Faint))]);
    }
    let foot = Rect { y: list.bottom(), height: area.bottom() - list.bottom(), ..area };
    let writing = app.focus == Focus::Composer;
    let what = write::Box { hint: "Reply\u{2026}", writing, editing: app.editing.is_some(), typing: &write::typing(app) };
    let caret = write::draw(buf, app, foot, &app.reply_draft, &what);
    if let Some(open) = app.complete.as_ref().filter(|_| writing) {
        write::choices(buf, app, open, area, foot.y);
    }
    caret
}

fn header(buf: &mut Buffer, app: &App, area: Rect, left: &[Span], right: &[Span]) {
    let from = area.right().saturating_sub(paint::width_of(right) as u16 + 2);
    paint::write(buf, area.x + 2, area.y, from.saturating_sub(2), left);
    if paint::width_of(left) as u16 + 4 > from.saturating_sub(2).saturating_sub(area.x) && from > area.x + 6 {
        // what did not fit says so
        buf[(from - 3, area.y)].set_symbol("\u{2026}");
    }
    paint::write(buf, from, area.y, area.right(), right);
    paint::rule(buf, &app.theme, area.x, area.y + 1, area.right());
}

fn empty(buf: &mut Buffer, app: &App, area: Rect, title: &str, rest: &str) {
    if area.height < 4 {
        return;
    }
    let theme = &app.theme;
    let y = area.y + area.height / 2 - 1;
    for (at, (text, style)) in [
        (theme.look().recipe().mark, theme.style(Token::Accent)),
        (title, theme.bold(Token::TextStrong)),
        (rest, theme.style(Token::Muted)),
    ]
    .into_iter()
    .enumerate()
    {
        let text = fit(text, area.width as usize);
        let x = area.x + (area.width - width(&text) as u16) / 2;
        paint::write(buf, x, y + at as u16, area.right(), &[Span::styled(text, style)]);
    }
}

/// The lines of one message, with whatever goes over it.
fn lines(app: &App, page: &[&Message], at: usize, wide: usize, in_thread: bool) -> Vec<Line> {
    let theme = &app.theme;
    let message = page[at];
    let before = at.checked_sub(1).map(|at| page[at]);
    let mut out = Vec::new();

    let day = when::local(message.seconds()).date_naive();
    let new_day = before.is_none_or(|before| when::local(before.seconds()).date_naive() != day);
    let new_from = !in_thread && app.new_from.as_deref() == Some(message.ts.as_str());
    let after_root = in_thread && at == 1;
    if new_day && !in_thread {
        out.extend([Line::Blank, Line::Day(when::day(day, chrono::Local::now().date_naive()))]);
    }
    if after_root {
        let count = page.len() - 1;
        out.extend([Line::Blank, Line::Day(format!("{count} {}", if count == 1 { "reply" } else { "replies" }))]);
    }
    if new_from {
        out.push(Line::New);
    }
    let grouped = !new_day
        && !new_from
        && !after_root
        && !message.is_system
        && before.is_some_and(|before| {
            !before.is_system
                && before.user_id == message.user_id
                && before.bot_name == message.bot_name
                && message.seconds() - before.seconds() < GROUP
        });
    if !grouped {
        out.push(Line::Blank);
        if !message.is_system {
            out.push(Line::Head);
        }
    }

    let aside = |text: String, token| Line::Aside(vec![Span::styled(text, theme.style(token))]);
    if message.is_deleted {
        out.push(aside("this message was deleted".into(), Token::Faint));
        return out;
    }
    if message.pinned {
        out.push(aside(format!("{} pinned", theme.icons.pinned), Token::Warn));
    }
    if message.is_broadcast && !in_thread {
        out.push(aside(format!("{} said in a thread", theme.icons.thread), Token::Faint));
    }
    if !message.text.is_empty() {
        let mut said = markup::render(app, &message.text, wide);
        if message.is_system || message.sending != Sending::Done {
            let quiet = theme.color(if message.is_system { Token::Muted } else { Token::Faint });
            for span in said.iter_mut().flat_map(|line| &mut line.spans) {
                span.style.fg = Some(quiet);
            }
        }
        out.extend(said.into_iter().map(Line::Words));
    }
    if let Sending::Failed(why) = &message.sending {
        out.push(aside(fit(&format!("! not sent, {why}. \u{23ce} on it to try again"), wide), Token::Danger));
    }
    for (which, file) in message.files.iter().enumerate() {
        if let Some((columns, rows)) = picture_size(app, file, wide) {
            out.extend((0..rows).map(|row| Line::Picture { which, size: (columns, rows), row }));
            let about = format!("{}  {}", file.name, size(file.bytes));
            out.push(Line::File(which, vec![Span::styled(fit(&about, wide), theme.style(Token::Faint))]));
        } else {
            out.extend(file_card(app, file, wide).into_iter().map(|line| Line::File(which, line)));
        }
    }
    if !message.reactions.is_empty() {
        out.extend(reactions(app, message, wide).into_iter().map(Line::Pills));
    }
    if message.reply_count > 0 && !in_thread {
        out.push(Line::Replies(replies(app, message)));
    }
    out
}

/// How many cells a picture takes, when it is one that is shown. A cell is two
/// of its points, one over the other.
fn picture_size(app: &App, file: &FileRef, wide: usize) -> Option<(u16, u16)> {
    let shown = app.show_pictures && file.thumb.is_some() && file.mimetype.starts_with("image/") && wide >= 12;
    let (w, h) = (file.width? as f32, file.height? as f32);
    if !shown || w < 1.0 || h < 1.0 {
        return None;
    }
    let scale = (PICTURE.0.min(wide as u16) as f32 / w).min(f32::from(PICTURE.1) * 2.0 / h).min(1.0);
    let cells = |length: f32| (length * scale).round().max(1.0) as u16;
    Some((cells(w), cells(h).div_ceil(2)))
}

/// One line of a picture, or of the ground it will be on when it comes.
fn picture(buf: &mut Buffer, app: &App, area: Rect, file: &FileRef, size: (u16, u16), row: u16) {
    let theme = &app.theme;
    let area = Rect { width: size.0.min(area.width), ..area };
    paint::fill(buf, area, theme.wash(theme.color(Token::Faint), theme.color(Token::Faint), 0.14));
    let Some(held) = app.pictures.get(&file.id) else {
        if let Some(thumb) = &file.thumb {
            app.missing.borrow_mut().push((file.id.clone(), thumb.clone(), size.0, size.1 * 2));
        }
        return;
    };
    let point = |x: u16, y: u16| {
        let at = (usize::from(y) * usize::from(held.width) + usize::from(x)) * 3;
        let inside = x < held.width && y < held.height;
        inside.then(|| held.rgb.get(at..at + 3)).flatten().map(|c| Color::Rgb(c[0], c[1], c[2]))
    };
    for x in 0..area.width {
        if let Some(over) = point(x, row * 2) {
            let cell = &mut buf[(area.x + x, area.y)];
            cell.set_symbol("\u{2580}").set_fg(over).set_bg(point(x, row * 2 + 1).unwrap_or(theme.paper()));
        }
    }
}

fn file_card(app: &App, file: &FileRef, wide: usize) -> [Vec<Span<'static>>; 3] {
    let theme = &app.theme;
    let edge = theme.style(Token::Border);
    let inside = wide.saturating_sub(4).clamp(1, 48);
    let mut about = size(file.bytes);
    if let (Some(w), Some(h)) = (file.width, file.height) {
        about = format!("{w}\u{d7}{h}  {about}");
    }
    // the name is what it is known by, so the numbers go first when there is no room
    if width(&about) + 14 > inside {
        about.clear();
    }
    let room = inside.saturating_sub(width(&about) + 2);
    let along = "\u{2500}".repeat(inside + 2);
    [
        vec![Span::styled(format!("\u{256d}{along}\u{256e}"), edge)],
        vec![
            Span::styled("\u{2502} ", edge),
            Span::styled(format!("{} ", theme.icons.attachment), theme.style(Token::Accent)),
            Span::styled(pad(&file.name, room), theme.bold(Token::Text)),
            Span::styled(about, theme.style(Token::Faint)),
            Span::styled(" \u{2502}", edge),
        ],
        vec![Span::styled(format!("\u{2570}{along}\u{256f}"), edge)],
    ]
}

/// Reactions as pills, ours in the accent, on as many lines as they take, and
/// after them the button that adds one.
fn reactions(app: &App, message: &Message, wide: usize) -> Vec<Vec<(Span<'static>, Option<usize>)>> {
    let theme = &app.theme;
    let mut out: Vec<Vec<_>> = vec![Vec::new()];
    let mut used = 0;
    let mut put = |span: Span<'static>, which: Option<usize>| {
        let w = width(&span.content);
        if used + w > wide && used > 0 {
            out.push(Vec::new());
            used = 0;
        }
        out.last_mut().expect("a line").push((span, which));
        used += w + 1;
    };
    let pill = |ink, tone, most| theme.style(ink).bg(theme.wash(theme.color(tone), theme.color(ink), most));
    for (which, reaction) in message.reactions.iter().enumerate() {
        let ours = reaction.users.contains(&app.me);
        let name = || fit(&format!(":{}:", reaction.name), wide.saturating_sub(8).max(4));
        let glyph = app.glyph(&reaction.name).map_or_else(name, str::to_owned);
        let text = format!(" {glyph} {} ", reaction.count);
        let style = if ours { pill(Token::Accent, Token::Accent, 0.24).add_modifier(Modifier::BOLD) } else { pill(Token::Muted, Token::BorderFocus, 0.2) };
        put(Span::styled(text, style), Some(which));
    }
    put(Span::styled(" + ", pill(Token::Muted, Token::BorderFocus, 0.2)), None);
    out
}

fn replies(app: &App, message: &Message) -> Vec<Span<'static>> {
    let theme = &app.theme;
    let mut out = Vec::new();
    for id in message.reply_users.iter().take(4) {
        let letter = app.name_of(id).chars().next().unwrap_or('?').to_uppercase();
        let ground = theme.hue(hash(id));
        out.push(Span::styled(format!(" {letter} "), Style::default().fg(theme.paper()).bg(ground).add_modifier(Modifier::BOLD)));
    }
    let gap = if out.is_empty() { "" } else { " " };
    let many = if message.reply_count == 1 { "reply" } else { "replies" };
    out.push(Span::styled(format!("{gap}{} {many}", message.reply_count), theme.bold(Token::Accent)));
    out
}

/// Draw a page of messages, and say how many lines of it there were.
fn messages(buf: &mut Buffer, app: &App, area: Rect, page: &[&Message], scroll: &Scroll, in_thread: bool) -> usize {
    let rows = area.height as usize;
    if rows == 0 || page.is_empty() {
        return 0;
    }
    let wide = area.width.saturating_sub(GUTTER + 2) as usize;
    let (cursor, keys) = if in_thread { (app.reply_cursor, Focus::Replies) } else { (app.msg_cursor, Focus::Main) };
    let follow = app.follow.get() && (app.focus == Focus::Replies) == in_thread;
    if follow {
        app.follow.set(false);
    }
    let mut up = scroll.up.get();
    // somebody who is reading further up stays where they are when more is said
    let was = scroll.last.replace(page[page.len() - 1].ts.clone());
    let held = if up > 0 { page.iter().rposition(|message| message.ts == was) } else { None };

    // newest first: each message, its lines, and how far up its last line is
    let mut laid: Vec<(usize, Vec<Line>, usize)> = Vec::new();
    let mut total = 0;
    for at in (0..page.len()).rev() {
        let made = lines(app, page, at, wide, in_thread);
        let tall = made.len();
        laid.push((at, made, total));
        if held.is_some_and(|held| at > held) {
            up += tall;
        }
        if follow && at == cursor {
            if total < up {
                up = total;
            } else if total + tall > up + rows {
                up = total + tall - rows;
            }
        }
        total += tall;
        if total >= up + rows + AHEAD && (!follow || at <= cursor) {
            break;
        }
    }
    let most = total.saturating_sub(rows);
    up = up.min(most);
    scroll.most.set(most);
    scroll.up.set(up);
    // a conversation stands on the box it is written in, and a thread hangs from its root
    let area = if in_thread && total < rows { Rect { height: total as u16, ..area } } else { area };

    for (at, made, below) in &laid {
        let tall = made.len();
        for (index, line) in made.iter().enumerate() {
            let from_end = below + tall - 1 - index;
            if from_end < up || from_end >= up + rows {
                continue;
            }
            let y = area.bottom() - 1 - (from_end - up) as u16;
            let line_area = Rect { y, height: 1, ..area };
            let picked = app.focus == keys && *at == cursor;
            draw_line(buf, app, line_area, page[*at], *at, line, in_thread, picked);
        }
        // the avatar is two rows tall, and either of them can be off the edge
        let head = made.iter().position(|line| matches!(line, Line::Head));
        if let Some(head) = head {
            for half in 0..2u16 {
                let from_end = (below + tall - 1).saturating_sub(head + half as usize);
                if from_end >= up && from_end < up + rows && head + (half as usize) < tall {
                    let y = area.bottom() - 1 - (from_end - up) as u16;
                    avatar_row(buf, app, area.x + 2, y, who(page[*at]), half);
                    app.mark(Rect { x: area.x + 2, y, width: 4, height: 1 }, Hit::Person { message: *at, thread: in_thread });
                }
            }
        }
    }
    paint::thumb(buf, &app.theme, area, most - up, total, 0.0);
    total
}

fn who(message: &Message) -> &str {
    message.user_id.as_deref().or(message.bot_name.as_deref()).unwrap_or("?")
}

#[allow(clippy::too_many_arguments)]
fn draw_line(buf: &mut Buffer, app: &App, area: Rect, message: &Message, at: usize, line: &Line, in_thread: bool, picked: bool) {
    let theme = &app.theme;
    let (x, end) = (area.x + GUTTER, area.right() - 1);
    app.mark(area, match line {
        _ if in_thread => Hit::Reply(at),
        Line::Replies(_) => Hit::Thread(at),
        _ => Hit::Message(at),
    });
    if picked && !matches!(line, Line::Blank | Line::Day(_) | Line::New) {
        paint::fill(buf, area, theme.near());
        buf[(area.x, area.y)].set_symbol("\u{258c}").set_fg(theme.color(Token::Accent));
    }
    match line {
        Line::Blank => {}
        Line::Day(day) => {
            paint::rule(buf, theme, area.x + 2, area.y, area.right() - 2);
            let said = format!(" {day} ");
            let from = area.x + area.width.saturating_sub(width(&said) as u16) / 2;
            paint::write(buf, from, area.y, end, &[Span::styled(said, theme.bold(Token::Muted))]);
        }
        Line::New => {
            for x in area.x + 2..area.right().saturating_sub(7) {
                buf[(x, area.y)].set_symbol("\u{2500}").set_fg(theme.color(Token::Danger));
            }
            let said = Span::styled(" New ", theme.on(Token::Bg, Token::Danger).add_modifier(Modifier::BOLD));
            paint::write(buf, area.right().saturating_sub(7), area.y, end, &[said]);
        }
        Line::Head => {
            let name = message.user_id.as_deref().map(|id| app.name_of(id)).or(message.bot_name.as_deref()).unwrap_or("someone");
            let mut spans = vec![Span::styled(name.to_owned(), theme.bold(Token::TextStrong))];
            let person = message.user_id.as_ref().and_then(|id| app.people.get(id));
            if let Some(glyph) = person.and_then(|person| app.glyph(&person.emoji)) {
                spans.push(Span::raw(format!(" {glyph}")));
            }
            if person.is_some_and(|person| person.bot) || message.user_id.is_none() && message.bot_name.is_some() {
                spans.push(Span::styled(" app", theme.style(Token::Info)));
            }
            spans.push(Span::styled(format!("  {}", when::clock(message.seconds())), theme.style(Token::Faint)));
            if message.edited_ts.is_some() {
                spans.push(Span::styled("  edited", theme.style(Token::Faint)));
            }
            if message.sending == Sending::Going {
                spans.push(Span::styled("  sending\u{2026}", theme.style(Token::Faint)));
            }
            let wide = width(name) as u16;
            paint::write(buf, x, area.y, end, &spans);
            app.mark(Rect { x, width: wide.min(end.saturating_sub(x)), ..area }, Hit::Person { message: at, thread: in_thread });
            if picked {
                let hint = paint::keys(theme, if in_thread { "r react  . menu" } else { "t thread  r react  . menu" });
                let from = end.saturating_sub(paint::width_of(&hint) as u16 + 1);
                if from > x + paint::width_of(&spans) as u16 + 2 {
                    paint::write(buf, from, area.y, end, &hint);
                }
            }
        }
        Line::Words(drawn) => {
            if drawn.code {
                let ground = theme.wash(theme.color(Token::Code), theme.color(Token::Code), 0.12);
                paint::fill(buf, Rect { x, width: end.saturating_sub(x), ..area }, ground);
                paint::write(buf, x + 1, area.y, end, &over(&drawn.spans, ground));
            } else {
                paint::write(buf, x, area.y, end, &drawn.spans);
            }
        }
        Line::Aside(spans) => {
            paint::write(buf, x, area.y, end, spans);
        }
        Line::Pills(pills) => {
            let mut x = x;
            for (pill, which) in pills {
                let to = paint::write(buf, x, area.y, end, std::slice::from_ref(pill));
                let hit = match which {
                    Some(which) => Hit::Reaction { message: at, which: *which, thread: in_thread },
                    None => Hit::React { message: at, thread: in_thread },
                };
                app.mark(Rect { x, width: to - x, ..area }, hit);
                x = to + 1;
            }
        }
        Line::File(which, spans) => {
            let to = paint::write(buf, x, area.y, end, spans);
            app.mark(Rect { x, width: to - x, ..area }, Hit::File { message: at, which: *which, thread: in_thread });
        }
        Line::Picture { which, size, row } => {
            let place = Rect { x, width: end.saturating_sub(x), ..area };
            picture(buf, app, place, &message.files[*which], *size, *row);
            let place = Rect { width: size.0.min(place.width), ..place };
            app.mark(place, Hit::File { message: at, which: *which, thread: in_thread });
        }
        Line::Replies(spans) => {
            let to = paint::write(buf, x, area.y, end, spans);
            if picked {
                paint::write(buf, to + 2, area.y, end, &[Span::styled("View thread", theme.style(Token::Muted))]);
            }
        }
    }
}

fn over(spans: &[Span<'static>], ground: Color) -> Vec<Span<'static>> {
    spans.iter().map(|span| Span::styled(span.content.clone(), span.style.bg(ground))).collect()
}

/// The same number for the same person every time.
fn hash(id: &str) -> u64 {
    id.bytes().fold(0xcbf2_9ce4_8422_2325, |hash, byte| (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3))
}

/// Somebody's face when they have not given one: four by four, the same on both
/// sides, in their colour. Slack makes one up for people too.
pub fn avatar(buf: &mut Buffer, app: &App, x: u16, y: u16, id: &str) {
    avatar_row(buf, app, x, y, id, 0);
    avatar_row(buf, app, x, y + 1, id, 1);
}

fn avatar_row(buf: &mut Buffer, app: &App, x: u16, y: u16, id: &str, half: u16) {
    let theme = &app.theme;
    let seed = hash(id);
    let ink = theme.hue(seed);
    let ground = paint::mix(theme.paper(), ink, 0.32);
    // some of the bits further along, stirred, so that ids one letter apart differ
    let mut bits = (seed ^ (seed >> 23) ^ (seed >> 41)) as u8;
    // a face that is all one colour or nearly is no face
    if bits.count_ones() < 3 || bits.count_ones() > 5 {
        bits = [0b0110_1101, 0b1001_0110, 0b0111_1001, 0b1101_0010][(seed >> 7) as usize % 4];
    }
    let lit = |column: u16, row: u16| bits >> (row * 2 + if column < 2 { column } else { 3 - column }) & 1 == 1;
    for column in 0..4 {
        let at = (x + column, y);
        if !buf.area.contains(at.into()) {
            continue;
        }
        let color = |row: u16| if lit(column, row) { ink } else { ground };
        buf[at].reset();
        buf[at].set_symbol("\u{2580}").set_fg(color(half * 2)).set_bg(color(half * 2 + 1));
    }
}
