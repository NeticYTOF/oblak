//! What was said: the open channel, and a thread beside it.
//!
//! Messages are laid out from the newest back, and only until the window is
//! full, so a channel costs what is on screen and not what is held.

use super::{panes, side, write};
use crate::app::{App, Focus, Hit, Row, Scroll};
use crate::draft::Draft;
use crate::markup::{self, Drawn};
use crate::paint;
use crate::preview::Preview;
use crate::text::{fit, pad, size, width};
use crate::theme::Token;
use crate::when;
use oblak_store::{FileRef, Message, Sending};
use ratatui::buffer::Buffer;
use ratatui::layout::{Position, Rect};
use ratatui::style::{Color, Modifier};
use ratatui::text::Span;

/// Messages this close together from one person are one breath.
const GROUP: i64 = 5 * 60;
/// Where the words start: an avatar, and air either side of it.
const GUTTER: u16 = 7;
/// Lines laid out past the window, so there is somewhere to scroll to.
const AHEAD: usize = 80;
/// The cells a picture is kept in, across and down.
const PICTURE: (u16, u16) = (crate::app::PREVIEW_COLS, crate::app::PREVIEW_ROWS);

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
    /// A line of a picture: which file, and which line of it.
    Picture { which: usize, row: usize },
    /// The summary of a thread, which opens it.
    Replies(Vec<Span<'static>>),
}

pub fn channel(buf: &mut Buffer, app: &App, area: Rect, taken: bool) -> Option<Position> {
    let theme = &app.theme;
    let mut left = Vec::new();
    let mut right = Vec::new();
    match app.open_row() {
        Some(row) => {
            let (glyph, token) = side::sign(app, row);
            left.push(Span::styled(format!("{glyph} "), theme.style(token)));
            left.push(Span::styled(row.name.clone(), theme.bold(Token::TextStrong)));
            let about = match app.people.get(&row.user) {
                Some(person) if !person.status.is_empty() || person.emoji.is_some() => {
                    let glyph = person.emoji.as_deref().and_then(|name| app.glyph(name)).unwrap_or("");
                    format!("{glyph} {}", person.status).trim().to_owned()
                }
                Some(person) => person.title.clone(),
                None if app.head_topic.is_empty() => markup::plain(app, &row.topic),
                None => markup::plain(app, &app.head_topic),
            };
            if !about.is_empty() {
                left.push(Span::styled(format!("   {}", about.replace('\n', " ")), theme.style(Token::Faint)));
            }
            // a count that has not been answered yet is not nought
            let members = if app.head_members >= 0 { app.head_members } else { i64::from(row.member_count) };
            let counts = [(members, "member"), (app.head_pins, "pin"), (app.head_bookmarks, "bookmark")];
            let said: Vec<String> = counts
                .into_iter()
                .filter(|(count, _)| *count > 0)
                .map(|(count, one)| format!("{count} {one}{}", if count == 1 { "" } else { "s" }))
                .collect();
            if !said.is_empty() {
                right.push(Span::styled(said.join("  "), theme.style(Token::Muted)));
            }
        }
        None => left.push(Span::styled("pick a channel", theme.style(Token::Muted))),
    }
    header(buf, app, area, &left, &right);
    app.mark(Rect { height: 1, ..area }, Hit::Channel);

    // the words go to the thread while one is open, so that is the box they are in
    let draft = if app.thread_open { Draft::default() } else { write::draft(app) };
    let box_height = if taken { 3 } else { write::height(&draft, area) };
    let list = Rect { y: area.y + 2, height: area.height.saturating_sub(2 + box_height), ..area };
    app.mark(list, Hit::Message(app.msg_cursor));
    let page: Vec<(usize, &Message)> = app.messages().iter().enumerate().filter(|(at, _)| app.filter_keeps(*at)).collect();
    if app.open_row().is_some() && !app.open_member() {
        empty(buf, app, list, &app.open_row().map(Row::title).unwrap_or_default(), "you're not in this channel. press \u{23ce} to join.");
    } else if page.is_empty() {
        let title = app.open_row().map_or_else(|| app.team.clone(), |row| row.name.clone());
        let rest = match app.open_row() {
            None => "ctrl+k to jump to a channel or person".into(),
            Some(_) if app.filter_on() => "nothing in the loaded messages matches that filter".into(),
            Some(_) => app.empty_note().trim().to_owned(),
        };
        empty(buf, app, list, &title, &rest);
    } else {
        messages(buf, app, list, &page, &app.scroll, false);
        newest(buf, app, list);
    }
    if taken {
        return None;
    }

    let hint = match app.open_row() {
        Some(row) if !row.member => format!("You are looking at {}. \u{23ce} joins it", row.title()),
        Some(row) => format!("Message {}", row.title()),
        None => "Nowhere to write to".into(),
    };
    let foot = Rect { y: list.bottom(), height: area.bottom() - list.bottom(), ..area };
    let here = !app.thread_open;
    let writing = here && app.focus == Focus::Main && app.composer_focus;
    let typing = if here { app.typing_hint().unwrap_or_default() } else { String::new() };
    let what = write::Box {
        hint: &hint,
        writing,
        editing: here && app.editing.is_some(),
        typing: &typing,
        selected: if here { app.selection() } else { None },
    };
    let caret = write::draw(buf, app, foot, &draft, &what);
    if writing {
        write::choices(buf, app, area, foot.y);
    }
    caret
}

