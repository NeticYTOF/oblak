//! The frame. Everything here is drawn from `App`; nothing here fetches or
//! decodes, and only messages that are on screen are laid out.
//!
//! The shape is Slack's in a browser: a bar to jump from, a rail of places, and
//! one card with the sidebar, the conversation and a thread in it. What it is
//! made of is the look's: its paper, its inks, the hand its lines are drawn in,
//! and its scenery, which goes on wherever nothing is written.

mod card;
mod side;
mod talk;
mod write;

use crate::app::{App, Focus, Hit, OverlayKind, SignIn, Tab};
use crate::looks::Stroke;
use crate::paint;
use crate::scenery;
use crate::text::{fit, width};
use crate::theme::Token;
use oblak_protocol::SessionState;
use ratatui::Frame;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::Span;

const RAIL: u16 = 10;

/// Where everything goes in a window of this size. See ui-spec 5.2.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct Plan {
    top: Rect,
    rail: Rect,
    card: Rect,
    side: Rect,
    main: Rect,
    thread: Rect,
    status: Rect,
}

impl Plan {
    fn of(area: Rect, sidebar: bool, thread: bool) -> Self {
        let top = u16::from(area.height >= 14);
        let rail = if area.width >= 60 { RAIL } else { 0 };
        let status = Rect { y: area.bottom() - 1, height: 1, ..area };
        let body = Rect { y: area.y + top, height: area.height - top - 1, ..area };
        let card = Rect { x: area.x + rail, width: area.width - rail, ..body };
        let inner = Rect { x: card.x + 1, y: card.y + 1, width: card.width - 2, height: card.height - 2 };

        let side = match area.width {
            // too narrow for both, so the sidebar is there while the keys are in it
            0..80 if sidebar => 26.min(inner.width),
            0..80 => 0,
            80..100 => 22,
            _ => 30,
        };
        let left = if side == 0 { 0 } else { side + 1 };
        let rest = Rect { x: inner.x + left.min(inner.width), width: inner.width.saturating_sub(left), ..inner };
        let (main, thread) = match rest.width {
            _ if !thread => (rest, Rect::ZERO),
            // no room beside it, so it goes over it
            0..78 => (Rect::ZERO, rest),
            wide => {
                let pane = (wide * 42 / 100).clamp(32, 60);
                (
                    Rect { width: wide - pane - 1, ..rest },
                    Rect { x: rest.right() - pane, width: pane, ..rest },
                )
            }
        };
        Self {
            top: Rect { height: top, ..area },
            rail: Rect { width: rail, ..body },
            card,
            side: Rect { width: side, ..inner },
            main,
            thread,
            status,
        }
    }
}

pub fn draw(f: &mut Frame, app: &App) {
    app.motion.begin();
    app.hits.borrow_mut().clear();
    app.missing.borrow_mut().clear();
    let area = f.area();
    let mut caret = None;
    let buf = f.buffer_mut();
    if area.width < 32 || area.height < 10 {
        let said = fit("oblak needs a bigger window", area.width as usize);
        if area.height > 0 {
            buf.set_string(area.x, area.y, said, app.theme.style(Token::Muted));
        }
    } else {
        let plan = Plan::of(area, app.focus == Focus::Sidebar, app.thread.is_some() && app.sign_in.is_none());
        top(buf, app, plan.top);
        rail(buf, app, plan.rail);
        paint::outline(buf, &app.theme, plan.card, app.theme.color(Token::Border));
        if plan.side.width > 0 {
            side::draw(buf, app, plan.side);
            divide(buf, app, plan.card, plan.side.right());
        }
        if let Some(sign_in) = &app.sign_in {
            welcome(buf, app, sign_in, plan.main);
        } else if plan.main.width >= 10 {
            caret = talk::channel(buf, app, plan.main);
        }
        if plan.thread.width >= 10 {
            if plan.main.width > 0 {
                divide(buf, app, plan.card, plan.thread.x - 1);
            }
            caret = talk::thread(buf, app, plan.thread).or(caret);
        }
        status(buf, app, plan.status);
        scene(buf, app, area, plan);

        if let Some(open) = &app.overlay {
            // the room goes quiet behind a card, except behind the themes: there it
            // is the room that is being looked at
            if open.kind != OverlayKind::Themes {
                let share = app.motion.from("hush", 0.0, 1.0, 160.0);
                paint::veil(buf, area, app.theme.paper(), 0.5 * share);
            }
            caret = card::draw(buf, app, open, area);
        }
    }
    if app.theme.fill {
        painted(buf, app);
    }
    paint::seal(buf);
    if let Some(at) = caret {
        f.set_cursor_position(at);
    }
    app.motion.finish();
}

