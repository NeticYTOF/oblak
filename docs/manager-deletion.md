# deleting the manager runtime: scope, not a deletion

Decided 2 jan: the workspace runtime wins. `main.go:47` builds `newClient(c)` and `main.go:58` runs
`serve(os.Stdin, c, k)`; `newManager(c)` is called in exactly one place in the tree,
`emitstall_test.go:58`. So the manager half is compiled, unit-tested in isolation and never
constructed, and it is the losing lineage's runtime. This page says what deleting it costs.

## 1. the split, file by file

**workspace runtime only** (receivers on `*client` / `*workspace`, nothing else):
`client.go` (20), `commands.go` (91), `drafts.go` (5), `files.go` (8), `live.go` (11), `quiet.go` (8).

**manager runtime only** (receivers on `*manager` / `*live` / `*notifier`):
`runtime.go` (73), `sessions.go` (21), `notify.go` (14).

**shared, no receivers of either kind, used by both or by one and harmless to the other:**

| file | what it provides | who uses it |
| --- | --- | --- |
| `api.go` | the Slack API client, retries, the `notify` rate-limit hook | both |
| `socket.go` | dialling and the socket frame loop | both |
| `wire.go` | the wire structs (`wireMessage`, `wireChannel`, `wireUser`, `wireCard`, ...) | both |
| `session.go`, `session_crypto_*.go` | stored session records, encryption | both (`client.load`, `manager` sessions) |
| `log.go` | `logf` | both |
| `rss_*.go` | `rssKB`, the sidecar's own memory | both diagnostics |
| `ipc.go` | `conn`, `serve`, the line loop, the ordered/read split | the binary |
| `queue.go` | the coalescing event queue (`w.q`) | workspace |
| `login.go` | the browser sign-in flow | workspace (`client.login`) |
| `demo.go` | the fake Slack (`--fake`, tests) | tests |
| `main.go` | the entry point | the binary |

**the surface actually shared between the two runtimes is almost nothing.** Every type and constant
declared in `runtime.go`, `sessions.go` and `notify.go` was checked against every workspace-side file:
two hits, and both are the word `live` in a comment or a string, plus `wireCard` in a comment. So the
manager files can go without moving anything into the workspace side. That is the single most useful
fact on this page and it is worth re-checking with `go build` rather than trusted, because a name
collision in a comment looks the same as a use in a grep.

## 2. the seven events, and where each would go

| event | where the manager emits it | what the workspace runtime would need |
| --- | --- | --- |
| `send_result` | `runtime.go:800` (error), `:820` (ok), `:1793`, `:1987` | **nothing - do not port it.** `manager.send` is called from nowhere in the tree (checked: the only `.send(` calls in non-test code are `w.send` in `commands.go:910` and `sock.send` in `live.go:118`). In the workspace runtime a send *is* a command, so a failure comes back as an `ok:false` reply and the client already shows it, puts the words back in the composer and marks the message failed. The event existed because the manager's send could happen with no request behind it. Nothing needs it here. |
| `upload_progress` | `runtime.go:1850`, inside `putUploadBytes` | a progress callback inside `workspace.uploadOne` (`files.go`), which today posts the bytes in one blocking call and reports nothing until it returns. Real work: the upload has to stream, or the line stays empty. |
| `upload_failed` | `runtime.go:1856` | nothing - the workspace's `upload` returns the error as the command's refusal, which the client already shows on the card. The event would say it twice. |
| `save_progress` | `runtime.go:2133` | the same callback inside `workspace.saveFile` (`files.go`). Same work as `upload_progress`. |
| `members_changed` | `runtime.go:2950` (invite), `:2969` (kick) | `workspace.invite` and `workspace.kick` (`commands.go`) know the channel and the ids when they succeed, and `w.emit` is available there. Cheap: emit `{channel_id, added}` / `{channel_id, removed}` after the call returns. Without it the header's count only moves when the channel is reopened. |
| `thread_upsert` | `runtime.go:2221`, in `followThread` | `workspace.subscribe` (`commands.go:1237`) knows `channel_id`, `root_ts` and `on` and can emit `{channel_id, root_ts, subscribed}` on success. Cheap, and without it the client's follow state never moves. |
| `error` (a panicked frame) | `runtime.go:1103`, in `recoverFrame` | **`live.go` has no `recover` at all.** A panic in the workspace's frame handler takes the process down today. This is the one of the seven that is a fault rather than a missing line: the workspace needs its own `recoverFrame` around the frame dispatch, reporting `error` with the frame type. |

So of the seven: one is unnecessary (`send_result`), one is already covered by a reply
(`upload_failed`), two need the upload to stream first (`upload_progress`, `save_progress`), two are a
few lines each (`members_changed`, `thread_upsert`), and one is a real gap (`error` around a panicked
frame).

## 3. what breaks if the three files go today

- **Tests that only exercise the manager** and go with it: `runtime_test.go`, `emitstall_test.go`
  (the only `newManager` caller), `notify_test.go`, `notify_names_test.go`. That is most of the Go
  test mass in those areas - `runtime_test.go` alone is the largest file in the package.
- **Tests that pass a `*manager` through a helper but test something else**: `activity_threads_test.go`
  (`threadRow(t, m *manager, ...)`, `followed(...)`) and `slackerrors_test.go`. These need their
  helpers rewritten to take the fake Slack directly, not deleted. That is the fiddly part and it is
  its own commit.
- **`session_local_test.go`** builds a manager too; check it the same way.
- **The workspace side imports nothing from them** (section 1), so `go build ./...` should pass after
  each step. `go vet ./...` is the check that catches a leftover reference the build tolerates.
- **The Go test count drops**: 570 test functions today; expect roughly 100 fewer, and the new number
  should be written down here once it is known rather than guessed.

## 4. the deletion as commits, smallest first

Each one ends with `go build ./...` (and `go vet ./...`) in the window. If a step does not build, the
step is wrong, not the plan.

1. **`sidecar: the manager tests stop taking a manager`** - rewrite the `*manager` helpers in
   `activity_threads_test.go`, `slackerrors_test.go` and `session_local_test.go` to take what they
   actually use (a fake Slack, a `*live`, a session record). No production file changes. Builds and
   tests pass with the manager still present.
2. **`sidecar: delete runtime.go`** - the largest manager file, with `runtime_test.go` and
   `emitstall_test.go`. This is the step most likely to fail, because `runtime.go` declares the most
   names; if the build names something the workspace side uses, move that name into the file that uses
   it in this same commit.
3. **`sidecar: delete sessions.go`** - the `manager` and `live` types, `newManager`, `queueDepth`, the
   session registry. Nothing left references them after step 2.
4. **`sidecar: delete notify.go`** - the notifier, with `notify_test.go` and `notify_names_test.go`.
   `runtime.go` was its only consumer.
5. **`sidecar: the workspace runtime recovers a panicked frame`** - the `error` event from section 2,
   added to `live.go`'s frame dispatch, with a test that panics inside a handler and asserts the
   process is still up and the event went out.
6. **`sidecar: members_changed and thread_upsert from the workspace runtime`** - the two cheap events,
   each with a test that drives the command and reads the event off the fake socket.
7. **`sidecar: the sweep`** - `grep -n "manager\|notifier\|newLive" sidecar/*.go` should return only
   comments; update `docs/audits.md` and this page with the final counts.

Steps 1 to 4 are the deletion. Steps 5 and 6 are the part that makes the client's waiting arms live.
Step 7 is the proof.