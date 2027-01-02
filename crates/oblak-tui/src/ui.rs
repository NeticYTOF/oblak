//! The frame. Everything here is drawn from `App`; nothing here fetches or
//! decodes, and only messages that are on screen are laid out.
//!
//! The shape is Slack's in a browser: a bar to jump from, a rail of places, and
//! one card with the sidebar, the conversation and a thread in it. What it is
//! made of is the look's: its paper, its inks, the hand its lines are drawn in,
//! and its scenery, which goes on wherever nothing is written.
//!
//! `panes` has what opens over that, and the plain frame a very small window gets.

mod card;
pub mod panes;
mod side;
mod talk;
mod write;

use crate::app::{App, Focus, Hit, OverlayKind, Tab};
use crate::looks::Stroke;
use crate::paint;
use crate::palette::{self, Depth};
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
    /// `side` and `share` are the widths that were set by hand: the sidebar in columns, and the
    /// thread as a part of a hundred of what is left.
    fn of(area: Rect, sidebar: bool, thread: bool, side: Option<u16>, share: u16) -> Self {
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
            wide => side.map_or(if wide < 100 { 22 } else { 30 }, |set| set.min(wide / 2)),
        };
        let left = if side == 0 { 0 } else { side + 1 };
        let rest = Rect { x: inner.x + left.min(inner.width), width: inner.width.saturating_sub(left), ..inner };
        let (main, thread) = match rest.width {
            _ if !thread => (rest, Rect::ZERO),
            // no room beside it, so it goes over it
            0..78 => (Rect::ZERO, rest),
            wide => {
                let pane = (wide * share / 100).clamp(32, wide - 40);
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

/// The frame, in the look's own colours.
pub fn draw(f: &mut Frame, app: &App) {
    palette::during(&app.theme, || frame(f, app));
}

fn frame(f: &mut Frame, app: &App) {
    app.motion.begin();
    app.hits.borrow_mut().clear();
    let area = f.area();
    let mut caret = None;
    if area.width < 32 || area.height < 10 {
        // no room for a card with things in it, so the parts go one under the other
        panes::draw(f, app);
    } else {
        // what there is instead of a conversation, while there can be none
        let instead = match app.state {
            _ if app.team_id.is_empty() && app.rows.is_empty() => Some(panes::draw_first_run as fn(&mut Frame, Rect, &App)),
            SessionState::Expired => Some(panes::draw_expired as _),
            SessionState::Dead => Some(panes::draw_dead as _),
            _ => None,
        };
        let thread = app.thread_open && instead.is_none();
        let plan = Plan::of(area, app.focus == Focus::Sidebar, thread, app.sidebar_set(), app.thread_pct());
        let taken = instead.is_none() && panes::line_is_taken(app);
        let buf = f.buffer_mut();
        top(buf, app, plan.top);
        rail(buf, app, plan.rail);
        paint::outline(buf, &app.theme, plan.card, app.theme.color(Token::Border));
        if plan.side.width > 0 {
            side::draw(buf, app, plan.side);
            divide(buf, app, plan.card, plan.side.right());
        }
        if let Some(instead) = instead {
            instead(f, plan.main, app);
        } else {
            let buf = f.buffer_mut();
            if plan.main.width >= 10 && !app.search_open {
                caret = talk::channel(buf, app, plan.main, taken);
            }
            if plan.thread.width >= 10 {
                if plan.main.width > 0 {
                    divide(buf, app, plan.card, plan.thread.x - 1);
                }
                caret = talk::thread(buf, app, plan.thread, taken).or(caret);
            }
            let page = if plan.main.width >= 10 { plan.main } else { plan.thread };
            if app.search_open && page.height > 5 {
                // the answer to a search takes the place of the conversation (10.8)
                panes::draw_header(f, Rect { height: 1, ..page }, app, false);
                panes::draw_search(f, Rect { y: page.y + 2, height: page.height - 2, ..page }, app);
                paint::rule(f.buffer_mut(), &app.theme, page.x, page.y + 1, page.right());
            } else if taken && page.height > 3 {
                panes::draw_composer(f, Rect { y: page.bottom() - 3, height: 3, ..page }, app, false);
            }
        }
        let buf = f.buffer_mut();
        status(buf, app, plan.status);
        scene(buf, app, area, plan);

        // the room goes quiet behind a card, except behind the themes: there it is the room
        // that is being looked at
        let hush = |buf: &mut Buffer| {
            let share = app.motion.from("hush", 0.0, 1.0, 160.0);
            paint::veil(buf, area, app.theme.paper(), 0.5 * share);
        };
        if instead.is_none() && panes::is_open(app) {
            hush(buf);
            let room = Rect { y: plan.card.y, height: plan.card.height, ..area };
            app.mark(area, Hit::Nothing);
            panes::over_it(f, room, app);
            caret = None;
        }
        if let Some(open) = &app.overlay {
            let buf = f.buffer_mut();
            if open.kind != OverlayKind::Themes {
                hush(buf);
            }
            caret = card::draw(buf, app, open, area);
        }
    }
    let buf = f.buffer_mut();
    if app.theme.fill {
        painted(buf, app);
    }
    if palette::depth() != Depth::True {
        for cell in &mut buf.content {
            (cell.fg, cell.bg) = (palette::fit(cell.fg), palette::fit(cell.bg));
        }
    }
    paint::seal(buf);
    if let Some(at) = caret {
        f.set_cursor_position(at);
    }
    app.motion.finish();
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
        centre(buf, more + 1, "Keys", theme.style(Token::Muted));
        app.mark(Rect { y: more, height: 2, ..area }, Hit::More);
    }
    for (at, tab) in Tab::ALL.into_iter().enumerate() {
        let y = area.y + 4 + at as u16 * 3;
        if y + 2 > foot {
            break;
        }
        let here = match tab {
            Tab::Activity => app.activity_open,
            tab => tab == app.tab && !app.activity_open,
        };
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
        if !app.my_id().is_empty() {
            talk::avatar(buf, app, area.x + 3, foot + 3, app.my_id());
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

/// What the session is doing, what was last done, and the keys that do something from here.
fn status(buf: &mut Buffer, app: &App, area: Rect) {
    let theme = &app.theme;
    let (mark, token, word) = match app.state {
        SessionState::Live => ("\u{25cf}", Token::Ok, ""),
        SessionState::Connecting => ("\u{25cc}", Token::Warn, "connecting to "),
        SessionState::Reconnecting => ("\u{25cc}", Token::Warn, "reconnecting to "),
        SessionState::Offline => ("!", Token::Warn, "no network: "),
        SessionState::Expired => ("!", Token::Danger, "session expired: "),
        SessionState::Dead => ("!", Token::Danger, "disconnected from "),
    };
    let quiet = |said: String| Span::styled(said, theme.style(Token::Faint));
    let mut left = vec![
        Span::styled(format!(" {mark} "), theme.style(token)),
        Span::styled(format!("{word}{}", app.team), theme.style(Token::Muted)),
    ];
    let unread = app.unread_total();
    if unread > 0 {
        left.push(quiet(format!("  {unread} unread")));
    }
    if app.dnd_on {
        left.push(quiet("  \u{25cc} dnd".into()));
    }
    if !app.status.is_empty() {
        let line = app.status.lines().next().unwrap_or("");
        left.push(Span::styled(format!("   {}", fit(line, area.width as usize)), theme.style(Token::Text)));
    }
    // what has just happened somewhere else takes the keys' place for its few seconds
    let right = match app.toast_live() {
        Some(toast) => {
            let said = fit(&format!(" {} ", toast.replace('\n', " ")), area.width as usize / 2);
            vec![Span::styled(said, theme.style(Token::TextStrong).bg(theme.lit()))]
        }
        None if app.overlay.is_some() => vec![quiet("esc close".into())],
        None if panes::is_open(app) || app.search_open => Vec::new(),
        None => vec![quiet(panes::pane_hint(app, area.width as usize / 2).trim().to_owned())],
    };
    let from = area.right().saturating_sub(paint::width_of(&right) as u16 + 1);
    let used = paint::width_of(&left) as u16;
    let fits = area.x + used + 2 <= from;
    // news is worth more than the end of a line, and the keys are not
    let end = if fits || app.toast_live().is_some() { from } else { area.right() };
    paint::write(buf, area.x, area.y, end.saturating_sub(1).max(area.x), &left);
    if end == from {
        paint::write(buf, from, area.y, area.right(), &right);
    }
}

#[cfg(test)]
mod tests;