/// What stands in the card while nobody is signed in.
fn welcome(buf: &mut Buffer, app: &App, sign_in: &SignIn, area: Rect) {
    let theme = &app.theme;
    let quiet = theme.style(Token::Muted);
    let mut lines = vec![
        (theme.look().recipe().mark.to_owned(), theme.style(Token::Accent)),
        ("sign in to slack".to_owned(), theme.bold(Token::TextStrong)),
        (String::new(), quiet),
    ];
    let last = sign_in.said.last().map_or("opening a browser\u{2026}", String::as_str);
    if sign_in.open {
        lines.push(("sign in on the page that opens. this goes on by itself after.".into(), quiet));
        lines.push((last.to_owned(), theme.style(Token::Faint)));
        lines.push((String::new(), quiet));
        lines.push(("esc to call it off".into(), theme.style(Token::Faint)));
    } else {
        lines.push(("a browser opens with nothing of yours in it, you sign in there,".into(), quiet));
        lines.push(("and the session is kept on this computer, locked to your account on it.".into(), quiet));
        lines.push((String::new(), quiet));
        lines.push((" \u{23ce} open the browser ".into(), theme.on(Token::Bg, Token::Accent).add_modifier(Modifier::BOLD)));
    }
    let room = area.width.saturating_sub(2) as usize;
    let lines: Vec<Vec<Span>> = lines.into_iter().flat_map(|(text, style)| crate::markup::wrap(&[(text, style)], room.max(4), true)).collect();
    let top = area.y + area.height.saturating_sub(lines.len() as u16) / 2;
    let count = lines.len();
    for (at, line) in lines.iter().enumerate() {
        let wide = paint::width_of(line) as u16;
        let place = Rect { x: area.x + area.width.saturating_sub(wide) / 2, y: top + at as u16, width: wide, height: 1 };
        if place.y >= area.bottom() {
            break;
        }
        paint::write(buf, place.x, place.y, area.right(), line);
        if at + 1 == count && !sign_in.open {
            app.mark(place, Hit::SignIn);
        }
    }
}

/// A terminal that will not take the paper gets it painted, or the ink on it
/// could not be read.
fn painted(buf: &mut Buffer, app: &App) {
    for cell in &mut buf.content {
        if cell.bg == Color::Reset {
            cell.bg = app.theme.paper();
        }
        if cell.fg == Color::Reset {
            cell.fg = app.theme.color(Token::Text);
        }
    }
}

/// The look's scene, wherever the screen has nothing to say and softly behind
/// what was said.
fn scene(buf: &mut Buffer, app: &App, area: Rect, plan: Plan) {
    if !app.theme.scenery {
        return;
    }
    let now = app.motion.seconds();
    scenery::gleam(buf, &app.theme, area, now);
    // a look that is put on comes up out of its paper
    let shown = app.motion.enter(&format!("scene:{}", app.theme.look().name()), 1100.0);
    let talk = if plan.main.width > 0 { plan.main } else { plan.thread };
    let page = Rect { y: talk.y + 2, height: talk.height.saturating_sub(8), ..talk };
    let below = Rect { y: plan.card.y, height: area.bottom() - 1 - plan.card.y, ..area };
    let clock = app.motion.on().then_some(now);
    app.world.borrow_mut().draw(buf, &app.theme, below, page, now, shown, clock);
}

