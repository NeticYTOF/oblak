//! The frame. Everything here is drawn from `App`; nothing here fetches, decodes
//! or allocates per row beyond building the line it draws.

use crate::app::{App, Focus, Presence, RowKind, SettingKind};
use crate::palette::{self, glyph};
use crate::text::{fit, pad};
use oblak_protocol::SessionState;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Paragraph};
use ratatui::Frame;

const RAIL_W: u16 = 3;
const SIDEBAR_W: u16 = App::SIDEBAR_DEFAULT_W;
const SIDEBAR_MIN_W: u16 = App::SIDEBAR_MIN_W;

pub fn draw(f: &mut Frame, app: &App) {
    // The motion clock turns over here and nowhere else. Until it did, the clock stood at nought
    // with motion on, so a look's scene was for ever about to arrive and only a still dump showed
    // it. The last frame is finished at the start of this one because this function returns early
    // in several places, and what nobody asked for last time is known by now either way.
    app.motion.finish();
    app.motion.begin();
    let area = f.area();
    if area.width < 20 || area.height < 6 {
        let p = Paragraph::new("oblak needs a bigger window")
            .style(Style::default().fg(palette::dim()).bg(palette::ground()));
        f.render_widget(p, area);
        return;
    }

    let [body, status] = Layout::vertical([Constraint::Min(0), Constraint::Length(1)]).areas(area);

    let sidebar_w = sidebar_width(area.width, app);
    let [rail, side, main] = Layout::horizontal([
        Constraint::Length(rail_width(area.width)),
        Constraint::Length(sidebar_w),
        Constraint::Min(0),
    ])
    .areas(body);

    // The look's scene: the paper wash over the whole window, then the pond and the koi behind
    // the conversation and under the composer. Everything drawn after this either fills its own
    // ground or lets the paper through, which is what leaves the scenery visible (his scene(),
    // with this layout's rects: the page is the conversation with no header or composer over it).
    // Only when a look is worn: the two built-in palettes have no scene, and a plain run, a
    // dump and a test keep the frames they have always had.
    if in_a_look(app) {
        let now = app.motion.seconds();
        let shown = app.motion.enter(&format!("scene:{}", app.theme.look().name()), 1100.0);
        let page = Rect { y: main.y + 2, height: main.height.saturating_sub(8), ..main };
        let below = Rect { y: body.y, height: area.bottom() - 1 - body.y, ..area };
        let clock = app.motion.on().then_some(now);
        let buf = f.buffer_mut();
        crate::scenery::gleam(buf, &app.theme, area, now);
        app.world.borrow_mut().draw(buf, &app.theme, below, page, now, shown, clock);
        // A terminal that cannot be asked for the look's paper has it painted into whatever the
        // scene left empty (review-log 688). It has to be after the scene and
        // not before: his scenery treats a cell whose background is Reset as a cell with nothing
        // in it, so painting the paper first made the whole window look spoken for and the pond
        // vanished. Asked of the palette rather than of the theme: it is the same colour, brought
        // down to what the terminal can draw, and the theme's own is always 24-bit.
        fill_paper(buf, area, app, palette::ground());
    }

    // Nothing stored yet: there is no workspace to draw, and a sidebar of nothing with a
    // spinner is the screen that leaves a person wondering whether it is broken. Say what
    // to do instead. Login is the sidecar's own command, by its own design.
    if app.team_id.is_empty() && app.rows.is_empty() {
        // This screen and the two below draw no rail and no sidebar, so the whole window is
        // filled and not only the pane the words are in.
        fill_paper(f.buffer_mut(), area, app, palette::ground());
        // with no rail and no sidebar beside it, the middle is the window's and not the pane's.
        draw_first_run(f, body, app);
        draw_status(f, status, app);
        return;
    }
    // 6's state table: an expired session takes the pane and says what to do. The client has no
    // login of its own - login is the sidecar's command - so the line names the command rather
    // than a key that could not work (review-log 518).
    if app.state == SessionState::Expired {
        fill_paper(f.buffer_mut(), area, app, palette::ground());
        draw_expired(f, main, app);
        draw_status(f, status, app);
        return;
    }
    // 10.1: a dead session says `couldn't reach slack. r to retry.` Until 611 the pane kept the
    // last screen and a status word, so a person could type into a session that was gone.
    if app.state == SessionState::Dead {
        fill_paper(f.buffer_mut(), area, app, palette::ground());
        draw_dead(f, main, app);
        draw_status(f, status, app);
        return;
    }
    draw_rail(f, rail, app);
    if sidebar_w > 0 {
        draw_sidebar(f, side, app);
        // The sidebar's own last column is its edge: 5.3 says the focused pane's edge is `accent`
        // and the others `line`, and this is the edge that can show whether the sidebar has the
        // keys (review-log 494). It is drawn inside the sidebar's width rather than in a column of
        // its own, because a new column moves every column in the list beside it - and the tests
        // that read a cell at a column are right to be reading a cell at a column.
        let edge = Rect::new(
            side.x + side.width.saturating_sub(1),
            side.y,
            1,
            side.height,
        );
        draw_edge(f, edge, app.focus == Focus::Sidebar);
    }
    draw_main(f, main, app, area.width < 40, area.width);
    draw_status(f, status, app);
}

/// whether this window draws what a look brings of its own: its scene and its line. both have to be asked,
/// because the palette is the whole process's and the scenery is this window's.
fn in_a_look(app: &App) -> bool {
    app.theme.scenery && palette::wearing_look()
}

/// fill what is bare, unless the terminal has been asked to be that colour itself: a painted cell is
/// solid, and would cover the background that was asked for. only a look is ever asked for, so the
/// two built-in palettes are always painted.
fn fill_paper(
    buf: &mut ratatui::buffer::Buffer,
    area: Rect,
    app: &App,
    colour: ratatui::style::Color,
) {
    if app.theme.fill || !palette::wearing_look() {
        fill_bare(buf, area, colour);
    }
}

/// Give a colour to every cell that still has the terminal's own background, and leave the rest.
/// What a look's scene has coloured is not bare, so this never paints over it.
fn fill_bare(buf: &mut ratatui::buffer::Buffer, area: Rect, colour: ratatui::style::Color) {
    let area = area.intersection(buf.area);
    for y in area.top()..area.bottom() {
        for x in area.left()..area.right() {
            if buf[(x, y)].bg == ratatui::style::Color::Reset {
                buf[(x, y)].set_bg(colour);
            }
        }
    }
}

/// empty a rectangle that something is about to be drawn over, down to the look's paper. ratatui's
/// `Clear` empties it to the terminal's own background, which is only the look's when the terminal
/// did as it was asked. flat, because what is drawn here is read on its own: the scene goes with the
/// rest of what was there.
fn clear_to_paper(f: &mut Frame, area: Rect) {
    crate::paint::fill(f.buffer_mut(), area, palette::ground());
}

/// carry a row's background on to the pane's edge. a line's own spans stop where its words do, so a
/// raised message with a reaction or a card under it had a ragged right side.
fn fill_band(lines: &mut [Line], width: usize, bg: ratatui::style::Color) {
    for line in lines {
        let used = line.width();
        if used < width {
            line.push_span(Span::styled(
                " ".repeat(width - used),
                Style::default().bg(bg),
            ));
        }
    }
}

/// `fill_band` for the lit rows of a list, found by the background their words end on. one call before
/// a list is drawn, so no list can stop its cursor where the words stop.
fn fill_picked(lines: &mut [Line], width: usize) {
    for line in lines {
        let ends_on = line.spans.last().and_then(|s| s.style.bg);
        if ends_on == Some(palette::raised()) {
            fill_band(std::slice::from_mut(line), width, palette::raised());
        }
    }
}

/// a row of a list in a box: the cursor's column, then the words. the lit row is `raised` with the block
/// in `accent`, in every list: four of them were a solid bar of `accent`, which is the loudest thing on
/// the screen and in a look the same ink as a mention.
fn list_row(here: bool, words: String) -> Line<'static> {
    let bg = if here {
        palette::raised()
    } else {
        palette::panel()
    };
    Line::from(vec![
        Span::styled(
            if here { glyph::FOCUS } else { " " },
            Style::default().fg(palette::accent()).bg(bg),
        ),
        Span::styled(words, Style::default().fg(palette::text()).bg(bg)),
    ])
}

/// a line in a box that is typed on, marked as the composer's is: what it asks for in `accent` while the
/// keys go there and in `dim` when they do not, the words in `text`, and the caret where the next one
/// lands. four boxes had three other ways to say it (review-log 718).
fn typed_line(mark: &str, typed: &str, typing: bool, width: usize) -> Line<'static> {
    let on = Style::default().bg(palette::panel());
    let (ink, caret) = if typing {
        (palette::accent(), "\u{258f}")
    } else {
        (palette::dim(), "")
    };
    // the caret is paid for first: a long line pushed it off the end of the box.
    let room = width.saturating_sub(crate::text::width(mark) + 1);
    Line::from(vec![
        Span::styled(mark.to_string(), on.fg(ink)),
        Span::styled(
            format!("{}{}", fit_tail(typed, room), caret),
            on.fg(palette::text()),
        ),
    ])
}

/// The first run: no workspace has been stored, so there is nothing to show and one thing to
/// do. The command is the sidecar's, verbatim, because it is the thing that works.
fn draw_first_run(f: &mut Frame, area: Rect, app: &App) {
    // 10.1: a login that found none says so, with the key that asks again. Before 613 the pane said
    // `no workspace stored yet` either way, which is the wrong sentence for someone who has just
    // signed in and has no workspace to show for it.
    if app.workspaces_answered && app.workspaces.is_empty() {
        let lines = vec![
            Line::from(Span::styled(
                " oblak",
                Style::default().fg(palette::text()).bg(palette::ground()),
            )),
            Line::from(""),
            Line::from(Span::styled(
                " no workspaces found",
                Style::default().fg(palette::dim()).bg(palette::ground()),
            )),
            Line::from(Span::styled(
                " run: oblak-sidecar.exe login",
                Style::default().fg(palette::accent()).bg(palette::ground()),
            )),
            Line::from(Span::styled(
                " ⏎ to try again",
                Style::default().fg(palette::faint()).bg(palette::ground()),
            )),
            Line::from(""),
            Line::from(Span::styled(
                " ctrl+q quits",
                Style::default().fg(palette::faint()).bg(palette::ground()),
            )),
        ];
        centre_lines(f, area, lines);
        return;
    }
    let lines = vec![
        Line::from(Span::styled(
            " oblak",
            Style::default().fg(palette::text()).bg(palette::ground()),
        )),
        Line::from(""),
        Line::from(Span::styled(
            " no workspace stored yet",
            Style::default().fg(palette::dim()).bg(palette::ground()),
        )),
        Line::from(""),
        Line::from(Span::styled(
            " run: oblak-sidecar.exe login",
            Style::default().fg(palette::accent()).bg(palette::ground()),
        )),
        // One line, wrapped by the paragraph to whatever the pane is: split by hand it broke at
        // seventy characters and then again at the pane's width, so a 58-column pane read
        // `it opens the` / `browser and keeps the session` (review-log 548).
        Line::from(Span::styled(
            " then start oblak again. signing in is the sidecar's job: it opens the browser and \
keeps the session, and this window never sees a password.",
            Style::default().fg(palette::faint()).bg(palette::ground()),
        )),
        // The way out, named. Every other screen in this client says how to leave it, and the first
        // one - the only screen a person meets before they know any keys - said nothing, so the one
        // key they needed was the one nobody told them (review-log 431).
        Line::from(Span::styled(
            " ctrl+q quits",
            Style::default().fg(palette::faint()).bg(palette::ground()),
        )),
        // `app.status` is not said here: the status line under this screen says it already.
    ];
    centre_lines(f, area, lines);
}

/// the first run's words as one block in the middle of `area`, their left edges kept together.
fn centre_lines(f: &mut Frame, area: Rect, lines: Vec<Line>) {
    // sixty columns at most, so the long sentence wraps into the block instead of setting its width.
    let widest = lines.iter().map(|l| l.width()).max().unwrap_or(0);
    let w = widest.min(60).min(area.width as usize);
    // the rows are counted here because the block has to be placed before it is drawn. one column
    // short, for the leading space: a row too many is blank, a row too few would cut the way out.
    let rows: usize = lines
        .iter()
        .map(|l| wrap(&l.to_string(), w.saturating_sub(1)).len().max(1))
        .sum();
    let h = rows.min(area.height as usize);
    let block = Rect::new(
        area.x + (area.width - w as u16) / 2,
        area.y + (area.height - h as u16) / 2,
        w as u16,
        h as u16,
    );
    // Wrapped, not clipped: the sentence explaining the login is longer than the pane on a
    // narrow window, and a line cut at the edge reads as a sentence that stops mid-word.
    f.render_widget(
        Paragraph::new(lines)
            .style(Style::default().bg(palette::ground()))
            .wrap(ratatui::widgets::Wrap { trim: false }),
        block,
    );
}

/// how many columns a sidebar of a stored width leaves the conversation. with fewer it is hidden, as it
/// is below 80 columns when no width is stored.
const SIDEBAR_LEAVES: u16 = 24;

/// how many columns of the conversation have to be left beside a sidebar drawn over it for them to be
/// worth leaving. with fewer it takes the whole pane.
const SIDEBAR_PEEK: u16 = 10;

/// the rail's width: one column below 60, where three are a tenth of the window (5.2 rule 4).
fn rail_width(total: u16) -> u16 {
    if total < 60 { 1 } else { RAIL_W }
}

fn sidebar_width(total: u16, app: &App) -> u16 {
    // 5.4's `Ctrl+Shift+←`/`→` store a column count, and the window still decides whether there
    // is room for a sidebar at all: a narrow window collapses it whatever was stored.
    if let Some(w) = app.sidebar_set() {
        let room = total.saturating_sub(RAIL_W + SIDEBAR_LEAVES);
        // a stored width kept its minimum in any window: at 30 columns it left nine for the words.
        return if room < SIDEBAR_MIN_W {
            0
        } else {
            w.min(room)
        };
    }
    if total < 80 {
        0
    } else if total < 100 {
        SIDEBAR_MIN_W
    } else {
        SIDEBAR_W
    }
}

fn draw_rail(f: &mut Frame, area: Rect, app: &App) {
    // on the heading's own row, so the initial and the team's name read as one thing. the mark had a row
    // to itself above it and belonged to neither.
    // `faint`, as the open channel's block is: it says which workspace is open, and no key ever goes to
    // the rail (review-log 718).
    let lit = Style::default().bg(palette::raised());
    let row = if area.width < RAIL_W {
        vec![Span::styled(initial(&app.team), lit.fg(palette::text()))]
    } else {
        vec![
            Span::styled("▎", lit.fg(palette::faint())),
            Span::styled(format!("{} ", initial(&app.team)), lit.fg(palette::text())),
        ]
    };
    let p = Paragraph::new(Line::from(row)).style(Style::default().bg(palette::ground()));
    f.render_widget(p, area);
}

fn initial(s: &str) -> String {
    s.chars()
        .next()
        .map(|c| c.to_uppercase().to_string())
        .unwrap_or_else(|| "?".to_string())
}

/// One column of edge between two panes, `accent` while the pane it belongs to has the keys and
/// `line` otherwise (5.3). A column rather than a box: 7.1 gives a pane no border of its own, and
/// the rule is about an edge.
/// 5.3's colour for a pane's edge: `accent` while that pane has the keys, `line` otherwise. A
/// function so a test can ask it, because a frame carries glyphs and not colours (review-log 494).
///
/// `line` and not `faint`: `faint` is an ink for words in every look, and a full-height stroke of it was
/// the loudest thing on a quiet screen (review-log 709).
fn edge_colour(focused: bool) -> ratatui::style::Color {
    if focused {
        palette::accent()
    } else {
        palette::line()
    }
}

fn draw_edge(f: &mut Frame, area: Rect, focused: bool) {
    let style = Style::default()
        .fg(edge_colour(focused))
        .bg(palette::ground());
    let lines: Vec<Line> = (0..area.height)
        .map(|_| Line::from(Span::styled("│", style)))
        .collect();
    f.render_widget(Paragraph::new(lines).style(style), area);
}

fn draw_sidebar(f: &mut Frame, area: Rect, app: &App) {
    let mut lines: Vec<Line> = Vec::new();
    // The team, and beside it who this workspace is signed in as: the one place a person
    // looks when the wrong account is open. Without a name it is the team alone, and no
    // separator promises a value that is not there.
    // The team and the account both, when the sidebar is wide enough for the pair. When it
    // is not, the account alone: a name cut to `aar…` is worse than no team, because the
    // name is what the line is for, and the status line still carries the team.
    let width = area.width as usize;
    let (heading, account) = match &app.me {
        Some(me) if !me.is_empty() => {
            let account = format!(" · {}", me);
            if crate::text::width(&app.team) + crate::text::width(&account) + 3 <= width {
                (app.team.clone(), account)
            } else {
                (me.clone(), String::new())
            }
        }
        _ => (app.team.clone(), String::new()),
    };
    lines.push(Line::from(vec![
        Span::styled("  ", Style::default()),
        Span::styled(
            fit(&heading, width.saturating_sub(3)),
            Style::default().fg(palette::text()),
        ),
        // whose account it is, quieter than which team it is.
        Span::styled(account, Style::default().fg(palette::dim())),
    ]));

    let mut flat = 0usize;
    // the line that has to stay on screen: the cursor's while the sidebar has the keys, and the open
    // channel's when it has not.
    let mut keep = None;
    for section in &app.sections {
        // 469: a section closed here is closed until it is opened here, whatever the wire says.
        let collapsed = section.collapsed || app.is_section_collapsed(&section.name);
        let mark = if collapsed {
            glyph::COLLAPSED
        } else {
            glyph::EXPANDED
        };
        // a closed section says what is unread inside it (10.2): closed, it looked the same as one with
        // nothing in it. mentions are counted first, and a muted channel counts only for those, as its
        // own row does.
        let (count, count_ink) = if collapsed {
            let rows = section.rows.iter().filter_map(|i| app.rows.get(*i));
            let (mut mentions, mut unread) = (0, 0);
            for row in rows {
                mentions += row.mention;
                if !(row.muted || app.is_muted(&row.id)) {
                    unread += row.unread;
                }
            }
            match (mentions, unread) {
                (0, 0) => (String::new(), palette::faint()),
                (0, n) => (n.to_string(), palette::dim()),
                (n, _) => (n.to_string(), palette::mention()),
            }
        } else {
            (String::new(), palette::faint())
        };
        // the count ends in the column a row's own badge does, and the name gives way to it. with no
        // count the name has all but the edge's column.
        let name_w = width.saturating_sub(if count.is_empty() {
            4
        } else {
            7 + crate::text::width(&count)
        });
        lines.push(Line::from(vec![
            // `faint`, under the `dim` of a channel's name: a head in the ink of its rows was one more
            // row. a closed one with something in it is as loud as a row.
            Span::styled(
                format!(" {} {}", mark, pad(&section.name, name_w)),
                Style::default().fg(if count.is_empty() {
                    palette::faint()
                } else {
                    palette::dim()
                }),
            ),
            Span::styled(count, Style::default().fg(count_ink)),
        ]));
        if collapsed {
            continue;
        }
        for row_index in &section.rows {
            let Some(row) = app.rows.get(*row_index) else {
                continue;
            };
            let selected = app.focus == Focus::Sidebar && flat == app.cursor;
            let is_open = app.open_channel == Some(*row_index);
            if selected || (is_open && app.focus != Focus::Sidebar) {
                keep = Some(lines.len());
            }
            let bg = if selected || is_open {
                palette::raised()
            } else {
                palette::panel()
            };
            // the accent block is where the keys are, here and in every other list. the open channel has
            // the band and a quiet block: in one accent the two rows were the same row twice.
            let edge = if selected || is_open {
                let ink = if selected {
                    palette::accent()
                } else {
                    palette::faint()
                };
                Span::styled(glyph::FOCUS, Style::default().fg(ink).bg(bg))
            } else {
                Span::raw(" ")
            };
            let kind = match row.kind {
                RowKind::Channel => glyph::CHANNEL,
                RowKind::Private => glyph::PRIVATE,
                RowKind::Dm => glyph::PERSON,
                RowKind::GroupDm => glyph::GROUP_DM,
            };
            let presence = if app.show_presence() {
                match row.presence {
                    Presence::Active => glyph::ACTIVE,
                    Presence::Away => glyph::AWAY,
                    Presence::Dnd => glyph::DND,
                    // 10.2: not known is a mark too. blank is what the setting turned off looks like
                    // (review-log 742).
                    Presence::Unknown => glyph::UNKNOWN,
                }
            } else {
                " "
            };
            let lead = if row.kind == RowKind::Dm {
                format!(" {} ", presence)
            } else {
                format!(" {} ", kind)
            };
            // 4.2: any unread is bold, not only a mention. the badge is what tells the two apart.
            let name_style = if row.mention > 0 || row.unread > 0 {
                Style::default()
                    .fg(palette::text())
                    .bg(bg)
                    .add_modifier(Modifier::BOLD)
            } else if is_open {
                // 4.2: the open channel is `text`. not bold, because bold is what says unread.
                Style::default().fg(palette::text()).bg(bg)
            } else if row.archived {
                // 10.2: under the `dim` of a channel that still takes words (review-log 742).
                Style::default().fg(palette::faint()).bg(bg)
            } else {
                Style::default().fg(palette::dim()).bg(bg)
            };
            // A muted channel carries the mark where the unread dot would be, and keeps its
            // mention count: a mute that hid a mention would be the wrong trade. The mark shows
            // for Slack's own mute and for one set here with alt+m (review-log 453).
            let muted = row.muted || app.is_muted(&row.id);
            // only a mention is in the mention's colour. the dot was too, so a busy channel and one
            // somebody was waiting in differed by a glyph.
            let (badge, badge_ink) = if row.mention > 0 {
                (format!("{} ", row.mention), palette::mention())
            } else if muted || row.archived {
                // 10.2 gives an archived channel the same mark (review-log 742).
                (format!("{} ", glyph::MUTED), palette::faint())
            } else if row.unread > 0 {
                (format!("{} ", glyph::DOT), palette::text())
            } else {
                (" ".to_string(), palette::faint())
            };
            // who is here is `ok` (4.2). away and do not disturb are told by their glyph.
            let lead_ink = if row.kind == RowKind::Dm && presence == glyph::ACTIVE {
                palette::ok()
            } else {
                palette::faint()
            };
            let badge_w = crate::text::width(&badge);
            // A draft gets its own column rather than sharing the badge's: a half-written message on
            // an unread channel is exactly when the mark is worth seeing, and the badge slot is
            // already taken by the unread dot there (review-log 440).
            let draft = if app.has_draft(&row.id) {
                format!("{}", "\u{270e}")
            } else {
                " ".to_string()
            };
            let name_w =
                (area.width as usize).saturating_sub(4 + crate::text::width(&lead) + badge_w);
            lines.push(Line::from(vec![
                edge,
                Span::styled(lead, Style::default().fg(lead_ink).bg(bg)),
                Span::styled(pad(&fit(&row.name, name_w), name_w), name_style),
                Span::styled(badge, Style::default().fg(badge_ink).bg(bg)),
                // the mark of a half-written message is an action and not a place, so it is not in
                // `accent`: that is where the keys go, and no key ever goes here (30 dec, his word).
                Span::styled(draft, Style::default().fg(palette::text()).bg(bg)),
                // the column before the edge: without it the open row's band stopped one short.
                Span::styled(" ", Style::default().bg(bg)),
            ]));
            flat += 1;
        }
    }

    // leading lines go until that one is the last on screen. the heading stays, because it says whose
    // account this is.
    let over = keep.map_or(0, |at| (at + 1).saturating_sub(area.height as usize));
    lines.drain(1..1 + over);
    // paper to the edge, as in the message list: a look's scene showed between a head and its count.
    fill_band(&mut lines, width, palette::panel());
    let p = Paragraph::new(lines).style(Style::default().bg(palette::panel()));
    f.render_widget(p, area);
}

fn draw_main(f: &mut Frame, area: Rect, app: &App, narrow: bool, window: u16) {
    // Below 40 columns of window the composer is one line with a `↵` marker and no key help
    // (ui-spec 5.2 rule 5): the help is the first thing that can go, and a composer that
    // keeps its help row costs a line of messages in a window that has twelve. The rule is
    // about the window, so the caller passes it: the main pane is a column narrower than the
    // window, and comparing the pane would drop the help one column early.
    let composer_h = if narrow { 2 } else { 3 };
    let [header, list, composer] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Min(0),
        Constraint::Length(composer_h),
    ])
    .areas(area);

    draw_header(f, header, app, narrow);
    // before any box, so every box has the conversation behind it: most of them drew over an empty
    // pane, and what he was reading was gone until the box closed.
    if app.thread_open {
        // 5.2 rule 1: below 120 columns of window the thread opens *over* the main pane instead of
        // beside it, and closes back to it. The split this replaces squeezed the list to an author
        // and a stamp at 40 columns (review-log 382), and it was still splitting at 80, where 5.2
        // says the thread should be on top (review-log 520).
        if window < 120 {
            draw_messages(f, list, app);
            // This blanks the cells rather than restyling them: a style leaves the list's text
            // in place under the pane, which is what put a message stamp on the thread header
            // (review-log 520).
            clear_to_paper(f, list);
            draw_thread(f, list, app);
        } else {
            let w = thread_pane_width(list.width, app.thread_pct());
            let [left, right] =
                Layout::horizontal([Constraint::Min(0), Constraint::Length(w)]).areas(list);
            draw_messages(f, left, app);
            draw_thread(f, right, app);
        }
    } else {
        draw_messages(f, list, app);
    }
    // 7.1 measures an overlay against the window, and every overlay branch below was handed the
    // main column: at 80x20 that is a 44-column box, and the help descriptions and the settings
    // values were cut to fit it. The window's width across the list's own rows, so the header and
    // the composer keep theirs, and the box covers the part of the sidebar it sits over, which is
    // what a centred overlay does (review-log 535).
    let wide = Rect::new(0, list.y, window, list.height);
    if app.settings_open {
        draw_settings(f, wide, app);
        draw_composer(f, composer, app, narrow, false);
        return;
    }
    if app.diag_open {
        draw_diagnostics(f, wide, app);
        draw_composer(f, composer, app, narrow, false);
        return;
    }
    if app.info_open {
        draw_channel_info(f, wide, app);
        draw_composer(f, composer, app, narrow, false);
        return;
    }
    if app.ws_open {
        draw_workspaces(f, wide, app);
        draw_composer(f, composer, app, narrow, false);
        return;
    }
    if app.help_open {
        draw_help(f, wide, app);
        draw_composer(f, composer, app, narrow, false);
        return;
    }
    if app.reactions_open {
        // The reactions box is seven rows over a message: the message it belongs to stays on the
        // screen behind it, dimmed, the way the search answer keeps the conversation (338). A box
        // that blanked the screen left a person reading who reacted to what with no sight of the
        // what (review-log 387).
        draw_reactions(f, wide, app);
        draw_composer(f, composer, app, narrow, false);
        return;
    }
    if app.drafts_open || app.drafts_pane_wanted {
        draw_drafts(f, wide, app);
        draw_composer(f, composer, app, narrow, false);
        return;
    }
    if app.browse_open {
        draw_browse(f, wide, app);
        draw_composer(f, composer, app, narrow, false);
        return;
    }
    if app.files_open {
        draw_files(f, wide, app);
        draw_composer(f, composer, app, narrow, false);
        return;
    }
    if app.groups_open {
        draw_groups(f, wide, app);
        draw_composer(f, composer, app, narrow, false);
        return;
    }
    if app.activity_open {
        draw_activity(f, wide, app);
        draw_composer(f, composer, app, narrow, false);
        return;
    }
    if app.person_open {
        draw_person(f, wide, app);
        draw_composer(f, composer, app, narrow, false);
        return;
    }
    if app.switching {
        draw_switch(f, wide, app);
        draw_composer(f, composer, app, narrow, false);
        return;
    }
    if app.bookmarks_open {
        draw_bookmarks(f, wide, app);
        draw_composer(f, composer, app, narrow, false);
        return;
    }
    if app.pins_open {
        draw_pins(f, wide, app);
        draw_composer(f, composer, app, narrow, false);
        return;
    }
    if app.emoji_picking {
        // The grid is a box over the draft it fills, not a pane that replaces the screen: it is
        // four rows tall and the conversation it is being typed over is still worth seeing
        // (review-log 387).
        draw_emoji(f, wide, app);
        draw_composer(f, composer, app, narrow, false);
        return;
    }
    if app.reacting {
        // Same for the react grid, and more so: the grid acts on one message, and the message is
        // what the screen behind it has to keep. A box that blanked the conversation left a person
        // picking an emoji with no sight of what they were reacting to (review-log 387).
        draw_react(f, wide, app);
        draw_composer(f, composer, app, narrow, false);
        return;
    }
    if app.detail_open {
        draw_detail(f, wide, app);
        draw_composer(f, composer, app, narrow, false);
        return;
    }
    if app.menu.is_some() {
        // 10.12's list acts on one message, so the conversation stays behind it for the same reason
        // the react grid does (review-log 437).
        draw_menu(f, wide, app);
        draw_composer(f, composer, app, narrow, false);
        return;
    }
    if app.picking {
        draw_picker(f, wide, app);
        draw_composer(f, composer, app, narrow, false);
        return;
    }
    let typing = app.focus == Focus::Main && app.composer_focus;
    draw_composer(f, composer, app, narrow, typing);
    // 5.2 rule 3: a window too narrow for a sidebar has it over the conversation while it has the keys.
    // it was not drawn at all, so `ctrl+b` there moved a cursor nobody could see. the composer's rows
    // stay, because its last one names the keys.
    if app.focus == Focus::Sidebar && sidebar_width(window, app) == 0 {
        let whole = area.width < SIDEBAR_W + SIDEBAR_PEEK;
        let over = Rect::new(
            area.x,
            area.y,
            if whole { area.width } else { SIDEBAR_W },
            header.height + list.height,
        );
        clear_to_paper(f, over);
        draw_sidebar(f, over, app);
        let edge = Rect::new(over.right().saturating_sub(1), over.y, 1, over.height);
        draw_edge(f, edge, true);
    }
}

/// The workspace picker: every workspace the sidecar holds, the one on screen marked. A
/// switch moves the whole client, so the pane says what it is about to do rather than
/// looking like a filter.
fn draw_workspaces(f: &mut Frame, area: Rect, app: &App) {
    // The picker was the last pane drawn as a full view rather than in 7.1's box, and it is the
    // first thing a person sees on launch (review-log 348).
    let pane = area;
    let area = box_inner(box_rect(pane, None));
    let mut lines: Vec<Line> = Vec::new();
    if app.workspaces.is_empty() {
        lines.push(Line::from(Span::styled(
            " none stored. run oblak-sidecar.exe login",
            Style::default().fg(palette::faint()).bg(palette::panel()),
        )));
    }
    for (i, ws) in app.workspaces.iter().enumerate() {
        let here = i == app.ws_cursor;
        let current = ws.team_id == app.team_id;
        let bg = if here {
            palette::raised()
        } else {
            palette::panel()
        };
        let name = if ws.name.is_empty() {
            ws.domain.clone()
        } else {
            ws.name.clone()
        };
        // The columns go in the order they matter least: the name is what a person picks by, then
        // who is signed in, then the state. The name used to be fitted to a fixed 24 and then
        // clipped by the box, so at 40 columns it ended mid-word with no ellipsis (review-log 389).
        let room = area.width as usize;
        let name_w = 24.min(room.saturating_sub(3)).max(8);
        // the block is the cursor, as in every list, and the dot the workspace on screen: `faint`, as the
        // open channel's block is. both were `accent`, and side by side they were one mark
        // (review-log 718).
        let mut spans: Vec<Span> = vec![
            Span::styled(
                if here { glyph::FOCUS } else { " " },
                Style::default().fg(palette::accent()).bg(bg),
            ),
            Span::styled(
                if current { "● " } else { "  " },
                Style::default().fg(palette::faint()).bg(bg),
            ),
            // `text` on every row, as in every other list. the cursor is told by its block and its tone.
            Span::styled(
                format!("{:<w$}", fit(&name, name_w), w = name_w),
                Style::default().fg(palette::text()).bg(bg),
            ),
        ];
        if room >= 32 {
            spans.push(Span::styled(
                format!(" {} ", fit(&ws.user, 18)),
                Style::default().fg(palette::faint()).bg(bg),
            ));
        }
        if room >= 44 {
            spans.push(Span::styled(
                format!("{} ", ws.state),
                Style::default().fg(palette::faint()).bg(bg),
            ));
        }
        lines.push(Line::from(spans));
    }
    lines.push(Line::from(Span::styled(
        workspaces_keys(area.width as usize),
        Style::default().fg(palette::faint()),
    )));
    let title = format!("workspaces · {}", app.workspaces.len());
    let body = overlay_sized(f, pane, app, Some(&title), lines.len() as u16);
    fill_picked(&mut lines, body.width as usize);
    f.render_widget(
        Paragraph::new(lines).style(Style::default().bg(palette::panel())),
        body,
    );
}

/// The diagnostics pane: what the sidecar says about itself, one label and value per
/// line. It is the screen a person is sent to when something is wrong, so it says
/// "asking" rather than showing an empty box before the first answer arrives.
/// 7.1's overlay box: centred, `panel` background, `line` border, one column of inner padding,
/// never wider than `BOX_W` or 80% of the window and never taller than 80%. What is outside is
/// veiled and not erased. Answers the area the contents go in.
fn overlay(f: &mut Frame, area: Rect, app: &App, title: Option<&str>) -> Rect {
    dim_behind(f, area, app);
    overlay_box(f, area, app, title, None)
}

/// how far what is behind a box is taken toward the paper: half way still reads, and is quieter than
/// the words in the box.
const BEHIND: f32 = 0.5;

/// quieten what a box is drawn over. a veil and not one ink for all of it: `dim` is an ink for words,
/// so a look's scene became loud blotches of it, and one ground for every row lost the selected one.
fn dim_behind(f: &mut Frame, pane: Rect, app: &App) {
    // too short for a box: the one line that is drawn instead has the rows to itself.
    if pane.height < 3 {
        clear_to_paper(f, pane);
        return;
    }
    // the box's pane is the list's rows. the sidebar has rows above and below those, and they stayed
    // lit when only the pane was dimmed. the last row of the window is the status line's.
    let beside = rail_width(pane.width) + sidebar_width(pane.width, app);
    let foot = f.area().bottom().saturating_sub(1);
    let under = Rect::new(0, pane.bottom(), beside, foot.saturating_sub(pane.bottom()));
    for part in [Rect::new(0, 0, beside, pane.y), pane, under] {
        if palette::depth() == palette::Depth::True {
            crate::paint::veil(f.buffer_mut(), part, palette::ground(), BEHIND);
        } else {
            // an indexed colour has no numbers to mix, so there it is still the one ink.
            f.buffer_mut().set_style(
                part,
                Style::default().fg(palette::dim()).bg(palette::ground()),
            );
        }
    }
}

/// The box itself: clear, `panel`, `line` border, a title, and one column of padding on each side.
/// Its height is what the content asks for when the caller knows it, and 7.1's 80% ceiling is the
/// cap either way. Answers the area the contents go in.
fn overlay_box(
    f: &mut Frame,
    area: Rect,
    app: &App,
    title: Option<&str>,
    rows: Option<u16>,
) -> Rect {
    box_draw(f, box_rect(area, rows), app, title)
}

/// the widest a box gets, border included: on a wide window 80% of it left a five-line card in a box
/// 160 columns across.
const BOX_W: u16 = 72;

/// the same for the two emoji grids, which 10.6 draws at 40.
const EMOJI_BOX_W: u16 = 40;

/// The box's rect without drawing it: centred, 80% of the pane both ways and never over `BOX_W`
/// wide. The width does not depend on the height, which is what lets a pane build its rows first and
/// have the box drawn at the height they need (review-log 342).
fn box_rect(area: Rect, rows: Option<u16>) -> Rect {
    let widest = ((area.width as u32 * 8 / 10) as u16).min(BOX_W);
    let ceiling = (area.height as u32 * 8 / 10) as u16;
    // Two rows of border are part of the box, not of the content.
    let tallest = match rows {
        Some(n) => ceiling.min(n.saturating_add(2)),
        None => ceiling,
    };
    let w = widest.clamp(20.min(area.width), area.width);
    // Five rows is the floor for a box with no content hint; a box sized to one row of content
    // plus its border is three, and that is enough.
    // Three rows is enough for a box sized to its content, and five is the floor for a box with no
    // hint. In a window too short for both the five-row floor wins, which is how it was before this
    // rule existed: a five-row pane gets a five-row box rather than one row of content, and the
    // provisional rect and the drawn box have to agree or a pane builds rows that get cut
    // (review-log 347).
    let floor = if rows.is_some() && ceiling >= 5 { 3 } else { 5 };
    let h = tallest.max(floor).min(area.height);
    let x = area.x + area.width.saturating_sub(w) / 2;
    let y = area.y + area.height.saturating_sub(h) / 2;
    Rect::new(x, y, w, h)
}

/// The rect a pane builds its rows against: inside the border, inside the one column of padding.
/// The width is the drawn box's width whatever height it ends up.
fn box_inner(boxed: Rect) -> Rect {
    Rect::new(
        boxed.x + 2,
        boxed.y + 1,
        boxed.width.saturating_sub(4),
        boxed.height.saturating_sub(2),
    )
}

/// The box itself, drawn where `boxed` says: cleared, `panel`, `line` border, a title. Answers the
/// area the contents go in.
///
/// `panel` and not `raised`, for the frame and for every box's head: it is what the rows are on, and
/// `raised` is the selected one. three tones read as a ring round a hole.
///
/// the title is the box's name and its counts, in the border and nowhere else: a head row under it said
/// the same words again, or was the only name of a box beside one that had it in the border. what is
/// typed is a row in the box, and is not a title.
fn box_draw(f: &mut Frame, boxed: Rect, app: &App, title: Option<&str>) -> Rect {
    // A box two rows tall is two borders and no interior, which is a frame that says nothing at all.
    // At 20x6 every overlay gets exactly that, so the box becomes one line that names the pane and
    // says what to do (review-log 539).
    if boxed.height < 3 {
        clear_to_paper(f, boxed);
        f.render_widget(
            Paragraph::new(Line::from(Span::styled(
                // The instruction comes first: at twenty columns a title in front of it is all the
                // reader would see (review-log 539).
                " widen the window".to_string(),
                Style::default().fg(palette::dim()).bg(palette::ground()),
            ))),
            boxed,
        );
        return Rect::new(boxed.x + 2, boxed.y + 1, 0, 0);
    }
    clear_to_paper(f, boxed);
    let mut block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(palette::line()))
        .style(Style::default().bg(palette::panel()));
    if let Some(title) = title {
        block = block.title(Span::styled(
            // cut with a mark: the border cut a long name with none.
            format!(
                " {} ",
                fit(title.trim(), (boxed.width as usize).saturating_sub(4))
            ),
            Style::default().fg(palette::text()).bg(palette::panel()),
        ));
    }
    let inner = block.inner(boxed);
    f.render_widget(block, boxed);
    // a look draws its boxes with its own line, koi's with round corners. asked as the scene is, so the
    // two built-in palettes keep the square one.
    if in_a_look(app) {
        crate::paint::restroke(f.buffer_mut(), &app.theme, boxed);
    }
    // One column of padding on each side, as 7.1 asks.
    Rect::new(
        inner.x + 1,
        inner.y,
        inner.width.saturating_sub(2),
        inner.height,
    )
}

/// A pane that knows how many rows it has only after building them: the box is drawn at the height
/// they need, up to 7.1's ceiling, over the veiled pane. The rows were built against
/// `box_inner(box_rect(pane, None))`, whose width is the width the drawn box gets.
fn overlay_sized(f: &mut Frame, pane: Rect, app: &App, title: Option<&str>, rows: u16) -> Rect {
    dim_behind(f, pane, app);
    box_draw(f, box_rect(pane, Some(rows)), app, title)
}

/// How wide the diagnostics label column is: sixteen columns when the box can spare them, and never
/// so wide that the value is left under six (review-log 630).
fn diagnostics_label_width(width: usize) -> usize {
    16.min(width.saturating_sub(8)).max(4)
}

fn draw_diagnostics(f: &mut Frame, area: Rect, app: &App) {
    // The rows come first and the box is drawn to them (review-log 346).
    let pane = area;
    let area = box_inner(box_rect(pane, None));
    let mut lines: Vec<Line> = Vec::new();
    if app.diag.is_empty() {
        lines.push(Line::from(Span::styled(
            " asking the sidecar",
            Style::default().fg(palette::faint()).bg(palette::panel()),
        )));
    }
    // The report, which is the sidecar's rows and the one row this side answers: 10.16 asks for
    // the image cache's bytes and only this process knows them (review-log 420).
    //
    // 10.16 also asks for the last 20 errors, and 7.1 caps this box at its share of the screen, so
    // a full ring is cut with a count instead of pushing the footer off the bottom, which is the
    // promise the member list already makes (review-log 480).
    let rows = app.diag_lines();
    // The head above the rows and the footer below are rows of this box too, so the room for facts
    // is what is left after both: the first cut forgot the head and the footer went off the bottom,
    // which is the failure the test caught.
    let room = (area.height as usize).saturating_sub(lines.len() + 1);
    let show = if rows.len() > room {
        room.saturating_sub(1)
    } else {
        rows.len()
    };
    // The label column gives way before the value does. At 24x14 the box gives 16 columns and the
    // fixed sixteen-column label left nothing for the value, so the pane read `sidecar`, `protocol`,
    // `state`, `socket` and no facts at all (review-log 630).
    let label_w = diagnostics_label_width(area.width as usize);
    for (label, value) in rows.iter().take(show) {
        let cell = if crate::text::width(label) <= label_w {
            format!("{:<label_w$}", label)
        } else {
            fit(label, label_w)
        };
        lines.push(Line::from(vec![
            Span::styled(
                format!(" {} ", cell),
                Style::default().fg(palette::dim()).bg(palette::panel()),
            ),
            Span::styled(
                format!(
                    "{} ",
                    fit(value, (area.width as usize).saturating_sub(label_w + 3))
                ),
                Style::default().fg(palette::text()).bg(palette::panel()),
            ),
        ]));
    }
    if show < rows.len() {
        lines.push(Line::from(Span::styled(
            format!(" and {} more", rows.len() - show),
            Style::default().fg(palette::faint()).bg(palette::panel()),
        )));
    }
    // `y` copies the report, so the footer says so: a pane that is copyable and does not say it is
    // a pane nobody copies (review-log 412).
    // The two keys take two rows rather than one cut: at 30 columns the line read `esc clos`, and the
    // way out is not the thing to lose a letter from (review-log 558).
    for row in key_footer_rows(&["y copies", "esc closes"], area.width as usize) {
        lines.push(Line::from(Span::styled(
            row,
            Style::default().fg(palette::faint()),
        )));
    }
    // The box's title already says `diagnostics`, so the head row that said it again is gone and
    // its row went to the facts (review-log 529). Only the box's own two rows are added.
    let area = overlay_sized(f, pane, app, Some("diagnostics"), lines.len() as u16);
    let body = area;
    f.render_widget(
        Paragraph::new(lines).style(Style::default().bg(palette::panel())),
        body,
    );
}

/// The channel info pane: what the channel on screen is, one label and value per line.
/// Read-only, so its footer says only how to leave. A purpose longer than the line is cut
/// rather than wrapped, which is honest for a glance and wrong for reading it whole.
/// How wide the channel info pane's label column is: twelve columns when the box can spare them,
/// and never so wide that the value is left under six (review-log 636).
fn info_label_width(width: usize) -> usize {
    12.min(width.saturating_sub(8)).max(4)
}

/// how many rows a long member or invite list keeps in the info box, the line that counts the rest
/// among them. the facts above it give way for these and are back when the list closes.
const INFO_LIST: usize = 5;

/// where a list in the info box starts and how many rows it has, with the facts cut to make room.
/// `under` is what is drawn below the list. the list's own head is two rows.
fn info_window(
    lines: &mut Vec<Line>,
    height: usize,
    under: usize,
    total: usize,
    cursor: usize,
) -> (usize, usize) {
    let fixed = 2 + under;
    lines.truncate(height.saturating_sub(fixed + total.clamp(1, INFO_LIST)));
    let left = height.saturating_sub(fixed + lines.len());
    // a list that does not fit pays a row for the line that says so.
    let room = left.saturating_sub(usize::from(total > left)).max(1);
    (window_top(cursor, room), room)
}

/// how much of a list in the info box is out of sight, or nothing when all of it is drawn.
fn info_rest(first: usize, room: usize, total: usize) -> Option<Line<'static>> {
    let below = total.saturating_sub(first + room);
    let text = match (first, below) {
        (0, 0) => return None,
        (0, _) => format!("  {} below", below),
        (_, 0) => format!("  {} above", first),
        _ => format!("  {} above \u{00b7} {} below", first, below),
    };
    Some(Line::from(Span::styled(
        text,
        Style::default().fg(palette::faint()).bg(palette::panel()),
    )))
}

fn draw_channel_info(f: &mut Frame, area: Rect, app: &App) {
    // The rows come first and the box is drawn to them (review-log 346).
    let pane = area;
    let area = box_inner(box_rect(pane, None));
    let mut lines: Vec<Line> = Vec::new();
    if app.info.is_empty() {
        lines.push(Line::from(Span::styled(
            " asking the sidecar",
            Style::default().fg(palette::faint()).bg(palette::panel()),
        )));
    }
    // The label column gives way before the value does: at 24x14 the box gives 16 columns and a
    // fixed twelve-column label left three for the value, so every row read `channel     …`
    // (review-log 636).
    let label_w = info_label_width(area.width as usize);
    for (label, value) in &app.info {
        let cell = if crate::text::width(label) <= label_w {
            format!("{:<label_w$}", label)
        } else {
            fit(label, label_w)
        };
        lines.push(Line::from(vec![
            Span::styled(
                format!(" {} ", cell),
                Style::default().fg(palette::dim()).bg(palette::panel()),
            ),
            Span::styled(
                format!(
                    "{} ",
                    fit(value, (area.width as usize).saturating_sub(label_w + 3))
                ),
                Style::default().fg(palette::text()).bg(palette::panel()),
            ),
        ]));
    }
    // Every key each state of this pane answers. The member list moves with `j`/`k`, removes with
    // `x` and invites with `a`, and its footer named `m` and `esc` alone; the picker narrows with
    // typing and moves with `j`/`k` and said only that enter invites (review-log 410).
    // Two lines rather than one: the box is sized to its rows, and one line long enough to hold
    // five keys is cut by the box's own width, which loses the last two (review-log 410).
    let keys: [&str; 2] = if app.invite_open {
        [
            "⏎ invite · type to narrow",
            "j/k move · esc closes the picker",
        ]
    } else if app.members_open {
        [
            "j/k move · x remove · a invite",
            "m closes the list · esc closes",
        ]
    } else {
        ["", " m members · esc closes"]
    };
    let mut footer: Vec<String> = Vec::new();
    for line in keys {
        if line.is_empty() {
            continue;
        }
        // Each key line is laid out as segments rather than cut to width: at 30 columns the members
        // line read `esc c...`, so the way out lost its last word (review-log 560).
        let segments: Vec<&str> = line.split(" \u{00b7} ").map(|s| s.trim()).collect();
        footer.extend(key_footer_rows(
            &segments,
            (area.width as usize).saturating_sub(1),
        ));
    }
    // built before the lists, which get the rows it leaves. in a box too short for all of it the rows
    // from the top go: the way out is the last one.
    let height = area.height as usize;
    let more = usize::from(app.members_open && !app.invite_open && app.members_next.is_some());
    if app.invite_open || app.members_open {
        let spare = height.saturating_sub(4 + more);
        footer.drain(..footer.len().saturating_sub(spare));
    }
    // The member list is the pane's one pageable thing: ids from `members`, names from the
    // people reply. A list longer than the space left scrolls with its cursor, and a line under it
    // says how much is out of sight.
    if app.invite_open {
        // The picker takes the list's place while it is open: two lists in one pane at
        // twenty rows is one list and a lie about which one the keys go to.
        let list = app.invite_list();
        let (first, room) = info_window(
            &mut lines,
            height,
            footer.len(),
            list.len(),
            app.invite_cursor,
        );
        lines.push(Line::from(""));
        lines.push(typed_line(
            " invite: ",
            &app.invite_query,
            true,
            area.width as usize,
        ));
        if list.is_empty() {
            lines.push(Line::from(Span::styled(
                "  nobody matches",
                Style::default().fg(palette::faint()).bg(palette::panel()),
            )));
        }
        for (i, (_, name)) in list.iter().enumerate().skip(first).take(room) {
            let name = fit(name, (area.width as usize).saturating_sub(4));
            lines.push(list_row(i == app.invite_cursor, format!(" {}", name)));
        }
        lines.extend(info_rest(first, room, list.len()));
    } else if app.members_open {
        // The line that says a page is behind this one has to be paid for before the rows take
        // the room, or it is the first thing cut (review-log 341).
        let (first, room) = info_window(
            &mut lines,
            height,
            footer.len() + more,
            app.members.len(),
            app.members_cursor,
        );
        lines.push(Line::from(""));
        // a head over rows, so it has the ink of the sidebar's (review-log 718).
        lines.push(Line::from(Span::styled(
            format!(" members · {}", app.members.len()),
            Style::default().fg(palette::faint()).bg(palette::panel()),
        )));
        for (i, id) in app.members.iter().enumerate().skip(first).take(room) {
            let name = fit(&app.name_of(id), (area.width as usize).saturating_sub(4));
            lines.push(list_row(i == app.members_cursor, format!(" {}", name)));
        }
        lines.extend(info_rest(first, room, app.members.len()));
        // A page boundary nobody can see is the same silence as stopping at 200: when the sidecar
        // gave a cursor, the end of the list says so and says which key fetches the rest
        // (review-log 341).
        if app.members_next.is_some() {
            lines.push(Line::from(Span::styled(
                "  more members · j loads them",
                Style::default().fg(palette::faint()).bg(palette::panel()),
            )));
        }
    }
    for row in footer {
        lines.push(Line::from(Span::styled(
            row,
            Style::default().fg(palette::faint()),
        )));
    }
    // The title says `channel info`, so the head row that said it again is gone and its row went
    // to the facts, the way the diagnostics box lost its own (review-log 529, 533). Only the box's
    // two rows are added.
    let area = overlay_sized(f, pane, app, Some("channel info"), lines.len() as u16);
    let body = area;
    fill_picked(&mut lines, body.width as usize);
    f.render_widget(
        Paragraph::new(lines).style(Style::default().bg(palette::panel())),
        body,
    );
}

/// The settings list: one list, grouped, the row under the cursor lit. A changeable row
/// ends in the two arrows that change it; a row that only reads has no arrows, so the
/// list never looks like it is hiding a control.
/// What a settings row's tail promises, and nothing more: nothing for a row that only reads, the
/// key that opens it for a row that opens a prompt or a picker, the arrows for a value that changes
/// where it sits. 10.16 asks that a row that only reads has no arrows, so the list never looks like
/// it is hiding a control; the same rule runs the other way, and `status`, `save to` and
/// `workspaces` all drew arrows while opening something (review-log 421). Exhaustive on purpose: a
/// new kind cannot arrive without someone choosing its promise. The arrows are the ones 10.15 draws,
/// which are the keys themselves (review-log 743).
fn setting_tail(kind: SettingKind) -> &'static str {
    match kind {
        SettingKind::ReadOnly => "",
        SettingKind::Diagnostics
        | SettingKind::SignOut
        | SettingKind::Status
        | SettingKind::SaveTo
        | SettingKind::Keywords
        | SettingKind::QuietHours
        | SettingKind::Workspaces => "  \u{23ce}",
        SettingKind::Presence
        | SettingKind::Dnd
        | SettingKind::ThreadWidth
        | SettingKind::HistoryPage
        | SettingKind::HistoryWindow
        | SettingKind::ShowPresence
        | SettingKind::CollapseLines
        | SettingKind::Timestamps
        | SettingKind::Density
        | SettingKind::Previews
        | SettingKind::CacheBudget
        | SettingKind::Notify
        | SettingKind::Theme
        | SettingKind::Pref => "  ← →",
    }
}

/// How wide the settings label column is: as wide as the longest label up to 32 columns, and never
/// so wide that the value column is left with less than seven (review-log 629).
fn settings_label_width(longest: usize, width: usize) -> usize {
    longest.clamp(20, 32).min(width.saturating_sub(8)).max(6)
}

fn draw_settings(f: &mut Frame, area: Rect, app: &App) {
    // The rows come first and the box is drawn to them (review-log 347).
    let pane = area;
    let area = box_inner(box_rect(pane, None));
    let rows = app.settings();
    let width = area.width as usize;
    let mut lines: Vec<Line> = Vec::new();
    // Which line the cursor's row landed on, so the window below can keep it in view: a
    // list longer than the pane used to run off the bottom with the cursor on a row that
    // was not drawn at all.
    let mut cursor_line = 0;
    // The label column is as wide as the longest label, so a preference's own dotted name does not
    // run into its value (review-log 374). Capped at 30, because one long name must not push every
    // value off the row.
    let longest = rows
        .iter()
        .map(|r| crate::text::width(&r.label) + 2)
        .max()
        .unwrap_or(0);
    // The label column gives way before the value does. At 24x14 the box gives 16 columns and a
    // twenty-column label left nothing for the value, so every row read `presence   …`
    // (review-log 629).
    let label_w = settings_label_width(longest, width);
    for (i, row) in rows.iter().enumerate() {
        if i == 0 || rows[i - 1].group != row.group {
            // the ink of the sidebar's heads: in `accent` four of them outshone the cursor
            // (review-log 718).
            lines.push(Line::from(Span::styled(
                format!(" {}", row.group),
                Style::default().fg(palette::faint()).bg(palette::panel()),
            )));
        }
        // Taken after the group heading, so the line remembered is the row's own and not
        // the heading's: the heading is one line higher and would scroll a row early.
        if i == app.settings_cursor {
            cursor_line = lines.len();
        }
        let here = i == app.settings_cursor;
        let bg = if here {
            palette::raised()
        } else {
            palette::panel()
        };
        // The indent gives way with the label column: three columns of indent under a sixteen-column
        // box left the value four (review-log 629).
        let indent = if width >= 24 { "   " } else { " " };
        // A label longer than the column is cut with a marked ellipsis; padded instead, it ran into
        // the value and `do not disturb` read as `do not disturb` with no value at all
        // (review-log 629).
        let cell = label_w;
        let label = format!(
            "{}{} ",
            indent,
            if crate::text::width(&row.label) <= cell {
                format!("{:<cell$}", row.label)
            } else {
                fit(&row.label, cell)
            }
        );
        // A row that opens something says so with the key that opens it, not with the arrows that
        // change a value: two different promises must not look the same (review-log 421).
        // The tail costs two columns and the value is the fact the row is for, so below the width
        // that leaves the value six it goes (review-log 629).
        let tail = if width.saturating_sub(label_w + 8) >= 6 {
            setting_tail(row.kind).to_string()
        } else {
            String::new()
        };
        // columns and not bytes: an arrow is three bytes, and the value would be cut for the difference.
        let room = width.saturating_sub(label.len() + crate::text::width(&tail) + 1);
        // the cursor's block is in the first column of the indent, where every other list has it.
        let label = fit(&label, width.saturating_sub(1));
        let label = label.strip_prefix(' ').unwrap_or_default();
        lines.push(Line::from(vec![
            Span::styled(
                if here { glyph::FOCUS } else { " " },
                Style::default().fg(palette::accent()).bg(bg),
            ),
            // the label is what a row is found by, so it is `text` as the rows of every list are. the
            // value is one step under it, or the two columns run together. neither changes with the
            // cursor (review-log 718).
            Span::styled(
                label.to_string(),
                Style::default().fg(palette::text()).bg(bg),
            ),
            Span::styled(
                format!("{} ", fit(&row.value, room)),
                Style::default().fg(palette::dim()).bg(bg),
            ),
            Span::styled(tail, Style::default().fg(palette::faint()).bg(bg)),
        ]));
    }
    // The hint keeps its line and the rows take what is left of the box: the head is one of those
    // lines, which is why the window is two short of the box rather than one.
    let room = (area.height as usize).saturating_sub(2).max(1);
    let start = if cursor_line >= room {
        cursor_line + 1 - room
    } else {
        0
    };
    let total = lines.len();
    let mut shown: Vec<Line> = lines.into_iter().skip(start).take(room).collect();
    // The footer is written after the layout, because what it can say depends on the width the box
    // ended up with (review-log 385).
    shown.push(Line::from(Span::styled(
        String::new(),
        Style::default().fg(palette::faint()),
    )));
    // The box's title says `settings`, so the head row that said it again is gone and its row went
    // to the list, the way the diagnostics, drafts and channel info boxes lost theirs (review-log
    // 529, 532, 533, 537). Only the box's own two rows are added.
    let area = overlay_sized(f, pane, app, Some("settings"), shown.len() as u16);
    let body = area;
    // Built once the box has a width: what it says depends on how much room it has, and the numbers
    // come before the keys (review-log 385).
    if let Some(last) = shown.last_mut() {
        *last = Line::from(Span::styled(
            settings_hint(start, room, total, body.width as usize),
            Style::default().fg(palette::faint()),
        ));
    }
    fill_picked(&mut shown, body.width as usize);
    f.render_widget(
        Paragraph::new(shown).style(Style::default().bg(palette::panel())),
        body,
    );
}

/// The keymap, one page at a time. A line with no key is a group heading, so the list
/// reads as four short lists rather than thirty rows.
/// The settings hint line, which says how much of the list is out of sight: a screen that
/// silently hides half its rows looks like a screen that only has half the rows.
/// The line under the file picker and the react picker while either has the keys. Both were one raw
/// string, and at 40 columns the box cut them to `\u2026 backspace` and `\u2026 arrows move`, so neither named
/// a way out (review-log 605). The middle key gives way before the way out does.
fn pick_hint(reacting: bool, width: usize) -> String {
    let rows: [&str; 3] = if reacting {
        [
            " ⏎ react · ⌫ unreact · arrows move · esc cancel",
            " ⏎ react · ⌫ unreact · esc cancel",
            " ⏎ react · esc cancel",
        ]
    } else {
        [
            " ⏎ take · type to narrow · backspace up · esc cancel",
            " ⏎ take · backspace up · esc cancel",
            " ⏎ take · esc cancel",
        ]
    };
    for row in rows {
        if crate::text::width(row) <= width {
            return row.to_string();
        }
    }
    fit(rows[2], width)
}

/// The footer of an overlay that names keys, as the rows it needs: one row when the whole list
/// fits, two when it does not, and - when even two rows are too narrow - the tail of the list
/// dropped whole. A footer the box cuts ends a key mid-word (`esc canc`) and takes whatever came
/// after it with no sign, which is a key silently lost (review-log 551). The segments go in the
/// order they may be dropped, so the ones left last are the keys a person can guess.
fn key_footer_rows(segments: &[&str], width: usize) -> Vec<String> {
    let mut rows: Vec<String> = Vec::new();
    let mut current = String::new();
    for segment in segments {
        let piece = if current.is_empty() {
            format!(" {}", segment)
        } else {
            format!(" \u{00b7} {}", segment)
        };
        if current.is_empty() || crate::text::width(&current) + crate::text::width(&piece) <= width
        {
            current.push_str(&piece);
        } else if rows.is_empty() {
            rows.push(std::mem::take(&mut current));
            current = format!(" {}", segment);
        } else {
            // Two rows are all an overlay footer gets: the rest of the list goes, whole.
            break;
        }
    }
    if !current.is_empty() {
        rows.push(current);
    }
    rows
}

/// The emoji overlay's footer segments, in the order they may be dropped: the action first, then the
/// way out, then the extras. Both modes listed `esc cancel` last, and `key_footer_rows` drops the
/// tail whole, so a 40-column box named the tone keys and never named how to leave (review-log 603).
fn emoji_footer_rows(insert: bool, width: usize) -> Vec<String> {
    let segments: &[&str] = if insert {
        &[
            "⏎ insert",
            "esc cancel",
            "1-6 tone",
            "type to filter",
            "arrows move",
        ]
    } else {
        &[
            "⏎ react",
            "⌫ unreact",
            "esc cancel",
            "1-6 tone",
            "type to filter",
        ]
    };
    let rows = key_footer_rows(segments, width);
    if rows.iter().any(|row| row.contains("esc")) {
        return rows;
    }
    // Narrow enough that the fill dropped the way out: one row, the action and the exit, with the
    // label cut to `esc` so both fit (review-log 615, 616).
    let short: &[&str] = if insert {
        &["\u{23ce} insert", "esc"]
    } else {
        &["\u{23ce} react", "esc"]
    };
    key_footer_rows(short, width)
}

/// The footer of an overlay, cut to the width the box ended up with. The box is sized from the
/// lines, so its width is only known after the layout - which is why the footer is written first and
/// fitted here rather than guessed at beforehand (review-log 384).
fn fit_last_hint(lines: &mut [Line<'static>], width: usize) {
    let Some(last) = lines.last_mut() else {
        return;
    };
    let text: String = last.spans.iter().map(|s| s.content.clone()).collect();
    *last = Line::from(Span::styled(
        fit_hint(&text, width),
        Style::default().fg(palette::faint()),
    ));
}

/// A hint line cut to the width it has. `fit` would leave it ending on the separator it stopped
/// at - `arrows move ·` - which reads as if the rest of it is missing rather than cut, so the cut
/// lands before the last separator and says so with an ellipsis (review-log 384).
fn fit_hint(text: &str, width: usize) -> String {
    if crate::text::width(text) <= width {
        return text.to_string();
    }
    let room = width.saturating_sub(1);
    let mut head = String::new();
    let mut used = 0;
    for ch in text.chars() {
        let w = crate::text::width(&ch.to_string());
        if used + w > room {
            break;
        }
        head.push(ch);
        used += w;
    }
    let head = head
        .trim_end_matches(|c: char| c == ' ' || c == '\u{00b7}' || c == ',' || c == '/')
        .trim_end();
    format!("{}\u{2026}", head)
}

/// The settings key line, in 5.2's order: what the line does, then the way out. 385 dropped the
/// keys to keep the count; 598 reverses that on 5.2, so the keys have a ladder of their own and the
/// count is what gives way.
fn settings_keys(width: usize) -> String {
    let full = " j/k move \u{00b7} h/l change \u{00b7} esc closes";
    if crate::text::width(full) <= width {
        return full.to_string();
    }
    let short = " h/l change \u{00b7} esc closes";
    if crate::text::width(short) <= width {
        return short.to_string();
    }
    // The change keys are what a settings row is for, so the label shortens before the key goes
    // (review-log 608).
    let short = " h/l change · esc";
    if crate::text::width(short) <= width {
        return short.to_string();
    }
    let least = " esc closes";
    if crate::text::width(least) <= width {
        return least.to_string();
    }
    fit_hint(least, width)
}

fn settings_hint(start: usize, room: usize, total: usize, width: usize) -> String {
    // The keys that change a value are `h`/`l`, which 10.16 names, and the footer named neither:
    // `enter changes` described the value rows and hid the two keys a person would reach for. `enter`
    // is not named here because the row's own tail already says whether it opens something (`  ⏎`)
    // or is changed with arrows (`  ← →`). A footer long enough to hold four keys once lost all of
    // them to the count at 100x34 (review-log 411); the count is what gives way now (review-log 598).
    let keys = settings_keys(width);
    let mut counts = String::new();
    if start > 0 {
        counts.push_str(&format!(" · {} above", start));
    }
    if start + room < total {
        counts.push_str(&format!(" · {} below", total - (start + room)));
    }
    let full = format!("{}{}", keys, counts);
    if crate::text::width(&full) <= width {
        return full;
    }
    // 5.2 wins everywhere, and this reverses review-log 385: a box a person cannot leave is worse
    // than a count they cannot see, and the count is still in the list the pane is showing
    // (review-log 598). `settings_keys` fits the width on its own, so this always has an answer.
    keys
}

/// The search prompt's footer, in the same priority order as the settings one: what the line does,
/// then the way out, then the alternative. At 40 columns the kind switch is what goes - `tab` is on
/// the help page and `esc` is the way out of a mode entered by accident (review-log 386).
fn search_hint(width: usize) -> String {
    let full = " \u{23ce} search \u{00b7} tab messages or files \u{00b7} esc cancel";
    if crate::text::width(full) <= width {
        return full.to_string();
    }
    let short = " \u{23ce} search \u{00b7} esc cancel";
    if crate::text::width(short) <= width {
        return short.to_string();
    }
    // At 24x14 the composer gives 21 columns and this read `\u23ce search \u00b7 esc canc\u2026`, a way out cut
    // mid-word (review-log 637). The word `cancel` goes before the way out does.
    let narrow = " \u{23ce} search \u{00b7} esc";
    if crate::text::width(narrow) <= width {
        return narrow.to_string();
    }
    fit_hint(" esc cancel", width)
}

/// The first row an answer list shows, so the selected row is always on screen. The local kinds
/// count what the directory holds, which is longer than a short pane, and the cursor walked off the
/// bottom while the list went on showing its first rows (review-log 573).
fn window_top(cursor: usize, visible: usize) -> usize {
    if visible == 0 || cursor < visible {
        0
    } else {
        cursor + 1 - visible
    }
}

/// The head's right-hand word over an answer. 10.8's `searching` state puts `\u{27f3}` in the header
/// while an ask is out: the count beside it would be the previous answer's, which is the thing the
/// state exists to stop a person reading as current (review-log 579).
fn search_head_right(kind: &str, found: u64, pending: bool) -> String {
    if pending {
        return format!(" {} \u{00b7} \u{27f3} ", kind);
    }
    format!(" {} \u{00b7} {} found ", kind, found)
}

/// 10.8's `searching` state keeps the previous answer up and dims it: still readable, clearly not
/// this query's. Dim rather than gone, and the dim is the only sign, so it carries at every width
/// (review-log 581).
fn search_ink(pending: bool) -> Style {
    if pending {
        Style::default().fg(palette::dim())
    } else {
        Style::default().fg(palette::text())
    }
}

/// A files answer that found nothing. The messages kind names what was asked
/// (`no results for "<query>"`) and the two local kinds name it too; the files kind said only
/// `nothing matched`, which leaves a person wondering whether the search ran at all
/// (review-log 580).
fn files_empty_note(query: &str) -> String {
    if query.trim().is_empty() {
        return "  no files. esc closes this.".to_string();
    }
    format!("  no files match \"{}\". esc closes this.", query.trim())
}

/// 10.8's `searching` state: an ask is out and nothing has come back yet, so the pane says that
/// rather than `no results`, which is a claim about an answer that has not arrived (review-log
/// 578).
fn search_empty_note(note: String, pending: bool, width: usize) -> String {
    if pending {
        return fit("  \u{27f3} searching\u{2026}", width);
    }
    fit(&note, width)
}

/// 10.8's filter chips: the filters typed into the query, shown under it when they are
/// recognised. The query is not rewritten - a chip is a view of the words, not a replacement for
/// them - and a word that is none of these forms stays in the query and gets no chip (review-log
/// 572).
fn search_chips(query: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for word in query.split_whitespace() {
        let lower = word.to_lowercase();
        for prefix in ["in:", "from:", "before:", "after:", "during:"] {
            if lower.starts_with(prefix) && word.len() > prefix.len() {
                out.push(word.to_string());
                break;
            }
        }
    }
    out
}

/// The key line under a search answer. The answer is a list with a focus edge, and it named
/// neither key it answers: that enter opens the row and that j/k move through it was nowhere
/// on the screen. The word on enter follows the kind, because a files answer saves the file
/// rather than opening a channel, and an answer with no rows drops enter rather than
/// promising a row that is not there (review-log 416).
fn search_answer_hint(kind: &str, empty: bool, width: usize) -> String {
    if empty {
        // One row, and two forms: the whole phrase when it fits, and a shorter word for the same
        // key when it does not. At 30 columns the line read `esc close · ctrl+f search...`,
        // cutting the key it was naming (review-log 571).
        let full = " esc close · ctrl+f search again";
        if crate::text::width(full) <= width {
            return full.to_string();
        }
        return key_footer_rows(&["esc close", "ctrl+f again"], width)
            .into_iter()
            .next()
            .unwrap_or_default();
    }
    let act = if kind == "files" {
        " \u{23ce} save"
    } else {
        " \u{23ce} open"
    };
    // 10.8's own footer names the key that changes what the answer is: `tab filters`. Tab cycles
    // the four kinds, which the spec calls the filters, and the line named neither Tab nor the
    // cycling, so the only place a person could learn it was the header's kind word (review-log
    // 574). It goes in after the movement keys and before the way out.
    let full = format!(
        "{} \u{00b7} j/k move \u{00b7} tab filters \u{00b7} esc close \u{00b7} ctrl+f search again",
        act
    );
    if crate::text::width(&full) <= width {
        return full;
    }
    // The way back to the box goes before the key that changes the answer: a person reading a
    // short line needs to know the answer can become another kind more than they need the
    // shortcut that reopens the box they just left.
    let no_again = format!(
        "{} \u{00b7} j/k move \u{00b7} tab filters \u{00b7} esc close",
        act
    );
    if crate::text::width(&no_again) <= width {
        return no_again;
    }
    let short = format!("{} \u{00b7} j/k move \u{00b7} esc close", act);
    if crate::text::width(&short) <= width {
        return short;
    }
    let least = format!("{} \u{00b7} esc close", act);
    if crate::text::width(&least) <= width {
        return least;
    }
    fit_hint(&least, width)
}

/// The parts of a search row - author, channel, words - fitted to the box the answer got. The words
/// are the answer, so a third of the row is theirs before anything else is placed. The date goes
/// whole, then the author is cut to a share, and the channel goes last: a result out of context is
/// not a result. At 40 columns the row used to spend twelve columns on `Alice Mehta` and leave the
/// answer two (review-log 386).
fn search_row(
    width: usize,
    who: &str,
    mark: &str,
    channel: &str,
    stamp: &str,
) -> (String, String, String) {
    let keep = (width / 3).max(6);
    // The author is a share of the row rather than a fixed twelve: at 40 columns twelve columns of
    // name is nearly half of it.
    let author = format!(" {} ", fit(who, (width / 4).clamp(4, 12)));
    // The date is the last thing on the row and it gives way whole: `2025-12-1` is not a date, it
    // is a wrong one. Same rule as the status line's count (review-log 367).
    let mut stamp = stamp.to_string();
    if width.saturating_sub(crate::text::width(&author) + 3 + keep) < crate::text::width(&stamp) {
        stamp.clear();
    }
    let name_room = width
        .saturating_sub(crate::text::width(&author) + crate::text::width(&stamp) + 3 + keep)
        .max(6);
    let where_ = format!(" {}{} ", mark, fit(channel, name_room.saturating_sub(2)));
    (author, where_, stamp)
}

/// the mark and the name of the place a hit is from. every hit had `#`, so a private channel read as a
/// public one and a dm as a channel named by an id: slack's name for a dm in a search answer is the
/// person's id, so a dm the sidebar has takes its name from there (4.3, review-log 745).
fn hit_place<'a>(app: &'a App, hit: &'a crate::app::SearchHit) -> (&'static str, &'a str) {
    match app.rows.iter().find(|r| r.id == hit.channel_id) {
        Some(r) if matches!(r.kind, RowKind::Dm | RowKind::GroupDm) => {
            (kind_mark(r.kind), r.name.as_str())
        }
        Some(r) => (kind_mark(r.kind), hit.channel_name.as_str()),
        None => (glyph::CHANNEL, hit.channel_name.as_str()),
    }
}

/// the note of an answer with no rows, on the middle row of the pane as 6's table asks. it starts at the
/// left, as the empty channel's does (review-log 741, 745).
fn push_search_note(lines: &mut Vec<Line>, height: usize, note: String) {
    while lines.len() < height / 2 {
        lines.push(Line::from(""));
    }
    lines.push(Line::from(Span::styled(
        note,
        Style::default().fg(palette::faint()),
    )));
}

/// The channel browser's head: how many channels came back, and whether there is another page. Both
/// are state, so at 40 columns the note is shortened before either fact is dropped: ` channels ·
/// 3 · more below` came out as ` channels · 3 · more belo` there, cut in the middle of a word with
/// nothing saying it was cut (review-log 388).
fn browse_head(count: &str, more: bool, width: usize) -> String {
    let full = if more {
        format!(" channels \u{00b7} {} \u{00b7} more below", count)
    } else {
        format!(" channels \u{00b7} {}", count)
    };
    if crate::text::width(&full) <= width {
        return full;
    }
    if more {
        let short = format!(" channels \u{00b7} {} \u{00b7} more", count);
        if crate::text::width(&short) <= width {
            return short;
        }
    }
    let count_only = format!(" channels \u{00b7} {}", count);
    if crate::text::width(&count_only) <= width {
        return count_only;
    }
    fit_hint(&count_only, width)
}

/// The channel browser's key line, in the same priority order as the search footer: what the line
/// does, then the way out, then the movement keys (review-log 388).
fn browse_keys(width: usize) -> String {
    let full = " \u{23ce} open or join \u{00b7} j/k move \u{00b7} esc close";
    if crate::text::width(full) <= width {
        return full.to_string();
    }
    let short = " \u{23ce} open or join \u{00b7} esc close";
    if crate::text::width(short) <= width {
        return short.to_string();
    }
    let least = " \u{23ce} open \u{00b7} esc close";
    if crate::text::width(least) <= width {
        return least.to_string();
    }
    fit_hint(least, width)
}

/// The channel browser's footer: the keys, then the state of the list - whether a page is behind the
/// last row and how much of the list is out of sight. 10.20 asks for a paged list, and the head said
/// `more below` while nothing on the screen said which key fetched it: the member list has said
/// `more members \u00b7 j loads them` since 341 (review-log 422). The keys come first and the state
/// gives way: `j loads more` is worth saying, but not at the price of `esc close` (review-log 597).
fn browse_footer(start: usize, shown: usize, total: usize, more: bool, width: usize) -> String {
    let mut state = String::new();
    if more {
        state.push_str(" \u{00b7} j loads more");
    }
    if start > 0 {
        state.push_str(&format!(" \u{00b7} {} above", start));
    }
    // What is below the window is the rest of the list after the rows that were drawn, not the rest
    // after the rows in the list: `start` is where the window began, and the first version of this
    // said `60 below` on a list of 80 with 20 rows drawn from row 30 (review-log 422).
    if start + shown < total {
        state.push_str(&format!(" \u{00b7} {} below", total - (start + shown)));
    }
    let keys = browse_keys(width);
    let full = format!("{}{}", keys, state);
    if crate::text::width(&full) <= width {
        return full;
    }
    // The keys win over the state. At 40 columns the old fallback returned the state alone, so the
    // browser's line read `j loads more` and lost `esc close` - the cheapest key on the line kept,
    // the way out dropped (review-log 597). `browse_keys` always fits the width on its own, so this
    // always has an answer.
    keys
}

/// A list pane's footer: the keys, then how much of the list is out of sight. The pins and bookmarks
/// panes scrolled their windows without saying so, and cut their key line raw in a narrow box - the
/// settings footer has counted since 411 and the browser since 422, and a list that silently hides
/// half its rows looks like a list that only has half its rows (review-log 430).
fn list_footer(keys: &str, start: usize, shown: usize, total: usize, width: usize) -> String {
    let mut state = String::new();
    if start > 0 {
        state.push_str(&format!(" \u{00b7} {} above", start));
    }
    if start + shown < total {
        state.push_str(&format!(" \u{00b7} {} below", total - (start + shown)));
    }
    let full = format!("{}{}", keys, state);
    if crate::text::width(&full) <= width {
        return full;
    }
    // A key is dropped whole before the line is cut. In every one of these footers the middle
    // segment is the movement keys and the first and last are the action and the way out, which are
    // the two that have to survive: at 40 columns these panes read `esc cl…`, a way out nobody can
    // read (review-log 553).
    let parts: Vec<&str> = keys.split(" · ").collect();
    if parts.len() > 2 {
        let kept = format!("{} · {}{}", parts[0], parts[parts.len() - 1], state);
        if crate::text::width(&kept) <= width {
            return kept;
        }
        // Then the action goes too, before the way out is cut: at 24x14 the box gives a list pane
        // 16 columns and the pins footer read `⏎ jump · j/k m…` with no way out on it at all
        // (review-log 635).
        let least = format!(" {}{}", parts[parts.len() - 1], state);
        if crate::text::width(&least) <= width {
            return least;
        }
    }
    // The numbers are the state of the list; the keys are documentation, and documentation is what
    // gives way in a narrow box (review-log 385).
    let state = state.trim_start_matches(" \u{00b7} ").trim();
    if !state.is_empty() {
        let state = format!(" {}", state);
        if crate::text::width(&state) <= width {
            return state;
        }
        return fit_hint(&state, width);
    }
    fit_hint(&full, width)
}

/// `list_footer` for a box whose way out outlives its counts: that one keeps the numbers when only one
/// of the two fits.
fn box_footer(keys: &str, start: usize, shown: usize, total: usize, width: usize) -> String {
    let line = list_footer(keys, start, shown, total, width);
    if line.contains("esc") {
        return line;
    }
    list_footer(keys, 0, total, total, width)
}

/// The workspace picker's key line: what the line does, then the way out, then the extras that only
/// fit in a wide box (review-log 389).
fn workspaces_keys(width: usize) -> String {
    let full = " enter switches \u{00b7} a connects all \u{00b7} esc closes";
    if crate::text::width(full) <= width {
        return full.to_string();
    }
    // 5.2 wins over 389's order (review-log 607): the action and the way out share one row before
    // either is dropped, and below that the way out is what survives. At 21 columns the picker now
    // says `esc closes` alone, which is the trade his ruling asks for - the head still says
    // `workspaces · 2`, and `enter` is the one key a list like this is for.
    let both = " enter switches \u{00b7} esc closes";
    if crate::text::width(both) <= width {
        return both.to_string();
    }
    // A picker's job is the switch key, so the labels shorten rather than the key disappearing
    // (his call, review-log 608): `\u{23ce} switch \u{00b7} esc` fits 21 columns and names both.
    let short = " \u{23ce} switch \u{00b7} esc";
    if crate::text::width(short) <= width {
        return short.to_string();
    }
    let least = " esc closes";
    if crate::text::width(least) <= width {
        return least.to_string();
    }
    fit_hint(least, width)
}

fn draw_help(f: &mut Frame, area: Rect, app: &App) {
    // At 20x6 the pane is two rows tall and 80% of two rows is a box with no interior: a frame that
    // says nothing at all. One line says what the pane is and what to do about it (review-log 538).
    if area.height < 3 {
        // The rest of the row too, as in `box_draw`'s own version of this line.
        clear_to_paper(f, area);
        f.render_widget(
            Paragraph::new(Line::from(Span::styled(
                " help \u{b7} widen the window",
                Style::default().fg(palette::dim()).bg(palette::ground()),
            ))),
            area,
        );
        return;
    }
    // The box is drawn in the area it is given, which `draw_main` makes window-wide: the band is not
    // cleared first, because the overlay paints it and a `Clear` here erased the sidebar behind the
    // box instead of leaving it dimmed (review-log 538).
    let area = overlay(f, area, app, Some("help"));
    // A page is what fits: the head, the query line when there is one, the keys, and the footer.
    let query_line = app.help_searching || !app.help_query.is_empty();
    let rows = (area.height as usize)
        .saturating_sub(if query_line { 4 } else { 3 })
        .max(1);
    app.help_rows.set(rows);
    // 10.16: the keymap is searchable with `/`. The page counts what the query left, not the whole
    // table, or a filtered page would say `page 1 of 4` with one page of rows (review-log 419).
    let listed = app.help_lines();
    let pages = listed.len().div_ceil(rows);
    let [head, body] = Layout::vertical([Constraint::Length(1), Constraint::Min(0)]).areas(area);
    f.render_widget(
        Paragraph::new(Line::from(Span::styled(
            help_head(
                app.help_page + 1,
                pages,
                if app.help_query.is_empty() {
                    None
                } else {
                    Some(listed.len())
                },
                head.width as usize,
            ),
            Style::default().fg(palette::text()).bg(palette::panel()),
        )))
        .style(Style::default().bg(palette::panel())),
        head,
    );
    let mut lines: Vec<Line> = Vec::new();
    // The line being typed, before the rows it filters, so a keystroke is visible as a keystroke
    // rather than as rows quietly vanishing (review-log 415, 419).
    if query_line {
        lines.push(typed_line(
            " / ",
            &app.help_query,
            app.help_searching,
            body.width as usize,
        ));
    }
    if listed.is_empty() {
        lines.push(Line::from(Span::styled(
            format!(" nothing in the keymap matches \"{}\"", app.help_query),
            Style::default().fg(palette::faint()).bg(palette::panel()),
        )));
    }
    for (key, what) in listed.iter().skip(app.help_page * rows).take(rows) {
        if key.is_empty() {
            // the ink of the sidebar's heads, under the `dim` of what a key does (review-log 718).
            lines.push(Line::from(Span::styled(
                format!(" {}", what),
                Style::default().fg(palette::faint()).bg(palette::panel()),
            )));
            continue;
        }
        lines.push(Line::from(vec![
            Span::styled(
                format!(" {:<18}", key),
                Style::default().fg(palette::text()).bg(palette::panel()),
            ),
            Span::styled(
                format!("{} ", fit(what, (area.width as usize).saturating_sub(21))),
                Style::default().fg(palette::dim()).bg(palette::panel()),
            ),
        ]));
    }
    // The footer names the two keys the pane answers and the one it answered without saying so.
    // While the line is open the keys are different, and it says those instead (review-log 419).
    let hint = help_hint(app.help_searching, body.width as usize);
    lines.push(Line::from(Span::styled(
        hint,
        Style::default().fg(palette::faint()),
    )));
    fit_last_hint(&mut lines, body.width as usize);
    f.render_widget(
        Paragraph::new(lines).style(Style::default().bg(palette::panel())),
        body,
    );
}

/// The help pane's key line, in 5.2's order: the pane's own keys, then the way out. At 40 columns
/// the line was cut to `j/k pages · / searches · e…`, so the one key a person needs to leave a pane
/// they opened by accident was the part the cut took (review-log 601).
fn help_hint(searching: bool, width: usize) -> String {
    let rows: [&str; 3] = if searching {
        [
            " type to search · ⏎ keeps it · esc clears",
            " type to search · esc clears",
            " type · esc",
        ]
    } else {
        [
            " j/k pages · / searches · esc closes",
            " j/k pages · esc closes",
            " j/k · esc",
        ]
    };
    for row in rows {
        if crate::text::width(row) <= width {
            return row.to_string();
        }
    }
    fit(rows[2], width)
}

/// The person card's key line: the two keys that act on the person, then the way out, and the
/// action keys give way before the way out does (review-log 602).
fn person_keys(loading: bool, width: usize) -> String {
    let rows: [&str; 3] = if loading {
        [" esc closes", " esc closes", " esc closes"]
    } else {
        [
            " ⏎ message · @ mention · esc closes",
            " ⏎ message · esc closes",
            " ⏎ · esc",
        ]
    };
    for row in rows {
        if crate::text::width(row) <= width {
            return row.to_string();
        }
    }
    fit(rows[2], width)
}

/// The reaction detail: one line per emoji with the people who used it, wrapped to the
/// pane so a popular message does not hide its own names.
fn draw_reactions(f: &mut Frame, area: Rect, app: &App) {
    // The rows come first and the box is drawn to them, so a message with one reaction is a small
    // box rather than a pane-sized one with two rows at the top (review-log 342).
    let pane = area;
    let area = box_inner(box_rect(pane, None));
    let mut lines: Vec<Line> = Vec::new();
    if !app.reactions_asked {
        lines.push(Line::from(Span::styled(
            "  loading",
            Style::default().fg(palette::faint()),
        )));
    } else if app.reactions_detail.is_empty() {
        lines.push(Line::from(Span::styled(
            "  no reactions on this message",
            Style::default().fg(palette::faint()),
        )));
    }
    for (name, people) in &app.reactions_detail {
        // The glyph and the count, the same way the row under a message draws it: a pane listing
        // `:tada: 2` beside a row showing the emoji reads as two different reactions (review-log
        // 407).
        lines.push(Line::from(Span::styled(
            format!(" {} {}", reaction_glyph(name), people.len()),
            Style::default().fg(palette::text()).bg(palette::panel()),
        )));
        if people.is_empty() {
            continue;
        }
        lines.push(Line::from(Span::styled(
            format!(
                "    {}",
                fit(&people.join(", "), (area.width as usize).saturating_sub(6))
            ),
            Style::default().fg(palette::dim()).bg(palette::panel()),
        )));
    }
    lines.push(Line::from(Span::styled(
        " esc closes",
        Style::default().fg(palette::faint()),
    )));
    // 7.1 caps this box at its share of the pane, and when the cap bound, the row that fell off the
    // bottom was the way out: the box was drawn at its ceiling and the last line went with it
    // (review-log 631). The footer is kept and the list loses its last rows with a count instead.
    let body = ((pane.height as u32 * 8 / 10) as usize).saturating_sub(2);
    if body >= 3 && lines.len() > body {
        let footer = lines.pop();
        let keep = body.saturating_sub(2);
        let dropped = lines.len().saturating_sub(keep);
        lines.truncate(keep);
        lines.push(Line::from(Span::styled(
            format!(" and {} more", dropped),
            Style::default().fg(palette::faint()).bg(palette::panel()),
        )));
        if let Some(footer) = footer {
            lines.push(footer);
        }
    }
    // The border said `reactions` and the head said `reactions · 0`: one title, and the copy
    // with the count is the one to keep (review-log 555). It is in the border now, as every box's is.
    let title = format!("reactions · {}", app.reactions_detail.len());
    let body = overlay_sized(f, pane, app, Some(&title), lines.len() as u16);
    f.render_widget(
        Paragraph::new(lines).style(Style::default().bg(palette::panel())),
        body,
    );
}

/// The drafts list: one line per cloud draft with the channel it belongs to and the
/// first of its words, which is how a person recognises their own half-written message.
fn draw_drafts(f: &mut Frame, area: Rect, app: &App) {
    // 7.1: an overlay is a centred box on `raised`, and the drafts pane was still one of the
    // interim full-pane views the spec names. The rows come first and the box is drawn to them,
    // the way settings does it (review-log 523).
    let pane = area;
    // Same rule as the browser (230): no count before the answer that carries it. The count lives
    // in the box's title now, because the head row said `drafts` under a box titled `drafts`
    // (review-log 532).
    let count = if app.drafts_open {
        // The list's own length, cloud and local together: a count that leaves out the rows under it
        // is a count arguing with its own pane (review-log 427).
        app.draft_rows().len().to_string()
    } else {
        "?".to_string()
    };
    let box_title = format!("drafts · {}", count);
    // `box_draw` draws the box alone.
    dim_behind(f, pane, app);
    let area = box_draw(f, box_rect(pane, None), app, Some(&box_title));
    let body = area;
    let height = body.height as usize;
    let mut lines: Vec<Line> = Vec::new();
    let rows = app.draft_rows();
    if !app.drafts_open {
        lines.push(Line::from(Span::styled(
            "  loading",
            Style::default().fg(palette::faint()),
        )));
    } else if rows.is_empty() {
        lines.push(Line::from(Span::styled(
            "  no drafts",
            Style::default().fg(palette::faint()),
        )));
    }
    let first = app.draft_cursor.saturating_sub(height.saturating_sub(2));
    for (i, row) in rows.iter().enumerate().skip(first) {
        let selected = i == app.draft_cursor;
        let bg = if selected {
            palette::raised()
        } else {
            palette::panel()
        };
        let edge = if selected {
            Span::styled(glyph::FOCUS, Style::default().fg(palette::accent()).bg(bg))
        } else {
            Span::raw(" ")
        };
        let name = app
            .rows
            .iter()
            .find(|r| r.id == row.channel)
            .map(|r| r.name.clone())
            .unwrap_or_else(|| row.channel.clone());
        // 1.x: the list says which drafts are only on this device.
        let note = if row.local { " on this device" } else { "" };
        let words = row.text.replace('\n', " ");
        let width = (area.width as usize).saturating_sub(4 + name.len() + note.len());
        lines.push(Line::from(vec![
            edge,
            Span::styled(
                format!(" {} {}", fit(&name, 20), fit(&words, width)),
                Style::default().fg(palette::text()).bg(bg),
            ),
            Span::styled(
                note.to_string(),
                Style::default().fg(palette::faint()).bg(bg),
            ),
        ]));
        if lines.len() + 1 >= height {
            break;
        }
    }
    lines.push(Line::from(Span::styled(
        drafts_keys(area.width as usize),
        Style::default().fg(palette::faint()),
    )));
    fill_picked(&mut lines, body.width as usize);
    f.render_widget(
        Paragraph::new(lines).style(Style::default().bg(palette::panel())),
        body,
    );
}

/// The drafts pane's key line: the action, then the way out, and the movement keys only when there
/// is room for them. The line was one raw string, and the box clipped it at 40 columns to
/// `esc clo` - no ellipsis, no readable way out (review-log 600).
fn drafts_keys(width: usize) -> String {
    let full = " ⏎ open · j/k move · esc close";
    if crate::text::width(full) <= width {
        return full.to_string();
    }
    let short = " ⏎ open · esc close";
    if crate::text::width(short) <= width {
        return short.to_string();
    }
    // At 24x14 the box is 16 columns and `esc close` was cut to `esc c…` - the way out named and
    // then chopped (review-log 623). The action keeps its glyph and the way out keeps its name.
    let narrow = " ⏎ open · esc";
    if crate::text::width(narrow) <= width {
        return narrow.to_string();
    }
    fit(" esc close", width)
}

/// One row of 10.21's file list: the name, the size, the date it was shared and who shared it. The
/// name is what a person came for, so the fields give way in that order - the author first, then the
/// date, then the size - and only the name is ever cut, with a marked ellipsis (review-log 641).
fn file_row(app: &App, file: &crate::app::ChannelFile, width: usize) -> String {
    let name = if !file.name.is_empty() {
        file.name.clone()
    } else if !file.id.is_empty() {
        file.id.clone()
    } else {
        "?".to_string()
    };
    let size = file_size(file.bytes);
    let when = if file.created > 0 {
        time_of(&file.created.to_string(), "date")
    } else {
        String::new()
    };
    let who = if file.user_id.is_empty() {
        String::new()
    } else {
        app.name_of(&file.user_id)
    };
    // The spec's order is name, size, age, author, so the author is the field that gives way first
    // and the size is the last to go (ui-spec 10.21).
    let mut tail: Vec<&str> = Vec::new();
    if !size.is_empty() {
        tail.push(&size);
    }
    if !when.is_empty() {
        tail.push(&when);
    }
    if !who.is_empty() {
        tail.push(&who);
    }
    // The name keeps at least ten columns; when it cannot, the fields go one at a time from the
    // front, which is the order the spec gives them.
    let mut tail_text = tail.join("  ");
    while !tail.is_empty() && crate::text::width(&tail_text) + 11 > width {
        tail.pop();
        tail_text = tail.join("  ");
    }
    if tail_text.is_empty() {
        return format!(" {}", fit(&name, width.saturating_sub(1)));
    }
    let name_w = width.saturating_sub(crate::text::width(&tail_text) + 3);
    format!(" {}  {}", fit(&name, name_w), tail_text)
}

/// 10.21: the open channel's files, newest first, in a box the way every other pane is drawn. The
/// rows come first and the box is drawn to them (review-log 342).
/// 10.24's row: the handle a person types, then the group's name. The handle is the half that gets
/// typed, so it is the last thing cut: the name gives way first, and at a width too narrow for both
/// the row is the handle alone (review-log 651).
fn group_row(group: &(String, String, String), width: usize) -> String {
    let handle = format!("@{}", group.1);
    let handle_w = crate::text::width(&handle);
    if width <= handle_w + 2 {
        return fit(&handle, width);
    }
    format!(
        "{}{}",
        pad(&handle, handle_w + 2),
        fit(&group.2, width - handle_w - 2)
    )
}

/// 10.24: the workspace's user groups. A list of handles and the key that puts one in the draft,
/// because a group is something a person types rather than a page they read.
fn draw_groups(f: &mut Frame, area: Rect, app: &App) {
    let pane = area;
    let area = box_inner(box_rect(pane, None));
    let mut lines: Vec<Line> = Vec::new();
    let width = area.width as usize;
    if !app.groups_asked && app.groups.is_empty() {
        lines.push(Line::from(Span::styled(
            " asking the sidecar",
            Style::default().fg(palette::faint()).bg(palette::panel()),
        )));
    } else if app.groups.is_empty() {
        lines.push(Line::from(Span::styled(
            " no user groups here",
            Style::default().fg(palette::faint()).bg(palette::panel()),
        )));
    }
    // the footer is the one row that is not a group's.
    let room = (area.height as usize).saturating_sub(1).max(1);
    let first = window_top(app.groups_cursor, room);
    let shown = app.groups.len().saturating_sub(first).min(room);
    for (i, group) in app.groups.iter().enumerate().skip(first).take(room) {
        let row = group_row(group, width.saturating_sub(2));
        lines.push(list_row(i == app.groups_cursor, format!(" {}", row)));
    }
    lines.push(Line::from(Span::styled(
        box_footer(
            " enter mentions \u{00b7} j/k move \u{00b7} esc closes",
            first,
            shown,
            app.groups.len(),
            width,
        ),
        Style::default().fg(palette::faint()),
    )));
    // The count is only a count once there is an answer behind it: `groups · 0` over `asking the
    // sidecar` is the pane telling a person there are none while it is still asking (review-log 651).
    let title = if app.groups_asked && !app.groups.is_empty() {
        format!("groups \u{00b7} {}", app.groups.len())
    } else {
        "groups".to_string()
    };
    let area = overlay_sized(f, pane, app, Some(&title), lines.len() as u16);
    fill_picked(&mut lines, area.width as usize);
    f.render_widget(
        Paragraph::new(lines).style(Style::default().bg(palette::panel())),
        area,
    );
}

fn draw_files(f: &mut Frame, area: Rect, app: &App) {
    let pane = area;
    let area = box_inner(box_rect(pane, None));
    let mut lines: Vec<Line> = Vec::new();
    if !app.files_asked {
        lines.push(Line::from(Span::styled(
            " asking the sidecar",
            Style::default().fg(palette::faint()).bg(palette::panel()),
        )));
    } else if app.files.is_empty() && app.files_error.is_none() {
        lines.push(Line::from(Span::styled(
            " no files in this channel",
            Style::default().fg(palette::faint()).bg(palette::panel()),
        )));
    }
    let width = area.width as usize;
    // the rows under the files are paid for first. `end of the list` is said where the end is: with the
    // whole list in the box, or with the cursor on the last file.
    let total = app.files.len();
    let under = 1 + usize::from(app.files_loading) + usize::from(app.files_error.is_some());
    let room = (area.height as usize).saturating_sub(lines.len() + under);
    let ended = !app.files_loading
        && app.files_asked
        && app.files_next.is_empty()
        && total > 0
        && (total < room || app.files_cursor + 1 >= total);
    let room = room.saturating_sub(usize::from(ended)).max(1);
    let first = window_top(app.files_cursor, room);
    let shown = total.saturating_sub(first).min(room);
    for (i, file) in app.files.iter().enumerate().skip(first).take(room) {
        // the row begins with its own space, so it is one column short of the box and not two.
        let row = file_row(app, file, width.saturating_sub(1));
        lines.push(list_row(i == app.files_cursor, row));
    }
    if app.files_loading {
        lines.push(Line::from(Span::styled(
            " loading more\u{2026}",
            Style::default().fg(palette::faint()).bg(palette::panel()),
        )));
    } else if ended {
        lines.push(Line::from(Span::styled(
            " end of the list",
            Style::default().fg(palette::faint()).bg(palette::panel()),
        )));
    }
    if let Some(err) = &app.files_error {
        lines.push(Line::from(Span::styled(
            format!(" {}", fit(err, width.saturating_sub(1))),
            Style::default().fg(palette::warn()).bg(palette::panel()),
        )));
    }
    lines.push(Line::from(Span::styled(
        box_footer(
            " \u{23ce} opens \u{00b7} j/k move \u{00b7} y copies \u{00b7} esc closes",
            first,
            shown,
            total,
            width,
        ),
        Style::default().fg(palette::faint()),
    )));
    let channel = app
        .open_channel
        .and_then(|i| app.rows.get(i))
        .map(|r| r.name.clone())
        .unwrap_or_default();
    let title = format!("files \u{00b7} #{}", channel);
    let area = overlay_sized(f, pane, app, Some(&title), lines.len() as u16);
    fill_picked(&mut lines, area.width as usize);
    f.render_widget(
        Paragraph::new(lines).style(Style::default().bg(palette::panel())),
        area,
    );
}

/// The channel browser: every channel, with a mark on the ones the user is in, a lock
/// on the private ones, and a header that says how many more pages are behind.
fn draw_browse(f: &mut Frame, area: Rect, app: &App) {
    // The rows come first and the box is drawn to them (review-log 344).
    let pane = area;
    let area = box_inner(box_rect(pane, None));
    // A count is a claim about the world. Before the answer lands there is no number, and `0` over
    // a `loading` body reads as an empty browser that happens to still be loading.
    let count = if app.browse_asked {
        app.browse.len().to_string()
    } else {
        "?".to_string()
    };
    let height = area.height as usize;
    let mut lines: Vec<Line> = Vec::new();
    if !app.browse_asked {
        lines.push(Line::from(Span::styled(
            "  loading",
            Style::default().fg(palette::faint()),
        )));
    } else if app.browse.is_empty() {
        lines.push(Line::from(Span::styled(
            "  nothing came back",
            Style::default().fg(palette::faint()),
        )));
    }
    // the footer is a row of the box too. a row that is not counted here is the footer's, and it goes.
    let room = height.saturating_sub(1).max(1);
    let first = window_top(app.browse_cursor, room);
    // How many rows actually reached the screen, so the footer can say how many did not.
    let mut shown = 0usize;
    for (i, row) in app.browse.iter().enumerate().skip(first).take(room) {
        let selected = i == app.browse_cursor;
        let bg = if selected {
            palette::raised()
        } else {
            palette::panel()
        };
        let edge = if selected {
            Span::styled(glyph::FOCUS, Style::default().fg(palette::accent()).bg(bg))
        } else {
            Span::raw(" ")
        };
        let mark = if row.member { glyph::CHANNEL } else { " " };
        // What 10.20 asks the row to say: whether the person is in it, and how many people are in
        // it. The count comes off the same wire row as the name (review-log 413).
        let note = if row.archived {
            " archived".to_string()
        } else if !row.member {
            " join".to_string()
        } else if row.members > 0 {
            format!(" {} members", row.members)
        } else {
            String::new()
        };
        let width = (area.width as usize).saturating_sub(6 + note.len());
        lines.push(Line::from(vec![
            edge,
            Span::styled(
                format!(" {}{} {}", mark, fit(&row.name, width), note),
                Style::default().fg(palette::text()).bg(bg),
            ),
        ]));
        shown += 1;
    }
    lines.push(Line::from(Span::styled(
        browse_footer(
            first,
            shown,
            app.browse.len(),
            !app.browse_next.is_empty(),
            area.width as usize,
        ),
        Style::default().fg(palette::faint()),
    )));
    let title = browse_head(&count, !app.browse_next.is_empty(), area.width as usize);
    let body = overlay_sized(f, pane, app, Some(&title), lines.len() as u16);
    fit_last_hint(&mut lines, body.width as usize);
    fill_picked(&mut lines, body.width as usize);
    f.render_widget(
        Paragraph::new(lines).style(Style::default().bg(palette::panel())),
        body,
    );
}

/// The activity view: one row per channel Slack calls unread, its mention count, and a
/// header that says when the counts may be behind.
/// What an activity row says beside the channel's name: the mention count, or `muted`.
/// 470: it read `row.muted` alone, which is the workspace's mute, so a channel silenced with
/// `alt+m` looked live on the page a person opens to decide whether anything needs them. The
/// decision is a function of its own so a test can ask it directly, instead of hunting the
/// channel's name in a frame the sidebar draws too.
fn activity_mark(app: &App, row: &crate::app::ActivityRow) -> String {
    if row.mentions > 0 {
        format!(" {} {}", glyph::UNREAD, row.mentions)
    } else if row.muted || app.is_muted(&row.channel_id) {
        " muted".to_string()
    } else {
        String::new()
    }
}

fn draw_activity(f: &mut Frame, area: Rect, app: &App) {
    let pane = area;
    // No count before the answer that carries it (230, 231): `0 unread` over `loading` is a
    // number the pane has not been told.
    //
    // 10.11 draws three counts here - `threads 3 · mentions 2 · unreads 14` - and the pane drew the
    // number of rows it happened to hold, which is Slack's unread channel count only by accident
    // and says nothing about mentions (review-log 481). The threads are counted from the rows,
    // because the reply's thread list is what those rows are.
    let threads = app
        .activity
        .iter()
        .filter(|r| r.kind == crate::app::ActivityKind::Thread)
        .count();
    // 7.1: this pane is a box. The title says what the pane is and which filter is on, and the
    // header row carries the counts alone: `activity · ` in front of them made the line 58 columns
    // wide and a box over the main pane gives it 44 (review-log 524).
    let box_title = if app.activity_stale {
        "activity · counts may be behind".to_string()
    } else {
        format!("activity · filter {}", app.activity_filter.name())
    };
    // Round the box, as in the drafts pane.
    dim_behind(f, pane, app);
    let area = box_draw(f, box_rect(pane, None), app, Some(&box_title));
    let [head, body] = Layout::vertical([Constraint::Length(1), Constraint::Min(0)]).areas(area);
    // The counts, in the width the box gives them: at 24x14 the box is 16 columns and the full line
    // was clipped to `threads 0 · men` (review-log 625).
    let counts = if app.activity_asked {
        activity_counts(
            &threads.to_string(),
            &app.activity_mentions.to_string(),
            &app.activity_unreads.to_string(),
            head.width as usize,
        )
    } else {
        activity_counts("?", "?", "?", head.width as usize)
    };
    let title = counts;
    f.render_widget(
        Paragraph::new(Line::from(Span::styled(
            title,
            Style::default()
                .fg(if app.activity_stale {
                    palette::warn()
                } else {
                    palette::text()
                })
                .bg(palette::panel()),
        )))
        .style(Style::default().bg(palette::panel())),
        head,
    );
    let height = body.height as usize;
    let mut lines: Vec<Line> = Vec::new();
    if !app.activity_loaded {
        lines.push(Line::from(Span::styled(
            "  loading",
            Style::default().fg(palette::faint()),
        )));
    } else if app.activity.is_empty() {
        lines.push(Line::from(Span::styled(
            "  nothing unread",
            Style::default().fg(palette::faint()),
        )));
    }
    // The list the filter lets through, and the window on it: the cursor walks the visible
    // rows, so a filtered list starts at its own top rather than at a raw index into a list
    // that is no longer on screen.
    let visible = app.activity_visible();
    let first = app.activity_cursor.saturating_sub(height.saturating_sub(2));
    for (i, row) in visible.iter().enumerate().skip(first) {
        let selected = i == app.activity_cursor;
        let bg = if selected {
            palette::raised()
        } else {
            palette::panel()
        };
        // the block is `accent` only where the keys are: while they are on a message inside this row the
        // row keeps its place in `faint`, as the sidebar's open channel does (review-log 717).
        // until its messages have come there is none to be on, and the block stays as it was.
        let inside = app.activity_expanded.as_deref() == Some(row.channel_id.as_str())
            && app
                .activity_msg
                .is_some_and(|i| i < app.activity_messages.len());
        let block = if inside {
            palette::faint()
        } else {
            palette::accent()
        };
        let edge = if selected {
            Span::styled(glyph::FOCUS, Style::default().fg(block).bg(bg))
        } else {
            Span::raw(" ")
        };
        // A thread row says which thread it is and when it last moved, and Enter opens the
        // thread rather than expanding it: a thread is a place, not a pile of unread messages.
        if row.kind == crate::app::ActivityKind::Thread {
            let where_ = if row.channel_name.is_empty() {
                app.rows
                    .iter()
                    .find(|r| r.id == row.channel_id)
                    .map(|r| r.name.clone())
                    .unwrap_or_else(|| row.channel_id.clone())
            } else {
                row.channel_name.clone()
            };
            let when = if row.last_ts.is_empty() {
                String::new()
            } else {
                format!("  {}", time_of(&row.last_ts, app.timestamp_mode()))
            };
            lines.push(Line::from(vec![
                edge,
                Span::styled(
                    format!(" thread in #{} ", where_),
                    Style::default().fg(palette::text()).bg(bg),
                ),
                Span::styled(when, Style::default().fg(palette::dim()).bg(bg)),
            ]));
            if lines.len() + 2 >= height {
                break;
            }
            continue;
        }
        // The sidebar already knows this channel's name; the activity reply carries
        // only the id, so the name comes from there and falls back to the id.
        let name = app
            .rows
            .iter()
            .find(|r| r.id == row.channel_id)
            .map(|r| r.name.clone())
            .unwrap_or_else(|| row.channel_id.clone());
        // a span of its own, as in the sidebar and the header: only a mention is in the mention's colour.
        let mark_ink = if row.mentions > 0 {
            palette::mention()
        } else {
            palette::faint()
        };
        lines.push(Line::from(vec![
            edge,
            Span::styled(
                format!(" {}", name),
                Style::default().fg(palette::text()).bg(bg),
            ),
            Span::styled(
                format!("{} ", activity_mark(app, row)),
                Style::default().fg(mark_ink).bg(bg),
            ),
        ]));
        // An expanded row shows the messages since its read cursor, indented under it, so the
        // row and what it opened stay one thing on the screen.
        if app.activity_expanded.as_deref() == Some(row.channel_id.as_str()) {
            if app.activity_messages.is_empty() {
                lines.push(Line::from(Span::styled(
                    "     loading",
                    Style::default().fg(palette::faint()),
                )));
            }
            for (i, m) in app.activity_messages.iter().enumerate() {
                let who = match m.user_id.as_deref() {
                    Some(id) if !id.is_empty() => app.name_of(id),
                    _ => "?".to_string(),
                };
                // The message the cursor is on is lit, which is what makes it a cursor rather than a
                // decoration (review-log 449).
                let picked = app.activity_msg == Some(i);
                let row = activity_message_row(
                    &who,
                    &body_text(app, &m.text),
                    picked,
                    area.width as usize,
                );
                // the others are on the box's paper: on the row's own `raised` the lit one did not
                // stand out among them (review-log 717).
                let (edge, ink, bg) = if picked {
                    (glyph::FOCUS, palette::text(), palette::raised())
                } else {
                    (" ", palette::dim(), palette::panel())
                };
                let words = row.strip_prefix(edge).unwrap_or_default().to_string();
                lines.push(Line::from(vec![
                    Span::styled(edge, Style::default().fg(palette::accent()).bg(bg)),
                    Span::styled(words, Style::default().fg(ink).bg(bg)),
                ]));
            }
        }
        if lines.len() + 2 >= height {
            break;
        }
    }
    // Every key this pane answers, not three of the six: `o`, `m` and `f` work here and a footer
    // naming only the cursor keys hid all three (review-log 409).
    // Two rows of keys: one row of six does not fit a 44-column box, and a footer that names three
    // of them is how `o`, `m` and `f` stayed hidden before (review-log 409, 524).
    for half in activity_keys(area.width as usize) {
        lines.push(Line::from(Span::styled(
            half,
            Style::default().fg(palette::faint()),
        )));
    }
    fill_picked(&mut lines, body.width as usize);
    f.render_widget(
        Paragraph::new(lines).style(Style::default().bg(palette::panel())),
        body,
    );
}

/// The activity pane's two rows of keys, in 5.2's order: what the row does, then the way out. One
/// row of six keys does not fit a 44-column box (review-log 524), and at 40 columns the second row
/// was cut by the ellipsis into `esc …`, so the way out was named and then taken away again. Each row
/// now drops its own middle keys before it is cut (review-log 599).
/// The activity pane's three counts in the width the box gives: the full line, then the same line
/// with the labels shortened, then the two that fit, then a marked cut. `unreads` is the count that
/// goes first - it is the one the sidebar's own badges carry (review-log 625).
/// The help pane's header: where the reader is in the table, in the width the box gives. At 24x14
/// the box gives it 16 columns and `keys · page 1 of 3` was clipped to `keys · page 1 o`
/// (review-log 626).
/// The composer's placeholder line, in the width the composer gets. At 24x14 that is 21 columns and
/// `react to this message` was cut mid-word (review-log 627).
fn composer_hint(reacting: bool, width: usize) -> String {
    let full = if reacting {
        " react to this message"
    } else {
        " attach a file"
    };
    if crate::text::width(full) <= width {
        return full.to_string();
    }
    let short = if reacting {
        " react to this"
    } else {
        " attach a file"
    };
    if crate::text::width(short) <= width {
        return short.to_string();
    }
    fit(short, width)
}

fn help_head(page: usize, pages: usize, matching: Option<usize>, width: usize) -> String {
    let pages = pages.max(1);
    let full = match matching {
        Some(n) => format!("keys · {n} matching · page {page} of {pages}"),
        None => format!("keys · page {page} of {pages}"),
    };
    if crate::text::width(&full) + 1 <= width {
        return format!(" {full}");
    }
    // The page number is the part a reader needs; `keys` and the word `page` are what the box can
    // spare.
    let short = match matching {
        Some(n) => format!("{n} · page {page}/{pages}"),
        None => format!("page {page}/{pages}"),
    };
    if crate::text::width(&short) + 1 <= width {
        return format!(" {short}");
    }
    format!(" {}", fit(&short, width.saturating_sub(1)))
}

/// One message row under an expanded activity row: the cursor, the name, the words, sized to the box
/// they are drawn in. The row was built for a 55-column pane whatever the box was, so at 24x14 the
/// box cut it mid-word with no mark (review-log 633).
fn activity_message_row(who: &str, body: &str, picked: bool, width: usize) -> String {
    // Six columns are the cursor, in the first one as in every list, the indent and the separator.
    let rest = width.saturating_sub(6);
    let who_w = 12.min(rest.saturating_sub(10)).max(4);
    let body_w = rest.saturating_sub(who_w + 1);
    format!(
        "{}    {} {}",
        if picked { glyph::FOCUS } else { " " },
        fit(who, who_w),
        fit(body, body_w)
    )
}

fn activity_counts(threads: &str, mentions: &str, unreads: &str, width: usize) -> String {
    let full = format!("threads {threads} · mentions {mentions} · unreads {unreads}");
    if crate::text::width(&full) + 1 <= width {
        return format!(" {full}");
    }
    let short = format!("thr {threads} · men {mentions} · unr {unreads}");
    if crate::text::width(&short) + 1 <= width {
        return format!(" {short}");
    }
    let pair = format!("thr {threads} · men {mentions}");
    if crate::text::width(&pair) + 1 <= width {
        return format!(" {pair}");
    }
    format!(" {}", fit(&pair, width.saturating_sub(1)))
}

fn activity_keys(width: usize) -> [String; 2] {
    let pick = |rows: &[&'static str]| -> String {
        // The leading space is part of the row, so it counts against the width the pane gives.
        for row in rows {
            if crate::text::width(row) + 1 <= width {
                return format!(" {}", row);
            }
        }
        let shortest = rows.last().copied().unwrap_or("");
        format!(" {}", fit(shortest, width.saturating_sub(1)))
    };
    [
        pick(&[
            "⏎ open · → expand · o channel · m read",
            "⏎ open · → expand · o channel",
            "⏎ open · → expand",
            // At 24x14 the box is 16 columns and this row was cut to `⏎ open · → exp…`: the action
            // survived, the keys beside it did not (review-log 624).
            "⏎ open",
        ]),
        pick(&[
            "f filter · j/k move · esc close",
            "f filter · esc close",
            "esc close",
        ]),
    ]
}

/// The person card: who wrote the selected message, one line per fact that the
/// sidecar actually sent, so an empty field is a line that is not drawn.
/// How wide the person card's label column is: ten columns when the box can spare them, and twelve
/// columns of value protected when it cannot (review-log 622).
fn person_label_width(inner: usize) -> usize {
    let w = inner.saturating_sub(12).min(10);
    if w < 4 {
        0
    } else {
        w
    }
}

/// The label as it goes in a column of `w`. The full word when it fits, a short form when the column
/// is narrow, and nothing at all when there is no column - a label cut to `rea…` is not a label.
fn person_label(label: &str, w: usize) -> &'static str {
    let short = match label {
        "name" => "name",
        "real name" => "real",
        "title" => "role",
        "timezone" => "tz",
        "status" => "st",
        "email" => "mail",
        "kind" => "kind",
        _ => "?",
    };
    if w == 0 {
        ""
    } else if w >= label.len() {
        match label {
            "name" => "name",
            "real name" => "real name",
            "title" => "title",
            "timezone" => "timezone",
            "status" => "status",
            "email" => "email",
            _ => "kind",
        }
    } else {
        short
    }
}

fn draw_person(f: &mut Frame, area: Rect, app: &App) {
    // The rows come first and the box is drawn to them: a card with three facts is a small box
    // (review-log 343).
    let pane = area;
    let area = box_inner(box_rect(pane, None));
    let person = app.person.clone().unwrap_or_default();
    let name = if person.display_name.is_empty() {
        person.real_name.clone()
    } else {
        person.display_name.clone()
    };
    // a card is about a person, so the name heads it, and the id only when the answer had no name.
    let who = if name.is_empty() { &person.id } else { &name };
    // A separator promises a value. Before the answer lands there is no name, so the header says
    // `person` on its own rather than `person ·` with nothing behind it.
    let head_text = if who.is_empty() {
        " person".to_string()
    } else {
        fit(&format!(" person · {}", who), area.width as usize)
    };
    let mut lines: Vec<Line> = Vec::new();
    if !app.person_asked {
        lines.push(Line::from(Span::styled(
            "  loading",
            Style::default().fg(palette::faint()),
        )));
    }
    let mut fact = |label: &str, value: &str| {
        if !app.person_asked || value.is_empty() {
            return;
        }
        // The label column gives way before the values do. At 24 columns a fixed ten-column label
        // left six for the value and the card read `title  p…`, `timezone  A…` - a list of initials
        // (review-log 622). The label keeps ten columns when there is room, and twelve columns of
        // value are protected below that.
        let label_w = person_label_width(area.width as usize);
        lines.push(Line::from(vec![
            Span::styled(
                format!(" {:w$}", person_label(label, label_w), w = label_w),
                Style::default().fg(palette::dim()).bg(palette::panel()),
            ),
            Span::styled(
                // A long email or title is cut with an ellipsis rather than by the pane: a fact that
                // stops mid-word reads as a fact that is wrong.
                format!(
                    " {} ",
                    fit(value, (area.width as usize).saturating_sub(label_w + 2))
                ),
                Style::default().fg(palette::text()).bg(palette::panel()),
            ),
        ]));
    };
    fact("name", &name);
    fact("real name", &person.real_name);
    fact("title", &person.title);
    fact("timezone", &person.timezone);
    fact("status", &person.status);
    fact("email", &person.email);
    if person.is_bot {
        fact("kind", "bot");
    }
    if person.deleted {
        fact("kind", "deactivated");
    }
    // The card's own keys, the way every other pane states its own. `Enter` and `@` work on this
    // card and a footer naming only `esc` hid both of them (review-log 406). The comment was here
    // twice; the line was one raw string that the box clipped to `esc` at 40 columns, so the way
    // out was named and then cut (review-log 602).
    lines.push(Line::from(Span::styled(
        person_keys(person.id.is_empty(), area.width as usize),
        Style::default().fg(palette::faint()),
    )));
    let body = overlay_sized(f, pane, app, Some(&head_text), lines.len() as u16);
    f.render_widget(
        Paragraph::new(lines).style(Style::default().bg(palette::panel())),
        body,
    );
}

/// The quick switcher: what has been typed, then the rows that match it with the
/// cursor on one, so the jump is visible before it is taken.
fn draw_switch(f: &mut Frame, area: Rect, app: &App) {
    // The rows come first and the box is drawn to them (review-log 345).
    let pane = area;
    let area = box_inner(box_rect(pane, None));
    let hits = app.switch_hits();
    let height = area.height as usize;
    let mut lines: Vec<Line> = Vec::new();
    if hits.is_empty() {
        lines.push(Line::from(Span::styled(
            "  nothing matches",
            Style::default().fg(palette::faint()),
        )));
    }
    // The same footer rule as the emoji grids: one row when the list fits, two when it does not,
    // and the tail dropped whole rather than a key cut mid-word into `esc canc` (review-log 552).
    let footer = key_footer_rows(
        &["\u{23ce} open", "esc cancel", "\u{2191}\u{2193} move"],
        area.width as usize,
    );
    // The footer is the way out and the box cannot outgrow the pane, so the rows give way: in a
    // window too small for both, the footer used to be the row that went (review-log 557). the head
    // is a row too: it was not counted, and the cursor sat one below the last row drawn.
    let room = height.saturating_sub(1 + footer.len()).max(1);
    let first = window_top(app.switch_cursor, room);
    for (n, i) in hits.iter().enumerate().skip(first).take(room) {
        let row = match app.rows.get(*i) {
            Some(r) => r,
            None => continue,
        };
        let selected = n == app.switch_cursor;
        let bg = if selected {
            palette::raised()
        } else {
            palette::panel()
        };
        let edge = if selected {
            Span::styled(glyph::FOCUS, Style::default().fg(palette::accent()).bg(bg))
        } else {
            Span::raw(" ")
        };
        let kind = match row.kind {
            RowKind::Channel => glyph::CHANNEL,
            RowKind::Private => glyph::PRIVATE,
            RowKind::Dm => glyph::PERSON,
            RowKind::GroupDm => glyph::GROUP_DM,
        };
        // 10.18: unread is marked with the same glyph the sidebar uses, which is what tells a
        // person which of the rows they are jumping between has something new in it (review-log
        // 414).
        let unread = if row.mention > 0 {
            format!("{} {} ", glyph::UNREAD, row.mention)
        } else if row.unread > 0 {
            format!("{} {} ", glyph::UNREAD, row.unread)
        } else {
            String::new()
        };
        // the sidebar's inks for the same two counts: both were `accent` here (review-log 717).
        let unread_ink = if row.mention > 0 {
            palette::mention()
        } else {
            palette::dim()
        };
        let name_room = (area.width as usize).saturating_sub(5 + crate::text::width(&unread));
        lines.push(Line::from(vec![
            edge,
            Span::styled(
                // The name is fitted to the pane rather than left to be clipped: a row that runs
                // off the edge loses the end of the name with no sign that it did. padded, so the
                // count is at the right of the row, as 4.1 asks of every list (review-log 743).
                format!(" {}{} ", kind, pad(&row.name, name_room)),
                Style::default().fg(palette::text()).bg(bg),
            ),
            Span::styled(unread, Style::default().fg(unread_ink).bg(bg)),
        ]));
    }
    for row in footer {
        lines.push(Line::from(Span::styled(
            row,
            Style::default().fg(palette::faint()),
        )));
    }
    // One row for the query above the rows; the box adds its own two.
    // its name and how many rows match, as the other lists have it: this was the one box with neither
    // (review-log 718).
    let title = format!("switcher · {}", hits.len());
    let area = overlay_sized(f, pane, app, Some(&title), (lines.len() + 1) as u16);
    let [head, body] = Layout::vertical([Constraint::Length(1), Constraint::Min(0)]).areas(area);
    f.render_widget(
        Paragraph::new(typed_line(
            " jump to: ",
            &app.switch_query,
            true,
            area.width as usize,
        ))
        .style(Style::default().bg(palette::panel())),
        head,
    );
    fill_picked(&mut lines, body.width as usize);
    f.render_widget(
        Paragraph::new(lines).style(Style::default().bg(palette::panel())),
        body,
    );
}

/// the count in the border of the pins and the bookmarks: `?` until the answer that carries it, as the
/// drafts and the browser have it. it said `0` over `loading` (review-log 230, 747).
fn answered_count(answered: bool, count: usize) -> String {
    if answered {
        count.to_string()
    } else {
        "?".to_string()
    }
}

/// The bookmarks list: title and where it goes, the cursor one marked.
fn draw_bookmarks(f: &mut Frame, area: Rect, app: &App) {
    // 7.1: an overlay is a box. The title carries the count the header row used to, so the body
    // gets every row it had and the pane stops being one of the interim full-pane views
    // (review-log 527).
    let count = answered_count(app.bookmarks_loaded, app.bookmarks.len());
    let box_title = format!("bookmarks · {}", count);
    // Round the box, as in the drafts pane.
    dim_behind(f, area, app);
    let area = box_draw(f, box_rect(area, None), app, Some(&box_title));
    let body = area;
    let height = body.height as usize;
    let mut lines: Vec<Line> = Vec::new();
    if app.bookmarks.is_empty() {
        lines.push(Line::from(Span::styled(
            if app.bookmarks_loaded {
                "  no bookmarks here"
            } else {
                "  loading"
            },
            Style::default().fg(palette::faint()),
        )));
    }
    let width = (area.width as usize).saturating_sub(6);
    let first = app.bookmark_cursor.saturating_sub(height.saturating_sub(2));
    // How many rows reached the screen, so the footer can say how many did not.
    let mut shown = 0usize;
    for (i, b) in app.bookmarks.iter().enumerate().skip(first) {
        let selected = i == app.bookmark_cursor;
        let bg = if selected {
            palette::raised()
        } else {
            palette::panel()
        };
        let edge = if selected {
            Span::styled(glyph::FOCUS, Style::default().fg(palette::accent()).bg(bg))
        } else {
            Span::raw(" ")
        };
        let title = if b.title.is_empty() {
            b.link.clone()
        } else {
            b.title.clone()
        };
        lines.push(Line::from(vec![
            edge,
            Span::styled(
                format!(" {} ", fit(&title, width)),
                Style::default().fg(palette::text()).bg(bg),
            ),
        ]));
        shown += 1;
        if lines.len() + 1 >= height {
            break;
        }
    }
    lines.push(Line::from(Span::styled(
        list_footer(
            " ⏎ open · j/k move · esc close",
            first,
            shown,
            app.bookmarks.len(),
            area.width as usize,
        ),
        Style::default().fg(palette::faint()),
    )));
    fill_picked(&mut lines, body.width as usize);
    f.render_widget(
        Paragraph::new(lines).style(Style::default().bg(palette::panel())),
        body,
    );
}

/// The pins list: one line per pinned message with who wrote it, the cursor one
/// marked, and a hint line that says what the keys do.
fn draw_pins(f: &mut Frame, area: Rect, app: &App) {
    // 7.1: a box, like the bookmarks view beside it, with the count in the title where the header
    // row used to put it (review-log 527).
    let count = answered_count(app.pins_loaded, app.pins.len());
    let box_title = format!("pinned · {}", count);
    // Round the box, as in the drafts pane.
    dim_behind(f, area, app);
    let area = box_draw(f, box_rect(area, None), app, Some(&box_title));
    let body = area;
    let height = body.height as usize;
    let mut lines: Vec<Line> = Vec::new();
    if app.pins.is_empty() {
        lines.push(Line::from(Span::styled(
            if app.pins_loaded {
                "  nothing pinned here"
            } else {
                "  loading"
            },
            Style::default().fg(palette::faint()),
        )));
    }
    let first = app.pin_cursor.saturating_sub(height.saturating_sub(2));
    // How many rows reached the screen, so the footer can say how many did not.
    let mut shown = 0usize;
    for (i, pin) in app.pins.iter().enumerate().skip(first) {
        let selected = i == app.pin_cursor;
        let bg = if selected {
            palette::raised()
        } else {
            palette::panel()
        };
        let edge = if selected {
            Span::styled(glyph::FOCUS, Style::default().fg(palette::accent()).bg(bg))
        } else {
            Span::raw(" ")
        };
        // The name, not the id: a pinned row is read by a person, and the member list draws names
        // for the same reason. `name_of` falls back to the id when nobody has named that person
        // yet, which is still better than an empty row (review-log 405).
        let who = if pin.user_id.is_empty() {
            String::new()
        } else {
            format!("{}: ", app.name_of(&pin.user_id))
        };
        // The name is part of the row, so the room the text gets is what is left after it: a width
        // that ignores the name cuts the last word off with no ellipsis.
        let width = (area.width as usize).saturating_sub(4 + who.len());
        // A pinned message is still a message: the same wire syntax renders here (review-log 370).
        let text = fit(&body_text(app, &pin.text.replace('\n', " ")), width);
        lines.push(Line::from(vec![
            edge,
            Span::styled(
                format!(" {}{} ", who, text),
                Style::default().fg(palette::text()).bg(bg),
            ),
        ]));
        shown += 1;
        if lines.len() + 1 >= height {
            break;
        }
    }
    lines.push(Line::from(Span::styled(
        list_footer(
            " ⏎ jump · j/k move · esc close",
            first,
            shown,
            app.pins.len(),
            area.width as usize,
        ),
        Style::default().fg(palette::faint()),
    )));
    fill_picked(&mut lines, body.width as usize);
    f.render_widget(
        Paragraph::new(lines).style(Style::default().bg(palette::panel())),
        body,
    );
}

/// The reaction picker: the emoji in a grid, the cursor one marked, and the name of
/// the one under the cursor spelled out so a pick is never a guess at a glyph.
/// One cell of a glyph grid: the glyph and enough spaces to fill five columns. Both grids go through
/// `emoji_cell_for` now (review-log 550), so this is only what the tests call to check the glyph
/// width - hence the gate.
#[cfg(test)]
fn emoji_cell(glyph: &str) -> String {
    emoji_cell_at(glyph, 5)
}

/// the columns of a cell that holds a glyph and no name.
const GLYPH_CELL: usize = 5;

/// The width of one cell in an emoji grid. Five columns for the glyph grid; when the workspace has
/// custom emoji the cell carries `:name:` instead, because the name is what a person types to filter
/// and a row of bare `⌗` marks tells them nothing (10.6, review-log 550). The width is the longest
/// name in the set, capped at 17 and ellipsized past it, and every cell in a grid is that width so
/// the columns stay aligned. A window too narrow for four of those cells keeps the glyph grid.
fn emoji_cell_width(app: &App, area_width: u16) -> usize {
    // four of the longest have to fit in the widest box, or every name is cut to the glyph's cell.
    const NAME_CAP: usize = (BOX_W as usize - 4) / crate::app::EMOJI_COLS;
    let longest = app
        .emoji_rows()
        .iter()
        .filter(|(_, glyph)| glyph == crate::app::CUSTOM_EMOJI_GLYPH)
        .map(|(name, _)| crate::text::width(name))
        .max()
        .unwrap_or(0);
    if longest == 0 {
        return GLYPH_CELL;
    }
    let cell = (longest + 1).min(NAME_CAP);
    if cell * crate::app::EMOJI_COLS > area_width as usize {
        GLYPH_CELL
    } else {
        cell
    }
}

/// One cell of a given width: the text fitted to it and spaces to fill it, measured in display
/// columns, because an emoji is two columns wide and a name is not.
fn emoji_cell_at(text: &str, width: usize) -> String {
    let shown = fit(text, width.saturating_sub(1));
    let pad = width.saturating_sub(1 + crate::text::width(&shown));
    format!(" {}{}", shown, " ".repeat(pad))
}

/// One cell of a grid: a custom emoji shows its `:name:`, a built-in one its glyph, and both are
/// padded to the grid's width (review-log 550).
fn emoji_cell_for(app: &App, name: &str, glyph: &str, area_width: u16) -> String {
    let width = emoji_cell_width(app, area_width);
    // in the glyph grid a name that does not fit is the glyph, as 10.6 asks: a cut `:sh…` names nothing.
    let cut = width == GLYPH_CELL && crate::text::width(name) >= width;
    let text = if glyph == crate::app::CUSTOM_EMOJI_GLYPH {
        let shown = if cut { glyph } else { name };
        shown.to_string()
    } else {
        app.emoji_glyph(name, glyph)
    };
    emoji_cell_at(&text, width)
}

/// the rows of a grid that fit in `room`, the cursor's among them. the picked cell starts with the
/// block every other list's cursor has: the tone alone is about 1.1:1 in slack dark.
fn emoji_grid(app: &App, width: u16, room: usize) -> Vec<Line<'static>> {
    use crate::app::EMOJI_COLS;
    let top = window_top(app.react_cursor / EMOJI_COLS, room);
    let rows = app.emoji_rows();
    let mut out: Vec<Line> = Vec::new();
    for (row, chunk) in rows.chunks(EMOJI_COLS).enumerate().skip(top).take(room) {
        let mut spans: Vec<Span> = Vec::new();
        for (col, (name, drawn)) in chunk.iter().enumerate() {
            let cell = emoji_cell_for(app, name, drawn, width);
            if row * EMOJI_COLS + col == app.react_cursor {
                let lit = Style::default().bg(palette::raised());
                spans.push(Span::styled(glyph::FOCUS, lit.fg(palette::accent())));
                // every cell starts with a space, and the block is drawn in its place.
                spans.push(Span::styled(cell[1..].to_string(), lit.fg(palette::text())));
            } else {
                spans.push(Span::styled(
                    cell,
                    Style::default().fg(palette::text()).bg(palette::panel()),
                ));
            }
        }
        out.push(Line::from(spans));
    }
    out
}

/// a grid's box: `EMOJI_BOX_W`, and wider only when a workspace's own emoji need it for their names.
fn emoji_box(app: &App, pane: Rect, rows: Option<u16>) -> Rect {
    let boxed = box_rect(pane, rows);
    let cell = emoji_cell_width(app, box_inner(boxed).width);
    let grid = (cell * crate::app::EMOJI_COLS) as u16 + 4;
    let width = boxed.width.min(EMOJI_BOX_W.max(grid));
    Rect {
        x: pane.x + (pane.width - width) / 2,
        width,
        ..boxed
    }
}

/// the line over a list that is typed on. a letter lands there from the start, so it is there from the
/// start: it came with the first letter, and until then nothing said that typing does anything. empty, it
/// gives way in a box with no row left beside one of the list and the keys (review-log 718).
fn narrow_line(query: &str, area: Rect, footer: usize) -> Option<Line<'static>> {
    let spare = area.height as usize > footer + 1;
    (spare || !query.is_empty()).then(|| typed_line(" / ", query, true, area.width as usize))
}

/// that line over both emoji grids.
fn emoji_line(app: &App, area: Rect, footer: usize) -> Option<Line<'static>> {
    narrow_line(&app.emoji_query, area, footer)
}

fn draw_react(f: &mut Frame, area: Rect, app: &App) {
    // The grid is as tall as the grid, and the head already says what this is: the border said
    // `actions` over a react picker, which was a leftover title (review-log 345).
    let pane = area;
    let area = box_inner(emoji_box(app, pane, None));
    let rows = app.emoji_rows();
    // The same ladder as the composer's picker: at 24x14 the box gives 16 columns and this read
    // ` react · :thumbs`, a shortcode cut in half naming a different emoji (review-log 628).
    let title = emoji_title(app, area.width as usize);
    let mut lines: Vec<Line> = Vec::new();
    // Every key this overlay binds, in the order the footer may drop them: `unreact` and the tone
    // keys are the two a person cannot guess, so they go last, and arrows and esc - the two keys
    // every overlay has - are the tail that goes first (review-log 551).
    let footer = emoji_footer_rows(false, area.width as usize);
    // The same query line as the composer's picker: 10.6 says the two modes share the overlay,
    // and a filtered grid with nothing saying why is the worse half of that (review-log 418).
    lines.extend(emoji_line(app, area, footer.len()));
    // the grid gets what the query line and the footer leave.
    let room = (area.height as usize).saturating_sub(lines.len() + footer.len());
    lines.extend(emoji_grid(app, area.width, room.max(1)));
    if rows.is_empty() {
        lines.push(Line::from(Span::styled(
            fit(
                &format!(" no emoji called \"{}\"", app.emoji_query),
                area.width as usize,
            ),
            Style::default().fg(palette::faint()),
        )));
    }
    for row in footer {
        lines.push(Line::from(Span::styled(
            row,
            Style::default().fg(palette::faint()),
        )));
    }
    dim_behind(f, pane, app);
    let boxed = emoji_box(app, pane, Some(lines.len() as u16));
    let body = box_draw(f, boxed, app, Some(&title));
    fit_last_hint(&mut lines, body.width as usize);
    f.render_widget(
        Paragraph::new(lines).style(Style::default().bg(palette::panel())),
        body,
    );
}

/// The emoji overlay's head: which mode it is in, and the shortcode under the cursor spelled out
/// so a pick is never a guess at a glyph (ui-spec 10.6, review-log 417).
fn emoji_title(app: &App, width: usize) -> String {
    let mode = if app.reacting { "react" } else { "insert" };
    // a workspace's own emoji has its colons in its row already, and the title read `::shipit::`
    // (review-log 747).
    let full = match app.emoji_rows().get(app.react_cursor) {
        Some((name, _)) => format!(
            "emoji \u{00b7} {} \u{00b7} :{}:",
            mode,
            name.trim_matches(':')
        ),
        None => format!("emoji \u{00b7} {}", mode),
    };
    if crate::text::width(&full) + 1 <= width {
        return format!(" {full}");
    }
    // `emoji` is the word the box can spare; the mode and the shortcode are what a pick depends on.
    let named = match app.emoji_rows().get(app.react_cursor) {
        Some((name, _)) => format!("{} \u{00b7} :{}:", mode, name.trim_matches(':')),
        None => mode.to_string(),
    };
    if crate::text::width(&named) + 1 <= width {
        return format!(" {named}");
    }
    // A shortcode cut in half names a different emoji, so below this the mode stands alone.
    if crate::text::width(mode) + 1 <= width {
        return format!(" {mode}");
    }
    format!(" {}", fit(mode, width.saturating_sub(1)))
}

/// The composer's emoji picker: the grid, the cursor, and the shortcode spelled out so a pick is
/// never a guess at a glyph. Enter writes it into the draft.
fn draw_emoji(f: &mut Frame, area: Rect, app: &App) {
    // The grid is as tall as the grid: a few rows of emoji do not need a pane-sized box
    // (review-log 343).
    let pane = area;
    let area = box_inner(emoji_box(app, pane, None));
    let rows = app.emoji_rows();
    // 10.6: the header says which mode the overlay is in. Enter does one thing in react mode and
    // another in insert mode, and the title said `emoji` in both, so the one fact that changed
    // what the key would do was the one missing (review-log 417).
    let title = emoji_title(app, area.width as usize);
    let mut lines: Vec<Line> = Vec::new();
    // The same rows as the react grid, with this mode's first key: 10.6 says the two modes share the
    // overlay, so they share the footer's rule too (review-log 551).
    let footer = emoji_footer_rows(true, area.width as usize);
    // The query line, first, as 10.6 draws it: what has been typed has to be visible, or a grid
    // that emptied looks like a grid that broke (review-log 418).
    lines.extend(emoji_line(app, area, footer.len()));
    // the grid gets what the query line and the footer leave.
    let room = (area.height as usize).saturating_sub(lines.len() + footer.len());
    lines.extend(emoji_grid(app, area.width, room.max(1)));
    // 10.6's state: a query that matches nothing says so, in the words the spec gives it.
    if rows.is_empty() {
        lines.push(Line::from(Span::styled(
            fit(
                &format!(" no emoji called \"{}\"", app.emoji_query),
                area.width as usize,
            ),
            Style::default().fg(palette::faint()),
        )));
    }
    for row in footer {
        lines.push(Line::from(Span::styled(
            row,
            Style::default().fg(palette::faint()),
        )));
    }
    dim_behind(f, pane, app);
    let boxed = emoji_box(app, pane, Some(lines.len() as u16));
    let body = box_draw(f, boxed, app, Some(&title));
    fit_last_hint(&mut lines, body.width as usize);
    f.render_widget(
        Paragraph::new(lines).style(Style::default().bg(palette::panel())),
        body,
    );
}

/// The file picker: the directory it is in, then its entries with the cursor on one.
fn draw_picker(f: &mut Frame, area: Rect, app: &App) {
    // The rows come first and the box is drawn to them (review-log 344).
    let pane = area;
    let area = box_inner(box_rect(pane, None));
    let height = area.height as usize;
    let mut lines: Vec<Line> = Vec::new();
    // what is typed was in the border, which has no caret and gave up the path for it. the keys are on
    // the composer's row and not in the box, so there is no footer to leave room for (review-log 719).
    lines.extend(narrow_line(&app.pick_query, area, 0));
    if app.pick_entries.is_empty() {
        lines.push(Line::from(Span::styled(
            "  nothing here. backspace goes up.",
            Style::default().fg(palette::faint()),
        )));
    } else if app.pick_visible().is_empty() {
        lines.push(Line::from(Span::styled(
            format!("  nothing matches {}", app.pick_query),
            Style::default().fg(palette::faint()),
        )));
    }
    let visible = app.pick_visible();
    // the rows get what the line over them leaves, or the cursor would go one row under the box.
    let room = height.saturating_sub(lines.len());
    let first = app.pick_cursor.saturating_sub(room.saturating_sub(1));
    // the cursor counts the rows that are shown, as the keys do. it was held against the row's place in
    // the whole directory, so a list narrowed by typing lit another row than enter took, or none.
    for (n, name) in visible
        .iter()
        .enumerate()
        .skip(first)
        .filter_map(|(n, i)| app.pick_entries.get(*i).map(|name| (n, name)))
    {
        let name = fit(name, (area.width as usize).saturating_sub(3));
        lines.push(list_row(n == app.pick_cursor, format!(" {} ", name)));
        if lines.len() >= height {
            break;
        }
    }
    let title = pick_head(&app.pick_dir, area.width as usize);
    let body = overlay_sized(f, pane, app, Some(&title), lines.len() as u16);
    fill_picked(&mut lines, body.width as usize);
    f.render_widget(
        Paragraph::new(lines).style(Style::default().bg(palette::panel())),
        body,
    );
}

/// The thread pane's width beside the list: the share the list keeps decides it, floored so the
/// pane's inside is never under 36 columns. 10.4 asks for the floor because a pane narrower than
/// that can only ever show the header's shortest form, which has lost the reply count
/// (review-log 545).
fn thread_pane_width(list: u16, list_pct: u16) -> u16 {
    // Four columns is what the pane spends before its text: the edge, two of padding and the divider.
    const FLOOR: u16 = 36 + 4;
    let by_share = (list as u32 * (100 - list_pct as u32) / 100) as u16;
    by_share.max(FLOOR).min(list.saturating_sub(1))
}

/// what every form of the thread header starts with.
const THREAD_HEAD: &str = " thread";

/// The thread header at a given width: the full line if it fits, then the line without the
/// participant count, then the shortest form that still carries the following state. 10.4 says the
/// following state is never the thing that gets cut, because it is the one fact that changes under
/// the reader; the participant count is the cheapest to lose and the reply count goes after it
/// (review-log 544).
fn thread_header(count: usize, who: &str, following: bool, width: usize) -> String {
    let follow = if following {
        " · following"
    } else {
        " · not following"
    };
    let word = if count == 1 { "reply" } else { "replies" };
    let forms = [
        format!(" thread · {} {}{}{}", count, word, who, follow),
        format!(" thread · {} {}{}", count, word, follow),
        format!(" thread{}", follow),
    ];
    let picked = forms
        .iter()
        .find(|t| t.chars().count() <= width)
        .unwrap_or(&forms[2]);
    fit(picked, width)
}

/// The thread pane: its root and replies, and who is in it. The sidecar sends the
/// whole page including the root, so this draws what it was given in ts order.
/// The colour of the thread pane's left edge: the sidebar's own rule, asked for this pane. A function
/// so a test can ask it, because the frame text carries glyphs and not colours (review-log 491).
fn thread_edge_colour(app: &App) -> ratatui::style::Color {
    edge_colour(app.focus == crate::app::Focus::Thread)
}

/// Whether a thread row is the pane's cursor. Only while the pane has the keys: a highlight on a
/// pane that is not listening is a promise that the next keystroke goes there, and it would not
/// (review-log 486). A function of its own so a test can ask it, instead of hunting the frame for a
/// glyph the main list draws too.
fn thread_row_picked(app: &App, idx: usize) -> bool {
    app.focus == crate::app::Focus::Thread && idx == app.thread_cursor
}

/// A thread row's background: `raised` for the root - 10.4's band, so it is never lost among the
/// replies - and for the cursor's row, `panel` for everything else. A function so the test asks the
/// decision instead of hunting a colour at a column, which is what made the first version of that
/// test flaky (review-log 498).
fn thread_row_bg(app: &App, idx: usize) -> ratatui::style::Color {
    if thread_row_picked(app, idx) || idx == 0 {
        palette::raised()
    } else {
        palette::panel()
    }
}

/// how many columns a sender's name takes, the same for every row so the words under each other start
/// in one column. a pane narrower than `roomy` gives a fifth of itself: at 24 columns the full twelve
/// left four for the message.
fn name_column(pane: usize, most: usize, roomy: usize) -> usize {
    if pane >= roomy {
        most
    } else {
        (pane / 5).clamp(4, most)
    }
}

/// the share of the thread pane a long root may take while the cursor is not on it: one in this many.
const ROOT_SHARE: usize = 2;

/// how many columns of words a row of the thread keeps beside the time. with fewer the time goes, as
/// it does in the list (5.2 rule 4).
const THREAD_WORDS: usize = 12;

/// `UNDER_ROOM` for the thread, where the words are wrapped under each other in their own column and a
/// reaction at the pane's left stood out of it. less, because the pane is less.
const THREAD_UNDER: usize = 20;

/// one message of the thread, every line of it: the name, the words and the time, then the rest of
/// the words under the first ones, then its reactions.
fn thread_row(app: &App, idx: usize, width: usize) -> Vec<Line<'static>> {
    let m = &app.thread_messages[idx];
    let who = match m.user_id.as_deref() {
        Some(id) if !id.is_empty() => app.name_of(id),
        _ => "?".to_string(),
    };
    // 36 is 10.4's floor for the inside of the pane.
    let author = format!(" {} ", pad(&who, name_column(width, 10, 36)));
    let author_w = crate::text::width(&author);
    // the list's own rule for a run (10.4). the first reply always has its name in full: the root over it
    // is a band of its own, and may be scrolled.
    let above = (idx > 1)
        .then(|| &app.thread_messages[idx - 1])
        .filter(|p| p.user_id == m.user_id);
    let author_ink = if above.is_some() {
        palette::faint()
    } else if app.mine(m) {
        palette::accent()
    } else {
        palette::text()
    };
    let author = if above.is_some() && app.density() == "compact" {
        " ".repeat(author_w)
    } else {
        author
    };
    let text_w = width.saturating_sub(author_w + 2);
    let mut stamp = format!(" {}", time_of(&m.ts, app.timestamp_mode()));
    let stamp_ink = match above {
        Some(p) if stamp[1..] == time_of(&p.ts, app.timestamp_mode()) => palette::faint(),
        _ => palette::dim(),
    };
    if text_w < crate::text::width(&stamp) + THREAD_WORDS {
        stamp.clear();
    }
    // and it gives way to a line of words: a message that fits the width without it is drawn on one line
    // rather than wrapped to keep a stamp, which is what cut `the root of it` at 40 columns
    // (review-log 729).
    if !stamp.is_empty() {
        let words_w = crate::text::width(&m.text);
        if words_w <= text_w && words_w > text_w.saturating_sub(crate::text::width(&stamp)) {
            stamp.clear();
        }
    }
    // the time is on the first line only, so the ones under it have its columns for words.
    let first_w = text_w - crate::text::width(&stamp);
    let picked = thread_row_picked(app, idx);
    // 10.4: "the root is always drawn at the top, even when scrolled down, in a `raised` band so
    // it is never lost". It was drawn like any other row, so the band is what was missing
    // (review-log 497).
    let bg = thread_row_bg(app, idx);
    let ink = Style::default().fg(palette::text()).bg(bg);
    // a deleted message keeps its place and its words are not drawn, as in the list (ui-spec 8.3).
    let (text, words_ink) = if m.is_deleted {
        let gone = "this message was deleted".to_string();
        (gone, ink.fg(palette::faint()))
    } else {
        // the list says that a message was changed, and the same message in its thread did not.
        let edited = if m.edited_ts.is_some() { EDITED } else { "" };
        let text = format!(
            "{}{}{}",
            body_text(app, &m.text),
            edited,
            files_summary(&m.files)
        );
        (text, ink)
    };
    let mut words = thread_words(&text, first_w, text_w).into_iter();
    let mut lines = vec![Line::from(vec![
        Span::styled(
            if picked { glyph::FOCUS } else { " " },
            Style::default().fg(palette::accent()).bg(bg),
        ),
        Span::styled(author, ink.fg(author_ink)),
        Span::styled(pad(&words.next().unwrap_or_default(), first_w), words_ink),
        Span::styled(stamp, Style::default().fg(stamp_ink).bg(bg)),
    ])];
    for piece in words {
        lines.push(Line::from(Span::styled(
            format!("{}{}", " ".repeat(author_w + 1), fit(&piece, text_w)),
            words_ink,
        )));
    }
    // The reaction line under the message, the same as in the list: ours in accent, the rest
    // in dim, then a `+` (ui-spec 10.3, review-log 403).
    if !m.is_deleted && !m.reactions.is_empty() {
        // on the message's own background, as in the list: on `panel` it cut the root's band.
        let words_at = author_w + 1;
        let at = if width >= words_at + THREAD_UNDER {
            words_at
        } else {
            2
        };
        lines.push(reaction_row(&m.reactions, at, bg));
    }
    // every row to the edge, as in the list: beside it, a look's scene is behind this pane too.
    fill_band(&mut lines, width, bg);
    lines
}

/// `wrap` with a first line of its own width. a word longer than a line, which is nearly always a
/// link, is broken and not cut: no key in the pane opens the rest of a reply.
fn thread_words(text: &str, first: usize, rest: usize) -> Vec<String> {
    // two at least, because one glyph can take two and would never fit.
    let (first, rest) = (first.max(2), rest.max(2));
    let mut out: Vec<String> = Vec::new();
    let mut line = String::new();
    for word in text.split_whitespace() {
        let word = crate::text::visible(word);
        let wide = crate::text::width(&word);
        let room = if out.is_empty() { first } else { rest };
        if !line.is_empty() {
            if crate::text::width(&line) + 1 + wide <= room {
                line.push(' ');
                line.push_str(&word);
                continue;
            }
            out.push(std::mem::take(&mut line));
        }
        let room = if out.is_empty() { first } else { rest };
        if wide <= room {
            line.push_str(&word);
            continue;
        }
        for ch in word.chars() {
            let room = if out.is_empty() { first } else { rest };
            if crate::text::width(&line) + crate::text::width(&ch.to_string()) > room {
                out.push(std::mem::take(&mut line));
            }
            line.push(ch);
        }
    }
    out.push(line);
    out
}

/// cut a message taller than `room` to the rows that start at its line `from`, the last of them counting
/// what is below. answers where it starts, because an edit or a resize can leave `from` past the end,
/// and how many lines of scrolling are left.
fn thread_part(
    lines: &mut Vec<Line<'static>>,
    from: usize,
    room: usize,
    how: &str,
    width: usize,
    bg: ratatui::style::Color,
) -> (usize, usize) {
    let from = from.min(lines.len().saturating_sub(room));
    lines.drain(..from);
    let below = lines.len().saturating_sub(room);
    if below > 0 {
        lines.truncate(room);
        // with one row the words have it.
        if room > 1 {
            lines.pop();
            let count = format!("   \u{2026} {} more lines{}", below + 1, how);
            lines.push(Line::from(Span::styled(
                fit(&count, width),
                Style::default().fg(palette::faint()).bg(bg),
            )));
            fill_band(lines, width, bg);
        }
    }
    (from, below)
}

fn draw_thread(f: &mut Frame, area: Rect, app: &App) {
    // 5.3: the focused pane's border edge is `accent`, the others `line`. The thread pane had no
    // edge at all - the two panes were separated by nothing but the end of the list's text - so the
    // rule had nothing to colour, and the pane taking the keys had only its lit cursor to say so
    // (review-log 491). One column on the left, not a box: a box here and none around the list
    // beside it would read as two kinds of pane.
    // The pane paints its whole rect, not only the lines it has text for: 5.2 opens it *over* the
    // main pane below 120 columns, and a pane that let the list show through its blank rows was
    // two panes in one column (review-log 520).
    let block = Block::default()
        .borders(Borders::LEFT)
        .border_style(Style::default().fg(thread_edge_colour(app)))
        .style(Style::default().bg(palette::ground()));
    let inner = block.inner(area);
    f.render_widget(block, area);
    let area = inner;
    // 10.4 gives the pane its own keys once it takes focus - tab in, j/k and paging inside it, esc
    // back out - and a focused pane that names none of them is the same loss as a footer cut in
    // half. Unfocused it stays silent, because the keys are the list's then (review-log 561).
    let footed = app.focus == crate::app::Focus::Thread;
    // 10.13: who is typing in this thread gets a row of its own directly above the key line, so the
    // keys stay the pane's last row like every other pane. When it appears the replies lose that
    // line, which is the right trade: a live fact beats one more reply visible (review-log 587).
    let typing = app.thread_typing_hint();
    let [head, body, typing_row, foot] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Min(0),
        Constraint::Length(if typing.is_some() { 1 } else { 0 }),
        Constraint::Length(if footed { 1 } else { 0 }),
    ])
    .areas(area);
    // The count the root carries when it has one: a thread longer than one page would otherwise
    // say how many replies are loaded and read as how many there are (review-log 517).
    let loaded = app.thread_messages.len().saturating_sub(1);
    let count = app
        .thread_messages
        .first()
        .map(|m| m.reply_count as usize)
        .filter(|n| *n >= loaded)
        .unwrap_or(loaded);
    let who = if app.thread_participants.is_empty() {
        String::new()
    } else {
        format!(" · {} in it", app.thread_participants.len())
    };
    // 10.4's rule for this line: the participant count goes before the reply count, and the
    // following state never goes at all - it is the one fact that changes under the reader
    // (review-log 544). `thread_header` holds the order so a test can pin it.
    let title = thread_header(count, &who, app.thread_following, head.width as usize);
    // the name in `text` and its counts in `dim`, as the channel's own header has them.
    let (name, counts) = match title.strip_prefix(THREAD_HEAD) {
        Some(counts) => (THREAD_HEAD, counts),
        None => (title.as_str(), ""),
    };
    let on = Style::default().bg(palette::ground());
    f.render_widget(
        Paragraph::new(Line::from(vec![
            Span::styled(name, on.fg(palette::text())),
            Span::styled(
                pad(
                    counts,
                    (head.width as usize).saturating_sub(crate::text::width(name)),
                ),
                on.fg(palette::dim()),
            ),
        ]))
        .style(on),
        head,
    );
    if let Some(hint) = typing {
        f.render_widget(
            Paragraph::new(Line::from(Span::styled(
                fit(&format!(" {}", hint), typing_row.width as usize),
                Style::default().fg(palette::dim()).bg(palette::ground()),
            )))
            .style(Style::default().bg(palette::ground())),
            typing_row,
        );
    }
    if footed {
        // One row, so it takes the first row `key_footer_rows` gives: `esc back` first, the
        // movement keys next, and the rest only if the pane is wide enough for them.
        let rows = key_footer_rows(
            &[
                "esc back",
                "j/k move",
                "r react",
                "e edit",
                "\u{232b} delete",
                "i person",
                "f follow",
                "t close",
            ],
            foot.width as usize,
        );
        if let Some(row) = rows.into_iter().next() {
            f.render_widget(
                Paragraph::new(Line::from(Span::styled(
                    row,
                    Style::default().fg(palette::faint()).bg(palette::ground()),
                ))),
                foot,
            );
        }
    }
    let width = body.width as usize;
    // the line that counts new replies is paid for first: a full pane had no row left for it.
    let height = (body.height as usize).saturating_sub(usize::from(app.new_replies > 0));
    let mut lines: Vec<Line> = Vec::new();
    // set again below when the cursor's message is taller than its room.
    app.thread_below.set(0);
    // Cut to the pane like every other line here: a sentence clipped mid-word reads as a bug,
    // which is what `no replies y` was (review-log 382).
    let none = Line::from(Span::styled(
        fit("  no replies yet", width),
        Style::default().fg(palette::faint()),
    ));
    if app.thread_messages.is_empty() {
        lines.push(none);
    } else {
        // The root stays on the top line and the replies scroll under it: a thread whose root has
        // scrolled away is a list of replies to nothing.
        lines = thread_row(app, 0, width);
        // a long root gives way to the replies until the cursor is on it.
        let picked = thread_row_picked(app, 0);
        let share = if picked { height } else { height / ROOT_SHARE };
        let how = match (picked, app.focus == Focus::Thread) {
            (true, _) => ": j shows them",
            (false, true) => ": g g shows them",
            _ => "",
        };
        let from = match picked {
            // past the end on purpose: `thread_part` cuts it to the last pane-full.
            true if app.thread_end.take() => usize::MAX,
            true => app.thread_line.get(),
            false => 0,
        };
        let bg = thread_row_bg(app, 0);
        let (at, below) = thread_part(&mut lines, from, share.max(2), how, width, bg);
        if picked {
            app.thread_line.set(at);
            app.thread_below.set(below);
        }
        // 10.4: a root with nothing under it says so. not when it counts replies that are not here, and
        // not under a lone reply whose root is gone (review-log 742).
        let root = &app.thread_messages[0];
        if app.thread_messages.len() == 1
            && root.reply_count == 0
            && app.thread_root.as_deref() == Some(root.ts.as_str())
            && lines.len() < height
        {
            lines.push(none);
        }
    }
    // the window is counted in lines and filled from the newest reply up, so what does not fit goes
    // from just under the root. counted in messages, a reaction line pushed the newest reply off.
    //
    // it moves up only when the cursor has walked above it (5.3, review-log 486), and then it starts
    // at the cursor's own first line, or at the line it is scrolled to.
    let room = height.saturating_sub(lines.len());
    let replies = app.thread_messages.len().saturating_sub(1);
    let cursor = app.thread_cursor.min(replies);
    let mut rows: Vec<Vec<Line>> = Vec::new();
    let mut tall = 0usize;
    for idx in (1..=replies).rev() {
        if tall >= room && (cursor == 0 || idx < cursor) {
            break;
        }
        let mut row = thread_row(app, idx, width);
        // a reply taller than the pane is read by line, with the keys that walk the replies.
        if idx == cursor && room > 0 {
            let how = if thread_row_picked(app, idx) {
                ": j shows them"
            } else {
                ""
            };
            let bg = thread_row_bg(app, idx);
            let from = if app.thread_end.take() {
                usize::MAX
            } else {
                app.thread_line.get()
            };
            let (at, below) = thread_part(&mut row, from, room, how, width, bg);
            app.thread_line.set(at);
            app.thread_below.set(below);
        }
        tall += row.len();
        rows.push(row);
    }
    let from_cursor: usize = if cursor == 0 {
        0
    } else {
        rows.iter().take(replies + 1 - cursor).map(Vec::len).sum()
    };
    let above = tall.saturating_sub(room.max(from_cursor));
    lines.extend(rows.into_iter().rev().flatten().skip(above).take(room));
    // 10.4's `↓ N new replies`, on the pane's last row: the pane has no composer of its own - the one
    // composer serves the thread - so the foot of the body is where the line goes (review-log 499).
    if app.new_replies > 0 {
        // on the lit tone and to the edge: it is a button at the foot of the pane and not one more reply,
        // and the accent alone was the colour of a name.
        lines.push(Line::from(Span::styled(
            pad(
                &format!(
                    " ↓ {} new {} · ⏎ jumps",
                    app.new_replies,
                    if app.new_replies == 1 {
                        "reply"
                    } else {
                        "replies"
                    }
                ),
                body.width as usize,
            ),
            Style::default().fg(palette::accent()).bg(palette::raised()),
        )));
    }
    f.render_widget(
        Paragraph::new(lines).style(Style::default().bg(palette::panel())),
        body,
    );
}

/// the sigil a row's name is written with, the same in the header and in the composer.
fn kind_mark(kind: RowKind) -> &'static str {
    match kind {
        RowKind::Channel => glyph::CHANNEL,
        RowKind::Private => glyph::PRIVATE,
        RowKind::Dm => glyph::PERSON,
        RowKind::GroupDm => glyph::GROUP_DM,
    }
}

/// how many columns of its own name the header keeps before a count is dropped for it.
const HEAD_NAME: usize = 24;

fn draw_header(f: &mut Frame, area: Rect, app: &App, narrow: bool) {
    if app.search_open {
        let right = search_head_right(
            app.search_kind.as_str(),
            app.search_count(),
            app.search_pending,
        );
        let left_w = (area.width as usize).saturating_sub(crate::text::width(&right));
        let left = format!(
            " search: {} ",
            fit_tail(&app.search_query, left_w.saturating_sub(10))
        );
        let line = Line::from(vec![
            Span::styled(
                pad(&fit(&left, left_w), left_w),
                Style::default().fg(palette::text()).bg(palette::ground()),
            ),
            Span::styled(
                right,
                Style::default().fg(palette::dim()).bg(palette::ground()),
            ),
        ]);
        f.render_widget(
            Paragraph::new(line).style(Style::default().bg(palette::ground())),
            area,
        );
        return;
    }
    let row = app.open_channel.and_then(|i| app.rows.get(i));
    let (left, mention, right) = match row {
        Some(r) => {
            let left = format!(" {}{} ", kind_mark(r.kind), r.name);
            // The header's right side: a mention count, then the counts the sidecar
            // sent with the open reply. A count of -1 means it did not arrive, and
            // showing "0 members" for an unknown number would be a lie.
            // the mention count is a span of its own: in one colour with the rest it did not
            // stand out.
            let mention = if r.mention > 0 {
                format!(" {} {}", glyph::UNREAD, r.mention)
            } else {
                String::new()
            };
            let mut parts: Vec<String> = Vec::new();
            if app.head_members >= 0 {
                parts.push(format!("{} members", app.head_members));
            }
            // no pins and no bookmarks is nothing to act on, so a nought is left out too.
            if app.head_pins > 0 {
                // the flag and not the word, as 10.2 and 10.3 draw it (review-log 741).
                parts.push(format!("{} {}", glyph::PINNED, app.head_pins));
            }
            if app.head_bookmarks > 0 {
                parts.push(format!("{} bookmarks", app.head_bookmarks));
            }
            // 467: how much is below the cursor. The list only ever drew the window around the
            // cursor, so being halfway up a busy channel looked exactly like being at the bottom.
            // The header is where the other counts live, and at a narrow width it gives way like
            // the topic does.
            let below = app.messages().len().saturating_sub(app.msg_cursor + 1);
            if below > 0 && !narrow {
                parts.push(format!("{} below", below));
            }
            // after the counts, so it outlives them in a narrow header: it is why nothing can be sent
            // here (10.3, review-log 741).
            if r.archived {
                parts.push("archived".to_string());
            }
            // 452: a running filter says so in the header, where the counts live: the list on
            // the screen is not the whole channel and the header is what says which it is.
            if app.filter_on() {
                parts.push(format!(
                    "filter {} · {} of {}",
                    app.filter,
                    app.filter_hits(),
                    app.messages().len()
                ));
            }
            // the counts give way before the name does, the one that changes least first and a running
            // filter last: a filter's words and four counts left a narrow header with no name in it.
            let named = crate::text::width(&left).min(HEAD_NAME) + crate::text::width(&mention);
            let right = loop {
                let right = if parts.is_empty() {
                    " ".to_string()
                } else if mention.is_empty() {
                    format!(" {} ", parts.join(" · "))
                } else {
                    format!(" · {} ", parts.join(" · "))
                };
                if parts.is_empty()
                    || named + crate::text::width(&right) <= area.width as usize
                {
                    break right;
                }
                parts.remove(0);
            };
            (left, mention, right)
        }
        None => (" pick a channel ".to_string(), String::new(), " ".to_string()),
    };
    // The topic sits between the name and the counts, in `faint`, cut to half the pane so a long
    // topic cannot push the counts off the line: 10.3 asks for exactly this row.
    // Below 40 columns of window the topic is the first thing the header gives up (ui-spec
    // 5.2 rule 5): the name and the counts are what the row is for, and a topic cut to
    // `ship it fr…` tells nobody anything.
    let topic = if app.head_topic.is_empty() || narrow {
        String::new()
    } else {
        format!("  {} ", app.head_topic.replace('\n', " "))
    };
    // The name comes first and keeps the room it needs; the topic gets what is left, cut. A topic
    // that squeezed the channel name to three letters would be the wrong trade.
    let room = (area.width as usize)
        .saturating_sub(crate::text::width(&mention) + crate::text::width(&right));
    let left_w = crate::text::width(&left).min(room);
    let topic = fit(&topic, room.saturating_sub(left_w).saturating_sub(1));
    let gap = room.saturating_sub(left_w + crate::text::width(&topic));
    let line = Line::from(vec![
        Span::styled(
            pad(&fit(&left, left_w), left_w),
            Style::default().fg(palette::text()),
        ),
        // under the counts, which change: in one ink the topic ran into them and was read first.
        Span::styled(topic, Style::default().fg(palette::faint())),
        // the counts end at the pane's edge whatever the topic's length: with a short one they stood
        // next to it, somewhere else in every channel.
        Span::styled(" ".repeat(gap), Style::default()),
        Span::styled(mention, Style::default().fg(palette::mention())),
        Span::styled(right, Style::default().fg(palette::dim())),
    ]);
    f.render_widget(
        Paragraph::new(line).style(Style::default().bg(palette::ground())),
        area,
    );
}

/// 10.12's action list: a compact box over the message pane, a row per action with the key beside
/// the label, so the menu teaches the keys it is a shortcut for instead of hiding them
/// (review-log 437).
fn draw_menu(f: &mut Frame, area: Rect, app: &App) {
    let rows = app.menu_rows();
    if app.menu.is_none() || rows.is_empty() {
        return;
    }
    let cursor = app.menu.unwrap_or(0).min(rows.len() - 1);
    // The footer is the way out and the box cannot outgrow the pane, so the rows give way first: in
    // a short pane the clamp ate the footer and left a list of keys with no key that leaves it
    // (review-log 554). The head says how many rows are out of sight, the way the list panes do.
    // The box may not be taller than 80% of the pane (7.1, box_rect), and the footer and the two
    // borders are rows the list does not get.
    let ceiling = (area.height as u32 * 8 / 10) as usize;
    let room = ceiling.saturating_sub(3).max(1);
    let first = cursor.saturating_sub(room.saturating_sub(1));
    let shown = rows.len().min(room);
    let mut lines: Vec<Line> = Vec::new();
    for (i, (label, key)) in rows.iter().enumerate().skip(first).take(shown) {
        lines.push(list_row(i == cursor, format!(" {} {} ", key, label)));
    }
    lines.push(Line::from(Span::styled(
        " \u{23ce} runs it \u{b7} esc closes",
        Style::default().fg(palette::faint()),
    )));
    let title = if shown < rows.len() {
        format!("actions · {} of {}", shown, rows.len())
    } else {
        "actions".to_string()
    };
    let body = overlay_sized(f, area, app, Some(&title), lines.len() as u16);
    fill_picked(&mut lines, body.width as usize);
    f.render_widget(
        Paragraph::new(lines).style(Style::default().bg(palette::panel())),
        body,
    );
}

/// `v`: the message's exact ts, author, thread and contents, over the conversation it is about
/// (review-log 446).
/// The detail box's rows, each fitted to the box it will be drawn in, with the cut marked. The ts is
/// the one value here a person might copy down, so a cut through it has to look like a cut.
fn detail_rows(lines: &[String], width: usize) -> Vec<String> {
    let room = width.saturating_sub(2);
    lines
        .iter()
        .map(|line| format!(" {} ", fit(line, room)))
        .collect()
}

/// The attach picker's head: its name, then the directory. At 24x14 the box gives 16 columns, the
/// path had no room, and the row read ` pick a file · …` - a separator with nothing after it
/// (review-log 632). What is typed has a line of its own in the box (review-log 719).
fn pick_head(path: &str, width: usize) -> String {
    let room = width.saturating_sub(16);
    if room >= 4 {
        return format!(" pick a file · {}", fit_tail(path, room));
    }
    // Below that the path is gone, so the separator goes with it.
    fit(" pick a file", width)
}

fn draw_detail(f: &mut Frame, area: Rect, app: &App) {
    let lines: Vec<String> = app.detail_lines();
    if lines.is_empty() {
        return;
    }
    let mut rows: Vec<Line> = lines
        .iter()
        .map(|l| {
            Line::from(Span::styled(
                format!(" {} ", l),
                Style::default().fg(palette::text()).bg(palette::panel()),
            ))
        })
        .collect();
    rows.push(Line::from(Span::styled(
        " any key closes",
        Style::default().fg(palette::faint()),
    )));
    let body = overlay_sized(f, area, app, Some("message"), rows.len() as u16);
    // The box is only as wide as the window, and a row wider than that used to be cut by the border
    // with no sign: at 40 columns the ts read `1766001400.00`, which is a different number from the
    // one on the message (review-log 606).
    let fitted = detail_rows(&lines, body.width as usize);
    for (row, text) in rows.iter_mut().zip(fitted) {
        *row = Line::from(Span::styled(
            text,
            Style::default().fg(palette::text()).bg(palette::panel()),
        ));
    }
    f.render_widget(
        Paragraph::new(rows).style(Style::default().bg(palette::panel())),
        body,
    );
}

fn draw_messages(f: &mut Frame, area: Rect, app: &App) {
    // A page key moves by what is on the screen, and the list reports that itself now: only the draw
    // knows how many lines each message took, so only the draw can say how many messages a screen
    // holds (review-log 396).
    // Where the read marker falls, so the first unread message has a line above it.
    let divider = app.divider_at();
    // 10.8: a search answer is a pane of its own, replacing the message list with the sidebar still
    // there - not a box over the conversation. The box was what got built, and it is gone now that
    // the pane draws the same rows (review-log 568).
    if app.search_open {
        draw_search(f, area, app);
        return;
    }
    draw_conversation(f, area, app, divider);
}

/// A search answer, as 10.8's pane: the list's rect, the rows, and the key line in the last row. The
/// rows keep the message row shape so the eye reads them the same way, and each says which channel
/// it came from - a result out of context is not a result (review-log 568).
fn draw_search(f: &mut Frame, area: Rect, app: &App) {
    // the pane's own style colours the cells and leaves their glyphs, so a scene stayed drawn between
    // the results.
    clear_to_paper(f, area);
    // The answer takes the list's rect, and its last row is the key line - where every other pane
    // keeps its keys (10.8, review-log 568).
    let [area, foot] = Layout::vertical([Constraint::Min(0), Constraint::Length(1)]).areas(area);
    // The two server kinds count their hits; the two local ones count what the directory gives.
    let rows = app.search_count() as usize;
    let height = area.height as usize;
    let mut lines: Vec<Line> = Vec::new();
    // 10.8 draws the filters a person typed as chips under the query: `in:#general` and
    // `from:@alice` read at a glance as chips and as noise as words in a sentence (review-log 572).
    let chips = search_chips(&app.search_query);
    if !chips.is_empty() {
        let mut spans: Vec<Span> = Vec::new();
        for chip in &chips {
            spans.push(Span::styled(
                format!(" {} ", chip),
                Style::default().fg(palette::text()).bg(palette::raised()),
            ));
            spans.push(Span::raw(" "));
        }
        lines.push(Line::from(spans));
    }
    // A files answer is a list of files: name and size, and the same focus edge, so the
    // pane reads the same way while the header says which kind it is.
    if app.search_kind == "files" {
        if app.file_hits.is_empty() {
            let note = search_empty_note(
                files_empty_note(&app.search_query),
                app.search_pending,
                area.width as usize,
            );
            push_search_note(&mut lines, height, note);
        }
        let top = window_top(app.search_cursor, height.saturating_sub(lines.len()));
        for (i, hit) in app.file_hits.iter().enumerate().skip(top) {
            let selected = i == app.search_cursor;
            let bg = if selected {
                palette::raised()
            } else {
                palette::panel()
            };
            let edge = if selected {
                Span::styled(glyph::FOCUS, Style::default().fg(palette::accent()).bg(bg))
            } else {
                Span::raw(" ")
            };
            let size = file_size(hit.bytes);
            let size = if size.is_empty() {
                String::new()
            } else {
                format!(" {} ", size)
            };
            let name_w = (area.width as usize).saturating_sub(crate::text::width(&size) + 3);
            lines.push(Line::from(vec![
                edge,
                Span::styled(
                    format!(" {} ", fit(&hit.name, name_w)),
                    search_ink(app.search_pending).bg(bg),
                ),
                Span::styled(size, Style::default().fg(palette::faint()).bg(bg)),
            ]));
            if lines.len() >= height {
                break;
            }
        }
    }
    // The two local kinds: 10.8 lists people and channels beside messages and files, and Slack has
    // no search for either, so they filter the directory the client already holds (review-log 569).
    if app.search_kind == "people" || app.search_kind == "channels" {
        let hits = if app.search_kind == "people" {
            app.people_hits()
        } else {
            app.channel_hits()
        };
        if hits.is_empty() {
            let note = fit(
                &format!(
                    "  no {} match \"{}\". esc closes this.",
                    app.search_kind, app.search_query
                ),
                area.width as usize,
            );
            push_search_note(&mut lines, height, note);
        }
        let top = window_top(app.search_cursor, height.saturating_sub(lines.len()));
        for (i, (_id, name)) in hits.iter().enumerate().skip(top) {
            let selected = i == app.search_cursor;
            let bg = if selected {
                palette::raised()
            } else {
                palette::panel()
            };
            let edge = if selected {
                Span::styled(glyph::FOCUS, Style::default().fg(palette::accent()).bg(bg))
            } else {
                Span::raw(" ")
            };
            let mark = if app.search_kind == "people" {
                glyph::PERSON
            } else {
                glyph::CHANNEL
            };
            lines.push(Line::from(vec![
                edge,
                Span::styled(
                    format!(" {} {} ", mark, name),
                    search_ink(app.search_pending).bg(bg),
                ),
            ]));
            if lines.len() >= height {
                break;
            }
        }
    }
    if app.search_hits.is_empty() && app.search_kind == "messages" {
        // 6's state table asks for `no results for "<query>"`: the empty answer names what was
        // asked, so a person can see the query that found nothing rather than wondering whether
        // the search ran at all (review-log 508).
        let note = if app.search_query.is_empty() {
            "  no results. esc closes this.".to_string()
        } else {
            format!(
                "  no results for \"{}\". esc closes this.",
                app.search_query
            )
        };
        let note = search_empty_note(note, app.search_pending, area.width as usize);
        push_search_note(&mut lines, height, note);
    }
    let top = window_top(app.search_cursor, height.saturating_sub(lines.len()));
    for (i, hit) in app.search_hits.iter().enumerate().skip(top) {
        if app.search_kind != "messages" {
            break;
        }
        let selected = i == app.search_cursor;
        let bg = if selected {
            palette::raised()
        } else {
            palette::panel()
        };
        let edge = if selected {
            Span::styled(glyph::FOCUS, Style::default().fg(palette::accent()).bg(bg))
        } else {
            Span::raw(" ")
        };
        let who = match hit.user_id.as_deref() {
            Some(id) if !id.is_empty() => app.name_of(id),
            _ => "?".to_string(),
        };
        let stamp = time_of(&hit.ts, app.timestamp_mode());
        // The channel is context and the text is the answer, and the row is fitted in that order:
        // the words keep a third of it before the author, the channel and the date are placed, and
        // whatever gives way gives way to them (review-log 386).
        let (mark, place) = hit_place(app, hit);
        let (author, where_, stamp) = search_row(area.width as usize, &who, mark, place, &stamp);
        let text_w = (area.width as usize).saturating_sub(
            crate::text::width(&author)
                + crate::text::width(&where_)
                + crate::text::width(&stamp)
                + 3,
        );
        lines.push(Line::from(vec![
            edge,
            Span::styled(author, search_ink(app.search_pending).bg(bg)),
            Span::styled(where_, Style::default().fg(palette::dim()).bg(bg)),
            Span::styled(
                pad(&fit(&body_text(app, &hit.text), text_w), text_w),
                search_ink(app.search_pending).bg(bg),
            ),
            Span::styled(
                if stamp.is_empty() {
                    String::new()
                } else {
                    format!(" {} ", stamp)
                },
                Style::default().fg(palette::dim()).bg(bg),
            ),
        ]));
        if lines.len() >= height {
            break;
        }
    }
    fill_picked(&mut lines, area.width as usize);
    f.render_widget(
        Paragraph::new(lines).style(Style::default().bg(palette::panel())),
        area,
    );
    // The key line, in the pane's last row where every other pane keeps it. It names the action the
    // kind answers, the movement keys and the way out, and drops the least useful of them first
    // rather than cutting a key (review-log 416, 568).
    f.render_widget(
        Paragraph::new(Line::from(Span::styled(
            search_answer_hint(&app.search_kind, rows == 0, foot.width as usize),
            Style::default().fg(palette::faint()),
        )))
        .style(Style::default().bg(palette::ground())),
        foot,
    );
}

/// the mark on a message that was changed after it was sent.
const EDITED: &str = " (edited)";

/// how many columns of words a row keeps beside its files and its replies. with fewer they go on a row
/// of their own under the words.
const TAIL_WORDS: usize = 16;

/// how many columns a reaction, card or file row needs to start under the words. with fewer it starts
/// at the pane's left, because the room is worth more than the line-up.
const UNDER_ROOM: usize = 40;

/// the rule above a message: the unread divider, the day, or both in one row. the stroke is `line` in
/// both, so a rule is quieter than any word, and only `new` is `accent` (10.3).
fn rule_line(fresh: bool, day: Option<&str>, width: usize) -> Line<'static> {
    let line = Style::default().fg(palette::line()).bg(palette::panel());
    let mut spans: Vec<Span> = Vec::new();
    let mut used = 0;
    if fresh {
        spans.push(Span::styled(" new ", line.fg(palette::accent())));
        used += 5;
    }
    if let Some(day) = day {
        let day = format!("{} ", day);
        used += 3 + crate::text::width(&day);
        spans.push(Span::styled("── ", line));
        spans.push(Span::styled(day, line.fg(palette::dim())));
    }
    spans.push(Span::styled("─".repeat(width.saturating_sub(used)), line));
    Line::from(spans)
}

/// the reactions under a message, the first glyph of them in the column `at`.
fn reaction_row(
    list: &[oblak_store::Reaction],
    at: usize,
    bg: ratatui::style::Color,
) -> Line<'static> {
    // `reaction_line` puts two columns of its own in front of its first one.
    let mut spans = vec![Span::styled(
        " ".repeat(at.saturating_sub(2)),
        Style::default().bg(bg),
    )];
    spans.extend(reaction_line(list, bg));
    Line::from(spans)
}

/// The conversation itself: the message list, its rows, and the divider above the first unread
/// message. It is drawn only when no answer is up: 10.8's answer is a pane of its own and takes
/// this rect, which is what the overlay in front of it never was (review-log 568).
fn draw_conversation(f: &mut Frame, area: Rect, app: &App, divider: Option<usize>) {
    // 6's state table: a channel this user is not in says so in the message area, with the key
    // that joins it, rather than showing an empty conversation and no reason for it (review-log
    // 509).
    if !app.open_member() {
        // `panel` and not `ground`: it is what the list is drawn on, and what the sentence's own
        // row is on, so the row does not show as a stripe.
        fill_paper(f.buffer_mut(), area, app, palette::panel());
        let [_, mid, _] = Layout::vertical([
            Constraint::Min(0),
            Constraint::Length(1),
            Constraint::Min(0),
        ])
        .areas(area);
        f.render_widget(
            Paragraph::new(Line::from(Span::styled(
                fit(
                    " you're not in this channel. press ↵ to join.",
                    mid.width as usize,
                ),
                // behind the words only: under the whole row it was a stripe across the scene that
                // the rows above and below let through.
                Style::default().fg(palette::faint()).bg(palette::panel()),
            ))),
            mid,
        );
        return;
    }
    // 6's state table gives the list a `start of channel` line at its top once the channel's
    // beginning has been reached. It is a row of its own above the list rather than a line pushed
    // into the list's buffer: a line at the top of that buffer moves every row the cursor, the
    // divider and the page step are counted against (review-log 506).
    let area = if (app.reached_start || app.history_asked) && !app.messages().is_empty() {
        // The channel's beginning is the stronger statement, so it wins over a page on its way,
        // and the loading line is 6's own words (review-log 507).
        let label = if app.reached_start {
            " start of channel"
        } else {
            " ↑ loading older…"
        };
        let [mark, rest] =
            Layout::vertical([Constraint::Length(1), Constraint::Min(0)]).areas(area);
        f.render_widget(
            Paragraph::new(Line::from(Span::styled(
                // to the edge, as a message's own rows are.
                pad(&fit(label, area.width as usize), area.width as usize),
                Style::default().fg(palette::faint()),
            )))
            .style(Style::default().bg(palette::panel())),
            mark,
        );
        rest
    } else {
        area
    };
    let height = area.height as usize;
    let mut lines: Vec<Line> = Vec::new();
    // Where each message's lines begin, so the page step can count what actually reached the screen
    // rather than what the height could have held (review-log 396).
    let mut starts: Vec<usize> = Vec::new();
    let mut prev_day: Option<String> = None;

    // 452: a filter that matches nothing says so. Falling back to the empty-channel note would
    // tell a person the channel has no messages when it has plenty and none of them match.
    if app.messages().is_empty() || (app.filter_on() && app.filter_hits() == 0) {
        // 6 puts the empty channel's note in the middle of the message area, on the row the not-a-member
        // sentence has. it was on the second row (review-log 741). a filter's note is not in that table
        // and stays at the top.
        let above = if app.filter_on() {
            1
        } else {
            height.saturating_sub(1) / 2
        };
        lines.extend((0..above).map(|_| Line::from("")));
        lines.push(Line::from(Span::styled(
            if app.filter_on() {
                fit(
                    " nothing in the loaded messages matches that filter",
                    area.width as usize,
                )
            } else {
                // it can hold a person's name, so it can be wider than any pane.
                fit(&app.empty_note(), area.width as usize)
            },
            Style::default().fg(palette::faint()),
        )));
    } else {
        // The window follows the cursor, not the tail: `g g` jumps to the first message, `k` walks
        // up, and a pane that always drew the last `height` messages left the cursor on a message
        // nobody could see - with 200 rows and a 25-row pane, `g g` moved the cursor to message 0
        // and the screen still showed 175 to 199 (review-log 395).
        // 452: a filter narrows the list to the messages that match, and the window follows the
        // cursor through what is left rather than through everything that was loaded.
        let total = app.messages().len();
        // The kept indices are walked, not collected: a page of 2,000 cost a Vec of 2,000 usizes on
        // every frame to work out a window of 20 rows, and nothing outside the window is read again
        // (review-log 737).
        let kept_n = (0..total).filter(|i| app.filter_keeps(*i)).count();
        let at = if app.msg_cursor < total && app.filter_keeps(app.msg_cursor) {
            (0..app.msg_cursor).filter(|i| app.filter_keeps(*i)).count()
        } else {
            kept_n.saturating_sub(1)
        };
        let first = at
            .saturating_sub(height.saturating_sub(1))
            .min(kept_n.saturating_sub(height));
        let kept_from = |from: usize| (from..total).filter(move |i| app.filter_keeps(*i));
        // the time is a column of its own, as wide as the widest of the rows on screen and set to the
        // right in it, so `Mon 14:02` over `14:05` does not move the edge the words stop at. below 60
        // columns it is a suffix and there is no column (5.2 rule 4).
        let narrow = (area.width as usize) < 60;
        let time_w = if narrow {
            0
        } else {
            kept_from(first)
                .take(height)
                .map(|i| &app.messages()[i])
                .filter(|m| !m.is_system)
                .map(|m| crate::text::width(&time_of(&m.ts, app.timestamp_mode())))
                .max()
                .unwrap_or(0)
        };
        // the time the row above drew, so the same one again under it can be quieter.
        let mut last_stamp = String::new();
        for i in kept_from(first) {
            // a row that cannot reach the screen is not built: the list is as tall as the pane, and a
            // page of 2,000 messages cost 2 KiB a message whether it was drawn or not, which is about
            // 4 MiB a frame at the cap (review-log 736).
            if lines.len() >= height {
                break;
            }
            let m = &app.messages()[i];
            starts.push(lines.len());
            // The unread divider sits above the first message past the read marker, and only when that
            // message is on screen. 476: a date divider when the day changes, between days only: the
            // first message on the screen has nothing above it to be separated from.
            let fresh = Some(i) == divider;
            let label = day_label(&m.ts);
            let new_day = prev_day.as_deref().is_some_and(|d| d != label);
            // both in one place are one row: two rules on top of each other cost a row of words.
            if fresh || new_day {
                lines.push(rule_line(
                    fresh,
                    new_day.then_some(label.as_str()),
                    area.width as usize,
                ));
            }
            // The label is remembered whether or not a divider was drawn: the first message on
            // the screen sets it, so the second one can compare against it.
            prev_day = Some(label);
            // after the dividers, which are not part of the message and are never lit with it.
            let from = lines.len();
            let selected = i == app.msg_cursor;
            let bg = if selected {
                palette::raised()
            } else {
                palette::panel()
            };
            let edge = if selected {
                Span::styled(glyph::FOCUS, Style::default().fg(palette::accent()).bg(bg))
            } else {
                Span::raw(" ")
            };
            // A system message is one centred line in dim, as 10.3 asks: who joined, who set the
            // topic. It has no author column and no timestamp, because nobody said it.
            if m.is_system {
                let text = fit(
                    &body_text(app, &m.text),
                    (area.width as usize).saturating_sub(4),
                );
                let left = (area.width as usize).saturating_sub(crate::text::width(&text)) / 2;
                // the cursor stops here too, so it has the same edge as any row. the edge takes the
                // first of the centring spaces, so the words do not move when it arrives.
                lines.push(Line::from(vec![
                    edge,
                    Span::styled(
                        format!("{}{}", " ".repeat(left.saturating_sub(1)), text),
                        Style::default().fg(palette::dim()).bg(bg),
                    ),
                ]));
                fill_band(&mut lines[from..], area.width as usize, bg);
                last_stamp.clear();
                continue;
            }
            // A message being read in full: its text wrapped under the row, one line
            // per screen-width of words, so nothing is cut.
            let open = app.expanded.as_deref() == Some(m.ts.as_str());
            let who = match m.user_id.as_deref() {
                Some(id) if !id.is_empty() => app.name_of(id),
                _ => "?".to_string(),
            };
            // 60 is where the row gives up the time's own column too (5.2 rule 4).
            let author = format!(" {} ", pad(&who, name_column(area.width as usize, 12, 60)));
            // a run is one person's messages with nothing between them: a day, the unread divider or a
            // system line starts a new one, because the name is no longer on the row above. a filtered
            // list is a list of matches and not a run: the message above in the channel may not be the
            // row above on the screen.
            let first_of_run = app.filter_on()
                || i == 0
                || fresh
                || new_day
                || app
                    .messages()
                    .get(i - 1)
                    .is_none_or(|p| p.is_system || p.user_id != m.user_id);
            // compact names a run once and keeps the space, so the words still line up. comfortable
            // names every row, the ones after the first in `faint`, so where one person stops and the
            // next starts is seen without reading the names. his own name is `accent` (4.2).
            let author_ink = if !first_of_run {
                palette::faint()
            } else if app.mine(m) {
                palette::accent()
            } else {
                palette::text()
            };
            let author = if !first_of_run && app.density() == "compact" {
                " ".repeat(crate::text::width(&author))
            } else {
                author
            };
            // Below 60 columns the time rides on the first row of a run and the rest of the
            // run keeps the room (ui-spec 5.2 rule 4): a stamp on every row of a 30-column
            // window leaves the words four characters.
            let stamp = if narrow && !first_of_run {
                String::new()
            } else {
                time_of(&m.ts, app.timestamp_mode())
            };
            // And below the width that leaves words room, the stamp goes whole: at 24 columns the
            // row read `Alice Mehta  2025-1`, a date cut into a different date, with no words
            // beside it. The date is the cheapest fact on the row (review-log 621).
            let stamp = if narrow
                && (area.width as usize)
                    < crate::text::width(&author) + crate::text::width(&stamp) + 12
            {
                String::new()
            } else {
                stamp
            };
            // the same time as the row above says nothing new, so it is there and quieter.
            let stamp_ink = if !first_of_run && stamp == last_stamp {
                palette::faint()
            } else {
                palette::dim()
            };
            let time = if !narrow {
                let gap = time_w.saturating_sub(crate::text::width(&stamp));
                format!(" {}{} ", " ".repeat(gap), stamp)
            } else if stamp.is_empty() {
                "  ".to_string()
            } else {
                // two of the columns the words hold back: unpainted, the row stopped short of the
                // edge.
                format!(" {}  ", stamp)
            };
            // A deleted message keeps its place and says so; its words are not drawn. The
            // sidecar withholds them, and a row that still showed them would undo that
            // (ui-spec 8.3, review-log 94).
            let deleted = m.is_deleted;
            let (words, words_ink) = if deleted {
                ("this message was deleted", palette::faint())
            } else {
                (m.text.as_str(), palette::text())
            };
            // the column the words start in, and the one that what belongs to them starts in.
            let words_at = 1 + crate::text::width(&author);
            let under_at = if area.width as usize >= words_at + UNDER_ROOM {
                words_at
            } else {
                2
            };
            let text_w =
                (area.width as usize).saturating_sub(words_at + crate::text::width(&time));
            // `(edited)`, the files and the replies are the row's and not the words': glued to the end
            // of the words, they were the first thing a long message cut off.
            let mut tail = if m.edited_ts.is_some() && !deleted {
                EDITED.to_string()
            } else {
                String::new()
            };
            let mut extras = if deleted {
                String::new()
            } else {
                format!("{}{}", files_summary(&m.files), context_summary(m))
            };
            // The body as styled runs, so a code span keeps its background and a bold word is
            // bold; everything else on the row is one span each (review-log 372).
            let (mut body, mut used) = body_runs(app, words, text_w, words_ink, bg);
            let mut below = String::new();
            let tail_w = crate::text::width(&tail);
            let wanted = tail_w + crate::text::width(&extras);
            if used > 0 && wanted > 0 && used + wanted > text_w {
                let floor = used.min(TAIL_WORDS);
                if floor + wanted > text_w {
                    // no room beside words worth reading, so they have a row of their own under them.
                    below = std::mem::take(&mut extras);
                }
                if floor + tail_w > text_w {
                    // the marker gives way before the words do.
                    tail.clear();
                }
                let held = crate::text::width(&tail) + crate::text::width(&extras);
                (body, used) = body_runs(app, words, text_w.saturating_sub(held), words_ink, bg);
            }
            tail.push_str(&extras);
            // with no words the file is what was said, so it starts where words start.
            if used == 0 {
                tail = tail.trim_start().to_string();
            }
            let tail = fit(&tail, text_w.saturating_sub(used));
            let gap = text_w.saturating_sub(used + crate::text::width(&tail));
            let mut row: Vec<Span> = vec![
                edge,
                Span::styled(author, Style::default().fg(author_ink).bg(bg)),
            ];
            row.extend(body);
            if !tail.is_empty() {
                row.push(Span::styled(
                    tail,
                    Style::default().fg(palette::dim()).bg(bg),
                ));
            }
            if gap > 0 {
                row.push(Span::styled(" ".repeat(gap), Style::default().bg(bg)));
            }
            row.push(Span::styled(time, Style::default().fg(stamp_ink).bg(bg)));
            lines.push(Line::from(row));
            last_stamp = stamp;
            if !below.is_empty() {
                lines.push(Line::from(Span::styled(
                    format!(
                        "{}{}",
                        " ".repeat(under_at),
                        fit(
                            below.trim_start(),
                            (area.width as usize).saturating_sub(under_at + 1)
                        )
                    ),
                    Style::default().fg(palette::dim()).bg(bg),
                )));
            }
            // The reaction line goes under the body, in its own styles: the reader's own in
            // `accent`, everyone else's in `dim`, then a `+` (ui-spec 10.3, review-log 403).
            if !deleted && !m.reactions.is_empty() {
                lines.push(reaction_row(&m.reactions, under_at, bg));
            }
            // A message from an app can carry a row of buttons, and a terminal cannot press one.
            // The row says so on a line of its own instead of drawing a button that does nothing;
            // the sidecar sends the count and not the blocks, because a client that cannot press a
            // button has no use for its label (ui-spec 3.2, review-log 393).
            // 10.22: a link preview or a bot card sits under the body and over the buttons line,
            // one dim line for its title and one for its text. A message with none draws nothing
            // here at all, which is most messages.
            let under_w = (area.width as usize).saturating_sub(under_at + 1);
            for line in card_lines(&m.cards, under_w) {
                lines.push(Line::from(Span::styled(
                    format!("{}{}", " ".repeat(under_at), line),
                    Style::default().fg(palette::dim()).bg(bg),
                )));
            }
            if m.blocks > 0 {
                lines.push(Line::from(Span::styled(
                    // Cut with an ellipsis at a narrow window rather than by the pane's edge: the
                    // line has to say what it means, and half a sentence says nothing.
                    format!(
                        "{}{}",
                        " ".repeat(under_at),
                        fit("app buttons can't be pressed from oblak", under_w)
                    ),
                    Style::default().fg(palette::dim()).bg(bg),
                )));
            }
            // A message being read in full: its text wrapped under the row, so nothing is
            // cut at the pane's edge.
            if open && !deleted {
                // A message longer than the setting says so and stops: filling the whole list
                // with one message is the thing the setting exists to prevent.
                // A message read in full draws its mrkdwn: code spans keep their own background,
                // and a fenced block gets the `│` edge and its language label (ui-spec 7.5).
                let mut pieces: Vec<Vec<Seg>> = Vec::new();
                let width = area.width as usize;
                for block in crate::mrkdwn::blocks(&m.text) {
                    match block {
                        crate::mrkdwn::Block::Line(runs) => {
                            pieces.extend(wrap_segs(&segs_of(app, &runs), width.saturating_sub(4)));
                        }
                        crate::mrkdwn::Block::Fence { lang, body } => {
                            if !lang.is_empty() {
                                pieces.push(vec![Seg {
                                    text: format!("│ {}", lang),
                                    ..Seg::plain()
                                }]);
                            }
                            for line in body {
                                for piece in wrap(&line, width.saturating_sub(6)) {
                                    pieces.push(vec![Seg {
                                        text: format!("│ {}", piece),
                                        code: true,
                                        ..Seg::plain()
                                    }]);
                                }
                            }
                        }
                        crate::mrkdwn::Block::Quote(lines) => {
                            for runs in lines {
                                let wrapped =
                                    wrap_segs(&segs_of(app, &runs), width.saturating_sub(6));
                                if wrapped.is_empty() {
                                    pieces.push(vec![Seg {
                                        text: "│".to_string(),
                                        dim: true,
                                        ..Seg::plain()
                                    }]);
                                }
                                for mut line in wrapped {
                                    line.insert(
                                        0,
                                        Seg {
                                            text: "│ ".to_string(),
                                            dim: true,
                                            ..Seg::plain()
                                        },
                                    );

                                    pieces.push(line);
                                }
                            }
                        }
                    }
                }
                let room = app.collapse_lines();
                let shown = pieces.len().min(room);
                for line in pieces.iter().take(shown) {
                    let mut spans: Vec<Span> = vec![Span::styled(
                        "   ".to_string(),
                        Style::default().fg(palette::text()).bg(bg),
                    )];
                    for seg in line {
                        let mut style = Style::default()
                            .fg(if seg.dim {
                                palette::dim()
                            } else {
                                palette::text()
                            })
                            // `line` and not `raised`: a selected row is `raised` itself.
                            .bg(if seg.code { palette::line() } else { bg });
                        if seg.bold {
                            style = style.add_modifier(ratatui::style::Modifier::BOLD);
                        }
                        spans.push(Span::styled(seg.text.clone(), style));
                    }
                    lines.push(Line::from(spans));
                }
                if pieces.len() > shown {
                    lines.push(Line::from(Span::styled(
                        format!(
                            "   \u{2026} {} more lines: space closes this",
                            pieces.len() - shown
                        ),
                        Style::default().fg(palette::faint()).bg(bg),
                    )));
                }
                // The card 10.7 draws: a box around the name, the pixel size and the weight, with
                // the picture inside it when the settings allow one and the thumbnail has arrived.
                // The inline chip on the collapsed row is the one-line stand-in; this is where a
                // person reads what they are about to save, so it is a card and not a sentence
                // (review-log 375).
                // `line`, as every other edge on the screen: the frame is not a word.
                let edge = Style::default().fg(palette::line()).bg(bg);
                // round in a look, square in the two built-in palettes, as the boxes are.
                let corners = if in_a_look(app) {
                    ["\u{256d}", "\u{256e}", "\u{2570}", "\u{256f}"]
                } else {
                    ["\u{250c}", "\u{2510}", "\u{2514}", "\u{2518}"]
                };
                for (at, file) in m.files.iter().enumerate() {
                    let size = file_size(file.size);
                    // 10.7 prints `1920x1080 · 412 KB`, and only the half the sidecar knows:
                    // `0x0` is not a size.
                    let dims = if file.width > 0 && file.height > 0 {
                        format!("{}x{}", file.width, file.height)
                    } else {
                        String::new()
                    };
                    let right = match (dims.is_empty(), size.is_empty()) {
                        (false, false) => format!("{} · {}", dims, size),
                        (false, true) => dims.clone(),
                        (true, false) => size.clone(),
                        (true, true) => String::new(),
                    };
                    let left = format!("\u{25a4} {}", file.name);
                    // The box hugs its words and never reaches the pane's edge: a card as wide as
                    // the window is a border drawn around the conversation, not around a file.
                    // A box wide enough for the picture when there is one to draw, so a small
                    // file name does not shrink the card until its preview no longer fits.
                    let pictured = app.previews_on()
                        && app
                            .image_file(m)
                            .and_then(|(id, _)| {
                                app.previews.peek(
                                    &id,
                                    crate::app::PREVIEW_COLS,
                                    crate::app::PREVIEW_ROWS,
                                )
                            })
                            .is_some();
                    let inner = (crate::text::width(&left) + crate::text::width(&right) + 4)
                        .max(if pictured {
                            crate::app::PREVIEW_COLS as usize + 2
                        } else {
                            20
                        })
                        .min((area.width as usize).saturating_sub(6))
                        .max(8);
                    lines.push(Line::from(Span::styled(
                        format!("   {}{}{}", corners[0], "\u{2500}".repeat(inner), corners[1]),
                        edge,
                    )));
                    let body_w = inner.saturating_sub(2);
                    let mut body = format!(" {}", fit(&left, body_w));
                    let pad = body_w
                        .saturating_sub(crate::text::width(&body) + crate::text::width(&right));
                    body.push_str(&" ".repeat(pad));
                    body.push_str(&right);
                    body.push(' ');
                    lines.push(Line::from(vec![
                        Span::styled("   \u{2502}", edge),
                        Span::styled(body, Style::default().fg(palette::text()).bg(bg)),
                        Span::styled("\u{2502}", edge),
                    ]));
                    // The picture, inside the box: two pixels to a cell, the top as the foreground
                    // and the bottom as the background, which is why it is drawn with `▀`. Only
                    // when the box is wide enough to hold it, because a preview spilling over the
                    // border is worse than no preview at all.
                    if pictured && inner >= crate::app::PREVIEW_COLS as usize + 2 {
                        if let Some((file_id, _)) = app.image_file(m) {
                            if let Some(p) = app.previews.peek(
                                &file_id,
                                crate::app::PREVIEW_COLS,
                                crate::app::PREVIEW_ROWS,
                            ) {
                                for cells in &p.lines {
                                    let mut spans: Vec<Span> =
                                        vec![Span::styled("   \u{2502} ", edge)];
                                    for cell in cells {
                                        spans.push(Span::styled(
                                            glyph::BLOCK,
                                            Style::default()
                                                .fg(palette::rgb(
                                                    cell.top[0],
                                                    cell.top[1],
                                                    cell.top[2],
                                                ))
                                                .bg(palette::rgb(
                                                    cell.bottom[0],
                                                    cell.bottom[1],
                                                    cell.bottom[2],
                                                )),
                                        ));
                                    }
                                    spans.push(Span::styled(" ", Style::default().bg(bg)));
                                    let used = cells.len() + 2;
                                    if inner > used {
                                        spans.push(Span::styled(
                                            " ".repeat(inner - used),
                                            Style::default().bg(bg),
                                        ));
                                    }
                                    spans.push(Span::styled("\u{2502}", edge));
                                    lines.push(Line::from(spans));
                                }
                            }
                        }
                    }
                    lines.push(Line::from(Span::styled(
                        format!("   {}{}{}", corners[2], "\u{2500}".repeat(inner), corners[3]),
                        edge,
                    )));
                    // What the card can say about itself, once, under the last card: where it went,
                    // that it failed and that the key that failed tries again, or the two keys that
                    // act on it (review-log 379). The client saves the first file, so it says which
                    // one rather than promising all of them.
                    if at + 1 == m.files.len() {
                        let first = m.files.first().map(|f| f.id.clone()).unwrap_or_default();
                        // A picture the terminal cannot draw says so instead of looking like a
                        // file that simply has no preview yet (ui-spec 10.7, review-log 380).
                        let undrawable = m.files.first().is_some_and(|f| {
                            f.mimetype.starts_with("image/") && !crate::app::is_image_name(&f.name)
                        });
                        let plain = if undrawable {
                            "no preview in a terminal \u{b7} \u{23ce} open"
                        } else {
                            "\u{23ce} open \u{b7} o saves it"
                        };
                        let hint = if let Some((id, path)) = &app.saved {
                            if *id == first {
                                format!("\u{2713} {}", path)
                            } else {
                                plain.to_string()
                            }
                        } else if let Some((id, why, retry)) = &app.save_error {
                            if *id == first {
                                if *retry {
                                    format!("\u{2715} failed: {} \u{b7} \u{23ce} retry", why)
                                } else {
                                    format!("\u{2715} {}", why)
                                }
                            } else {
                                plain.to_string()
                            }
                        } else {
                            plain.to_string()
                        };
                        lines.push(Line::from(Span::styled(
                            format!("   {}", hint),
                            Style::default().fg(palette::faint()).bg(bg),
                        )));
                    }
                }
            }
            // every row of a message, lit or not. a look's scene is painted before the words, and it
            // showed in whatever a reaction or a card row left unwritten: the scene is for where
            // nothing is said.
            fill_band(&mut lines[from..], area.width as usize, bg);
        }
    }

    // The list scrolls by line, not by message: the window is the last `height` lines of what was
    // built, so the newest thing on the screen - the second line of an expanded message, a thread's
    // row, the note under a message with app buttons - is the one that survives a short window.
    // Choosing the first message by message count instead clipped exactly those extra lines off
    // the bottom, which is how a message with buttons came to say nothing about them at 40x16
    // (review-log 394). The cost is that a message taller than the window shows its tail, which is
    // what a scroll does.
    let overflow = lines.len().saturating_sub(height);
    let mut dropped = 0usize;
    if overflow > 0 {
        if app.msg_cursor + 1 >= app.messages().len() {
            // At the bottom of the list the newest lines are the ones to keep, so the extra line
            // under the last message survives a short window (review-log 394).
            lines.drain(0..overflow);
            dropped = overflow;
        } else {
            // Higher up, the window is following the cursor and the rows below it are the ones
            // that fall off; draining the front here would push the cursor off the screen, which
            // is the bug this entry is about (review-log 395).
            lines.truncate(height);
        }
    }
    // The page a key steps by is what the pane drew, not what its height could hold: a screen
    // carrying an expanded message, a thread row or a note under a message holds fewer messages than
    // it has rows, and `ctrl+d` should move by the messages a reader can actually see (review-log
    // 396). One message is the floor, so a key still moves on a screen that fits none of them.
    let shown = starts
        .iter()
        .filter(|&&at| at >= dropped && at < dropped + lines.len())
        .count()
        .max(1);
    app.msg_page.set(shown);
    f.render_widget(
        Paragraph::new(lines).style(Style::default().bg(palette::panel())),
        area,
    );
}

/// Break text into lines of at most `width` columns, on spaces where it can, so a long
/// message reads in full instead of being cut at the pane's edge.
/// Slack's wire syntax turned into what a person reads: `<@U123>` as `@name`, `<#C123|general>`
/// as `#general`, and `:tada:` as the emoji when the built-in table has that name (ui-spec 7.5).
/// Names come from the same table the sidebar uses, so an id nobody named stays the id it is -
/// which is honest, where an empty `@` would not be. A message body is drawn as words, not as
/// Slack's protocol, and before this it was drawn as `<@U123>` and `:tada:` (review-log 368).
/// A message body on one line: mrkdwn flattened (a row is one line, so a fence cannot be drawn
/// there) and the wire syntax rendered. Everything that draws a message as a single string goes
/// through this, so a backtick never reaches the screen (review-log 371).
/// A message body as styled runs, cut to `width`, and how many columns of it they take: a code span
/// keeps its own background and `*bold*` is bold, which is what one styled span could not do
/// (review-log 372). What the row draws beyond the body is the caller's.
/// A code span's own padding: a space either side so its background does not touch the word beside
/// it - and not a second one where that word already ends or begins with a space. `this is `code``
/// was drawing as `this is  code`, which is the kind of thing a person notices in every message
/// (review-log 383).
fn code_pad(text: &str, before: bool, after: bool) -> String {
    format!(
        "{}{}{}",
        if before { "" } else { " " },
        text,
        if after { "" } else { " " }
    )
}

fn body_runs(
    app: &App,
    text: &str,
    width: usize,
    fg: ratatui::style::Color,
    bg: ratatui::style::Color,
) -> (Vec<Span<'static>>, usize) {
    use ratatui::style::Modifier;
    let mut out: Vec<Span<'static>> = Vec::new();
    let mut used = 0usize;
    // The blocks are flattened to runs here rather than through `flat()`, which drops the markers
    // as it joins: a bold run has to survive to this loop to be drawn bold.
    let mut runs: Vec<crate::mrkdwn::Piece> = Vec::new();
    for block in crate::mrkdwn::blocks(text) {
        if !runs.is_empty() {
            runs.push(crate::mrkdwn::Piece::Text(" ".into()));
        }
        match block {
            crate::mrkdwn::Block::Line(line) => runs.extend(line),
            crate::mrkdwn::Block::Fence { body, .. } => {
                runs.push(crate::mrkdwn::Piece::Text(body.join(" ")))
            }
            crate::mrkdwn::Block::Quote(lines) => {
                for (i, line) in lines.into_iter().enumerate() {
                    if i > 0 {
                        runs.push(crate::mrkdwn::Piece::Text(" ".into()));
                    }
                    runs.extend(line);
                }
            }
        }
    }
    let texts: Vec<(String, bool, bool)> = runs
        .into_iter()
        .map(|piece| match piece {
            crate::mrkdwn::Piece::Text(t) => (rendered(app, &t), false, false),
            crate::mrkdwn::Piece::Bold(t) => (rendered(app, &t), true, false),
            crate::mrkdwn::Piece::Code(t) => (t, false, true),
        })
        .collect();
    for (i, (text, bold, code)) in texts.iter().enumerate() {
        if used >= width {
            break;
        }
        let (bold, code) = (*bold, *code);
        let raw = if code {
            code_pad(
                text,
                i == 0 || texts[i - 1].0.ends_with(' '),
                i + 1 == texts.len() || texts[i + 1].0.starts_with(' '),
            )
        } else {
            text.clone()
        };
        let room = width - used;
        let wide = crate::text::width(&raw);
        let (shown, taken) = if wide > room {
            // measured and not taken as `room`: a cut before a glyph of two columns leaves one over,
            // and the time after it stood a column out.
            let cut = fit(&raw, room);
            let taken = crate::text::width(&cut);
            (cut, taken)
        } else {
            (raw, wide)
        };
        used += taken;
        let mut style = Style::default()
            .fg(if code { palette::text() } else { fg })
            // `line` and not `raised`: a selected row is `raised` itself.
            .bg(if code { palette::line() } else { bg });
        if bold {
            style = style.add_modifier(Modifier::BOLD);
        }
        out.push(Span::styled(shown, style));
        if taken < wide {
            break;
        }
    }
    (out, used)
}

/// One styled run of a body being read in full: its words and the three things a terminal can draw
/// on them (review-log 373).
#[derive(Clone, Default)]
struct Seg {
    text: String,
    bold: bool,
    code: bool,
    dim: bool,
}

impl Seg {
    fn plain() -> Seg {
        Seg::default()
    }
}

/// One line's runs as segments. A code span keeps a space either side so its background does not
/// touch the word before it.
fn segs_of(app: &App, runs: &[crate::mrkdwn::Piece]) -> Vec<Seg> {
    let texts: Vec<(String, bool, bool)> = runs
        .iter()
        .map(|run| match run {
            crate::mrkdwn::Piece::Text(t) => (rendered(app, t), false, false),
            crate::mrkdwn::Piece::Bold(t) => (rendered(app, t), true, false),
            crate::mrkdwn::Piece::Code(t) => (t.clone(), false, true),
        })
        .collect();
    let mut out: Vec<Seg> = Vec::new();
    for (i, (text, bold, code)) in texts.iter().enumerate() {
        let text = if *code {
            code_pad(
                text,
                i == 0 || texts[i - 1].0.ends_with(' '),
                i + 1 == texts.len() || texts[i + 1].0.starts_with(' '),
            )
        } else {
            text.clone()
        };
        out.push(Seg {
            text,
            bold: *bold,
            code: *code,
            dim: false,
        });
    }
    out
}

/// `wrap` for styled runs: the same word wrap, with every word keeping the style of the run it came
/// from, so a bold word in a message read in full is still bold where it lands (review-log 373).
fn wrap_segs(segs: &[Seg], width: usize) -> Vec<Vec<Seg>> {
    let mut out: Vec<Vec<Seg>> = Vec::new();
    let mut line: Vec<Seg> = Vec::new();
    let mut used = 0usize;
    for seg in segs {
        for word in seg.text.split_whitespace() {
            let w = crate::text::width(word);
            let extra = if line.is_empty() { 0 } else { 1 };
            if !line.is_empty() && used + extra + w > width {
                out.push(std::mem::take(&mut line));
                used = 0;
            }
            if !line.is_empty() {
                if let Some(last) = line.last_mut() {
                    last.text.push(' ');
                }
                used += 1;
            }
            used += w;
            line.push(Seg {
                text: word.to_string(),
                ..seg.clone()
            });
        }
    }
    if !line.is_empty() {
        out.push(line);
    }
    out
}

fn body_text(app: &App, text: &str) -> String {
    rendered(app, &crate::mrkdwn::flat(text))
}

fn rendered(app: &App, text: &str) -> String {
    if !text.contains('<') && !text.contains(':') {
        return text.to_string();
    }
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(ch) = rest.chars().next() {
        if let Some(after) = rest.strip_prefix("<@") {
            if let Some(end) = after.find('>') {
                let id = &after[..end];
                let name = app.name_of(id);
                out.push('@');
                // An id with no name yet draws `@someone` rather than `@U123`: the id is Slack's
                // protocol and reads as a broken mention, the names are asked for once per page
                // (`names_wanted`), so this is a state that passes (review-log 648).
                out.push_str(if name == id { "someone" } else { &name });
                rest = &after[end + 1..];
                continue;
            }
        }
        if let Some(after) = rest.strip_prefix("<#") {
            if let Some(end) = after.find('>') {
                let inner = &after[..end];
                // A channel link carries its name after the `|` when Slack has one; without it the
                // id is looked up in the sidebar the client already holds, and a channel nobody can
                // name reads `#a channel` rather than `#C123` - the id is protocol, and it reads as a
                // broken reference (review-log 649).
                let id = inner.split('|').next().unwrap_or(inner);
                let name = match inner.split('|').nth(1) {
                    Some(label) if !label.is_empty() => label.to_string(),
                    _ => app
                        .rows
                        .iter()
                        .find(|r| r.id == id)
                        .map(|r| r.name.clone())
                        .filter(|n| !n.is_empty())
                        .unwrap_or_else(|| "a channel".to_string()),
                };
                out.push('#');
                out.push_str(&name);
                rest = &after[end + 1..];
                continue;
            }
        }
        if let Some(after) = rest.strip_prefix("<!") {
            if let Some(end) = after.find('>') {
                // `<!here>`, `<!channel>` and `<!everyone>` are broadcasts and `<!subteam^S1|@design>`
                // is a user group. Slack draws both with the `@` the person typed, and so does this;
                // the group's label after the `|` is what a reader recognises, the id is not.
                let inner = &after[..end];
                let label = match inner.split('|').nth(1) {
                    Some(label) if !label.is_empty() => label.to_string(),
                    _ => match inner.split('^').next().unwrap_or(inner) {
                        "here" => "@here".to_string(),
                        "channel" => "@channel".to_string(),
                        "everyone" => "@everyone".to_string(),
                        other => format!("@{}", other),
                    },
                };
                out.push_str(&label);
                rest = &after[end + 1..];
                continue;
            }
        }
        if let Some(after) = rest.strip_prefix('<') {
            if let Some(end) = after.find('>') {
                // A link arrives as `<url|label>` or `<url>`: the label is what the person typed and
                // the url is where it points, so a labelled link draws its label and a bare one draws
                // the url without the brackets. The bracket itself is Slack's protocol, not words.
                let inner = &after[..end];
                let label = match inner.split_once('|') {
                    Some((_, label)) if !label.is_empty() => label.to_string(),
                    _ => inner.to_string(),
                };
                if !label.is_empty() && !inner.starts_with('@') && !inner.starts_with('#') {
                    out.push_str(&label);
                    rest = &after[end + 1..];
                    continue;
                }
            }
        }
        if let Some(after) = rest.strip_prefix(':') {
            if let Some(end) = after.find(':') {
                let name = &after[..end];
                let tail = &after[end + 1..];
                // One letter against a word is not a shortcode: `a:b:c` is an address or a path,
                // and `b` is the name of an emoji (review-log 689).
                let glued =
                    name.len() == 1 && out.ends_with(|c: char| c.is_alphanumeric() || c == ':');
                // A tone is a second shortcode against the first, which is what the picker writes.
                let toned = tail
                    .strip_prefix(":skin-tone-")
                    .and_then(|t| t.split_once(':'))
                    .filter(|(tone, _)| matches!(*tone, "2" | "3" | "4" | "5" | "6"));
                let (glyph, tail) = match toned {
                    _ if glued => (None, tail),
                    Some((tone, tail)) => {
                        let name = format!("{}::skin-tone-{}", name, tone);
                        (crate::app::emoji_by_name(&name), tail)
                    }
                    None => (crate::app::emoji_by_name(name), tail),
                };
                if let Some(glyph) = glyph {
                    out.push_str(glyph);
                    rest = tail;
                    continue;
                }
            }
        }
        out.push(ch);
        rest = &rest[ch.len_utf8()..];
    }
    out
}

fn wrap(text: &str, width: usize) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut line = String::new();
    for word in text.split_whitespace() {
        let extra = if line.is_empty() { 0 } else { 1 };
        if !line.is_empty() && crate::text::width(&line) + extra + crate::text::width(word) > width
        {
            out.push(std::mem::take(&mut line));
        }
        if !line.is_empty() {
            line.push(' ');
        }
        line.push_str(word);
    }
    if !line.is_empty() {
        out.push(line);
    }
    out
}

/// Reactions as one dim tail on the row: `:tada:2 :heart:1`. A row with none gets
/// nothing, so the common case is unchanged.
/// Files as one dim tail on the row: `📎 notes.txt`. The name is what a reader needs;
/// the size and the id are for the save, not for the line.
/// How many replies a message has, said on the row: 10.3's row carries the thread's size, and a
/// message with a conversation under it that says nothing about it hides the conversation.
fn replies_summary(n: u32) -> String {
    match n {
        0 => String::new(),
        1 => "  \u{21b3} 1 reply".to_string(),
        n => format!("  \u{21b3} {} replies", n),
    }
}

/// what a message has to do with a thread: how many replies are under it, or that it is itself a reply
/// that was also sent to the channel. without the second it read as an answer to nothing.
fn context_summary(m: &oblak_store::Message) -> String {
    let reply = m
        .thread_ts
        .as_deref()
        .is_some_and(|root| !root.is_empty() && root != m.ts);
    if reply {
        "  \u{21b3} from a thread".to_string()
    } else {
        replies_summary(m.reply_count)
    }
}

/// A value read from the right. A path or a line being typed is identified by its end, so it is cut at
/// the start with a leading ellipsis instead of at the end, which would hide the part being typed.
fn fit_tail(text: &str, width: usize) -> String {
    if crate::text::width(text) <= width {
        return text.to_string();
    }
    let mut taken = 1;
    let mut tail = String::new();
    for ch in text.chars().rev() {
        let w = crate::text::width(&ch.to_string());
        if taken + w > width {
            break;
        }
        // At zero, which is a boundary whatever the char before it was. Inserting after the
        // ellipsis would be inserting inside it.
        tail.insert(0, ch);
        taken += w;
    }
    format!("\u{2026}{}", tail)
}

fn files_summary(list: &[oblak_store::FileRef]) -> String {
    if list.is_empty() {
        return String::new();
    }
    let mut out = String::new();
    for file in list {
        out.push_str("  📎 ");
        out.push_str(&file.name);
        let size = file_size(file.size);
        if !size.is_empty() {
            out.push(' ');
            out.push_str(&size);
        }
    }
    out
}

/// A file's size in the units a person reads, because `20480` on a row says nothing at a
/// glance and the spec's file line carries the size. Zero means the sidecar did not say,
/// and the row then says nothing rather than `0 B`, which would claim an empty file.
fn file_size(bytes: u64) -> String {
    if bytes == 0 {
        return String::new();
    }
    if bytes < 1024 {
        return format!("{} B", bytes);
    }
    let kb = (bytes + 1023) / 1024;
    if kb < 1024 {
        return format!("{} KB", kb);
    }
    format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
}

/// The glyph a reaction is drawn with: the emoji in its tone when the shortcode is one, and the
/// shortcode itself when it is not, so a workspace's own emoji still reads as something rather
/// than vanishing (ui-spec 10.3).
fn reaction_glyph(name: &str) -> String {
    crate::app::emoji_by_name(name)
        .map(str::to_string)
        .unwrap_or_else(|| format!(":{}:", name))
}

/// The reaction line under a message: each reaction as `glyph count`, the reader's own in
/// `accent` and everyone else's in `dim`, then a `+` (ui-spec 10.3, review-log 403). It is a line
/// of its own because one string cannot carry two styles, and the spec puts it under the body.
/// 10.22: a card is a link preview or a bot's own attachment, and the sidecar hands it over already
/// flattened. The row draws its title and where it came from on one line, its text on the next, and
/// nothing else: `image` is a URL to a picture a terminal cannot fetch without a download nobody
/// asked for, so the row does not offer one. Every line is cut to the width it is given, and a card
/// with no title falls back to the host it points at rather than drawing an empty arrow.
pub fn card_lines(cards: &[oblak_store::Card], width: usize) -> Vec<String> {
    let mut out = Vec::new();
    for card in cards.iter().take(3) {
        let host = host_of(&card.link);
        let title = if card.title.is_empty() {
            if host.is_empty() {
                continue;
            }
            host.clone()
        } else {
            card.title.clone()
        };
        let mut head = format!("▸ {}", title);
        // The service Slack names, else the host: the second half of the line, and the first to
        // go, because two cards from one site are told apart by their titles.
        let source = if card.service.is_empty() {
            host
        } else {
            card.service.clone()
        };
        // A card with no title already says its host, so the host is not said twice: the source
        // half of the line only carries something the title did not.
        if !source.is_empty() && source != title && width >= 28 {
            head.push_str(&format!(" · {}", source));
        }
        out.push(crate::text::fit(&head, width));
        if !card.text.is_empty() && width >= 16 {
            let text = card.text.split_whitespace().collect::<Vec<_>>().join(" ");
            if !text.is_empty() {
                out.push(crate::text::fit(&format!("  {}", text), width));
            }
        }
    }
    out
}

/// The host a link points at, for a card whose title is missing: `https://x.com/a?b` reads `x.com`.
/// Anything that is not a link has no host, which is what keeps a bare sentence out of that slot.
fn host_of(link: &str) -> String {
    let rest = match link.split_once("://") {
        Some((_, r)) => r,
        None => return String::new(),
    };
    rest.split(['/', '?', '#'])
        .next()
        .unwrap_or("")
        .trim_start_matches("www.")
        .to_string()
}

fn reaction_line(list: &[oblak_store::Reaction], bg: ratatui::style::Color) -> Vec<Span<'static>> {
    let mut spans: Vec<Span> = Vec::new();
    if list.is_empty() {
        return spans;
    }
    for r in list {
        spans.push(Span::styled(
            format!("  {} {}", reaction_glyph(&r.name), r.count),
            Style::default()
                .fg(if r.mine {
                    palette::accent()
                } else {
                    palette::dim()
                })
                .bg(bg),
        ));
    }
    spans.push(Span::styled(
        " +",
        Style::default().fg(palette::dim()).bg(bg),
    ));
    spans
}

/// 476: the day a message belongs to, for the divider between one day and the next.
fn day_label(ts: &str) -> String {
    let secs: u64 = ts
        .split('.')
        .next()
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);
    let off = local_offset_minutes();
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(secs);
    let day = |t: u64| (t as i64 + off as i64 * 60).div_euclid(86_400);
    match day(now) - day(secs) {
        0 => "Today".to_string(),
        1 => "Yesterday".to_string(),
        _ => date_at(secs, off, day(now)),
    }
}

/// The clock time a Slack ts stands for, in the reader's own timezone. Slack sends unix
/// seconds, so the offset is the only thing standing between the timestamp and a time the
/// person recognises: printing the epoch hour was five and a half hours wrong here.
fn time_of(ts: &str, mode: &str) -> String {
    let secs: u64 = ts
        .split('.')
        .next()
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(secs);
    stamp_for(secs, local_offset_minutes(), mode, now)
}

/// A timestamp written the way the settings ask for. `auto` is Slack's own rule: the clock
/// time for today, the weekday and the clock for the six days before it, the day and month for
/// something older this year, the full date for anything older than that. `now` is passed in rather
/// than read here, so every branch can be tested without waiting for midnight.
fn stamp_for(secs: u64, offset_minutes: i32, mode: &str, now: u64) -> String {
    let day = |t: u64| (t as i64 + offset_minutes as i64 * 60).div_euclid(86_400);
    match mode {
        "clock" => stamp_at(secs, offset_minutes),
        "date" => date_at(secs, offset_minutes, day(now)),
        _ => {
            // six days back and not seven: a week ago has today's own weekday.
            match day(now) - day(secs) {
                0 => stamp_at(secs, offset_minutes),
                1..=6 => {
                    // the epoch was a thursday.
                    const DAYS: [&str; 7] = ["Thu", "Fri", "Sat", "Sun", "Mon", "Tue", "Wed"];
                    let weekday = DAYS[day(secs).rem_euclid(7) as usize];
                    format!("{} {}", weekday, stamp_at(secs, offset_minutes))
                }
                _ => date_at(secs, offset_minutes, day(now)),
            }
        }
    }
}

/// The date a timestamp falls on, as Slack writes it: day and month within the year on
/// screen, the whole date before that.
fn date_at(secs: u64, offset_minutes: i32, today: i64) -> String {
    use chrono::{Datelike, TimeZone};
    let local = secs as i64 + offset_minutes as i64 * 60;
    let when = match chrono::Utc.timestamp_opt(local, 0).single() {
        Some(t) => t,
        None => return "??".to_string(),
    };
    // The year of "today" in the same offset, so a row written in December and read in
    // January still says which year it came from.
    let this_year = chrono::Utc
        .timestamp_opt(today * 86_400, 0)
        .single()
        .map(|t| t.year())
        .unwrap_or(when.year());
    if when.year() == this_year {
        format!("{} {}", when.format("%b"), when.day())
    } else {
        when.format("%Y-%m-%d").to_string()
    }
}

/// The local offset from UTC, in minutes, asked of the system clock once per process. A
/// timezone does not change under a running client often enough to ask twice, and asking
/// per message would be a syscall per row.
fn local_offset_minutes() -> i32 {
    use std::sync::OnceLock;
    static OFFSET: OnceLock<i32> = OnceLock::new();
    *OFFSET.get_or_init(|| {
        use chrono::Offset;
        chrono::Local::now().offset().fix().local_minus_utc() / 60
    })
}

/// Epoch seconds and an offset to a clock time. Split out from `time_of` so the arithmetic
/// can be tested with an offset this machine does not have: a test that only ever runs in
/// the reader's own timezone cannot tell a right answer from a lucky one.
fn stamp_at(secs: u64, offset_minutes: i32) -> String {
    let local = secs as i64 + offset_minutes as i64 * 60;
    let h = local.rem_euclid(86_400) / 3600;
    let m = local.rem_euclid(3600) / 60;
    format!("{:02}:{:02}", h, m)
}

/// The line the composer shows for a draft: the last line of it, tail-fitted so the words being
/// typed stay in view, with a `\u{23ce}` in front when there are earlier lines. A draft with a `\n` in it
/// drawn into a one-row paragraph hides everything after the break, which is why this exists
/// (review-log 400).
///
/// With the caret moved it is the line the caret is on. While the composer has the keys the caret is
/// drawn as `\u{258f}` where the next character will land (review-log 433), the end of the draft
/// included: that is where it nearly always is.
fn composer_line(
    draft: &str,
    caret: Option<usize>,
    sel: Option<(usize, usize)>,
    room: usize,
    typing: bool,
) -> (String, Option<(usize, usize)>) {
    // A selection is drawn on the line it starts on, cut from the right rather than the left: the
    // beginning of the range is the part a person needs to see. The caret gives way to the range
    // while there is one, because a marker inside a highlight is two things saying the same thing
    // (review-log 434).
    if let Some((from, to)) = sel {
        let start = draft[..from].rfind('\n').map(|i| i + 1).unwrap_or(0);
        let end = draft[to..]
            .find('\n')
            .map(|i| to + i)
            .unwrap_or(draft.len());
        let mark = if start > 0 { "\u{23ce} " } else { "" };
        let text = fit(&format!("{}{}", mark, &draft[start..end]), room);
        // The bytes before the range are the same bytes in the drawn line: `fit` only cuts the end.
        let mut s = (mark.len() + (from - start)).min(text.len());
        let mut e = (mark.len() + (to - start)).min(text.len());
        while s > 0 && !text.is_char_boundary(s) {
            s -= 1;
        }
        while e > 0 && !text.is_char_boundary(e) {
            e -= 1;
        }
        let e = e.max(s);
        return (text, if e > s { Some((s, e)) } else { None });
    }
    let at = caret.map(|c| c.min(draft.len())).unwrap_or(draft.len());
    let start = draft[..at].rfind('\n').map(|i| i + 1).unwrap_or(0);
    let end = draft[at..]
        .find('\n')
        .map(|i| at + i)
        .unwrap_or(draft.len());
    // cleaned before it is measured, as `fit` does it: `fit_tail` does not.
    let before = crate::text::visible(&draft[start..at]);
    let after = &draft[at..end];
    let mark = if start > 0 { "\u{23ce} " } else { "" };
    let bar = if typing && room > 0 { "\u{258f}" } else { "" };
    let room = room.saturating_sub(crate::text::width(mark) + crate::text::width(bar));
    // what is typed lands before the caret, so those words keep at least half the row. the words after
    // it were paid for first, and a long line edited near its start showed only an ellipsis there.
    let kept = room
        .saturating_sub(crate::text::width(after))
        .max(room / 2);
    let before = if kept == 0 {
        String::new()
    } else {
        fit_tail(&before, kept)
    };
    let after = fit(after, room.saturating_sub(crate::text::width(&before)));
    (format!("{}{}{}{}", mark, before, bar, after), None)
}

/// how many names an open `@` or `#` completion shows at once.
const COMPLETE_ROWS: usize = 6;

/// the rule over the composer, the same quiet `line` whatever is under it: it was a readable ink in five
/// of the six states, so opening a filter lit a stroke across the pane.
///
/// `done` is how much of a transfer has gone, as a percentage. that share of the rule is `accent`, which
/// is a progress bar that costs no row and no column.
fn composer_rule(width: u16, done: Option<u64>) -> Paragraph<'static> {
    let line = Style::default().fg(palette::line()).bg(palette::ground());
    let width = width as usize;
    let gone = width * done.unwrap_or(0).min(100) as usize / 100;
    Paragraph::new(Line::from(vec![
        Span::styled("─".repeat(gone), line.fg(palette::accent())),
        Span::styled("─".repeat(width - gone), line),
    ]))
}

/// `typing` is whether the keys go to the draft: the caret is drawn only then, because one under an
/// open box or beside a focused list says the words will land where they will not.
fn draw_composer(f: &mut Frame, area: Rect, app: &App, narrow: bool, typing: bool) {
    // The ground under every state of these rows. Only the plain composer painted its own: the
    // filter, search, picker and path lines named an ink and no ground, so `slack light` wrote
    // them in near-black on whatever the terminal's own background was.
    f.render_widget(
        Block::default().style(Style::default().bg(palette::ground())),
        area,
    );
    // 452: the filter line is not the composer. It narrows the messages already loaded and
    // sends nothing, so it says `/`, the query and the two ways out, and never "send".
    if app.filtering || app.filter_on() {
        let [rule, input, help] = Layout::vertical([
            Constraint::Length(1),
            Constraint::Length(1),
            Constraint::Length(1),
        ])
        .areas(area);
        f.render_widget(composer_rule(area.width, None), rule);
        // the mark is lit while the keys go to this line, as the search line's and the composer's are.
        let (caret, mark) = if app.filtering {
            ("\u{258f}", palette::accent())
        } else {
            ("", palette::dim())
        };
        f.render_widget(
            Paragraph::new(Line::from(vec![
                Span::styled(" /", Style::default().fg(mark)),
                Span::styled(
                    format!(
                        "{}{}",
                        fit_tail(&app.filter, (input.width as usize).saturating_sub(4)),
                        caret
                    ),
                    Style::default().fg(palette::text()),
                ),
            ])),
            input,
        );
        let how = if app.filtering {
            "enter keeps it · esc clears it"
        } else {
            "`/` changes it · esc clears it"
        };
        f.render_widget(
            Paragraph::new(Line::from(Span::styled(
                fit(
                    &format!(
                        " filter: {} of {} loaded · {}",
                        app.filter_hits(),
                        app.messages().len(),
                        how
                    ),
                    help.width as usize,
                ),
                Style::default().fg(palette::faint()),
            ))),
            help,
        );
        return;
    }
    // A search answer leaves nothing to type into: saying "send" over a list of results is an
    // instruction that does the wrong thing. The pane above carries the head and the key line now,
    // so this area keeps only its rule: the same line twice reads as a rendering fault (review-log
    // 568).
    if app.search_open {
        let [rule, _] = Layout::vertical([Constraint::Length(1), Constraint::Min(0)]).areas(area);
        f.render_widget(composer_rule(area.width, None), rule);
        return;
    }
    if app.picking || app.reacting {
        // The react pane draws its own key line, so this row keeps its height only for the file
        // picker: the same line twice on one screen reads as a rendering fault, not as help.
        let [rule, input, help] = Layout::vertical([
            Constraint::Length(1),
            Constraint::Length(1),
            Constraint::Length(if app.reacting { 0 } else { 1 }),
        ])
        .areas(area);
        f.render_widget(composer_rule(area.width, None), rule);
        f.render_widget(
            Paragraph::new(Line::from(Span::styled(
                // At 24x14 the composer is 21 columns and this read ` react to this messag`
                // (review-log 627).
                composer_hint(app.reacting, area.width as usize),
                Style::default().fg(palette::text()),
            ))),
            input,
        );
        f.render_widget(
            Paragraph::new(Line::from(Span::styled(
                pick_hint(app.reacting, area.width as usize),
                Style::default().fg(palette::faint()),
            ))),
            help,
        );
        return;
    }
    // The path prompt for ctrl+o, and the upload it started.
    if app.path_prompt || app.upload_name.is_some() || app.save_name.is_some() {
        let [rule, input, help] = Layout::vertical([
            Constraint::Length(1),
            Constraint::Length(1),
            Constraint::Length(1),
        ])
        .areas(area);
        // a save is drawn over an upload, below, so its share is the one on the rule.
        let done = if app.save_name.is_some() {
            app.save_percent.map(u64::from)
        } else if app.upload_name.is_some() {
            Some(u64::from(app.upload_percent))
        } else {
            None
        };
        f.render_widget(composer_rule(area.width, done), rule);
        // The percent is the number a person is waiting on, so a long file name gives way to it
        // rather than pushing it off the line.
        let upload_name = app
            .upload_name
            .as_ref()
            .map(|n| fit(n, (area.width as usize).saturating_sub(9)));
        let save_name = app
            .save_name
            .as_ref()
            .map(|n| fit(n, (area.width as usize).saturating_sub(9)));
        // the mark is a span of its own, in `accent`, so what is asked for and what is typed are told
        // apart, and an arrow says at a glance that something is on its way.
        let (mark, line, help_text) = if let Some(name) = &save_name {
            // A save is the same wait as an upload, in the other direction: `⇣` and the percent the
            // sidecar counts as the bytes land. A file host that did not say how big the file is
            // gets no number rather than `0%` (review-log 378).
            let line = match app.save_percent {
                Some(p) => format!("{}  {}%", name, p),
                None => format!("{}…", name),
            };
            (" ⇣ ", line, " saving")
        } else {
            match (&upload_name, app.path_prompt) {
                (Some(name), _) => (
                    " ⇡ ",
                    format!("{}  {}%", name, app.upload_percent),
                    " uploading",
                ),
                (None, true) => {
                    let mark = if app.topic_prompt {
                        " topic: "
                    } else if app.name_prompt {
                        " name: "
                    } else if app.create_prompt {
                        " new channel: "
                    } else {
                        " path: "
                    };
                    // one more for the caret. a fixed ten was three short under `new channel`, and the
                    // caret went off the end of a long name.
                    let room = (area.width as usize).saturating_sub(crate::text::width(mark) + 1);
                    let line = format!("{}▏", fit_tail(&app.path_input, room));
                    let how = if app.topic_prompt {
                        " ⏎ set · esc cancel"
                    } else if app.name_prompt {
                        " ⏎ rename · esc cancel"
                    } else if app.create_prompt {
                        " ⏎ create · esc cancel"
                    } else {
                        " ⏎ attach · esc cancel"
                    };
                    (mark, line, how)
                }
                _ => ("", String::new(), ""),
            }
        };
        f.render_widget(
            Paragraph::new(Line::from(vec![
                Span::styled(mark, Style::default().fg(palette::accent())),
                Span::styled(line, Style::default().fg(palette::text())),
            ])),
            input,
        );
        f.render_widget(
            Paragraph::new(Line::from(Span::styled(
                help_text,
                Style::default().fg(palette::faint()),
            ))),
            help,
        );
        return;
    }
    if app.searching {
        let [rule, input, help] = Layout::vertical([
            Constraint::Length(1),
            Constraint::Length(1),
            Constraint::Length(1),
        ])
        .areas(area);
        f.render_widget(composer_rule(area.width, None), rule);
        // The kind the search runs under sits on the line, right-aligned: `tab` changes it
        // before anything is sent, and the pane only names the kind after results land, so
        // without this a person has to press enter to find out what they selected.
        let kind = format!("{} ▾ ", app.search_kind);
        let kind_w = crate::text::width(&kind);
        let query = format!(
            "{}▏",
            fit_tail(
                &app.search_query,
                (input.width as usize).saturating_sub(4 + kind_w)
            )
        );
        let gap = (input.width as usize).saturating_sub(3 + crate::text::width(&query) + kind_w);
        f.render_widget(
            Paragraph::new(Line::from(vec![
                Span::styled(" / ", Style::default().fg(palette::accent())),
                Span::styled(query, Style::default().fg(palette::text())),
                Span::styled(" ".repeat(gap), Style::default()),
                Span::styled(kind, Style::default().fg(palette::dim())),
            ])),
            input,
        );
        f.render_widget(
            Paragraph::new(Line::from(Span::styled(
                search_hint(help.width as usize),
                Style::default().fg(palette::faint()),
            ))),
            help,
        );
        return;
    }
    // The help row takes what is left rather than a fixed line: below 40 columns the
    // composer is one line and there is no help row to draw (ui-spec 5.2 rule 5).
    let [rule, input, help] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Min(0),
    ])
    .areas(area);

    f.render_widget(composer_rule(area.width, None), rule);

    // 10.3: an archived channel takes no words, so the row says that instead of inviting them
    // (review-log 741).
    if archived_shut(app) {
        f.render_widget(
            Paragraph::new(Line::from(Span::styled(
                fit(" this channel is archived.", input.width as usize),
                Style::default().fg(palette::faint()),
            ))),
            input,
        );
        if help.height > 0 {
            f.render_widget(
                Paragraph::new(Line::from(Span::styled(
                    format!(" {}", pane_hint(app, (help.width as usize).saturating_sub(1))),
                    Style::default().fg(palette::faint()),
                ))),
                help,
            );
        }
        return;
    }

    let target = app
        .open_channel
        .and_then(|i| app.rows.get(i))
        .map(|r| format!("{}{}", kind_mark(r.kind), r.name))
        .unwrap_or_else(|| "#nowhere".to_string());
    // in the order enter decides: an edit is saved first, then `thread_root` takes the words. the
    // root is asked and not the pane, because the root is what the send reads.
    // a channel he has not joined: enter joins it, so the label must not claim to send (review-log 715).
    let joined = app
        .open_channel
        .and_then(|i| app.rows.get(i))
        .map_or(true, |r| r.member);
    let label = if app.editing.is_some() {
        format!("{} Edit {}  ", glyph::FOCUS, target)
    } else if app.thread_root.is_some() {
        format!("{} Reply…  ", glyph::FOCUS)
    } else {
        format!(
            "{} {} {}  ",
            glyph::FOCUS,
            if joined { "Message" } else { "Join" },
            target
        )
    };
    // 5.2 rule 5: below 40 columns the `\u21b5` is the only thing that says what enter does, so the
    // label gives way to it rather than pushing it off the line - at 20 columns the placeholder
    // filled the row and the marker fell past the edge (review-log 521).
    let label = if narrow {
        fit(&label, (area.width as usize).saturating_sub(1))
    } else {
        label
    };
    let label_w = crate::text::width(&label);
    // Below 40 columns the composer says what enter does with a `↵` at the edge instead of a
    // help row (ui-spec 5.2 rule 5), so the marker has to be paid for out of the line.
    let room = (area.width as usize).saturating_sub(label_w + if narrow { 2 } else { 0 });
    // The draft is one span, except while a selection is live: then the selected bytes are their
    // own span on `raised`, which is what makes the range visible (review-log 434).
    // `accent` only while the keys go to the draft. it always was, so with the list focused the screen had
    // two accent blocks and neither said where a key would land.
    let mut spans: Vec<Span> = vec![Span::styled(
        label,
        Style::default().fg(if typing {
            palette::accent()
        } else {
            palette::dim()
        }),
    )];
    if app.draft.is_empty() {
        spans.push(Span::styled(
            pad(if typing { "\u{258f}" } else { "" }, room),
            Style::default().fg(palette::text()),
        ));
    } else {
        // A draft with lines in it shows the line being typed and says there are more above it: the
        // composer is one row, and a `\n` drawn into a one-row paragraph hides everything after it
        // (review-log 400).
        let (text, sel) = composer_line(&app.draft, app.caret, app.selection(), room, typing);
        let body = Style::default().fg(palette::text());
        match sel {
            Some((from, to)) => {
                spans.push(Span::styled(text[..from].to_string(), body));
                spans.push(Span::styled(
                    text[from..to].to_string(),
                    body.bg(palette::raised()),
                ));
                spans.push(Span::styled(text[to..].to_string(), body));
            }
            None => spans.push(Span::styled(text, body)),
        }
    }
    spans.push(Span::styled(
        if narrow { "↵" } else { "" },
        Style::default().fg(palette::faint()),
    ));
    f.render_widget(
        Paragraph::new(Line::from(spans)).style(Style::default().bg(palette::ground())),
        input,
    );

    // An open completion lists what it is offering above the input line, so the name is
    // chosen from what is there rather than remembered.
    if app.completing.is_some() {
        // A mention offers people, a channel completion offers channels; the two lists
        // come from different places and are drawn the same way.
        let names: Vec<String> = match app.completing {
            Some('@') => app
                .mention_hits()
                .iter()
                .filter_map(|i| app.mention_list().get(*i).map(|(_, drawn)| drawn.clone()))
                .collect(),
            _ => app
                .complete_hits()
                .iter()
                .filter_map(|i| app.rows.get(*i).map(|r| r.name.clone()))
                .collect(),
        };
        let mut rows: Vec<Line> = Vec::new();
        let top = window_top(app.complete_cursor, COMPLETE_ROWS);
        for (n, name) in names.iter().enumerate().skip(top).take(COMPLETE_ROWS) {
            rows.push(list_row(n == app.complete_cursor, format!(" {} ", name)));
        }
        fill_picked(&mut rows, input.width as usize);
        if rows.is_empty() {
            rows.push(Line::from(Span::styled(
                if app.completing == Some('@') {
                    " nobody by that name"
                } else {
                    " no channel by that name"
                },
                Style::default().fg(palette::faint()),
            )));
        }
        rows.push(Line::from(Span::styled(
            " tab takes the name · esc drops it",
            Style::default().fg(palette::faint()),
        )));
        let height = rows.len() as u16;
        // Above the rule that separates the composer, so the list never lands on the
        // input line or the rule itself.
        if rule.y >= height {
            let area = Rect {
                x: input.x,
                y: rule.y - height,
                width: input.width,
                height,
            };
            f.render_widget(
                Paragraph::new(rows).style(Style::default().bg(palette::panel())),
                area,
            );
        }
    }

    // the count is paid for first: over the limit it is why enter refuses (review-log 744).
    let (count, over) = draft_count(&app.draft).unwrap_or_default();
    let room = (area.width as usize).saturating_sub(crate::text::width(&count));
    let hint = app.typing_hint().unwrap_or_else(|| pane_hint(app, room));
    if help.height > 0 {
        let faint = Style::default().fg(palette::faint());
        let ink = if over { faint.fg(palette::danger()) } else { faint };
        f.render_widget(
            Paragraph::new(Line::from(vec![
                Span::styled(count, ink),
                Span::styled(format!(" {}", fit(&hint, room.saturating_sub(1))), faint),
            ]))
            .style(Style::default().bg(palette::ground())),
            help,
        );
    }
}

/// how many characters a draft has before its count is said (10.5).
const COUNT_FROM: usize = 3500;

/// the draft's count against slack's limit, and whether it is over it. nothing for a draft that is not
/// near it. counted as enter counts it, in characters and not in columns (review-log 744).
fn draft_count(draft: &str) -> Option<(String, bool)> {
    // there are never more characters than bytes, so a short draft is not walked on every frame.
    if draft.len() <= COUNT_FROM {
        return None;
    }
    let n = draft.chars().count();
    let limit = crate::keymap::MAX_MESSAGE_CHARS;
    (n > COUNT_FROM).then(|| (format!(" {}/{}", n, limit), n > limit))
}

/// The expired session, in the pane rather than in a toast: nothing else works, and the sentence
/// names the command that fixes it because this client has no login of its own (6, review-log 518).
/// The expired pane's sentence, in the order it may be shortened. At 40 columns `fit` cut it to
/// ` session expired. run oblak-sidecar \u2026`, which kept the state and lost the command - the one
/// thing the pane exists to say (review-log 610).
fn expired_sentence(width: usize) -> String {
    let rows = [
        " session expired. run oblak-sidecar login in a terminal.",
        " session expired. run oblak-sidecar login.",
        " session expired. run `oblak-sidecar login`.",
        " expired · run `oblak-sidecar login`",
        " run `oblak-sidecar login`",
    ];
    for row in rows {
        if crate::text::width(row) <= width {
            return row.to_string();
        }
    }
    fit(rows[2], width)
}

/// The dead pane's sentence, in the order it may be shortened: the state, the key, then the error.
fn dead_sentence(width: usize) -> String {
    let rows = [
        " couldn't reach slack. r to retry.",
        " couldn't reach slack. r retries.",
        " r to retry",
    ];
    for row in rows {
        if crate::text::width(row) <= width {
            return row.to_string();
        }
    }
    fit(rows[2], width)
}

/// The same pane after a sign-out: slack was not unreachable, and `r` does not go back to it.
fn signed_out_sentence(width: usize) -> String {
    let rows = [
        " signed out. r looks for another workspace.",
        " signed out. r: another workspace",
        " signed out. r",
    ];
    for row in rows {
        if crate::text::width(row) <= width {
            return row.to_string();
        }
    }
    fit(rows[2], width)
}

fn draw_dead(f: &mut Frame, area: Rect, app: &App) {
    let [_, mid, _] = Layout::vertical([
        Constraint::Min(0),
        Constraint::Length(3),
        Constraint::Min(0),
    ])
    .areas(area);
    // behind the words only, here and on the expired screen: under the whole row it was a stripe
    // across a look's scene. `draw` has already filled the rest where there is no scene.
    let bg = palette::ground();
    let mut lines = vec![
        Line::from(Span::styled(
            if app.is_signed_out() {
                signed_out_sentence(mid.width as usize)
            } else {
                dead_sentence(mid.width as usize)
            },
            Style::default().fg(palette::danger()).bg(bg),
        )),
        Line::from(Span::styled(
            " ctrl+q quits",
            Style::default().fg(palette::faint()).bg(bg),
        )),
    ];
    // The last thing that went wrong, in dim, because it is what tells a person whether retrying
    // is worth it (10.1).
    let said = app.status_line();
    if !said.is_empty() {
        lines.insert(
            1,
            Line::from(Span::styled(
                format!(
                    " {}",
                    fit(&said, (mid.width as usize).saturating_sub(1))
                ),
                Style::default().fg(palette::dim()).bg(bg),
            )),
        );
    }
    f.render_widget(Paragraph::new(lines), mid);
}

fn draw_expired(f: &mut Frame, area: Rect, _app: &App) {
    let [_, mid, _] = Layout::vertical([
        Constraint::Min(0),
        Constraint::Length(2),
        Constraint::Min(0),
    ])
    .areas(area);
    let bg = palette::ground();
    f.render_widget(
        Paragraph::new(vec![
            Line::from(Span::styled(
                expired_sentence(mid.width as usize),
                Style::default().fg(palette::danger()).bg(bg),
            )),
            // The window still quits, and a pane that says what went wrong without saying that
            // reads as a window that has to be killed (review-log 610).
            Line::from(Span::styled(
                " ctrl+q quits",
                Style::default().fg(palette::faint()).bg(bg),
            )),
        ]),
        mid,
    );
}

/// whether the composer gives way to `this channel is archived.` (10.3). not while it holds words: the
/// keys still go to the draft, and a draft that is not drawn is typed into blind. a reply goes to its
/// thread's channel, which can be another than the open one, so that is the one asked (review-log 741).
fn archived_shut(app: &App) -> bool {
    let row = match app.thread_channel.as_deref() {
        Some(id) if app.thread_root.is_some() => app.rows.iter().find(|r| r.id == id),
        _ => app.open_row(),
    };
    app.draft.is_empty() && app.editing.is_none() && row.is_some_and(|r| r.archived)
}

/// The row above the composer, which says what the keys do: it belongs to whichever pane has
/// them. It used to answer only "composer or not", so a person with the sidebar focused was told
/// what the message list's keys do, and a narrow window cut the line mid-key (review-log 562).
fn pane_hint(app: &App, width: usize) -> String {
    // in the order enter decides, as the label is: an edit is saved, a reply is sent, and a channel he
    // is not in is joined. the row said `send` for all three (review-log 744).
    let enter = if app.editing.is_some() {
        "⏎ save"
    } else if app.thread_root.is_none() && !app.open_member() {
        "⏎ join to post"
    } else {
        "⏎ send"
    };
    // what esc will do in this state: cancel the edit the composer is holding, or leave it. one
    // press does one of the two, never both (review-log 746).
    let esc = if app.editing.is_some() {
        "esc cancels"
    } else {
        "esc leaves"
    };
    let composer = [enter, "⇧⏎ newline", esc, "tab to the list", "ctrl+o attach"];
    let keys: &[&str] = if app.composer_focus && archived_shut(app) {
        &["tab to the list"]
    } else if app.composer_focus {
        &composer
    } else {
        match app.focus {
            crate::app::Focus::Sidebar => &[
                "⏎ open",
                "m read",
                "I info",
                "A unread",
                "D drafts",
                "tab to type",
            ],
            crate::app::Focus::Thread => &["esc back", "tab to type"],
            // an edit keeps enter and esc for itself after the keys have gone to the list.
            crate::app::Focus::Main if app.editing.is_some() => &["⏎ save", "esc cancels"],
            crate::app::Focus::Main => {
                &["⏎ thread", "u unread", "r react", "i person", "tab to type"]
            }
        }
    };
    // One row here, so it takes the first row the key list gives: a whole key beats a cut one.
    key_footer_rows(keys, width)
        .into_iter()
        .next()
        .unwrap_or_default()
}

/// 10.13: `◌ dnd` on the status line while a snooze is on. The settings row that turns it on is
/// two panes away, and the status line is the one thing on screen the whole time (review-log 584).
fn dnd_status(on: bool) -> String {
    if on {
        " \u{00b7} \u{25cc} dnd".to_string()
    } else {
        String::new()
    }
}

fn draw_status(f: &mut Frame, area: Rect, app: &App) {
    let (mark, colour, word) = match app.state {
        SessionState::Live => (glyph::ACTIVE, palette::ok(), "live".to_string()),
        SessionState::Connecting => (glyph::SYNCING, palette::warn(), "connecting".to_string()),
        SessionState::Reconnecting => (glyph::WARN, palette::warn(), "reconnecting".to_string()),
        // 6's offline row, in the words he chose: the network's side, never a Slack outage.
        SessionState::Offline => (glyph::WARN, palette::warn(), "no network".to_string()),
        SessionState::Expired => (
            glyph::WARN,
            palette::danger(),
            "session expired".to_string(),
        ),
        SessionState::Dead => (glyph::FAILED, palette::danger(), "disconnected".to_string()),
    };
    // 6's words: a live session is its mark and its team, and a connecting one says to what. before
    // there is a team the word stands alone, with no separator after it (review-log 744).
    let state = match app.state {
        SessionState::Connecting if app.team.is_empty() => "connecting…".to_string(),
        SessionState::Connecting => format!("connecting to {}…", app.team),
        _ if app.team.is_empty() => word.clone(),
        SessionState::Live => app.team.clone(),
        _ => format!("{} · {}", word, app.team),
    };
    let left = format!(" {} {}{} ", mark, state, dnd_status(app.dnd_on));
    let right = format!(" {} unread ", app.unread_total());
    // The status line says what just happened; without a separator it ran into the
    // team name and read as one word.
    let said = app.status_line();
    let centre = if said.is_empty() {
        String::new()
    } else {
        format!("· {} ", said)
    };
    let left_w = crate::text::width(&left);
    // At a narrow window the count gives way whole: `0 un` is not a count, and the unread
    // total is in the sidebar and in each channel header anyway.
    let right = if (area.width as usize) >= left_w + crate::text::width(&right) + 1 {
        right
    } else {
        String::new()
    };
    let left = if left_w > area.width as usize {
        fit(&left, area.width as usize)
    } else {
        left
    };
    // A toast takes the right end of the status line for its three seconds, on `raised`: 7.4's
    // one line, bottom right, over the status line, never more than one. The unread count gives
    // way to it whole rather than both being cut.
    let toast = app.toast_live().map(|t| format!(" {} ", t));
    let right = if toast.is_some() {
        String::new()
    } else {
        right
    };
    // A status message is the answer to a key, so at a narrow window the left end gives way to it
    // whole rather than the message being cut to `no…`: the team and the do-not-disturb mark go
    // first, then the state word, and with no left end left there is nothing for the separator to
    // separate, so the message takes the line on its own (review-log 646).
    let mut left = left;
    let mut centre = centre;
    if !centre.is_empty()
        && crate::text::width(&left) + crate::text::width(&centre) > area.width as usize
    {
        let short = format!(" {} {} ", mark, word);
        if crate::text::width(&short) + crate::text::width(&centre) <= area.width as usize {
            left = short;
        } else {
            left = String::new();
            centre = format!(" {} ", said);
        }
    }
    let left_w = crate::text::width(&left);
    let right_w = crate::text::width(&right);
    let centre_w = (area.width as usize).saturating_sub(left_w + right_w);
    let line = Line::from(vec![
        Span::styled(left, Style::default().fg(colour)),
        Span::styled(
            pad(&fit(&centre, centre_w), centre_w),
            Style::default().fg(palette::dim()),
        ),
        Span::styled(right, Style::default().fg(palette::dim())),
    ]);
    f.render_widget(
        Paragraph::new(line).style(Style::default().bg(palette::ground())),
        area,
    );
    if let Some(text) = toast {
        let w = crate::text::width(&text).min(area.width as usize) as u16;
        let rect = Rect {
            x: area.x + area.width - w,
            y: area.y,
            width: w,
            height: 1,
        };
        f.render_widget(
            Paragraph::new(fit(&text, w as usize))
                .style(Style::default().bg(palette::raised()).fg(palette::text())),
            rect,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::backend::TestBackend;
    use ratatui::Terminal;

    /// The ground colour behind one cell of a frame drawn off-screen.
    fn ground_of(app: &App, x: u16, y: u16) -> ratatui::style::Color {
        let mut term = Terminal::new(TestBackend::new(80, 20)).expect("backend");
        term.draw(|f| draw(f, app)).expect("draw");
        term.backend().buffer()[(x, y)].bg
    }

    // The three ways of writing a time, from one fixed instant and a fixed "now": auto is
    // the clock for today, with the weekday for six days and the date before that, clock is
    // always the time, date is always the date, and a year on the date carries the year.
    #[test]
    fn a_timestamp_reads_the_way_the_setting_asks() {
        let secs = 1_766_000_000u64; // 19:33 UTC on 2025-12-17
        let today = secs + 3_600;
        assert_eq!(stamp_for(secs, 0, "auto", today), "19:33");
        assert_eq!(stamp_for(secs, 0, "clock", today), "19:33");
        assert_eq!(stamp_for(secs, 0, "date", today), "Dec 17");
        let tomorrow = secs + 86_400;
        assert_eq!(stamp_for(secs, 0, "auto", tomorrow), "Wed 19:33");
        assert_eq!(stamp_for(secs, 0, "auto", secs + 6 * 86_400), "Wed 19:33");
        // a week ago has today's own weekday, so there it is the date.
        assert_eq!(stamp_for(secs, 0, "auto", secs + 7 * 86_400), "Dec 17");
        // the reader's own weekday: it is thursday the 18th in Kolkata.
        assert_eq!(stamp_for(secs, 330, "auto", tomorrow), "Thu 01:03");
        assert_eq!(stamp_for(secs, 0, "clock", tomorrow), "19:33");
        let next_year = secs + 400 * 86_400;
        assert_eq!(stamp_for(secs, 0, "auto", next_year), "2025-12-17");
        // The offset moves the day with it: 19:33 UTC on the 17th is 01:03 on the 18th in
        // Kolkata, so the row written there is dated the 18th.
        assert_eq!(stamp_for(secs, 330, "date", today), "Dec 18");
    }

    // A message time is the reader's time, not UTC's: the same epoch is 18:37 in London and
    // 00:07 in Kolkata, and the day rolls over with it.
    #[test]
    fn a_time_is_the_readers_own_clock() {
        let secs = 1_766_000_000; // a fixed instant, not "now"
        assert_eq!(stamp_at(secs, 0), "19:33", "UTC");
        assert_eq!(
            stamp_at(secs, 330),
            "01:03",
            "Kolkata, and the day has rolled over"
        );
        assert_eq!(
            stamp_at(secs, -300),
            "14:33",
            "New York is five hours behind"
        );
        // A timestamp with Slack's fractional part is read as its whole seconds, and the
        // clock time is the system's local one. Checked against a formatter that shares no
        // arithmetic with `stamp_at`, so a UTC fallback cannot pass by agreeing with itself:
        // on a machine at UTC this assertion is blind, and it says so here.
        let expect = chrono::DateTime::from_timestamp(secs as i64, 0)
            .expect("a real instant")
            .with_timezone(&chrono::Local)
            .format("%H:%M")
            .to_string();
        assert_eq!(time_of("1766000000.000200", "clock"), expect);
    }

    /// Every row of a frame drawn off-screen, as text.
    // A DM with nothing in it says what it is, in Slack's own words (10.10), and a channel with
    // nothing in it keeps the plain line. This is the frame, not the string: what matters is that
    // the words reach the screen.
    #[test]
    fn an_empty_dm_is_the_start_of_a_conversation() {
        let mut app = crate::fixture::app();
        app.open_channel = Some(0);
        app.search_open = false;
        app.rows[0].kind = crate::app::RowKind::Dm;
        app.rows[0].name = "alice".to_string();
        app.set_messages(Vec::new());
        let frame = frame_text(&app);
        assert!(
            frame.contains("this is the start of your conversation with alice"),
            "the DM's first line was not drawn:\n{}",
            frame
        );
        app.rows[0].kind = crate::app::RowKind::Channel;
        let frame = frame_text(&app);
        assert!(
            frame.contains("nothing here yet"),
            "a plain channel kept its line:\n{}",
            frame
        );
    }

    // An unread row that is opened shows the messages since its read cursor under it, and the page
    // that answers belongs to the row rather than to the channel on the right.
    #[test]
    fn an_expanded_unread_row_shows_its_messages() {
        let mut app = crate::fixture::app();
        app.activity = vec![crate::app::ActivityRow {
            kind: crate::app::ActivityKind::Unread,
            channel_id: "C2".to_string(),
            channel_name: String::new(),
            mentions: 3,
            muted: false,
            last_read: String::new(),
            root_ts: String::new(),
            last_ts: String::new(),
        }];
        app.activity_open = true;
        app.activity_expanded = Some("C2".to_string());
        let open_before = app.messages().len();
        let l: oblak_protocol::Line = serde_json::from_str(
        r#"{"kind":"reply","id":1,"ok":true,"data":{"channel_id":"C2","messages":[{"ts":"9.0","user_id":"U1","text":"after the cursor"}],"reached_start":false}}"#,
    )
    .expect("line");
        crate::apply::apply_line(&mut app, &l);
        assert_eq!(app.activity_messages.len(), 1, "the page filled the row");
        assert_eq!(
            app.messages().len(),
            open_before,
            "the channel on the right was left alone"
        );
        let frame = frame_text(&app);
        assert!(
            frame.contains("after the cursor"),
            "the expanded row's messages reached the screen:\n{}",
            frame
        );
    }

    // The filter decides what is drawn: a thread row is a thread row under `all` and `threads`,
    // and it is not on the screen at all under `unreads`.
    #[test]
    fn the_activity_filter_decides_what_is_drawn() {
        let mut app = crate::fixture::app();
        app.activity_open = true;
        app.activity = vec![
            crate::app::ActivityRow {
                kind: crate::app::ActivityKind::Unread,
                channel_id: "C2".to_string(),
                channel_name: String::new(),
                mentions: 2,
                muted: false,
                last_read: String::new(),
                root_ts: String::new(),
                last_ts: String::new(),
            },
            crate::app::ActivityRow {
                kind: crate::app::ActivityKind::Thread,
                channel_id: "C3".to_string(),
                channel_name: "pxl".to_string(),
                mentions: 0,
                muted: false,
                last_read: String::new(),
                root_ts: "100.0".to_string(),
                last_ts: "120.0".to_string(),
            },
        ];
        let frame = frame_text(&app);
        assert!(
            frame.contains("thread in #pxl"),
            "all shows the thread:\n{}",
            frame
        );
        app.activity_filter = crate::app::ActivityFilter::Threads;
        let frame = frame_text(&app);
        assert!(frame.contains("thread in #pxl"), "threads shows the thread");
        app.activity_filter = crate::app::ActivityFilter::Unreads;
        let frame = frame_text(&app);
        assert!(
            !frame.contains("thread in #pxl"),
            "unreads hides the thread:\n{}",
            frame
        );
    }

    // The two small boxes - the react grid and the emoji grid - draw over the conversation rather
    // than replacing it. They blanked the screen before, which left a person picking an emoji with
    // no sight of the message they were reacting to (review-log 387).
    #[test]
    fn the_small_boxes_draw_over_the_conversation() {
        let mut app = crate::fixture::app();
        app.reacting = true;
        let frame = frame_text(&app);
        assert!(frame.contains("react"), "the grid is drawn:\n{}", frame);
        assert!(
            frame.contains("morning all"),
            "the message behind the react grid is still on screen:\n{}",
            frame
        );
        app.reacting = false;
        app.reactions_open = true;
        let frame = frame_text(&app);
        assert!(
            frame.contains("morning all"),
            "the message behind the reactions box is still on screen:\n{}",
            frame
        );
        app.reactions_open = false;
        app.emoji_picking = true;
        let frame = frame_text(&app);
        assert!(frame.contains("emoji"), "the grid is drawn:\n{}", frame);
        assert!(
            frame.contains("morning all"),
            "the message behind the emoji grid is still on screen:\n{}",
            frame
        );
    }

    // The workspace picker keeps its name column inside the box and its way out in the key line at
    // 40 columns, instead of clipping both mid-word (review-log 389).
    #[test]
    fn the_workspace_picker_fits_a_narrow_box() {
        assert!(
            workspaces_keys(80).contains("esc closes"),
            "{}",
            workspaces_keys(80)
        );
        // `a connects all` is the second action, not the picker's job: it needs the full row (45
        // columns) now, and the way out is named at every width below that (review-log 609).
        assert!(
            workspaces_keys(45).contains("a connects all"),
            "{}",
            workspaces_keys(45)
        );
        // 607: the action and the way out share a row while they fit, and the way out is what is
        // left when they do not (5.2).
        assert_eq!(workspaces_keys(28), " enter switches \u{00b7} esc closes");
        // 608: the labels shorten rather than the switch key disappearing.
        let narrow = workspaces_keys(21);
        assert!(narrow.contains("switch"), "{}", narrow);
        assert!(narrow.contains("esc"), "{}", narrow);
        assert!(!narrow.contains("connects"), "{}", narrow);
    }

    // The browse head shortens its note before it drops a fact, and the key line keeps the way out
    // at 40 columns instead of being cut mid-word (review-log 388).
    #[test]
    fn the_browse_head_and_keys_fit_a_narrow_box() {
        assert_eq!(
            browse_head("3", true, 80),
            " channels \u{00b7} 3 \u{00b7} more below"
        );
        assert_eq!(
            browse_head("3", true, 23),
            " channels \u{00b7} 3 \u{00b7} more"
        );
        assert_eq!(browse_head("3", true, 19), " channels \u{00b7} 3");
        assert_eq!(browse_head("3", false, 80), " channels \u{00b7} 3");
        assert!(browse_keys(80).contains("j/k move"), "{}", browse_keys(80));
        let narrow = browse_keys(23);
        assert!(narrow.contains("esc close"), "{}", narrow);
        assert!(!narrow.contains("j/k"), "{}", narrow);
    }

    // The search row pays for the words first. At 40 columns the answer used to be two characters
    // because twelve columns went to the author name and ten to the date (review-log 386).
    #[test]
    fn a_narrow_search_row_spends_its_width_on_the_answer() {
        let (author, channel, stamp) = search_row(28, "Alice Mehta", "#", "general", "2025-12-18");
        assert!(
            crate::text::width(&author) < 12,
            "the author is cut to a share: {:?}",
            author
        );
        assert!(stamp.is_empty(), "the date goes whole: {:?}", stamp);
        let text =
            28usize.saturating_sub(crate::text::width(&author) + crate::text::width(&channel) + 3);
        assert!(
            text >= 8,
            "the answer keeps {} columns: {:?} {:?}",
            text,
            author,
            channel
        );
        // A wide box keeps all three parts as they are.
        let (author, channel, stamp) =
            search_row(120, "Alice Mehta", "#", "general", "2025-12-18");
        assert_eq!(author, " Alice Mehta ");
        assert!(channel.contains("general"), "{:?}", channel);
        assert_eq!(stamp, "2025-12-18");
    }

    // A footer that names keys wraps before it cuts one: `esc canc` is a key nobody can read, and a
    // footer the box clipped takes the keys after it with no sign (review-log 551).
    #[test]
    fn a_key_footer_wraps_before_it_cuts_a_key() {
        let keys = [
            "\u{23ce} react",
            "\u{232b} unreact",
            "1-6 tone",
            "type to filter",
            "arrows move",
            "esc cancel",
        ];
        let one = key_footer_rows(&keys, 80);
        assert_eq!(one.len(), 1, "{:?}", one);
        assert!(one[0].contains("esc cancel"), "{:?}", one);
        let two = key_footer_rows(&keys, 40);
        assert_eq!(two.len(), 2, "{:?}", two);
        assert!(two[0].contains("1-6 tone"), "{:?}", two);
        assert!(two[1].contains("type to filter"), "{:?}", two);
        assert!(two.iter().all(|r| crate::text::width(r) <= 40), "{:?}", two);
        // Too narrow for two rows: the tail goes whole, never half a word.
        let short = key_footer_rows(&keys, 24);
        assert_eq!(short.len(), 2, "{:?}", short);
        assert!(short.iter().any(|r| r.contains("unreact")), "{:?}", short);
        assert!(short.iter().all(|r| !r.contains("canc")), "{:?}", short);
    }

    // The search footer keeps what the line does and the way out of it, and drops the kind switch,
    // which is documentation and lives on the help page (review-log 386).
    #[test]
    fn the_search_hint_keeps_the_action_and_the_way_out() {
        let full = search_hint(80);
        assert!(full.contains("tab messages or files"), "{}", full);
        let narrow = search_hint(28);
        assert!(narrow.contains("search"), "{}", narrow);
        assert!(narrow.contains("esc cancel"), "{}", narrow);
        assert!(!narrow.contains("tab"), "{}", narrow);
    }

    // The hint counts what is out of sight, at both ends, and says nothing when everything fits.
    #[test]
    fn the_settings_hint_counts_what_is_out_of_sight() {
        assert_eq!(
            settings_hint(0, 20, 13, 80),
            " j/k move · h/l change · esc closes"
        );
        // At the width the box actually gets, the change keys survive beside the count: a footer
        // that keeps `8 below` and drops `h/l` hides the only way to change a value (review-log 411).
        let boxed = settings_hint(0, 20, 28, 55);
        assert!(
            boxed.contains("h/l change") && boxed.contains("below"),
            "{:?}",
            boxed
        );
        // 5.2 wins in a narrow box: the way out stays and the count gives way, reversing 385
        // (review-log 598).
        let narrow = settings_hint(0, 10, 14, 20);
        // 608: the change key and the way out both survive, with the label shortened.
        assert!(narrow.contains("h/l change"), "{}", narrow);
        assert!(narrow.contains("esc"), "{}", narrow);
        assert!(!narrow.contains("below"), "{}", narrow);
        let both = settings_hint(3, 10, 20, 80);
        assert!(both.contains("3 above"), "{}", both);
        assert!(both.contains("7 below"), "{}", both);
        let below = settings_hint(0, 10, 14, 80);
        assert!(!below.contains("above"), "{}", below);
        assert!(below.contains("4 below"), "{}", below);
    }

    // A pane that is open and unanswered says `loading`, and a pane that has been answered and is
    // empty says what is empty. The difference is the whole point: "no pins" before the answer is
    // a lie the person cannot tell from the truth.
    #[test]
    fn an_unanswered_list_says_loading() {
        let mut app = crate::fixture::app();
        app.pins_open = true;
        app.pins_loaded = false;
        app.pins.clear();
        let frame = frame_text(&app);
        assert!(
            frame.contains("loading"),
            "the pane says it is waiting:\n{}",
            frame
        );
        let l: oblak_protocol::Line = serde_json::from_str(
            r#"{"kind":"reply","id":1,"ok":true,"data":{"channel_id":"C1","pins":[]}}"#,
        )
        .expect("line");
        crate::apply::apply_line(&mut app, &l);
        let frame = frame_text(&app);
        assert!(
            frame.contains("nothing pinned here"),
            "an answered empty list says so:\n{}",
            frame
        );
    }

    // 6 and 7.1: the pins and the bookmarks do not count before their answer, and an empty answer is
    // said in the box and not on the status line as well (review-log 747).
    #[test]
    fn the_pins_and_bookmarks_count_after_the_answer_and_say_empty_once() {
        let boxes: [(fn(&mut App), &str, &str, &str, &str); 2] = [
            (
                |a| a.pins_open = true,
                r#"{"kind":"reply","id":1,"ok":true,"data":{"channel_id":"C1","pins":[]}}"#,
                "\u{250c} pinned · ? \u{2500}",
                "\u{250c} pinned · 0 \u{2500}",
                "nothing pinned here",
            ),
            (
                |a| a.bookmarks_open = true,
                r#"{"kind":"reply","id":1,"ok":true,"data":{"channel_id":"C1","bookmarks":[]}}"#,
                "\u{250c} bookmarks · ? \u{2500}",
                "\u{250c} bookmarks · 0 \u{2500}",
                "no bookmarks here",
            ),
        ];
        for (open, answer, before, after, empty) in boxes {
            let mut app = crate::fixture::app();
            app.status.clear();
            open(&mut app);
            let frame = frame_text(&app);
            assert!(frame.contains(before), "{frame}");
            let l: oblak_protocol::Line = serde_json::from_str(answer).expect("line");
            crate::apply::apply_line(&mut app, &l);
            let frame = frame_text(&app);
            assert!(frame.contains(after), "{frame}");
            assert_eq!(frame.matches(empty).count(), 1, "{frame}");
            assert_eq!(app.status, "");
        }
    }

    // docs/memory.md rule 7: 96 KiB per frame, which is a measurement rather than a target. Measured
    // on 26 dec at 200x60: 81,251 bytes with messages and 66,388 with none, so the drawing machinery
    // is the floor and the rows add about 15 KiB. It also scales with the screen: 34,220 at 80x20 and
    // 47,662 at 120x40 before the borrowing change.
    #[test]
    fn a_frame_allocation_is_measured_and_does_not_grow() {
        let app = crate::fixture::app();
        let mut term = Terminal::new(TestBackend::new(200, 60)).expect("backend");
        term.draw(|f| draw(f, &app)).expect("draw");
        let (_, bytes) = crate::alloc_probe::measure(|| {
            term.draw(|f| draw(f, &app)).expect("draw");
        });
        // The floor matters as much as the figure: an empty message list already costs 66,388
        // bytes, so the 64 KiB budget is not something the rows can be made to fit into.
        let mut bare = crate::fixture::app();
        bare.set_messages(Vec::new());
        let mut t2 = Terminal::new(TestBackend::new(200, 60)).expect("backend");
        t2.draw(|f| draw(f, &bare)).expect("warm");
        let (_, b2) = crate::alloc_probe::measure(|| {
            t2.draw(|f| draw(f, &bare)).expect("draw");
        });
        println!(
            "frame allocation 200x60: {} bytes with messages, {} without",
            bytes, b2
        );
        // Measured again on 31 dec after the visual pass: 112,311 with messages and 92,587 without, so
        // the floor itself grew. The budget follows the floor, as it always has, and the number is
        // written down here and in docs/memory.md rather than quietly raised (review-log 729).
        assert!(
            bytes < 128 * 1024,
            "a frame allocated {} bytes; it was 81,251 with messages and 66,388 without on 26 dec, \
             112,311 and 92,587 on 31 dec, and the budget is 128 KiB because that is the measured \
             floor plus room",
            bytes
        );

        // A long page on a short pane: 200 messages, 20 rows. The rows that cannot reach the screen
        // are not built any more, so the cost is the floor plus the pane rather than the whole page.
        // Before the row loop worked out the visible window first this cost 492,575 bytes, which is
        // 2,026 bytes a message whether it was drawn or not and about 4 MiB at the 2,000 cap
        // (review-log 736).
        let mut long = crate::fixture::app();
        let base = long.messages()[0].clone();
        let mut many: Vec<_> = Vec::new();
        for k in 0..200 {
            let mut m = base.clone();
            m.text = format!("message {} of a long page", k);
            many.push(m);
        }
        long.set_messages(many);
        let mut t3 = Terminal::new(TestBackend::new(200, 20)).expect("backend");
        t3.draw(|f| draw(f, &long)).expect("warm");
        let (_, b3) = crate::alloc_probe::measure(|| {
            t3.draw(|f| draw(f, &long)).expect("draw");
        });
        println!("frame allocation 200x20 with 200 messages: {} bytes", b3);
        assert!(
            b3 < 128 * 1024,
            "a 200-message page on a 20-row pane allocated {} bytes; it was 492,575 before the \
             row loop worked out the visible window first",
            b3
        );
        // The page is not read at all now: 2,000 messages on the same 20 rows cost what 200 do, so
        // the frame stops growing with the history (review-log 737).
        let mut huge = crate::fixture::app();
        let base = huge.messages()[0].clone();
        let mut lots: Vec<_> = Vec::new();
        for k in 0..2000 {
            let mut m = base.clone();
            m.text = format!("message {} of a long page", k);
            lots.push(m);
        }
        huge.set_messages(lots);
        let mut t4 = Terminal::new(TestBackend::new(200, 20)).expect("backend");
        t4.draw(|f| draw(f, &huge)).expect("warm");
        let (_, b4) = crate::alloc_probe::measure(|| {
            t4.draw(|f| draw(f, &huge)).expect("draw");
        });
        println!("frame allocation 200x20 with 2000 messages: {} bytes", b4);
        // within a kibibyte of the 200-message frame, because the page is not walked any more: the
        // comparison is against a measured frame, not against a number copied from this test.
        assert!(
            b4 < b3 + 1024,
            "a 2,000-message page allocated {} bytes against {} for 200: the frame is growing with \
             the history again",
            b4, b3
        );
    }

    // 476: a date divider appears where the day changes, once, and not above the first message.
    #[test]
    fn a_date_divider_appears_where_the_day_changes() {
        let mut app = crate::fixture::app();
        app.composer_focus = false;
        let base = app.messages()[0].clone();
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let mut older = base.clone();
        older.ts = format!("{}.0", now - 86_400);
        older.text = "yesterday's message".to_string();
        let mut newer = base.clone();
        newer.ts = format!("{}.0", now);
        newer.text = "today's message".to_string();
        let mut third = newer.clone();
        third.ts = format!("{}.0", now + 60);
        third.text = "another one today".to_string();
        app.set_messages(vec![older, newer, third]);
        let f = frame_text(&app);
        assert!(
            !f.contains("── Yesterday"),
            "the first message has nothing above it to be separated from: {}",
            f
        );
        assert!(f.contains("── Today"), "the day change draws one: {}", f);
        assert_eq!(
            f.matches("── Today").count(),
            1,
            "one divider for the day, not one per message: {}",
            f
        );
    }

    // 470: the activity row's mark counts a channel muted here, not only one Slack muted.
    #[test]
    fn the_activity_mark_counts_a_channel_muted_here() {
        let mut app = crate::fixture::app();
        let row = crate::app::ActivityRow {
            channel_id: "C5".to_string(),
            channel_name: "pxl".to_string(),
            ..Default::default()
        };
        assert_eq!(
            activity_mark(&app, &row),
            "",
            "no mark while the channel is not muted"
        );
        app.toggle_mute("C5");
        assert_eq!(
            activity_mark(&app, &row),
            " muted",
            "the mark appears once it is muted here"
        );
        // A mention still wins the slot: the count is what the row is for.
        let with_mention = crate::app::ActivityRow {
            mentions: 2,
            ..row.clone()
        };
        assert!(
            activity_mark(&app, &with_mention).contains('2'),
            "a mention count keeps its place"
        );
        // And Slack's own mute still marks it, with the local list empty.
        app.muted_local.clear();
        let slack_muted = crate::app::ActivityRow {
            muted: true,
            ..row.clone()
        };
        assert_eq!(activity_mark(&app, &slack_muted), " muted");
    }

    // 467: the header says how much of the channel is below the cursor, and stops saying it at
    // the bottom.
    #[test]
    fn the_header_says_how_much_is_below_the_cursor() {
        let mut app = crate::fixture::app();
        app.composer_focus = false;
        assert!(app.messages().len() >= 2, "the fixture has two messages");
        app.msg_cursor = 0;
        let count = format!("{} below", app.messages().len() - 1);
        let f = frame_text(&app);
        assert!(f.contains(&count), "the header counts what is below: {}", f);
        app.msg_cursor = app.messages().len() - 1;
        let f = frame_text(&app);
        assert!(
            !f.contains("below"),
            "and says nothing at the bottom: {}",
            f
        );
    }

    // 453: a muted channel carries the mark in the sidebar, on its own row.
    #[test]
    fn a_muted_channel_carries_the_mark() {
        let mut app = crate::fixture::app();
        let open = app.open_channel.expect("a channel is open");
        let id = app.rows[open].id.clone();
        let name = app.rows[open].name.clone();
        app.rows[open].mention = 0;
        app.rows[open].unread = 1;
        // Counted across the frame rather than looked for on the line with the name: the
        // header draws the same name, and a test that finds the header passes with the bug in.
        let before = frame_text(&app).matches(glyph::MUTED).count();
        app.toggle_mute(&id);
        assert!(app.is_muted(&id), "the channel is muted");
        let f = frame_text(&app);
        assert_eq!(
            f.matches(glyph::MUTED).count(),
            before + 1,
            "the row for {} carries one more mark than before: {}",
            name,
            f
        );
    }

    // 452: `/` narrows the message list to what matches, the header says how much of the
    // channel is on the screen, and a filter that matches nothing says that rather than
    // claiming the channel is empty.
    #[test]
    fn a_filter_narrows_the_message_list() {
        let mut app = crate::fixture::app();
        app.composer_focus = false;
        assert!(app.messages().len() >= 2, "the fixture has two messages");
        app.messages_mut()[0].text = "the deploy went out".to_string();
        app.messages_mut()[1].text = "lunch at one".to_string();
        app.msg_cursor = 0;
        app.filter = "deploy".to_string();
        let f = frame_text(&app);
        assert!(f.contains("deploy went out"), "the match stays: {}", f);
        assert!(!f.contains("lunch at one"), "the rest is gone: {}", f);
        let count = format!("1 of {} loaded", app.messages().len());
        assert!(f.contains(&count), "and the count says so: {}", f);
        // A filter that matches nothing says so, rather than falling back to the empty-channel
        // note: a channel with two hundred messages is not empty because none of them match.
        app.filter = "nothing-like-this".to_string();
        let f = frame_text(&app);
        assert!(
            f.contains("nothing in the loaded messages matches"),
            "it says nothing matched: {}",
            f
        );
        assert!(
            !f.contains("no messages"),
            "and not that the channel is empty: {}",
            f
        );
    }

    // 7.1: the drafts pane is a box now, not a full-pane view (review-log 523).
    #[test]
    fn the_drafts_pane_draws_in_the_overlay_box() {
        let mut app = crate::fixture::app();
        app.drafts_open = true;
        let frame = frame_text_at(&app, 80, 20);
        assert!(frame.contains('\u{250c}'), "a box, not a pane: {frame}");
        assert!(
            frame.contains("drafts"),
            "and it still says what it is: {frame}"
        );
    }

    // 5.2 rule 5: at the smallest window the composer still says what enter does, because that
    // marker is the only thing that says it (review-log 521).
    #[test]
    fn the_narrowest_window_keeps_the_enter_marker() {
        let mut app = crate::fixture::app();
        app.composer_focus = false;
        let frame = frame_text_at(&app, 20, 6);
        assert!(
            frame.contains('\u{21b5}'),
            "the marker is on the line: {frame}"
        );
    }

    // 5.2 rule 1: below 120 columns the thread opens over the main pane rather than beside it, and
    // the pane is opaque over the list (review-log 520).
    #[test]
    fn the_thread_opens_over_the_list_below_120_columns() {
        let mut app = crate::fixture::app();
        app.thread_open = true;
        app.thread_root = Some("1.1".to_string());
        app.thread_messages = app.messages().iter().take(2).cloned().collect();
        // `on it` is a row of the list that the thread does not hold, so it is what tells a covered
        // list from a list beside the pane.
        let narrow = frame_text_at(&app, 100, 30);
        assert!(narrow.contains("thread ·"), "{narrow}");
        assert!(
            !narrow.contains("on it"),
            "the list is behind the pane, not beside it: {narrow}"
        );
        let wide = frame_text_at(&app, 140, 30);
        assert!(wide.contains("thread ·"), "{wide}");
        assert!(wide.contains("on it"), "the list is beside it: {wide}");
    }

    // 6's offline row: the status line says it in his words, and Slack's side keeps its own
    // (review-log 519).
    #[test]
    fn an_offline_session_says_no_network_on_the_status_line() {
        let mut app = crate::fixture::app();
        app.state = oblak_protocol::SessionState::Offline;
        let frame = frame_text(&app);
        assert!(frame.contains("no network"), "{frame}");
        app.state = oblak_protocol::SessionState::Reconnecting;
        let frame = frame_text(&app);
        assert!(frame.contains("reconnecting"), "{frame}");
        assert!(!frame.contains("no network"), "{frame}");
    }

    // 6's state table: an expired session takes the pane and names the command that fixes it,
    // because there is no key that could (review-log 518).
    #[test]
    fn the_expired_session_takes_the_pane() {
        let mut app = crate::fixture::app();
        app.state = oblak_protocol::SessionState::Expired;
        let frame = frame_text(&app);
        assert!(
            frame.contains("run oblak-sidecar login in a terminal"),
            "the sentence names the command: {frame}"
        );
        assert!(
            !frame.contains("thread · u unread"),
            "and the message list is not behind it: {frame}"
        );
        // A live session draws the list and never the sentence.
        app.state = oblak_protocol::SessionState::Live;
        let frame = frame_text(&app);
        assert!(!frame.contains("session expired"), "{frame}");
    }

    // The thread header says how many replies the thread has, not how many happen to be loaded,
    // when the root knows the count (review-log 517).
    #[test]
    fn the_thread_header_counts_the_whole_thread_when_it_can() {
        let mut app = crate::fixture::app();
        app.thread_open = true;
        app.thread_root = Some("1.1".to_string());
        let mut rows: Vec<_> = app.messages().iter().take(2).cloned().collect();
        rows[0].reply_count = 40;
        app.thread_messages = rows;
        let frame = frame_text(&app);
        assert!(frame.contains("40 replies"), "{frame}");
        // A root that does not know the count keeps the loaded one rather than inventing forty.
        app.thread_messages[0].reply_count = 0;
        let frame = frame_text(&app);
        assert!(frame.contains("1 reply"), "{frame}");
        assert!(!frame.contains("40 replies"), "{frame}");
    }

    // 6's state table: the message area says when this user is not in the channel, and says
    // nothing about it when they are (review-log 509).
    #[test]
    fn the_message_area_says_when_you_are_not_in_the_channel() {
        let mut app = crate::fixture::app();
        app.open_channel = Some(0);
        app.rows[0].member = true;
        assert!(
            !frame_text(&app).contains("not in this channel"),
            "a channel you are in says nothing about joining it"
        );
        app.rows[0].member = false;
        let frame = frame_text(&app);
        assert!(frame.contains("not in this channel"), "{frame}");
        assert!(frame.contains("press"), "and it names the key: {frame}");
    }

    // 6's state table: an answer with no hits names the query that found nothing, rather than
    // leaving a person to wonder whether the search ran (review-log 508).
    #[test]
    fn a_search_that_finds_nothing_names_the_query() {
        let mut app = crate::fixture::app();
        app.search_open = true;
        app.search_query = "deploy".to_string();
        app.search_hits.clear();
        let frame = frame_text(&app);
        assert!(
            frame.contains("no results for \"deploy\""),
            "the query is on the screen: {frame}"
        );
        // With nothing typed there is no query to name, and the line says so plainly.
        app.search_query.clear();
        let frame = frame_text(&app);
        assert!(frame.contains("no results."), "{frame}");
        assert!(!frame.contains("for \"\""), "no empty quotes: {frame}");
    }

    // 6's state table: once the channel's beginning has been reached the list says so at its top,
    // and it says nothing before then (review-log 506).
    #[test]
    fn the_top_of_the_list_says_when_the_channel_began() {
        let mut app = crate::fixture::app();
        assert!(
            !frame_text(&app).contains("start of channel"),
            "nothing is claimed before the start has been reached"
        );
        app.reached_start = true;
        let frame = frame_text(&app);
        assert!(
            frame.contains("start of channel"),
            "the top row says where the list ends: {frame}"
        );
        // An empty channel has its own note and does not also claim to be at a start it never left.
        app.rows.clear();
        assert!(
            !frame_text(&app).contains("start of channel"),
            "an empty channel says its own thing"
        );
    }

    // 6's state table: while an older page is on its way the top of the list says so, and it stops
    // saying so once the page lands (review-log 507).
    #[test]
    fn the_top_of_the_list_says_while_an_older_page_is_coming() {
        let mut app = crate::fixture::app();
        assert!(
            !frame_text(&app).contains("loading older"),
            "nothing is loading before anything asked"
        );
        app.history_asked = true;
        assert!(
            frame_text(&app).contains("loading older"),
            "the ask is on the screen, not only in the app"
        );
        app.history_asked = false;
        assert!(
            !frame_text(&app).contains("loading older"),
            "and it goes when the page lands"
        );
        // The beginning of the channel is the stronger statement: it does not also claim to be
        // loading something that is not there.
        app.reached_start = true;
        app.history_asked = true;
        let frame = frame_text(&app);
        assert!(frame.contains("start of channel"), "{frame}");
        assert!(!frame.contains("loading older"), "{frame}");
    }

    // a channel he has not joined: enter joins it, so the composer must not say it sends
    // (review-log 715).
    #[test]
    fn the_composer_says_join_in_a_channel_he_has_not_joined() {
        let mut app = crate::fixture::app();
        if let Some(row) = app.rows.get_mut(0) {
            row.member = false;
        }
        app.open_channel = Some(0);
        let frame = frame_text(&app);
        assert!(frame.contains("Join #"), "{}", frame);
        assert!(!frame.contains("Message #"), "{}", frame);
    }

    // 10.5: the count is there only past 3500 characters, and in `danger` past slack's 4000. characters
    // and not bytes, because that is what enter refuses (review-log 744).
    #[test]
    fn the_composer_counts_a_long_draft() {
        let _turn = crate::palette::test_lock::take();
        let mut app = crate::fixture::app();
        app.composer_focus = true;
        for draft in ["x".repeat(3500), "é".repeat(3500)] {
            app.draft_set(draft);
            let frame = frame_text(&app);
            assert!(!frame.contains("/4000"), "{frame}");
        }
        for (n, words, ink) in [
            (3501, "3501/4000", palette::faint()),
            (4000, "4000/4000", palette::faint()),
            (4001, "4001/4000", palette::danger()),
        ] {
            app.draft_set("é".repeat(n));
            let buf = frame_buffer_at(&app, 80, 20);
            let (x, y) = cell_of(&buf, words);
            assert_eq!(y, 18, "{words}");
            assert_eq!(buf[(x, y)].fg, ink, "{words}");
            let frame = frame_text(&app);
            let row = frame.lines().nth(18).unwrap_or_default();
            assert!(row.contains("⏎ send"), "the keys are beside it: {row:?}");
        }
    }

    // 10.5: the key row says what enter does to an edit and in a channel he has not joined, and not
    // `send` for everything (review-log 744).
    #[test]
    fn the_key_row_says_what_enter_does() {
        let mut app = crate::fixture::app();
        app.composer_focus = true;
        assert!(pane_hint(&app, 80).starts_with(" ⏎ send · ⇧⏎ newline"));
        // 746: with nothing being edited the row says esc leaves, because that is what it does.
        assert!(pane_hint(&app, 80).contains("esc leaves"));
        app.rows[1].member = false;
        assert!(pane_hint(&app, 80).starts_with(" ⏎ join to post · ⇧⏎ newline"));
        // a reply goes to its thread, so there enter sends.
        app.thread_root = Some("100.0".to_string());
        assert!(pane_hint(&app, 80).starts_with(" ⏎ send · ⇧⏎ newline"));
        // an edit comes before both, and esc cancels it rather than leaving.
        app.editing = Some("100.0".to_string());
        assert!(pane_hint(&app, 80).starts_with(" ⏎ save · ⇧⏎ newline"));
        assert!(pane_hint(&app, 80).contains("esc cancels"));
        app.composer_focus = false;
        assert_eq!(pane_hint(&app, 80), " ⏎ save · esc cancels");
    }

    // 6: a live session is its mark and its team, a connecting one says to what, and with no team there
    // is no separator with nothing after it (review-log 744).
    #[test]
    fn the_status_line_names_the_team_as_the_table_does() {
        let mut app = crate::fixture::app();
        app.status = "asked again".into();
        let last = |app: &App| {
            let frame = frame_text(app);
            frame.lines().last().unwrap_or_default().to_string()
        };
        let line = last(&app);
        assert!(line.starts_with(" ● hackclub · asked again"), "{line:?}");
        app.state = SessionState::Connecting;
        let line = last(&app);
        assert!(
            line.starts_with(" ⟳ connecting to hackclub… · asked again"),
            "{line:?}"
        );
        app.state = SessionState::Reconnecting;
        let line = last(&app);
        assert!(
            line.starts_with(" ⚠ reconnecting · hackclub · asked again"),
            "{line:?}"
        );
        // the first run has no team yet.
        app.team.clear();
        app.state = SessionState::Connecting;
        let line = last(&app);
        assert!(line.starts_with(" ⟳ connecting… · asked again"), "{line:?}");
    }

    // 10.3: an archived channel says so in the header, and in place of the composer while there are no
    // words in it. words that are there stay in sight (review-log 741).
    #[test]
    fn an_archived_channel_says_so_in_the_header_and_the_composer() {
        let mut app = crate::fixture::app();
        app.composer_focus = true;
        let open = frame_text(&app);
        assert!(!open.contains("archived"), "{open}");
        app.rows[1].archived = true;
        let frame = frame_text(&app);
        let lines: Vec<&str> = frame.lines().collect();
        assert!(lines[0].contains("#general"), "{frame}");
        assert!(lines[0].contains("archived"), "{frame}");
        assert!(lines[17].contains("this channel is archived."), "{frame}");
        assert!(!frame.contains("Message #"), "{frame}");
        assert!(!frame.contains("\u{23ce} send"), "{frame}");
        assert!(lines[18].contains("tab to the list"), "{frame}");
        // a reply goes to its thread's channel, and `C1` is not archived.
        app.thread_root = Some("1766000000.000100".to_string());
        app.thread_channel = Some("C1".to_string());
        let frame = frame_text(&app);
        assert!(frame.contains("Reply\u{2026}"), "{frame}");
        assert!(!frame.contains("this channel is archived."), "{frame}");
        app.thread_root = None;
        app.thread_channel = None;
        app.draft_set("half a thought");
        let frame = frame_text(&app);
        assert!(frame.contains("half a thought"), "{frame}");
        assert!(!frame.contains("this channel is archived."), "{frame}");
    }

    // 10.2 and 10.3 draw the pins as a flag and a number, not as a word (review-log 741).
    #[test]
    fn the_header_draws_pins_as_a_flag_and_a_number() {
        let mut app = crate::fixture::app();
        app.head_members = 48;
        app.head_pins = 2;
        let frame = frame_text(&app);
        let head = frame.lines().next().unwrap_or_default();
        assert!(head.ends_with(" 48 members \u{b7} \u{2691} 2 "), "{head:?}");
        assert!(!head.contains("pins"), "{head:?}");
    }

    // 6: the note of an empty channel is in the middle of the message area. at 80x20 that area is rows
    // 1 to 15, so the middle one is 8 (review-log 741).
    #[test]
    fn the_empty_note_is_in_the_middle_of_the_message_area() {
        let mut app = crate::fixture::app();
        app.set_messages(Vec::new());
        let frame = frame_text(&app);
        let at = frame.lines().position(|l| l.contains("nothing here yet"));
        assert_eq!(at, Some(8), "{frame}");
    }

    fn frame_text(app: &App) -> String {
        frame_text_at(app, 80, 20)
    }

    /// The same frame at a chosen size, for the narrow-width rules in 5.2.
    fn frame_text_at(app: &App, width: u16, height: u16) -> String {
        let mut term = Terminal::new(TestBackend::new(width, height)).expect("backend");
        term.draw(|f| draw(f, app)).expect("draw");
        let buf = term.backend().buffer().clone();
        let mut out = String::new();
        for y in 0..height {
            for x in 0..width {
                out.push_str(buf[(x, y)].symbol());
            }
            out.push('\n');
        }
        out
    }

    /// The frame's cells, for the tests that ask about a style rather than about a word.
    fn frame_buffer_at(app: &App, width: u16, height: u16) -> ratatui::buffer::Buffer {
        let mut term = Terminal::new(TestBackend::new(width, height)).expect("backend");
        term.draw(|f| draw(f, app)).expect("draw");
        term.backend().buffer().clone()
    }

    // The thread header is one line and it is cut with an ellipsis. The pane clips anything wider,
    // and a header that stops on a separator reads as if the rest of it is missing.
    #[test]
    fn the_thread_header_is_cut_with_an_ellipsis() {
        let mut app = crate::fixture::app();
        app.thread_open = true;
        app.thread_root = Some("100.0".to_string());
        app.thread_messages.clear();
        // A window narrow enough that even the header's shortest form cannot fit: 10.4's floor of
        // 40 columns stops the split from making a pane that small, so the only way left is a window
        // with no room for it, which is what this is (review-log 545).
        let mut term = Terminal::new(TestBackend::new(24, 16)).expect("backend");
        term.draw(|f| draw(f, &app)).expect("draw");
        let buf = term.backend().buffer().clone();
        let mut out = String::new();
        for y in 0..16 {
            for x in 0..24 {
                out.push_str(buf[(x, y)].symbol());
            }
            out.push('\n');
        }
        let header = out
            .lines()
            .find(|l| l.contains("thread "))
            .unwrap_or_default()
            .trim()
            .to_string();
        assert!(
            header.ends_with('\u{2026}'),
            "the header is cut with an ellipsis: {:?}",
            header
        );
    }

    // The drafts header does not count before its answer lands, for the same reason the
    // browser's does not (230): `drafts · 0` over `loading` is a number it does not have.
    #[test]
    fn the_drafts_header_does_not_count_before_the_answer() {
        let mut app = crate::fixture::app();
        app.drafts_pane_wanted = true;
        app.drafts_open = false;
        app.cloud_drafts.clear();
        let frame = frame_text(&app);
        // The line with the count, not any line saying `drafts`: the box's own title says it too
        // (review-log 523).
        let head = frame
            .lines()
            .find(|l| l.contains("drafts \u{b7}"))
            .unwrap_or_default()
            .to_string();
        assert!(
            head.contains('?'),
            "the header says the count is not known yet: {:?}",
            head
        );
        assert!(!head.contains('0'), "and does not say zero: {:?}", head);
    }

    // The drafts pane draws on the press and says `loading` until the reply lands: `no drafts` before
    // the answer is a claim the pane has nothing to back it with.
    #[test]
    fn an_unanswered_drafts_pane_says_loading() {
        let mut app = crate::fixture::app();
        app.drafts_open = false;
        app.drafts_pane_wanted = true;
        app.cloud_drafts.clear();
        let frame = frame_text(&app);
        assert!(
            frame.contains("loading"),
            "the pane says it is waiting:\n{}",
            frame
        );
        assert!(
            !frame.contains("no drafts"),
            "and does not call it empty:\n{}",
            frame
        );
        app.drafts_pane_wanted = false;
        app.drafts_open = true;
        let frame = frame_text(&app);
        assert!(
            frame.contains("no drafts"),
            "an answered empty pane says so:\n{}",
            frame
        );
        assert!(
            !frame.contains("loading"),
            "and stops saying it is waiting:\n{}",
            frame
        );
    }

    // The activity view says `loading` until its answer lands, so `nothing unread` is only ever
    // said about an answer that actually came back empty.
    #[test]
    fn an_unanswered_activity_view_says_loading() {
        let mut app = crate::fixture::app();
        app.activity_open = true;
        app.activity_loaded = false;
        app.activity.clear();
        let frame = frame_text(&app);
        assert!(
            frame.contains("loading"),
            "the view says it is waiting:\n{}",
            frame
        );
        assert!(
            !frame.contains("nothing unread"),
            "and does not call it empty:\n{}",
            frame
        );
        app.activity_loaded = true;
        let frame = frame_text(&app);
        assert!(
            frame.contains("nothing unread"),
            "an answered empty view says so:\n{}",
            frame
        );
    }

    // The browser's header does not count before its answer lands: `channels · 0` over a
    // `loading` body is a number the pane does not have.
    #[test]
    fn the_browser_header_does_not_count_before_the_answer() {
        let mut app = crate::fixture::app();
        app.browse_open = true;
        app.browse_asked = false;
        app.browse.clear();
        let frame = frame_text(&app);
        let head = frame
            .lines()
            .find(|l| l.contains("channels"))
            .unwrap_or_default()
            .to_string();
        assert!(
            head.contains('?'),
            "the header says the count is not known yet: {:?}",
            head
        );
        assert!(!head.contains('0'), "and does not say zero: {:?}", head);
        assert!(
            frame.contains("loading"),
            "the body still says it is waiting:\n{}",
            frame
        );
    }

    // The activity header does not count before its answer lands, for the reason 230-232 give.
    #[test]
    fn the_activity_header_does_not_count_before_the_answer() {
        let mut app = crate::fixture::app();
        app.activity_open = true;
        app.activity_asked = false;
        app.activity.clear();
        let frame = frame_text(&app);
        let head = frame
            .lines()
            .find(|l| l.contains("unread"))
            .unwrap_or_default()
            .to_string();
        // Three counts since 481, and all three are unknown until the answer lands.
        assert!(
            head.contains("unreads ?"),
            "the count is not known yet: {:?}",
            head
        );
        assert!(
            !head.contains("0 unreads"),
            "and it does not say zero: {:?}",
            head
        );
    }

    // The channel browser says `loading` until its answer lands: an empty browser before the reply
    // reads as a workspace with no channels, which is a lie.
    #[test]
    fn an_unanswered_channel_browser_says_loading() {
        let mut app = crate::fixture::app();
        app.browse_open = true;
        app.browse_asked = false;
        app.browse.clear();
        let frame = frame_text(&app);
        assert!(
            frame.contains("loading"),
            "the browser says it is waiting:\n{}",
            frame
        );
        assert!(
            !frame.contains("nothing came back"),
            "and does not call it empty:\n{}",
            frame
        );
        app.browse_asked = true;
        let frame = frame_text(&app);
        assert!(
            frame.contains("nothing came back"),
            "an answered empty browser says so:\n{}",
            frame
        );
        assert!(
            !frame.contains("loading"),
            "and stops saying it is waiting:\n{}",
            frame
        );
    }

    // `R` opens the reaction detail on the press and says `loading` until the answer lands: an
    // empty pane before the reply reads as a message with no reactions, which is a claim.
    #[test]
    fn an_unanswered_reaction_detail_says_loading() {
        let mut app = crate::fixture::app();
        app.reactions_open = true;
        app.reactions_asked = false;
        app.reactions_detail.clear();
        let frame = frame_text(&app);
        assert!(
            frame.contains("loading"),
            "the pane says it is waiting:\n{}",
            frame
        );
        assert!(
            !frame.contains("no reactions"),
            "and does not call it empty:\n{}",
            frame
        );
        app.reactions_asked = true;
        let frame = frame_text(&app);
        assert!(
            frame.contains("no reactions on this message"),
            "an answered empty pane says so:\n{}",
            frame
        );
    }

    // The switcher keeps its footer in a window too small for its rows: at 30x10 the box has room
    // for one row and the keys, and the keys are not the row that goes (review-log 557).
    #[test]
    fn the_switcher_keeps_its_footer_in_a_small_window() {
        let mut app = crate::fixture::app();
        app.switching = true;
        let mut term = Terminal::new(TestBackend::new(30, 10)).expect("backend");
        term.draw(|f| draw(f, &app)).expect("draw");
        let buf = term.backend().buffer().clone();
        let mut frame = String::new();
        for y in 0..10u16 {
            for x in 0..30u16 {
                frame.push_str(buf[(x, y)].symbol());
            }
            frame.push('\n');
        }
        assert!(
            frame.contains("esc cancel"),
            "the way out survives:\n{}",
            frame
        );
    }

    // A long name in the jump pane is cut with an ellipsis rather than clipped, and a long query
    // on its header shows its end.
    #[test]
    fn a_long_name_in_the_jump_pane_is_cut() {
        let mut app = crate::fixture::app();
        app.switching = true;
        if let Some(row) = app.rows.first_mut() {
            row.name = format!(
                "a-channel-with-a-name-long-enough-to-run-past-the-edge-{}",
                "x".repeat(90)
            );
        }
        // An empty query matches every row, which is the frame where the name is drawn.
        let frame = frame_text(&app);
        let row = frame
            .lines()
            .find(|l| l.contains("a-channel-with"))
            .unwrap_or_default()
            .to_string();
        // The pane is an overlay box since review-log 336, so the line ends with the box's right
        // border rather than with the text. Strip the border before asking what the text does.
        let visible = row.trim_end_matches(|c: char| c.is_whitespace() || c == '\u{2502}');
        assert!(
            visible.ends_with('\u{2026}'),
            "the name is cut with an ellipsis: {:?}",
            row
        );
        app.switch_query = format!("{}END", "z".repeat(140));
        let frame = frame_text(&app);
        let head = frame
            .lines()
            .find(|l| l.contains("jump to:"))
            .unwrap_or_default()
            .to_string();
        assert!(
            head.contains("END"),
            "the query's end is on the header: {:?}",
            head
        );
        assert!(
            head.contains('\u{2026}'),
            "and its start is cut: {:?}",
            head
        );
    }

    // The jump pane's header is its input, so it carries the cursor: without one a person cannot
    // tell where the typing goes.
    #[test]
    fn the_jump_pane_shows_where_the_typing_goes() {
        let mut app = crate::fixture::app();
        app.switching = true;
        app.switch_query.clear();
        let frame = frame_text(&app);
        assert!(
            frame.contains("jump to: \u{258f}"),
            "the pane shows a cursor:\n{}",
            frame
        );
    }

    // A pin row names its author: an id is not a name, and the member list has drawn names for the
    // same reason (review-log 405).
    #[test]
    fn a_pin_row_names_its_author() {
        let mut app = crate::fixture::app();
        app.names = vec![("U7".to_string(), "Dana Reed".to_string())];
        app.pins = vec![crate::app::Pin {
            ts: "1.0".to_string(),
            text: "the queue is green".to_string(),
            user_id: "U7".to_string(),
        }];
        app.pins_open = true;
        app.pins_loaded = true;
        let frame = frame_text(&app);
        assert!(
            frame.contains("Dana Reed: the queue is green"),
            "the pin names its author:\n{}",
            frame
        );
        assert!(!frame.contains("U7:"), "and not the id:\n{}", frame);
    }

    // 10.19: typing narrows the picker's list, and the line being typed is over the rows so the
    // entries vanishing are explained (review-log 415). it is there before a letter, it leaves the
    // border to the path, and the last row is still in the box under it (review-log 719).
    #[test]
    fn typing_narrows_the_file_picker() {
        let mut app = crate::fixture::app();
        app.picking = true;
        app.pick_dir = "C:/tmp".to_string();
        app.pick_entries = vec![
            "docs/".to_string(),
            "a.txt".to_string(),
            "b.log".to_string(),
        ];
        let frame = frame_text(&app);
        assert!(frame.contains("\u{2502}  / \u{258f}"), "{frame}");
        app.pick_query = "lo".to_string();
        let frame = frame_text(&app);
        assert!(frame.contains("\u{2502}  / lo\u{258f}"), "{frame}");
        assert!(frame.contains(" pick a file · C:/tmp "), "{frame}");
        assert!(frame.contains("b.log"), "the match is drawn:\n{}", frame);
        assert!(!frame.contains("a.txt"), "and the rest is not:\n{}", frame);

        app.pick_query.clear();
        app.pick_entries = (0..40).map(|n| format!("row-{n:02}")).collect();
        app.pick_cursor = 39;
        let frame = frame_text_at(&app, 80, 20);
        assert!(frame.contains("\u{258c} row-39"), "{frame}");
        assert!(frame.contains("\u{2502}  / \u{258f}"), "{frame}");
    }

    // The quick switcher marks unread rows with the sidebar's own glyph, which 10.18 asks for
    // (review-log 414).
    #[test]
    fn the_switcher_marks_unread_rows() {
        let mut app = crate::fixture::app();
        app.switching = true;
        app.switch_query = "general".to_string();
        let frame = frame_text(&app);
        // The switcher's own rows, not the whole frame: the sidebar and the channel header draw the
        // same glyph for the same channel, so a frame-wide search passes with the switcher's mark
        // missing. The box's rows are the lines between its head and its footer.
        let lines: Vec<&str> = frame.lines().collect();
        let head = lines
            .iter()
            .position(|l| l.contains("jump to:"))
            .expect("the switcher head");
        let foot = lines
            .iter()
            .position(|l| l.contains("esc cancel"))
            .expect("the switcher footer");
        let body = lines[head..foot].join("\n");
        // The fixture's `general` has three unread and one mention, and a mention outranks the
        // plain count, the same as the channel header's own mark.
        assert!(
            body.contains(&format!("{} 1", glyph::UNREAD)),
            "the switcher's own rows carry the mark:\n{}",
            body
        );
    }

    // The channel browser row says how many people are in a channel, which 10.20 asks for and the
    // wire has always carried (review-log 413).
    #[test]
    fn a_browser_row_says_how_many_members() {
        let mut app = crate::fixture::app();
        app.browse = vec![
            crate::app::BrowseRow {
                id: "C2".to_string(),
                name: "general".to_string(),
                member: true,
                archived: false,
                members: 48,
                topic: String::new(),
            },
            crate::app::BrowseRow {
                id: "C9".to_string(),
                name: "elsewhere".to_string(),
                member: false,
                archived: false,
                members: 3,
                topic: String::new(),
            },
        ];
        app.browse_open = true;
        app.browse_asked = true;
        let frame = frame_text(&app);
        assert!(
            frame.contains("48 members"),
            "a channel you are in:\n{}",
            frame
        );
        assert!(
            frame.contains("elsewhere  join"),
            "and one you are not says join, not a count:\n{}",
            frame
        );
    }

    // 10.11 draws three counts in the activity header and the pane drew one number, the rows it
    // held, which is neither Slack's unread channel count nor its mention count (review-log 481).
    // 7.1: the activity pane is a box, and every key it answers fits inside it (review-log 524).
    #[test]
    fn the_activity_pane_draws_as_a_box_with_every_key_in_it() {
        let mut app = crate::fixture::app();
        app.activity_open = true;
        let frame = frame_text_at(&app, 80, 20);
        assert!(
            frame.contains("activity · filter"),
            "the box says what it is: {frame}"
        );
        for key in [
            "⏎ open",
            "→ expand",
            "o channel",
            "m read",
            "f filter",
            "j/k move",
            "esc close",
        ] {
            assert!(frame.contains(key), "{key} is in the footer: {frame}");
        }
    }

    #[test]
    fn the_activity_header_draws_the_three_counts() {
        let mut app = crate::fixture::app();
        app.activity_open = true;
        app.activity_asked = true;
        app.activity_loaded = true;
        app.activity_mentions = 2;
        app.activity_unreads = 14;
        app.activity = vec![crate::app::ActivityRow {
            kind: crate::app::ActivityKind::Thread,
            channel_id: "C1".to_string(),
            channel_name: "pxl".to_string(),
            mentions: 0,
            muted: false,
            last_read: String::new(),
            root_ts: "1.1".to_string(),
            last_ts: "2.2".to_string(),
        }];
        let frame = frame_text(&app);
        assert!(
            frame.contains("threads 1 · mentions 2 · unreads 14"),
            "the header says what Slack counted:\n{}",
            frame
        );
    }

    // 5.2's typing hint takes the composer's help row, and it takes it from the key help rather than
    // sitting beside it: one row, one thing to read. Pinned here because I claimed it was never drawn
    // and was wrong - it has been drawn on this row all along (review-log 502).
    #[test]
    fn the_composer_shows_who_is_typing() {
        let mut app = crate::fixture::app();
        let frame = frame_text_at(&app, 100, 20);
        assert!(
            frame.contains("⏎ thread · u unread"),
            "with nobody typing the row is the key help:\n{}",
            frame
        );
        app.typing = vec![("U1".to_string(), "alice".to_string())];
        let frame = frame_text_at(&app, 100, 20);
        assert!(
            frame.contains("alice is typing\u{2026}"),
            "the hint is on the composer's help row:\n{}",
            frame
        );
        assert!(
            !frame.contains("⏎ thread · u unread"),
            "and it is not beside the key help, it replaces it:\n{}",
            frame
        );
    }

    // The diagnostics footer says the report can be copied, because it can (review-log 412).
    #[test]
    fn the_diagnostics_footer_says_y_copies() {
        let mut app = crate::fixture::app();
        app.diag_open = true;
        app.diag = vec![("sidecar".to_string(), "0.1.0".to_string())];
        let frame = frame_text(&app);
        assert!(frame.contains("y copies"), "the footer says so:\n{}", frame);
    }

    // 10.16 asks for the last 20 errors and 7.1 caps the box at its share of the screen, so a full
    // ring is cut with a count rather than pushing the footer off the bottom (review-log 480).
    #[test]
    fn a_long_diagnostics_report_is_cut_with_a_count() {
        let mut app = crate::fixture::app();
        app.diag_open = true;
        app.diag = (0..30)
            .map(|i| ("error".to_string(), format!("code{}", i)))
            .collect();
        let frame = frame_text(&app);
        assert!(frame.contains(" more"), "the cut is counted:\n{}", frame);
        assert!(
            !frame.contains("code29"),
            "and the rows that did not fit are not drawn:\n{}",
            frame
        );
        assert!(
            frame.contains("y copies"),
            "the footer still fits:\n{}",
            frame
        );
    }

    // The member list's footer names the keys it answers, in both of its states (review-log 410).
    #[test]
    fn the_member_list_footer_names_its_keys() {
        let mut app = crate::fixture::app();
        app.info = vec![("channel".to_string(), "general".to_string())];
        app.info_open = true;
        app.members = vec!["U1".to_string(), "U2".to_string()];
        app.members_open = true;
        let frame = frame_text(&app);
        for key in ["x remove", "a invite", "j/k move"] {
            assert!(
                frame.contains(key),
                "the footer names {:?}:\n{}",
                key,
                frame
            );
        }
        app.invite_open = true;
        let frame = frame_text(&app);
        assert!(
            frame.contains("type to narrow"),
            "the picker says typing narrows it:\n{}",
            frame
        );
    }

    // The activity footer names every key the pane answers, not just the cursor keys
    // (review-log 409).
    #[test]
    fn the_activity_footer_names_its_keys() {
        let mut app = crate::fixture::app();
        app.activity_open = true;
        app.activity_loaded = true;
        let frame = frame_text(&app);
        for key in ["o channel", "m read", "f filter"] {
            assert!(
                frame.contains(key),
                "the footer names {:?}:\n{}",
                key,
                frame
            );
        }
    }

    // The person card names the keys it answers: `Enter` opens the DM and `@` mentions, and a
    // footer saying only `esc` hid both (review-log 406).
    #[test]
    fn the_person_card_names_the_keys_it_answers() {
        let mut app = crate::fixture::app();
        app.person = Some(crate::app::Person {
            id: "U7".to_string(),
            display_name: "Dana Reed".to_string(),
            ..Default::default()
        });
        app.person_open = true;
        app.person_asked = true;
        let frame = frame_text(&app);
        assert!(
            frame.contains("⏎ message") && frame.contains("@ mention"),
            "the card says what its keys do:\n{}",
            frame
        );
    }

    // The count lives in the box's title, not in a head row under a title that already says
    // `drafts` (review-log 532).
    #[test]
    fn the_drafts_box_carries_the_count_in_its_title() {
        let mut app = crate::fixture::app();
        app.drafts_open = true;
        let frame = frame_text_at(&app, 80, 20);
        assert!(
            frame.contains('\u{250c}') && frame.contains(" drafts · "),
            "the title carries the count: {frame}"
        );
        assert!(
            !frame.contains('\u{2502}') || !frame.contains("\u{2502} drafts · "),
            "and no head row says it again: {frame}"
        );
    }

    // 7.1: the bookmarks and the pinned list are boxes, not full-pane views (review-log 527).
    #[test]
    fn the_bookmarks_and_pinned_views_draw_in_the_overlay_box() {
        let mut app = crate::fixture::app();
        app.bookmarks_open = true;
        app.bookmarks_loaded = true;
        let frame = frame_text_at(&app, 80, 20);
        assert!(
            frame.contains("bookmarks ·"),
            "the box says what it is: {frame}"
        );
        assert!(frame.contains('\u{250c}'), "and it is a box: {frame}");
        let mut app = crate::fixture::app();
        app.pins_open = true;
        app.pins_loaded = true;
        let frame = frame_text_at(&app, 80, 20);
        assert!(
            frame.contains("pinned ·"),
            "the box says what it is: {frame}"
        );
        assert!(frame.contains('\u{250c}'), "and it is a box: {frame}");
    }

    // A long pinned message is cut with an ellipsis, not clipped: the row's width has to leave room
    // for the name in front of the text.
    #[test]
    fn a_long_pin_is_cut_with_an_ellipsis() {
        let mut app = crate::fixture::app();
        app.pins_open = true;
        app.pins_loaded = true;
        app.pins = vec![crate::app::Pin {
            user_id: "alice".into(),
            text: "the mock is here, and this is the long pinned sentence that does not fit".into(),
            ..Default::default()
        }];
        let frame = frame_text(&app);
        let row = frame
            .lines()
            .find(|l| l.contains("alice:"))
            .unwrap_or_default()
            .trim()
            .to_string();
        // The row is inside a box now, so the line ends with the border rather than with the
        // ellipsis; what the test is about is that the text is cut with one and the tail is gone
        // (review-log 527).
        assert!(
            row.contains('\u{2026}') && !row.contains("does not fit"),
            "the pin row is cut with an ellipsis: {:?}",
            row
        );
    }

    // `show presence in sidebar` is a setting the sidebar honours: off hides the mark on a DM row,
    // on (the default) draws it.
    #[test]
    fn the_presence_mark_follows_its_setting() {
        let mut app = crate::fixture::app();
        let at = app
            .rows
            .iter()
            .position(|r| r.kind == crate::app::RowKind::Dm)
            .expect("the fixture has a DM row");
        app.rows[at].name = "zed".to_string();
        app.rows[at].presence = crate::app::Presence::Active;
        app.ui.set_i64("show presence in sidebar", 1);
        let frame = frame_text(&app);
        let row = frame
            .lines()
            .find(|l| l.contains("zed"))
            .unwrap_or_default()
            .to_string();
        assert!(
            row.contains(crate::palette::glyph::ACTIVE),
            "the mark is on the row: {:?}",
            row
        );
        app.ui.set_i64("show presence in sidebar", 0);
        let frame = frame_text(&app);
        let row = frame
            .lines()
            .find(|l| l.contains("zed"))
            .unwrap_or_default()
            .to_string();
        assert!(
            !row.contains(crate::palette::glyph::ACTIVE),
            "and gone when the setting is off: {:?}",
            row
        );
    }

    // The first-run screen wraps its explanation instead of clipping it: on a narrow window the
    // sentence about signing in is longer than the pane.
    #[test]
    fn the_first_run_screen_wraps_its_words() {
        let mut app = crate::fixture::app();
        app.rows.clear();
        app.sections.clear();
        app.team_id.clear();
        let mut term = Terminal::new(TestBackend::new(60, 16)).expect("backend");
        term.draw(|f| draw(f, &app)).expect("draw");
        let buf = term.backend().buffer().clone();
        let mut out = String::new();
        for y in 0..16 {
            for x in 0..60 {
                out.push_str(buf[(x, y)].symbol());
            }
            out.push('\n');
        }
        assert!(
            out.contains("oblak-sidecar.exe login"),
            "the command is on the screen:\n{}",
            out
        );
        assert!(
            out.contains("password"),
            "and the sentence reaches its end:\n{}",
            out
        );
    }

    // A message longer than the setting stops at the setting and says how much is left, instead of
    // filling the list with one message.
    #[test]
    fn a_very_long_message_says_how_much_is_left() {
        let mut app = crate::fixture::app();
        let ts = app.messages_mut()[0].ts.clone();
        app.messages_mut()[0].text = "word ".repeat(400);
        app.expanded = Some(ts);
        app.ui.set_i64("collapse long messages", 6);
        let frame = frame_text(&app);
        assert!(
            frame.contains("more lines"),
            "the row says there is more:\n{}",
            frame
        );
        assert!(
            frame.contains("space closes"),
            "and what closes it:\n{}",
            frame
        );
    }

    // The header shows the member count the open reply carried, and claims nothing when it did not
    // carry one: "0 members" for an unknown number is a lie.
    #[test]
    fn the_header_shows_the_member_count_it_was_given() {
        let mut app = crate::fixture::app();
        app.head_members = 48;
        let frame = frame_text(&app);
        assert!(
            frame.contains("48 members"),
            "the count is in the header:\n{}",
            frame
        );
        app.head_members = -1;
        let frame = frame_text(&app);
        assert!(
            !frame.contains("members"),
            "and nothing is claimed when it is unknown:\n{}",
            frame
        );
    }

    // a mention is the one count in the header that asks for anything, so it is the only one in the
    // mention colour, and a nought is not counted.
    #[test]
    fn only_the_mention_count_is_in_the_mention_colour() {
        let _turn = crate::palette::test_lock::take();
        let mut app = crate::fixture::app();
        app.head_members = 48;
        app.head_pins = 0;
        app.head_bookmarks = 0;
        let buf = frame_buffer_at(&app, 80, 20);
        let mention = cells_of(&buf, "⊙ 1 · 48 members")[0];
        let members = cells_of(&buf, "48 members")[0];
        assert_eq!(buf[mention].fg, palette::mention());
        assert_eq!(buf[members].fg, palette::dim());
        assert!(cells_of(&buf, "0 pins").is_empty());
        assert!(cells_of(&buf, "0 bookmarks").is_empty());
    }

    // The header carries the channel's topic, in dim, between the name and the counts - 10.3's
    // own row. A long topic is cut so the counts stay on the line.
    #[test]
    fn the_header_carries_the_topic() {
        let mut app = crate::fixture::app();
        app.head_topic = "deploys and noise".to_string();
        app.head_members = 48;
        let frame = frame_text(&app);
        assert!(
            frame.contains("deploys and noise"),
            "the topic is in the header:\n{}",
            frame
        );
        assert!(
            frame.contains("#general"),
            "and the channel name keeps its room:\n{}",
            frame
        );
        assert!(
            frame.contains("48 members"),
            "and the counts are still there:\n{}",
            frame
        );
        app.head_topic = "a topic so long that it would push the member count off the line if it were left whole".to_string();
        let frame = frame_text(&app);
        assert!(
            frame.contains("48 members"),
            "a long topic is cut, not the counts:\n{}",
            frame
        );
    }

    // A message with replies says how many on its row; one without says nothing.
    #[test]
    fn a_message_with_replies_says_how_many() {
        let mut app = crate::fixture::app();
        app.messages_mut()[0].reply_count = 4;
        let frame = frame_text(&app);
        assert!(
            frame.contains("4 replies"),
            "the row carries the count:\n{}",
            frame
        );
        app.messages_mut()[0].reply_count = 0;
        let frame = frame_text(&app);
        assert!(
            !frame.contains("replies"),
            "and nothing when there are none:\n{}",
            frame
        );
    }

    // A system message is one centred dim line with no author and no timestamp: nobody said it.
    #[test]
    fn a_system_message_is_a_centred_line() {
        let mut app = crate::fixture::app();
        app.messages_mut()[0].is_system = true;
        app.messages_mut()[0].text = "alice joined #general".to_string();
        let frame = frame_text(&app);
        let row = frame
            .lines()
            .find(|l| l.contains("alice joined"))
            .unwrap_or_default()
            .to_string();
        assert!(!row.is_empty(), "the line is on the screen:\n{}", frame);
        assert_eq!(
            row.matches("alice").count(),
            1,
            "the name appears once: no author column in front of it: {:?}",
            row
        );
        assert!(
            !row.contains("1970-01-01"),
            "and it has no timestamp: {:?}",
            row
        );
    }

    // The row above the composer belongs to the pane that has the keys: it answered only
    // "composer or not", so the sidebar's focus was told the message list's keys (review-log 562).
    #[test]
    fn the_hint_row_belongs_to_the_focused_pane() {
        let mut app = crate::fixture::app();
        app.composer_focus = false;
        app.focus = crate::app::Focus::Sidebar;
        let sidebar = pane_hint(&app, 80);
        assert!(sidebar.contains("open"), "{:?}", sidebar);
        assert!(!sidebar.contains("u unread"), "{:?}", sidebar);
        app.focus = crate::app::Focus::Main;
        assert!(pane_hint(&app, 80).contains("u unread"));
        app.focus = crate::app::Focus::Thread;
        assert!(pane_hint(&app, 80).contains("esc back"));
        app.composer_focus = true;
        assert!(pane_hint(&app, 80).contains("send"));
        // A narrow row keeps whole keys rather than cutting one.
        let narrow = pane_hint(&app, 24);
        assert!(crate::text::width(&narrow) <= 24, "{:?}", narrow);
        assert!(!narrow.contains('\u{2026}'), "{:?}", narrow);
    }

    // A focused thread pane names its own keys, and an unfocused one stays silent because the keys
    // are the list's then (10.4, review-log 561).
    #[test]
    fn a_focused_thread_pane_names_its_keys() {
        let mut app = crate::fixture::app();
        app.thread_open = true;
        app.focus = crate::app::Focus::Thread;
        let frame = frame_text(&app);
        assert!(
            frame.contains("esc back"),
            "the way out is named:\n{}",
            frame
        );
        app.focus = crate::app::Focus::Main;
        let frame = frame_text(&app);
        assert!(
            !frame.contains("esc back"),
            "an unfocused pane says nothing about its keys:\n{}",
            frame
        );
    }

    // 5.3: the focused pane's edge is `accent` and the others `line`. The sidebar's last column is
    // its edge, and it is the one that can show whether the sidebar has the keys (review-log 494, 709).
    #[test]
    fn the_sidebar_edge_is_accent_only_while_it_has_the_keys() {
        let mut app = crate::fixture::app();
        assert_eq!(edge_colour(true), palette::accent());
        assert_eq!(edge_colour(false), palette::line());
        app.focus = crate::app::Focus::Main;
        let frame = frame_text(&app);
        let rows = frame.lines().filter(|l| l.contains('│')).count();
        assert!(rows > 3, "the edge is drawn down the sidebar:\n{}", frame);
    }

    // 5.3: the focused pane's border edge is `accent` and the others `line`. The thread pane had no
    // edge, so this is the edge that rule was about (review-log 491).
    #[test]
    fn the_thread_pane_edge_is_accent_only_while_it_has_the_keys() {
        let mut app = crate::fixture::app();
        app.thread_open = true;
        app.thread_root = Some("1.1".to_string());
        app.thread_messages = app.messages().iter().take(3).cloned().collect();
        app.focus = crate::app::Focus::Main;
        assert_eq!(thread_edge_colour(&app), palette::line());
        app.focus = crate::app::Focus::Thread;
        assert_eq!(thread_edge_colour(&app), palette::accent());
        // And the edge is on the screen: one column of it at the pane's left, on every row the pane
        // draws.
        let frame = frame_text_at(&app, 140, 30);
        let edge_rows = frame.lines().filter(|l| l.contains('\u{2502}')).count();
        assert!(edge_rows > 3, "the edge is drawn down the pane:\n{}", frame);
    }

    // 10.4's line above the composer, at the foot of the pane, naming how many replies are waiting
    // and the key that goes to them (review-log 499).
    #[test]
    fn the_thread_pane_says_how_many_new_replies_are_waiting() {
        let mut app = crate::fixture::app();
        app.thread_open = true;
        app.thread_root = Some("1.1".to_string());
        app.thread_messages = app.messages().iter().take(3).cloned().collect();
        app.new_replies = 2;
        let frame = frame_text_at(&app, 140, 30);
        assert!(
            frame.contains("↓ 2 new replies · ⏎ jumps"),
            "the line says how many and how to reach them:\n{}",
            frame
        );
        app.new_replies = 1;
        let frame = frame_text_at(&app, 140, 30);
        assert!(
            frame.contains("↓ 1 new reply · ⏎ jumps"),
            "and one reply is not `replies`:\n{}",
            frame
        );
    }

    // 10.4 says the root is drawn in a `raised` band so it is never lost among the replies; it was
    // drawn like any other row (review-log 497).
    #[test]
    fn the_thread_root_is_a_raised_band() {
        let mut app = crate::fixture::app();
        app.thread_open = true;
        app.thread_root = Some("100.0".to_string());
        let base = app.messages_mut()[0].clone();
        app.thread_messages = (0..4)
            .map(|i| {
                let mut m = base.clone();
                m.ts = format!("{}.0", 100 + i);
                m.text = format!("R{:02}", i);
                m
            })
            .collect();
        app.thread_messages[0].text = "ROOT".to_string();
        // The cursor is on R01, so neither the root's band nor R02's plain row is the cursor's
        // highlight: the two colours being compared are the band and a plain reply.
        app.thread_cursor = 1;
        app.focus = crate::app::Focus::Thread;
        // The decision, not a colour at a column: the frame version of this test read a cell by
        // working out the pane's edge from the drawn row, and it went flaky in the full suite
        // (review-log 498).
        assert_eq!(
            thread_row_bg(&app, 0),
            palette::raised(),
            "the root sits in the raised band"
        );
        assert_eq!(
            thread_row_bg(&app, 1),
            palette::raised(),
            "and the cursor's row is raised too"
        );
        assert_eq!(
            thread_row_bg(&app, 2),
            palette::panel(),
            "a plain reply is not"
        );
        // And the painter uses it: the root's row is the band on the screen as well.
        let text = frame_text_at(&app, 140, 30);
        assert!(
            text.lines().any(|l| l.contains("ROOT")),
            "the root is drawn:\n{}",
            text
        );
    }

    // 5.3: the thread pane's cursor is drawn only while the pane has the keys, and the window
    // moves so the cursor is on screen (review-log 486).
    #[test]
    fn the_thread_cursor_is_drawn_only_while_the_pane_has_the_keys() {
        let mut app = crate::fixture::app();
        app.thread_open = true;
        app.thread_root = Some("100.0".to_string());
        let base = app.messages_mut()[0].clone();
        app.thread_messages = (0..40)
            .map(|i| {
                let mut m = base.clone();
                m.ts = format!("{}.0", 100 + i);
                m.text = format!("R{:02}", i);
                m
            })
            .collect();
        app.thread_messages[0].text = "ROOT".to_string();
        // The decision itself: the cursor's row, and only while the pane has the keys.
        app.thread_cursor = 20;
        app.focus = crate::app::Focus::Main;
        assert!(
            !thread_row_picked(&app, 20),
            "no cursor while the list has the keys"
        );
        app.focus = crate::app::Focus::Thread;
        assert!(
            thread_row_picked(&app, 20),
            "the cursor's row while the pane has them"
        );
        assert!(!thread_row_picked(&app, 21), "and only that row");
        // On the screen: the reply the cursor is on is lit, and the window has moved up to it,
        // because 20 is above the newest window of replies. The row is found by its own text,
        // because the main list draws the same glyph for its own selection.
        let frame = frame_text_at(&app, 140, 30);
        let row = frame
            .lines()
            .find(|l| l.contains("R20"))
            .unwrap_or_default()
            .to_string();
        assert!(
            row.contains('\u{258c}'),
            "the cursor's row is lit and on screen: {:?}\n{}",
            row,
            frame
        );
    }

    // A thread's root stays at the top while the replies under it scroll: a thread whose root has
    // scrolled away is a list of replies to nothing.
    #[test]
    fn the_thread_root_stays_at_the_top() {
        let mut app = crate::fixture::app();
        app.thread_open = true;
        app.thread_root = Some("100.0".to_string());
        let base = app.messages_mut()[0].clone();
        app.thread_messages = (0..40)
            .map(|i| {
                let mut m = base.clone();
                m.ts = format!("{}.0", 100 + i);
                m.text = format!("R{:02}", i);
                m
            })
            .collect();
        app.thread_messages[0].text = "ROOT".to_string();
        let frame = frame_text(&app);
        assert!(
            frame.contains("ROOT"),
            "the root is on the screen:\n{}",
            frame
        );
        assert!(
            frame.contains("R39"),
            "and the newest reply is too:\n{}",
            frame
        );
    }

    // The composer says `Edit #channel` while a message is being edited and `Message #channel` when it
    // is not: the two states must not look the same.
    #[test]
    fn the_composer_says_when_it_is_editing() {
        let mut app = crate::fixture::app();
        app.editing = Some("100.0".to_string());
        app.draft = "half a change".to_string();
        let frame = frame_text(&app);
        assert!(
            frame.contains("Edit #"),
            "the composer says it is editing:\n{}",
            frame
        );
        app.editing = None;
        let frame = frame_text(&app);
        assert!(
            !frame.contains("Edit #"),
            "and says Message when it is not:\n{}",
            frame
        );
    }

    // the composer names where enter sends: the thread while there is one, and a person by `@`.
    #[test]
    fn the_composer_names_where_the_words_go() {
        let mut app = crate::fixture::app();
        app.open_channel = Some(4);
        let frame = frame_text(&app);
        assert!(frame.contains("Message @alice"), "{}", frame);
        app.thread_open = true;
        app.thread_root = Some("100.0".to_string());
        let frame = frame_text(&app);
        assert!(frame.contains("▌ Reply…"), "{}", frame);
        assert!(!frame.contains("Message @"), "{}", frame);
        // an edit is saved to its own message, whatever is open beside it.
        app.editing = Some("100.0".to_string());
        let frame = frame_text(&app);
        assert!(frame.contains("Edit @alice"), "{}", frame);
    }

    // a sidebar taller than its pane keeps the row that matters, and the heading above it.
    #[test]
    fn the_sidebar_keeps_the_cursor_on_screen() {
        let mut app = crate::fixture::app();
        app.focus = Focus::Sidebar;
        app.cursor = app.order.len() - 1;
        let frame = frame_text_at(&app, 100, 8);
        assert!(frame.contains("design team"), "{}", frame);
        let top = frame.lines().next().unwrap_or_default();
        assert!(top.contains("hackclub"), "{}", frame);
        // with the keys elsewhere it is the open row, which is near the top here.
        app.focus = Focus::Main;
        let frame = frame_text_at(&app, 100, 8);
        assert!(frame.contains("# general"), "{}", frame);
        assert!(!frame.contains("design team"), "{}", frame);
    }

    // The composer's own help row names how to get a new line: since 400 and 401 the key inserts one
    // instead of sending, and 10.5's layout line has said `⇧⏎ newline` all along. A key that works
    // and is named nowhere reads the same as a key that does nothing.
    #[test]
    fn the_composer_says_how_to_get_a_new_line() {
        let mut app = crate::fixture::app();
        app.composer_focus = true;
        let frame = frame_text(&app);
        // The help row sits directly under the input line, and that is how it is found: the input
        // line is the one that names the channel it is writing to.
        let lines: Vec<&str> = frame.lines().collect();
        let input = lines
            .iter()
            .position(|l| l.contains("Message #"))
            .unwrap_or_else(|| panic!("no composer input line in:\n{}", frame));
        let row = lines
            .get(input + 1)
            .unwrap_or_else(|| panic!("nothing under the composer's input line:\n{}", frame));
        assert!(
            row.contains("⇧⏎ newline"),
            "the composer's help row names the newline key:\n{}",
            row
        );
        assert!(
            crate::app::KEYS.iter().any(|(k, _)| *k == "shift+enter"),
            "and the keymap behind `?` names it too"
        );
    }

    // The caret is drawn where the next character will land, on the line it is on: a caret nobody
    // can see is the same as no caret (review-log 433).
    #[test]
    fn the_composer_draws_the_caret_where_it_is() {
        let mut app = crate::fixture::app();
        app.composer_focus = true;
        app.draft = "first line\nsecond".to_string();
        app.caret = Some("first line\nsec".len());
        let frame = frame_text(&app);
        let lines: Vec<&str> = frame.lines().collect();
        let input = lines
            .iter()
            .position(|l| l.contains("Message #"))
            .unwrap_or_else(|| panic!("no composer input line in:\n{}", frame));
        // The draft is drawn on the input line itself, after the channel it is going to.
        let row = lines[input];
        assert!(
            row.contains("sec\u{258f}ond"),
            "the caret sits between the c and the o of second:\n{}",
            row
        );
        assert!(
            row.contains("\u{23ce} "),
            "and the line says there is one above it:\n{}",
            row
        );
    }

    // The selected range is the part of the row on `raised`, which is the whole of what makes a
    // selection visible in a terminal (review-log 434).
    #[test]
    fn the_composer_draws_the_selection_on_raised() {
        let mut app = crate::fixture::app();
        app.composer_focus = true;
        app.draft = "hello".to_string();
        app.anchor = Some(0);
        app.caret = Some(2);
        let buf = frame_buffer_at(&app, 80, 20);
        let row = (0..20u16)
            .find(|y| {
                (0..80u16)
                    .map(|x| buf[(x, *y)].symbol())
                    .collect::<String>()
                    .contains("Message #")
            })
            .expect("no composer input line");
        let lit: String = (0..80u16)
            .filter(|x| buf[(*x, row)].bg == palette::raised())
            .map(|x| buf[(x, row)].symbol().to_string())
            .collect();
        assert_eq!(lit, "he", "the selected characters are the ones lit");
    }

    // A channel with a half-written message on this device carries a mark in the sidebar, and a
    // channel without one does not: the draft was only visible in the `D` pane, which is not where a
    // person looks while deciding where to go (review-log 440).
    #[test]
    fn the_sidebar_marks_a_channel_with_a_draft() {
        let mut app = crate::fixture::app();
        let open = app.open_channel.expect("a channel is open");
        let id = app.rows[open].id.clone();
        let name = app.rows[open].name.clone();
        app.drafts.push((id.clone(), "half a thought".to_string()));
        let frame = frame_text(&app);
        // The sidebar draws `# general` with a space; the header draws `#general` without one, so
        // the space is what tells the row from the header of the channel it is a row for.
        let needle = format!("# {}", name);
        let row = frame
            .lines()
            .find(|l| l.contains(&needle))
            .unwrap_or_else(|| panic!("no sidebar row for {} in:\n{}", name, frame));
        assert!(
            row.contains("\u{270e}"),
            "the row for {} carries the mark:\n{}",
            name,
            row
        );
        // A channel with no draft has none.
        let other = frame
            .lines()
            .find(|l| l.contains("pxl"))
            .unwrap_or_else(|| panic!("no row for pxl in:\n{}", frame));
        assert!(
            !other.contains("\u{270e}"),
            "and the one without a draft does not:\n{}",
            other
        );
        // the mark is an action and not a place, so it is not in `accent` (30 dec, his word).
        let _turn = crate::palette::test_lock::take();
        let buf = frame_buffer_at(&app, 80, 20);
        let (x, y) = cell_of(&buf, "\u{270e}");
        assert_eq!(buf[(x, y)].fg, palette::text(), "the mark of a draft");
    }

    // The message list's own hint row names `u`, the first unread message, in the space `t thread`
    // wasted on saying thread twice: a key only `?` names is a key most people never press
    // (review-log 448).
    #[test]
    fn the_list_hint_names_the_unread_key() {
        let mut app = crate::fixture::app();
        app.composer_focus = false;
        let frame = frame_text(&app);
        let row = frame
            .lines()
            .find(|l| l.contains("react"))
            .unwrap_or_else(|| panic!("no hint row in:\n{}", frame));
        assert!(row.contains("u unread"), "the row names u:\n{}", row);
        assert!(
            !row.contains("t thread"),
            "and does not spend the space saying thread twice:\n{}",
            row
        );
    }

    // The keymap behind `?` names the key that opens 10.12's action list: a key that works and is
    // named nowhere reads the same as a key that does nothing, which is 432's lesson applied to the
    // next key that landed (review-log 438).
    #[test]
    fn the_help_pane_names_the_action_list_key() {
        let app = crate::fixture::app();
        // The pane draws `help_lines` a page at a time and this row is on the second page, so the
        // list is what is read here; that the pane draws the list is `the_help_pane_names_every_key_in_the_audit`'s
        // job and 419's.
        let lines = app.help_lines();
        let row = lines.iter().find(|(k, _)| k == "ctrl+enter");
        let (_, what) = row.unwrap_or_else(|| {
            panic!(
                "the keymap does not name ctrl+enter: {:?}",
                lines.iter().map(|(k, _)| k).collect::<Vec<_>>()
            )
        });
        assert!(
            what.contains("action list"),
            "and says what it opens: {}",
            what
        );
    }

    // The action list keeps its way out in a pane too short for its rows: the footer used to be
    // the first row the clamp ate (review-log 554).
    #[test]
    fn the_action_menu_keeps_its_footer_in_a_short_pane() {
        let mut app = crate::fixture::app();
        app.composer_focus = false;
        app.menu = Some(0);
        let rows = app.menu_rows().len();
        let mut term = Terminal::new(TestBackend::new(40, 14)).expect("backend");
        term.draw(|f| draw(f, &app)).expect("draw");
        let buf = term.backend().buffer().clone();
        let mut frame = String::new();
        for y in 0..14u16 {
            for x in 0..40u16 {
                frame.push_str(buf[(x, y)].symbol());
            }
            frame.push('\n');
        }
        assert!(
            frame.contains("esc closes"),
            "the way out survives:\n{}",
            frame
        );
        assert!(
            frame.contains(&format!("of {}", rows)),
            "and the head says how many rows are out of sight:\n{}",
            frame
        );
    }

    // 10.12's list is on the screen with its keys beside the labels (review-log 437).
    #[test]
    fn the_action_menu_draws_its_rows_and_keys() {
        let mut app = crate::fixture::app();
        app.composer_focus = false;
        app.menu = Some(0);
        let frame = frame_text(&app);
        assert!(
            frame.contains("actions"),
            "the box says what it is:\n{}",
            frame
        );
        assert!(
            frame.contains("reply in thread"),
            "and lists the rows:\n{}",
            frame
        );
        assert!(frame.contains("esc closes"), "with a way out:\n{}", frame);
    }

    // The upload line keeps its percent on the screen: a long file name is cut, the number is not.
    #[test]
    fn the_upload_line_keeps_its_percent() {
        let mut app = crate::fixture::app();
        app.upload_name =
            Some("a-very-long-file-name-that-would-push-the-percent-off-the-line.png".to_string());
        app.upload_percent = 40;
        let frame = frame_text(&app);
        assert!(
            frame.contains("40%"),
            "the percent is on the screen:\n{}",
            frame
        );
        assert!(
            frame.contains("uploading"),
            "and the line says what it is doing:\n{}",
            frame
        );
    }

    // The person card's header does not promise a value it has not got: while the card is
    // loading there is no id, so there is no separator either.
    #[test]
    fn the_person_header_promises_nothing_it_does_not_have() {
        let mut app = crate::fixture::app();
        app.person_open = true;
        app.person_asked = false;
        app.person = None;
        let frame = frame_text(&app);
        let head = frame
            .lines()
            .find(|l| l.contains("person"))
            .unwrap_or_default()
            .to_string();
        assert!(
            !head.contains('\u{00b7}'),
            "no separator without a value: {:?}",
            head
        );
        // Answered, it carries the name behind the separator, and not the id.
        app.person_asked = true;
        app.person = Some(crate::app::Person {
            id: "U1".into(),
            display_name: "ada".into(),
            ..Default::default()
        });
        let frame = frame_text(&app);
        let head = frame
            .lines()
            .find(|l| l.contains("person"))
            .unwrap_or_default()
            .to_string();
        assert!(
            head.contains("person \u{00b7} ada"),
            "the name is on the header: {:?}",
            head
        );
    }

    // A long fact on the person card is cut with an ellipsis, not by the pane.
    #[test]
    fn a_long_fact_on_the_person_card_is_cut() {
        let mut app = crate::fixture::app();
        app.person_open = true;
        app.person_asked = true;
        app.person = Some(crate::app::Person {
            id: "U1".into(),
            display_name: "ada".into(),
            email: "ada.lovelace@a-very-long-domain-name-that-would-be-clipped-by-the-pane.example"
                .into(),
            ..Default::default()
        });
        let frame = frame_text(&app);
        let row = frame
            .lines()
            .find(|l| l.contains("email"))
            .unwrap_or_default()
            .to_string();
        // The pane is an overlay box, so the line ends with its right border rather than the text.
        let visible = row.trim_end_matches(|c: char| c.is_whitespace() || c == '\u{2502}');
        assert!(
            visible.ends_with('\u{2026}'),
            "the fact is cut with an ellipsis: {:?}",
            row
        );
    }

    // A query being typed shows its end too: in the header, in the answer's own header, and on
    // the line being typed on. Three places, one rule.
    #[test]
    fn a_long_search_query_shows_its_end() {
        let mut app = crate::fixture::app();
        app.search_open = true;
        app.search_query =
            "deploy rollback policy for the payments service and the checkout path".to_string();
        let frame = frame_text(&app);
        let head = frame
            .lines()
            .find(|l| l.contains("search:"))
            .unwrap_or_default()
            .to_string();
        assert!(
            head.contains("path"),
            "the end of the query is shown: {:?}",
            head
        );
        assert!(
            head.contains('\u{2026}'),
            "and the start is cut: {:?}",
            head
        );
        // The line being typed on is its own state, so it needs its own frame.
        app.search_open = false;
        app.searching = true;
        let frame = frame_text(&app);
        // The pane's own text is right of the sidebar's edge, which is a glyph at the sidebar's last
        // column: a row read whole would start with that column, not with the query (review-log 494).
        let typed = frame
            .lines()
            .map(|l| l.split_once('\u{2502}').map(|(_, rest)| rest).unwrap_or(l))
            .find(|l| l.trim_start().starts_with("/ "))
            .unwrap_or_default()
            .to_string();
        assert!(
            typed.contains("path"),
            "the typed query shows its end: {:?}",
            typed
        );
        assert!(
            typed.contains('\u{2026}'),
            "and its start is cut: {:?}",
            typed
        );
    }

    // The one-line prompt says what it is asking for: a topic prompt that says `path:` would be a
    // line asking for the wrong thing.
    #[test]
    fn the_topic_prompt_says_topic() {
        let mut app = crate::fixture::app();
        app.path_prompt = true;
        app.topic_prompt = true;
        app.path_input = "ship on friday".to_string();
        let frame = frame_text(&app);
        let row = frame
            .lines()
            .find(|l| l.contains("topic:"))
            .unwrap_or_default()
            .to_string();
        assert!(
            row.contains("ship on friday"),
            "the topic is on the line: {:?}",
            row
        );
        assert!(!frame.contains("path:"), "and it is not a path prompt");
    }

    // A path being typed shows its end, not its start: the part being typed is the part that matters.
    #[test]
    fn a_long_path_prompt_shows_its_end() {
        let mut app = crate::fixture::app();
        app.path_prompt = true;
        app.path_input =
            "C:\\Users\\aarav\\a\\very\\long\\folder\\name\\that\\goes\\on\\file.txt".to_string();
        let frame = frame_text(&app);
        let row = frame
            .lines()
            .find(|l| l.contains("path:"))
            .unwrap_or_default()
            .to_string();
        assert!(
            row.contains("file.txt"),
            "the end of the path is shown: {:?}",
            row
        );
        assert!(row.contains('\u{2026}'), "and the start is cut: {:?}", row);
    }

    // The help pane is the keymap a person can read from inside the app, so it has to name every key the
    // audit names. A key in the audit and not in help is a key only the source knows about.
    // The pane pages by the rows the box gives it, so the number it pages by is a fact about the
    // box and not about the keymap. Seven at 80x20 is the box's inner height minus the header and
    // the footer, measured on the built exe; a change to the box's width or height should move this
    // number and this test should be the thing that says so (review-log 530).
    // A group heading is a section, and a section name used twice reads as one section with a gap
    // in it: the image rows sat under `files`, which the `save to` row already heads (review-log
    // 531).
    // The box's title says `settings`, so no head row says it again (review-log 537).
    // Every overlay gets a two-row box at 20x6, and a box that is two borders says nothing. The
    // shared box draws one line instead (review-log 539).
    #[test]
    fn every_overlay_says_what_it_is_at_the_smallest_window() {
        let panes: [(&str, fn(&mut crate::app::App)); 4] = [
            ("settings", |a| a.settings_open = true),
            ("activity", |a| a.activity_open = true),
            ("drafts", |a| a.drafts_open = true),
            ("diagnostics", |a| a.diag_open = true),
        ];
        for (name, open) in panes {
            let mut app = crate::fixture::app();
            open(&mut app);
            let frame = frame_text_at(&app, 20, 6);
            assert!(frame.contains("widen"), "{name}: {frame}");
        }
    }

    #[test]
    fn the_settings_box_does_not_repeat_its_title() {
        let mut app = crate::fixture::app();
        app.settings_open = true;
        let frame = frame_text_at(&app, 80, 20);
        assert!(
            frame.contains("\u{250c} settings"),
            "the title says it: {frame}"
        );
        assert!(
            !frame.contains("\u{2502} settings"),
            "and no head row says it again: {frame}"
        );
    }

    #[test]
    fn every_settings_group_has_one_run_of_rows() {
        let app = crate::fixture::app();
        let mut seen: Vec<&str> = Vec::new();
        let mut last = "";
        for setting in app.settings() {
            if setting.group != last {
                assert!(
                    !seen.contains(&setting.group),
                    "group {:?} comes back after another one",
                    setting.group
                );
                seen.push(setting.group);
                last = setting.group;
            }
        }
    }

    // A description longer than its column is cut with an ellipsis, which is how the keymap came to
    // read `quick switcher: type a name, enter ope…` at 80x20. Forty-one is what a description gets
    // there: the box is 64 columns, its inner 62, the key column 19 and the padding 2 (review-log
    // 535).
    // A box with no interior row is a frame that says nothing: at the smallest window the pane says
    // what it is and what to do instead (review-log 538).
    // 10.4: the participant count goes first, the reply count after it, and the following state
    // never goes (review-log 544).
    // 10.4: the pane keeps a floor so the header's middle form fits at the default size, and the
    // share still wins above it (review-log 545).
    #[test]
    fn the_thread_pane_keeps_a_floor_and_the_share_above_it() {
        assert_eq!(
            thread_pane_width(94, 55),
            42,
            "42 by share, above the floor"
        );
        assert_eq!(thread_pane_width(70, 55), 40, "31 by share, floored to 40");
        assert_eq!(
            thread_pane_width(30, 55),
            29,
            "never wider than the list less one"
        );
    }

    #[test]
    fn the_thread_header_drops_the_count_before_the_following_state() {
        let who = " · 3 in it";
        assert_eq!(
            thread_header(2, who, false, 60),
            " thread · 2 replies · 3 in it · not following"
        );
        assert_eq!(
            thread_header(2, who, false, 40),
            " thread · 2 replies · not following"
        );
        assert_eq!(thread_header(2, who, false, 24), " thread · not following");
        assert_eq!(thread_header(2, who, true, 24), " thread · following");
    }

    #[test]
    fn the_help_pane_says_something_at_the_smallest_window() {
        let mut app = crate::fixture::app();
        app.help_open = true;
        let frame = frame_text_at(&app, 20, 6);
        assert!(
            // Twenty columns is 17 inside the border, so the line is cut there.
            frame.contains("help \u{b7} widen the wi"),
            "the pane is not an empty box: {frame}"
        );
    }

    #[test]
    fn every_keymap_description_fits_the_help_box() {
        for (key, what) in crate::app::KEYS {
            if key.is_empty() {
                continue;
            }
            let n = what.chars().count();
            assert!(n <= 41, "{} says {:?}, {} characters", key, what, n);
        }
    }

    #[test]
    fn the_help_pane_pages_by_the_rows_its_box_has() {
        let mut app = crate::fixture::app();
        app.help_open = true;
        let _ = frame_text_at(&app, 80, 20);
        assert_eq!(app.help_rows.get(), 7, "rows on a page at 80x20");
    }

    #[test]
    fn the_help_pane_names_every_key_in_the_audit() {
        let audit = include_str!("../../../docs/key-audit.md");
        let mut tokens: Vec<String> = Vec::new();
        for (key, _) in crate::app::KEYS.iter() {
            // A key that is the slash itself cannot be split on the slash it is: `up / down` is
            // two keys, `/` is one (review-log 419).
            if *key == "/" {
                tokens.push("/".to_string());
                continue;
            }
            for part in key.split('/') {
                tokens.push(part.trim().to_string());
            }
        }
        let mut missing: Vec<String> = Vec::new();
        for line in audit.lines() {
            let rest = match line.strip_prefix("| `") {
                Some(r) => r,
                None => continue,
            };
            let label = match rest.split('`').next() {
                Some(l) => l,
                None => continue,
            };
            let label = if label == "Space" {
                "space".to_string()
            } else {
                label.to_string()
            };
            let lower = label.to_lowercase();
            let named = tokens.iter().any(|t| {
                *t == label
                    || *t == format!("ctrl+{}", lower)
                    || t.to_lowercase().ends_with(&format!("+{}", lower))
                    || t.to_lowercase().starts_with(&format!("{} ", lower))
            });
            if !named {
                missing.push(label);
            }
        }
        assert!(
            missing.is_empty(),
            "keys in the audit but not in the help pane: {:?}",
            missing
        );
    }

    // The workspace picker's footer names the key that connects everything: a key nobody is
    // told about is a key that does not exist.
    #[test]
    fn the_workspace_picker_says_a_connects_all() {
        let mut app = crate::fixture::app();
        app.ws_open = true;
        app.workspaces = vec![
            crate::app::Workspace {
                team_id: "T1".into(),
                name: "hackclub".into(),
                state: "live".into(),
                ..Default::default()
            },
            crate::app::Workspace {
                team_id: "T2".into(),
                name: "other".into(),
                state: "offline".into(),
                ..Default::default()
            },
        ];
        let frame = frame_text(&app);
        assert!(
            frame.contains("a connects all"),
            "the picker says how to connect everything:\n{}",
            frame
        );
    }

    // The member list draws the names the people reply gave, not the ids, and says how many
    // there are so a list cut at the bottom of the pane is visible as a cut.
    #[test]
    fn the_member_list_draws_names_not_ids() {
        let mut app = crate::fixture::app();
        app.info_open = true;
        app.info = vec![("channel".into(), "general".into())];
        app.names = vec![("U1".into(), "alice".into()), ("U2".into(), "bob".into())];
        app.members = vec!["U1".to_string(), "U2".to_string(), "U9".to_string()];
        app.members_open = true;
        let frame = frame_text(&app);
        assert!(
            frame.contains(" members · 3"),
            "the count is above the list:\n{}",
            frame
        );
        assert!(frame.contains("alice"), "the name, not the id:\n{}", frame);
        assert!(frame.contains("bob"), "every name:\n{}", frame);
        assert!(
            frame.contains("U9"),
            "an id with no name is drawn as the id, which is ugly but not wrong:\n{}",
            frame
        );
        assert!(
            frame.contains("m closes the list"),
            "the footer says how to close it"
        );
    }

    // The channel info pane says what the channel is, and says it on the row it belongs
    // to: a whole-frame search for "general" would pass on the sidebar's own row.
    #[test]
    fn the_channel_info_pane_draws_its_rows() {
        let mut app = crate::fixture::app();
        app.info_open = true;
        let frame = frame_text(&app);
        assert!(
            frame.contains(" asking the sidecar"),
            "before the answer it says it is asking:\n{}",
            frame
        );
        app.info = vec![
            ("channel".into(), "general".into()),
            ("members".into(), "42".into()),
            ("purpose".into(), "what we ship".into()),
        ];
        let frame = frame_text(&app);
        let row = frame
            .lines()
            .find(|l| l.contains("channel") && l.contains("general"))
            .unwrap_or_else(|| panic!("the channel row is on the screen:\n{}", frame));
        assert!(row.contains("general"), "the row carries the name: {}", row);
        assert!(
            frame
                .lines()
                .any(|l| l.contains("42") && l.contains("members")),
            "the member count is on its own row:\n{}",
            frame
        );
        assert!(
            frame.contains("what we ship"),
            "the purpose is drawn:\n{}",
            frame
        );
        assert!(frame.contains("esc closes"), "the pane says how to leave");
    }

    // The keymap uses the pane it has: a page is what fits, so a tall screen pages less often.
    #[test]
    fn the_help_page_uses_the_screen_it_has() {
        let mut app = crate::fixture::app();
        app.help_open = true;
        let mut term = Terminal::new(TestBackend::new(120, 40)).expect("backend");
        term.draw(|f| draw(f, &app)).expect("draw");
        assert!(
            app.help_rows.get() > crate::app::HELP_ROWS,
            "a 40-row screen holds more rows than the constant: {}",
            app.help_rows.get()
        );
    }

    // The react picker says its keys once: the pane has its own footer, and the composer row
    // repeating it puts the same line on the screen twice at 80x20.
    #[test]
    fn the_react_picker_says_its_keys_once() {
        let mut app = crate::fixture::app();
        app.reacting = true;
        let frame = frame_text(&app);
        let hits = frame.matches("unreact").count();
        assert_eq!(hits, 1, "the key line appears once:\n{}", frame);
        // The file picker has no pane of its own, so its row keeps its key line.
        let mut app = crate::fixture::app();
        app.picking = true;
        let frame = frame_text(&app);
        assert!(
            frame.contains("backspace up"),
            "the picker still says its keys:\n{}",
            frame
        );
    }

    // Every emoji cell is the same number of display columns, whatever the glyph: the grid
    // is a grid, and an emoji one column wide does not shift the rest of its row.
    // 10.6: a custom emoji's cell carries its `:name:`, because the name is what a person types to
    // filter, and a window too narrow for four of those cells keeps the glyph grid (review-log 550).
    #[test]
    fn a_custom_emoji_cell_carries_its_name_and_falls_back_to_the_glyph() {
        let mut app = crate::fixture::app();
        app.custom_emoji = vec![("shipit".to_string(), "https://x/s.png".to_string())];
        assert!(
            emoji_cell_width(&app, 100) >= 8,
            "the cell holds :shipit: at a normal width"
        );
        assert_eq!(
            emoji_cell_width(&app, 20),
            5,
            "a narrow box keeps the glyph grid"
        );
        let named = emoji_cell_for(&app, ":shipit:", crate::app::CUSTOM_EMOJI_GLYPH, 100);
        assert!(
            named.contains(":shipit:"),
            "the name is in the cell: {named:?}"
        );
        let built_in = emoji_cell_for(&app, "thumbsup", "\u{1f44d}", 100);
        assert!(
            built_in.contains('\u{1f44d}') && !built_in.contains(':'),
            "a built-in keeps its glyph: {built_in:?}"
        );
    }

    #[test]
    fn emoji_cells_are_all_the_same_width() {
        let mut widths: Vec<usize> = Vec::new();
        for (name, glyph) in crate::app::EMOJI.iter() {
            widths.push(crate::text::width(&emoji_cell(glyph)));
            assert_eq!(
                crate::text::width(&emoji_cell(glyph)),
                5,
                "{} is not one cell",
                name
            );
        }
        assert!(widths.len() > 8, "the table has emoji in it");
    }

    // The composer's emoji picker draws its grid and says what enter does, so the key is never a
    // mystery about which of the two emoji grids is on the screen.
    #[test]
    fn the_emoji_picker_draws_its_grid() {
        let mut app = crate::fixture::app();
        app.emoji_picking = true;
        let frame = frame_text(&app);
        assert!(
            frame.contains("emoji"),
            "the picker says what it is:\n{}",
            frame
        );
        assert!(frame.contains("insert"), "and what enter does:\n{}", frame);
    }

    // A card that is open and unanswered says `loading`, and a card that has been answered draws
    // what came back. An empty card before the reply is a lie the person cannot tell from the truth.
    #[test]
    fn an_unanswered_person_card_says_loading() {
        let mut app = crate::fixture::app();
        app.person_open = true;
        app.person_asked = false;
        app.person = None;
        let frame = frame_text(&app);
        assert!(
            frame.contains("loading"),
            "the card says it is waiting:\n{}",
            frame
        );
        assert!(
            !frame.contains("real name"),
            "and claims no facts:\n{}",
            frame
        );
        app.person = Some(crate::app::Person {
            id: "U1".into(),
            display_name: "ada".into(),
            real_name: "Ada L".into(),
            ..Default::default()
        });
        app.person_asked = true;
        let frame = frame_text(&app);
        assert!(frame.contains("ada"), "the answer is drawn:\n{}", frame);
        assert!(
            !frame.contains("loading"),
            "and the waiting line is gone:\n{}",
            frame
        );
    }

    // The first run says what to do instead of drawing an empty sidebar: no workspace is
    // stored, and the command that fixes it is the sidecar's own.
    #[test]
    fn the_first_run_says_what_to_do() {
        let mut app = crate::fixture::app();
        app.team_id.clear();
        app.rows.clear();
        app.sections.clear();
        app.order.clear();
        let text = frame_text(&app);
        assert!(
            text.contains("oblak-sidecar.exe login"),
            "the command is on screen:\n{}",
            text
        );
        assert!(text.contains("no workspace stored"), "and the reason");
        // A workspace with channels is the normal screen, not this one.
        let mut app = crate::fixture::app();
        app.team_id = "T1".to_string();
        assert!(!frame_text(&app).contains("no workspace stored"));
    }

    // Below 60 columns the time is a dim suffix on the row, not a column of its own: the
    // text is load-bearing, and a stamp keeping 18 columns of a 30-column row squeezes the
    // message to a single ellipsis (ui-spec 5.2 rule 4).
    // At 24 columns the row read `Alice Mehta  2025-1`: a date cut into a different date, and no
    // words beside it. The date goes whole and the words stay (review-log 621).
    #[test]
    fn a_very_narrow_row_drops_the_date_not_the_words() {
        let mut app = crate::fixture::app();
        app.set_messages(vec![oblak_store::Message::text(
            "C1",
            "1766700000.000100",
            "U1",
            "alpha",
        )]);
        let frame = frame_text_at(&app, 24, 12);
        let row = frame
            .lines()
            .find(|l| l.contains("alpha") || l.contains("U1"))
            .unwrap_or_default()
            .to_string();
        assert!(!row.contains("2025-1"), "no cut date: {:?}", row);
        assert!(row.contains("alpha"), "the words stay: {:?}", row);
    }

    // At 24 columns the card read `title  p…`, `timezone  A…`: ten columns of label and six of
    // value (review-log 622).
    #[test]
    fn the_person_card_gives_the_label_column_way() {
        assert_eq!(person_label_width(60), 10);
        assert_eq!(person_label_width(22), 10);
        assert_eq!(person_label_width(16), 4);
        assert_eq!(person_label_width(11), 0);
        assert_eq!(person_label("real name", 10), "real name");
        assert_eq!(person_label("real name", 4), "real");
        assert_eq!(person_label("timezone", 4), "tz");
        assert_eq!(person_label("timezone", 0), "");
        let mut app = crate::fixture::app();
        app.person_open = true;
        app.person_asked = true;
        app.person = Some(crate::app::Person {
            id: "alice".into(),
            display_name: "alice".into(),
            real_name: "Alice Mehta".into(),
            title: "platform".into(),
            email: "alice@hackclub.example".into(),
            timezone: "Asia/Calcutta".into(),
            status: "shipping".into(),
            ..Default::default()
        });
        let frame = frame_text_at(&app, 24, 14);
        assert!(frame.contains("platform"), "the title is whole: {}", frame);
        assert!(frame.contains("shipping"), "the status is whole: {}", frame);
        assert!(
            !frame.contains("rea…") && !frame.contains("tim…") && !frame.contains("sta…"),
            "no label is cut: {}",
            frame
        );
    }

    #[test]
    fn a_narrow_row_keeps_its_text() {
        let mut app = crate::fixture::app();
        app.set_messages(vec![
            oblak_store::Message::text("C1", "1766700000.000100", "U1", "alpha"),
            oblak_store::Message::text("C1", "1766700060.000200", "U1", "beta"),
        ]);
        let frame = frame_text_at(&app, 40, 12);
        let alpha = frame
            .lines()
            .find(|l| l.contains("alpha"))
            .unwrap_or_default()
            .to_string();
        let beta = frame
            .lines()
            .find(|l| l.contains("beta"))
            .unwrap_or_default()
            .to_string();
        assert!(
            alpha.contains("2025-12-26"),
            "the first row of the run carries the time: {:?}",
            alpha
        );
        assert!(
            !beta.contains("2025-12-26"),
            "and the second does not, so its words keep the room: {:?}",
            beta
        );
    }

    // A count cut to `0 un` is not a count: at a narrow width the right side gives way whole.
    #[test]
    fn the_status_line_drops_the_count_when_there_is_no_room() {
        let mut app = crate::fixture::app();
        for row in app.rows.iter_mut() {
            row.unread = 0;
        }
        if let Some(row) = app.rows.first_mut() {
            row.unread = 7;
        }
        // 20 columns is where ` ● hackclub ` leaves room for exactly ` 7 unrea` of
        // ` 7 unread `: half a word at the edge, which is what the rule prevents.
        let frame = frame_text_at(&app, 20, 10);
        let last = frame
            .lines()
            .rev()
            .find(|l| !l.trim().is_empty())
            .unwrap_or_default()
            .to_string();
        for prefix in ["u", "un", "unr", "unre", "unrea"] {
            assert!(
                !last.trim_end().ends_with(prefix),
                "no half a word at the edge ({:?}): {:?}",
                prefix,
                last
            );
        }
    }

    // A draft with lines in it draws the line being typed and says there are more above it, rather
    // than hiding everything after the first break (review-log 400).
    #[test]
    fn a_draft_with_lines_shows_the_line_being_typed() {
        let mut app = crate::fixture::app();
        app.composer_focus = true;
        app.draft = "first line\nsecond line".to_string();
        let frame = frame_text_at(&app, 100, 30);
        assert!(
            frame.contains("second line"),
            "the line being typed is on screen:\n{}",
            frame
        );
        assert!(
            !frame.contains("first line"),
            "and the one above it is not drawn into a one-row composer:\n{}",
            frame
        );
    }

    // 10.3: the reaction line sits under the message rather than glued onto its row, so a message
    // with reactions takes two rows and the reaction has styles of its own (review-log 403).
    #[test]
    fn the_reaction_line_is_its_own_row_under_the_message() {
        let mut app = crate::fixture::app();
        let mut m = oblak_store::Message::text("C1", "1766700001.000100", "U1", "green light");
        m.reactions = vec![oblak_store::Reaction {
            name: "thumbsup".to_string(),
            count: 2,
            mine: true,
            maybe_mine: false,
            cut: false,
        }];
        app.set_messages(vec![m]);
        let frame = frame_text(&app);
        let glyph = reaction_glyph("thumbsup");
        let body = frame
            .lines()
            .find(|l| l.contains("green light"))
            .unwrap_or_default()
            .to_string();
        let react = frame
            .lines()
            .find(|l| l.contains(&glyph))
            .unwrap_or_default()
            .to_string();
        assert!(!react.is_empty(), "the reaction is drawn:\n{}", frame);
        assert!(
            !body.contains(&glyph),
            "and not on the message's own row: {:?}",
            body
        );
    }

    // The reaction detail pane draws the same glyph the message row does, not the shortcode
    // (review-log 407).
    #[test]
    fn the_reaction_detail_pane_draws_the_glyph() {
        let mut app = crate::fixture::app();
        app.reactions_detail = vec![("tada".to_string(), vec!["alice".to_string()])];
        app.reactions_open = true;
        app.reactions_asked = true;
        let frame = frame_text(&app);
        let glyph = reaction_glyph("tada");
        assert!(
            frame.lines().any(|l| l.contains(&glyph) && l.contains('1')),
            "the detail pane draws the emoji and the count:\n{}",
            frame
        );
        assert!(
            !frame.contains(":tada:"),
            "and not the shortcode:\n{}",
            frame
        );
    }

    // The thread pane draws the same reaction line under its message (ui-spec 10.3, review-log 403).
    #[test]
    fn the_thread_pane_draws_the_reaction_line_too() {
        let mut app = crate::fixture::app();
        let mut m = oblak_store::Message::text("C1", "1766700002.000100", "U1", "in the thread");
        m.reactions = vec![oblak_store::Reaction {
            name: "tada".to_string(),
            count: 1,
            mine: false,
            maybe_mine: false,
            cut: false,
        }];
        app.thread_open = true;
        app.thread_root = Some(m.ts.clone());
        app.thread_messages = vec![m];
        let frame = frame_text(&app);
        let glyph = reaction_glyph("tada");
        assert!(
            frame.lines().any(|l| l.contains(&glyph) && l.contains('+')),
            "the thread draws the reaction line:\n{}",
            frame
        );
    }

    // 10.3: each reaction is drawn as its glyph and its count, the reader's own in accent and
    // everyone else's in dim, with a `+` after them (review-log 403).
    #[test]
    fn the_reaction_line_is_the_glyph_its_count_and_a_plus() {
        let mine = oblak_store::Reaction {
            name: "thumbsup".to_string(),
            count: 2,
            mine: true,
            maybe_mine: false,
            cut: false,
        };
        let theirs = oblak_store::Reaction {
            name: "tada".to_string(),
            count: 1,
            mine: false,
            maybe_mine: false,
            cut: false,
        };
        let list = vec![mine, theirs];
        let spans = reaction_line(&list, palette::ground());
        let text: String = spans.iter().map(|s| s.content.as_ref()).collect();
        assert!(
            text.contains(&format!("{} 2", reaction_glyph("thumbsup"))),
            "the glyph and its count, not the shortcode: {:?}",
            text
        );
        assert!(
            !text.contains(":thumbsup:"),
            "a known shortcode is drawn as its emoji: {:?}",
            text
        );
        assert!(
            text.trim_end().ends_with('+'),
            "and a plus to add one: {:?}",
            text
        );
        assert_eq!(
            spans[0].style.fg,
            Some(palette::accent()),
            "the reader's own reaction is accent"
        );
        assert_eq!(
            spans[1].style.fg,
            Some(palette::dim()),
            "everyone else's is dim"
        );
    }

    // A page key steps by what the pane drew, not by its height in rows: a screen carrying an
    // expanded message holds fewer messages than it has rows, and `ctrl+d` should move by the
    // messages a reader can see (review-log 396).
    #[test]
    fn the_page_step_counts_the_messages_the_pane_drew() {
        let mut app = crate::fixture::app();
        let rows: Vec<oblak_store::Message> = (0..40)
            .map(|i| {
                oblak_store::Message::text(
                    "C2",
                    &format!("17660000{:02}.000100", i),
                    "U1",
                    &format!(
                        "row {} with enough words in it to wrap when it is read in full",
                        i
                    ),
                )
            })
            .collect();
        app.set_messages(rows);
        app.msg_cursor = app.messages().len() - 1;
        let _ = frame_text_at(&app, 80, 24);
        let plain = app.msg_page.get();
        assert!(plain > 1, "a page is more than one message: {}", plain);
        // Read the third-from-last message in full: it takes several lines, so the same screen
        // holds fewer messages.
        let at = app.messages().len() - 3;
        app.expanded = Some(app.messages()[at].ts.clone());
        let _ = frame_text_at(&app, 80, 24);
        let expanded = app.msg_page.get();
        assert!(
            expanded < plain,
            "an expanded message leaves room for fewer: {} vs {}",
            expanded,
            plain
        );
    }

    // The window follows the cursor: `g g` puts the first message on screen instead of moving the
    // cursor somewhere the pane does not draw (review-log 395).
    #[test]
    fn the_window_follows_the_cursor() {
        let mut app = crate::fixture::app();
        let rows: Vec<oblak_store::Message> = (0..40)
            .map(|i| {
                oblak_store::Message::text(
                    "C2",
                    &format!("17660000{:02}.000100", i),
                    "U1",
                    &format!("row {}", i),
                )
            })
            .collect();
        app.set_messages(rows);
        app.msg_cursor = 0;
        let frame = frame_text_at(&app, 100, 30);
        assert!(
            frame.contains("row 0 "),
            "the first message is on screen:\n{}",
            frame
        );
        assert!(!frame.contains("row 39"), "and the tail is not:\n{}", frame);
        // The last message still shows at the bottom.
        app.msg_cursor = 39;
        let frame = frame_text_at(&app, 100, 30);
        assert!(
            frame.contains("row 39"),
            "the last message is on screen:\n{}",
            frame
        );
    }

    // The list scrolls by line, so the newest extra line survives a short window: at 40x16 a
    // message with app buttons used to lose its note off the bottom because the first message was
    // chosen by message count (review-log 394).
    #[test]
    fn the_newest_extra_line_survives_a_short_window() {
        let mut app = crate::fixture::app();
        let mut rows: Vec<oblak_store::Message> = (0..12)
            .map(|i| {
                oblak_store::Message::text("C2", &format!("17660000{:02}.000100", i), "U1", "a row")
            })
            .collect();
        let mut last = oblak_store::Message::text("C2", "1766000099.000100", "U1", "deploy?");
        last.blocks = 1;
        rows.push(last);
        app.set_messages(rows);
        // A reader at the bottom of the list, which is where a live channel leaves them.
        app.msg_cursor = app.messages().len().saturating_sub(1);
        let frame = frame_text_at(&app, 40, 16);
        assert!(
            frame.contains("app buttons can't be pressed"),
            "the newest line is on screen:\n{}",
            frame
        );
    }

    // A message whose blocks are buttons says so on its own dim line: a terminal cannot press one,
    // and a row that drew a button would be a lie (ui-spec 3.2, review-log 393).
    #[test]
    fn a_message_with_app_buttons_says_so() {
        let mut app = crate::fixture::app();
        let mut m = oblak_store::Message::text("C2", "1766000000.000100", "U1", "deploy?");
        m.blocks = 2;
        app.set_messages(vec![m]);
        let frame = frame_text(&app);
        assert!(
            frame.contains("app buttons can't be pressed from oblak"),
            "the row says the buttons cannot be pressed:\n{}",
            frame
        );
        // A message with no interactive block draws no such line.
        let mut app = crate::fixture::app();
        app.set_messages(vec![oblak_store::Message::text(
            "C2",
            "1766000000.000100",
            "U1",
            "deploy?",
        )]);
        assert!(
            !frame_text(&app).contains("app buttons"),
            "a plain message says nothing about buttons"
        );
    }

    // A message read in full shows its files as the card line 10.7 draws: the name, the size
    // and the key that saves it. The collapsed row keeps the one-line `📎` stand-in.
    #[test]
    fn an_expanded_message_shows_its_files() {
        let mut app = crate::fixture::app();
        app.set_messages(vec![oblak_store::Message {
            files: vec![oblak_store::FileRef {
                id: "F1".into(),
                name: "runbook.pdf".into(),
                size: 412000,
                mimetype: "application/pdf".into(),
                ..Default::default()
            }],
            ..oblak_store::Message::text("C1", "1766700000.000100", "U1", "look at this")
        }]);
        let collapsed = frame_text(&app);
        assert!(
            !collapsed.contains("\u{25a4}"),
            "the card is not on the collapsed row:\n{}",
            collapsed
        );
        app.expanded = Some("1766700000.000100".to_string());
        let frame = frame_text(&app);
        let card = frame
            .lines()
            .find(|l| l.contains("\u{25a4}"))
            .unwrap_or_default()
            .to_string();
        assert!(
            card.contains("runbook.pdf"),
            "the name is there: {:?}",
            card
        );
        assert!(card.contains("403 KB"), "and the size: {:?}", card);
        assert!(
            frame.contains("o saves it"),
            "and the key that saves it, under the box: {:?}",
            frame
        );
    }

    // A result's channel is context and its text is the answer: a long channel name is cut
    // with an ellipsis rather than taking the whole row, which used to leave a result with no
    // result in it.
    #[test]
    fn a_long_channel_name_does_not_eat_the_result() {
        let mut app = crate::fixture::app();
        app.search_open = true;
        app.search_total = 1;
        app.search_hits = vec![crate::app::SearchHit {
            channel_id: "C1".to_string(),
            channel_name: "announcements-and-then-some".to_string(),
            user_id: Some("U2".to_string()),
            ts: "1766700000.000100".to_string(),
            text: "the deploy is green".to_string(),
        }];
        // The answer is a box inside the message pane, so the window has to be wide enough for
        // the row to have room left: at 60 columns the box is 45 wide, and the channel, the time
        // and a share of the text all fit in it (review-log 338).
        let frame = frame_text_at(&app, 60, 20);
        // The finder is the channel marker, not the text: the conversation behind the box carries
        // the same words, and a finder on the text finds that row instead (review-log 339).
        let row = frame
            .lines()
            .find(|l| l.contains("#ann"))
            .unwrap_or_default()
            .to_string();
        assert!(!row.is_empty(), "the row is drawn:\n{}", frame);
        assert!(row.contains("the dep"), "the text is on it: {:?}", row);
        assert!(
            row.contains("annou"),
            "the channel is still named: {:?}",
            row
        );
        assert!(
            row.contains("\u{2026}"),
            "and the name is cut, not dropped: {:?}",
            row
        );
    }

    // 10.8: the answer is a pane of its own, replacing the message list rather than sitting over it.
    // The message list is not drawn under it and there is no box around it (review-log 568).
    #[test]
    fn a_search_replaces_the_message_list() {
        let mut app = crate::fixture::app();
        app.search_open = true;
        app.search_total = 1;
        app.search_hits = vec![crate::app::SearchHit {
            channel_id: "C1".to_string(),
            channel_name: "pxl".to_string(),
            user_id: Some("U2".to_string()),
            ts: "1766700000.000100".to_string(),
            text: "rollback policy".to_string(),
        }];
        let frame = frame_text(&app);
        assert!(
            frame.contains("rollback policy"),
            "the answer is drawn:\n{}",
            frame
        );
        assert!(
            !frame.contains("morning all"),
            "and the conversation is not behind it:\n{}",
            frame
        );
        assert!(
            !frame.contains('\u{250c}'),
            "and there is no box around the answer:\n{}",
            frame
        );
    }

    // The workspace picker is in a 7.1 box, sized to its rows: it is the first thing a person sees
    // on launch and it was the last pane drawn as a full view (review-log 348).
    #[test]
    fn the_workspace_picker_is_in_a_box_sized_to_its_rows() {
        fn box_rows(frame: &str) -> usize {
            let top = frame
                .lines()
                .position(|l| l.contains('\u{250c}'))
                .unwrap_or(0);
            let bottom = frame
                .lines()
                .position(|l| l.contains('\u{2514}'))
                .unwrap_or(0);
            bottom - top
        }
        let mut app = crate::fixture::app();
        app.ws_open = true;
        app.workspaces.clear();
        let frame = frame_text(&app);
        assert!(
            frame.contains("\u{250c} workspaces"),
            "the box is titled:\n{}",
            frame
        );
        assert_eq!(box_rows(&frame), 3, "an empty picker is a four-row box");
    }

    // The diagnostics pane and the channel info pane are as tall as their facts (review-log 346).
    #[test]
    fn the_diagnostics_and_channel_info_size_their_boxes() {
        fn box_rows(frame: &str) -> usize {
            let top = frame
                .lines()
                .position(|l| l.contains('\u{250c}'))
                .unwrap_or(0);
            let bottom = frame
                .lines()
                .position(|l| l.contains('\u{2514}'))
                .unwrap_or(0);
            bottom - top
        }
        let mut app = crate::fixture::app();
        app.diag_open = true;
        app.diag = vec![
            ("version".to_string(), "0.1".to_string()),
            ("protocol".to_string(), "1".to_string()),
        ];
        // Three rows more than the two facts: the frame time, the image cache line and this
        // process's resident set, the three this side draws for itself (review-log 420, 451, 483).
        // Seven, not eight, since the head row that said `diagnostics` under a box titled
        // `diagnostics` is gone and its row went to the facts (review-log 529).
        assert_eq!(
            box_rows(&frame_text(&app)),
            7,
            "two facts, the frame time, the image cache, the rss, a footer, two of border"
        );
        app.diag_open = false;
        app.info_open = true;
        app.info = vec![
            ("name".to_string(), "general".to_string()),
            ("kind".to_string(), "channel".to_string()),
            ("members".to_string(), "42".to_string()),
        ];
        // Five: three facts, a footer and one of border. The head row that said `channel info`
        // under a box titled `channel info` is gone (review-log 533).
        assert_eq!(
            box_rows(&frame_text(&app)),
            5,
            "three facts, a footer, one of border"
        );
    }

    // The reaction picker is as tall as its grid, and its border no longer says `actions` over a
    // react grid (review-log 345).
    #[test]
    fn the_react_picker_sizes_its_box_and_does_not_say_actions() {
        fn box_rows(frame: &str) -> usize {
            let top = frame
                .lines()
                .position(|l| l.contains('\u{250c}'))
                .unwrap_or(0);
            let bottom = frame
                .lines()
                .position(|l| l.contains('\u{2514}'))
                .unwrap_or(0);
            bottom - top
        }
        let mut app = crate::fixture::app();
        app.reacting = true;
        let grid = app.emoji_rows().len().div_ceil(crate::app::EMOJI_COLS);
        let frame = frame_text(&app);
        assert_eq!(
            box_rows(&frame),
            (grid + 5).min(12) - 1,
            "the grid is its own height, with the line over it and a footer of two rows"
        );
        assert!(
            !frame.contains("actions"),
            "and the border does not call it actions:\n{}",
            frame
        );
    }

    // The channel browser and the file picker are as tall as their rows: an empty browser is a
    // five-row box, not a pane (review-log 344).
    #[test]
    fn the_browser_and_the_file_picker_size_their_boxes() {
        fn box_rows(frame: &str) -> usize {
            let top = frame
                .lines()
                .position(|l| l.contains('\u{250c}'))
                .unwrap_or(0);
            let bottom = frame
                .lines()
                .position(|l| l.contains('\u{2514}'))
                .unwrap_or(0);
            bottom - top
        }
        let mut app = crate::fixture::app();
        app.browse_open = true;
        app.browse_asked = true;
        assert_eq!(
            box_rows(&frame_text(&app)),
            3,
            "an empty browser is the line that says so, the footer, and two of border"
        );
        app.browse_open = false;
        app.picking = true;
        app.pick_entries = vec![
            "a.png".to_string(),
            "b.png".to_string(),
            "c.png".to_string(),
        ];
        assert_eq!(
            box_rows(&frame_text(&app)),
            5,
            "three entries and the line over them are two rows more than the empty browser"
        );
    }

    // The person card and the emoji grid are as tall as their rows: a card with one line is a small
    // box, and the grid is its own height up to 7.1's ceiling (review-log 343).
    #[test]
    fn the_person_card_and_the_emoji_grid_size_their_boxes() {
        fn box_rows(frame: &str) -> usize {
            let top = frame
                .lines()
                .position(|l| l.contains('\u{250c}'))
                .unwrap_or(0);
            let bottom = frame
                .lines()
                .position(|l| l.contains('\u{2514}'))
                .unwrap_or(0);
            bottom - top
        }
        let mut app = crate::fixture::app();
        app.person_open = true;
        assert_eq!(
            box_rows(&frame_text(&app)),
            3,
            "a loading card is loading, footer, and two of border"
        );
        app.person_open = false;
        app.emoji_picking = true;
        let grid = app.emoji_rows().len().div_ceil(crate::app::EMOJI_COLS);
        // the line over the grid, the grid, the two-row footer, two of border, and the ceiling at 80x20
        // is twelve.
        let want = (grid + 5).min(12) - 1;
        assert_eq!(
            box_rows(&frame_text(&app)),
            want,
            "the grid is its own height, not the pane's"
        );
    }

    // The reactions box says `reactions` once: the border and the head both said it, and the copy
    // with the count is the one that is kept (review-log 555), in the border (review-log 712).
    #[test]
    fn the_reactions_box_says_its_name_once() {
        let mut app = crate::fixture::app();
        app.reactions_open = true;
        app.reactions_asked = true;
        app.reactions_detail = vec![("tada".to_string(), vec!["U1".to_string()])];
        let frame = frame_text(&app);
        let top = frame.lines().find(|l| l.contains('\u{250c}')).unwrap_or("");
        assert!(
            top.contains(" reactions · 1 "),
            "the border counts what is there: {:?}",
            top
        );
        assert_eq!(frame.matches("reactions").count(), 1, "{}", frame);
    }

    // The reaction detail is a small box when the message has one reaction: the rows decide the
    // height, up to 7.1's ceiling (review-log 342).
    // The reaction detail names its way out at every size, including the smallest box the frame
    // uses (review-log 631).
    // At 24x14 the attach picker's head read ` pick a file · …`: a separator with nothing after
    // it (review-log 632).
    // At 24x14 the search footer read `\u{23ce} search \u00b7 esc canc\u2026`, a way out cut mid-word
    // (review-log 637).
    #[test]
    fn the_search_footer_keeps_the_way_out_whole() {
        assert_eq!(
            search_hint(60),
            " \u{23ce} search \u{00b7} tab messages or files \u{00b7} esc cancel"
        );
        assert_eq!(search_hint(30), " \u{23ce} search \u{00b7} esc cancel");
        assert_eq!(search_hint(21), " \u{23ce} search \u{00b7} esc");
        assert_eq!(search_hint(12), " esc cancel");
        assert!(search_hint(6).contains('\u{2026}'));
        for width in [60usize, 30, 21, 12, 6] {
            let line = search_hint(width);
            assert!(
                crate::text::width(&line) <= width,
                "{:?} fits {}",
                line,
                width
            );
        }
    }

    #[test]
    fn the_attach_head_keeps_its_words() {
        assert_eq!(
            pick_head("/Users/a/crates", 40),
            " pick a file · /Users/a/crates"
        );
        assert_eq!(pick_head("/Users/a/crates", 16), " pick a file");
        assert!(pick_head("/Users/a", 8).contains('…'));
        for width in [40usize, 20, 16, 12, 8] {
            let line = pick_head("/Users/a/crates", width);
            assert!(
                crate::text::width(&line) <= width,
                "{:?} fits {}",
                line,
                width
            );
        }
    }

    // 10.21: the file list draws its rows, its size, and its way out at both sizes (review-log 641).
    #[test]
    fn the_files_pane_draws_its_rows() {
        let mut app = crate::fixture::app();
        app.files_open = true;
        app.files_asked = true;
        app.files = vec![
            crate::app::ChannelFile {
                id: "F1".into(),
                name: "deck-final.pdf".into(),
                bytes: 2_457_600,
                user_id: "U1".into(),
                created: 1_766_001_400,
                permalink: "https://example.invalid/deck".into(),
            },
            crate::app::ChannelFile {
                id: "F2".into(),
                name: "budget.xlsx".into(),
                bytes: 90_112,
                user_id: String::new(),
                created: 0,
                permalink: String::new(),
            },
        ];
        let wide = frame_text_at(&app, 80, 24);
        assert!(wide.contains("deck-final.pdf"), "{wide}");
        assert!(wide.contains("2.3 MB"), "the size is on the row: {wide}");
        assert!(wide.contains("esc closes"), "the way out: {wide}");
        assert!(wide.contains("end of the list"), "no cursor left: {wide}");
        let narrow = frame_text_at(&app, 24, 14);
        assert!(narrow.contains("esc close"), "{narrow}");
        for line in narrow.lines() {
            assert!(
                crate::text::width(line) <= 24,
                "a row is wider than the box: {:?}",
                line
            );
        }
    }

    #[test]
    fn the_reaction_detail_names_its_way_out() {
        let mut app = crate::fixture::app();
        app.reactions_open = true;
        app.reactions_asked = true;
        app.reactions_detail = vec![
            ("tada".to_string(), vec!["U1".to_string(), "U2".to_string()]),
            ("heart".to_string(), vec!["U3".to_string()]),
            ("eyes".to_string(), vec![]),
        ];
        for (w, h) in [(40u16, 16u16), (24, 14)] {
            let frame = frame_text_at(&app, w, h);
            assert!(
                frame.contains("esc closes"),
                "{}x{} names the way out:\n{}",
                w,
                h,
                frame
            );
        }
    }

    #[test]
    fn the_reaction_detail_box_is_as_tall_as_its_rows() {
        fn box_rows(frame: &str) -> usize {
            let top = frame
                .lines()
                .position(|l| l.contains('\u{250c}'))
                .unwrap_or(0);
            let bottom = frame
                .lines()
                .position(|l| l.contains('\u{2514}'))
                .unwrap_or(0);
            bottom - top
        }
        let mut app = crate::fixture::app();
        app.reactions_open = true;
        app.reactions_asked = true;
        app.reactions_detail = vec![("tada".to_string(), vec!["U1".to_string()])];
        let short = box_rows(&frame_text(&app));
        app.reactions_detail = (0..3)
            .map(|i| (format!("e{}", i), vec!["U1".to_string()]))
            .collect();
        let tall = box_rows(&frame_text(&app));
        assert_eq!(
            short, 4,
            "one reaction is a five-row box: two rows, footer, two of border"
        );
        assert_eq!(tall, 8, "three reactions are four rows taller");
    }

    // A page behind the end of the member list says so and names the key that fetches it: a boundary
    // nobody can see is the same silence as stopping at 200 (review-log 341).
    #[test]
    fn a_page_behind_the_member_list_says_so() {
        let mut app = crate::fixture::app();
        app.info_open = true;
        app.members_open = true;
        app.members = vec!["U1".to_string(), "U2".to_string()];
        app.members_next = Some("abc".to_string());
        let frame = frame_text(&app);
        let row = frame
            .lines()
            .find(|l| l.contains("more members"))
            .unwrap_or_default()
            .to_string();
        assert!(
            row.contains("j loads them"),
            "the row names the key: {:?}",
            row
        );
        app.members_next = None;
        let frame = frame_text(&app);
        assert!(
            !frame.contains("more members"),
            "and the last page says nothing:\n{}",
            frame
        );
    }

    // 10.8's chips: the recognised filters come out of the query, and a word that is not one of
    // the forms stays in the query and gets no chip (review-log 572).
    #[test]
    fn the_answer_key_line_names_tab_as_the_filter_key() {
        let wide = search_answer_hint("messages", false, 90);
        assert!(wide.contains("tab filters"), "{}", wide);
        // The way back to the box is the first thing to go, not the key that changes the answer.
        let mid = search_answer_hint("messages", false, 44);
        assert!(mid.contains("tab filters"), "{}", mid);
        assert!(!mid.contains("ctrl+f"), "{}", mid);
        let narrow = search_answer_hint("messages", false, 30);
        assert!(narrow.contains("esc close"), "{}", narrow);
        assert!(!narrow.contains("tab filters"), "{}", narrow);
    }

    #[test]
    fn the_answer_list_follows_its_cursor() {
        assert_eq!(window_top(0, 5), 0, "the first rows need no offset");
        assert_eq!(
            window_top(4, 5),
            0,
            "the last visible row still shows the top"
        );
        assert_eq!(window_top(5, 5), 1, "one past the bottom scrolls by one");
        assert_eq!(window_top(9, 5), 5, "the selection stays on the last row");
        assert_eq!(window_top(3, 0), 0, "a pane with no room has no offset");
    }

    #[test]
    fn the_head_says_searching_while_an_ask_is_out() {
        assert_eq!(
            search_head_right("messages", 7, true),
            " messages \u{00b7} \u{27f3} ",
            "an ask in flight does not show the old count"
        );
        assert_eq!(
            search_head_right("messages", 7, false),
            " messages \u{00b7} 7 found "
        );
    }

    #[test]
    fn the_previous_answer_is_dimmed_while_an_ask_is_out() {
        assert_eq!(search_ink(true).fg, Some(palette::dim()));
        assert_eq!(search_ink(false).fg, Some(palette::text()));
    }

    // The row was called `history per channel` and set the page size; the old key is still read so
    // a value already in `ui_state` survives the rename (review-log 590).
    // 10.15 draws `● active` in the presence row (review-log 596).
    #[test]
    fn the_presence_row_carries_its_mark() {
        let mut app = crate::fixture::app();
        app.own_presence = "active".to_string();
        let row = app
            .settings()
            .into_iter()
            .find(|s| s.label == "presence")
            .expect("the row is there");
        assert_eq!(row.value, "\u{25cf} active");
        app.own_presence = "away".to_string();
        let row = app
            .settings()
            .into_iter()
            .find(|s| s.label == "presence")
            .expect("the row is there");
        assert_eq!(row.value, "\u{25cb} away");
    }

    // 10.15's about row names the client, the protocol and the sidecar, and only what it knows
    // (review-log 595).
    #[test]
    fn the_about_row_names_all_three_when_it_can() {
        let mut app = crate::fixture::app();
        assert_eq!(app.about_line(), env!("CARGO_PKG_VERSION"));
        app.protocol = 1;
        app.sidecar_version = "0.1.0".to_string();
        assert_eq!(
            app.about_line(),
            format!(
                "{} \u{00b7} protocol 1 \u{00b7} sidecar 0.1.0",
                env!("CARGO_PKG_VERSION")
            )
        );
    }

    // 219: the thread pane is 45% of the main width until somebody changes it (review-log 592).
    #[test]
    fn the_thread_pane_defaults_to_the_specs_width() {
        let app = crate::fixture::app();
        assert_eq!(app.thread_pct(), 45, "45% until somebody changes it");
    }

    #[test]
    fn the_old_history_key_is_still_read() {
        let mut app = crate::fixture::app();
        app.ui.set_i64("history per channel", 200);
        assert_eq!(
            app.history_page(),
            200,
            "a page size stored under the old name still counts"
        );
        app.ui.set_i64("history page", 100);
        assert_eq!(app.history_page(), 100, "the new name wins");
    }

    // 10.15 lists the groups in one order, with `timestamps` under `appearance`. slack's own switches are
    // not in its list and stay where 374 put them, under the account (review-log 743).
    #[test]
    fn the_settings_groups_are_in_the_specs_order() {
        let mut app = crate::fixture::app();
        app.prefs = vec![("notifications.thread_replies".to_string(), true)];
        let mut heads: Vec<&str> = app.settings().iter().map(|s| s.group).collect();
        heads.dedup();
        assert_eq!(
            heads,
            [
                "account",
                "slack notifications",
                "notifications",
                "appearance",
                "reading",
                "files",
                "session",
                "about",
            ]
        );
        let stamps = app
            .settings()
            .into_iter()
            .find(|s| s.label == "timestamps")
            .expect("the row is there");
        assert_eq!(stamps.group, "appearance");
    }

    // Two blocks with one heading reads as one block that lost its place (review-log 588).
    #[test]
    fn no_two_settings_groups_share_a_name() {
        let mut app = crate::fixture::app();
        app.prefs = vec![("notifications.thread_replies".to_string(), true)];
        let rows = app.settings();
        let mut seen: Vec<&str> = Vec::new();
        for r in &rows {
            if !seen.contains(&r.group) {
                seen.push(r.group);
            }
        }
        let mut unique = seen.clone();
        unique.sort_unstable();
        unique.dedup();
        assert_eq!(
            seen.len(),
            unique.len(),
            "a heading appears twice: {:?}",
            seen
        );
    }

    #[test]
    fn a_thread_typing_hint_names_who_is_typing() {
        let mut app = crate::fixture::app();
        assert!(app.thread_typing_hint().is_none(), "nobody is typing");
        app.thread_typing = vec![("U1".to_string(), "alice".to_string())];
        assert_eq!(
            app.thread_typing_hint().as_deref(),
            Some("alice is typing\u{2026}")
        );
        assert!(
            app.typing_hint().is_none(),
            "and the channel hint stays empty"
        );
    }

    #[test]
    fn the_status_line_says_dnd_while_a_snooze_is_on() {
        assert_eq!(dnd_status(true), " \u{00b7} \u{25cc} dnd");
        assert_eq!(dnd_status(false), "");
    }

    #[test]
    fn the_files_answer_names_what_was_asked() {
        assert_eq!(
            files_empty_note("deploy"),
            "  no files match \"deploy\". esc closes this."
        );
        assert_eq!(files_empty_note("  "), "  no files. esc closes this.");
    }

    #[test]
    fn an_ask_in_flight_says_searching() {
        let note = search_empty_note("  no results for \"x\".".to_string(), true, 40);
        assert!(note.contains("searching"), "{}", note);
        assert!(!note.contains("no results"), "{}", note);
        let done = search_empty_note("  no results for \"x\".".to_string(), false, 40);
        assert!(done.contains("no results"), "{}", done);
    }

    #[test]
    fn the_search_chips_are_the_filters_in_the_query() {
        assert_eq!(
            search_chips("deploy in:#general from:@alice before:2026-12-01"),
            vec!["in:#general", "from:@alice", "before:2026-12-01"]
        );
        assert!(
            search_chips("deploy green").is_empty(),
            "no filter, no chip"
        );
        assert!(
            search_chips("in:").is_empty(),
            "a prefix with nothing after it is not a filter"
        );
    }

    // The two local kinds filter the directory the client holds - people by name, channels by
    // name, with the same fuzzy rule the switcher uses - because Slack has no search for either
    // (review-log 569).
    #[test]
    fn the_local_search_kinds_filter_the_directory() {
        let mut app = crate::fixture::app();
        // The fixture's names arrive with a people reply at run time, so the test puts three in.
        app.names = vec![
            ("U1".to_string(), "Alice Mehta".to_string()),
            ("U2".to_string(), "Bob Chen".to_string()),
            ("U3".to_string(), "Carol Diaz".to_string()),
        ];
        app.search_query = "al".to_string();
        let people = app.people_hits();
        assert!(
            people.iter().any(|(_, n)| n.contains("Alice")),
            "{:?}",
            people
        );
        assert!(
            people.len() <= app.names.len(),
            "it is a filter over what is loaded, not a request"
        );
        app.search_kind = "people".to_string();
        assert_eq!(
            app.search_count(),
            people.len() as u64,
            "the head counts what is drawn"
        );
        // `gnrl` finds `general`: the subsequence rule the channel switcher uses.
        app.search_query = "gnrl".to_string();
        app.search_kind = "channels".to_string();
        let channels = app.channel_hits();
        assert!(
            channels.iter().any(|(_, n)| n == "general"),
            "{:?}",
            channels
        );
    }

    // people and channels ask nobody, so `tab` onto them leaves nothing to wait for: the head counts, and
    // enter opens the row (10.8, review-log 745).
    #[test]
    fn a_local_kind_never_says_it_is_searching() {
        use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
        let press = |app: &mut App, code: KeyCode| {
            crate::keymap::handle(app, KeyEvent::new(code, KeyModifiers::NONE))
        };
        let mut app = crate::fixture::app();
        app.names = vec![("U1".to_string(), "Alice Mehta".to_string())];
        app.search_open = true;
        app.search_query = "alice".to_string();
        app.search_kind = "files".to_string();
        press(&mut app, KeyCode::Tab);
        let frame = frame_text(&app);
        assert!(frame.contains(" people \u{b7} 1 found "), "{frame}");
        assert!(!frame.contains('\u{27f3}'), "{frame}");
        assert_eq!(
            press(&mut app, KeyCode::Enter),
            crate::keymap::Action::Person("U1".to_string())
        );
        // the same from the line the query is typed on.
        app.search_kind = "channels".to_string();
        app.search_query = "general".to_string();
        app.searching = true;
        press(&mut app, KeyCode::Enter);
        let frame = frame_text(&app);
        assert!(frame.contains(" channels \u{b7} 1 found "), "{frame}");
        // a kind slack is asked for still waits.
        press(&mut app, KeyCode::Tab);
        let frame = frame_text(&app);
        assert!(frame.contains(" messages \u{b7} \u{27f3} "), "{frame}");
    }

    // 4.3's marks on a hit, and a dm by its person and not by the id slack names it with (review-log
    // 745).
    #[test]
    fn a_hit_has_the_mark_of_the_place_it_is_from() {
        let mut app = crate::fixture::app();
        app.search_open = true;
        app.search_hits = [
            ("C1", "pxl"),
            ("C4", "leadership"),
            ("D1", "U07ABCDEF"),
            ("G1", "mpdm-ada--bob-1"),
            ("C9", "elsewhere"),
        ]
        .into_iter()
        .map(|(id, name)| crate::app::SearchHit {
            channel_id: id.to_string(),
            channel_name: name.to_string(),
            user_id: Some("bob".to_string()),
            ts: "1766700000.000100".to_string(),
            text: "shipped".to_string(),
        })
        .collect();
        let frame = frame_text(&app);
        for want in [
            " #pxl ",
            " \u{2317}leadership ",
            " @alice ",
            " \u{229e}design team ",
            " #elsewhere ",
        ] {
            assert!(frame.contains(want), "{want:?}:\n{frame}");
        }
        assert!(!frame.contains("U07ABCDEF"), "{frame}");
    }

    // 6: `no results` is in the centre of the pane, for each kind and under the chips too. at 80x20 the
    // pane is rows 1 to 15, so the middle one is 8, as in the empty channel (review-log 741, 745).
    #[test]
    fn a_search_with_no_rows_says_so_in_the_middle() {
        let mut app = crate::fixture::app();
        app.search_open = true;
        for (kind, query, want) in [
            ("messages", "zzzz", "no results for \"zzzz\""),
            ("messages", "zzzz in:#pxl", "no results for \"zzzz in:#pxl\""),
            ("files", "zzzz", "no files match \"zzzz\""),
            ("people", "zzzz", "no people match \"zzzz\""),
            ("channels", "zzzz", "no channels match \"zzzz\""),
        ] {
            app.search_kind = kind.to_string();
            app.search_query = query.to_string();
            let frame = frame_text(&app);
            let at = frame.lines().position(|l| l.contains(want));
            assert_eq!(at, Some(8), "{kind} {query}:\n{frame}");
        }
    }

    // The pane's last row is its key line, where every other pane keeps its keys (10.8, review-log
    // 568). The box it replaced sized itself to its rows; a pane does not.
    #[test]
    fn the_search_pane_keeps_its_last_row_for_the_keys() {
        let mut app = crate::fixture::app();
        app.search_open = true;
        app.search_total = 1;
        app.search_hits = vec![crate::app::SearchHit {
            channel_id: "C1".to_string(),
            channel_name: "pxl".to_string(),
            user_id: Some("U2".to_string()),
            ts: "1766700000.000100".to_string(),
            text: "rollback policy".to_string(),
        }];
        let frame = frame_text(&app);
        let foot = frame
            .lines()
            .find(|l| l.contains("esc close"))
            .unwrap_or_else(|| panic!("the key line is on the screen:\n{}", frame));
        assert!(
            foot.contains("open"),
            "and it names what the row does: {:?}",
            foot
        );
        // Four hits still leave the key line its row: the pane does not grow with its rows.
        app.search_hits = (0..4)
            .map(|i| crate::app::SearchHit {
                channel_id: "C1".to_string(),
                channel_name: "pxl".to_string(),
                user_id: Some("U2".to_string()),
                ts: format!("176670000{}.00010{}", i, i),
                text: "rollback policy".to_string(),
            })
            .collect();
        let frame = frame_text(&app);
        assert!(
            frame.lines().any(|l| l.contains("esc close")),
            "the key line survives four hits:\n{}",
            frame
        );
    }

    // Below 40 columns of window the header drops the topic: the name and the counts are what
    // the row is for, and a topic cut to `ship it fr…` tells nobody anything (ui-spec 5.2
    // rule 5).
    #[test]
    fn a_narrow_header_drops_the_topic() {
        let mut app = crate::fixture::app();
        app.open_channel = Some(0);
        app.head_topic = "ship it friday".to_string();
        let narrow = frame_text_at(&app, 39, 12);
        let head = narrow.lines().next().unwrap_or_default().to_string();
        assert!(head.contains("#"), "the name is there: {:?}", head);
        assert!(
            !head.contains("ship it"),
            "and the topic is not: {:?}",
            head
        );
        let wide = frame_text_at(&app, 80, 20);
        assert!(
            wide.lines().next().unwrap_or_default().contains("ship it"),
            "the topic is back at 80 columns"
        );
    }

    // Below 40 columns the composer is one line with a `\u{21b5}` marker and no key help: the
    // help is the first thing that can go, and a window this small has messages to spend the
    // line on instead (ui-spec 5.2 rule 5).
    #[test]
    fn a_narrow_composer_is_one_line_with_a_marker() {
        let mut app = crate::fixture::app();
        app.open_channel = Some(0);
        app.composer_focus = true;
        let frame = frame_text_at(&app, 30, 12);
        assert!(
            !frame.contains("\u{23ce} send"),
            "the key help is gone:\n{}",
            frame
        );
        let composer = frame
            .lines()
            .find(|l| l.contains("Message #"))
            .unwrap_or_default()
            .to_string();
        assert!(
            composer.contains('\u{21b5}'),
            "the marker is there: {:?}",
            composer
        );
        // At 80 columns the help is back, because there is room for it.
        let wide = frame_text_at(&app, 80, 20);
        assert!(
            wide.contains("\u{23ce} send"),
            "the help is back at 80 columns"
        );
    }

    // A deleted message says so in place, and its words are not drawn: the sidecar withholds
    // them, and a row that still showed them would undo that (ui-spec 8.3, review-log 94).
    #[test]
    fn a_deleted_message_says_so_and_not_its_words() {
        let mut app = crate::fixture::app();
        let mut m = oblak_store::Message::text("C1", "1766700000.000100", "U1", "secret words");
        m.is_deleted = true;
        m.reactions = vec![oblak_store::Reaction {
            name: "tada".to_string(),
            count: 2,
            mine: false,
            maybe_mine: false,
            cut: false,
        }];
        app.set_messages(vec![m]);
        let frame = frame_text(&app);
        let row = frame
            .lines()
            .find(|l| l.contains("deleted"))
            .unwrap_or_default()
            .to_string();
        assert!(
            row.contains("this message was deleted"),
            "the row says so: {:?}",
            row
        );
        assert!(
            !frame.contains("secret words"),
            "and its words are gone:\n{}",
            frame
        );
        assert!(
            !frame.contains(":tada:2"),
            "a reaction on a deleted row is not drawn either:\n{}",
            frame
        );
    }

    // An edited message says so after its words, because a message that changed under someone
    // is a different claim from the one they read.
    #[test]
    fn an_edited_message_says_edited() {
        let mut app = crate::fixture::app();
        let mut m = oblak_store::Message::text("C1", "1766700000.000100", "U1", "the first draft");
        m.edited_ts = Some("1766700060.000000".to_string());
        app.set_messages(vec![m]);
        let frame = frame_text(&app);
        let row = frame
            .lines()
            .find(|l| l.contains("the first draft"))
            .unwrap_or_default()
            .to_string();
        assert!(row.contains("(edited)"), "the row says edited: {:?}", row);
    }

    // The file line carries the size, because `20480` on a row says nothing at a glance
    // and the spec's file line carries the size (10.7). A file the sidecar sent no size
    // for draws nothing rather than `0 B`, which would claim an empty file.
    #[test]
    fn a_file_row_carries_its_size() {
        let mut app = crate::fixture::app();
        app.set_messages(vec![oblak_store::Message {
            files: vec![
                oblak_store::FileRef {
                    id: "F1".into(),
                    name: "screen.png".into(),
                    size: 20480,
                    mimetype: "image/png".into(),
                    ..Default::default()
                },
                oblak_store::FileRef {
                    id: "F2".into(),
                    name: "unsized.txt".into(),
                    ..Default::default()
                },
            ],
            ..oblak_store::Message::text("C1", "1766000000.000100", "U1", "look")
        }]);
        let frame = frame_text(&app);
        let sized = frame
            .lines()
            .find(|l| l.contains("screen.png"))
            .unwrap_or_default()
            .to_string();
        assert!(
            sized.contains("20 KB"),
            "the size is on the row: {:?}",
            sized
        );
        let unsized_row = frame
            .lines()
            .find(|l| l.contains("unsized.txt"))
            .unwrap_or_default()
            .to_string();
        assert!(
            !unsized_row.contains("0 B"),
            "no size says nothing: {:?}",
            unsized_row
        );
    }

    // The sidebar heading is the team and, beside it, who this workspace is signed in as.
    // Without a name it is the team alone: a separator with nothing behind it promises a
    // value the screen does not have.
    #[test]
    fn the_sidebar_names_the_account() {
        let mut app = crate::fixture::app();
        app.team = "hackclub".to_string();
        app.me = None;
        let frame = frame_text(&app);
        let heading = frame.lines().next().unwrap_or_default().to_string();
        assert!(
            heading.contains("hackclub"),
            "the team is there: {:?}",
            heading
        );
        assert!(
            !heading.contains("·"),
            "and no separator with nothing behind it: {:?}",
            heading
        );
        app.me = Some("aarav".to_string());
        let frame = frame_text(&app);
        // The heading is the frame's first row, and the row itself is what is checked: a
        // message in the fixture mentions `@aarav`, so searching the whole frame passes with
        // the heading untouched.
        let heading = frame.lines().next().unwrap_or_default().to_string();
        assert!(
            heading.contains("aarav"),
            "the account is named: {:?}",
            heading
        );
        assert!(!heading.contains("aar…"), "and not cut: {:?}", heading);
    }

    // The search line says which kind the search will run under, because `tab` changes it
    // before anything is sent and the pane names the kind only once results land.
    #[test]
    fn the_search_line_says_which_kind() {
        let mut app = crate::fixture::app();
        app.searching = true;
        app.search_query = "deploy".to_string();
        app.search_kind = "messages".to_string();
        let frame = frame_text(&app);
        assert!(
            frame.lines().any(|l| l.contains("messages ▾")),
            "the kind is on the line:\n{}",
            frame
        );
        app.search_kind = "files".to_string();
        let frame = frame_text(&app);
        assert!(
            frame.lines().any(|l| l.contains("files ▾")),
            "and it changes with the kind:\n{}",
            frame
        );
    }

    // The files kind draws file rows: the name and the size, which is what a file row
    // promises, and not a message row with blanks where the author and the channel go.
    #[test]
    fn a_files_answer_draws_the_files() {
        let mut app = crate::fixture::app();
        app.search_open = true;
        app.search_kind = "files".to_string();
        app.search_total = 1;
        app.file_hits = vec![crate::app::FileHit {
            id: "F1".into(),
            name: "runbook.pdf".into(),
            bytes: 412000,
        }];
        let frame = frame_text(&app);
        let row = frame
            .lines()
            .find(|l| l.contains("runbook.pdf"))
            .unwrap_or_default()
            .to_string();
        assert!(
            row.contains("402 KB") || row.contains("403 KB"),
            "the size is on the row: {:?}",
            row
        );
        assert!(
            !frame.contains("nothing matched"),
            "and it is not called empty:\n{}",
            frame
        );
    }

    // The answer's key line names the keys the box answers and never named: enter, and j/k.
    // The word on enter follows the kind, and an empty answer does not promise a row
    // (review-log 416).
    #[test]
    fn the_search_answer_names_its_keys() {
        let mut app = crate::fixture::app();
        app.search_open = true;
        app.search_kind = "messages".to_string();
        app.search_total = 12;
        app.search_hits = vec![crate::app::SearchHit {
            channel_id: "C1".into(),
            channel_name: "general".into(),
            user_id: Some("U1".into()),
            ts: "1766000000.000100".into(),
            text: "the deploy is green".into(),
        }];
        let frame = frame_text(&app);
        let hint = frame
            .lines()
            .find(|l| l.contains("j/k move"))
            .unwrap_or_default()
            .to_string();
        assert!(hint.contains("\u{23ce} open"), "{:?}", hint);
        assert!(hint.contains("esc close"), "{:?}", hint);
        app.search_kind = "files".to_string();
        app.file_hits = vec![crate::app::FileHit {
            id: "F1".into(),
            name: "runbook.pdf".into(),
            bytes: 1,
        }];
        let frame = frame_text(&app);
        let hint = frame
            .lines()
            .find(|l| l.contains("j/k move"))
            .unwrap_or_default()
            .to_string();
        assert!(hint.contains("\u{23ce} save"), "{:?}", hint);
        assert!(!hint.contains("\u{23ce} open"), "{:?}", hint);
        // Nothing to open: the line drops enter rather than promising a row.
        app.file_hits.clear();
        let frame = frame_text(&app);
        assert!(
            !frame.lines().any(|l| l.contains("\u{23ce} save")),
            "an empty answer does not say save:\n{}",
            frame
        );
    }

    // 10.6: the header says `react` or `insert`, because enter does one thing in each mode and
    // the title named neither (review-log 417).
    // At 24x14 the overlay's own title read ` react \u{00b7} :thumbs` (review-log 628).
    #[test]
    fn the_emoji_title_fits_the_box() {
        let mut app = crate::fixture::app();
        app.reacting = true;
        let full = emoji_title(&app, 80);
        assert!(full.starts_with(" emoji \u{00b7} react"), "{:?}", full);
        let narrow = emoji_title(&app, 22);
        assert!(narrow.starts_with(" react \u{00b7} :"), "{:?}", narrow);
        assert!(!narrow.contains('\u{2026}'), "{:?}", narrow);
        // A shortcode cut in half names a different emoji, so the mode stands alone below this.
        // 16 is the inner width the 24x14 box gives (proved by the frame).
        assert_eq!(emoji_title(&app, 16), " react");
        assert_eq!(emoji_title(&app, 10), " react");
        assert!(emoji_title(&app, 5).contains('\u{2026}'));
        for width in [80usize, 22, 12, 10, 5] {
            let line = emoji_title(&app, width);
            assert!(
                crate::text::width(&line) <= width,
                "{:?} fits {}",
                line,
                width
            );
        }
    }

    // 10.6: the title has the shortcode under the cursor, and a workspace's own emoji is spelled with
    // one colon at each end like the others (review-log 747).
    #[test]
    fn the_emoji_title_spells_a_custom_emoji_once() {
        let mut app = crate::fixture::app();
        app.custom_emoji = vec![("shipit".to_string(), "https://x/s.png".to_string())];
        app.emoji_query = "shipit".to_string();
        app.reacting = true;
        assert_eq!(
            emoji_title(&app, 80),
            " emoji \u{00b7} react \u{00b7} :shipit:"
        );
        assert_eq!(emoji_title(&app, 20), " react \u{00b7} :shipit:");
    }

    #[test]
    fn the_emoji_overlay_says_which_mode_it_is_in() {
        let mut app = crate::fixture::app();
        app.emoji_picking = true;
        app.reacting = false;
        let frame = frame_text(&app);
        let title = emoji_title(&app, 80);
        assert!(title.contains(" insert "), "{:?}", title);
        assert!(frame.contains(&title), "the head carries it:\n{}", frame);
        app.reacting = true;
        let frame = frame_text(&app);
        let title = emoji_title(&app, 80);
        assert!(title.contains(" react "), "{:?}", title);
        assert!(frame.contains(&title), "and the other mode too:\n{}", frame);
    }

    // The overlay draws what has been typed, and a query that matches nothing says so in the words
    // 10.6 gives it (review-log 418).
    #[test]
    fn the_emoji_overlay_draws_its_query_and_says_when_nothing_matches() {
        let mut app = crate::fixture::app();
        app.emoji_picking = true;
        app.emoji_query = "heart".to_string();
        let frame = frame_text(&app);
        assert!(frame.contains("/ heart"), "the line is drawn:\n{}", frame);
        app.emoji_query = "zzzzz".to_string();
        let frame = frame_text(&app);
        assert!(
            frame.contains("no emoji called \"zzzzz\""),
            "an empty grid says why:\n{}",
            frame
        );
    }

    // The help pane draws the line being typed, counts what the query left, names the key, and
    // says when nothing matches (review-log 419).
    #[test]
    fn the_help_pane_draws_its_query() {
        let mut app = crate::fixture::app();
        app.help_open = true;
        app.help_searching = true;
        app.help_query = "unread".to_string();
        let frame = frame_text(&app);
        assert!(frame.contains("/ unread"), "the line is drawn:\n{}", frame);
        assert!(
            frame.contains("matching"),
            "the head counts what is left:\n{}",
            frame
        );
        app.help_searching = false;
        let frame = frame_text(&app);
        assert!(
            frame.contains("/ searches"),
            "the footer names the key:\n{}",
            frame
        );
        app.help_query = "zzzzz".to_string();
        let frame = frame_text(&app);
        assert!(
            frame.contains("nothing in the keymap matches"),
            "an empty answer says so:\n{}",
            frame
        );
    }

    // The settings list promises only what a row does: the three rows that open a prompt or the
    // picker say `\u{23ce}`, a value that changes in place says `← →`, and a read-only row says nothing
    // (review-log 421, 743).
    #[test]
    fn a_settings_row_promises_only_what_it_does() {
        use crate::app::SettingKind;
        assert_eq!(setting_tail(SettingKind::ReadOnly), "");
        for kind in [
            SettingKind::Status,
            SettingKind::SaveTo,
            SettingKind::Workspaces,
            SettingKind::Diagnostics,
            SettingKind::SignOut,
        ] {
            assert_eq!(setting_tail(kind), "  \u{23ce}", "{:?}", kind);
        }
        for kind in [
            SettingKind::Theme,
            SettingKind::Density,
            SettingKind::Timestamps,
            SettingKind::Pref,
        ] {
            assert_eq!(setting_tail(kind), "  ← →", "{:?}", kind);
        }
        let mut app = crate::fixture::app();
        app.settings_open = true;
        // tall enough for the density row, which is under the notifications now (review-log 743).
        let frame = frame_text_at(&app, 80, 40);
        // `not set` is the empty status's value and the density row cycles where it sits. The row
        // is found by a marker in its own value, and the assertion is that it carries one promise
        // and not the other: the tail sits before the box's own border, so an `ends_with` would be
        // a test of the border.
        let row = |needle: &str| {
            frame
                .lines()
                .find(|l| l.contains(needle))
                .unwrap_or_default()
                .to_string()
        };
        let status = row("not set");
        assert!(status.contains("\u{23ce}"), "{:?}", status);
        assert!(!status.contains("← →"), "and not the arrows: {:?}", status);
        let density = row(" density ");
        assert!(density.contains("comfortable   ← →"), "{:?}", density);
        assert!(
            !density.contains("\u{23ce}"),
            "and not the enter key: {:?}",
            density
        );
    }

    // The channel browser's footer says a page is behind the last row and how much of the list is
    // out of sight: the head said `more below` and nothing said which key fetched it (review-log
    // 422).
    #[test]
    fn the_channel_browser_footer_says_what_is_out_of_sight() {
        let whole = browse_footer(0, 20, 20, false, 80);
        assert!(whole.contains("esc close"), "{:?}", whole);
        assert!(
            !whole.contains("below"),
            "nothing is out of sight: {:?}",
            whole
        );
        let more = browse_footer(0, 20, 20, true, 80);
        assert!(more.contains("j loads more"), "{:?}", more);
        let scrolled = browse_footer(30, 20, 80, false, 80);
        assert!(
            scrolled.contains("30 above") && scrolled.contains("30 below"),
            "{:?}",
            scrolled
        );
        // A narrow box keeps the keys and drops the state: the way out is not the cheapest thing on
        // the line (review-log 597).
        let narrow = browse_footer(30, 20, 80, true, 24);
        assert!(narrow.contains("esc close"), "{:?}", narrow);
        assert!(
            !narrow.contains("loads more"),
            "the state is what gives way: {:?}",
            narrow
        );
        // And the drawn pane carries it, not only the helper.
        let mut app = crate::fixture::app();
        app.browse_open = true;
        app.browse_asked = true;
        app.browse_next = "p2".to_string();
        let frame = frame_text(&app);
        assert!(
            frame.contains("j loads more"),
            "the pane says the key:\n{}",
            frame
        );
    }

    // 1.x: the drafts list lists the half-written messages this device is holding and says which
    // ones are only here, and the head counts the rows under it (review-log 427).
    #[test]
    fn the_drafts_list_names_the_ones_only_on_this_device() {
        let mut app = crate::fixture::app();
        app.drafts_open = true;
        app.cloud_drafts = vec![(
            "D1".to_string(),
            "C1".to_string(),
            "cloud words".to_string(),
        )];
        app.drafts = vec![("C2".to_string(), "half written".to_string())];
        let frame = frame_text(&app);
        assert!(
            frame.contains("cloud words"),
            "the cloud draft is listed:\n{}",
            frame
        );
        assert!(
            frame.contains("half written"),
            "and the local one:\n{}",
            frame
        );
        assert!(
            frame.contains("on this device"),
            "and it says so:\n{}",
            frame
        );
        assert!(
            frame.contains("drafts · 2"),
            "the head counts both:\n{}",
            frame
        );
        // A channel with a cloud draft is listed once: the cloud copy is the one Slack keeps.
        app.drafts = vec![("C1".to_string(), "also here".to_string())];
        assert_eq!(app.draft_rows().len(), 1);
        assert!(!app.draft_rows()[0].local, "the cloud copy wins");
        // An empty local draft is not a draft.
        app.cloud_drafts.clear();
        app.drafts = vec![("C3".to_string(), "   ".to_string())];
        assert!(app.draft_rows().is_empty(), "{:?}", app.draft_rows());
    }

    // 428 gave the grid a key nobody was told about; both footers name it now (review-log 429).
    #[test]
    fn both_emoji_footers_name_the_tone_key() {
        let mut app = crate::fixture::app();
        app.emoji_picking = true;
        let frame = frame_text(&app);
        assert!(
            frame.contains("1-6 tone"),
            "insert mode names it:\n{}",
            frame
        );
        app.emoji_picking = false;
        app.reacting = true;
        let frame = frame_text(&app);
        assert!(frame.contains("1-6 tone"), "and react mode:\n{}", frame);
        assert!(
            frame.contains("unreact"),
            "beside the key it already had:\n{}",
            frame
        );
    }

    // The pins and bookmarks panes counted their rows and never said how much of the list was out of
    // sight, and cut their key line raw in a narrow box (review-log 430).
    #[test]
    fn the_pin_and_bookmark_footers_count_what_is_out_of_sight() {
        let keys = " ⏎ open · j/k move · esc close";
        let whole = list_footer(keys, 0, 20, 20, 80);
        assert!(whole.contains("esc close"), "{:?}", whole);
        assert!(
            !whole.contains("below"),
            "nothing is out of sight: {:?}",
            whole
        );
        let scrolled = list_footer(keys, 30, 20, 80, 80);
        assert!(
            scrolled.contains("30 above") && scrolled.contains("30 below"),
            "{:?}",
            scrolled
        );
        // A narrow box keeps the numbers and drops the keys.
        let narrow = list_footer(keys, 30, 20, 80, 18);
        assert!(!narrow.contains("esc close"), "{:?}", narrow);
        assert!(narrow.contains("above"), "{:?}", narrow);
        // And the drawn panes carry it, not only the helper.
        let mut app = crate::fixture::app();
        app.bookmarks_open = true;
        app.bookmarks_loaded = true;
        app.bookmarks = (0..40)
            .map(|i| crate::app::Bookmark {
                title: format!("bookmark {}", i),
                link: "https://example.invalid/".to_string(),
                kind: String::new(),
            })
            .collect();
        let frame = frame_text(&app);
        assert!(
            frame.contains("below"),
            "the bookmark pane counts:\n{}",
            frame
        );
        app.bookmarks_open = false;
        app.pins_open = true;
        app.pins_loaded = true;
        app.pins = (0..40)
            .map(|i| crate::app::Pin {
                ts: format!("17660000{:02}.000100", i),
                text: format!("pinned {}", i),
                user_id: "U1".to_string(),
            })
            .collect();
        let frame = frame_text(&app);
        assert!(
            frame.contains("below"),
            "and so does the pins pane:\n{}",
            frame
        );
    }

    // The first screen a person meets names the way out: every other screen does, and this one is
    // the one where they do not yet know any keys (review-log 431).
    #[test]
    fn the_first_run_screen_names_the_way_out() {
        let mut app = crate::fixture::app();
        app.team_id = String::new();
        app.rows.clear();
        let frame = frame_text(&app);
        assert!(
            frame.contains("oblak-sidecar.exe login"),
            "the job is named:\n{}",
            frame
        );
        assert!(
            frame.contains("ctrl+q quits"),
            "and the way out:\n{}",
            frame
        );
    }

    // the words are in the middle of the window, and what just happened is said once.
    #[test]
    fn the_first_run_screen_is_centred_and_says_the_status_once() {
        let mut app = crate::fixture::app();
        app.team_id = String::new();
        app.rows.clear();
        app.status = "asked again".into();
        let buf = frame_buffer_at(&app, 80, 20);
        assert_eq!(cells_of(&buf, "asked again").len(), 1);
        let (x, y) = cells_of(&buf, "run: oblak-sidecar.exe login")[0];
        assert!(x >= 10 && y >= 5, "at {x},{y}");
    }

    // A picture in the cache is drawn under the message being read, as blocks, and not
    // when previews are off: the setting reaches the pixels, not only the cache.
    #[test]
    fn a_preview_is_drawn_as_blocks() {
        let mut app = crate::fixture::app();
        app.set_messages(vec![oblak_store::Message {
            files: vec![oblak_store::FileRef {
                id: "F1".to_string(),
                name: "shot.png".to_string(),
                ..Default::default()
            }],
            ..oblak_store::Message::text("C1", "1766000000.000100", "U1", "look")
        }]);
        app.expanded = Some("1766000000.000100".to_string());
        app.ui.set_bool("image previews", true);
        app.previews.put(
            "F1",
            crate::app::PREVIEW_COLS,
            crate::app::PREVIEW_ROWS,
            crate::preview::Preview {
                lines: vec![vec![
                    crate::preview::Cell {
                        top: [255, 0, 0],
                        bottom: [0, 0, 255],
                    };
                    4
                ]],
            },
        );
        let text = frame_text(&app);
        assert!(text.contains("▀"), "the picture is drawn:\n{}", text);
        // Inside the card, not loose under it: a border either side of the blocks.
        let row = text
            .lines()
            .find(|l| l.contains('▀'))
            .expect("the preview row");
        let at = row.find('▀').expect("a block");
        assert!(
            row[..at].contains('\u{2502}'),
            "the preview is inside the box: {}",
            row
        );
        assert!(text.contains("look"), "and the message is still there");
        // Off: the same message draws no blocks at all.
        app.ui.set_bool("image previews", false);
        let off = frame_text(&app);
        assert!(!off.contains("▀"), "no blocks with previews off:\n{}", off);
    }

    // The settings list scrolls: in a window too short for it, the row under the cursor is
    // still drawn and the hint keeps its line. A list that runs off the bottom leaves the
    // cursor on a row nobody can see.
    // At 24x14 the settings box gives 16 columns and every row read `presence   …`: the label took
    // twenty of them and the value got none (review-log 629).
    #[test]
    fn the_settings_label_column_gives_way_to_the_value() {
        assert_eq!(settings_label_width(30, 80), 30);
        assert_eq!(settings_label_width(30, 40), 30);
        assert_eq!(settings_label_width(30, 16), 8);
        assert_eq!(settings_label_width(6, 10), 6);
        for width in [80usize, 40, 24, 16, 10] {
            let label = settings_label_width(30, width);
            assert!(label < width, "{} wide leaves a value column", width);
        }
    }

    #[test]
    fn the_settings_list_keeps_the_cursor_in_view() {
        let mut app = crate::fixture::app();
        app.settings_open = true;
        app.settings_cursor = app.settings().len() - 1;
        let mut term = Terminal::new(TestBackend::new(60, 10)).expect("backend");
        term.draw(|f| draw(f, &app)).expect("draw");
        let buf = term.backend().buffer().clone();
        let mut text = String::new();
        for y in 0..10 {
            for x in 0..60 {
                text.push_str(buf[(x, y)].symbol());
            }
            text.push('\n');
        }
        // The footer is drawn whatever it has room for, and since 598 it always names the way out:
        // the count is what gives way at a narrow width.
        assert!(
            text.contains("esc closes") || text.contains(" above") || text.contains('\u{2026}'),
            "the hint is drawn:\n{}",
            text
        );
        assert!(
            text.contains("oblak"),
            "the last row is on screen:\n{}",
            text
        );
    }

    // Compact density names a run of messages from one person once, and comfortable names
    // every row: the difference is on the screen, not only in the setting.
    #[test]
    fn compact_density_names_a_run_once() {
        let mut app = crate::fixture::app();
        app.set_messages(vec![
            oblak_store::Message::text("C1", "1766000000.000100", "U1", "first thing"),
            oblak_store::Message::text("C1", "1766000060.000100", "U1", "second thing"),
        ]);
        app.names = vec![("U1".to_string(), "alice".to_string())];
        app.ui.set("density", "comfortable");
        let comfortable = frame_text(&app).matches("alice").count();
        app.ui.set("density", "compact");
        let compact_text = frame_text(&app);
        let compact = compact_text.matches("alice").count();
        // Counted as a difference, because the sidebar names a DM's person too and this
        // test is about the message rows.
        assert_eq!(comfortable, compact + 1, "one row stops naming the author");
        assert!(
            compact_text.contains("second thing"),
            "the second message is still there"
        );
    }

    // The theme reaches the pixels, not only the settings row: a frame drawn in the light
    // theme has the light ground behind it, and the dark one has the dark ground. A palette
    // that changed nothing on screen would still pass a test of its own state.
    #[test]
    fn the_theme_reaches_the_pixels() {
        let _turn = crate::palette::test_lock::take();
        let app = crate::fixture::app();
        // Counted rather than probed at one cell: (0, 0) is the rail's heading row, which has a `raised`
        // band of its own since the visual pass, and any single cell can be something else tomorrow. The
        // claim is that the theme's ground is on screen in its own theme and nowhere in the other
        // (review-log 729).
        let count = |ground: ratatui::style::Color| {
            let buf = frame_buffer_at(&app, 200, 60);
            let mut n = 0;
            for y in 0..60u16 {
                for x in 0..200u16 {
                    if buf[(x, y)].bg == ground {
                        n += 1;
                    }
                }
            }
            n
        };
        crate::palette::set_theme("slack dark");
        let dark_has_light = count(crate::palette::LIGHT.ground);
        let dark_has_dark = count(crate::palette::DARK.ground);
        crate::palette::set_theme("slack light");
        let light_has_light = count(crate::palette::LIGHT.ground);
        crate::palette::set_theme("slack dark");
        assert_eq!(dark_has_light, 0, "no cell of a dark frame is the light ground");
        assert!(dark_has_dark > 0, "the dark ground is on screen");
        assert!(light_has_light > 0, "and the light one is, in the light theme");
        assert_ne!(crate::palette::LIGHT.ground, crate::palette::DARK.ground);
    }

    // With motion on, drawing has to turn the clock over: a clock that stands at nought holds a
    // look's scene at nothing for as long as the window is open.
    #[test]
    fn drawing_moves_the_motion_clock() {
        let _turn = crate::palette::test_lock::take();
        crate::palette::set_theme("slack dark");
        let app = crate::fixture::app();
        app.motion.set(true);
        std::thread::sleep(std::time::Duration::from_millis(5));
        ground_of(&app, 0, 0);
        assert!(app.motion.seconds() > 0.0);
    }

    // The search line sits on the theme's ground like the composer it replaces, not on whatever
    // the terminal's own background is.
    #[test]
    fn the_search_line_is_on_the_themes_ground() {
        let _turn = crate::palette::test_lock::take();
        crate::palette::set_theme("slack light");
        let mut app = crate::fixture::app();
        app.searching = true;
        // 80x20: the status line is row 19, and the three rows above it are the composer's.
        for y in 16..19 {
            assert_eq!(ground_of(&app, 79, y), crate::palette::LIGHT.ground);
        }
        crate::palette::set_theme("slack dark");
    }

    // The screens that are a sentence and nothing else have the theme behind the empty part too,
    // the columns where the rail and the sidebar would be included.
    #[test]
    fn the_space_round_a_state_message_is_the_themes() {
        use oblak_protocol::SessionState;
        let _turn = crate::palette::test_lock::take();
        crate::palette::set_theme("slack light");
        let mut app = crate::fixture::app();
        for state in [SessionState::Expired, SessionState::Dead] {
            app.state = state;
            for (x, y) in [(0, 0), (79, 0), (0, 18), (79, 18)] {
                assert_eq!(ground_of(&app, x, y), crate::palette::LIGHT.ground);
            }
        }
        app.state = SessionState::Live;
        app.open_channel = Some(0);
        app.rows[0].member = false;
        // The list is rows 1 to 15 at 80x20, and it is drawn on `panel`.
        for y in [1, 15] {
            assert_eq!(ground_of(&app, 79, y), crate::palette::LIGHT.panel);
        }
        crate::palette::set_theme("slack dark");
    }

    // The four panes that draw their box without `overlay` veil what is round it as well.
    #[test]
    fn the_space_round_a_box_is_the_themes() {
        let _turn = crate::palette::test_lock::take();
        crate::palette::set_theme("slack light");
        let panes: [fn(&mut App); 4] = [
            |a| a.activity_open = true,
            |a| a.drafts_open = true,
            |a| a.bookmarks_open = true,
            |a| a.pins_open = true,
        ];
        for open in panes {
            let mut app = crate::fixture::app();
            open(&mut app);
            let light = crate::palette::LIGHT;
            let veiled = crate::paint::mix(light.panel, light.ground, BEHIND);
            assert_eq!(ground_of(&app, 79, 1), veiled);
        }
        crate::palette::set_theme("slack dark");
    }

    /// the boxes, by name, and what opens each.
    const BOXES: [(&str, fn(&mut App)); 18] = [
        ("settings", |a| a.settings_open = true),
        ("diagnostics", |a| a.diag_open = true),
        ("channel info", |a| a.info_open = true),
        ("workspaces", |a| a.ws_open = true),
        ("help", |a| a.help_open = true),
        ("reactions", |a| a.reactions_open = true),
        ("drafts", |a| a.drafts_open = true),
        ("browse", |a| a.browse_open = true),
        ("files", |a| a.files_open = true),
        ("groups", |a| a.groups_open = true),
        ("activity", |a| a.activity_open = true),
        ("person", |a| a.person_open = true),
        ("switcher", |a| a.switching = true),
        ("bookmarks", |a| a.bookmarks_open = true),
        ("pins", |a| a.pins_open = true),
        ("emoji", |a| a.emoji_picking = true),
        ("react", |a| a.reacting = true),
        ("attach", |a| a.picking = true),
    ];

    // a box is no wider than its cap on a wide window, and its frame and its padding are the one tone
    // its rows are on. the row under the border can be the lit one, so only its ends are asked.
    #[test]
    fn a_box_is_capped_and_one_tone() {
        let _turn = crate::palette::test_lock::take();
        crate::palette::set_theme("slack dark");
        for (name, open) in BOXES {
            let mut app = crate::fixture::app();
            open(&mut app);
            for width in [40, 80, 120] {
                let buf = frame_buffer_at(&app, width, 20);
                let (left, top) = cells_of(&buf, "┌")[0];
                let (right, _) = cells_of(&buf, "┐")[0];
                let cap = match name {
                    "emoji" | "react" => EMOJI_BOX_W,
                    _ => BOX_W,
                };
                assert_eq!(right + 1 - left, cap.min(width * 8 / 10), "{name} {width}");
                if width == 120 {
                    // the number itself and not the constant the code uses: a test that reads the same
                    // constant cannot catch the constant being changed (review-log 702).
                    let want = if matches!(name, "emoji" | "react") { 40 } else { 72 };
                    assert_eq!(right + 1 - left, want, "{name} at 120 columns");
                }
                for x in left..=right {
                    assert_eq!(buf[(x, top)].bg, palette::panel(), "{name} at {x},{top}");
                }
                for x in [left, left + 1, right - 1, right] {
                    assert_eq!(buf[(x, top + 1)].bg, palette::panel(), "{name} at {x}");
                }
            }
        }
    }

    /// a thread of `n` messages, `ROOT` and then `R01` up, with nothing in the list beside it.
    fn a_thread(n: usize) -> App {
        let mut app = crate::fixture::app();
        app.set_messages(Vec::new());
        app.ui.set("timestamps", "clock");
        app.thread_open = true;
        app.thread_root = Some("1766700000.000100".to_string());
        app.thread_messages = (0..n)
            .map(|i| {
                let ts = format!("17667000{:02}.000100", i);
                oblak_store::Message::text("C2", &ts, "U1", &format!("R{:02}", i))
            })
            .collect();
        app.thread_messages[0].text = "ROOT".to_string();
        app
    }

    fn numbered(n: usize) -> String {
        let words: Vec<String> = (0..n).map(|i| format!("w{:03}", i)).collect();
        words.join(" ")
    }

    // every word of a long reply is on the screen, its time on the first line and its reactions
    // under the last, in a pane full of replies with reaction lines of their own.
    #[test]
    fn the_newest_reply_is_read_whole_in_a_full_thread() {
        let mut app = a_thread(30);
        for m in &mut app.thread_messages {
            m.reactions = thumbs();
        }
        app.thread_messages[29].text = numbered(40);
        let time = time_of(&app.thread_messages[29].ts, "clock");
        for width in [80, 140] {
            let frame = frame_text_at(&app, width, 30);
            for word in numbered(40).split(' ') {
                assert!(frame.contains(word), "{word} at {width}:\n{frame}");
            }
            let lines: Vec<&str> = frame.lines().collect();
            let at = |word: &str| {
                let found = lines.iter().position(|l| l.contains(word));
                found.unwrap_or_else(|| panic!("no {word}:\n{frame}"))
            };
            assert!(at("ROOT") < at("w000"), "{frame}");
            assert!(lines[at("w000")].contains(&time), "{frame}");
            assert!(!lines[at("w039")].contains(&time), "{frame}");
            let under = lines[at("w039") + 1];
            assert!(under.contains(&reaction_glyph("thumbsup")), "{frame}");
        }
    }

    // the cursor's reply is in view from its first line, with replies of several lines round it.
    #[test]
    fn the_thread_window_keeps_a_cursor_among_long_replies() {
        let mut app = a_thread(30);
        for (i, m) in app.thread_messages.iter_mut().enumerate().skip(1) {
            m.text = format!("R{:02} {}", i, numbered(30));
        }
        app.focus = Focus::Thread;
        for cursor in 1..30 {
            app.thread_cursor = cursor;
            let frame = frame_text_at(&app, 140, 30);
            let name = format!("R{:02}", cursor);
            let row = frame.lines().find(|l| l.contains(&name));
            let row = row.unwrap_or_default();
            assert!(row.contains("\u{258c} U1"), "{name}:\n{frame}");
        }
    }

    // a long root leaves the replies half the pane, and is whole while the cursor is on it.
    #[test]
    fn a_long_root_gives_way_until_the_cursor_is_on_it() {
        let mut app = a_thread(20);
        app.thread_messages[0].text = numbered(140);
        let frame = frame_text_at(&app, 140, 30);
        assert!(frame.contains("w000"), "{frame}");
        assert!(!frame.contains("w139"), "{frame}");
        assert!(frame.contains("more lines"), "{frame}");
        assert!(frame.contains("R19"), "{frame}");
        app.focus = Focus::Thread;
        app.thread_cursor = 0;
        let frame = frame_text_at(&app, 140, 30);
        assert!(frame.contains("w139"), "{frame}");
    }

    // the line that says replies are waiting is there in a full pane, which is where they wait.
    #[test]
    fn a_full_thread_still_says_new_replies_are_waiting() {
        let mut app = a_thread(40);
        app.new_replies = 2;
        let frame = frame_text_at(&app, 140, 30);
        assert!(frame.contains("2 new replies"), "{frame}");
        assert!(frame.contains("R39"), "{frame}");
    }

    // no line is wider than its room and no letter is lost, in a link longer than a line too.
    #[test]
    fn a_replys_words_are_wrapped_and_never_cut() {
        let link = format!("https://example.invalid/{}", "path/".repeat(12));
        let text = format!("look at {} \u{65e5}\u{672c}\u{8a9e} please", link);
        for first in 2..40 {
            let rest = first + 6;
            let lines = thread_words(&text, first, rest);
            for (i, line) in lines.iter().enumerate() {
                let room = if i == 0 { first } else { rest };
                assert!(crate::text::width(line) <= room, "{first}: {lines:?}");
            }
            assert_eq!(lines.concat().replace(' ', ""), text.replace(' ', ""));
        }
    }

    // the thread withholds a deleted message's words as the list does, and its reactions with them.
    #[test]
    fn a_deleted_reply_says_so_and_not_its_words() {
        let _turn = crate::palette::test_lock::take();
        let mut app = a_thread(3);
        app.thread_messages[1].is_deleted = true;
        app.thread_messages[1].reactions = thumbs();
        let rows = thread_row(&app, 1, 60);
        assert_eq!(rows.len(), 1, "no reaction line: {rows:?}");
        let words = rows[0]
            .spans
            .iter()
            .find(|s| s.content.contains("this message was deleted"));
        assert_eq!(words.expect("it says so").style.fg, Some(palette::faint()));
        let text: String = rows[0].spans.iter().map(|s| s.content.as_ref()).collect();
        assert!(!text.contains("R01"), "{text:?}");
    }

    // `j` reads a message taller than the pane to its end before it moves on, and `k` reads it back:
    // the root and a reply, with every word on the screen at some point.
    #[test]
    fn a_message_taller_than_the_pane_is_read_by_line() {
        use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
        let press = |app: &mut App, c: char| {
            crate::keymap::handle(app, KeyEvent::new(KeyCode::Char(c), KeyModifiers::NONE));
            frame_text_at(app, 140, 30)
        };
        for at in [0, 2] {
            let mut app = a_thread(5);
            app.thread_messages[at].text = numbered(300);
            app.focus = Focus::Thread;
            app.composer_focus = false;
            app.thread_cursor = at;
            let mut frame = frame_text_at(&app, 140, 30);
            assert!(frame.contains("w000"), "{frame}");
            assert!(frame.contains("more lines: j shows them"), "{frame}");
            let mut seen = frame.clone();
            let mut presses = 0;
            while !frame.contains("w299") {
                frame = press(&mut app, 'j');
                seen.push_str(&frame);
                presses += 1;
                assert!(presses < 100, "{frame}");
            }
            for word in numbered(300).split(' ') {
                assert!(seen.contains(word), "{word} was never drawn");
            }
            assert!(!frame.contains("more lines"), "{frame}");
            assert_eq!(app.thread_cursor, at, "still the same message");
            for _ in 0..presses {
                frame = press(&mut app, 'k');
            }
            assert!(frame.contains("w000"), "{frame}");
            assert_eq!(app.thread_cursor, at, "back at its first line");
            for _ in 0..=presses {
                press(&mut app, 'j');
            }
            assert_eq!(app.thread_cursor, at + 1, "and past its end is the next");
        }
    }

    // `k` comes into a long message at its last line, the root and a reply, and `g g` still comes in at
    // the first. two presses between two frames are two messages (review-log 704).
    #[test]
    fn k_enters_a_long_message_at_its_last_line() {
        use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
        let press = |app: &mut App, c: char| {
            crate::keymap::handle(app, KeyEvent::new(KeyCode::Char(c), KeyModifiers::NONE));
        };
        for at in [0, 2] {
            let mut app = a_thread(5);
            app.thread_messages[at].text = numbered(300);
            app.focus = Focus::Thread;
            app.composer_focus = false;
            app.thread_cursor = at + 1;
            frame_text_at(&app, 140, 30);
            press(&mut app, 'k');
            let frame = frame_text_at(&app, 140, 30);
            assert_eq!(app.thread_cursor, at);
            assert!(frame.contains("w299"), "{frame}");
            assert!(!frame.contains("w000"), "{frame}");
            assert!(!frame.contains("more lines"), "{frame}");
            press(&mut app, 'k');
            let frame = frame_text_at(&app, 140, 30);
            assert_eq!(app.thread_cursor, at, "the next one is a line up in it");
            assert!(!frame.contains("w299"), "{frame}");
            press(&mut app, 'g');
            press(&mut app, 'g');
            let frame = frame_text_at(&app, 140, 30);
            assert_eq!(app.thread_cursor, 0);
            let first = if at == 0 { "w000" } else { "ROOT" };
            assert!(frame.contains(first), "{frame}");
        }
        let mut app = a_thread(5);
        app.thread_messages[2].text = numbered(300);
        app.focus = Focus::Thread;
        app.composer_focus = false;
        app.thread_cursor = 3;
        press(&mut app, 'k');
        press(&mut app, 'k');
        assert_eq!(app.thread_cursor, 1);
    }

    // the cursor's row and the way out are both in the box, wherever the cursor is in forty rows.
    #[test]
    fn long_lists_in_boxes_keep_the_cursor_and_the_footer() {
        let id = |i: usize| format!("row-{:02}", i);
        let lists: [(&str, fn(&mut App, usize)); 5] = [
            ("groups", |a, at| {
                a.groups_open = true;
                a.groups_cursor = at;
            }),
            ("files", |a, at| {
                a.files_open = true;
                a.files_cursor = at;
            }),
            ("members", |a, at| {
                a.info_open = true;
                a.members_open = true;
                a.members_cursor = at;
            }),
            ("invite", |a, at| {
                a.info_open = true;
                a.members_open = true;
                a.members.clear();
                a.invite_open = true;
                a.invite_cursor = at;
            }),
            ("browser", |a, at| {
                a.browse_open = true;
                a.browse_cursor = at;
            }),
        ];
        for (name, open) in lists {
            for at in 0..40 {
                let mut app = crate::fixture::app();
                app.groups_asked = true;
                app.files_asked = true;
                app.browse_asked = true;
                app.groups = (0..40).map(|i| (id(i), id(i), String::new())).collect();
                app.members = (0..40).map(id).collect();
                app.directory = (0..40).map(|i| (id(i), id(i))).collect();
                app.files = (0..40)
                    .map(|i| crate::app::ChannelFile {
                        id: id(i),
                        name: id(i),
                        ..Default::default()
                    })
                    .collect();
                app.browse = (0..40)
                    .map(|i| crate::app::BrowseRow {
                        id: id(i),
                        name: id(i),
                        member: true,
                        archived: false,
                        members: 3,
                        topic: String::new(),
                    })
                    .collect();
                // as many facts as the sidecar sends, which is what left the lists no room.
                app.info = (0..9)
                    .map(|i| (format!("fact{}", i), "x".to_string()))
                    .collect();
                open(&mut app, at);
                for (width, height) in [(40, 16), (80, 20), (140, 40)] {
                    let frame = frame_text_at(&app, width, height);
                    let size = format!("{name} {at} at {width}x{height}:\n{frame}");
                    assert!(frame.contains(&id(at)), "{size}");
                    assert!(frame.contains("esc close"), "{size}");
                }
            }
        }
    }

    // the end of the files is said where the end is, and not under a row with more below it.
    #[test]
    fn the_files_box_says_the_end_only_at_the_end() {
        let mut app = crate::fixture::app();
        app.files_open = true;
        app.files_asked = true;
        app.files = (0..40)
            .map(|i| crate::app::ChannelFile {
                name: format!("row-{:02}", i),
                ..Default::default()
            })
            .collect();
        assert!(!frame_text(&app).contains("end of the list"));
        app.files_cursor = 39;
        let frame = frame_text(&app);
        assert!(frame.contains("end of the list"), "{frame}");
        assert!(frame.contains("row-39"), "{frame}");
    }

    // a custom emoji whose name does not fit the narrow grid is its glyph, whole, and one that does
    // fit keeps its name.
    #[test]
    fn a_narrow_emoji_cell_is_a_glyph_and_not_a_cut_name() {
        let mut app = crate::fixture::app();
        app.custom_emoji = vec![
            ("shipit".to_string(), String::new()),
            ("ok".to_string(), String::new()),
        ];
        assert_eq!(emoji_cell_for(&app, ":shipit:", "⌗", 20), " ⌗   ");
        assert_eq!(emoji_cell_for(&app, ":ok:", "⌗", 20), " :ok:");
        assert_eq!(emoji_cell_for(&app, ":shipit:", "⌗", 60), " :shipit:");
    }

    /// forty channels, `room-00` up, and no sidebar rows to be mistaken for a list's.
    fn forty_rooms() -> App {
        let mut app = crate::fixture::app();
        let base = app.rows[0].clone();
        app.sections.clear();
        app.rows = (0..40)
            .map(|i| {
                let mut row = base.clone();
                row.id = format!("C{}", i);
                row.name = format!("room-{:02}", i);
                row
            })
            .collect();
        app
    }

    // the picked row is on the screen wherever the cursor is, in the switcher and in completion.
    #[test]
    fn the_switcher_and_completion_keep_the_cursor_in_view() {
        for cursor in 0..40 {
            let mut app = forty_rooms();
            app.switching = true;
            app.switch_cursor = cursor;
            let picked = format!("\u{258c} #{}", app.rows[app.switch_hits()[cursor]].name);
            for (width, height) in [(40, 16), (80, 20), (140, 40)] {
                let frame = frame_text_at(&app, width, height);
                assert!(frame.contains(&picked), "{picked}:\n{frame}");
                assert!(frame.contains("esc cancel"), "{frame}");
            }
            let mut app = forty_rooms();
            app.completing = Some('#');
            app.complete_cursor = cursor;
            let picked = format!("\u{258c} room-{:02}", cursor);
            let frame = frame_text(&app);
            assert!(frame.contains(&picked), "{picked}:\n{frame}");
        }
    }

    // a workspace's own emoji past the box are scrolled to, their names whole, with the block on
    // the picked one.
    #[test]
    fn the_emoji_grids_keep_the_cursor_in_view() {
        for reacting in [false, true] {
            let mut app = crate::fixture::app();
            app.custom_emoji = (0..60)
                .map(|i| (format!("custom-{:02}", i), String::new()))
                .collect();
            app.reacting = reacting;
            app.emoji_picking = !reacting;
            let rows = app.emoji_rows();
            for cursor in rows.len() - 60..rows.len() {
                app.react_cursor = cursor;
                let frame = frame_text(&app);
                let picked = format!("\u{258c}{}", rows[cursor].0);
                assert!(frame.contains(&picked), "{picked}:\n{frame}");
                assert!(frame.contains("esc cancel"), "{frame}");
            }
        }
    }

    // the picked row is lit to the edge of its box, its list or its pane, and not only as far as its
    // words.
    #[test]
    fn a_picked_row_is_lit_to_the_edge() {
        let _turn = crate::palette::test_lock::take();
        crate::palette::set_theme("slack dark");
        let mut app = forty_rooms();
        app.switching = true;
        let buf = frame_buffer_at(&app, 80, 20);
        let (_, y) = cells_of(&buf, "\u{258c} #room-00")[0];
        let (right, _) = cells_of(&buf, "┐")[0];
        // the column before the border is the box's padding and not the row's.
        assert_eq!(buf[(right - 2, y)].bg, palette::raised());
        assert_eq!(buf[(right - 1, y)].bg, palette::panel());

        let mut app = forty_rooms();
        app.completing = Some('#');
        let buf = frame_buffer_at(&app, 80, 20);
        let (_, y) = cells_of(&buf, "\u{258c} room-00")[0];
        assert_eq!(buf[(79, y)].bg, palette::raised());

        let mut app = forty_rooms();
        app.search_open = true;
        app.search_kind = "channels".to_string();
        let buf = frame_buffer_at(&app, 80, 20);
        let (_, y) = cells_of(&buf, "\u{258c} # room-00")[0];
        assert_eq!(buf[(79, y)].bg, palette::raised());
        assert_eq!(buf[(79, y + 1)].bg, palette::panel());
    }

    // every box leaves the conversation on the screen, and quietens it and the whole sidebar by the
    // same share: the heading above the box's rows and the rows below them too.
    #[test]
    fn every_box_is_over_a_veiled_conversation() {
        let _turn = crate::palette::test_lock::take();
        crate::palette::set_theme("slack dark");
        let veiled = |c| crate::paint::mix(c, palette::ground(), BEHIND);
        for (name, open) in BOXES {
            let mut app = crate::fixture::app();
            open(&mut app);
            let buf = frame_buffer_at(&app, 80, 20);
            let words = cells_of(&buf, "morning all");
            assert_eq!(words.len(), 1, "{name}: the first message is above the box");
            assert_eq!(buf[words[0]].fg, veiled(palette::text()), "{name}: words");
            // 80x20: the sidebar is columns 3 to 20, its heading is row 0 and its last row is 18.
            let team = cells_of(&buf, "hackclub")[0];
            assert_eq!(team.1, 0, "{name}");
            assert_eq!(buf[team].fg, veiled(palette::text()), "{name}: heading");
            assert_eq!(buf[(5, 18)].bg, veiled(palette::panel()), "{name}: foot");
        }
    }

    // the message a reaction is for is still told from the others behind the grid.
    #[test]
    fn the_selected_row_shows_through_the_veil() {
        let _turn = crate::palette::test_lock::take();
        crate::palette::set_theme("slack dark");
        let mut app = crate::fixture::app();
        app.reacting = true;
        app.msg_cursor = 0;
        let buf = frame_buffer_at(&app, 80, 20);
        let row = row_of(&buf, "morning all");
        assert_eq!(
            buf[(79, row)].bg,
            crate::paint::mix(palette::raised(), palette::ground(), BEHIND)
        );
        assert_ne!(buf[(79, row)].bg, buf[(79, row + 1)].bg);
    }

    // the caret is at the end of what is typed, in an empty draft and past the end of the row, and only
    // while the keys go there.
    #[test]
    fn the_composer_keeps_the_end_of_the_line_and_its_caret_in_view() {
        let mut app = crate::fixture::app();
        app.composer_focus = true;
        let row = |app: &App| {
            let frame = frame_text(app);
            let row = frame.lines().find(|l| l.contains("Message #"));
            row.unwrap_or_default().trim_end().to_string()
        };
        assert!(row(&app).ends_with("#general  \u{258f}"), "{:?}", row(&app));
        app.draft = format!("START {}END", "word ".repeat(30));
        assert!(row(&app).ends_with("END\u{258f}"), "{:?}", row(&app));
        assert!(!row(&app).contains("START"), "{:?}", row(&app));
        // the message list has the keys, and then a box over the composer has them.
        app.composer_focus = false;
        assert!(row(&app).ends_with("END"), "{:?}", row(&app));
        app.composer_focus = true;
        app.help_open = true;
        assert!(row(&app).ends_with("END"), "{:?}", row(&app));
    }

    // near the start of a long line the words before the caret are kept, and no row is overrun.
    #[test]
    fn the_composer_shows_what_is_typed_before_a_long_tail() {
        let draft = format!("typed here {}", "tail ".repeat(30));
        let (line, _) = composer_line(&draft, Some(10), None, 40, true);
        assert!(line.starts_with("typed here\u{258f} tail"), "{:?}", line);
        for room in 0..40 {
            for at in [Some(10), None] {
                let (line, _) = composer_line(&draft, at, None, room, true);
                assert!(crate::text::width(&line) <= room, "{room}: {line:?}");
            }
        }
    }

    // the thread names its people as the list does.
    #[test]
    fn the_thread_pane_draws_names_not_ids() {
        let mut app = crate::fixture::app();
        app.names = vec![("U07ABCDEF".to_string(), "alice".to_string())];
        app.set_messages(Vec::new());
        app.thread_open = true;
        app.thread_messages = vec![oblak_store::Message::text(
            "C2",
            "1766700001.000100",
            "U07ABCDEF",
            "ROOT",
        )];
        let frame = frame_text_at(&app, 140, 30);
        let row = frame.lines().find(|l| l.contains("ROOT"));
        assert!(row.unwrap_or_default().contains("alice"), "{}", frame);
        assert!(!frame.contains("U07"), "{}", frame);
    }

    // the words start in one column whoever wrote them, in the list and in the thread, wide and narrow.
    #[test]
    fn message_words_start_in_one_column() {
        let mut app = crate::fixture::app();
        let rows: Vec<oblak_store::Message> = ["bo", "a long name indeed", "\u{65e5}\u{672c}"]
            .iter()
            .enumerate()
            .map(|(i, who)| {
                let ts = format!("176670000{}.000100", i);
                oblak_store::Message::text("C2", &ts, who, "WORDS")
            })
            .collect();
        app.set_messages(rows.clone());
        app.thread_messages = rows;
        for thread in [false, true] {
            app.thread_open = thread;
            for width in [30, 80, 119] {
                let at = cells_of(&frame_buffer_at(&app, width, 20), "WORDS");
                assert_eq!(at.len(), 3, "{width} thread {thread}");
                assert!(at.iter().all(|(x, _)| *x == at[0].0), "{width}: {at:?}");
            }
        }
    }

    /// The row of a frame that has these words on it.
    fn row_of(buf: &ratatui::buffer::Buffer, words: &str) -> u16 {
        (0..buf.area.height)
            .find(|y| {
                (0..buf.area.width)
                    .map(|x| buf[(x, *y)].symbol())
                    .collect::<String>()
                    .contains(words)
            })
            .unwrap_or_else(|| panic!("no row says {:?}", words))
    }

    fn thumbs() -> Vec<oblak_store::Reaction> {
        vec![oblak_store::Reaction {
            name: "thumbsup".to_string(),
            count: 2,
            mine: true,
            maybe_mine: false,
            cut: false,
        }]
    }

    // a selected message is one band to the pane's edge, its reaction line included, in the wide
    // row and in the narrow one, which are measured differently.
    #[test]
    fn the_selected_message_is_lit_to_the_edge() {
        let _turn = crate::palette::test_lock::take();
        let mut app = crate::fixture::app();
        let mut m = oblak_store::Message::text("C1", "1766700001.000100", "U1", "green light");
        m.reactions = thumbs();
        app.set_messages(vec![m]);
        app.msg_cursor = 0;
        for width in [80, 140] {
            let buf = frame_buffer_at(&app, width, 20);
            let row = row_of(&buf, "green light");
            assert_eq!(buf[(width - 1, row)].bg, palette::raised());
            assert_eq!(buf[(width - 1, row + 1)].bg, palette::raised());
        }
    }

    // the open channel's band meets the sidebar's edge.
    #[test]
    fn the_open_channel_is_lit_to_the_edge() {
        let _turn = crate::palette::test_lock::take();
        let mut app = crate::fixture::app();
        app.open_channel = Some(0);
        let buf = frame_buffer_at(&app, 80, 20);
        let row = row_of(&buf, "# pxl");
        let edge = (0..80u16)
            .find(|x| buf[(*x, row)].symbol() == "│")
            .expect("no edge");
        assert_eq!(buf[(edge - 1, row)].bg, palette::raised());
    }

    // the root's band takes in its reaction line and reaches the pane's edge.
    #[test]
    fn the_thread_roots_band_holds_its_reactions() {
        let _turn = crate::palette::test_lock::take();
        let mut app = crate::fixture::app();
        let mut m = oblak_store::Message::text("C1", "1766700002.000100", "U1", "ROOT");
        m.reactions = thumbs();
        app.thread_open = true;
        app.thread_root = Some(m.ts.clone());
        app.thread_messages = vec![m];
        let buf = frame_buffer_at(&app, 140, 30);
        let row = row_of(&buf, "ROOT");
        assert_eq!(buf[(139, row)].bg, palette::raised());
        assert_eq!(buf[(139, row + 1)].bg, palette::raised());
    }

    /// where these words start, every time they are on the frame, top row first.
    fn cells_of(buf: &ratatui::buffer::Buffer, words: &str) -> Vec<(u16, u16)> {
        let mut out = Vec::new();
        for y in 0..buf.area.height {
            for x in 0..buf.area.width {
                let rest: String = (x..buf.area.width).map(|x| buf[(x, y)].symbol()).collect();
                if rest.starts_with(words) {
                    out.push((x, y));
                }
            }
        }
        out
    }

    // 10.3: the unread divider is a `line` rule, and only its word is `accent`.
    #[test]
    fn only_the_word_of_the_unread_divider_is_accent() {
        let _turn = crate::palette::test_lock::take();
        let mut app = crate::fixture::app();
        app.open_channel = Some(0);
        app.rows[0].last_read = "1766700001.000100".to_string();
        app.set_messages(vec![
            oblak_store::Message::text("C1", "1766700001.000100", "U1", "read"),
            oblak_store::Message::text("C1", "1766700002.000100", "U1", "fresh"),
        ]);
        let buf = frame_buffer_at(&app, 80, 20);
        let (x, y) = cells_of(&buf, " new ─")[0];
        assert_eq!(buf[(x + 1, y)].fg, palette::accent());
        assert_eq!(buf[(x + 5, y)].fg, palette::line());
        assert_eq!(buf[(79, y)].fg, palette::line());
    }

    // a system message has the edge when the cursor is on it, and its words stay where they were.
    #[test]
    fn a_selected_system_message_has_the_edge() {
        let _turn = crate::palette::test_lock::take();
        let mut app = crate::fixture::app();
        let mut joined =
            oblak_store::Message::text("C1", "1766700001.000100", "U1", "alice joined");
        joined.is_system = true;
        let after = oblak_store::Message::text("C1", "1766700002.000100", "U1", "hello");
        app.set_messages(vec![joined, after]);
        let mut places = Vec::new();
        for (cursor, mark) in [(0, glyph::FOCUS), (1, " ")] {
            app.msg_cursor = cursor;
            let buf = frame_buffer_at(&app, 80, 20);
            let (x, y) = cells_of(&buf, "alice joined")[0];
            // the list starts in the column after the sidebar's own edge.
            let edge = (0..80u16)
                .find(|x| buf[(*x, y)].symbol() == "│")
                .expect("no edge");
            assert_eq!(buf[(edge + 1, y)].symbol(), mark);
            places.push((x, y));
        }
        assert_eq!(places[0], places[1]);
    }

    // a code span is told from the selected row it is in, on the row and in the text read in full.
    #[test]
    fn a_code_span_shows_on_a_selected_row() {
        let _turn = crate::palette::test_lock::take();
        let mut app = crate::fixture::app();
        app.set_messages(vec![oblak_store::Message::text(
            "C1",
            "1766700001.000100",
            "U1",
            "run `cargo` first",
        )]);
        app.msg_cursor = 0;
        app.expanded = Some("1766700001.000100".to_string());
        let buf = frame_buffer_at(&app, 80, 20);
        let spans = cells_of(&buf, "cargo");
        assert_eq!(spans.len(), 2);
        for at in spans {
            assert_eq!(buf[at].bg, palette::line());
        }
        assert_ne!(palette::line(), palette::raised());
    }

    // the empty channel's note is cut with a mark and not by the pane's edge.
    #[test]
    fn a_long_empty_note_is_cut_with_an_ellipsis() {
        let mut app = crate::fixture::app();
        app.open_channel = Some(0);
        app.rows[0].kind = crate::app::RowKind::Dm;
        app.rows[0].name = "a".repeat(80);
        app.set_messages(Vec::new());
        let buf = frame_buffer_at(&app, 80, 20);
        let row = row_of(&buf, "this is the start");
        assert_eq!(buf[(79, row)].symbol(), "…");
    }

    // 4.2: a channel with something unread is bold with no mention in it, and a read one is not.
    #[test]
    fn an_unread_channel_is_bold_without_a_mention() {
        let mut app = crate::fixture::app();
        app.set_messages(Vec::new());
        let buf = frame_buffer_at(&app, 140, 20);
        let unread = cells_of(&buf, "announcements")[0];
        let read = cells_of(&buf, "leadership")[0];
        assert!(buf[unread].modifier.contains(Modifier::BOLD));
        assert!(!buf[read].modifier.contains(Modifier::BOLD));
    }

    // the expired and dead screens paint behind their words and leave the rest of the row alone.
    #[test]
    fn a_state_screen_paints_behind_its_words_only() {
        let _turn = crate::palette::test_lock::take();
        let app = crate::fixture::app();
        let behind = ratatui::style::Color::Rgb(1, 2, 3);
        let screens: [fn(&mut Frame, Rect, &App); 2] = [draw_expired, draw_dead];
        for screen in screens {
            let mut term = Terminal::new(TestBackend::new(80, 20)).expect("backend");
            term.draw(|f| {
                let area = f.area();
                fill_bare(f.buffer_mut(), area, behind);
                screen(f, area, &app);
            })
            .expect("draw");
            let buf = term.backend().buffer().clone();
            let (x, y) = cells_of(&buf, "ctrl+q quits")[0];
            assert_eq!(buf[(x, y)].bg, palette::ground());
            assert_eq!(buf[(79, y)].bg, behind);
        }
    }

    // the paper is painted or asked for and never both, and changing the look does not change which.
    #[test]
    fn a_looks_paper_is_painted_only_when_it_cannot_be_asked_for() {
        let _turn = crate::palette::test_lock::take();
        let mut app = crate::fixture::app();
        app.state = oblak_protocol::SessionState::Expired;
        for fill in [true, false] {
            app.theme.fill = fill;
            app.theme.coarse = fill;
            app.wear("koi");
            assert_eq!((app.theme.fill, app.theme.coarse), (fill, fill));
            // a scene colours cells too, and this is about the ones nothing else does.
            app.theme.scenery = false;
            let bare = ratatui::style::Color::Reset;
            let wanted = if fill { palette::ground() } else { bare };
            assert_eq!(ground_of(&app, 0, 0), wanted);
        }
        // a built-in palette is painted whatever the flag says.
        app.wear("slack dark");
        assert_eq!(ground_of(&app, 0, 0), crate::palette::DARK.ground);
    }

    /// wear a look with its scene on and check the one box on the frame: it has the look's round corners,
    /// the first and last rows inside it are on the paper, and so is the column of padding, with nothing
    /// drawn in it.
    fn the_box_is_flat_under_a_look(app: &mut App) {
        // no messages, so the only corners on the frame are the box's.
        app.set_messages(Vec::new());
        app.wear("koi");
        // with motion on the first frame of a scene is empty, and would prove nothing.
        app.motion.set(false);
        let buf = frame_buffer_at(app, 80, 20);
        // a title is in the top line, so its left corner is found by the glyph after it too.
        let (left, top) = cells_of(&buf, "╭ ")[0];
        let (right, _) = cells_of(&buf, "╮")[0];
        let (_, bottom) = cells_of(&buf, "╰")[0];
        assert_eq!(buf[(right, bottom)].symbol(), "╯");
        // the first cell of the first row is the emoji grid's cursor, which is lit.
        for at in [(right - 2, top + 1), (left + 2, bottom - 1), (right - 2, bottom - 1)] {
            assert_eq!(buf[at].bg, app.theme.paper(), "at {at:?}");
        }
        for y in top + 1..bottom {
            for x in [left + 1, right - 1] {
                assert_eq!(buf[(x, y)].bg, app.theme.paper(), "at {x},{y}");
                assert_eq!(buf[(x, y)].symbol(), " ", "at {x},{y}");
            }
        }
        app.wear("slack dark");
    }

    // the grid is on the look's paper and not on the terminal's own background.
    #[test]
    fn the_emoji_picker_is_on_the_looks_paper() {
        let _turn = crate::palette::test_lock::take();
        let mut app = crate::fixture::app();
        app.emoji_picking = true;
        the_box_is_flat_under_a_look(&mut app);
    }

    // the card is on the look's paper and not on the terminal's own background.
    #[test]
    fn the_person_card_is_on_the_looks_paper() {
        let _turn = crate::palette::test_lock::take();
        let mut app = crate::fixture::app();
        app.person_open = true;
        the_box_is_flat_under_a_look(&mut app);
    }

    /// the first place these words are, top row first.
    fn cell_of(buf: &ratatui::buffer::Buffer, words: &str) -> (u16, u16) {
        let found = cells_of(buf, words);
        *found
            .first()
            .unwrap_or_else(|| panic!("{words:?} is not on the frame"))
    }

    /// a message of `U1` in the open channel, `at` seconds into one minute.
    fn said(at: u32, text: &str) -> oblak_store::Message {
        let ts = format!("17667000{:02}.000100", at);
        oblak_store::Message::text("C2", &ts, "U1", text)
    }

    // what a message carries is on the screen whatever its length: beside the words when there is room
    // for both, and on a row of its own when there is not (review-log 708).
    #[test]
    fn a_long_message_keeps_its_files_and_its_replies() {
        let mut app = crate::fixture::app();
        app.ui.set("timestamps", "clock");
        let mut m = said(1, &"word ".repeat(80));
        m.reply_count = 4;
        m.edited_ts = Some("1766700009.000100".to_string());
        m.files.push(oblak_store::FileRef {
            id: "F1".into(),
            name: "plan.pdf".into(),
            size: 2048,
            ..Default::default()
        });
        app.set_messages(vec![m]);
        for width in [60, 140] {
            let frame = frame_text_at(&app, width, 20);
            assert!(frame.contains("plan.pdf 2 KB"), "{width}:\n{frame}");
            assert!(frame.contains("\u{21b3} 4 replies"), "{width}:\n{frame}");
            assert!(frame.contains("(edited)"), "{width}:\n{frame}");
            let words = frame.lines().find(|l| l.contains("word word"));
            let beside = words.unwrap_or_default().contains("4 replies");
            assert_eq!(beside, width == 140, "{width}:\n{frame}");
        }
        app.messages_mut()[0].reply_count = 1;
        let frame = frame_text_at(&app, 140, 20);
        assert!(frame.contains("\u{21b3} 1 reply "), "{frame}");
    }

    // a reply that was sent to the channel too says that it is one.
    #[test]
    fn a_reply_in_the_channel_says_where_it_is_from() {
        let mut app = crate::fixture::app();
        let mut m = said(1, "agreed");
        m.thread_ts = Some("1766600000.000100".to_string());
        app.set_messages(vec![m]);
        let frame = frame_text_at(&app, 140, 20);
        assert!(frame.contains("agreed  \u{21b3} from a thread"), "{frame}");
    }

    // the first unread message of a new day has one rule over it and not two.
    #[test]
    fn a_new_day_and_the_unread_divider_are_one_row() {
        let mut app = crate::fixture::app();
        app.rows[1].last_read = "1766700001.000100".to_string();
        let later = "1766900001.000100";
        app.set_messages(vec![
            said(1, "read"),
            oblak_store::Message::text("C2", later, "U1", "fresh"),
        ]);
        let buf = frame_buffer_at(&app, 140, 20);
        let rule = format!(" new \u{2500}\u{2500} {} \u{2500}", day_label(later));
        let (_, y) = cell_of(&buf, &rule);
        assert_eq!(y, row_of(&buf, "read") + 1);
        assert_eq!(y + 1, row_of(&buf, "fresh"));
    }

    // a run is told by the ink of its names: `text` for the first, `faint` for the rest, his own in
    // `accent`, and a line nobody said starts a new one. the same time twice is quieter the second time.
    #[test]
    fn a_run_of_messages_is_told_by_the_ink_of_its_names() {
        let _turn = crate::palette::test_lock::take();
        let mut app = crate::fixture::app();
        app.ui.set("timestamps", "clock");
        app.self_id = "ME".to_string();
        app.names = vec![
            ("U1".to_string(), "ada".to_string()),
            ("ME".to_string(), "zoe".to_string()),
        ];
        let mut rows: Vec<_> = (0..5).map(|i| said(i, "words")).collect();
        rows[2].user_id = Some("ME".to_string());
        rows[3].is_system = true;
        rows[4].user_id = Some("ME".to_string());
        let time = time_of(&rows[0].ts, "clock");
        app.set_messages(rows);
        let buf = frame_buffer_at(&app, 140, 20);
        let inks = |words: &str| -> Vec<_> {
            cells_of(&buf, words).iter().map(|at| buf[*at].fg).collect()
        };
        assert_eq!(inks("ada"), [palette::text(), palette::faint()]);
        assert_eq!(inks("zoe"), [palette::accent(), palette::accent()]);
        let (dim, faint) = (palette::dim(), palette::faint());
        assert_eq!(inks(&time), [dim, faint, dim, dim]);
    }

    // a glyph of two columns cut at the edge of the words leaves the time in its own column.
    #[test]
    fn a_cut_wide_glyph_does_not_move_the_time() {
        let mut app = crate::fixture::app();
        app.ui.set("timestamps", "clock");
        app.set_messages(vec![
            said(1, &"\u{65e5}".repeat(120)),
            said(2, &format!("a{}", "\u{65e5}".repeat(120))),
            said(3, "short"),
        ]);
        let time = time_of("1766700001.000100", "clock");
        for width in [140, 141] {
            let at = cells_of(&frame_buffer_at(&app, width, 20), &time);
            assert_eq!(at.len(), 3, "{width}");
            assert!(at.iter().all(|(x, _)| *x == at[0].0), "{width}: {at:?}");
        }
    }

    // a reaction starts under the words it is for, and at the pane's left where they have no room.
    #[test]
    fn a_reaction_is_under_the_words() {
        let mut app = crate::fixture::app();
        let mut m = said(1, "green light");
        m.reactions = thumbs();
        app.set_messages(vec![m]);
        let glyph = reaction_glyph("thumbsup");
        let buf = frame_buffer_at(&app, 140, 20);
        let (x, y) = cell_of(&buf, "green light");
        assert_eq!(cell_of(&buf, &glyph), (x, y + 1));
        // a rail of one column, and the two the reaction line starts with.
        assert_eq!(cell_of(&frame_buffer_at(&app, 40, 20), &glyph).0, 3);
    }

    // a look's scene is behind the list and never in a row that says something.
    #[test]
    fn a_message_is_on_the_paper_to_the_edge_under_a_look() {
        let _turn = crate::palette::test_lock::take();
        let mut app = crate::fixture::app();
        let mut m = said(1, "green light");
        m.reactions = thumbs();
        app.set_messages(vec![m, said(2, "after")]);
        app.msg_cursor = 1;
        app.wear("koi");
        app.motion.set(false);
        let buf = frame_buffer_at(&app, 140, 20);
        let row = row_of(&buf, "green light");
        for y in [row, row + 1] {
            assert_eq!(buf[(139, y)].bg, app.theme.paper());
            assert_eq!(buf[(139, y)].symbol(), " ");
        }
        app.wear("slack dark");
    }

    // a closed section says what is waiting in it: its mentions, or else its unread, and nothing for a
    // muted channel (review-log 709).
    #[test]
    fn a_closed_section_counts_what_is_in_it() {
        let _turn = crate::palette::test_lock::take();
        let mut app = crate::fixture::app();
        app.sections[0].collapsed = true;
        app.sections[1].collapsed = true;
        // the number on a section's own row, with its ink.
        let count = |app: &App, name: &str| {
            let buf = frame_buffer_at(app, 140, 20);
            let (_, y) = cell_of(&buf, name);
            let digits: Vec<u16> = (0..31)
                .filter(|x| buf[(*x, y)].symbol().parse::<u8>().is_ok())
                .collect();
            let text: String = digits.iter().map(|x| buf[(*x, y)].symbol()).collect();
            (text, digits.first().map(|x| buf[(*x, y)].fg))
        };
        let mention = ("1".to_string(), Some(palette::mention()));
        assert_eq!(count(&app, "Priority"), mention);
        let unread = ("12".to_string(), Some(palette::dim()));
        assert_eq!(count(&app, "Channels"), unread);
        app.toggle_mute("C3");
        assert_eq!(count(&app, "Channels"), (String::new(), None));
    }

    // 10.2: an archived channel has the muted mark and a `faint` name, and a mention in it still counts
    // (review-log 742).
    #[test]
    fn an_archived_channel_is_faint_and_marked_in_the_sidebar() {
        let _turn = crate::palette::test_lock::take();
        let mut app = crate::fixture::app();
        let row = |app: &App| {
            let buf = frame_buffer_at(app, 140, 20);
            let (x, y) = cell_of(&buf, "\u{2317} leadership");
            let words: String = (x..31).map(|x| buf[(x, y)].symbol()).collect();
            (words, buf[(x + 2, y)].fg)
        };
        let (words, ink) = row(&app);
        assert!(!words.contains('\u{2326}'), "{words:?}");
        assert_eq!(ink, palette::dim());
        app.rows[3].archived = true;
        let (words, ink) = row(&app);
        assert!(words.contains('\u{2326}'), "{words:?}");
        assert_eq!(ink, palette::faint());
        app.rows[3].mention = 2;
        let (words, _) = row(&app);
        assert!(words.contains('2'), "{words:?}");
        assert!(!words.contains('\u{2326}'), "{words:?}");
    }

    // 10.2: a dm whose presence is not known says `?`, and nothing when the marks are turned off
    // (review-log 742).
    #[test]
    fn a_dm_of_unknown_presence_has_a_question_mark() {
        let mut app = crate::fixture::app();
        app.rows[5].presence = crate::app::Presence::Unknown;
        let frame = frame_text(&app);
        assert!(frame.contains("? bob"), "{frame}");
        app.ui.set_i64("show presence in sidebar", 0);
        let frame = frame_text(&app);
        assert!(frame.contains("bob"), "{frame}");
        assert!(!frame.contains("? bob"), "{frame}");
    }

    // with the keys in the sidebar the cursor and the open channel are two different rows.
    #[test]
    fn the_sidebars_cursor_is_not_the_open_channels_mark() {
        let _turn = crate::palette::test_lock::take();
        let mut app = crate::fixture::app();
        app.focus = Focus::Sidebar;
        app.cursor = 0;
        let buf = frame_buffer_at(&app, 140, 20);
        assert_eq!(buf[cell_of(&buf, "\u{258c} # pxl")].fg, palette::accent());
        assert_eq!(buf[cell_of(&buf, "\u{258c} # general")].fg, palette::faint());
    }

    // a window with no room for a sidebar shows it while it has the keys, and the cursor in it. a stored
    // width does not squeeze the words out of a narrow window.
    #[test]
    fn a_narrow_window_shows_the_sidebar_while_it_has_the_keys() {
        let mut app = crate::fixture::app();
        assert!(!frame_text_at(&app, 30, 20).contains("announcements"));
        app.focus = Focus::Sidebar;
        app.cursor = 0;
        for width in [30, 60, 79] {
            let frame = frame_text_at(&app, width, 20);
            assert!(frame.contains("announcements"), "{width}:\n{frame}");
            assert!(frame.contains("\u{258c} # pxl"), "{width}:\n{frame}");
        }
        app.ui.set_i64("sidebar width", 30);
        assert_eq!(sidebar_width(30, &app), 0);
        assert_eq!(sidebar_width(44, &app), 0);
        assert_eq!(sidebar_width(45, &app), 18);
        assert_eq!(sidebar_width(120, &app), 30);
    }

    // the initial is beside the team's name, in three columns or in one.
    #[test]
    fn the_rail_is_one_column_in_a_narrow_window() {
        let app = crate::fixture::app();
        assert!(frame_text_at(&app, 80, 20).starts_with("\u{258e}H "));
        assert!(frame_text_at(&app, 59, 20).starts_with('H'));
        assert_eq!((rail_width(59), rail_width(60)), (1, 3));
    }

    // the rule over the composer is one quiet line in every state, and a transfer fills it.
    #[test]
    fn the_composers_rule_is_quiet_and_fills_with_a_transfer() {
        let _turn = crate::palette::test_lock::take();
        // at 80x20 the composer is rows 16 to 18, after three columns of rail and 18 of sidebar.
        let rule = |app: &App| -> Vec<_> {
            let buf = frame_buffer_at(app, 80, 20);
            (21..80)
                .map(|x| {
                    assert_eq!(buf[(x, 16)].symbol(), "\u{2500}");
                    buf[(x, 16)].fg
                })
                .collect()
        };
        let states: [fn(&mut App); 7] = [
            |_| (),
            |a| a.filtering = true,
            |a| a.searching = true,
            |a| a.search_open = true,
            |a| a.picking = true,
            |a| a.reacting = true,
            |a| a.path_prompt = true,
        ];
        for (i, open) in states.iter().enumerate() {
            let mut app = crate::fixture::app();
            open(&mut app);
            let inks = rule(&app);
            assert!(inks.iter().all(|ink| *ink == palette::line()), "state {i}");
        }
        let mut app = crate::fixture::app();
        app.upload_name = Some("a.png".to_string());
        app.upload_percent = 40;
        let inks = rule(&app);
        assert!(inks[..23].iter().all(|ink| *ink == palette::accent()));
        assert!(inks[23..].iter().all(|ink| *ink == palette::line()));
    }

    // the composer's block is lit only while a key would land there.
    #[test]
    fn the_composer_is_accent_only_while_it_has_the_keys() {
        let _turn = crate::palette::test_lock::take();
        let mut app = crate::fixture::app();
        for (typing, ink) in [(true, palette::accent()), (false, palette::dim())] {
            app.composer_focus = typing;
            let buf = frame_buffer_at(&app, 80, 20);
            assert_eq!(buf[cell_of(&buf, "\u{258c} Message #general")].fg, ink);
        }
    }

    // the counts end where the pane does whatever the topic is, and the name outlives a long filter.
    #[test]
    fn the_header_keeps_its_counts_at_the_edge_and_its_name() {
        let mut app = crate::fixture::app();
        app.head_members = 48;
        let long = "a long topic ".repeat(20);
        for topic in ["", "short", long.as_str()] {
            app.head_topic = topic.to_string();
            let frame = frame_text_at(&app, 140, 20);
            let head = frame.lines().next().unwrap_or_default();
            assert!(head.ends_with(" 48 members "), "{head:?}");
        }
        app.filter = "a filter with a great many words in it, more than fit".to_string();
        let frame = frame_text(&app);
        let head = frame.lines().next().unwrap_or_default();
        assert!(head.contains("#general"), "{head:?}");
    }

    // 10.4: a thread that is only its root says so under it, and says nothing when there are replies, when
    // the root counts some that are not here, or when the one row is a reply (review-log 742).
    #[test]
    fn a_root_with_no_replies_says_so_under_it() {
        let _turn = crate::palette::test_lock::take();
        let mut app = a_thread(1);
        let buf = frame_buffer_at(&app, 140, 30);
        let (x, y) = cell_of(&buf, "no replies yet");
        assert_eq!(y, row_of(&buf, "ROOT") + 1);
        assert_eq!(buf[(x, y)].fg, palette::faint());
        app.thread_messages[0].reply_count = 4;
        let frame = frame_text_at(&app, 140, 30);
        assert!(!frame.contains("no replies yet"), "{frame}");
        app.thread_messages[0].reply_count = 0;
        app.thread_root = Some("1766600000.000100".to_string());
        let frame = frame_text_at(&app, 140, 30);
        assert!(!frame.contains("no replies yet"), "{frame}");
        let frame = frame_text_at(&a_thread(2), 140, 30);
        assert!(!frame.contains("no replies yet"), "{frame}");
    }

    // the thread reads as the list does: runs, the edited mark, and the button at its foot.
    #[test]
    fn the_thread_reads_as_the_list_does() {
        let _turn = crate::palette::test_lock::take();
        let mut app = a_thread(4);
        app.thread_messages[1].edited_ts = Some("1766700009.000100".to_string());
        app.new_replies = 2;
        let name = |at: usize| thread_row(&app, at, 60)[0].spans[1].style.fg;
        assert_eq!(name(1), Some(palette::text()), "the first reply is named");
        assert_eq!(name(2), Some(palette::faint()), "and the rest of the run is not");
        let buf = frame_buffer_at(&app, 140, 30);
        cell_of(&buf, "R01 (edited)");
        let (x, y) = cell_of(&buf, "2 new replies");
        assert_eq!(buf[(x, y)].bg, palette::raised());
        assert_eq!(buf[(139, y)].bg, palette::raised());
    }

    // a look draws its boxes and its file cards with round corners, and the built-in palettes keep the
    // square ones (review-log 712).
    #[test]
    fn a_box_has_the_looks_corners() {
        let _turn = crate::palette::test_lock::take();
        let mut boxed = crate::fixture::app();
        boxed.set_messages(Vec::new());
        boxed.person_open = true;
        let mut card = crate::fixture::app();
        let mut m = said(1, "shot");
        m.files.push(oblak_store::FileRef {
            id: "F1".into(),
            name: "screen.png".into(),
            ..Default::default()
        });
        card.set_messages(vec![m]);
        card.expanded = Some("1766700001.000100".to_string());
        for app in [&mut boxed, &mut card] {
            app.motion.set(false);
            app.wear("koi");
            let frame = frame_text(app);
            assert!(!frame.contains('\u{250c}'), "{frame}");
            for corner in ['\u{256d}', '\u{256e}', '\u{2570}', '\u{256f}'] {
                assert!(frame.contains(corner), "{corner}:\n{frame}");
            }
            app.wear("slack dark");
            let frame = frame_text(app);
            assert!(frame.contains('\u{250c}'), "{frame}");
            assert!(!frame.contains('\u{256d}'), "{frame}");
        }
    }

    // every box says what it is in its border, and the switcher how many rows match (review-log 718).
    #[test]
    fn every_box_is_named_in_its_border() {
        for (name, open) in BOXES {
            let mut app = crate::fixture::app();
            open(&mut app);
            assert!(frame_text(&app).contains("\u{250c} "), "{name}");
        }
        let mut app = crate::fixture::app();
        app.switching = true;
        let frame = frame_text(&app);
        assert!(frame.contains("\u{250c} switcher · 7 \u{2500}"), "{frame}");
        app.switch_query = "announcements".to_string();
        let frame = frame_text(&app);
        assert!(frame.contains("\u{250c} switcher · 1 \u{2500}"), "{frame}");
    }

    // where typing lands is marked one way: what is asked in `accent`, the words in `text`, the caret
    // after them. a search that is kept and not typed on has neither (review-log 718).
    #[test]
    fn a_line_being_typed_on_is_marked_one_way() {
        let _turn = crate::palette::test_lock::take();
        let lines: [(&str, fn(&mut App)); 7] = [
            ("\u{258c} Message #general  ", |a| {
                a.composer_focus = true;
                a.draft_set("wo");
            }),
            (" invite: ", |a| {
                (a.info_open, a.invite_open) = (true, true);
                a.invite_query = "wo".to_string();
            }),
            (" jump to: ", |a| {
                a.switching = true;
                a.switch_query = "wo".to_string();
            }),
            (" / ", |a| {
                (a.help_open, a.help_searching) = (true, true);
                a.help_query = "wo".to_string();
            }),
            (" / ", |a| {
                a.emoji_picking = true;
                a.emoji_query = "wo".to_string();
            }),
            (" / ", |a| {
                a.reacting = true;
                a.emoji_query = "wo".to_string();
            }),
            (" / ", |a| {
                a.picking = true;
                a.pick_query = "wo".to_string();
            }),
        ];
        for (i, (mark, open)) in lines.into_iter().enumerate() {
            let mut app = crate::fixture::app();
            open(&mut app);
            let buf = frame_buffer_at(&app, 80, 20);
            let (x, y) = cell_of(&buf, &format!("{mark}wo\u{258f}"));
            let words = x + mark.chars().count() as u16;
            for at in x..words {
                assert_eq!(buf[(at, y)].fg, palette::accent(), "line {i}");
            }
            for at in words..words + 3 {
                assert_eq!(buf[(at, y)].fg, palette::text(), "line {i}");
            }
        }
        let mut app = crate::fixture::app();
        app.help_open = true;
        app.help_query = "wo".to_string();
        let buf = frame_buffer_at(&app, 80, 20);
        let (x, y) = cell_of(&buf, " / wo ");
        assert_eq!(buf[(x + 1, y)].fg, palette::dim());
    }

    // a letter goes to the emoji search from the start, so its line is there from the start. it gives
    // way only while it is empty, and only when the box has no row for it (review-log 718).
    #[test]
    fn the_emoji_search_shows_its_line_before_a_letter() {
        for reacting in [false, true] {
            let mut app = crate::fixture::app();
            (app.reacting, app.emoji_picking) = (reacting, !reacting);
            let frame = frame_text(&app);
            assert!(frame.contains("\u{2502}  / \u{258f}"), "{frame}");
            assert!(emoji_line(&app, Rect::new(0, 0, 36, 4), 2).is_some());
            assert!(emoji_line(&app, Rect::new(0, 0, 36, 3), 2).is_none());
            app.emoji_query = "he".to_string();
            assert!(emoji_line(&app, Rect::new(0, 0, 36, 3), 2).is_some());
        }
    }

    // the end of a long line and its caret stay in the box.
    #[test]
    fn a_typed_line_keeps_its_caret() {
        for (typing, want) in [(true, " / \u{2026}fgh\u{258f}"), (false, " / \u{2026}fgh")] {
            assert_eq!(typed_line(" / ", "abcdefgh", typing, 8).to_string(), want);
        }
        assert_eq!(typed_line(" / ", "abcd", true, 8).to_string(), " / abcd\u{258f}");
    }

    // `accent` says where the keys go. a head over rows is `faint` as the sidebar's are, and so is the
    // mark of what is open (review-log 718).
    #[test]
    fn accent_is_not_on_a_head_or_on_what_is_open() {
        let _turn = crate::palette::test_lock::take();
        let app = crate::fixture::app();
        let buf = frame_buffer_at(&app, 80, 20);
        assert_eq!(buf[(0, 0)].symbol(), "\u{258e}");
        assert_eq!(buf[(0, 0)].fg, palette::faint());
        assert_eq!(buf[(1, 0)].fg, palette::text());
        let buf = frame_buffer_at(&app, 59, 20);
        assert_eq!(buf[(0, 0)].symbol(), "H");
        assert_eq!(buf[(0, 0)].fg, palette::text());

        let heads: [(&str, fn(&mut App)); 4] = [
            ("everywhere", |a| a.help_open = true),
            ("account", |a| a.settings_open = true),
            ("members · 2", |a| (a.info_open, a.members_open) = (true, true)),
            ("more members", |a| (a.info_open, a.members_open) = (true, true)),
        ];
        for (words, open) in heads {
            let mut app = crate::fixture::app();
            app.members = vec!["U1".to_string(), "U2".to_string()];
            app.members_next = Some("abc".to_string());
            open(&mut app);
            let buf = frame_buffer_at(&app, 80, 20);
            assert_eq!(buf[cell_of(&buf, words)].fg, palette::faint(), "{words}");
        }
    }

    // a workspace and a setting are rows like any other: `text`, on the cursor and off it, and a
    // setting's value one step under its label (review-log 718).
    #[test]
    fn workspace_and_settings_rows_are_text() {
        let _turn = crate::palette::test_lock::take();
        let mut app = crate::fixture::app();
        app.team_id = "T1".to_string();
        app.workspaces = [("T1", "first-team"), ("T2", "other-team")]
            .map(|(id, name)| crate::app::Workspace {
                team_id: id.to_string(),
                name: name.to_string(),
                ..Default::default()
            })
            .to_vec();
        app.ws_cursor = 1;
        app.ws_open = true;
        let buf = frame_buffer_at(&app, 80, 20);
        let (x, y) = cell_of(&buf, "\u{25cf} first-team");
        assert_eq!(buf[(x, y)].fg, palette::faint());
        assert_eq!(buf[(x + 2, y)].fg, palette::text());
        let (x, y) = cell_of(&buf, "\u{258c}  other-team");
        assert_eq!(buf[(x, y)].fg, palette::accent());
        assert_eq!(buf[(x + 3, y)].fg, palette::text());

        let mut app = crate::fixture::app();
        app.settings_open = true;
        let buf = frame_buffer_at(&app, 80, 20);
        let (x, y) = cell_of(&buf, "\u{258c}  presence");
        assert_eq!(buf[(x, y)].fg, palette::accent());
        assert_eq!(buf[(x + 3, y)].fg, palette::text());
        assert_eq!(buf[cell_of(&buf, "? unknown")].fg, palette::dim());
        assert_eq!(buf[cell_of(&buf, "do not disturb")].fg, palette::text());
        assert_eq!(buf[cell_of(&buf, "not set")].fg, palette::dim());
    }

    // the cursor is the same row in every list: `raised`, with the block in `accent`.
    #[test]
    fn the_cursor_is_one_style_in_every_box() {
        let _turn = crate::palette::test_lock::take();
        let row = "row-00".to_string();
        let mut app = crate::fixture::app();
        app.groups = vec![("S1".to_string(), row.clone(), String::new())];
        app.members = vec![row.clone()];
        app.files = vec![crate::app::ChannelFile {
            name: row.clone(),
            ..Default::default()
        }];
        app.pick_entries = vec![row];
        let lists: [(fn(&mut App, bool), &str); 4] = [
            (|a, on| a.groups_open = on, "\u{258c} @row-00"),
            (|a, on| a.files_open = on, "\u{258c} row-00"),
            (|a, on| (a.info_open, a.members_open) = (on, on), "\u{258c} row-00"),
            (|a, on| a.picking = on, "\u{258c} row-00"),
        ];
        for (i, (open, words)) in lists.into_iter().enumerate() {
            open(&mut app, true);
            let buf = frame_buffer_at(&app, 80, 20);
            let (x, y) = cell_of(&buf, words);
            assert_eq!(buf[(x, y)].fg, palette::accent(), "list {i}");
            assert_eq!(buf[(x, y)].bg, palette::raised(), "list {i}");
            assert_eq!(buf[(x + 3, y)].fg, palette::text(), "list {i}");
            open(&mut app, false);
        }
    }

    // the switcher and activity count a mention in its own colour and nothing else in it, as the sidebar
    // does (review-log 717).
    #[test]
    fn a_count_in_a_box_has_the_sidebars_ink() {
        let _turn = crate::palette::test_lock::take();
        let ink = |app: &App, words: &str, along: u16| {
            let buf = frame_buffer_at(app, 80, 20);
            let (x, y) = cell_of(&buf, words);
            assert_eq!(buf[(x + along, y)].symbol(), glyph::UNREAD, "{words}");
            buf[(x + along, y)].fg
        };
        let mut app = crate::fixture::app();
        app.switching = true;
        app.switch_query = "general".to_string();
        // at the right of the box whatever the name's length, and not after the name (review-log 743).
        assert_eq!(ink(&app, "⊙ 1   │", 0), palette::mention());
        app.switch_query = "announcements".to_string();
        assert_eq!(ink(&app, "⊙ 12   │", 0), palette::dim());
        app.switching = false;
        app.activity_open = true;
        app.activity_loaded = true;
        app.activity = vec![crate::app::ActivityRow {
            channel_id: "C404".to_string(),
            mentions: 2,
            ..Default::default()
        }];
        assert_eq!(ink(&app, "C404 ⊙ 2 ", 5), palette::mention());
    }

    // one row in activity has the keys: the message inside an open row, or the row itself. the block is
    // in the first column for both, and `accent` only on the one that has them (review-log 717).
    #[test]
    fn activity_lights_the_row_that_has_the_keys() {
        let _turn = crate::palette::test_lock::take();
        let mut app = crate::fixture::app();
        app.activity_open = true;
        app.activity_loaded = true;
        app.activity = vec![crate::app::ActivityRow {
            channel_id: "C404".to_string(),
            ..Default::default()
        }];
        app.activity_expanded = Some("C404".to_string());
        app.activity_messages = vec![said(1, "first words"), said(2, "second words")];
        let buf = frame_buffer_at(&app, 80, 20);
        let (x, y) = cell_of(&buf, "\u{258c} C404");
        assert_eq!(buf[(x, y)].fg, palette::accent());
        assert_eq!(buf[(x, y + 1)].bg, palette::panel());

        app.activity_msg = Some(1);
        let buf = frame_buffer_at(&app, 80, 20);
        assert_eq!(buf[(x, y)].symbol(), glyph::FOCUS);
        assert_eq!(buf[(x, y)].fg, palette::faint());
        assert_eq!(buf[(x, y + 1)].symbol(), " ");
        assert_eq!(buf[(x, y + 1)].bg, palette::panel());
        assert_eq!(row_of(&buf, "second words"), y + 2);
        assert_eq!(buf[(x, y + 2)].symbol(), glyph::FOCUS);
        assert_eq!(buf[(x, y + 2)].fg, palette::accent());
        assert_eq!(buf[(x, y + 2)].bg, palette::raised());

        // still loading: the row is the only one there is to be on.
        app.activity_msg = Some(0);
        app.activity_messages.clear();
        let buf = frame_buffer_at(&app, 80, 20);
        assert_eq!(buf[(x, y)].fg, palette::accent());
    }

    // the lit row of a narrowed file list is the one enter takes.
    #[test]
    fn a_narrowed_file_picker_lights_the_row_enter_takes() {
        let mut app = crate::fixture::app();
        app.picking = true;
        app.pick_entries = ["docs/", "a.txt", "b.log"].map(String::from).to_vec();
        app.pick_query = "lo".to_string();
        let frame = frame_text(&app);
        assert!(frame.contains("\u{258c} b.log"), "{frame}");
    }

    // What a scene has painted is not bare, so filling leaves it as it is.
    #[test]
    fn filling_the_bare_cells_leaves_the_painted_ones() {
        use ratatui::style::Color;
        let area = Rect::new(0, 0, 2, 1);
        let mut buf = ratatui::buffer::Buffer::empty(area);
        buf[(0, 0)].set_symbol("▀").set_bg(Color::Rgb(1, 2, 3));
        fill_bare(&mut buf, area, Color::Rgb(9, 9, 9));
        assert_eq!(buf[(0, 0)].bg, Color::Rgb(1, 2, 3));
        assert_eq!(buf[(0, 0)].symbol(), "▀");
        assert_eq!(buf[(1, 0)].bg, Color::Rgb(9, 9, 9));
    }

    // 7.4: the toast sits on the status line's right end, on `raised`, and the unread count gives
    // way to it whole rather than both being cut. Three seconds later the count is back. The
    // status text is cleared first, because the fixture's own status says `3 unread · 1 mention`
    // and that would make the count assertion pass or fail for the wrong reason.
    #[test]
    fn a_toast_covers_the_unread_count_and_then_leaves() {
        let mut app = crate::fixture::app();
        app.status.clear();
        app.raise_toast("copied link");
        let with = frame_text_at(&app, 80, 20);
        let last = with
            .lines()
            .filter(|l| !l.trim().is_empty())
            .last()
            .unwrap_or("")
            .to_string();
        assert!(
            last.ends_with("copied link "),
            "the toast is on the status line: {:?}",
            last
        );
        assert!(
            !last.contains("unread"),
            "and it covers the count instead of both being cut: {:?}",
            last
        );
        app.toast_at = Some(std::time::Instant::now() - std::time::Duration::from_secs(4));
        let after = frame_text_at(&app, 80, 20);
        let last = after
            .lines()
            .filter(|l| !l.trim().is_empty())
            .last()
            .unwrap_or("")
            .to_string();
        assert!(
            !last.contains("copied link"),
            "gone after three seconds: {:?}",
            last
        );
        assert!(last.contains("unread"), "and the count is back: {:?}", last);
    }

    // 10.7's card prints the picture's pixel size beside the weight when the sidecar knows it, and
    // says nothing rather than `0x0` when it does not (review-log 363).
    #[test]
    fn the_file_card_shows_the_pixel_size_when_there_is_one() {
        let mut app = crate::fixture::app();
        let mut m = oblak_store::Message::text("C2", "1766700001.000100", "alice", "shot");
        m.files.push(oblak_store::FileRef {
            id: "F1".into(),
            name: "screen.png".into(),
            size: 412_000,
            mimetype: "image/png".into(),
            width: 1920,
            height: 1080,
        });
        app.set_messages(vec![m]);
        app.expanded = Some("1766700001.000100".to_string());
        let frame = frame_text(&app);
        let card = frame
            .lines()
            .find(|l| l.contains("\u{25a4}"))
            .unwrap_or_default()
            .to_string();
        assert!(
            card.contains("1920x1080"),
            "the size is on the card: {:?}",
            card
        );
        app.messages_mut()[0].files[0].width = 0;
        app.messages_mut()[0].files[0].height = 0;
        let frame = frame_text(&app);
        let card = frame
            .lines()
            .find(|l| l.contains("\u{25a4}"))
            .unwrap_or_default()
            .to_string();
        assert!(
            !card.contains("0x0"),
            "an unknown size says nothing: {:?}",
            card
        );
    }

    // At a narrow window a search result's date used to be cut to `2025-12-1`, which is not a
    // date but reads like one. It gives way whole now, and the words of the answer keep the room
    // (review-log 367).
    #[test]
    fn a_search_result_never_shows_half_a_date() {
        let mut app = crate::fixture::app();
        app.search_open = true;
        app.search_query = "deploy".into();
        app.search_hits = (0..3)
            .map(|i| crate::app::SearchHit {
                channel_id: "C2".into(),
                channel_name: "general".into(),
                user_id: Some("alice".into()),
                ts: format!("17660001{:02}.000200", i),
                text: "the deploy is green and the row is long".into(),
            })
            .collect();
        for width in [40u16, 50, 60] {
            let frame = frame_text_at(&app, width, 20);
            for line in frame.lines() {
                if line.contains("2025-12") {
                    assert!(
                        line.contains("2025-12-18"),
                        "a date is whole or absent at {} columns: {:?}",
                        width,
                        line
                    );
                }
            }
        }
    }

    // 10.24's row keeps the handle at every width: the name gives way first, and at a width too
    // narrow for both the row is the handle alone (review-log 651).
    #[test]
    fn a_group_row_keeps_the_handle_it_is_typed_by() {
        let group = (
            "S1".to_string(),
            "design".to_string(),
            "Design team".to_string(),
        );
        assert_eq!(group_row(&group, 40), "@design  Design team");
        let narrow = group_row(&group, 16);
        assert!(narrow.contains("@design"), "{:?}", narrow);
        assert!(
            crate::text::width(&narrow) <= 16,
            "{:?} fits sixteen",
            narrow
        );
        let tiny = group_row(&group, 8);
        assert!(tiny.contains("@design"), "{:?}", tiny);
        assert!(crate::text::width(&tiny) <= 8, "{:?} fits eight", tiny);
    }

    // 10.23: a broadcast keeps its `@`, a labelled link draws its label and an unlabelled one draws
    // the url, and none of Slack's brackets reach the screen (review-log 647).
    #[test]
    fn broadcasts_and_links_draw_as_what_a_person_typed() {
        let mut app = crate::fixture::app();
        let mut m = oblak_store::Message::text(
            "C2",
            "1766700040.000100",
            "alice",
            "<@U404> <!here> see <https://example.com/docs|the docs>",
        );
        m.text = m.text.clone();
        app.set_messages(vec![m]);
        let mut term = Terminal::new(TestBackend::new(120, 30)).expect("backend");
        term.draw(|f| draw(f, &app)).expect("draw");
        let buf = term.backend().buffer().clone();
        let mut rows: Vec<String> = Vec::new();
        for y in 0..30u16 {
            let mut line = String::new();
            for x in 0..120u16 {
                line.push_str(buf[(x, y)].symbol());
            }
            rows.push(line);
        }
        let text = rows.join("\n");
        assert!(
            text.contains("@here"),
            "the broadcast keeps its @:\n{}",
            text
        );
        assert!(text.contains("the docs"), "the label is drawn:\n{}", text);
        // The long forms are read out of `rendered` itself: a pane edge would cut them off the row
        // and the assertion would pass or fail on the width rather than on the rewrite (review-log 649).
        let rest = rendered(
            &app,
            "<https://example.com/raw> <!subteam^S1|@design> <#C2> <#C404>",
        );
        assert!(
            rest.contains("https://example.com/raw"),
            "the bare link draws its url: {:?}",
            rest
        );
        assert!(rest.contains("@design"), "the group's label: {:?}", rest);
        assert!(
            rest.contains("#general"),
            "a channel link without a label is named from the sidebar: {:?}",
            rest
        );
        assert!(
            rest.contains("#a channel"),
            "and one nobody can name says so: {:?}",
            rest
        );
        assert!(!rest.contains("#C404"), "and never its id: {:?}", rest);
        assert!(
            text.contains("@someone"),
            "a mention with no name yet says someone:\n{}",
            text
        );
        for protocol in ["<!here>", "<https://", "|the docs>", "@U404"] {
            assert!(
                !text.contains(protocol),
                "{:?} is protocol, not words:\n{}",
                protocol,
                text
            );
        }
    }

    // A message body is words, not Slack's protocol: `<@U1>` draws as the person's name, a channel
    // reference as `#name`, and a shortcode as the emoji when the table has it (ui-spec 7.5). All
    // three used to draw as the raw wire form (review-log 368).
    #[test]
    fn wire_syntax_is_drawn_as_words() {
        let mut app = crate::fixture::app();
        app.names.push(("U1".into(), "Alice Mehta".into()));
        let mut m = oblak_store::Message::text(
            "C2",
            "1766700002.000100",
            "U2",
            "<@U1> look at <#C9|general> :tada:",
        );
        m.text = "<@U1> look at <#C9|general> :tada:".into();
        app.set_messages(vec![m]);
        let frame = frame_text(&app);
        assert!(
            frame.contains("@Alice Mehta"),
            "the mention is a name:\n{}",
            frame
        );
        assert!(
            !frame.contains("<@U1>"),
            "and not the wire form:\n{}",
            frame
        );
        assert!(
            frame.contains("#general"),
            "the channel is its name:\n{}",
            frame
        );
        assert!(
            !frame.contains("<#C9|general>"),
            "and not the wire form:\n{}",
            frame
        );
        assert!(
            frame.contains("\u{1f389}"),
            "the shortcode is the emoji:\n{}",
            frame
        );
        assert!(
            !frame.contains(":tada:"),
            "and not the shortcode:\n{}",
            frame
        );
    }

    // Any emoji Slack names is drawn, not only the picker's first page, and in the tone it was sent
    // in. A workspace's own keeps its name, and colons that are not a shortcode stay (review-log 689).
    #[test]
    fn a_shortcode_is_drawn_beyond_the_first_page() {
        let app = crate::fixture::app();
        for (text, want) in [
            ("out :palm_tree: friday", "out \u{1f334} friday"),
            ("hi :wave::skin-tone-3:!", "hi \u{1f44b}\u{1f3fc}!"),
            (":party_parrot: yes", ":party_parrot: yes"),
            (
                ":party_parrot::skin-tone-3:",
                ":party_parrot::skin-tone-3:",
            ),
            ("fe80::a:b:c at 10:1:30", "fe80::a:b:c at 10:1:30"),
            ("note: x: y", "note: x: y"),
        ] {
            assert_eq!(rendered(&app, text), want);
        }
        assert_eq!(reaction_glyph("+1::skin-tone-3"), "\u{1f44d}\u{1f3fc}");
        assert_eq!(reaction_glyph("party_parrot"), ":party_parrot:");
    }

    // The same wire syntax appears in a search result and in the activity pane, so it is rendered
    // there too: a result that reads `<@U1>` is a result nobody can scan (review-log 369).
    #[test]
    fn a_search_result_renders_its_mention() {
        let mut app = crate::fixture::app();
        app.names.push(("U1".into(), "Alice Mehta".into()));
        app.search_open = true;
        app.search_query = "look".into();
        app.search_hits = vec![crate::app::SearchHit {
            channel_id: "C2".into(),
            channel_name: "general".into(),
            user_id: Some("U1".into()),
            ts: "1766000100.000200".into(),
            text: "<@U1> look at this".into(),
        }];
        let frame = frame_text(&app);
        // The result column is narrow, so the name is cut - but what is there is a name, not the
        // wire form, and that is the thing this holds.
        assert!(
            frame.contains("@Alice"),
            "the mention is a name:\n{}",
            frame
        );
        assert!(!frame.contains("<@"), "and not the wire form:\n{}", frame);
    }

    // A code span on a one-line row loses its backticks: the markers are Slack's syntax, not the
    // person's words (review-log 371).
    #[test]
    fn a_code_span_draws_without_its_backticks() {
        let mut app = crate::fixture::app();
        app.set_messages(vec![oblak_store::Message::text(
            "C2",
            "1766700003.000100",
            "alice",
            "run `cargo test` first",
        )]);
        let frame = frame_text(&app);
        assert!(
            frame.contains("cargo test"),
            "the words are there:\n{}",
            frame
        );
        assert!(!frame.contains('`'), "and no backtick is:\n{}", frame);
    }

    // A fenced block read in full gets the `│` edge and its language label, and the code inside
    // it is drawn on its own background (ui-spec 7.5).
    #[test]
    fn a_fence_draws_with_an_edge_and_its_language() {
        let mut app = crate::fixture::app();
        let mut m = oblak_store::Message::text(
            "C2",
            "1766700004.000100",
            "alice",
            "run this:\n```sh\ncargo fmt --all\n```",
        );
        m.text = "run this:\n```sh\ncargo fmt --all\n```".into();
        app.set_messages(vec![m]);
        app.expanded = Some("1766700004.000100".into());
        let frame = frame_text(&app);
        assert!(
            frame.contains("│ sh"),
            "the language label is on the edge:\n{}",
            frame
        );
        assert!(
            frame.contains("│ cargo fmt --all"),
            "the code is behind the edge:\n{}",
            frame
        );
        assert!(
            !frame.contains("```"),
            "and the fence markers are gone:\n{}",
            frame
        );
    }

    // `*bold*` is bold on screen and its markers are gone; `_italic_` loses its markers and draws
    // plain, because a terminal has no italic to give it (ui-spec 7.5, review-log 372).
    #[test]
    fn bold_is_bold_and_the_markers_are_gone() {
        let mut app = crate::fixture::app();
        app.set_messages(vec![oblak_store::Message::text(
            "C2",
            "1766700005.000100",
            "alice",
            "this is *important* and this is _quiet_",
        )]);
        let mut term = Terminal::new(TestBackend::new(100, 30)).expect("backend");
        term.draw(|f| draw(f, &app)).expect("draw");
        let buf = term.backend().buffer().clone();
        let mut rows: Vec<String> = Vec::new();
        for y in 0..30u16 {
            let mut line = String::new();
            for x in 0..100u16 {
                line.push_str(buf[(x, y)].symbol());
            }
            rows.push(line);
        }
        let text = rows.join("\n");
        assert!(text.contains("important"), "the word is there:\n{}", text);
        assert!(!text.contains('*'), "and no marker is:\n{}", text);
        assert!(
            text.contains("quiet"),
            "the italic words are there:\n{}",
            text
        );
        assert!(!text.contains('_'), "and its markers are gone:\n{}", text);
        // The bold word is bold where it is drawn, not only missing its asterisks.
        let y = rows
            .iter()
            .position(|r| r.contains("important"))
            .expect("the row is on screen") as u16;
        let x = rows[y as usize]
            .find("important")
            .expect("the word is in the row") as u16;
        assert!(
            buf[(x, y)]
                .modifier
                .contains(ratatui::style::Modifier::BOLD),
            "the word is bold on screen"
        );
        let quiet = rows[y as usize].find("quiet").expect("the quiet word") as u16;
        assert!(
            !buf[(quiet, y)]
                .modifier
                .contains(ratatui::style::Modifier::BOLD),
            "and the italic one is plain"
        );
    }

    // A message read in full draws the same runs the row does, so a bold word stays bold where it
    // lands (review-log 373). Before this the expanded body was one flat string per line and every
    // style but a code span was lost the moment a person opened the message.
    #[test]
    fn a_message_read_in_full_keeps_its_bold() {
        let mut app = crate::fixture::app();
        app.set_messages(vec![oblak_store::Message::text(
            "C2",
            "1766700006.000100",
            "alice",
            "this is *important* in full",
        )]);
        app.expanded = Some("1766700006.000100".into());
        let mut term = Terminal::new(TestBackend::new(100, 30)).expect("backend");
        term.draw(|f| draw(f, &app)).expect("draw");
        let buf = term.backend().buffer().clone();
        let mut rows: Vec<String> = Vec::new();
        for y in 0..30u16 {
            let mut line = String::new();
            for x in 0..100u16 {
                line.push_str(buf[(x, y)].symbol());
            }
            rows.push(line);
        }
        let text = rows.join("\n");
        assert!(
            !text.contains('*'),
            "no marker reaches the screen:\n{}",
            text
        );
        let y = rows
            .iter()
            .rposition(|r| r.contains("important"))
            .expect("the word is on screen") as u16;
        let row = rows[y as usize].clone();
        let x = row.find("important").expect("the word is in the line") as u16;
        assert!(
            buf[(x, y)]
                .modifier
                .contains(ratatui::style::Modifier::BOLD),
            "the word is bold in the message read in full: {}",
            row
        );
        let plain = row.find("in full").expect("the words after it") as u16;
        assert!(
            !buf[(plain, y)]
                .modifier
                .contains(ratatui::style::Modifier::BOLD),
            "and the words around it are not"
        );
    }

    // A line a person quoted draws behind the `│` edge in the dim colour when the message is read
    // in full, the `>` marker never reaches the screen, and the line after it is not quoted
    // (ui-spec 7.5, review-log 373).
    #[test]
    fn a_quote_read_in_full_gets_its_edge() {
        let mut app = crate::fixture::app();
        app.set_messages(vec![oblak_store::Message::text(
            "C2",
            "1766700007.000100",
            "alice",
            "> the deploy went out at five\nchecking the queue now",
        )]);
        app.expanded = Some("1766700007.000100".into());
        let mut term = Terminal::new(TestBackend::new(100, 30)).expect("backend");
        term.draw(|f| draw(f, &app)).expect("draw");
        let buf = term.backend().buffer().clone();
        let mut rows: Vec<String> = Vec::new();
        for y in 0..30u16 {
            let mut line = String::new();
            for x in 0..100u16 {
                line.push_str(buf[(x, y)].symbol());
            }
            rows.push(line);
        }
        let text = rows.join("\n");
        assert!(!text.contains('>'), "the marker is gone:\n{}", text);
        let y = rows
            .iter()
            .rposition(|r| r.contains("the deploy went out at five"))
            .expect("the quoted words are on screen") as u16;
        let row = rows[y as usize].clone();
        assert!(
            row.contains("│ the deploy went out at five"),
            "the quote sits behind its edge: {}",
            row
        );
        // The edge this test is about is the one in front of the quoted words, not the sidebar's own
        // edge earlier in the row (review-log 494).
        // `find` answers a byte offset and this row now carries a `│` earlier in it, which is three
        // bytes: the column is the number of characters before the match, not the byte count
        // (review-log 494).
        let byte = row
            .find("│ the deploy went out at five")
            .expect("the edge is in the row");
        let x = row[..byte].chars().count() as u16;
        assert_eq!(buf[(x, y)].fg, palette::dim(), "the edge is the dim colour");
        let after = rows
            .iter()
            .rposition(|r| r.contains("checking the queue now"))
            .expect("the line after the quote");
        // The pane's own text, right of the sidebar's edge: that edge is a `│` in every row and is
        // not part of the quote (review-log 494).
        let after_text = rows[after]
            .split_once('│')
            .map(|(_, rest)| rest)
            .unwrap_or(&rows[after]);
        assert!(
            !after_text.contains('│'),
            "the line after the quote is not part of it: {}",
            rows[after]
        );
    }

    // 10.22's key answers on the status line, and a line that cut that answer to `no…` said nothing
    // at all: at 24 columns the left end gives way to the message instead (review-log 646).
    #[test]
    fn the_status_line_keeps_its_words_at_a_narrow_window() {
        let mut app = crate::fixture::app();
        app.status = "no link on this message".into();
        let mut term = Terminal::new(TestBackend::new(24, 14)).expect("backend");
        term.draw(|f| draw(f, &app)).expect("draw");
        let buf = term.backend().buffer().clone();
        let mut last = String::new();
        for x in 0..24u16 {
            last.push_str(buf[(x, 13)].symbol());
        }
        assert!(
            last.contains("no link"),
            "the answer survives the narrow window: {:?}",
            last
        );
    }

    // 10.22 draws a link preview under the body: the title with where it came from on one line,
    // its text on the next, both dim and both inside the pane (review-log 644).
    #[test]
    fn a_link_preview_is_two_lines_under_the_body() {
        let mut app = crate::fixture::app();
        let mut m =
            oblak_store::Message::text("C2", "1766700010.000100", "alice", "the deck is up");
        m.cards.push(oblak_store::Card {
            title: "Deck final (PDF)".into(),
            link: "https://files.example.com/deck-final.pdf".into(),
            service: "files.example.com".into(),
            text: "The final deck, ready to send.".into(),
        });
        app.set_messages(vec![m]);
        let mut term = Terminal::new(TestBackend::new(100, 30)).expect("backend");
        term.draw(|f| draw(f, &app)).expect("draw");
        let buf = term.backend().buffer().clone();
        let mut rows: Vec<String> = Vec::new();
        for y in 0..30u16 {
            let mut line = String::new();
            for x in 0..100u16 {
                line.push_str(buf[(x, y)].symbol());
            }
            rows.push(line);
        }
        let text = rows.join("\n");
        assert!(
            text.contains("\u{25b8} Deck final (PDF) \u{00b7} files.example.com"),
            "the card names its title and its source:\n{}",
            text
        );
        assert!(
            text.contains("The final deck, ready to send."),
            "and its text is under it:\n{}",
            text
        );
    }
    // A card with no title is named by the host it points at, and a line too narrow for the source
    // keeps the title alone rather than cutting both halves of the line (review-log 644).
    #[test]
    fn a_card_with_no_title_is_named_by_its_host() {
        let bare = oblak_store::Card {
            title: String::new(),
            link: "https://www.example.com/post/123?ref=x".into(),
            text: String::new(),
            service: String::new(),
        };
        assert_eq!(
            card_lines(&[bare], 60),
            vec!["\u{25b8} example.com".to_string()],
            "the host stands in for the title, without the www"
        );
        let deck = oblak_store::Card {
            title: "Deck final (PDF)".into(),
            link: "https://files.example.com/x".into(),
            text: "The final deck, ready to send.".into(),
            service: "files.example.com".into(),
        };
        let narrow = card_lines(&[deck], 16);
        assert_eq!(narrow.len(), 2, "the title and the text: {:?}", narrow);
        for line in &narrow {
            assert!(
                crate::text::width(line) <= 16,
                "{:?} fits sixteen columns",
                line
            );
        }
        assert!(
            !narrow[0].contains('\u{00b7}'),
            "no room for the source at sixteen: {:?}",
            narrow
        );
    }
    // A message with a line break is still one row: the break becomes a space, not a cell holding a
    // newline, and the two lines do not run together (review-log 373).
    #[test]
    fn a_multi_line_message_is_one_row_with_spaces_between_the_lines() {
        let mut app = crate::fixture::app();
        app.set_messages(vec![oblak_store::Message::text(
            "C2",
            "1766700008.000100",
            "alice",
            "first line\nsecond line",
        )]);
        let mut term = Terminal::new(TestBackend::new(100, 30)).expect("backend");
        term.draw(|f| draw(f, &app)).expect("draw");
        let buf = term.backend().buffer().clone();
        let mut rows: Vec<String> = Vec::new();
        for y in 0..30u16 {
            let mut line = String::new();
            for x in 0..100u16 {
                line.push_str(buf[(x, y)].symbol());
            }
            rows.push(line);
        }
        let text = rows.join("\n");
        assert!(
            text.contains("first line second line"),
            "the lines are one row and keep their words apart:\n{}",
            text
        );
    }
    // A preference's name comes off the wire and can be longer than the column the list was built
    // with: the value keeps its own space on the row rather than running into the name
    // (review-log 374).
    #[test]
    fn a_long_preference_name_keeps_its_value_apart() {
        let mut app = crate::fixture::app();
        app.prefs = vec![
            ("notifications.thread_replies".to_string(), true),
            ("notifications.mentions".to_string(), false),
        ];
        app.settings_open = true;
        app.settings_cursor = app
            .settings()
            .iter()
            .position(|s| matches!(s.kind, SettingKind::Pref))
            .expect("the preference rows are in the list");
        let mut term = Terminal::new(TestBackend::new(100, 30)).expect("backend");
        term.draw(|f| draw(f, &app)).expect("draw");
        let buf = term.backend().buffer().clone();
        let mut rows: Vec<String> = Vec::new();
        for y in 0..30u16 {
            let mut line = String::new();
            for x in 0..100u16 {
                line.push_str(buf[(x, y)].symbol());
            }
            rows.push(line);
        }
        let row = rows
            .iter()
            .find(|r| r.contains("notifications.thread_replies"))
            .expect("the preference row is on screen")
            .clone();
        let name = "notifications.thread_replies";
        let at = row.find(name).expect("the name") + name.len();
        assert_eq!(
            row.as_bytes()[at] as char,
            ' ',
            "the name and the value are apart: {}",
            row
        );
        assert!(row.contains(" on "), "and the value is on: {}", row);
    }
    // 10.7 draws an attachment as a card: a box with the name on the left and the pixel size and
    // weight on the right, and the key that saves it under the box (review-log 375).
    #[test]
    fn the_attachment_card_is_a_box_with_its_size_in_it() {
        let mut app = crate::fixture::app();
        let mut m = oblak_store::Message::text(
            "C2",
            "1766700009.000100",
            "alice",
            "here is the screenshot",
        );
        m.files.push(oblak_store::FileRef {
            id: "F1".into(),
            name: "screen.png".into(),
            size: 20480,
            mimetype: "image/png".into(),
            width: 1920,
            height: 1080,
        });
        app.set_messages(vec![m]);
        app.expanded = Some("1766700009.000100".into());
        let mut term = Terminal::new(TestBackend::new(100, 30)).expect("backend");
        term.draw(|f| draw(f, &app)).expect("draw");
        let buf = term.backend().buffer().clone();
        let mut rows: Vec<String> = Vec::new();
        for y in 0..30u16 {
            let mut line = String::new();
            for x in 0..100u16 {
                line.push_str(buf[(x, y)].symbol());
            }
            rows.push(line);
        }
        let text = rows.join("\n");
        let top = rows
            .iter()
            .position(|r| r.contains('\u{250c}'))
            .expect("the card has a top border") as usize;
        assert!(
            rows[top + 1].contains("\u{25a4} screen.png"),
            "the name is inside the box:\n{}",
            text
        );
        assert!(
            rows[top + 1].contains("1920x1080 \u{b7} 20 KB"),
            "and the weight and the pixel size are on the right:\n{}",
            rows[top + 1]
        );
        assert!(
            rows[top + 2].contains('\u{2514}'),
            "and the box closes under the card line:\n{}",
            text
        );
        let box_width = |s: &str, open: char, close: char| -> usize {
            let a = s.find(open).expect("the box opens");
            let b = s.find(close).expect("the box closes");
            s[a..b + close.len_utf8()].chars().count()
        };
        assert_eq!(
            box_width(&rows[top], '\u{250c}', '\u{2510}'),
            box_width(&rows[top + 2], '\u{2514}', '\u{2518}'),
            "the box is square: {:?} then {:?}",
            rows[top],
            rows[top + 2]
        );
        assert!(
            rows[top + 3].contains("o saves it"),
            "and the key that saves it is under the box:\n{}",
            rows[top + 3]
        );
    }

    // A message with no file gets no card: the box belongs to the attachment, not the message.
    #[test]
    fn a_message_with_no_file_has_no_card() {
        let mut app = crate::fixture::app();
        app.set_messages(vec![oblak_store::Message::text(
            "C2",
            "1766700010.000100",
            "alice",
            "just words",
        )]);
        app.expanded = Some("1766700010.000100".into());
        let mut term = Terminal::new(TestBackend::new(100, 30)).expect("backend");
        term.draw(|f| draw(f, &app)).expect("draw");
        let buf = term.backend().buffer().clone();
        let mut text = String::new();
        for y in 0..30u16 {
            for x in 0..100u16 {
                text.push_str(buf[(x, y)].symbol());
            }
            text.push('\n');
        }
        assert!(!text.contains('\u{250c}'), "no card box:\n{}", text);
        assert!(!text.contains("o saves it"), "and no save hint");
    }
    // A file being saved says how far it has got, and a host that did not say how big the file is
    // gets no number rather than `0%` (review-log 378).
    #[test]
    fn a_save_says_how_far_it_has_got() {
        let mut app = crate::fixture::app();
        app.save_name = Some("big.iso".to_string());
        app.save_percent = Some(42);
        let text = frame_text(&app);
        assert!(text.contains("⇣ big.iso  42%"), "the save line:\n{}", text);
        assert!(text.contains("saving"), "and it says what it is doing");
        app.save_percent = None;
        let unknown = frame_text(&app);
        assert!(
            unknown.contains("⇣ big.iso…"),
            "no percent without a length:\n{}",
            unknown
        );
        assert!(!unknown.contains("42%"), "and no leftover number");
    }
    // 10.7's `saved` and `failed` states live on the card, not only in the status line: the card is
    // where the key was pressed, and the key that failed is the key that tries again
    // (review-log 379).
    #[test]
    fn a_card_says_where_it_went_and_when_it_failed() {
        let mut app = crate::fixture::app();
        let mut m = oblak_store::Message::text("C2", "1766700030.000100", "alice", "here");
        m.files.push(oblak_store::FileRef {
            id: "F1".into(),
            name: "runbook.pdf".into(),
            size: 412000,
            mimetype: "application/pdf".into(),
            ..Default::default()
        });
        app.set_messages(vec![m]);
        app.expanded = Some("1766700030.000100".into());

        let plain = frame_text(&app);
        assert!(
            plain.contains("\u{23ce} open \u{b7} o saves it"),
            "the card names both keys:\n{}",
            plain
        );

        app.saved = Some(("F1".into(), "C:/Temp/runbook.pdf".into()));
        let saved = frame_text(&app);
        assert!(
            saved.contains("\u{2713} C:/Temp/runbook.pdf"),
            "a saved card says where it went:\n{}",
            saved
        );

        app.saved = None;
        app.save_error = Some(("F1".into(), "download failed with status 403".into(), true));
        let failed = frame_text(&app);
        assert!(
            failed.contains("\u{2715} failed: download failed with status 403"),
            "a failed card says what happened:\n{}",
            failed
        );
        assert!(
            failed.contains("\u{23ce} retry"),
            "and that the same key tries again:\n{}",
            failed
        );
    }
    // A picture the terminal cannot draw says so on its card, instead of looking like a file whose
    // preview has not arrived yet (ui-spec 10.7, review-log 380).
    #[test]
    fn a_picture_that_cannot_be_drawn_says_so() {
        let mut app = crate::fixture::app();
        let mut m = oblak_store::Message::text("C2", "1766700040.000100", "alice", "look");
        m.files.push(oblak_store::FileRef {
            id: "F1".into(),
            name: "loop.gif".into(),
            size: 20480,
            mimetype: "image/gif".into(),
            ..Default::default()
        });
        app.set_messages(vec![m]);
        app.expanded = Some("1766700040.000100".into());
        let text = frame_text(&app);
        assert!(
            text.contains("no preview in a terminal"),
            "the card says why there is no picture:\n{}",
            text
        );
        assert!(
            text.contains("\u{23ce} open"),
            "and keeps the key that opens it"
        );
    }

    // A file that is too big is said in the client's own words and offers no key, because the
    // answer will be the same however many times it is asked (review-log 380).
    #[test]
    fn a_file_that_is_too_big_offers_no_retry() {
        let mut app = crate::fixture::app();
        let mut m = oblak_store::Message::text("C2", "1766700041.000100", "alice", "look");
        m.files.push(oblak_store::FileRef {
            id: "F1".into(),
            name: "huge.iso".into(),
            size: 900_000_000,
            mimetype: "application/octet-stream".into(),
            ..Default::default()
        });
        app.set_messages(vec![m]);
        app.expanded = Some("1766700041.000100".into());
        app.save_error = Some(("F1".into(), "too big for Slack".into(), false));
        let text = frame_text(&app);
        assert!(
            text.contains("\u{2715} too big for Slack"),
            "the card says it plainly:\n{}",
            text
        );
        assert!(
            !text.contains("retry"),
            "and offers no key that cannot help:\n{}",
            text
        );
    }
    // A frame drawn on a 256-colour terminal asks for no 24-bit colour anywhere: the palette and a
    // picture's pixels go through the same fallback, so the screen cannot be half-converted
    // (review-log 381).
    #[test]
    fn a_256_colour_terminal_gets_no_rgb_in_the_frame() {
        let _turn = crate::palette::test_lock::take();
        let before = crate::palette::depth();
        crate::palette::set_depth(crate::palette::Depth::Ansi256);
        let app = crate::fixture::app();
        let mut term = Terminal::new(TestBackend::new(100, 30)).expect("backend");
        term.draw(|f| draw(f, &app)).expect("draw");
        let buf = term.backend().buffer().clone();
        let mut rgb = 0;
        for y in 0..30u16 {
            for x in 0..100u16 {
                let cell = &buf[(x, y)];
                for colour in [cell.fg, cell.bg] {
                    if matches!(colour, ratatui::style::Color::Rgb(..)) {
                        rgb += 1;
                    }
                }
            }
        }
        crate::palette::set_depth(before);
        assert_eq!(rgb, 0, "the frame asked for 24-bit colour {} times", rgb);
    }
    // A thread opened on a narrow window takes the whole width: at 40 columns the split left the
    // list with an author and a stamp and no words, and the thread's own line cut mid-word
    // (review-log 382).
    #[test]
    fn a_thread_on_a_narrow_window_takes_the_width() {
        let mut app = crate::fixture::app();
        app.set_messages(vec![
            oblak_store::Message::text("C2", "1766700050.000100", "alice", "the root of it"),
            oblak_store::Message::text("C2", "1766700051.000200", "bob", "another row here"),
        ]);
        app.thread_open = true;
        app.thread_root = Some("1766700050.000100".into());
        app.thread_messages = vec![oblak_store::Message::text(
            "C2",
            "1766700050.000100",
            "alice",
            "the root of it",
        )];
        let narrow = {
            let mut term = Terminal::new(TestBackend::new(40, 24)).expect("backend");
            term.draw(|f| draw(f, &app)).expect("draw");
            let buf = term.backend().buffer().clone();
            let mut text = String::new();
            for y in 0..24u16 {
                for x in 0..40u16 {
                    text.push_str(buf[(x, y)].symbol());
                }
                text.push('\n');
            }
            text
        };
        assert!(
            narrow.contains("the root of it"),
            "the thread is drawn whole:\n{}",
            narrow
        );
        assert!(
            !narrow.contains("another row here"),
            "and the list is not drawn beside it:\n{}",
            narrow
        );

        // Wide enough to split: the list keeps its words and the thread sits beside it.
        let mut term = Terminal::new(TestBackend::new(120, 24)).expect("backend");
        term.draw(|f| draw(f, &app)).expect("draw");
        let buf = term.backend().buffer().clone();
        let mut wide = String::new();
        for y in 0..24u16 {
            for x in 0..120u16 {
                wide.push_str(buf[(x, y)].symbol());
            }
            wide.push('\n');
        }
        assert!(
            wide.contains("another row here"),
            "the list is drawn:\n{}",
            wide
        );
        assert!(
            wide.contains("the root of it"),
            "beside the thread:\n{}",
            wide
        );
    }
    // A code span does not double the space beside it: the padding is there to keep its background
    // off the next word, and the text beside it already has one (review-log 383).
    #[test]
    fn a_code_span_does_not_double_its_space() {
        let mut app = crate::fixture::app();
        app.set_messages(vec![
            oblak_store::Message::text("C2", "1766700060.000100", "alice", "this is `code` here"),
            oblak_store::Message::text("C2", "1766700061.000200", "bob", "`code` starts it"),
            oblak_store::Message::text("C2", "1766700062.000300", "carol", "it ends with `code`"),
        ]);
        let text = frame_text(&app);
        assert!(
            text.contains("this is code here"),
            "one space beside the span:\n{}",
            text
        );
        assert!(!text.contains("this is  code"), "and never two:\n{}", text);
        assert!(
            text.contains("code starts it"),
            "at the start of a line:\n{}",
            text
        );
        assert!(
            text.contains("it ends with code"),
            "and at the end:\n{}",
            text
        );
    }
    // A narrow list footer drops the movement keys whole instead of cutting the way out mid-word
    // (review-log 553).
    #[test]
    fn a_narrow_list_footer_drops_the_movement_keys_not_half_the_way_out() {
        let keys = " ⏎ jump · j/k move · esc close";
        let short = " ⏎ jump · esc close";
        assert_eq!(
            list_footer(keys, 0, 0, 0, 40),
            keys,
            "wide keeps the movement keys"
        );
        assert_eq!(
            list_footer(keys, 0, 0, 0, 28),
            short,
            "narrow drops them whole"
        );
        // At 16 columns the action goes too, and the way out is what is left (review-log 635).
        assert_eq!(list_footer(keys, 0, 0, 0, 16), " esc close");
        let narrow = list_footer(keys, 0, 0, 0, 28);
        assert!(
            !narrow.contains('\u{2026}'),
            "and does not cut a key: {:?}",
            narrow
        );
        // Rows out of sight still come first, and the numbers are never the thing dropped.
        let counted = list_footer(keys, 3, 5, 10, 24);
        assert!(counted.contains("3 above"), "{:?}", counted);
        assert!(counted.contains("2 below"), "{:?}", counted);
    }

    // The channel info footer keeps its way out whole in a narrow box: at 30 columns it read
    // `esc c...` when the line was cut to width (review-log 560).
    #[test]
    fn the_channel_info_footer_keeps_its_way_out() {
        let mut app = crate::fixture::app();
        app.info_open = true;
        let mut term = Terminal::new(TestBackend::new(30, 10)).expect("backend");
        term.draw(|f| draw(f, &app)).expect("draw");
        let buf = term.backend().buffer().clone();
        let mut frame = String::new();
        for y in 0..10u16 {
            for x in 0..30u16 {
                frame.push_str(buf[(x, y)].symbol());
            }
            frame.push('\n');
        }
        assert!(
            frame.contains("esc closes"),
            "the way out is whole:\n{}",
            frame
        );
        assert!(
            frame.contains("m members"),
            "and so is the count key:\n{}",
            frame
        );
    }

    // The diagnostics footer keeps both keys whole in a narrow box: at 30 columns it read
    // `esc clos` when it was one cut line (review-log 558).
    // At 24x14 the diagnostics box gives 16 columns and the pane read `sidecar`, `protocol`, `state`,
    // `socket` and no facts: the fixed sixteen-column label left the value nothing (review-log 630).
    // At 24x14 the channel info pane read `channel     \u2026`, `kind        \u2026`: a fixed twelve-column
    // label in a sixteen-column box left the value nothing (review-log 636).
    #[test]
    fn the_info_label_column_gives_way_to_the_value() {
        assert_eq!(info_label_width(80), 12);
        assert_eq!(info_label_width(24), 12);
        assert_eq!(info_label_width(16), 8);
        assert_eq!(info_label_width(10), 4);
        for width in [80usize, 24, 16, 10] {
            let label = info_label_width(width);
            assert!(label + 6 <= width, "{} wide leaves a value column", width);
        }
    }

    #[test]
    fn the_diagnostics_label_column_gives_way_to_the_value() {
        assert_eq!(diagnostics_label_width(80), 16);
        assert_eq!(diagnostics_label_width(24), 16);
        assert_eq!(diagnostics_label_width(16), 8);
        assert_eq!(diagnostics_label_width(10), 4);
        for width in [80usize, 24, 16, 10] {
            let label = diagnostics_label_width(width);
            assert!(label + 6 <= width, "{} wide leaves a value column", width);
        }
    }

    #[test]
    fn the_diagnostics_footer_wraps_in_a_narrow_box() {
        let mut app = crate::fixture::app();
        app.diag_open = true;
        let mut term = Terminal::new(TestBackend::new(30, 10)).expect("backend");
        term.draw(|f| draw(f, &app)).expect("draw");
        let buf = term.backend().buffer().clone();
        let mut frame = String::new();
        for y in 0..10u16 {
            for x in 0..30u16 {
                frame.push_str(buf[(x, y)].symbol());
            }
            frame.push('\n');
        }
        assert!(
            frame.contains("esc closes"),
            "the way out is whole:\n{}",
            frame
        );
        assert!(
            frame.contains("y copies"),
            "and so is the copy key:\n{}",
            frame
        );
    }

    // A hint cut by a narrow box ends with an ellipsis, not on the separator it stopped at: `esc
    // ·` reads as truncated rather than cut (review-log 384). Proved on the function that decides
    // the cut: the emoji grid's footer takes a second row now instead of being cut (review-log
    // 551), and the overlays that still cut route their footers through this.
    // The activity pane's two rows, at the width the 40x20 frame actually gets: each row drops its
    // own middle keys before the ellipsis takes the way out (review-log 599).
    // At 24x14 an expanded activity message row was built for a 55-column pane and the box cut it
    // mid-word with no mark (review-log 633).
    // The heads of the panes that are drawn in a box get 16 columns at 24x14, and each of them was
    // cut mid-word there before it had a ladder (review-log 622 to 633). This is the guard: a new
    // head that does not fit its narrow box fails here rather than in a frame nobody looked at.
    #[test]
    fn every_narrow_line_fits_sixteen_columns() {
        let mut app = crate::fixture::app();
        app.reacting = true;
        let heads: Vec<(&str, String)> = vec![
            ("activity counts", activity_counts("3", "2", "14", 16)),
            ("help head", help_head(1, 3, None, 16)),
            ("help head filtered", help_head(2, 4, Some(12), 16)),
            ("emoji title", emoji_title(&app, 16)),
            ("attach head", pick_head("/Users/a/crates", 16)),
            ("composer hint", composer_hint(true, 16)),
            ("drafts keys", drafts_keys(16)),
            ("search footer", search_hint(16)),
            (
                "list footer",
                list_footer(
                    " \u{23ce} jump \u{00b7} j/k move \u{00b7} esc close",
                    0,
                    0,
                    0,
                    16,
                ),
            ),
            (
                "activity message row",
                activity_message_row("alice", "the deploy is done", true, 16),
            ),
            ("person keys", person_keys(false, 16)),
            ("settings keys", settings_keys(16)),
            ("dead sentence", dead_sentence(16)),
            ("signed out sentence", signed_out_sentence(16)),
        ];
        for (name, line) in heads {
            assert!(
                crate::text::width(&line) <= 16,
                "{} fits sixteen: {:?}",
                name,
                line
            );
            assert!(
                crate::text::width(&line) >= 4,
                "{} still names something: {:?}",
                name,
                line
            );
        }
    }

    #[test]
    fn the_activity_message_row_fits_the_box() {
        let wide = activity_message_row("alice", "the deploy is done", false, 80);
        assert!(wide.contains("the deploy is done"), "{:?}", wide);
        let narrow = activity_message_row("alice", "the deploy is done", false, 16);
        assert!(crate::text::width(&narrow) <= 16, "{:?}", narrow);
        assert!(narrow.contains('\u{2026}'), "{:?}", narrow);
        for width in [80usize, 40, 24, 16, 12] {
            let row = activity_message_row("alice", "the deploy is done", true, width);
            assert!(
                crate::text::width(&row) <= width,
                "{:?} fits {}",
                row,
                width
            );
        }
    }

    #[test]
    fn the_activity_counts_fit_the_box() {
        // At 24x14 the box gives the counts 16 columns and the line was clipped to
        // `threads 0 · men` (review-log 625).
        assert_eq!(
            activity_counts("3", "2", "14", 80),
            " threads 3 · mentions 2 · unreads 14"
        );
        assert_eq!(
            activity_counts("3", "2", "14", 24),
            " thr 3 · men 2 · unr 14"
        );
        assert_eq!(activity_counts("3", "2", "14", 16), " thr 3 · men 2");
        assert!(activity_counts("3", "2", "14", 10).contains('…'));
        for width in [80usize, 36, 24, 16, 10, 6] {
            let line = activity_counts("3", "2", "14", width);
            assert!(
                crate::text::width(&line) <= width,
                "{:?} fits {}",
                line,
                width
            );
        }
    }

    #[test]
    fn the_activity_keys_never_cut_the_way_out() {
        let wide = activity_keys(80);
        assert!(
            wide[0].contains("o channel") && wide[0].contains("m read"),
            "{:?}",
            wide
        );
        assert!(wide[1].contains("j/k move"), "{:?}", wide);
        // Narrower than the full rows: the middle keys go before the ellipsis takes the way out.
        for width in [40usize, 29, 24, 18] {
            let rows = activity_keys(width);
            for row in rows.iter() {
                assert!(!row.contains('…'), "{} wide: {:?}", width, rows);
            }
            assert!(rows[0].contains("open"), "{} wide: {:?}", width, rows);
            assert!(rows[1].contains("esc close"), "{} wide: {:?}", width, rows);
        }
        // At the narrowest width that still holds a row, the way out is all that is left.
        assert_eq!(activity_keys(18)[1], " esc close");
        // At 16 columns the first row keeps its action and drops the keys beside it, whole
        // (review-log 624).
        assert_eq!(activity_keys(16)[0], " ⏎ open");
        assert!(!activity_keys(16)[0].contains('…'));
        // `⏎ open` plus its leading space is seven columns, so the cut starts below that.
        assert_eq!(activity_keys(7)[0], " ⏎ open");
        assert!(activity_keys(6)[0].contains('…'), "{:?}", activity_keys(6));
    }

    // The drafts footer was clipped by the box to `esc clo` at 40 columns: no ellipsis, no way out
    // (review-log 600).
    #[test]
    fn the_drafts_keys_name_the_way_out_at_sixteen_columns() {
        // At 24x14 the drafts key line read `⏎ open · esc c…` (review-log 623).
        for w in [16usize, 14, 13, 10] {
            let line = drafts_keys(w);
            assert!(
                crate::text::width(&line) <= w,
                "{:?} fits {}: {}",
                line,
                w,
                line
            );
            assert!(
                line.contains("esc"),
                "the way out is named at {}: {}",
                w,
                line
            );
        }
        assert_eq!(drafts_keys(16), " ⏎ open · esc");
        assert!(!drafts_keys(16).contains('…'));
    }

    #[test]
    fn the_drafts_keys_keep_the_way_out_whole() {
        assert_eq!(drafts_keys(80), " ⏎ open · j/k move · esc close");
        // 29 is the inner width the 40x20 box gives: the full row is 30 and no longer fits.
        assert_eq!(drafts_keys(29), " ⏎ open · esc close");
        assert!(!drafts_keys(29).contains('…'));
        // Below the short row the third rung keeps the action and the way out; the cut is marked
        // only below that (review-log 623).
        assert_eq!(drafts_keys(14), " ⏎ open · esc");
        assert!(drafts_keys(9).contains('…'), "{:?}", drafts_keys(9));
    }

    // At 40 columns the help footer was cut to `j/k pages · / searches · e…`, which took the way
    // out with it (review-log 601).
    // At 24x14 the help header read `keys · page 1 o` (review-log 626).
    // At 24x14 the composer is 21 columns and its placeholder read ` react to this messag`
    // (review-log 627).
    #[test]
    fn the_composer_hint_fits_the_composer() {
        assert_eq!(composer_hint(true, 40), " react to this message");
        assert_eq!(composer_hint(true, 21), " react to this");
        assert_eq!(composer_hint(false, 21), " attach a file");
        assert!(composer_hint(true, 10).contains('…'));
        for width in [40usize, 21, 14, 10, 4] {
            assert!(
                crate::text::width(&composer_hint(true, width)) <= width,
                "{} wide",
                width
            );
            assert!(
                crate::text::width(&composer_hint(false, width)) <= width,
                "{} wide",
                width
            );
        }
    }

    #[test]
    fn the_help_head_fits_the_box() {
        assert_eq!(help_head(1, 3, None, 80), " keys · page 1 of 3");
        assert_eq!(help_head(1, 3, None, 16), " page 1/3");
        assert_eq!(
            help_head(2, 4, Some(12), 80),
            " keys · 12 matching · page 2 of 4"
        );
        assert_eq!(help_head(2, 4, Some(12), 16), " 12 · page 2/4");
        assert!(help_head(1, 3, None, 6).contains('…'));
        for width in [80usize, 18, 16, 12, 9, 6] {
            let line = help_head(1, 3, None, width);
            assert!(
                crate::text::width(&line) <= width,
                "{:?} fits {}",
                line,
                width
            );
        }
    }

    #[test]
    fn the_help_hint_keeps_the_way_out() {
        assert_eq!(help_hint(false, 80), " j/k pages · / searches · esc closes");
        assert_eq!(help_hint(false, 30), " j/k pages · esc closes");
        assert_eq!(help_hint(false, 14), " j/k · esc");
        assert_eq!(help_hint(true, 30), " type to search · esc clears");
        assert_eq!(help_hint(true, 12), " type · esc");
        for width in [30usize, 14, 12] {
            assert!(!help_hint(false, width).contains('…'), "{} wide", width);
            assert!(!help_hint(true, width).contains('…'), "{} wide", width);
        }
    }

    // At 40 columns the person card's footer was clipped to `esc` - the way out named and then cut
    // (review-log 602).
    #[test]
    fn the_person_card_keeps_its_way_out() {
        assert_eq!(
            person_keys(false, 80),
            " ⏎ message · @ mention · esc closes"
        );
        assert_eq!(person_keys(false, 28), " ⏎ message · esc closes");
        assert_eq!(person_keys(false, 14), " ⏎ · esc");
        assert_eq!(person_keys(true, 14), " esc closes");
        for width in [28usize, 14] {
            assert!(!person_keys(false, width).contains('…'), "{} wide", width);
        }
    }

    // At 40 columns the emoji overlay named `1-6 tone` and `type to filter` and never named how to
    // leave: `esc cancel` was last in the list, and the tail is what goes (review-log 603).
    #[test]
    fn the_emoji_footer_keeps_the_way_out() {
        for insert in [true, false] {
            let wide = emoji_footer_rows(insert, 80).join(" ");
            assert!(wide.contains("esc cancel"), "{} wide: {}", insert, wide);
            assert!(wide.contains("type to filter"), "{} wide: {}", insert, wide);
            // 18 and 14 are below what the two rows hold: the fill drops the exit, and the short
            // row puts it back with the label cut to `esc` (review-log 616).
            for width in [18usize] {
                let short = emoji_footer_rows(insert, width).join(" ");
                assert!(short.contains("esc"), "{} at {}: {}", insert, width, short);
            }
            let narrow = emoji_footer_rows(insert, 28).join(" ");
            assert!(
                narrow.contains("esc cancel"),
                "{} at 28: {}",
                insert,
                narrow
            );
            let joined = emoji_footer_rows(insert, 28).join(" ");
            assert!(!joined.contains('…'), "{} at 28: {}", insert, joined);
        }
    }

    // At 40 columns the picker's line was cut to `\u2026 backspace` and named no way out (review-log
    // 605).
    #[test]
    fn the_picker_hint_keeps_the_way_out() {
        assert_eq!(
            pick_hint(false, 80),
            " ⏎ take · type to narrow · backspace up · esc cancel"
        );
        // 40 columns is what the box gets at 40x20: the middle key may go, the way out stays.
        for width in [40usize, 24] {
            assert!(
                pick_hint(false, width).contains("esc cancel"),
                "{} wide: {:?}",
                width,
                pick_hint(false, width)
            );
            assert!(
                pick_hint(true, width).contains("esc cancel"),
                "{} wide: {:?}",
                width,
                pick_hint(true, width)
            );
        }
        assert_eq!(pick_hint(false, 24), " ⏎ take · esc cancel");
        for width in [40usize, 24] {
            assert!(!pick_hint(false, width).contains('…'), "{} wide", width);
            assert!(!pick_hint(true, width).contains('…'), "{} wide", width);
            assert!(
                pick_hint(false, width).contains("esc cancel"),
                "{} wide",
                width
            );
            // The row that comes back has to fit: a ladder that returns the full row at a narrow
            // width is a line the box cuts, which is the defect this test is for.
            for hint in [pick_hint(false, width), pick_hint(true, width)] {
                assert!(
                    crate::text::width(&hint) <= width || hint.contains('…'),
                    "{} wide: {:?}",
                    width,
                    hint
                );
            }
        }
    }

    // At 40 columns the detail box cut the ts mid-number to `1766001400.00` with no sign (review-log
    // 606).
    #[test]
    fn the_detail_rows_mark_their_cut() {
        let lines = vec![
            "#general · ts 1766001400.001500".to_string(),
            "author bob".to_string(),
        ];
        let wide = detail_rows(&lines, 80);
        assert!(wide[0].contains("1766001400.001500"), "{:?}", wide);
        let narrow = detail_rows(&lines, 28);
        assert!(
            narrow[0].ends_with(' '),
            "the padding stays: {:?}",
            narrow[0]
        );
        assert!(narrow[0].contains('…'), "{:?}", narrow);
        assert_eq!(narrow[1], " author bob ");
        for row in &narrow {
            assert!(
                crate::text::width(row) <= 28,
                "{:?} is wider than the box",
                row
            );
        }
    }

    // The rule his 607 call set, as a guard rather than as eight separate tests: a pane's key line
    // names the way out at every width, and the narrowest rung shortens its labels rather than
    // dropping the key that does the pane's job (review-log 608, 609). A new footer added without a
    // ladder fails here at the first width it is cut.
    #[test]
    fn every_footer_rung_names_the_way_out() {
        for width in [60usize, 40, 30, 22, 18] {
            let lines: Vec<(String, String)> = vec![
                ("browse".into(), browse_keys(width)),
                ("settings".into(), settings_keys(width)),
                ("drafts".into(), drafts_keys(width)),
                ("help".into(), help_hint(false, width)),
                ("help search".into(), help_hint(true, width)),
                ("person".into(), person_keys(false, width)),
                ("picker".into(), pick_hint(false, width)),
                ("react".into(), pick_hint(true, width)),
                ("workspaces".into(), workspaces_keys(width)),
                ("search".into(), search_hint(width)),
                ("activity".into(), activity_keys(width)[1].clone()),
                (
                    "emoji insert".into(),
                    emoji_footer_rows(true, width).join(" "),
                ),
                (
                    "emoji react".into(),
                    emoji_footer_rows(false, width).join(" "),
                ),
            ];
            for (name, line) in lines {
                assert!(
                    line.contains("esc"),
                    "{} at {} columns says {:?}",
                    name,
                    width,
                    line
                );
            }
        }
    }

    // At 40 columns the expired pane cut its sentence to ` session expired. run oblak-sidecar \u2026`
    // and lost the command (review-log 610).
    #[test]
    fn the_expired_sentence_keeps_the_command() {
        assert_eq!(
            expired_sentence(80),
            " session expired. run oblak-sidecar login in a terminal."
        );
        let narrow = expired_sentence(40);
        assert!(narrow.contains("login"), "{:?}", narrow);
        assert!(!narrow.contains('…'), "{:?}", narrow);
        // And the drawn pane carries it, with the key that still works.
        let mut app = crate::fixture::app();
        app.state = oblak_protocol::SessionState::Expired;
        let frame = frame_text(&app);
        assert!(frame.contains("login"), "{}", frame);
        assert!(frame.contains("ctrl+q quits"), "{}", frame);
    }

    // 10.1: a dead session draws its own pane, says `r to retry`, and says the window still quits
    // (review-log 611).
    #[test]
    fn the_dead_pane_says_retry_and_quit() {
        assert_eq!(dead_sentence(80), " couldn't reach slack. r to retry.");
        assert_eq!(dead_sentence(20), " r to retry");
        let mut app = crate::fixture::app();
        app.state = oblak_protocol::SessionState::Dead;
        app.status = "dial tcp: connection refused".into();
        let frame = frame_text(&app);
        assert!(frame.contains("r to retry"), "{}", frame);
        assert!(frame.contains("ctrl+q quits"), "{}", frame);
        assert!(frame.contains("connection refused"), "{}", frame);
    }

    // signed out, the pane does not blame slack or offer the workspace that is gone, and a send that was
    // lost is on the line of whatever screen is up (review-log 713).
    #[test]
    fn the_signed_out_pane_offers_another_workspace() {
        assert_eq!(
            signed_out_sentence(80),
            " signed out. r looks for another workspace."
        );
        assert_eq!(signed_out_sentence(40), " signed out. r: another workspace");
        assert_eq!(signed_out_sentence(20), " signed out. r");
        let mut app = crate::fixture::app();
        app.team_id = "T1".to_string();
        app.state = oblak_protocol::SessionState::Dead;
        app.signed_out = Some("T1".to_string());
        let frame = frame_text(&app);
        assert!(
            frame.contains("signed out. r looks for another workspace."),
            "{}",
            frame
        );
        assert!(!frame.contains("couldn't reach slack"), "{}", frame);
        assert!(frame.contains("ctrl+q quits"), "{}", frame);

        let mut app = crate::fixture::app();
        app.status.clear();
        app.send_wait = vec![(3, "hello".to_string(), Some("C2".to_string()))];
        app.connection_lost();
        let frame = frame_text(&app);
        assert!(
            frame.contains("a send to #general may not have gone"),
            "{}",
            frame
        );
    }

    // 10.1: an empty answer after a login says `no workspaces found` with the key that asks again,
    // where before 613 the pane said `no workspace stored yet` either way (review-log 613).
    #[test]
    fn the_first_run_says_when_there_are_no_workspaces() {
        let mut app = crate::fixture::app();
        app.team_id.clear();
        app.rows.clear();
        app.workspaces.clear();
        app.workspaces_answered = false;
        let before = frame_text(&app);
        assert!(before.contains("no workspace stored"), "{}", before);
        assert!(!before.contains("no workspaces found"), "{}", before);
        app.workspaces_answered = true;
        let after = frame_text(&app);
        assert!(after.contains("no workspaces found"), "{}", after);
        // The command stays on the pane: the sentence says what is wrong and the line says what to
        // run (his call, review-log 619).
        assert!(after.contains("oblak-sidecar.exe login"), "{}", after);
        assert!(after.contains("to try again"), "{}", after);
        assert!(after.contains("ctrl+q quits"), "{}", after);
    }

    #[test]
    fn a_footer_cut_by_a_narrow_box_ends_with_an_ellipsis() {
        let cut = fit_hint(" ⏎ open · ↑↓ move · esc cancel", 22);
        assert!(cut.ends_with('…'), "the cut says so: {:?}", cut);
        assert!(!cut.contains("·…"), "not on a separator: {:?}", cut);
        assert!(crate::text::width(&cut) <= 22, "and it fits: {:?}", cut);
        let whole = fit_hint(" ⏎ open · esc cancel", 30);
        assert_eq!(
            whole, " ⏎ open · esc cancel",
            "a hint that fits is untouched"
        );
    }
}
