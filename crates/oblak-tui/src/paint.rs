//! Paint: colour arithmetic, slabs of colour, and lists.
//!
//! What lies behind the words is the terminal's own background, and only a panel is
//! filled: the row the keys are on, a nameplate, the box that is typed in, a popup. A
//! field is a slab whose top and bottom edges are half a cell tall. Everything that knows
//! how to do that to a buffer is here.

use std::sync::LazyLock;

use ratatui::buffer::{Buffer, Cell, CellDiffOption};
use ratatui::layout::Rect;
use ratatui::style::{Color, Style};
use ratatui::text::Span;

use crate::looks::Stroke;
use crate::theme::{Theme, Token};
use crate::text::width as cell_width;

/// the two terminals every word that is not on a panel has to be read on
pub const BLACK: Color = Color::Rgb(0, 0, 0);
pub const GREY: Color = Color::Rgb(0x80, 0x80, 0x80);

/// what words fade out towards when there is no telling what is behind them
const AWAY: Color = Color::Rgb(0x4a, 0x50, 0x60);

fn rgb(color: Color) -> Option<(u8, u8, u8)> {
    match color {
        Color::Rgb(r, g, b) => Some((r, g, b)),
        _ => None,
    }
}

/// a colour part way between two others. a colour the terminal names itself has no
/// numbers to mix, so it changes over at the half way point
pub fn mix(from: Color, to: Color, share: f32) -> Color {
    let share = share.clamp(0.0, 1.0);
    match (rgb(from), rgb(to)) {
        (Some(a), Some(b)) => {
            let one = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * share).round() as u8;
            Color::Rgb(one(a.0, b.0), one(a.1, b.1), one(a.2, b.2))
        }
        _ if share < 0.5 => from,
        _ => to,
    }
}

fn luminance((r, g, b): (u8, u8, u8)) -> f32 {
    // asked for several times for every cell of every frame, and a power is slow
    static LIGHT: LazyLock<[f32; 256]> = LazyLock::new(|| {
        std::array::from_fn(|v| {
            let v = v as f32 / 255.0;
            if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
        })
    });
    let one = |v: u8| LIGHT[usize::from(v)];
    0.2126 * one(r) + 0.7152 * one(g) + 0.0722 * one(b)
}