/// An upright in the card, joined to its edges.
fn divide(buf: &mut Buffer, app: &App, card: Rect, x: u16) {
    if x <= card.x || x + 1 >= card.right() {
        return;
    }
    let color = app.theme.color(Token::Border);
    let (top, bottom) = match app.theme.look().recipe().stroke {
        Stroke::Double => ("\u{2564}", "\u{2567}"),
        Stroke::Inlay | Stroke::Brush => ("\u{252f}", "\u{2537}"),
        _ => ("\u{252c}", "\u{2534}"),
    };
    buf[(x, card.y)].set_symbol(top);
    buf[(x, card.bottom() - 1)].set_symbol(bottom);
    for y in card.y + 1..card.bottom() - 1 {
        buf[(x, y)].set_symbol(paint::upright()).set_fg(color);
    }
}

/// The bar across the top: where to jump from, and what the room is wearing.
fn top(buf: &mut Buffer, app: &App, area: Rect) {
    if area.height == 0 {
        return;
    }
    let theme = &app.theme;
    let wide = (area.width / 2).clamp(28, 64);
    let field = Rect { x: area.x + (area.width - wide) / 2, width: wide, ..area };
    let ground = theme.wash(theme.color(Token::Accent), theme.color(Token::Faint), 0.16);
    paint::fill(buf, field, ground);
    let key = "ctrl k ";
    let end = field.right() - key.len() as u16;
    let on = |token| theme.style(token).bg(ground);
    let said = fit(&format!(" Jump to\u{2026} in {}", app.team), (end - field.x) as usize);
    paint::write(buf, field.x, area.y, end, &[Span::styled(said, on(Token::Muted))]);
    paint::write(buf, end, area.y, field.right(), &[Span::styled(key, on(Token::Faint))]);
    app.mark(field, Hit::Switcher);

    let recipe = theme.look().recipe();
    let mark = [
        Span::styled(format!("{} ", recipe.mark), theme.style(Token::Accent)),
        Span::styled(format!("{} ", recipe.name), theme.style(Token::Muted)),
    ];
    let wide = paint::width_of(&mark) as u16;
    if field.right() + wide < area.right() {
        let at = Rect { x: area.right() - wide, width: wide, ..area };
        paint::write(buf, at.x, at.y, at.right(), &mark);
        app.mark(at, Hit::Themes);
    }
}

/// The rail: the workspace, the three places, and at its foot the theme and us.
fn rail(buf: &mut Buffer, app: &App, area: Rect) {
    if area.width == 0 || area.height < 5 {
        return;
    }
    let theme = &app.theme;
    let centre = |buf: &mut Buffer, y: u16, text: &str, style: Style| {
        let x = area.x + area.width.saturating_sub(width(text) as u16) / 2;
        paint::write(buf, x, y, area.right(), &[Span::styled(text.to_owned(), style)]);
    };
    // three rows of six is a square, with a middle for the letters to be in
    let tile = Rect { x: area.x + 2, y: area.y, width: 6, height: 3 };
    paint::fill(buf, tile, theme.color(Token::Accent));
    let letters: String = initials(&app.team);
    centre(buf, tile.y + 1, &letters, theme.on(Token::Bg, Token::Accent).add_modifier(Modifier::BOLD));

    let foot = area.bottom().saturating_sub(6);
    app.mark(tile, Hit::More);
    let others = app.waiting_elsewhere();
    if others.mention > 0 || others.unread {
        // on the corner of this workspace: it is another one that wants something
        let mark = if others.mention > 0 { pill(app, others.mention) } else { Span::styled(" \u{25cf} ", theme.style(Token::Danger)) };
        let at = Rect { x: tile.right() - 1, y: tile.y, width: width(&mark.content) as u16, height: 1 };
        paint::write(buf, at.x, at.y, area.right(), &[mark]);
        app.mark(at, Hit::Teams);
    }
    let more = area.y + 4 + Tab::ALL.len() as u16 * 3;
    if more + 2 <= foot {
        centre(buf, more, "  \u{2026}  ", theme.style(Token::Muted));
        centre(buf, more + 1, "More", theme.style(Token::Muted));
        app.mark(Rect { y: more, height: 2, ..area }, Hit::More);
    }
    for (at, tab) in Tab::ALL.into_iter().enumerate() {
        let y = area.y + 4 + at as u16 * 3;
        if y + 2 > foot {
            break;
        }
        let here = tab == app.tab;
        let icon = match tab {
            Tab::Home => "\u{2302}",
            Tab::Dms => "@",
            Tab::Activity => "\u{25d4}",
        };
        let style = if here {
            theme.bold(Token::TextStrong).bg(theme.lit())
        } else {
            theme.style(Token::Muted)
        };
        centre(buf, y, &format!("  {icon}  "), style);
        centre(buf, y + 1, tab.name(), if here { theme.bold(Token::TextStrong) } else { theme.style(Token::Muted) });
        let mentions = app.mention_total();
        if tab == Tab::Activity && mentions > 0 {
            let pill = pill(app, mentions);
            paint::write(buf, area.x + 6, y, area.right(), &[pill]);
        }
        app.mark(Rect { y, height: 2, ..area }, Hit::Tab(tab));
    }

    if area.height >= 20 {
        centre(buf, foot, theme.look().recipe().mark, theme.style(Token::Accent));
        centre(buf, foot + 1, "Theme", theme.style(Token::Muted));
        app.mark(Rect { y: foot, height: 2, ..area }, Hit::Themes);
        if !app.me.is_empty() {
            talk::avatar(buf, app, area.x + 3, foot + 3, &app.me);
            app.mark(Rect { y: foot + 3, height: 2, ..area }, Hit::Me);
        }
    }
}

