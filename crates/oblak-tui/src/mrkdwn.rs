//! Slack's mrkdwn, as much of it as a terminal can draw: code spans, fenced blocks, and the
//! flattening a one-line row needs. Bold, italic and quotes follow in their own pass, because each
//! is a style the row has to carry and they are worth landing one at a time (ui-spec 7.5).

/// One run of a message and how it should look. Only the shapes a terminal can actually draw: there
/// is no italic, so `_text_` becomes plain text with its markers gone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Piece {
    Text(String),
    Code(String),
    Bold(String),
}

/// One block of a message: a line of runs, or a fenced block, which is the one thing that cannot
/// live inside a line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Block {
    Line(Vec<Piece>),
    Fence {
        lang: String,
        body: Vec<String>,
    },
    /// A run of lines a person quoted with `>`, each already split into runs with the marker gone.
    /// `>>>` quotes to the end of the message, which is what Slack means by it (ui-spec 7.5).
    Quote(Vec<Vec<Piece>>),
}

/// Split one line into text and code runs. A backtick with no closing partner is text: a person who
/// typed one backtick meant the character, and swallowing the rest of the line would hide their
/// words.
pub fn inline(text: &str) -> Vec<Piece> {
    let mut out: Vec<Piece> = Vec::new();
    let mut rest = text;
    let mut plain = String::new();
    while let Some(at) = rest.find('`') {
        let after = &rest[at + 1..];
        let Some(end) = after.find('`') else { break };
        plain.push_str(&rest[..at]);
        if !plain.is_empty() {
            out.push(Piece::Text(std::mem::take(&mut plain)));
        }
        out.push(Piece::Code(after[..end].to_string()));
        rest = &after[end + 1..];
    }
    plain.push_str(rest);
    if !plain.is_empty() || out.is_empty() {
        out.push(Piece::Text(plain));
    }
    // Emphasis is only looked for in the text runs: inside a code span an asterisk is an asterisk,
    // which is the one place a person means it literally.
    let mut out: Vec<Piece> = out
        .into_iter()
        .flat_map(|piece| match piece {
            Piece::Text(t) => emphasis(&t),
            other => vec![other],
        })
        .collect();
    if out.is_empty() {
        out.push(Piece::Text(String::new()));
    }
    out
}

/// `*bold*` becomes a bold run; `_italic_` becomes plain text with its markers gone, because a
/// terminal has no italic to draw (ui-spec 7.5). A marker with no partner is the character.
fn emphasis(text: &str) -> Vec<Piece> {
    let mut out: Vec<Piece> = Vec::new();
    let mut plain = String::new();
    let mut rest = text;
    while let Some(at) = rest[..].find(['*', '_']) {
        let marker = rest[at..].chars().next().unwrap_or('*');
        let after = &rest[at + marker.len_utf8()..];
        let Some(end) = after.find(marker) else { break };
        if end == 0 {
            // `**` is not an empty span: keep the character and move on.
            plain.push_str(&rest[..at + marker.len_utf8()]);
            rest = after;
            continue;
        }
        plain.push_str(&rest[..at]);
        if !plain.is_empty() {
            out.push(Piece::Text(std::mem::take(&mut plain)));
        }
        let inner = after[..end].to_string();
        if marker == '*' {
            out.push(Piece::Bold(inner));
        } else {
            out.push(Piece::Text(inner));
        }
        rest = &after[end + marker.len_utf8()..];
    }
    plain.push_str(rest);
    if !plain.is_empty() {
        out.push(Piece::Text(plain));
    }
    out
}

/// The whole body: a triple-backtick fence opens a block that runs to the next fence or the end, and
/// everything else is a line of inline runs. The language on the opening fence is kept, because 7.5
/// draws it.
pub fn blocks(text: &str) -> Vec<Block> {
    let mut out: Vec<Block> = Vec::new();
    let mut fence: Option<(String, Vec<String>)> = None;
    let mut quote: Vec<Vec<Piece>> = Vec::new();
    let mut to_end = false;
    for line in text.split('\n') {
        if fence.is_none() {
            let trimmed = line.trim_start();
            let quoted = if to_end {
                Some(line)
            } else if let Some(rest) = trimmed.strip_prefix(">>>") {
                to_end = true;
                Some(rest)
            } else {
                trimmed.strip_prefix('>')
            };
            if let Some(rest) = quoted {
                let rest = rest.strip_prefix(' ').unwrap_or(rest);
                quote.push(inline(rest));
                continue;
            }
            if !quote.is_empty() {
                out.push(Block::Quote(std::mem::take(&mut quote)));
            }
        }
        let trimmed = line.trim_start();
        if let Some(rest) = trimmed.strip_prefix("```") {
            match fence.take() {
                // A closing fence: the block it closes becomes a block.
                Some((lang, body)) => out.push(Block::Fence { lang, body }),
                // An opening one: what follows is code until the next fence.
                None => fence = Some((rest.trim().to_string(), Vec::new())),
            }
            continue;
        }
        match fence.as_mut() {
            Some((_, body)) => body.push(line.to_string()),
            None => out.push(Block::Line(inline(line))),
        }
    }
    if !quote.is_empty() {
        out.push(Block::Quote(quote));
    }
    // An unclosed fence is still a block: the words are code, and dropping them would lose the
    // message.
    if let Some((lang, body)) = fence {
        out.push(Block::Fence { lang, body });
    }
    out
}

