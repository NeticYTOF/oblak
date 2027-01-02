//! Slack mrkdwn to styled words, and words to lines of a width.
//!
//! See ui-spec 10.3. A message is parsed when its row is on screen and not
//! before, so nothing here is kept.

use crate::app::App;
use crate::theme::Token;
use ratatui::style::{Modifier, Style};
use ratatui::text::Span;
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

/// One line as it goes on screen.
#[derive(Debug, Default, Clone)]
pub struct Drawn {
    pub spans: Vec<Span<'static>>,
    /// Part of a fenced block, which has a ground of its own to the edge.
    pub code: bool,
}

/// A message's text, wrapped to `width` columns.
pub fn render(app: &App, text: &str, width: usize) -> Vec<Drawn> {
    let width = width.max(4);
    let plain = app.theme.style(Token::Text);
    let edge = app.theme.style(Token::BorderFocus);
    let mut out = Vec::new();
    let mut fenced = false;
    for line in text.split('\n') {
        // a fence can open and close on the line its code is on
        let mut parts = line.split("```").peekable();
        let mut first = true;
        while let Some(part) = parts.next() {
            if !first {
                fenced = !fenced;
            }
            let fence_only = part.trim().is_empty() && (!first || parts.peek().is_some());
            first = false;
            if fence_only {
                continue;
            }
            if fenced {
                let style = app.theme.style(Token::Code);
                for spans in wrap(&[(unescape(part), style)], width - 2, false) {
                    out.push(Drawn { spans, code: true });
                }
            } else if let Some(quote) = part.strip_prefix("&gt;").or_else(|| part.strip_prefix('>')) {
                let words = inline(app, quote.trim_start(), app.theme.style(Token::Muted));
                for mut spans in wrap(&words, width - 2, true) {
                    spans.insert(0, Span::styled("\u{2503} ", edge));
                    out.push(Drawn { spans, code: false });
                }
            } else {
                for spans in wrap(&inline(app, part, plain), width, true) {
                    out.push(Drawn { spans, code: false });
                }
            }
        }
    }
    out
}

fn unescape(text: &str) -> String {
    text.replace("&lt;", "<").replace("&gt;", ">").replace("&amp;", "&")
}

/// The runs of one line, each in its own style.
fn inline(app: &App, text: &str, base: Style) -> Vec<(String, Style)> {
    let theme = &app.theme;
    let mut out: Vec<(String, Style)> = Vec::new();
    let mut plain = String::new();
    let mut rest = text;
    let mut before = ' ';
    while let Some(first) = rest.chars().next() {
        let opens = !before.is_alphanumeric();
        let found: Option<(Vec<(String, Style)>, usize)> = match first {
            '<' => rest.find('>').map(|end| (vec![reference(app, &rest[1..end], base)], end + 1)),
            '`' => between(rest, '`').map(|inside| {
                let style = theme.style(Token::Code).bg(theme.wash(theme.color(Token::Code), theme.color(Token::Code), 0.14));
                (vec![(unescape(inside), style)], inside.len() + 2)
            }),
            '*' | '_' | '~' if opens => between(rest, first).filter(|inside| !inside.starts_with(' ')).map(|inside| {
                let style = match first {
                    '*' => base.add_modifier(Modifier::BOLD),
                    '_' => base.add_modifier(Modifier::ITALIC),
                    _ => base.add_modifier(Modifier::CROSSED_OUT),
                };
                (inline(app, inside, style), inside.len() + 2)
            }),
            ':' => between(rest, ':').and_then(|name| {
                // a skin tone is a second name right behind the first
                let after = &rest[name.len() + 2..];
                let tone = after.strip_prefix(':').and_then(|tone| tone.split_once(':')).map(|(tone, _)| tone);
                match tone.filter(|tone| tone.starts_with("skin-tone-")) {
                    Some(tone) => {
                        let glyph = app.glyph(&format!("{name}::{tone}"))?;
                        Some((vec![(glyph.to_owned(), base)], name.len() + tone.len() + 4))
                    }
                    None => app.glyph(name).map(|glyph| (vec![(glyph.to_owned(), base)], name.len() + 2)),
                }
            }),
            '@' if opens => {
                let name = word(&rest[1..]);
                let known = matches!(name, "here" | "channel" | "everyone")
                    || name == app.name_of(app.my_id())
                    || app.people.values().any(|known| known.shown() == name || known.handle == name)
                    || app.groups.iter().any(|(_, handle, _)| handle == name);
                (known && !name.is_empty()).then(|| (vec![mention(app, name)], name.len() + 1))
            }
            '#' if opens => {
                let name = word(&rest[1..]);
                let known = app.rows.iter().any(|row| row.name == name);
                (known && !name.is_empty()).then(|| (vec![(format!("#{name}"), link(app))], name.len() + 1))
            }
            'h' if opens && (rest.starts_with("https://") || rest.starts_with("http://")) => {
                let end = rest.find(char::is_whitespace).unwrap_or(rest.len());
                Some((vec![(rest[..end].to_owned(), link(app).add_modifier(Modifier::UNDERLINED))], end))
            }
            _ => None,
        };
        if let Some((runs, used)) = found {
            if !plain.is_empty() {
                out.push((unescape(&plain), base));
                plain.clear();
            }
            out.extend(runs);
            before = rest[..used].chars().next_back().unwrap_or(' ');
            rest = &rest[used..];
        } else {
            plain.push(first);
            before = first;
            rest = &rest[first.len_utf8()..];
        }
    }
    if !plain.is_empty() {
        out.push((unescape(&plain), base));
    }
    out
}

