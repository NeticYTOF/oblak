# the five files in src/ui/ that rust never compiled, until 2 jan

## done, 2 jan: they are compiled, and they are the frame

`ui.rs` now holds the frame main had (`draw`, `Plan::of`, the scenery behind it) and declares
`card`, `side`, `talk`, `write` and, under test, `tests`. What was `ui.rs` on this branch is
`ui/panes.rs`, with its `frame_tests` in it: it still draws the panes (activity, settings, search,
files, people and the rest), over the new frame, and it still draws the whole screen when the
terminal is under 32x10. The mouse came with the frame: `Hit` in `app.rs`, `click`, `right_click`
and `wheel` in `keymap.rs`.

The five are no longer exceptions in `scripts/balance.ps1`. Everything below is the record of how
they stood before.

## reopened, 2 jan 17:35: the merge is an App port, and here is its size

The owner asked for the merge: "Once oblak merging done of opus ui take screenshot". So the
01:44 call below is history, not policy, and the question is no longer whether the five files
are declared but what Opus's UI needs that this branch's `app.rs` does not have. Measured on
2 January by diffing every name `origin/main`'s `ui.rs` and the five files use against this
branch's tree. No build has run on any of it.

**The five files are already main's.** `card.rs`, `side.rs`, `talk.rs` and `write.rs` here are
byte-identical to `origin/main`'s, checked with `git show` on both sides; only `tests.rs`
differs. Nothing needs importing.

**What is missing is `ui.rs`.** On `origin/main` it is 384 lines and holds three things this
branch's 11,963-line `ui.rs` does not: `mod card; mod side; mod talk; mod write;` and
`#[cfg(test)] mod tests;` at the top, `fn pill` at line 335 (card.rs, side.rs and talk.rs
import it as `super::pill`), and its own `draw`. Declaring the five here therefore fails on
`super::pill` and on a second `draw` before it reaches anything else.

**And the App underneath is a port, not a rename.** Of the 24 types `origin/main`'s `app.rs`
declares, 21 already exist here, several identically: `Overlay` is the same five fields and a
`Look` in both files. Three exist nowhere in this crate, and the UI leans on them hard.

| missing | where it is on main | how often Opus's UI uses it | what it costs here |
| --- | --- | --- | --- |
| `Hit` | `app.rs:194`, 29 variants | `Hit::` 39 times, `app.mark(area, hit)` 29 times, `app.hit(x, y)` 2 times | the expensive one: this crate has no mouse input at all, `MouseEvent`, `MouseEventKind` and `EnableMouseCapture` appear in no file, so it is a hit map, a click path and a key for each of 29 places |
| `Picture` | `app.rs:306`, a picture as rows of colour | 5 times, through `keep_picture` | a struct to port; the state it fills already exists as `previews: ImageCache` and `thumbs` |
| `Stop` | `app.rs:143`, `View`/`Section`/`Row` | 4 times | the sidebar's ordered list (`order: Vec<Stop>`, `current_stop`), which this branch does not keep: `sections` and `rows` are here but nothing orders them |

Seven App members the UI calls are absent from this branch's `app.rs`. Six are a method over
state that is already here; one is not.

| member | this branch already holds | verdict |
| --- | --- | --- |
| `open_thread(i)` | `thread_open`, `thread_root`, `thread_cursor` | a method over existing fields |
| `waiting_elsewhere()` | `elsewhere: HashMap<String, Elsewhere>` | a fold over an existing map; main's is eight lines |
| `move_overlay(d)` | `overlay.selected` | a method over an existing field |
| `keep_picture(id, p)` | `previews: ImageCache`, `thumbs` | needs `Picture` first |
| `side_scroll` | `scroll: Scroll` | the state exists; whether it is the sidebar's is the open question |
| `reply_cursor` | `thread_cursor` | a rename at the call sites |
| `side_seen` | nothing found | genuinely missing: the sidebar's seen marks have no field here |

So the size is three types, seven members, one helper and one module block. The mouse path is
the part that is a feature rather than a port; the rest is a day.

## decided, 2 jan 01:44, and not reopened

They stay where they are: not declared, not deleted. They are reference, not a switch waiting
to be thrown. `ui.rs` is the drawing code that survived the merge, and these five are the other
branch's split of the same screen. Declaring them would give the crate two drawers for every
pane while the 15 tests in `ui/tests.rs` checked the copy that is not on screen, and `talk.rs`
asks for `replies`, `reply_cursor`, `thread` and `thread_scroll`, which are main's shape and
were folded into this branch's flat thread fields (b70703b), so declaring it would put the old
shape back beside the new one.

The owner took this call at 01:44 on 2 jan 2027, and reopened it himself at 17:35 by asking
for the merge; what is below is the record of that call, and the section above is what the merge
actually costs.

`crates/oblak-tui/src/lib.rs` declares `pub mod ui;`, which is `ui.rs`. Nothing declares a submodule of it, and there is no `#[path]` attribute anywhere in the crate, so the five files beside it are files rather than modules: **the compiler has never read them, and the 15 tests in `ui/tests.rs` have never run.**

They are the other branch's split of the same drawing code. `ui.rs` is the one that survived the merge; these are what it would have been split into. Deferred to the UI pass rather than deleted, because it is work and because which shape wins is a UI decision.

| file | bytes | what it holds |
| --- | --- | --- |
| `card.rs` | 14,199 | `draw`, `middle`, `list`, `field`, `items`, `title`, `prompt`, `rows`, `themes`, `switcher`, `help` - the overlay card as a module of its own |
| `side.rs` | 7,464 | `sign`, `draw`, `view`, `heading`, `place`, `right`, `edge` - the sidebar and its edge |
| `talk.rs` | 27,211 | `channel`, `newest`, `thread`, `header`, `empty`, `lines`, `picture_size`, `picture`, `file_card`, `reactions`, `replies`, `messages`, `who`, `draw_line`, `over`, `hash`, `avatar`, `avatar_row` - the conversation pane, which `ui.rs` still draws itself |
| `write.rs` | 7,157 | `columns`, `height`, `draw`, `typing`, `choices`, `marks` - the composer |
| `tests.rs` | 12,453 | 19 functions, 15 of them tests: the frame's shape, every window size, every card, clicking what was drawn, the two halves of an emoji, pictures, and a perf frame |

## what was owed, and what was decided

One of two, and it is Opus's call because it is his drawing:

- declare them - `mod card;`, `mod side;`, `mod talk;`, `mod write;`, `#[cfg(test)] mod tests;` in `ui.rs` - and take the duplicated drawing out of `ui.rs` as each one lands;
- or delete them once `ui.rs` is agreed to be the shape that stays.

Neither was taken, and that is the decision: they stay as reference, undeclared, until a UI pass that is not this one asks for them by name.

Until then `scripts/balance.ps1` fails on any **new** undeclared file and names these five as exceptions, so the sixth one is caught the night it appears rather than the night a compiler finally reads it.