/// how far apart two colours are for reading, one to twenty one
pub fn contrast(a: Color, b: Color) -> f32 {
    let (Some(a), Some(b)) = (rgb(a), rgb(b)) else {
        return 21.0;
    };
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// a colour somebody else chose, moved toward the text colour until it can be read
///
/// a role colour is picked on discord's own background by a person who has never seen
/// this one, and navy on pine is a name nobody can read
pub fn legible(color: Color, on: Color, text: Color) -> Color {
    until(color, on, text, 2.5, 8)
}

/// the same for a quiet word: a heading, or the name of somebody who is out. there is less
/// to it than to a name in the conversation, so it is held to what the quiet tokens are, and
/// goes there in small steps so it is moved no further and keeps what it can of its hue
pub fn quiet(color: Color, on: Color, text: Color) -> Color {
    until(color, on, text, 3.0, 40)
}

fn until(color: Color, on: Color, text: Color, grey: f32, steps: u8) -> Color {
    // the terminal's own background could be anything, so black and grey stand in for it
    let reads = |color: Color| match rgb(on) {
        Some(_) => contrast(color, on) >= 4.5,
        None => contrast(color, BLACK) >= 4.5 && contrast(color, GREY) >= grey,
    };
    let mut out = color;
    for step in 1..=steps {
        if reads(out) {
            break;
        }
        out = mix(color, text, f32::from(step) / f32::from(steps));
    }
    out
}

fn wide(cell: &Cell) -> bool {
    // nothing of one or two bytes takes two cells, and nearly every cell is that
    cell.symbol().len() > 2 && cell_width(cell.symbol()) > 1
}

/// the two letters a country's flag is made of
fn land(symbol: &str) -> Option<[char; 2]> {
    let letter = |c: char| (c as u32).checked_sub(0x1f1e6).filter(|n| *n < 26).map(|n| (b'A' + n as u8) as char);
    let mut letters = symbol.chars().map(letter);
    match (letters.next(), letters.next(), letters.next()) {
        (Some(Some(a)), Some(Some(b)), None) => Some([a, b]),
        _ => None,
    }
}

/// whether a cell is the second half of the glyph before it
pub fn tail(buf: &Buffer, x: u16, y: u16) -> bool {
    x > buf.area.left() && wide(&buf[(x - 1, y)])
}

/// the last thing done to a frame: the second half of every wide glyph is given the first
/// half's ground and is never sent to the terminal by itself
///
/// a terminal that is told to print a space there rubs out half of an emoji
pub fn seal(buf: &mut Buffer) {
    for y in buf.area.top()..buf.area.bottom() {
        let mut x = buf.area.left();
        while x < buf.area.right() {
            if !wide(&buf[(x, y)]) {
                x += 1;
                continue;
            }
            if x + 1 >= buf.area.right() {
                buf[(x, y)].set_symbol(" ");
                break;
            }
            let (fg, bg) = (buf[(x, y)].fg, buf[(x, y)].bg);
            // windows has no pictures of flags, only their letters, and its older console
            // gives each of those two cells and writes over what comes next
            if cfg!(windows) && let Some([a, b]) = land(buf[(x, y)].symbol()) {
                buf[(x, y)].set_char(a);
                let after = &mut buf[(x + 1, y)];
                after.reset();
                after.set_char(b).set_fg(fg).set_bg(bg);
                x += 2;
                continue;
            }
            let after = &mut buf[(x + 1, y)];
            after.reset();
            after.set_fg(fg).set_bg(bg).set_diff_option(CellDiffOption::Skip);
            x += 2;
        }
    }
}

/// fill a rectangle with a tone, taking whatever was drawn there with it
pub fn fill(buf: &mut Buffer, area: Rect, color: Color) {
    let area = area.intersection(buf.area);
    for y in area.top()..area.bottom() {
        // half of a glyph that is two cells wide is no glyph
        if area.width > 0 && tail(buf, area.x, y) {
            buf[(area.x - 1, y)].set_symbol(" ");
        }
        for x in area.left()..area.right() {
            let cell = &mut buf[(x, y)];
            cell.reset();
            cell.set_bg(color);
        }
    }
}

/// change the tone under a rectangle and leave what is written on it
pub fn tint(buf: &mut Buffer, area: Rect, color: Color) {
    let area = area.intersection(buf.area);
    buf.set_style(area, Style::default().bg(color));
}

/// the glyphs one hand draws with: along, down, and the four corners
fn hand(stroke: Stroke, at: u16) -> (&'static str, &'static str, [&'static str; 4]) {
    const ROUND: [&str; 4] = ["\u{256d}", "\u{256e}", "\u{2570}", "\u{256f}"];
    match stroke {
        Stroke::Plain => ("\u{2500}", "\u{2502}", ROUND),
        Stroke::Stitch => ("\u{254d}", "\u{254f}", ROUND),
        Stroke::Inlay => ("\u{2501}", "\u{2503}", ["\u{25c6}"; 4]),
        Stroke::Double => ("\u{2550}", "\u{2551}", ["\u{2554}", "\u{2557}", "\u{255a}", "\u{255d}"]),
        // the brush presses for a few cells and lifts for a couple
        Stroke::Brush => (if at % 9 < 6 { "\u{2501}" } else { "\u{2500}" }, "\u{2502}", ROUND),
        Stroke::Dash => ("\u{2504}", "\u{2506}", ROUND),
        Stroke::Dots => ("\u{2508}", "\u{250a}", ["\u{2218}"; 4]),
        Stroke::Seam => (
            ["\u{2500}", "\u{2500}", "\u{2501}", "\u{2500}", "\u{254c}"][usize::from(at * 7 % 11 % 5)],
            "\u{2503}",
            ["\u{2727}"; 4],
        ),
    }
}

/// the upright between two panes. it is the same quiet line in every look: the hand is for
/// cards, and a divider is only there to say where one thing stops
pub fn upright() -> &'static str {
    "\u{2502}"
}

/// a line round a rectangle in the look's hand, its colour washing gently along it
pub fn outline(buf: &mut Buffer, theme: &Theme, area: Rect, color: Color) {
    let area = area.intersection(buf.area);
    if area.width < 2 || area.height < 2 {
        return;
    }
    let stroke = theme.look().recipe().stroke;
    let wash = |x: u16, y: u16| mix(color, theme.pigment(f32::from(x + y) / 70.0), 0.2);
    let (right, bottom) = (area.right() - 1, area.bottom() - 1);
    let mut put = |x: u16, y: u16, glyph: &str| {
        buf[(x, y)].set_symbol(glyph).set_fg(wash(x, y));
    };
    for x in area.x + 1..right {
        put(x, area.y, hand(stroke, x).0);
        put(x, bottom, hand(stroke, x + 4).0);
    }
    for y in area.y + 1..bottom {
        put(area.x, y, hand(stroke, y).1);
        put(right, y, hand(stroke, y).1);
    }
    let corners = hand(stroke, 0).2;
    put(area.x, area.y, corners[0]);
    put(right, area.y, corners[1]);
    put(area.x, bottom, corners[2]);
    put(right, bottom, corners[3]);
}

/// a plain border already drawn round a rectangle, put into the look's hand. only the glyphs change: the
/// colours are the palette's, which a terminal of 256 colours can draw, and a title keeps its place
pub fn restroke(buf: &mut Buffer, theme: &Theme, area: Rect) {
    let area = area.intersection(buf.area);
    if area.width < 2 || area.height < 2 {
        return;
    }
    let stroke = theme.look().recipe().stroke;
    let corners = hand(stroke, 0).2;
    let (right, bottom) = (area.right() - 1, area.bottom() - 1);
    for y in area.y..=bottom {
        for x in area.x..=right {
            if x != area.x && x != right && y != area.y && y != bottom {
                continue;
            }
            let glyph = match buf[(x, y)].symbol() {
                "\u{2500}" => hand(stroke, x).0,
                "\u{2502}" => hand(stroke, y).1,
                "\u{250c}" => corners[0],
                "\u{2510}" => corners[1],
                "\u{2514}" => corners[2],
                "\u{2518}" => corners[3],
                _ => continue,
            };
            buf[(x, y)].set_symbol(glyph);
        }
    }
}

/// a line across a card at `y`, joined to its sides, and what is under it edged in the same
/// colour: a part of the card that is for something else than the rest of it
pub fn shelf(buf: &mut Buffer, theme: &Theme, card: Rect, y: u16, color: Color) {
    let stroke = theme.look().recipe().stroke;
    let (left, right) = match stroke {
        Stroke::Double => ("\u{2560}", "\u{2563}"),
        Stroke::Inlay | Stroke::Seam => ("\u{2523}", "\u{252b}"),
        _ => ("\u{251c}", "\u{2524}"),
    };
    outline(buf, theme, Rect { y, height: card.bottom() - y, ..card }, color);
    buf[(card.x, y)].set_symbol(left);
    buf[(card.right() - 1, y)].set_symbol(right);
}

/// a card: what was there is cleared away, and a line drawn round it
///
/// its cells are marked as its own, so the scenery stays outside it and is not behind its words
pub fn frame(buf: &mut Buffer, theme: &Theme, area: Rect, color: Color) {
    let area = area.intersection(buf.area);
    fill(buf, area, theme.color(Token::Overlay));
    for y in area.top()..area.bottom() {
        for x in area.left()..area.right() {
            let cell = &mut buf[(x, y)];
            cell.set_fg(Color::Indexed(0));
            cell.underline_color = Color::Indexed(0);
        }
    }
    outline(buf, theme, area, color);
}

/// draw everything in a rectangle nearer to one colour, as if seen through a veil of it
///
/// the terminal's own background has no numbers to mix with. a veil of it takes the words
/// toward a slate instead, and a cell that shows it is never given a fill
pub fn veil(buf: &mut Buffer, area: Rect, color: Color, share: f32) {
    if share <= 0.0 {
        return;
    }
    let area = area.intersection(buf.area);
    let color = if rgb(color).is_some() { color } else { AWAY };
    let through = |from: Color| if rgb(from).is_some() { mix(from, color, share) } else { from };
    for y in area.top()..area.bottom() {
        for x in area.left()..area.right() {
            let cell = &mut buf[(x, y)];
            cell.fg = through(cell.fg);
            cell.bg = through(cell.bg);
        }
    }
}

/// write spans from a point, stopping at `end`. returns the column after the last one
pub fn write(buf: &mut Buffer, x: u16, y: u16, end: u16, spans: &[Span]) -> u16 {
    let mut x = x;
    if y < buf.area.top() || y >= buf.area.bottom() {
        return x;
    }
    let end = end.min(buf.area.right());
    for span in spans {
        if x >= end {
            break;
        }
        x = buf.set_span(x, y, span, end - x).0;
    }
    x
}

/// how many cells a run of spans takes
pub fn width_of(spans: &[Span]) -> usize {
    spans.iter().map(|span| cell_width(&span.content)).sum()
}

/// where a list is scrolled to
///
/// it stays where it `was` until the cursor comes within two rows of its edge, and then
/// moves by as much as it takes to keep those two in sight. so a key press moves the
/// cursor or the list and never both, and there is always something to see past the
/// cursor. a list seen for the first time has the cursor in the middle of it
pub fn window(was: Option<usize>, selected: usize, total: usize, rows: usize) -> usize {
    if total <= rows {
        return 0;
    }
    let most = total - rows;
    let Some(was) = was else {
        return selected.saturating_sub(rows / 2).min(most);
    };
    let margin = 2.min(rows.saturating_sub(1) / 2);
    let lowest = (selected + margin + 1).saturating_sub(rows);
    let highest = selected.saturating_sub(margin);
    was.clamp(lowest.min(highest), highest).min(most)
}

/// the tone of a row that is open or picked while the keys are somewhere else: a step
/// lighter than whatever plane it lies on, or a tone of its own on the bare terminal
pub fn raised(theme: &Theme, plane: Color) -> Color {
    if rgb(plane).is_none() {
        return theme.color(Token::SurfaceAlt);
    }
    mix(plane, theme.color(Token::TextStrong), 0.15)
}

/// a thin line along a row, up to `end`
pub fn rule(buf: &mut Buffer, theme: &Theme, x: u16, y: u16, end: u16) {
    let color = theme.color(Token::Border);
    for at in x..end.min(buf.area.right()) {
        write(buf, at, y, end, &[Span::styled("\u{2500}", Style::default().fg(color))]);
    }
}

/// what the thumb of a long list is drawn with
pub const THUMB: &str = "\u{2503}";

/// how far down a long list the window is, on the edge of the list
pub fn thumb(buf: &mut Buffer, theme: &Theme, area: Rect, offset: usize, total: usize, moved: f32) {
    let height = area.height as usize;
    if total <= height || height < 3 {
        return;
    }
    let tall = (height * height / total).max(1);
    let at = offset * (height - tall) / (total - height);
    // it says how far down the list is to somebody who looks for it, and nothing to anybody
    // else. it is bright while the list is going by, which is when it is looked for
    let color = mix(theme.paper(), theme.color(Token::BorderFocus), 0.5);
    let color = mix(color, theme.color(Token::Accent), moved);
    for row in at..at + tall {
        buf[(area.right() - 1, area.y + row as u16)]
            .set_symbol(THUMB)
            .set_fg(color);
    }
}

/// a run of keys and what they do, the keys brighter than the words
///
/// the hints are written as sentences, `j/k scroll  i type`, with two spaces between
/// one and the next, so they can be read back and searched as words
pub fn keys(theme: &Theme, text: &str) -> Vec<Span<'static>> {
    let mut out = Vec::new();
    for (index, hint) in text.split("  ").filter(|hint| !hint.is_empty()).enumerate() {
        if index > 0 {
            out.push(Span::raw("  "));
        }
        let hint = hint.trim();
        match hint.split_once(' ') {
            Some((key, rest)) => {
                out.push(Span::styled(key.to_owned(), theme.style(Token::Text)));
                out.push(Span::styled(format!(" {rest}"), theme.style(Token::Faint)));
            }
            None => out.push(Span::styled(hint.to_owned(), theme.style(Token::Faint))),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_flag_is_its_letters_and_nothing_else_is() {
        assert_eq!(land("\u{1f1f5}\u{1f1f9}"), Some(['P', 'T']));
        for other in ["\u{1f389}", "\u{1f1f5}", "PT", "", "\u{1f3f4}\u{e0067}"] {
            assert_eq!(land(other), None, "{other:?}");
        }
    }

    #[test]
    fn a_mix_starts_at_one_colour_and_ends_at_the_other() {
        let (a, b) = (Color::Rgb(0, 100, 200), Color::Rgb(100, 0, 200));
        assert_eq!(mix(a, b, 0.0), a);
        assert_eq!(mix(a, b, 1.0), b);
        assert_eq!(mix(a, b, 0.5), Color::Rgb(50, 50, 200));
        // a colour with no numbers changes over rather than turning into something else
        assert_eq!(mix(Color::Red, a, 0.2), Color::Red);
        assert_eq!(mix(Color::Red, a, 0.8), a);
    }

    #[test]
    fn a_role_colour_nobody_could_read_is_moved_until_they_can() {
        let plane = crate::looks::Look::Koi.color(Token::Bg);
        let text = crate::looks::Look::Koi.color(Token::TextStrong);
        for role in [Color::Rgb(0, 0, 90), Color::Rgb(20, 40, 30), Color::Rgb(120, 0, 0)] {
            assert!(contrast(role, plane) < 4.5);
            assert!(contrast(legible(role, plane, text), plane) >= 4.5, "{role:?}");
        }
        // on the bare terminal it has to read on a black one and on a grey one
        for role in [Color::Rgb(0, 0, 90), Color::Rgb(120, 0, 0), Color::Rgb(90, 90, 90)] {
            let moved = legible(role, Color::Reset, text);
            assert!(contrast(moved, BLACK) >= 4.5 && contrast(moved, GREY) >= 2.5, "{role:?}");
        }
        // and one that already reads is left exactly as it was chosen
        let fine = Color::Rgb(0xf0, 0xc0, 0x60);
        assert_eq!(legible(fine, plane, text), fine);
    }

    #[test]
    fn a_veil_never_fills_the_bare_terminal() {
        let area = Rect::new(0, 0, 2, 1);
        let mut buf = Buffer::empty(area);
        buf[(0, 0)].set_symbol("a").set_fg(Color::Rgb(200, 200, 200));
        for color in [Color::Reset, Color::Rgb(1, 2, 3)] {
            veil(&mut buf, area, color, 0.9);
            assert!((0..2).all(|x| buf[(x, 0)].bg == Color::Reset));
            assert!(rgb(buf[(0, 0)].fg).is_some());
        }
    }

    #[test]
    fn a_list_stays_still_until_the_cursor_nears_its_edge() {
        // forty rows in ten, seen from the top
        let mut at = 0;
        for selected in 0..8 {
            at = window(Some(at), selected, 40, 10);
            assert_eq!(at, 0, "the list moved under a cursor on row {selected}");
        }
        at = window(Some(at), 8, 40, 10);
        assert_eq!(at, 1);
        // and turning round moves the cursor back up through it, not the list
        for selected in (3..8).rev() {
            assert_eq!(window(Some(at), selected, 40, 10), 1);
        }
        assert_eq!(window(Some(at), 2, 40, 10), 0);
    }

    #[test]
    fn a_window_keeps_the_cursor_in_it() {
        for total in [3usize, 10, 40] {
            for rows in [1usize, 5, 12] {
                for selected in 0..total {
                    for was in [None, Some(0), Some(selected), Some(total)] {
                        let from = window(was, selected, total, rows);
                        assert!(
                            selected >= from && selected < from + rows,
                            "{was:?} {selected} {total} {rows}"
                        );
                    }
                }
            }
        }
    }
}