/// The body with its markers dropped and its blocks flattened onto one line, which is what a
/// one-line row can show. Code keeps its words: a row is one line, and a background fragment in the
/// middle of it says less than the sentence does.
pub fn flat(text: &str) -> String {
    let mut parts: Vec<String> = Vec::new();
    for block in blocks(text) {
        match block {
            Block::Line(pieces) => {
                let mut line = String::new();
                for piece in pieces {
                    match piece {
                        Piece::Text(t) | Piece::Code(t) | Piece::Bold(t) => line.push_str(&t),
                    }
                }
                parts.push(line);
            }
            Block::Fence { body, .. } => parts.push(body.join(" ")),
            Block::Quote(lines) => {
                for runs in lines {
                    let mut line = String::new();
                    for piece in runs {
                        match piece {
                            Piece::Text(t) | Piece::Code(t) | Piece::Bold(t) => line.push_str(&t),
                        }
                    }
                    parts.push(line);
                }
            }
        }
    }
    parts.join(" ").trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    // A code span is its own run, and the backticks are not text.
    #[test]
    fn a_code_span_is_a_run_of_its_own() {
        let pieces = inline("run `cargo test` now");
        assert_eq!(
            pieces,
            vec![
                Piece::Text("run ".into()),
                Piece::Code("cargo test".into()),
                Piece::Text(" now".into())
            ]
        );
    }

    // One backtick with no partner is the character, not the start of a span: a person who typed it
    // meant it, and the rest of the line is still their words.
    #[test]
    fn an_unclosed_backtick_is_text() {
        let pieces = inline("a ` here and no closing one");
        assert_eq!(
            pieces,
            vec![Piece::Text("a ` here and no closing one".into())]
        );
    }

    // A fence is a block with its language kept, and the lines inside it are code, not runs.
    #[test]
    fn a_fence_is_a_block_with_its_language() {
        let blocks = blocks("before\n```rust\nfn main() {}\n```\nafter");
        assert_eq!(blocks.len(), 3);
        assert_eq!(
            blocks[1],
            Block::Fence {
                lang: "rust".into(),
                body: vec!["fn main() {}".into()]
            }
        );
        assert!(matches!(&blocks[0], Block::Line(p) if p == &vec![Piece::Text("before".into())]));
        assert!(matches!(&blocks[2], Block::Line(p) if p == &vec![Piece::Text("after".into())]));
    }

    // A fence nobody closed still holds its words.
    #[test]
    fn an_unclosed_fence_still_holds_its_words() {
        let blocks = blocks("```\nno end");
        assert_eq!(
            blocks,
            vec![Block::Fence {
                lang: String::new(),
                body: vec!["no end".into()]
            }]
        );
    }

    // The flat form is what a one-line row shows: markers gone, blocks on one line, words kept.
    #[test]
    fn the_flat_form_keeps_the_words() {
        assert_eq!(flat("run `cargo test` now"), "run cargo test now");
        assert_eq!(flat("one\n```sh\nls -l\n```\ntwo"), "one ls -l two");
        assert_eq!(flat("> quoted words\nafter"), "quoted words after");
    }

    // A line a person quoted with `>` is a block of its own, the marker is gone, and the run after
    // it is not part of the quote (ui-spec 7.5, review-log 373).
    #[test]
    fn a_quote_is_a_block_with_its_marker_gone() {
        let blocks = blocks("> one line\n> two lines\nafter the quote");
        assert_eq!(blocks.len(), 2);
        assert_eq!(
            blocks[0],
            Block::Quote(vec![
                vec![Piece::Text("one line".into())],
                vec![Piece::Text("two lines".into())],
            ])
        );
        assert!(
            matches!(&blocks[1], Block::Line(p) if p == &vec![Piece::Text("after the quote".into())])
        );
    }

    // `>>>` quotes everything after it, which is what Slack means by the three.
    #[test]
    fn three_markers_quote_to_the_end() {
        let blocks = blocks(">>> one\ntwo");
        assert_eq!(
            blocks,
            vec![Block::Quote(vec![
                vec![Piece::Text("one".into())],
                vec![Piece::Text("two".into())],
            ])]
        );
    }

    // A quote holds code and bold like any other line, and a marker with no partner is still the
    // character rather than a quote nobody closed.
    #[test]
    fn a_quote_keeps_its_runs_and_a_lone_marker_is_text() {
        let blocks = blocks("> run `cargo test` and *now*\na > b");
        assert_eq!(
            blocks,
            vec![
                Block::Quote(vec![vec![
                    Piece::Text("run ".into()),
                    Piece::Code("cargo test".into()),
                    Piece::Text(" and ".into()),
                    Piece::Bold("now".into()),
                ]]),
                Block::Line(vec![Piece::Text("a > b".into())]),
            ]
        );
    }
}
