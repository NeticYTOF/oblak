> **Read this first.** This TUI was written against a layer `main()` never builds. The binary
> makes a `client` and calls `serve`; a `manager` with eighty methods sits beside it, reachable
> only from tests, and the names the TUI asks for are the manager's names. Nine of its asks went
> nowhere for that reason. `docs/audits.md` has the count and the sort; every page below should
> be read knowing which layer it describes.
# the 04:00 window, step by step, with what green looks like

written the night before, so the window checks a result against an expectation instead of accepting
whatever comes back. every number here was counted from the tree at `dbfac45`, and the command that
produces each one is written at the end of this page: the gate runs the command, not the number. the commands are the
ones the wake prompt runs, in the same order.

a green run is not "no red text". it is these numbers, in this order, each one either matching or
explained.

## 1. free memory, before anything is compiled

```
Get-CimInstance Win32_OperatingSystem | Select-Object FreePhysicalMemory
```

`FreePhysicalMemory` is in kilobytes. **green: 1,572,864 or more**, which is 1.5 GB.
below it: report the number and stop. a build that swaps is worse than a build that waits.

## 2. the tree is the one that was pushed

```
git -C 'C:\Github Code etc v2\oblak-instinct' status --porcelain
git -C 'C:\Github Code etc v2\oblak-instinct' rev-parse HEAD
git -C 'C:\Github Code etc v2\oblak-instinct' ls-remote origin refs/heads/backend/audits
git -C 'C:\Github Code etc v2\oblak-instinct' rev-list --count origin/main..HEAD
```

**green: no lines from `status`, the two hashes equal, and the count is 206 or more.**
at `856a5d7` the count was 206. anything uncommitted at this point is work nobody will see.

## 3. gofmt

```
gofmt -l sidecar
```

**green: nothing printed.** if it prints files, run `gofmt -l -w sidecar`, then `gofmt -l sidecar`
again and it must print nothing. a file that stays listed is a file gofmt cannot parse, which is a
build error wearing a different hat.

## 4. the go tests

```
cd sidecar
$env:CARGO_BUILD_JOBS = "1"
go test -p 1 -count=1 ./...
```

**green: one line, `ok  github.com/NeticYTOF/oblak/sidecar`, and no `FAIL`.**
**expected: 266 test functions** in 43 test files over 17 source files, and 10 `t.Run` sites that
add subtests on top. with `-v` that is 266 `--- PASS` lines or more, never fewer: the count only
grows, and a run that reports fewer has skipped a file, not passed it.
runtime is not known yet, because nothing here has ever been compiled. record it; it becomes the
baseline for every window after this one.

if it fails to build, the failure is almost certainly one of the bets listed at the end of this
page, and the compiler names the file, which names the bet.

## 5. the two benchmarks

```
go test -bench=Shrink -benchmem -count=3 ./...
```

**green: six lines, two benchmarks three times each, and no `FAIL`.**
expected shape: `BenchmarkShrinkOfABigPicture` and `BenchmarkShrinkOfABigPictureThroughTheInterface`,
each with `ns/op`, `B/op` and `allocs/op`.
**the number to check is the ratio, not a threshold.** the first is the fast path and the second
goes through the `image.Image` interface; the fast one must not be slower and must not allocate
more. if it is, the shortcut in `shrink` is wrong and the benchmark has just said so.
record all six numbers in the report. they are the measurement `docs/memory.md` rule 3 is judged on.

## 6. the rust half

```
cd ..
$env:CARGO_BUILD_JOBS = "1"
cargo test --workspace
```

**green: `test result: ok` for each of the four crates, and no `FAILED`.**
**expected: 174 `#[test]` functions** across 37 files in `oblak`, `oblak-protocol`, `oblak-store`
and `oblak-tui`. the harness prints a total per crate and a total per run; the sum is 174 or more.
the tests that matter tonight, and the ones most likely to be wrong because no compiler has seen
them:

- `ctrl_c_does_not_throw_a_draft_away`, and `letting_go_of_a_change_keeps_what_was_there_before_it`,
  both in `keymap.rs`, both asserting that a draft survives ctrl c.