/// What is between a mark at the start of `text` and the next one like it. A
/// mark that closes in the middle of a word is a character like any other.
fn between(text: &str, mark: char) -> Option<&str> {
    let inside = &text[1..];
    let end = inside.find(mark)?;
    let after = inside[end + 1..].chars().next();
    let closes = matches!(mark, ':' | '`') || !after.is_some_and(char::is_alphanumeric);
    (end > 0 && closes).then(|| &inside[..end])
}

fn word(text: &str) -> &str {
    let end = text.find(|c: char| !(c.is_alphanumeric() || matches!(c, '-' | '_'))).unwrap_or(text.len());
    &text[..end]
}

fn link(app: &App) -> Style {
    app.theme.style(Token::Info)
}

fn mention(app: &App, name: &str) -> (String, Style) {
    let theme = &app.theme;
    let ours = name == app.name_of(app.my_id()) || matches!(name, "here" | "channel" | "everyone");
    let color = theme.color(if ours { Token::Accent } else { Token::Info });
    let style = Style::default().fg(color).bg(theme.wash(color, color, if ours { 0.24 } else { 0.12 }));
    (format!("@{name}"), if ours { style.add_modifier(Modifier::BOLD) } else { style })
}

/// `<@U1>`, `<#C1|general>`, `<!here>`, `<https://…|label>`: what Slack sends for
/// anything that points somewhere.
fn reference(app: &App, inside: &str, base: Style) -> (String, Style) {
    let (target, label) = match inside.split_once('|') {
        Some((target, label)) => (target, Some(label)),
        None => (inside, None),
    };
    if let Some(id) = target.strip_prefix('@') {
        return mention(app, &label.map(str::to_string).unwrap_or_else(|| app.name_of(id)));
    }
    if let Some(id) = target.strip_prefix('#') {
        let name = label.filter(|label| !label.is_empty()).unwrap_or_else(|| {
            app.rows.iter().find(|row| row.id == id).map_or(id, |row| row.name.as_str())
        });
        return (format!("#{name}"), link(app));
    }
    if let Some(what) = target.strip_prefix('!') {
        if let Some(group) = target.strip_prefix("!subteam^") {
            let known = app.groups.iter().find(|(id, _, _)| id == group).map(|(_, handle, _)| handle.as_str());
            return mention(app, known.or(label).unwrap_or(group).trim_start_matches('@'));
        }
        return match label {
            // a date, and whatever else comes with words of its own for whoever cannot read it
            Some(label) if !matches!(what, "here" | "channel" | "everyone") => (unescape(label), base),
            _ => mention(app, what),
        };
    }
    if target.contains("://") || target.starts_with("mailto:") {
        let shown = match label {
            // where a link goes is said when its words do not say it
            Some(label) if !label.contains("://") => {
                let host = target.split("://").nth(1).unwrap_or("").split('/').next().unwrap_or("");
                if host.is_empty() || label.contains(host) { label.to_owned() } else { format!("{label} ({host})") }
            }
            Some(label) => label.to_owned(),
            None => target.to_owned(),
        };
        return (unescape(&shown), link(app).add_modifier(Modifier::UNDERLINED));
    }
    (format!("<{inside}>"), base)
}

