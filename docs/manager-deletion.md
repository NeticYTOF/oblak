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
| a channel's notification level (`Row.notify`, see `docs/adapter.md`) | nothing emits it: `notify_settings` was the manager's command and went with the tag | **the port here is a command, not an event.** Slack answers a channel's notification level through `users.prefs.get` / `conversations.info` per channel, and until a `notify_settings`-shaped command exists the UI's notify column would have to lie about it. It belongs on this list beside `notify`, `thread_upsert`, `members_changed` and `error`. |

So of the seven: one is unnecessary (`send_result`), one is already covered by a reply
(`upload_failed`), two need the upload to stream first (`upload_progress`, `save_progress`), two are a
few lines each (`members_changed`, `thread_upsert`), and one is a real gap (`error` around a panicked
frame).

## 3. what breaks if the three files go today

- **Tests that only exercise the manager** and go with it: `runtime_test.go`, `emitstall_test.go`
  (the only `newManager` caller), `notify_test.go`, `notify_names_test.go`. That is most of the Go
  test mass in those areas - `runtime_test.go` alone is the largest file in the package.
- **The test package cannot build today, before any deletion.** `server`, `newServer` and `serveWith`
  are declared nowhere in the repo (every `.go` file under it was checked), and nine test files use
  them: `activity_test.go` (7 references), `commandreply_test.go`, `e2e_test.go`, `firstfive_test.go`,
  `ipcwiring_test.go`, `last_error_test.go` (3), `panicguard_test.go`, `runtime_test.go` (2),
  `slackerrors_test.go` (4). They are manager-era harness names: what answers commands now is `client`,
  and the loop is `serve(r io.Reader, c *conn, k *client)` at `ipc.go:137`. So the first step is not a
  rewrite of three helpers, it is putting the harness back over `client`.
- **Manager-era names are 287 references across 71 test files** (`*manager`, `newManager`,
  `managerWith`, `managerWithUser`, `dispatchMsg`, `.m.sessions`, `live{`, `m.get(`). The per-file
  sweep is a workstream of its own, and it is the real cost of the deletion, not the three files.
- **`activity_threads_test.go` has nothing to repoint at.** Its three manager tests drive the notifier's
  thread table through frames and read it back through `m.activity`. The workspace's `activity` builds
  thread rows from Slack's feed and keeps no table (section 5b), so those tests go with `notify.go`
  rather than being rewritten. The fourth test in the file builds a `newNotifier` directly and goes with
  `notify.go` too.
- **`session_local_test.go`** has one manager test, and it has no workspace equivalent to repoint at,
  because the workspace runtime lost the distinction it tests - see section 5a.
- **The workspace side imports nothing from them** (section 1), so `go build ./...` should pass after
  each step. `go vet ./...` is the check that catches a leftover reference the build tolerates.
- **The Go test count drops**: 570 test functions today; expect roughly 100 fewer, and the new number
  should be written down here once it is known rather than guessed.

## 4. the deletion as commits, smallest first

Each one ends with `go build ./...` (and `go vet ./...`) in the window. If a step does not build, the
step is wrong, not the plan.

1. **`sidecar: put the test harness back over client`** - add the three names the nine files use as
   thin wrappers over the workspace runtime, in one test file: `type server struct { c *conn; k *client }`,
   `func newServer(c *conn) *server { return &server{c, newClient(c)} }`, and
   `func serveWith(r io.Reader, s *server) error { return serve(r, s.c, s.k) }`. Then repoint
   `serverWith` (`slackerrors_test.go:29`) from `s.m.sessions["T1"] = &live{...}` to building a
   workspace over the fake and `k.swap(w)`, which is how the workspace runtime opens one without a
   handshake. No production file changes. This is the commit that lets `go test ./...` fail on
   assertions instead of on missing names, which is the difference between a gate that can tell you
   something and one that cannot.
   Two more names those nine files use are `s.handle` and `s.guard`. `handle` is a one-line call to
   `client.handle` and belongs in the shim. `guard(command, func())`
   (`panicguard_test.go:16,42`, `commandreply_test.go:135`) is not a wrapper: it is the manager's
   recover (`runtime.go:1103`), the same function section 2's `error` row is about, and the workspace
   runtime has no equivalent. So step 1 stops at `handle` and leaves `panicguard_test.go` as the test
   that step 5 brings back with the recover itself - a shimmed `guard` would either pass vacuously or
   be the real code under a test name, and neither is worth having.
   After it, the 71-file sweep, one file per commit.
2. **`sidecar: delete runtime.go`** - the largest manager file, with `runtime_test.go` and
   `emitstall_test.go`. This is the step most likely to fail, because `runtime.go` declares the most
   names; if the build names something the workspace side uses, move that name into the file that uses
   it in this same commit.
3. **`sidecar: delete sessions.go`** - the `manager` and `live` types, `newManager`, `queueDepth`, the
   session registry. Nothing left references them after step 2.
