//! Text that is being written, and where in it the caret is.

use crate::text::width;
use std::ops::Range;
use unicode_segmentation::UnicodeSegmentation;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Draft {
    text: String,
    /// A byte of `text`, always where one character ends and the next begins.
    at: usize,
}

impl From<&str> for Draft {
    fn from(text: &str) -> Self {
        Self { at: text.len(), text: text.into() }
    }
}

impl From<String> for Draft {
    fn from(text: String) -> Self {
        Self { at: text.len(), text }
    }
}

/// A draft reads as its own text: the composer slices it, trims it and asks its length, and
/// none of that needs to know where the caret is.
impl std::ops::Deref for Draft {
    type Target = str;

    fn deref(&self) -> &str {
        &self.text
    }
}

/// A draft compares to the words it holds, so a test can ask whether it equals a string and
/// mean what it says.
impl PartialEq<&str> for Draft {
    fn eq(&self, other: &&str) -> bool {
        self.text == *other
    }
}

impl PartialEq<String> for Draft {
    fn eq(&self, other: &String) -> bool {
        &self.text == other
    }
}

impl PartialEq<str> for Draft {
    fn eq(&self, other: &str) -> bool {
        self.text == other
    }
}

impl Draft {
    /// The words as the composer editing code writes them: at a byte, with the caret clamped
    /// inside the text afterwards. This branch keeps its caret in App, so these exist so that
    /// code compiles against a Draft unchanged; they move nothing.
    pub fn insert_str(&mut self, at: usize, text: &str) {
        self.text.insert_str(at, text);
        self.at = self.at.min(self.text.len());
    }

    pub fn insert(&mut self, at: usize, c: char) {
        self.text.insert(at, c);
        self.at = self.at.min(self.text.len());
    }

    pub fn replace_range(&mut self, range: std::ops::Range<usize>, with: &str) {
        self.text.replace_range(range, with);
        self.at = self.at.min(self.text.len());
    }

    pub fn clear(&mut self) {
        self.text.clear();
        self.at = 0;
    }