/// A message as one line of plain words, for a status line or a list.
pub fn plain(app: &App, text: &str) -> String {
    let line = text.replace("```", " ").replace('\n', " ");
    let line = line.strip_prefix("&gt;").unwrap_or(&line);
    let said: String = inline(app, line, Style::default()).into_iter().map(|(text, _)| text).collect();
    said.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Every `<...>` in a text, and what is between them.
fn pieces(text: &str) -> impl Iterator<Item = (&str, Option<&str>)> {
    let mut rest = text;
    std::iter::from_fn(move || {
        if rest.is_empty() {
            return None;
        }
        let found = rest.find('<').and_then(|from| Some((from, from + rest[from..].find('>')?)));
        let Some((from, to)) = found else { return Some((std::mem::take(&mut rest), None)) };
        let out = (&rest[..from], Some(&rest[from + 1..to]));
        rest = &rest[to + 1..];
        Some(out)
    })
}

/// A message as it was written, for the clipboard: its marks and lines are kept,
/// and what points somewhere is said in words.
pub fn whole(app: &App, text: &str) -> String {
    let mut out = String::new();
    for (words, target) in pieces(text) {
        out.push_str(&unescape(words));
        match target.map(|target| (target, target.split_once('|'))) {
            Some((_, Some((url, label)))) if url.contains("://") => {
                let (url, label) = (unescape(url), unescape(label));
                if url.contains(&label) { out.push_str(&url) } else { out.push_str(&format!("{label} ({url})")) }
            }
            Some((target, _)) => out.push_str(&reference(app, target, Style::default()).0),
            None => {}
        }
    }
    out
}

/// The links in a message: where each goes, and what it is called.
pub fn links(text: &str) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    let mut add = |url: &str, label: &str| {
        let url = unescape(url);
        if !out.iter().any(|(had, _)| *had == url) {
            out.push((url, unescape(label)));
        }
    };
    for (words, target) in pieces(text) {
        for word in words.split(|c: char| c.is_whitespace() || matches!(c, '(' | ')' | '"' | '`')) {
            if word.starts_with("https://") || word.starts_with("http://") {
                let word = word.trim_end_matches(['.', ',', ';', '!', '?']);
                add(word, word);
            }
        }
        if let Some(target) = target {
            let (url, label) = target.split_once('|').unwrap_or((target, target));
            if url.contains("://") || url.starts_with("mailto:") {
                add(url, label);
            }
        }
    }
    out
}

