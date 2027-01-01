# the 04:00 window, made mechanical

Nothing on this branch has compiled since the merge. This page is the order, the numbers each step
should print, and what to do when one of them does not. A window that has to decide anything is a
window that loses an hour to deciding.

## step zero: know which sidecar you are testing

`main.go:47` builds `newClient(c)` and `main.go:58` runs `serve(os.Stdin, c, k)`. `newManager(c)` is
called in exactly one place in the tree, `emitstall_test.go:58`. So the binary carries the
`client`/`workspace` runtime, and the `manager`/`live` runtime in `sessions.go`, `runtime.go`,
`live.go`, `notify.go` and `quiet.go` is compiled, unit-tested and dead.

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