fn initials(name: &str) -> String {
    let words: Vec<&str> = name.split(|c: char| !c.is_alphanumeric()).filter(|word| !word.is_empty()).collect();
    let letters: String = match words.as_slice() {
        [] => "?".into(),
        [one] => one.chars().take(2).collect(),
        [one, two, ..] => one.chars().take(1).chain(two.chars().take(1)).collect(),
    };
    letters.to_uppercase()
}

/// A count of things meant for us.
fn pill(app: &App, count: u32) -> Span<'static> {
    let text = if count > 99 { " 99+ ".to_owned() } else { format!(" {count} ") };
    Span::styled(text, app.theme.on(Token::Bg, Token::Danger).add_modifier(Modifier::BOLD))
}

fn status(buf: &mut Buffer, app: &App, area: Rect) {
    let theme = &app.theme;
    let (mark, token, word) = match app.state {
        SessionState::Live => ("\u{25cf}", Token::Ok, ""),
        SessionState::Connecting => ("\u{25cc}", Token::Warn, "connecting to "),
        SessionState::Reconnecting => ("\u{25cc}", Token::Warn, "reconnecting to "),
        SessionState::Expired => ("!", Token::Danger, "session expired: "),
        SessionState::Dead => ("!", Token::Danger, "disconnected from "),
    };
    let mut left = vec![
        Span::styled(format!(" {mark} "), theme.style(token)),
        Span::styled(format!("{word}{}", app.team), theme.style(Token::Muted)),
    ];
    let unread = app.unread_total();
    if unread > 0 {
        left.push(Span::styled(format!("  {unread} unread"), theme.style(Token::Faint)));
    }
    if app.snooze > chrono::Utc::now().timestamp() {
        left.push(Span::styled(format!("  quiet until {}", crate::when::clock(app.snooze)), theme.style(Token::Faint)));
    }
    if !app.status.is_empty() {
        let line = app.status.lines().next().unwrap_or("");
        left.push(Span::styled(format!("   {}", fit(line, area.width as usize)), theme.style(Token::Text)));
    }
    let hints = match app.focus {
        _ if app.overlay.is_some() => "esc close",
        _ if app.sign_in.is_some() => "\u{23ce} sign in  ctrl+q quit",
        _ if app.complete.is_some() => "\u{2191}\u{2193} move  tab take it  esc no",
        Focus::Sidebar => "j/k move  \u{23ce} open  . menu  esc back",
        Focus::Main | Focus::Replies => "t thread  r react  . menu  i write",
        Focus::Composer => "esc messages  ctrl+k jump  ctrl+p more  f1 keys",
    };
    let right = paint::keys(theme, hints);
    let from = area.right().saturating_sub(paint::width_of(&right) as u16 + 1);
    let used = paint::width_of(&left) as u16;
    let end = if area.x + used + 2 <= from { from } else { area.right() };
    paint::write(buf, area.x, area.y, end, &left);
    if end == from {
        paint::write(buf, from, area.y, area.right(), &right);
    }
}

#[cfg(test)]
mod tests;