/// The way back down, while what is said last is not on screen.
fn newest(buf: &mut Buffer, app: &App, list: Rect) {
    let up = app.scroll.up.get();
    if (up < 4 && !app.newer) || list.height < 4 {
        return;
    }
    let last = app.messages().last().map(Message::order_key).unwrap_or(0.0);
    let read = app.open_row().and_then(|row| row.last_read.parse().ok()).unwrap_or(f64::MAX);
    let said = if app.newer || last <= read { " \u{2193} to the newest " } else { " \u{2193} new messages " };
    button(buf, app, list, said, Hit::Newest);
}

/// A word to press, in the middle of a list's last line.
fn button(buf: &mut Buffer, app: &App, list: Rect, said: &str, hit: Hit) {
    let wide = width(said) as u16;
    if list.width <= wide + 4 {
        return;
    }
    let at = Rect { x: list.x + (list.width - wide) / 2, y: list.bottom() - 1, width: wide, height: 1 };
    let style = app.theme.on(Token::Bg, Token::Accent).add_modifier(Modifier::BOLD);
    paint::fill(buf, at, app.theme.color(Token::Accent));
    paint::write(buf, at.x, at.y, at.right(), &[Span::styled(said.to_owned(), style)]);
    app.mark(at, hit);
}

pub fn thread(buf: &mut Buffer, app: &App, area: Rect, taken: bool) -> Option<Position> {
    let theme = &app.theme;
    let place = app.open_row().map(Row::title).unwrap_or_default();
    let follow = if app.thread_following { "following" } else { "not following" };
    let who = match app.thread_participants.len() {
        0 => String::new(),
        many => format!(", {many} in it"),
    };
    let left = [
        Span::styled("Thread", theme.bold(Token::TextStrong)),
        Span::styled(format!("   {place}{who}, {follow}"), theme.style(Token::Faint)),
    ];
    let shut = [Span::styled("esc ", theme.style(Token::Faint)), Span::styled("\u{2715}", theme.style(Token::Muted))];
    header(buf, app, area, &left, &shut);
    app.mark(Rect { x: area.right().saturating_sub(7), width: 7, height: 1, ..area }, Hit::CloseThread);

    let draft = write::draft(app);
    let foot = if taken { 3 } else { write::height(&draft, area) };
    let list = Rect { y: area.y + 2, height: area.height.saturating_sub(2 + foot), ..area };
    let page: Vec<(usize, &Message)> = app.thread_messages.iter().enumerate().collect();
    let tall = messages(buf, app, list, &page, &app.thread_scroll, true);
    if page.len() < 2 && list.height > 0 {
        let waiting = page.first().is_none_or(|(_, root)| root.reply_count > 0);
        let said = if waiting { "waiting for the replies" } else { "no replies yet" };
        let y = (list.y + tall as u16 + 1).min(list.bottom() - 1);
        paint::write(buf, area.x + GUTTER, y, area.right(), &[Span::styled(said, theme.style(Token::Faint))]);
    }
    if app.new_replies > 0 && list.height > 3 {
        let many = if app.new_replies == 1 { "reply" } else { "replies" };
        button(buf, app, list, &format!(" \u{2193} {} new {many} ", app.new_replies), Hit::Reply(page.len().saturating_sub(1)));
    }
    if taken {
        return None;
    }
    let foot = Rect { y: list.bottom(), height: area.bottom() - list.bottom(), ..area };
    let writing = app.focus == Focus::Main && app.composer_focus;
    let typing = app.thread_typing_hint().unwrap_or_default();
    let what = write::Box { hint: "Reply\u{2026}", writing, editing: app.editing.is_some(), typing: &typing, selected: app.selection() };
    let caret = write::draw(buf, app, foot, &draft, &what);
    if writing {
        write::choices(buf, app, area, foot.y);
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
fn lines(app: &App, page: &[(usize, &Message)], at: usize, wide: usize, in_thread: bool) -> Vec<Line> {
    let theme = &app.theme;
    let message = page[at].1;
    let before = at.checked_sub(1).map(|at| page[at].1);
    let mut out = Vec::new();
    if page[at].0 == 0 && !in_thread && (app.reached_start || app.history_asked) {
        let said = if app.reached_start { "start of channel" } else { "\u{2191} loading older\u{2026}" };
        out.extend([Line::Blank, Line::Aside(vec![Span::styled(said, theme.style(Token::Faint))])]);
    }

    let day = when::local(message.seconds()).date_naive();
    let new_day = before.is_none_or(|before| when::local(before.seconds()).date_naive() != day);
    let new_from = !in_thread && app.divider_at() == Some(page[at].0);
    let after_root = in_thread && at == 1;
    if new_day && !in_thread {
        out.extend([Line::Blank, Line::Day(when::day(day, chrono::Local::now().date_naive()))]);
    }
    if after_root {
        let held = page.len() - 1;
        let count = held.max(page[0].1.reply_count as usize);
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
        if app.density() != "compact" || out.is_empty() && at == 0 {
            out.push(Line::Blank);
        }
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
        // a long one is cut until it is opened, and says how much of it there is
        let most = app.collapse_lines();
        let over = said.len().saturating_sub(most);
        let cut = over > 1 && !in_thread && app.expanded.as_deref() != Some(message.ts.as_str());
        if cut {
            said.truncate(most);
        }
        if message.is_system || message.sending != Sending::Done {
            let quiet = theme.color(if message.is_system { Token::Muted } else { Token::Faint });
            for span in said.iter_mut().flat_map(|line| &mut line.spans) {
                span.style.fg = Some(quiet);
            }
        }
        out.extend(said.into_iter().map(Line::Words));
        if cut {
            out.push(aside(format!("\u{2026} {over} more lines, space opens it"), Token::Faint));
        }
    }
    if let Sending::Failed(why) = &message.sending {
        out.push(aside(fit(&format!("! not sent, {why}. \u{23ce} on it to try again"), wide), Token::Danger));
    }
    for (which, file) in message.files.iter().enumerate() {
        if let Some(held) = kept_picture(app, file) {
            out.extend((0..held.lines.len()).map(|row| Line::Picture { which, row }));
            let about = format!("{}  {}", file.name, size(file.size));
            out.push(Line::File(which, vec![Span::styled(fit(&about, wide), theme.style(Token::Faint))]));
        } else {
            out.extend(file_card(app, file, wide).into_iter().map(|line| Line::File(which, line)));
        }
        if let Some((_, path)) = app.saved.as_ref().filter(|(id, _)| *id == file.id) {
            out.push(aside(fit(&format!("\u{2713} {path}"), wide), Token::Ok));
        } else if let Some((_, why, _)) = app.save_error.as_ref().filter(|(id, ..)| *id == file.id) {
            out.push(aside(fit(&format!("! not saved, {why}"), wide), Token::Danger));
        }
    }
    for line in panes::card_lines(&message.cards, wide) {
        out.push(aside(line, Token::Muted));
    }
    if message.blocks > 0 {
        out.push(aside(fit("app buttons can't be pressed from oblak", wide), Token::Faint));
    }
    if !message.reactions.is_empty() {
        out.extend(reactions(app, message, wide).into_iter().map(Line::Pills));
    }
    if message.reply_count > 0 && !in_thread {
        out.push(Line::Replies(replies(app, message)));
    }
    out
}

/// The picture of a file, when it is one that is shown and it has come.
fn kept_picture<'a>(app: &'a App, file: &FileRef) -> Option<&'a Preview> {
    app.previews_on().then(|| app.previews.peek(&file.id, PICTURE.0, PICTURE.1)).flatten()
}

