# Instructions for Opus

You are picking up a branch you have never seen. This document is the whole handover: what
the branch is, the one piece of work left, what is red on purpose, and where the evidence is.
Read it cold; nothing in it assumes you were there.

Written 2 January 2027, 17:40 IST, at the owner's instruction: stop work on this branch, hand
it to you, and have you merge the UI and then merge to main.

## What this branch is

`merge/sessions-option1`, head `50dfbc8`, pushed, tree clean. Thirty-five commits today on top
of `5a76041`. Its subject is sessions, option 1, as the owner decided: the Go sidecar and the
Rust client learned the things a session needs - `prefs` and `set_pref`, snooze and notify and
`inclusive`, drafts, files - and the client's `apply.rs` learned the 37 reply arms that carry
them. `docs/audits.md` records every sidecar file as it was read, through section 40.7.

**Nothing has compiled since 09:00 today.** Every commit after that hour is unproven: the Rust
tree, the Go sidecar, the two guard tests, `scripts/perf.ps1`. Do not treat any of them as
working, and do not read a doc section that says a thing works as evidence that it does.

**The owner's window.** Compiling, tests and benchmarks run only between 04:00 and 09:00 IST,
because his laptop is his while he is awake. Write and read during the day; build in the
window. This is his rule, not a preference of the previous agent's.

## The work: merging your UI into this branch

### The five files are already yours

`crates/oblak-tui/src/ui/card.rs`, `side.rs`, `talk.rs` and `write.rs` on this branch are
byte-identical to `origin/main`'s, checked with `git show` on both sides. Only
`ui/tests.rs` differs. There is nothing to import: they have been sitting here all along.

### Why they have never compiled

`crates/oblak-tui/src/lib.rs` declares `pub mod ui;`, which binds `crates/oblak-tui/src/ui.rs`.
Nothing declares a submodule of it, and there is no `#[path]` attribute in the crate, so the
five files are files rather than modules: the compiler has never read them, and the fifteen
tests in `ui/tests.rs` have never run.

On `origin/main`, `crates/oblak-tui/src/ui.rs` is 384 lines and holds three things this
branch's does not:

- `mod card; mod side; mod talk; mod write;` at lines 9-12, and `#[cfg(test)] mod tests;` at
  line 383;
- `fn pill(app: &App, count: u32) -> Span<'static>` at line 335. `card.rs:3`, `side.rs:3` and
  `talk.rs:6` import it as `super::pill`;
- its own `draw`.

On this branch `crates/oblak-tui/src/ui.rs` is 11,963 lines, `pub fn draw(f: &mut Frame, app:
&App)` sits at line 19, it declares none of the five, and it has no `pill`. So adding the
module block here fails on `unresolved import super::pill` in three files and on a second
`draw` in the same module, before anything else is reached.

### The App underneath is a port, not a rename

`origin/main`'s `app.rs` is 1,217 lines and declares 24 types. Twenty-one already exist on this
branch, several identically - `Overlay` is the same five fields and a `Look` in both files.
Three exist nowhere in this crate:

| missing | on main | how often your UI uses it | what it costs here |
| --- | --- | --- | --- |
| `Hit` | `app.rs:194`, 29 variants | `Hit::` 39 times, `app.mark(area, hit)` 29 times, `app.hit(x, y)` 2 times | the expensive one: this crate has no mouse input at all - `MouseEvent`, `MouseEventKind` and `EnableMouseCapture` appear in no file - so it is a hit map, a click path, and a key for each of the 29 places |
| `Picture` | `app.rs:306`, a picture as rows of colour | 5 times, through `keep_picture` | a struct to port; the state it fills exists here as `previews: crate::imgcache::ImageCache` (app.rs:974) and `thumbs: Vec<(String, String)>` (app.rs:984) |
| `Stop` | `app.rs:143`, `View`/`Section`/`Row` | 4 times | the sidebar's ordered list (`order: Vec<Stop>`, `current_stop`), which this branch does not keep: `sections: Vec<Section>` (app.rs:473) and `rows: Vec<Row>` (app.rs:474) are here, but nothing orders them |

Seven App members your UI calls are absent from this branch's `app.rs`. Six are a method over
state that is already here; one is not:

| member | what this branch already holds | verdict |
| --- | --- | --- |
| `open_thread(i)` | `thread_open`, `thread_root`, `thread_cursor` (app.rs:553) | a method over existing fields |
| `waiting_elsewhere()` | `elsewhere: HashMap<String, Elsewhere>` (app.rs:755) | a fold over an existing map; yours is eight lines |
| `move_overlay(d)` | `overlay: Option<Overlay>` (app.rs:993), `Overlay::selected` | a method over an existing field |
| `keep_picture(id, p)` | `previews`, `thumbs` | needs `Picture` first |
| `side_scroll` | `scroll: Scroll` (app.rs:757) | the state exists; whether it is the sidebar's scroll is the open question |
| `reply_cursor` | `thread_cursor` (app.rs:553) | a rename at the call sites |
| `side_seen` | nothing found | genuinely missing: the sidebar's seen marks have no field here |