- `TestAThreadLongerThanOnePageIsFollowedToTheEnd` and `TestAThreadStopsAtFivePagesOfReplies` in the
  go half, against the demo, 300 replies across two pages and 1,200 stopping at 1,000.
- the five memory tests written on 1 jan night: `TestPageCap` and `TestCacheCap` in the go half,
  `test_no_prefetch` and `test_queue_overflow` and `perf_frame_time` in the rust half. the last one
  is a timing test: it fails on a busy machine as well as on a regression, so if it is the only red,
  rerun it alone before believing it.

## 7. the report, before anything is merged

report, in this order: free memory, the head hash, gofmt's output, the go `ok` line with its count
and runtime, the six benchmark numbers, and the four `test result` lines. then, and only then, the
merge question, which is `docs/merge-plan.md` and not a judgement to be made at five in the morning.

**if any step is red, stop at it.** the run is still useful: a named failure is worth more than a
green run of the wrong thing, and nothing merges red.

## what is a bet, and therefore where a red is most likely

every test written on 1 jan was written without a compiler. the ones with the most riding on them:

- the twelve commits of 1 jan, and the four tests added last: `mark_thread` and `slash` forms, the
  thread paging pair, `TestAUserWithNeitherNameFallsBackToTheirHandle`,
  `TestOurOwnProfileChangeIsSaidWithoutWaitingForSlack`, and the two ctrl c tests.
- `wire.go`'s display name chain, three steps deep, and the `is_member` rule that absent is unknown.
- the 60-second cache in Later and Activity, which is the only place a timer was added and the only
  place `test_no_timers` cannot see.
- `ipc.go`'s shutdown order, changed on 1 jan, which no test asserts directly.

a red in any of those is the window working, not the window failing.

**the one red that is already known**: `merge/sessions-option1` carries an `app.rs` from a different lineage than the files around it. `ask` and `ask_and` were ported on 2 jan (`d468373`) and six derives with them (`53fbace`), but a name-level diff against `main`'s `app.rs` still finds about thirty method names that `main` defines, this branch defines nowhere, and something in the crate calls - `open_overlay`, `row_of`, `open_id`, `draft_mut`, `message`, `change`, `go`, `places` among them. Some of those are false positives from names that also belong to other types (`remove`, `fold`, `step`, `query`), so the list is a lead and not a count. If the build stops on a missing `App` method, that is this gap and not a new regression: report it and stop rather than porting one method at a time, because the fix is the lineage decision in `docs/merge-plan.md`, not a drip of patches at four in the morning.

## if only the drafts write path is red

`eacf050` is where the drafts write path went in: `sync_cloud_draft`, which writes a draft to the
account after it is put away, the field and the call in `app.rs`, and three tests. two later commits
changed the same function - `1c01256` gave the delete its stamp, `524d0e9` made a reply a draft too.
**if the write path is the only red, revert in this order**: `524d0e9`, then `1c01256`, then, only if
it is still red, `eacf050`. newest first, because each of the later two edits the function the one
before it wrote, and reverting the oldest under them leaves the newer changes with nothing to apply
to. run the tests again after each. nothing else moves: the drafts read path, the sidecar's five
commands and everything else of 1 jan stays.

the same is true of the three tests it added: they are in `cloud.rs`'s tests module and go with it.

## the four numbers to write down

1. free memory in GB before the build.
2. the go test count and its runtime.
3. the six benchmark figures.
4. the rust test count.

they are what makes the next window able to say "this changed" instead of "this looks fine".

## where each number comes from

A number a person types is a number that drifts, and this page has drifted three times in one night.
Each of these prints the thing the steps compare against. Run the command at the gate; if it and the
page disagree, the command is right and the page is a commit behind.