/// One line of a picture.
fn picture(buf: &mut Buffer, area: Rect, held: &Preview, row: usize) {
    let color = |rgb: [u8; 3]| Color::Rgb(rgb[0], rgb[1], rgb[2]);
    for (x, points) in (area.left()..area.right()).zip(held.lines.get(row).into_iter().flatten()) {
        buf[(x, area.y)].set_symbol("\u{2580}").set_fg(color(points.top)).set_bg(color(points.bottom));
    }
}

fn file_card(app: &App, file: &FileRef, wide: usize) -> [Vec<Span<'static>>; 3] {
    let theme = &app.theme;
    let edge = theme.style(Token::Border);
    let inside = wide.saturating_sub(4).clamp(1, 48);
    // a size nobody said is not nought
    let mut about = if file.size > 0 { size(file.size) } else { String::new() };
    if file.width > 0 && file.height > 0 {
        about = format!("{}\u{d7}{}  {about}", file.width, file.height).trim_end().to_owned();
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
        let ours = reaction.mine;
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
    let many = if message.reply_count == 1 { "reply" } else { "replies" };
    vec![Span::styled(format!("{} {many}", message.reply_count), app.theme.bold(Token::Accent))]
}

/// Draw a page of messages, and say how many lines of it there were.
fn messages(buf: &mut Buffer, app: &App, area: Rect, page: &[(usize, &Message)], scroll: &Scroll, in_thread: bool) -> usize {
    let rows = area.height as usize;
    if rows == 0 || page.is_empty() {
        return 0;
    }
    let wide = area.width.saturating_sub(GUTTER + 2) as usize;
    let (cursor, keys) = if in_thread { (app.thread_cursor, Focus::Thread) } else { (app.msg_cursor, Focus::Main) };
    let keys = app.focus == keys && (in_thread || !app.composer_focus);
    // the cursor is brought into sight when it has moved. one that only kept up with the newest
    // message did not move, and somebody reading further up stays where they are
    let now = (cursor, page.len());
    let was = scroll.seen.replace(Some(now));
    let kept_up = was.is_some_and(|(at, many)| at + 1 >= many && cursor + 1 >= page.len() && page.len() > many);
    let follow = was.map(|(at, _)| at) != Some(cursor) && !(kept_up && scroll.up.get() > 0);
    let mut up = scroll.up.get();
    // somebody who is reading further up stays where they are when more is said
    let was = scroll.last.replace(page[page.len() - 1].1.ts.clone());
    let held = if up > 0 { page.iter().rposition(|(_, message)| message.ts == was) } else { None };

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
        if follow && page[at].0 == cursor {
            if total < up {
                up = total;
            } else if total + tall > up + rows {
                up = total + tall - rows;
            }
        }
        total += tall;
        if total >= up + rows + AHEAD && (!follow || page[at].0 <= cursor) {
            break;
        }
    }
    let most = total.saturating_sub(rows);
    up = up.min(most);
    scroll.most.set(most);
    scroll.up.set(up);
    // a conversation stands on the box it is written in, and a thread hangs from its root
    let area = if in_thread && total < rows { Rect { height: total as u16, ..area } } else { area };

    // a page key moves by what is on the screen, and only this knows how much that is
    if !in_thread {
        let seen = laid.iter().filter(|(_, made, below)| below + made.len() > up && *below < up + rows).count();
        app.msg_page.set(seen.max(1));
    }
    for (at, made, below) in &laid {
        let (at, message) = page[*at];
        let tall = made.len();
        for (index, line) in made.iter().enumerate() {
            let from_end = below + tall - 1 - index;
            if from_end < up || from_end >= up + rows {
                continue;
            }
            let y = area.bottom() - 1 - (from_end - up) as u16;
            let line_area = Rect { y, height: 1, ..area };
            draw_line(buf, app, line_area, message, at, line, in_thread, keys && at == cursor);
        }
        // the avatar is two rows tall, and either of them can be off the edge
        let head = made.iter().position(|line| matches!(line, Line::Head));
        if let Some(head) = head {
            for half in 0..2u16 {
                let from_end = (below + tall - 1).saturating_sub(head + half as usize);
                if from_end >= up && from_end < up + rows && head + (half as usize) < tall {
                    let y = area.bottom() - 1 - (from_end - up) as u16;
                    avatar_row(buf, app, area.x + 2, y, who(message), half);
                    app.mark(Rect { x: area.x + 2, y, width: 4, height: 1 }, Hit::Person { message: at, thread: in_thread });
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
            let name = message.user_id.as_deref().filter(|id| !id.is_empty()).map(|id| app.name_of(id));
            let name = name.or_else(|| message.bot_name.clone()).unwrap_or_else(|| "someone".into());
            let mut spans = vec![Span::styled(name.clone(), theme.bold(Token::TextStrong))];
            let person = message.user_id.as_ref().and_then(|id| app.people.get(id));
            if let Some(glyph) = person.and_then(|person| app.glyph(person.emoji.as_deref()?)) {
                spans.push(Span::raw(format!(" {glyph}")));
            }
            if person.is_some_and(|person| person.is_bot) || message.user_id.is_none() && message.bot_name.is_some() {
                spans.push(Span::styled(" app", theme.style(Token::Info)));
            }
            // the day is written over the messages of a channel, so the clock is enough there
            let mode = match app.timestamp_mode() {
                "auto" if !in_thread => "clock",
                mode => mode,
            };
            spans.push(Span::styled(format!("  {}", panes::time_of(&message.ts, mode)), theme.style(Token::Faint)));
            if message.edited_ts.is_some() {
                spans.push(Span::styled("  edited", theme.style(Token::Faint)));
            }
            if message.sending == Sending::Going {
                spans.push(Span::styled("  sending\u{2026}", theme.style(Token::Faint)));
            }
            let wide = width(&name) as u16;
            paint::write(buf, x, area.y, end, &spans);
            app.mark(Rect { x, width: wide.min(end.saturating_sub(x)), ..area }, Hit::Person { message: at, thread: in_thread });
            if picked {
                let hint = paint::keys(theme, if in_thread { "r react  e edit" } else { "\u{23ce} thread  r react" });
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
        Line::Picture { which, row } => {
            let Some(held) = kept_picture(app, &message.files[*which]) else { return };
            let place = Rect { x, width: end.saturating_sub(x).min(held.width() as u16), ..area };
            picture(buf, place, held, *row);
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
