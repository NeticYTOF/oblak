# the five files in src/ui/ that rust never compiles

`crates/oblak-tui/src/lib.rs` declares `pub mod ui;`, which is `ui.rs`. Nothing declares a submodule of it, and there is no `#[path]` attribute anywhere in the crate, so the five files beside it are files rather than modules: **the compiler has never read them, and the 15 tests in `ui/tests.rs` have never run.**

They are the other branch's split of the same drawing code. `ui.rs` is the one that survived the merge; these are what it would have been split into. Deferred to the UI pass rather than deleted, because it is work and because which shape wins is a UI decision.

| file | bytes | what it holds |
| --- | --- | --- |
| `card.rs` | 14,199 | `draw`, `middle`, `list`, `field`, `items`, `title`, `prompt`, `rows`, `themes`, `switcher`, `help` - the overlay card as a module of its own |
| `side.rs` | 7,464 | `sign`, `draw`, `view`, `heading`, `place`, `right`, `edge` - the sidebar and its edge |
| `talk.rs` | 27,211 | `channel`, `newest`, `thread`, `header`, `empty`, `lines`, `picture_size`, `picture`, `file_card`, `reactions`, `replies`, `messages`, `who`, `draw_line`, `over`, `hash`, `avatar`, `avatar_row` - the conversation pane, which `ui.rs` still draws itself |
| `write.rs` | 7,157 | `columns`, `height`, `draw`, `typing`, `choices`, `marks` - the composer |
| `tests.rs` | 12,453 | 19 functions, 15 of them tests: the frame's shape, every window size, every card, clicking what was drawn, the two halves of an emoji, pictures, and a perf frame |

## what is owed

One of two, and it is Opus's call because it is his drawing:

- declare them - `mod card;`, `mod side;`, `mod talk;`, `mod write;`, `#[cfg(test)] mod tests;` in `ui.rs` - and take the duplicated drawing out of `ui.rs` as each one lands;
- or delete them once `ui.rs` is agreed to be the shape that stays.

Until then `scripts/balance.ps1` fails on any **new** undeclared file and names these five as exceptions, so the sixth one is caught the night it appears rather than the night a compiler finally reads it.