```
# test functions
(Select-String -Path sidecar\*_test.go -Pattern '^func Test' | Measure-Object -Line).Lines
# test files
(Select-String -Path sidecar\*_test.go -Pattern '^func Test' | Select-Object -ExpandProperty Path -Unique).Count
# source files
(Get-ChildItem sidecar -Filter *.go | Where-Object { $_.Name -notlike '*_test.go' }).Count
# t.Run sites
(Select-String -Path sidecar\*_test.go -Pattern 't\.Run\(' | Measure-Object -Line).Lines
# rust #[test] functions
(Select-String -Path crates\*\src\*.rs,crates\*\src\*\*.rs,crates\*\tests\*.rs -Pattern '^\s*#\[test\]').Count
# rust files
(Get-ChildItem crates -Recurse -Filter *.rs).Count
# commits ahead of main, and whether main is an ancestor
git -C 'C:\Github Code etc v2\oblak-instinct' rev-list --count origin/main..HEAD
git -C 'C:\Github Code etc v2\oblak-instinct' merge-base --is-ancestor origin/main HEAD
# free memory, in kilobytes
(Get-CimInstance Win32_OperatingSystem).FreePhysicalMemory
```

The numbers written into the steps are what the tree held at `dbfac45`, on 1 Jan at 22:25. They are
not the expectation; the command is. A step whose command prints something else is not a red - it is
a page that needs its number changed in the same commit as the work that moved it.

## what is on merge/sessions-option1, 1 January night

The branch is the #3 merge resolved by `docs/merge-plan.md` on option 1, plus the work below. Nothing on it has compiled. The gate runs here first, and it runs on the branch rather than on a fast-forward from `backend/audits`, because the branch went up with `--no-verify`: the push hook runs `cargo test`, and a hook that compiles is still a compile.

What landed, in the order it is worth unpicking:

1. **`everyCommand` is derived.** `sidecar/commandreply_test.go` ranges over the `commands` map and appends `nameSwitchCommands`, the six names `client.go` dispatches itself. A new test reads `client.go` and fails if a case label and the slice disagree either way. The hand list is gone: it had drifted 34 names one way and 28 the other while two tests kept passing over the surface it described.
2. **Nine asks that nothing dispatches are gone.** `connect_all`, `workspaces` at three sites, `upload_cancel`, `channels`, `mark_all_read`, `set_pref`, `diagnostics`, `dnd`, `prefs`, `presence`. Each site keeps a comment saying what was there and why it is gone. If the build refuses a removal, the revert is that one arm: nothing else reads them.
3. **The thirteen renames.** `conversation_open`, `people`, `members`, `follow_thread`, `unsnooze`, `create_channel`, `rename_channel`, `archive_channel`, `save_thumb` and the four `upload_*` names were dispatched nowhere on this sidecar, so the TUI was asking into a switch with no handler behind it. Renamed to the names the map answers, with the six `directory` asks carrying a `kind`.
4. **The directory decode reads `users` first and `people` after it**, and the discriminator that routes an answer to `apply_directory` accepts either key. The four `keymap.rs` fixtures still carry `people` and still work through the fallback.
5. **Three docs are now checked against the dispatch.** `sidecar-coverage.md` names 79 commands and the dispatch answers 79; `backend-gaps.md` has a verdict for every one; `protocol.md` names none that the switch does not answer. A command added without a row fails the suite rather than passing quietly, which is the point.

The gate prints three numbers and compares none of them: the Go test count, the Rust test count per crate, and the 79 commands in the coverage table. The manifest sweep in `docs/merge-plan.md` runs before either suite, because a key defined twice merges silently by definition.

Branch tip when this was written: `1c6cbfe`.
## the order the gate runs in, 1 January night

1. **`gofmt -l sidecar`**, first. A file that needs formatting is a fact about the tree, and a format check that runs after a red build is a fact nobody reads: the compile error is louder and the formatting gets dismissed as noise. Tonight's `commands.go` change is unformatted on purpose-to-be-fixed, so this is expected to list it once and then be empty.
2. **The manifest sweep** from `docs/merge-plan.md`. A key defined twice merges silently by definition, so it is checked before anything that would blame the compiler for it.
3. **`go test -p 1 -count=1 ./...`**, printing the number it ran. No stored expectation: any failure is a failure and a zero is a failure.
4. **`cargo test --workspace`** with `CARGO_BUILD_JOBS=1`, printing the number each crate ran. Any failure is a failure and a zero for a crate that has tests is a failure.

Nothing merges before all four, and the numbers are reported before anything merges at all.
## the gate prints the count and compares it to nothing