/// Break runs into lines no wider than `width`, between words where there is a
/// between and anywhere in a word that is wider than a line.
pub fn wrap(runs: &[(String, Style)], width: usize, words: bool) -> Vec<Vec<Span<'static>>> {
    // a word can change style half way, so it is broken by what it is and not by run
    let mut lines: Vec<Vec<(String, Style)>> = vec![Vec::new()];
    let mut used = 0;
    let mut pending: Vec<(&str, Style)> = Vec::new();
    let mut pending_width = 0;

    fn put(line: &mut Vec<(String, Style)>, text: &str, style: Style) {
        match line.last_mut() {
            Some((had, was)) if *was == style => had.push_str(text),
            _ => line.push((text.to_owned(), style)),
        }
    }
    let flush = |lines: &mut Vec<Vec<(String, Style)>>, used: &mut usize, pending: &mut Vec<(&str, Style)>, wide: &mut usize| {
        if *used + *wide > width && *used > 0 && *wide <= width {
            lines.push(Vec::new());
            *used = 0;
        }
        for (piece, style) in pending.drain(..) {
            let w = piece.width();
            if *used + w > width && *used > 0 {
                lines.push(Vec::new());
                *used = 0;
            }
            put(lines.last_mut().expect("a line"), piece, style);
            *used += w;
        }
        *wide = 0;
    };

    for (text, style) in runs {
        for piece in text.graphemes(true) {
            if words && piece == " " {
                flush(&mut lines, &mut used, &mut pending, &mut pending_width);
                // a space at the end of a line is what the line was broken at
                if used < width && (used > 0 || lines.len() == 1) {
                    put(lines.last_mut().expect("a line"), " ", *style);
                    used += 1;
                }
            } else {
                pending.push((if piece == "\t" { "    " } else { piece }, *style));
                pending_width += if piece == "\t" { 4 } else { piece.width() };
                if !words {
                    flush(&mut lines, &mut used, &mut pending, &mut pending_width);
                }
            }
        }
    }
    flush(&mut lines, &mut used, &mut pending, &mut pending_width);
    lines
        .into_iter()
        .map(|line| line.into_iter().map(|(text, style)| Span::styled(text, style)).collect())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture;

    fn read(text: &str, width: usize) -> Vec<String> {
        let line = |drawn: &Drawn| drawn.spans.iter().map(|span| span.content.as_ref()).collect::<String>();
        render(&fixture::app(), text, width).iter().map(line).collect()
    }

    #[test]
    fn marks_become_styles_and_only_where_they_are_marks() {
        assert_eq!(read("*bold* and _soft_ and `x_y_z`", 60), ["bold and soft and x_y_z"]);
        assert_eq!(read("snake_case_name and 2*3*4 and 10:30:45", 60), ["snake_case_name and 2*3*4 and 10:30:45"]);
        let app = fixture::app();
        let bold = &render(&app, "*bold*", 60)[0].spans[0];
        assert!(bold.style.add_modifier.contains(Modifier::BOLD));
    }

    #[test]
    fn what_slack_points_with_is_named() {
        assert_eq!(read("<@U3> see <#C1|pxl>, <!here>", 60), ["@carol see #pxl, @here"]);
        assert_eq!(read("<https://hackclub.com/x|the notes>", 60), ["the notes (hackclub.com)"]);
        assert_eq!(read("a &lt;b&gt; &amp; :tada: :not_one:", 60), ["a <b> & \u{1f389} :not_one:"]);
    }

    #[test]
    fn a_line_never_goes_over_its_width() {
        let long = "one two three averyveryverylongwordthatfitsnowhere 日本語日本語日本語 *four five six*";
        for width in 4..40 {
            for line in read(long, width) {
                assert!(line.width() <= width, "{line:?} in {width}");
            }
        }
        assert_eq!(read("one two three", 8), ["one two ", "three"]);
    }

    #[test]
    fn a_fence_keeps_its_lines_and_a_quote_has_an_edge() {
        let app = fixture::app();
        let drawn = render(&app, "look:\n```let *a* = 1;\n  b\n```\n&gt; said", 40);
        let code: Vec<bool> = drawn.iter().map(|line| line.code).collect();
        assert_eq!(code, [false, true, true, false]);
        assert_eq!(drawn[1].spans[0].content, "let *a* = 1;");
        assert!(drawn[3].spans[0].content.starts_with('\u{2503}'));
    }

    #[test]
    fn a_message_can_be_one_line_or_what_was_written_or_only_its_links() {
        let mut app = fixture::app();
        app.groups = vec![("S1".into(), "on-call".into(), "On-call".into())];
        let text = "*hi* <@U3>\n```a &lt; b```\nsee <https://a.dev/x?a=1&amp;b=2|the notes>, http://b.dev. <!subteam^S1> :wave::skin-tone-6:";
        assert_eq!(plain(&app, text), "hi @carol a < b see the notes (a.dev), http://b.dev. @on-call \u{1f44b}\u{1f3ff}");
        assert!(whole(&app, text).starts_with("*hi* @carol\n```a < b```\nsee the notes (https://a.dev/x?a=1&b=2), "));
        let links = links(text);
        assert_eq!(links[0], ("https://a.dev/x?a=1&b=2".into(), "the notes".into()));
        assert_eq!((links.len(), links[1].0.as_str()), (2, "http://b.dev"));
    }

    #[test]
    fn nothing_that_can_be_sent_breaks_it() {
        for text in ["", "*", "``", "```", "<", "<>", "<@", "::", "*_~`", "é*é*é", "\n\n", "``` ```", ">", "@", "#", "a>b<c", ":::", ":wave::", ":é::skin-tone-2:"] {
            read(text, 10);
            let app = fixture::app();
            let _ = (plain(&app, text), whole(&app, text), links(text));
        }
    }
}
