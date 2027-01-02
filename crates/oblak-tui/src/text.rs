//! Width-aware text handling. Every layout decision that involves a string goes
//! through here; nothing calls `chars().count()` for layout. See ui-spec 4.6.

use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

/// A byte count as a person reads it. Restored from main on 2 Jan 2027: cards.rs calls it for
/// a file's size and the merge dropped the function while keeping the call sites.
pub fn size(bytes: u64) -> String {
    match bytes {
        0..1024 => format!("{bytes} B"),
        1024..1_048_576 => format!("{} KB", bytes / 1024),
        _ => format!("{:.1} MB", bytes as f64 / 1_048_576.0),
    }
}

pub fn width(s: &str) -> usize {
    UnicodeWidthStr::width(s)
}

/// What a control character is drawn as. `\u{2421}` is the symbol for delete, which is
/// the thing the terminal would otherwise do.
const CONTROL: char = '\u{2421}';

/// Text from Slack is drawn, never interpreted.
///
/// A message can hold any character it likes, and a terminal is a program that reads some
/// of them as commands: an escape sequence can move the cursor, clear the screen, or set
/// the clipboard through OSC 52. So every control character is replaced with a visible
/// marker on its way to a cell. A tab becomes a space, because that is what it looks like.
pub fn visible(s: &str) -> std::borrow::Cow<'_, str> {
    // Almost every message has no control character in it, and a frame draws a row per message:
    // copying each one to prove it has nothing to clean was most of what a frame allocated
    // (review-log 322). Borrowed when there is nothing to do.
    if !s.chars().any(|c| c == '\t' || c.is_control()) {
        return std::borrow::Cow::Borrowed(s);
    }
    std::borrow::Cow::Owned(
        s.chars()
            .map(|c| match c {
                '\t' => ' ',
                c if c.is_control() => CONTROL,
                c => c,
            })
            .collect(),
    )
}

/// Cut to `max` display columns, appending an ellipsis when something was removed.
pub fn fit(s: &str, max: usize) -> String {
    // Everything drawn goes through here or through `pad`, which calls it, so this is the
    // one place that has to be sure nothing from the wire reaches the terminal raw.
    let clean = visible(s);
    if max == 0 {
        return String::new();
    }
    if width(&clean) <= max {
        return match clean {
            std::borrow::Cow::Borrowed(s) => s.to_string(),
            std::borrow::Cow::Owned(s) => s,
        };
    }
    let mut out = String::new();
    let mut w = 0usize;
    for ch in clean.chars() {
        let cw = UnicodeWidthChar::width(ch).unwrap_or(0);
        if w + cw + 1 > max {
            break;
        }
        out.push(ch);
        w += cw;
    }
    out.push('…');
    out
}

/// Pad on the right to exactly `max` columns, truncating first if needed.
pub fn pad(s: &str, max: usize) -> String {
    let mut out = fit(s, max);
    let mut w = width(&out);
    while w < max {
        out.push(' ');
        w += 1;
    }
    out
}

/// The same as `fit`, written into a buffer that is reused across rows. A frame draws sixty
/// rows and each one used to allocate its own; this is what makes one row cost one buffer.
pub fn fit_into(out: &mut String, s: &str, max: usize) {
    out.clear();
    let clean = visible(s);
    if max == 0 {
        return;
    }
    if width(&clean) <= max {
        out.push_str(&clean);
        return;
    }
    let mut w = 0usize;
    for ch in clean.chars() {
        let cw = UnicodeWidthChar::width(ch).unwrap_or(0);
        if w + cw + 1 > max {
            break;
        }
        out.push(ch);
        w += cw;
    }
    out.push('…');
}

/// `pad`, written into a buffer.
pub fn pad_into(out: &mut String, s: &str, max: usize) {
    fit_into(out, s, max);
    let mut w = width(out);
    while w < max {
        out.push(' ');
        w += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ascii_fits() {
        assert_eq!(fit("hello", 5), "hello");
        assert_eq!(fit("hello", 4), "hel…");
    }

    #[test]
    fn wide_glyphs_count_two() {
        assert_eq!(width("日本"), 4);
        assert_eq!(fit("日本語", 4), "日…");
    }

    // A message can carry any character, and the terminal reads some of them as commands:
    // an escape sequence can move the cursor, clear the screen or set the clipboard. So
    // nothing that arrived over the wire is drawn as itself.
    #[test]
    fn escape_sequences_are_drawn_as_themselves() {
        assert_eq!(
            visible("a\u{1b}]52;c;aGVsbG8=\u{7}b"),
            "a\u{2421}]52;c;aGVsbG8=\u{2421}b"
        );
        assert_eq!(visible("two\twords"), "two words");
        assert_eq!(visible("plain"), "plain");
        assert_eq!(fit("\u{1b}[2J", 10), "\u{2421}[2J");
        // The marker is one column wide, so layout stays honest about what it is drawing.
        assert_eq!(width(&visible("\u{1b}")), 1);
    }

    #[test]
    fn pad_is_exact() {
        assert_eq!(pad("ab", 4), "ab  ");
        assert_eq!(width(&pad("abcde", 3)), 3);
    }
}