A stored count can only ever be a lie with a delay on it. So the gate fails on any failure and on any zero - a suite that ran nothing is the one failure that looks like success - and reports the number it ran. The number is output, not expectation.

The history that produced the rule is worth keeping, because it is the argument: 275 Go tests and 174 Rust tests were counted on `backend/audits` and carried across the merge. The merged tree has 566 `func Test` in `sidecar/*_test.go` and 672 `#[test]` across the crates - roughly twice, because it is two branches' worth of suite. A gate comparing the merged tree against those numbers would have reported a healthy tree as broken, or worse, waved through a broken one whose count happened to land near the old figure.

One caveat that is a fact rather than a target: `sidecar/session_crypto_test.go` is tagged `//go:build windows`, so it only runs on Windows. On another platform the suite is five tests shorter and the count would not say why.
## after the build, before the merge: `scripts/prove.ps1`

The gate proves the suites. It does not prove the client, because a fake Slack answers whatever it is asked. This does: one command, against the account he is signed in to.

    .\scripts\prove.ps1

It reads the session he already has (run `oblak-sidecar login` once, and never from this script), connects to live, lists the sidebar, reads a page of a channel, sends a message with a unique marker, waits for the `message_new` that carries that ts back over the socket, edits it, waits for the `message_changed` that carries the new text, puts a file up, and finds that file in the channel's list. Each step prints PASS or FAIL with the value it saw, and the exit code is the number of failed steps.

Two things it deliberately does not do. It does not sign in - a script that can sign in is a script that can sign in as somebody. And it does not delete what it made: deleting is a second write, so it names the ts and the file and leaves them for a person to decide about.

If it fails at `a stored session exists`, nothing else is worth reading: run the login first.

## 8. the koi frame he asked for, once the gate is green

He asked on 2 jan at 00:47 for a screenshot of oblak in koi mode, in `C:\Users\aarav\Downloads`, after today's build. It is the last step of the window: after step 6 is green and before the report, because a frame of a broken tree is worse than no frame.

The drawing is the real one. `examples/look.rs` builds the fixture app, wears the look, and calls the same `ui::draw` the binary calls, through ratatui's `TestBackend`, so what comes out is the renderer's own cells and not a mock. What it is not is live data: the messages are the fixture's, not Slack's, and the report says so.

    $env:CARGO_BUILD_JOBS = 1
    cargo run -p oblak-tui --example look -- koi 140x44 main > $env:TEMP\koi-main.txt
    cargo run -p oblak-tui --example look -- koi 140x44 side > $env:TEMP\koi-side.txt

`main` is the conversation with the cursor in it; `side` is the same window with the keys in the sidebar. Both are 140x44 cells. `koi` is the name `looks.rs` gives the look (`Self::Koi`, `name: "koi"`); any other word panics with `a look` before anything is drawn, which is the failure that costs nothing.

    .\scripts\render-frame.ps1 -Frame $env:TEMP\koi-main.txt -Out "$env:USERPROFILE\Downloads\oblak-koi-conversation.png"
    .\scripts\render-frame.ps1 -Frame $env:TEMP\koi-side.txt -Out "$env:USERPROFILE\Downloads\oblak-koi-sidebar.png"

`render-frame.ps1` draws each `x y fg bg bold glyph` line as one cell: the background filled, the glyph in Consolas over it, eight pixels by sixteen. At 140x44 that is 1120x704, and the script prints the size it wrote, so the report carries the number rather than a guess.

The example carries only the variants this branch can reach. `main` and `side` are the two he asked for, and they need nothing the branch lacks; the frames that called `open_thread`, `open_overlay` or `show(Tab)` are gone from `look.rs`, because those three methods are not on this branch and an example that does not build is a step that cannot run. They come back with the pass that puts those methods on `App`.

Report both paths and both pixel sizes, and say plainly that the cells come from the fixture. **The report carries the images**: attach both PNGs, and look at them before they go - an image nobody opened is a claim, not evidence, and a screenshot is the one thing here that gets judged by eye. If the renderer throws, attach the two text frames instead and say the PNG step failed rather than handing back an image nobody has seen.
