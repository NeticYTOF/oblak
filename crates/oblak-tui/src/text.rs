//! Width-aware text handling. Every layout decision that involves a string goes
//! through here; nothing calls `chars().count()` for layout. See ui-spec 4.6.

use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

pub fn width(s: &str) -> usize {
    UnicodeWidthStr::width(s)
}

/// Cut to `max` display columns, appending `…` when something was removed.
pub fn fit(s: &str, max: usize) -> String {
    if max == 0 {
        return String::new();
    }
    if width(s) <= max {
        return s.to_string();
    }
    let mut out = String::new();
    let mut w = 0usize;
    for piece in s.graphemes(true) {
        let wide = width(piece);
        if w + wide + 1 > max {
            break;
        }
        out.push_str(piece);
        w += wide;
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

/// What tells a terminal to put this on the clipboard.
pub fn clip(text: &str) -> String {
    use base64::Engine;
    format!("\x1b]52;c;{}\x07", base64::engine::general_purpose::STANDARD.encode(text))
}

pub fn size(bytes: u64) -> String {
    match bytes {
        0..1024 => format!("{bytes} B"),
        1024..1_048_576 => format!("{} KB", bytes / 1024),
        _ => format!("{:.1} MB", bytes as f64 / 1_048_576.0),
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

    #[test]
    fn pad_is_exact() {
        assert_eq!(pad("ab", 4), "ab  ");
        assert_eq!(width(&pad("abcde", 3)), 3);
    }

    #[test]
    fn an_emoji_is_cut_out_whole() {
        assert_eq!(fit("ab\u{1f469}\u{200d}\u{1f4bb}cd", 4), "ab\u{2026}");
        assert_eq!(fit("a\u{2764}\u{fe0f}bcd", 4), "a\u{2764}\u{fe0f}\u{2026}");
    }
}