The size of it: three types, seven members, one helper and one module block. The mouse path is
a feature this branch has never had; the rest is a day.

## The two ways to do it, and the one I would pick

**A. Port main's App API in.** Take `origin/main`'s `ui.rs` (384 lines) and add to this
branch's `app.rs` what your UI expects: `Hit`, `Picture`, `Stop`, the hit map with `mark` and
`hit`, the seven members, and a mouse event path from the terminal.

**B. Adapt the five files to this branch's App.** Rename the seven members at their call sites,
drop `Hit` and its 31 uses, drop `Stop`, and take pictures from `ImageCache`.

**I would pick A.** Your five files and your `ui.rs` are already identical to main's, so B
makes this branch a fork of your own drawing code: every future change to your UI would have to
be redone against it, by hand, forever. A leaves your files untouched and adds to `app.rs` what
they already assume. A also gives this branch a clickable UI, which it has never had.

Whichever you pick, keep the old `ui.rs`'s `frame_tests` module: its tests are the only thing
that has ever checked the drawing this branch ships, and they pass today.

## What is red on purpose. Do not "fix" these by deleting them

- The parity page's four true rows: `disconnect`, `upload_begin`, `upload_commit`,
  `upload_finish`. The client does not send these yet; the page says so.
- Two guard tests that are now correctly red: the parity guard, on those four, and the
  sent-or-listed guard, on `draft`, `edit_draft`, `mark_thread`, `statuses`.
- Four commands in the sidecar's own command table that the client never sends.
- The parity page test that is red on purpose.

Each is a record of a gap, not a bug to silence. Deleting one turns a known gap into an
unknown one.

## What is the owner's, not yours to take

- The two Go shape files, `api_errors_test.go` and `attach_test.go`: his.
- `App::tab`, `backdrop`, and the 21 uncalled UI functions: his to place.
- His Slack account: never run the login command against it. That stays his to run.
- The merge to main is his call to authorise, under his own rule: pull request, build, tests,
  then merge. He has said he will have you do it. Do it in that order and with the build green.

## Where the evidence is

- `docs/audits.md` - 4,557 lines. Every sidecar file read against the client, sections 22 to
  40.7. The measured record; start at section 37 for sessions.
- `docs/ui-uncompiled.md` - the five files, why they are undeclared, and the measured size of
  the merge above.
- `docs/ui-spec.md` - 1,422 lines, the interface's specification, with a section 39 sweep of
  every command name in it.
- `docs/ui-coverage.md` - which commands have a screen and which have none.
- `docs/ui-parity-gaps.md` - the gaps the parity page counts.
- `docs/port-review.md`, `docs/adapter.md`, `docs/go-tests.md`, `docs/performance.md`,
  `docs/memory.md`, `docs/reconnect.md`.
- `scripts/balance.ps1` fails on any new undeclared file and names the five as exceptions.
  `scripts/perf.ps1` refuses to run outside 04:00-09:00 without `-Force`.

## Rules that apply to you as much as to us

- **A name that does not match is a question about what the thing is called now**, not proof
  that it is missing. Four false "missing" findings in one afternoon came from skipping that
  question, and a line number is never a literal, so it needs its own check.
- **A doc that says a thing works is not evidence that it does.** Every claim in those files
  is either tested or marked unverified. Keep that habit.
- **A payload being complete is not an action being complete**, and a value on the wire with no
  reader is the same fault.
- **Check a file's line endings before writing it back.** They differ per file: `docs/audits.md`
  CRLF, `docs/memory.md` LF, `docs/ui-spec.md` CRLF, `sidecar/api.go` CRLF, `sidecar/client.go`
  and `commands.go` LF, `scripts/perf.ps1` LF. A round-trip that guesses wrong corrupts the
  file, and `git diff --stat` is how you catch it.
- `git checkout -- <file>` restores from the index, not from HEAD.
- A commit may only claim a test when that test's file is in the same diff.
- The branch is pushed and clean at `50dfbc8`. Work on a branch, and let the build speak before
  anything merges.

## Where to start

1. `git log --oneline 5a76041..HEAD` and `docs/ui-uncompiled.md`.
2. In a 04:00-09:00 window, build this tree as it stands. Nothing since
   09:00 has been checked, so find out before adding to it. One thing is already known and
   recorded in docs/audits.md 40.8: `go test ./...` cannot compile in the default build,
   because nineteen untagged test files call `managerWithUser`, which lives in the tagged
   `notify_test.go`. `go build ./...` is unaffected.
3. Then the port, then the tests, then the screenshot the owner asked for: the running
   interface, his koi theme if it is reachable, a real terminal size, every edge cropped and
   enlarged and looked at before it goes anywhere.
4. Then the pull request, the build, the tests, and the merge to main.
