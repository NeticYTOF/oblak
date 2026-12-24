//! Width-aware text handling. Every layout decision that involves a string goes
//! through here; nothing calls `chars().count()` for layout. See ui-spec 4.6.

use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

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
    for ch in s.chars() {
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
}
