---
id: frames-4am
type: doc
---

# the frame sheet for the 4am shoot

Every frame the koi pass needs, one line each: the exact command, the size, and what the frame has to show.
Shot only after the gate is green, from the debug binary, because a frame of a broken tree is worse than no
frame. `exe` is `target\debug\oblak.exe`. Run from the repository root unless a line says otherwise.
`--cells` writes `row<TAB>col<TAB>fg<TAB>bg<TAB>text` and must not be combined with `--dump-frame`; render it
with `/tmp/render.py <cells> <png> <cols> <rows>` and look at the png itself, not at the cells.

**Build the binary before shooting.** `cargo test` does not rebuild `target\debug\oblak.exe`, so after a
round the gate can be green while the exe still holds the last `cargo build`. One `cargo build -p oblak`
first, or the frames show the round before (found the hard way on 741). A comma
separates keys in `--script`, so the settings key is written `ctrl+comma` and never `ctrl+,`; a bare capital
(`I`) is a shifted letter, which is how channel info is pressed.

| # | frame | command | what it has to show |
| 1 | list, wide | `exe --fake fixtures\demo-koi.jsonl --fixture --theme koi --cells %TEMP%\f1.txt --size 120x36` | the rail mark `faint`, not accent; names `text`; times `dim` and `faint` inside a run; the sidebar's heads `faint`; the open channel's block still the cursor |
| 2 | list, narrow | same with `--size 84x26` | the same, with the sidebar still readable and no line over 16 columns in a narrow box |
| 3 | runs, wide | `exe --fake fixtures\run-check.jsonl --fixture --theme koi --cells %TEMP%\f3.txt --size 120x36` | one author four times across 43 minutes as one run, the two-message run after the gap as a second, the third author a third; no blank line between them; the repeated name in a run is `faint` |
| 4 | runs, narrow | same with `--size 84x26` | the same grouping, nothing clipped mid-glyph |
| 5 | thread with replies | `exe --fake fixtures\demo-koi.jsonl --fixture --answers fixtures\demo-koi-thread.jsonl --theme koi --script "tab,t" --cells %TEMP%\f5.txt --size 120x36` | the root, then the replies; no `4 replies` rule under the root; times and names in the pane's inks; the composer says `Reply` |
| 6 | help overlay | `exe --fake fixtures\demo-koi.jsonl --fixture --theme koi --script "?" --cells %TEMP%\f6.txt --size 120x36` | named in its border; group heads `faint`; keys `dim` under them |
| 7 | switcher | `exe --fake fixtures\demo-koi.jsonl --fixture --theme koi --script "ctrl+k" --cells %TEMP%\f7.txt --size 120x36` | the border reads `switcher · n` with the row count, and the typed line under it has its mark and caret |
| 8 | channel info | `exe --fake fixtures\demo-koi.jsonl --fixture --theme koi --script "I" --cells %TEMP%\f8.txt --size 80x20` | `members · n` in `faint`; the invite line's `invite:` mark in accent with the caret after the words |
| 9 | settings | `exe --fake fixtures\demo-koi.jsonl --fixture --theme koi --script "ctrl+comma" --cells %TEMP%\f9.txt --size 80x20` | group heads `faint`; labels `text` on and off the cursor; values `dim`; the block on the cursor row only |
| 10 | file picker, empty | `cd fixtures\picker-demo` then `..\..\target\debug\oblak.exe --fake ..\..\fixtures\demo-koi.jsonl --fixture --theme koi --script "ctrl+o" --cells %TEMP%\f10.txt --size 80x20` | the ` / ` line with its mark and caret above the rows, from the start; the border reads ` pick a file · <dir>` and keeps the path |
| 11 | file picker, typed | same with `--script "ctrl+o,n,o"` | the line reads `/ no` with the caret, and the list is narrowed to `notes-today.txt` |
| 12 | react grid | `exe --fake fixtures\demo-koi.jsonl --fixture --theme koi --script "r" --cells %TEMP%\f12.txt --size 80x20` | the ` / ` line over the grid from the start, the grid one row shorter for it, the footer keys in `dim` |

Saved names in `C:\Users\aarav\Downloads`: `oblak-koi-list-120x36.png`, `oblak-koi-list-84x26.png`,
`oblak-koi-runs-120x36.png`, `oblak-koi-runs-84x26.png`, `oblak-koi-thread-120x36.png`,
`oblak-koi-help-120x36.png`, `oblak-koi-switcher-120x36.png`, `oblak-koi-info-80x20.png`,
`oblak-koi-settings-80x20.png`, `oblak-koi-picker-80x20.png`, `oblak-koi-picker-typed-80x20.png`,
`oblak-koi-react-80x20.png`.

Two things this sheet cannot settle, and the report says so instead of guessing: a multi-codepoint emoji draws
wrong in the renderer, so any emoji in a frame is called out rather than judged, and a frame is only evidence of
the cells it holds, so anything about timing or about a run longer than five minutes is checked in the cells and
in the tests, not in a picture.
