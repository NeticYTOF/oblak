# the five files in src/ui/ that rust never compiles

## decided, 2 jan 01:44, and not reopened

They stay where they are: not declared, not deleted. They are reference, not a switch waiting
to be thrown. `ui.rs` is the drawing code that survived the merge, and these five are the other
branch's split of the same screen. Declaring them would give the crate two drawers for every
pane while the 15 tests in `ui/tests.rs` checked the copy that is not on screen, and `talk.rs`
asks for `replies`, `reply_cursor`, `thread` and `thread_scroll`, which are main's shape and
were folded into this branch's flat thread fields (b70703b), so declaring it would put the old
shape back beside the new one.

The owner took this call at 01:44 on 2 jan 2027. The window does not reopen it, and neither
does the next person who notices the files are not compiled. What is owed below is kept as the
record of what the choice was, not as a question that is still open.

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