4. **`sidecar: the follow table moves to the workspace side`** - `follow`, `followed`, `sawReply`,
   `followedThreads`, `lastReply` and `maxThreadTimes` from `notify.go:248-340`, hung off `workspace`
   and driven by `workspace.subscribe` and the message frames, with `thread_upsert` emitted from
   `subscribe` on success. Decided 2 jan: moved, not deleted. It is state the Activity view wants, and
   deleting the file should cost a file, not a capability.
5. **`sidecar: delete notify.go`** - the notifier, with `notify_test.go` and `notify_names_test.go`.
   `runtime.go` was its only consumer, and step 4 has taken what is worth keeping.
6. **`sidecar: the workspace runtime recovers a panicked frame`** - the `error` event from section 2,
   added to `live.go`'s frame dispatch, with a test that panics inside a handler and asserts the
   process is still up and the event went out. This is also the test that brings `panicguard_test.go`
   back, since `guard` is what it exercised.
7. **`sidecar: members_changed from the workspace runtime`** - the one cheap event left after step 4,
   with a test that drives the command and reads the event off the fake socket.
8. **`sidecar: the sweep`** - `grep -n "manager\|notifier\|newLive" sidecar/*.go` should return only
   comments; update `docs/audits.md` and this page with the final counts.

Steps 1 to 5 are the deletion. Steps 6 and 7 are the part that makes the client's waiting arms live.
Step 8 is the proof.


## 5. what the deletion costs in behaviour

Two things the manager does that the workspace runtime does not, both found while scoping the tests.
Neither is an event, so section 2 does not cover them.

**a. `connect` no longer tells "the record will not open" from "no such workspace".** The manager
answers `errUnreadableSession` for a record it cannot open (`sessions.go:319`) and `errNoSuchWorkspace`
for one that is not there (`:322`). The workspace loops `k.load()` (`client.go:212-222`), which is
`loadAllSessions` and drops what it cannot open, then answers `errNoSession` for both. A person whose
session file is corrupt is told the workspace does not exist, which sends them looking for the wrong
problem - the exact confusion `TestConnectSaysWhenTheRecordWillNotOpen` (`session_local_test.go:31`)
exists to prevent. `loadSessionsReport` already returns the count and `session.go` stays, so the fix
sits inside `connect`: read through `loadSessionsReport`, and when the id is one of the unreadable ones
return an error the client can word differently. Then port the test with it. **Decided 2 jan: this one
gets fixed**, because a wrong message on the one screen that has already failed is worse than none.

**b. the notifier is state, not an event.** `notify.go` holds the follow table and the last reply ts per
thread (`follow`, `followed`, `sawReply`, `followedThreads`, `lastReply`, bounded at `maxThreadTimes`),
and it is what makes `thread_upsert` mean anything. The workspace's `activity` (`commands.go:1275`)
builds its thread rows from Slack's activity feed (`foldActivity`, `commands.go:1787-1823`) and keeps
nothing between calls, so deleting `notify.go` deletes the follow table rather than moving it. Whether
that is a loss depends on what the UI does with `subscribe_thread` today. Checked, and the answer is
that `thread_upsert` is not optional while the follow table is: the UI sends `subscribe_thread`
(`main.rs:1423`, the menu item at `cards.rs:1141`, the `f` key), it applies `thread_upsert`
(`apply.rs:1493`, whose comment says the sidecar says whether the thread is followed after every
change), and `app.thread_following` (`app.rs:491`) is what the thread on screen reads. Without the
event that indicator never moves. The rest of the notifier is smaller than it looks, though: the
Activity thread rows the UI draws come from the reply's `threads[]` (`apply.rs:739-746`), which the
workspace already fills from the feed, so only `followedThreads()` in diagnostics
(`apply.rs:1053-1066`, `followed_threads`) and `sawReply`'s last ts would go with the table. So the
port is `thread_upsert` plus somewhere to remember what was followed, and it is the smallest of the
three costs here, not the largest.

**b2. the bell has no source either.** `notify` is emitted only by `notify.go:377`, so with the notifier
gone a mention in a channel nobody is looking at raises no event at all, and the client's arm for it
(`apply.rs:1783`) reads as a working feature. That arm was added last night as a fix; what it needs is
the notifier, not the arm. It goes on the port list with `thread_upsert`, `members_changed` and `error`.

**c. no frame dedupe.** `notifierSeenMax` (512) is the manager's bounded set of frame keys, and Slack
re-delivers frames after a reconnect, which is what it was for. The workspace's `frame` (`live.go:179`)
and `message` (`live.go:289`) emit `message_new` for every frame with no seen-set; the only `seen` map
on the workspace is people eviction (`client.go:313`). If the UI drops a repeated `ts` on insert this
costs nothing; if it does not, a reconnect duplicates messages on screen. That is a one-line check in
the UI's insert path and I cannot answer it from the sidecar. **It is a question for the UI pass, not a
sidecar fix:** write it down and leave it, do not add a seen-set here to paper over it.
