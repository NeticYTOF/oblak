# the 04:00 window, made mechanical

Nothing on this branch has compiled since the merge. This page is the order, the numbers each step
should print, and what to do when one of them does not. A window that has to decide anything is a
window that loses an hour to deciding.

## step zero: know which sidecar you are testing

`main.go:47` builds `newClient(c)` and `main.go:58` runs `serve(os.Stdin, c, k)`. `newManager(c)` is
called in exactly one place in the tree, `emitstall_test.go:58`. So the binary carries the
`client`/`workspace` runtime, and the `manager`/`live` runtime in `sessions.go`, `runtime.go`,
`notify.go` is compiled, unit-tested and dead. Not `live.go` or `quiet.go`: those two compile
against the client package, and the client calls what they declare (`emit`, `hush`, `overhear`,
`say`, `frame`, `keep`, `watch`, `listen`, `idOf`, `mentionsMe`). Tagging them broke the client
build on 2 Jan, which is how this page was found to be wrong.

A green build is green with half the sidecar dead. That is expected tonight. It is not a fault to fix
in the window; it is the workstream after the gate (see `docs/audits.md`, "two runtimes in one
sidecar").

## the order, with the numbers

1. **Free memory.** Floor 1,572,864 KB. Under it: pause, say so, stop. Do not push through.
2. **Tree state.** `git status` clean, `git rev-parse HEAD` == `git rev-parse origin/merge/sessions-option1`,
   and `git merge-base --is-ancestor origin/main HEAD` exits 0. Branch is `merge/sessions-option1`.
3. **`gofmt -l sidecar`** - prints nothing. Anything listed is a formatting fault and a one-line fix.
4. **`scripts\sweep.ps1`** - expect exactly:
   - `modules oblak-store: declared 3, files 3`
   - `modules oblak-tui: declared 25, files 25`
   - `go types: 74`
   - `UNDECLARED oblak-tui/scenery/` (known: Opus's drawing code, undeclared by decision, 11 tests in it never run)
   - `FAULTS 1`, exit code 1

   Any other line is a real merge artifact and stops the window.
5. **`go build ./...` then `go vet ./...` in `sidecar`** - both exit 0. **This window has the machine
   first, and two other builds are waiting on it:** report to main the moment both commands are done,
   whatever they said, so the next one can start. If the step is still running at 04:25, say so and keep
   going - the machine is ours until this finishes or we call it. **Do not run `go test ./...` in
   this window.** The Go test package cannot build and that is known before the window starts:
   `server`, `newServer` and `serveWith` are declared nowhere in the repo and nine test files use them,
   and manager-era names are 287 references across 71 files. The 570 "test functions" are declarations
   in a package that does not compile, so a red test step here is a predicted red and running it costs
   the window half an hour it does not have. The repair is step 1 of `docs/manager-deletion.md`, after
   the gate. `go vet` is in the gate because it catches what the build tolerates: an unused import, a
   shadowed name, a printf with the wrong verb.
6. **The six-line benchmark.**
7. **`cargo test --workspace`** with `CARGO_BUILD_JOBS=1`. Expect **655** test functions:
   `oblak-tui` 556, `oblak` 71, `oblak-store` 18, `oblak-protocol` 10. Twenty-six more exist in files
   nothing declares (`scenery/` 11, `src/ui/` 15) and must **not** appear - if they do, something got
   declared that should not have been.
8. **`scripts\balance.ps1`** - `balance: 49 files, 0 faults`.
9. **Merges.** #2 (`backend/audits` -> `main`) is a fast-forward and goes first if the gate is green.
   #1 untouched. #3 only with his lineage answer.
10. **The koi frames.** `cargo run -p oblak-tui --example look -- koi 140x44 main|side`, then
    `render-frame.ps1` to `C:\Users\aarav\Downloads\oblak-koi-conversation.png` and
    `oblak-koi-sidebar.png`, 1120x704. Open both before they go. If `render-frame.ps1` throws, attach
    the two text frames and say the png step failed.

## the revert ladder, by what the error says

Revert one commit, push it, re-run only the step that failed, then carry on from the next step. Do not
re-run the whole window after a revert.

| the error names | revert | and keep |
| --- | --- | --- |
| `overdue`, `inflight`, `Ipc {`, `next()` | `57c6c5a`, `9de5b78`, and the `c.overdue` block out of `046dac5` | `046dac5`'s apply.rs `signed out:` block |
| `mention_notice`, `Elsewhere`, `elsewhere` | `4f36ae3` | - |
| `is_member`, `is_archived`, `SidebarChannel` | `567a7a0` | - |
| `pinned`, `is_broadcast`, `client_id`, `bot_name` | `0e85286`, `2612c31` | - |
| `files_next`, `Action::Files`, `page` | `32bef5f` | - |
| `to_path`, `"at"` in main.rs | `f4649cb` | - |
| `mark_all_read`, `dnd`, `presence` in main.rs | `e1c05b3`, `715f442` | - |
| `FilesSearchPayload`, `apply_file_search` | `3f0004c` | - |
| `row.archived` | `c0f0160` | - |
| `is_deleted` in `apply_history` | `bc781b1` | - |
| the store `Message`'s fields | `2ff37e5`, `d5e62f6` | - |
| `save_args`, `to_path` in main.rs | `0fa62f7` | - |
| `SLOW`, `INFLIGHT_MAX` | `377c36a` (it is in the timeout set, so `57c6c5a`'s row takes it too) | - |
| `open_dm` or `history` in `Action::OpenChannel` | `2c1efcb` | - |
| `send_wait` in `Action::SendToThread` | `5bce9bf` | - |
| anything older than tonight | `524d0e9` -> `1c01256` -> `eacf050` | - |

If the error names nothing on this page, it is in the merge itself and the last row applies.

## what a green build does not prove

It does not prove the client works: the seven events the dead manager emits still never fire, three of
tonight's fixes are correct and waiting on them, and the two screens the doc names (`diagnostics`,
files paging beyond page one) have never run. Green means the tree is a tree again.

It also does not prove the Go side is tested, because it is not: the Go test package has not compiled
since the merge, and `go build` never looks at a `_test.go` file. Everything in `sidecar` is unproven by
tests until `docs/manager-deletion.md` step 1 lands. The Rust side is a different matter and step 7
still runs it.
## what the first run of this page changed

Written after the 04:00 window on 2 Jan 2027, from what actually happened.

**The gate's Go criterion is `go build ./...` plus `gofmt -l sidecar`, and nothing else.** It went
green for the first time since the merge that morning. `go vet` is **expected red** and is not a
regression: it type-checks `_test.go` files, and the test package cannot compile for three separate
reasons - the manager's own tests reference the tagged names, four client test files need
`toWireMessage`/`permalinkBase`/`permalinkTS`/`slackReaction` which still sit inside `runtime.go`,
and `server`, `newServer`, `serveWith`, `newCache`, `errBadArgs`, `errNoSuchWorkspace`,
`errUnknownUpload`, `maxSearchPage` and `retryAfterSeconds` are declared in no file at all. 329
error lines in 60 files. Green vet needs either fifty tagged test files or the deletion, and
neither belongs in a window.

**Three files carry `//go:build manager`, not five.** `runtime.go`, `sessions.go` and `notify.go`.
They are the sessions lineage's runtime, written against a different `api` type: 108 of the 115
build errors were in them, and `runtime.go` calls `l.api.history` with six arguments where this
package's takes four. The tag names the reason above it, because someone will otherwise remove it
as tidiness.

**The merge took app.rs's imports, and every symptom looked like a missing type.** app.rs kept
five `use` lines where main has eighteen. `Draft`, `Look`, `Card`, `Theme`, `Motion` and `Complete`
were all declared and all in `lib.rs` the whole time; restoring main's six crate-internal imports
took app.rs from 22 errors to 2. Before treating a type as missing, check the file's `use` block
against the branch it came from.

**What the tag hid, and where it went.** `wireCard` to `wire.go`, `markAllReadCap` to `caps.go`.
The client's diagnostics no longer prints the manager's numbers: no `page_cache_seconds` (the
client has no page cache), `upload_bytes` is `maxUpload` (1 GiB, which `files.go` enforces) rather
than the manager's 40 MiB, and no `download_bytes` (the client has no download cap). A number that
describes nothing is worse than an absent key.

**The Rust is still red** - 99 `cargo check -p oblak-tui` errors after the syntax faults and the
imports - and they are one question, not ninety-nine: the UI files are written against a different
shape of `Row`, `Person`, `Reaction`, `FileRef` and `App`. The rule that sorts them: data the wire
carries grows the backend type, with the payload key and the builder named in a comment; vocabulary
and shape the UI invented conforms to the backend. The remaining fields, by where the datum comes
from, are the next piece of work.

## The tree compiles

The Rust tree compiles for the first time since the merge. `cargo check --workspace` exits 0,
warnings only, at `f47f467`. What it cost, by the count after each fix:

132 -> 126 -> 105 -> 99 -> 98 -> 97 -> 94 -> 90 -> 85 -> 80 -> 69 -> 63 -> 59 -> 54 -> 51 -> 48
-> 45 -> 42 -> 41 -> 33 -> 23 -> 20 -> 16 -> 14 -> 11 -> 8 -> 6 -> 1 -> 0

The first 108 were Go, in the manager lineage's three `//go:build manager` files, not Rust; the
Rust count starts at 99 after the syntax faults and the imports. The steps that moved it most were
the six restored `use` lines in app.rs (22 errors on that file to 2), the wire fields the UI had
invented and the backend already carried (`Person.presence`, `Row.topic`, `Section.id`), and the
cloud draft struct that replaced a tuple which could not hold `thread_ts`.

Compiling is not working. Nothing here has been run against a real Slack workspace, the sidecar's
login stays his to run, and `go vet` is still red on the three tagged files until that lineage is
finished or removed.

**`draftSeconds` is a number on the wire.** `sidecar/drafts.go` declares `type draftSeconds int64`
and it serialises as a JSON number. The draft stamp read only a string, so `ts` was empty on every
draft and the delete-after-edit guard compared against nothing: an empty guard that reads like a
guard. `apply_cloud_drafts` now reads a number or a string. The fix landed inside `b823df4` with
the test-shape changes rather than in its own commit, and the wire type is named in the comment
there.

## The thirteen commands this sidecar does not implement

`tests::the_parity_page_lists_what_the_client_never_sends` fails, and it is not a test to make
pass. This lineage's client asks for thirteen commands this sidecar has never heard of:

    channels_page, subscribe_thread, prefs_get, prefs_set, notify_settings_get,
    notify_settings_set, search_files, own_profile, disconnect, login,
    upload_begin, upload_commit, upload_finish

That is the lineage question wearing a test's clothes. The parity page is written against the
manager's command set; this sidecar is the other lineage. Which set is authoritative is his call
and it is still open, so nothing here is stubbed to green: a stub answers a command with a lie, and
a lie in the wire layer is the kind that reads as working for a week. The test stays red and stays
in the tree, because red is the true state.

Same family, and also open: the four keys the brief never names (`alt+m`, `ctrl+n`,
`ctrl+u / ctrl+d`, `ctrl+shift+g`), which is `tests::every_named_key_is_in_the_spec` failing on a
document, not on code.