    /// Put this draft's own caret somewhere, clamped inside the text.
    /// The composer keeps the caret in `App`, and the two disagreed: a newline went in at the
    /// `App` caret while the draft's caret stayed where it was, so the next character typed with
    /// the draft's own API landed before the newline. Shift+Enter then typing produced
    /// "first linesecond line\n" instead of two lines.
    pub fn move_to(&mut self, at: usize) {
        self.at = at.min(self.text.len());
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn caret(&self) -> usize {
        self.at
    }

    pub fn before(&self) -> &str {
        &self.text[..self.at]
    }

    pub fn is_empty(&self) -> bool {
        self.text.is_empty()
    }

    pub fn take(&mut self) -> String {
        self.at = 0;
        std::mem::take(&mut self.text)
    }

    pub fn push(&mut self, c: char) {
        self.push_str(c.encode_utf8(&mut [0; 4]));
    }

    pub fn push_str(&mut self, text: &str) {
        self.text.insert_str(self.at, text);
        self.at += text.len();
    }

    /// Put `with` where the text from `from` to the caret was.
    pub fn swap(&mut self, from: usize, with: &str) {
        self.text.replace_range(from..self.at, with);
        self.at = from + with.len();
    }

    fn step(&self, forward: bool) -> usize {
        if forward {
            self.text[self.at..].graphemes(true).next().map_or(self.at, |one| self.at + one.len())
        } else {
            self.before().grapheme_indices(true).next_back().map_or(0, |(at, _)| at)
        }
    }

    fn word(&self, forward: bool) -> usize {
        if forward {
            let rest = &self.text[self.at..];
            let gap = rest.len() - rest.trim_start().len();
            let end = rest[gap..].find(char::is_whitespace).unwrap_or(rest.len() - gap);
            self.at + gap + end
        } else {
            let words = self.before().trim_end();
            words.char_indices().rev().find(|(_, c)| c.is_whitespace()).map_or(0, |(at, c)| at + c.len_utf8())
        }
    }

    /// Where the line the caret is on begins and ends.
    fn line(&self) -> Range<usize> {
        let from = self.before().rfind('\n').map_or(0, |at| at + 1);
        from..self.text[self.at..].find('\n').map_or(self.text.len(), |at| self.at + at)
    }

    pub fn left(&mut self, word: bool) {
        self.at = if word { self.word(false) } else { self.step(false) };
    }

    pub fn right(&mut self, word: bool) {
        self.at = if word { self.word(true) } else { self.step(true) };
    }

    pub fn home(&mut self) {
        self.at = self.line().start;
    }

    pub fn end(&mut self) {
        self.at = self.line().end;
    }

    /// To the line above or below, as far along it. False when there is none.
    pub fn go(&mut self, down: bool) -> bool {
        let line = self.line();
        let along = width(&self.text[line.start..self.at]);
        let to = if down {
            if line.end == self.text.len() {
                return false;
            }
            let from = line.end + 1;
            from..self.text[from..].find('\n').map_or(self.text.len(), |at| from + at)
        } else {
            if line.start == 0 {
                return false;
            }
            let end = line.start - 1;
            self.text[..end].rfind('\n').map_or(0, |at| at + 1)..end
        };
        let mut used = 0;
        self.at = to.end;
        for (at, one) in self.text[to.clone()].grapheme_indices(true) {
            if used >= along {
                self.at = to.start + at;
                break;
            }
            used += width(one);
        }
        true
    }

    pub fn back(&mut self, word: bool) {
        let from = if word { self.word(false) } else { self.step(false) };
        self.swap(from, "");
    }

    pub fn delete(&mut self, word: bool) {
        let to = if word { self.word(true) } else { self.step(true) };
        self.text.replace_range(self.at..to, "");
    }

    /// Take what is on this line before the caret, or the line break itself.
    pub fn back_line(&mut self) {
        let from = self.line().start;
        if from == self.at { self.back(false) } else { self.swap(from, "") }
    }

    /// The lines it is drawn on in so many columns, and which of them the caret
    /// is on.
    pub fn lines(&self, columns: usize) -> (Vec<Range<usize>>, usize) {
        let columns = columns.max(2);
        let mut out = Vec::new();
        let (mut from, mut gap, mut used) = (0, 0, 0);
        for (at, one) in self.text.grapheme_indices(true) {
            if one == "\n" || one == "\r\n" {
                out.push(from..at);
                (from, gap, used) = (at + one.len(), at + one.len(), 0);
                continue;
            }
            // a space at the end of a line hangs over its edge
            let wide = width(one);
            if used + wide > columns && one != " " {
                let next = if gap > from { gap } else { at };
                out.push(from..next);
                (from, gap) = (next, next);
                used = width(&self.text[next..at]);
            }
            used += wide;
            if one == " " {
                gap = at + 1;
            }
        }
        out.push(from..self.text.len());
        let on = out.iter().rposition(|line| line.start <= self.at).unwrap_or(0);
        (out, on)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deleting_takes_whole_characters_and_whole_words() {
        let mut d = Draft::from("one two \u{1f469}\u{200d}\u{1f4bb}");
        d.back(false);
        assert_eq!(d.text(), "one two ");
        d.back(true);
        assert_eq!(d.text(), "one ");
        d.back(true);
        d.back(true);
        d.back(false);
        assert_eq!(d.text(), "");
    }

    #[test]
    fn writing_goes_where_the_caret_is() {
        let mut d = Draft::from("one three");
        d.left(true);
        d.push_str("two ");
        assert_eq!(d.text(), "one two three");
        d.home();
        d.delete(true);
        assert_eq!(d.text(), " two three");
        d.end();
        d.push('\n');
        d.push_str("ab");
        assert!(d.go(false));
        assert_eq!(d.caret(), 2);
        assert!(!d.go(false) && d.go(true) && !d.go(true));
        d.back_line();
        assert_eq!(d.text(), " two three\n");
        d.back_line();
        assert_eq!(d.text(), " two three");
    }

    #[test]
    fn no_line_is_wider_than_it_may_be_and_none_of_the_text_is_lost() {
        let text = "one two  three averyverylongwordindeed \u{1f469}\u{200d}\u{1f4bb}\u{1f469}\u{200d}\u{1f4bb} \n\nlast";
        for columns in 2..30 {
            let d = Draft::from(text);
            let (lines, on) = d.lines(columns);
            assert_eq!(on, lines.len() - 1);
            let mut at = 0;
            for line in &lines {
                assert!(width(text[line.clone()].trim_end()) <= columns, "{:?} in {columns}", &text[line.clone()]);
                assert!(line.start == at || &text[at..line.start] == "\n", "lost {:?}", &text[at..line.start]);
                at = line.end;
            }
            assert_eq!(at, text.len());
        }
    }
}
