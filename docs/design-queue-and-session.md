# two fixes the window comes back to, designed before it runs

written 31 dec, after the window was set and before it ran. no code in this page. it exists so the two pieces of
work after the first green build are decided by argument rather than by whoever is awake at 04:30.

## 1. the event queue

### where it sits

the path today, and the reason for the bug:

```
socket reader goroutine   socket.go:126
  -> s.onFrame(f)         socket.go:135
    -> w.frame(f)         live.go:135
      -> w.emit(name, data)
        -> conn.emitWhile  ipc.go:101
          -> c.mu
            -> c.put     -> write to the client's stdout pipe
```

all of that is one goroutine, and it is the same one that answers Slack's pings (`socket.go:103`). a client that
stops reading blocks the write, so the reader blocks, the pongs stop, and Slack closes a connection that was
healthy. every command reply waits behind the same lock, so the whole sidecar stalls with it.

the queue goes between `w.emit` and `conn.emitWhile`:

```
reader -> w.emit -> [ queue ] -> writer goroutine -> emitWhile -> pipe
```

the reader never writes. the writer is the only goroutine that calls `emitWhile` for events, so the `seq`
numbering (`ipc.go:111`) stays monotonic without another lock. command replies keep their own path and their own
lock; nothing about them changes.

### what it holds

a fixed ring of 1024 slots, allocated once. it is a ring, not a promise: big enough that a slow paint never fills
it, small enough that a client which has genuinely stopped costs a few hundred kilobytes. a slot is the event's
name and its data as handed over. marshalling happens in the writer, not the reader, because the reader is the
goroutine being protected. nothing in a payload is written after it is queued: wire messages are built per event,
and a slice handed in is not touched again.

### what coalesces

| event | coalesces | key |
|---|---|---|
| `stale` | yes | `what` |
| `session` | yes | none, only the newest state matters |
| presence | yes | the user id |
| `channel_upsert` | no, for now | - |
| `message_new`, `message_changed`, `message_deleted` | never | - |
| `reaction`, `pinned`, `saved` | never | - |

coalescing replaces the pending slot in place, so a coalesced event keeps the position of the first one. that is
harmless for `stale`, which the client answers by asking again, and right for `session`: a pending `reconnecting`
overtaken by `live` should never be drawn at all.

what must never coalesce is anything a person would see twice or lose once: a new message, an edited one, a
deleted one. two `message_new` with different ts are two rows.

### when it is full

this is the part with no clean answer today, and it should be decided before it is written.

- a coalescable event, full: merged. it never grows the queue.
- anything else, full: the oldest queued event is dropped and counted.

decided 31 dec: drop and count, never block. blocking is the bug this queue exists to fix; a queue that blocks is
the same bug with more memory.

dropping is only acceptable if the client is told, and the client can only be told with an event it already
understands. `apply.rs:696` handles `stale` with `what` of `sidebar` or `emoji` and ignores everything else. so
v1 emits one `error` event at the next drain, saying how many events were dropped and that leaving the channel
and coming back reloads it. `apply.rs` puts `error` on the status line, which is the only place available without
touching the UI crate.

the proper signal is `stale` with `what: "all"`, which needs one arm in `apply.rs:696`. that file belongs to
Opus. this note asks for it rather than assuming it: until that arm exists the queue cannot say "ask again" in a
way the client understands.

dropping happens at enqueue time, so a dropped event never gets a `seq`. the client never sees a gap in the
numbers, which is the property worth keeping.

### how it is tested

two tests, both new.

1. a unit test with a writer that blocks: a `conn` over a writer whose `Write` waits on a channel. enqueue 2000
   events, assert the enqueues returned (with a deadline, so a regression fails instead of hanging), unblock the
   writer, and assert the survivors arrive in order, the coalesced ones merged, and exactly one `error` naming
   the count.
2. the one that proves the bug: a fake Slack socket - gorilla's upgrader over `httptest`, reachable because
   `session.sockets` overrides the address (`session.go:32`) - with the sidecar's stdout a pipe the test does not
   read for a few seconds while frames arrive. the assertion is that the fake socket kept receiving pongs. today
   that fails; with the queue it passes.

### what it does not fix

- a client that never reads still loses events. it loses them knowingly now.
- the reader can still be slowed by a frame handler doing real work: `w.frame` decodes, and some frames emit
  several events. the queue takes the write off the reader, not the work.

## 2. the dead session

### the signals

there are four, and the loop uses none of them.

1. the upgrade's response. `dial` (`socket.go:80`) throws it away: `conn, _, err := d.DialContext(...)`. gorilla
   returns the response with `ErrBadHandshake`, so a 401 or a 403 is visible there today and is not looked at.
2. the close code. `run` returns a `websocket.CloseError` carrying Slack's code and text; today the code goes
   with the error. recording it costs nothing and is the only evidence there will ever be.
3. an API answer: `invalid_auth`, `not_authed`, `token_revoked`, `account_inactive`, or a body that is not JSON (a
   redirect to a login page). `api.go:126` already turns these into `errSessionDead`, and `client.go:171` turns
   that into `expired` - but only when a command happens to run.
4. `authTest` at connect (`client.go:213`), which catches a session that was already dead on arrival.

### the classification

| what happened | class | what the loop does |
|---|---|---|
| dial error with no response, a timeout, a 5xx | network | retry with today's backoff, forever |
| handshake 401 or 403 | refused | retry twice over about 30 seconds, then `expired` and stop |
| a close code in Slack's auth range | refused once an API answer confirms it | as above |
| an API dead-session code | refused | `expired` at once, and stop the loop |

two refused upgrades rather than one, because a proxy or a captive portal can answer a handshake with something
that looks like a refusal exactly once.

### what a person is shown

- network: `reconnecting`, as today, and no prompt. after two minutes of continuous failure the status line gains
  the elapsed time, because "reconnecting" with no end is what makes people quit an app. that needs an `error`
  line, which replaces whatever else the status line was saying - that is the cost, and it is smaller than a
  screen that lies about being nearly back.
- refused: `expired` and the sign-in card, which the client already has (`apply.rs:737`). the card should carry
  Slack's own word for why, not ours.
- an unknown close code: network, forever. guessing "refused" on a code we do not know would sign people out on a
  flaky connection, which is worse than a long reconnect.

### when a retry becomes a prompt

exactly when Slack answered with a refusal, and never on the absence of an answer. evidence of a dead session
means a prompt; no evidence means keep trying and say how long it has been.

### what it needs

nothing new in the protocol: `expired` exists (`oblak-protocol/src/lib.rs:220`) and the client maps it. the
sidecar needs the response kept in `dial`, the close code kept from `run`, a counter in `keep` for the refused
class, and a `return` instead of another round when the class is refused.

### what cannot be decided without a real account

- which close codes Slack uses for a revoked token. the design records the code and treats unknown ones as network
  until an API answer says otherwise.
- whether a refused upgrade arrives as 401, 403 or a redirect. all three are refused and the design does not care
  which.


## 3. the session state machine

the states exist already: `oblak-protocol/src/lib.rs:218` names them and `apply.rs:735` maps them. what the loop
lacks is the rule for moving between them. written out, it is four states and five moves, and anyone can hold it in
their head.

| state | what the person sees | what moves it on |
|---|---|---|
| `connecting` | the status line says connecting, the frame is drawn from the cache | `hello` -> `live`; an API answer that the session is dead -> `expired` |
| `live` | the filled dot, nothing else | the socket dies -> `reconnecting` |
| `reconnecting` | the status line says reconnecting; after two minutes it also says for how long | `hello` -> `live`; a second refused upgrade, or an API answer that the session is dead -> `expired` |
| `expired` | the sign-in card, carrying Slack's own word for why | a new sign-in -> `connecting`. nothing else |

the invariant that makes it trustworthy: **only a refusal produces `expired`, and the absence of an answer never
does.** a refusal is Slack saying no - a handshake answered 401 or 403, or an API answer of `invalid_auth`,
`not_authed`, `token_revoked`, `account_inactive`, or a body that is not JSON. a bad network, a timeout, a 5xx, a
close code we do not recognise: all of those stay in `reconnecting` for as long as it takes, and the screen says
how long.

two refusals before `expired` rather than one, because a proxy or a captive portal can answer a handshake with
something that looks like a refusal exactly once.

`expired` is a terminal state for the socket: the loop returns and stops dialling. the workspace stays usable so
the client can ask it things and be told the session is dead; a new sign-in builds a new workspace.

## 4. the patch, in order

Applied on 1 Jan on `backend/audits`: bug 2 in `5a2e17a` (the `dialError`, the refusals counter, the closed-channel
stop) and bug 1 in `b6e6e84` (the queue, the push, the flush before a reply). Two things changed on the way and are
recorded here rather than quietly: `emit` says things straight out when a workspace has no queue, which is how a
workspace made by hand in a test still works; and the queue's sink takes a context, so the shutdown drain can write
with one that is not the one that just ended. Because of the second, the test bodies on `backend/queue-tests` need
their `newQueue` call adapted from `func(name, data)` to `func(ctx, name, data)` before they will compile.

three rules for the whole patch: no renames, no rewrites, no new dependencies, and nothing under `crates/`. each
piece below is a diff that can be applied and reviewed on its own, and each ends with the test that proves it.

**bug 2 lands first.** it is smaller, it does not touch the emit path, and it is the one that changes what a person
sees when their session dies. bug 1 changes how events reach the client, which is the bigger blast radius; landing
it second means a failure at the gate is unambiguous.

### 4.1 bug 2: a dead session stops looking like a bad network

**piece 1 - keep the handshake's answer.** `sidecar/socket.go:88`, inside `dial` (`socket.go:80`).

before:

```go
	conn, _, err := d.DialContext(ctx, socketURL(base, teamID, token), header)
	if err != nil {
		return nil, err
	}
```

after:

```go
	conn, resp, err := d.DialContext(ctx, socketURL(base, teamID, token), header)
	if err != nil {
		return nil, &dialError{err: err, status: statusOf(resp)}
	}
```

and below `dial`, three small declarations. `errors`, `fmt` and `net/http` are already imported.

```go
// dialError is a handshake that did not become a socket, with the status Slack
// answered with when there was one. A 401 or a 403 is a refusal, not a bad network.
type dialError struct {
	err    error
	status int
}

func (e *dialError) Error() string { return fmt.Sprintf("dial: %s (status %d)", e.err, e.status) }
func (e *dialError) Unwrap() error { return e.err }

func statusOf(resp *http.Response) int {
	if resp == nil {
		return 0
	}
	return resp.StatusCode
}

// refused says whether Slack answered the handshake by refusing this session.
func refused(err error) bool {
	var d *dialError
	if !errors.As(err, &d) {
		return false
	}
	return d.status == http.StatusUnauthorized || d.status == http.StatusForbidden
}
```

touches nothing else: every caller of `dial` treats the error as an error, and the wrapper keeps `Unwrap` so
`errors.Is` against the gorilla error still works.

**piece 2 - count refusals and stop.** `sidecar/live.go:27`, `keep`.

before: the loop as it stands, with `sock, err := dial(...)` at `live.go:30`, `err = sock.run(ctx)` at `live.go:37`,
the clear at `live.go:40`, `lost()` at `live.go:49` and the wait at `live.go:50`.

after, three additions and nothing removed:

```go
func (w *workspace) keep(onFrame func(frame), lost func()) {
	refusals := 0
	for attempt := 0; w.ctx.Err() == nil; attempt++ {
		...
		if err == nil {
			refusals = 0
			... // unchanged
		}
		if w.ctx.Err() != nil {
			return
		}
		if refused(err) {
			refusals++
			if refusals >= 2 {
				// Slack refused the handshake twice. No number of retries fixes a
				// dead session; only a new sign-in does.
				w.emit("session", w.who.public("expired"))
				return
			}
		}
		... // unchanged: the attempt reset, lost(), the wait
	}
}
```

a good connection resets the count, so the two refusals have to be consecutive with nothing live in between.

**piece 3 - an API that proves the session dead stops the loop too.** `sidecar/client.go:170`.

before:

```go
	if ended(err) {
		w.emit("session", w.who.public("expired"))
	}
```

after:

```go
	if ended(err) {
		w.emit("session", w.who.public("expired"))
		w.stopListening()
	}
```

`stopListening` is a closed channel and a `sync.Once` on the workspace, made in `newWorkspace` (`client.go:289`),
and `keep`'s loop condition becomes `w.ctx.Err() == nil && !w.stopped()`, with the backoff select also listening on
it so an in-flight wait returns at once. that is six lines and it has no side effect on anything else, which is why
it is preferred here over `w.cancel()`: cancelling the workspace context would turn every later command on it into
a context error instead of Slack's own `invalid_auth`.

**the tests, in `sidecar/live_test.go`:**

1. a fake handshake that answers 401, a workspace whose socket address is the test server (`session.sockets`,
   `session.go:32`), and a loop that runs for a moment: two dials, one `session` event with `state: expired`, and
   the loop has returned.
2. the same with the server answering 500 every time: at least three dials and no `expired`, which is the network
   case staying the network case.
3. a 401 followed by a server that upgrades properly: one `expired` is not emitted, because a good connection in
   between resets the count. this is the test that catches someone "simplifying" the counter away.
4. a command whose API answer is `invalid_auth` emits `expired` and the loop stops dialling.

### 4.2 bug 1: the event queue

**piece 1 - the queue itself, in a new file `sidecar/queue.go`.** nothing else changes in this piece.

```go
// The queue between a frame handler and the client's pipe. The reader must never wait
// on a write: it is the goroutine that answers Slack's pings, and a client that stops
// reading used to take the socket - and every command reply - down with it. See
// docs/design-queue-and-session.md.
type queued struct {
	name string
	data interface{}
	key  string // empty when the event cannot be merged
}

type queue struct {
	sink   func(name string, data interface{}) error
	mu     sync.Mutex
	held   []queued
	drops  int
	wake   chan struct{}
	closed bool
}
```

the methods, each small:

- `push(name, data)`: a key for the three that merge (`"stale:" + what`, `"session"`, `"presence:" + user`), a scan
  of `held` for that key, replace in place if found. otherwise, if `len(held) == queueDepth` (1024), `held =
  held[1:]` and `drops++`. then append, then a non-blocking signal on `wake`.
- `run(ctx)`: wait on `wake` or `ctx.Done()`. on `wake`, take everything under the lock into a local slice, then call
  `sink` for each in order, outside the lock. when `drops > 0`, after the drain, call `sink("error", obj{"message":
  fmt.Sprintf("%d events were dropped while the app was not reading; leaving this channel and coming back reloads
  it", drops)})` once, and reset the count.
- `flush()`: the same drain, called synchronously. this is what keeps a command's events ahead of its reply.
- `run`'s `ctx.Done` case: drain what is held with `context.Background()` as the context, so the last thing said -
  often `expired` - is not swallowed by the cancellation that produced it. bounded by one second.

**piece 2 - `emit` becomes a push.** `sidecar/live.go:16`.

before:

```go
func (w *workspace) emit(name string, data interface{}) {
	_ = w.out.emitWhile(w.ctx, name, data)
}
```

after:

```go
func (w *workspace) emit(name string, data interface{}) {
	w.q.push(name, data)
}
```

and in `newWorkspace` (`client.go:289`), two lines: build the queue with a sink of `w.out.emitWhile(w.ctx, ...)`,
and `go w.q.run(w.ctx)`.

the two `k.out.emit` calls in `client.go` (216, 220) stay synchronous on purpose: they happen while a workspace is
being connected, before the reply that answers the connect, and they are the two events whose order against that
reply matters.

**piece 3 - a reply flushes first.** `sidecar/client.go:113`, `handle`, immediately after `k.run` returns and before
either branch:

```go
	if w := k.current(); w != nil {
		w.q.flush()
	}
```

this is what keeps the `edit` event ahead of the `edit` reply, and it cannot hang the reader: a client that sent a
command is reading, and the flush happens on the goroutine that reads commands, not on the socket's.

**the tests:**

1. `sidecar/queue_test.go`: a sink over a writer that blocks on a channel. push 2000 events, assert the pushes
   returned under a deadline, unblock, assert order, assert the merged ones are merged, assert exactly one `error`
   naming the count.
2. `sidecar/live_test.go`: the fake socket over `httptest` with an unread pipe - the test stops reading the conn
   for two seconds while frames arrive, and asserts the fake socket kept getting pongs. this is the test that fails
   today.
3. one test that a `session` event pending when `live` arrives is written once, and that it is `live`.
4. one test that `flush` puts a pending event before the reply that follows it, using a buffer and the real `handle`
   path if it can be reached, or the queue directly if not.

### 4.3 the order, and the one place they touch

bug 2 first, then bug 1, for the reason at the top of this section.

they touch in exactly one place, and it decides a detail of piece 1 of the queue: `client.go:170` emits `expired`
and then stops the loop. while `emit` is synchronous that is safe. once `emit` is a push, the event sits in the
queue and the cancellation that follows would drop it, because `emitWhile` refuses to write once its context is
done. hence the rule in the queue's `run`: **on shutdown, drain with a context that is not the one that just
ended.** that is the whole reason the rule exists, and it is worth a comment in the code.

### 4.4 what the gate runs

after bug 2: `cd sidecar && go test ./...`. after bug 1: the same, then the Rust gate untouched, because nothing in
this patch is outside `sidecar/`. one attempt each, the exact error line and exit code reported rather than a retry
with different flags.

### 4.5 what this patch does not do

- it does not fix bug 3, the lost send on a dead-but-unnoticed connection. that one belongs with the queue's
  writer, where a failed write can be noticed and the socket marked dead at once, and it is a separate diff.
- it does not add `stale: "all"`, which is Opus's arm to add; the queue says `error` until then.
- it does not touch the protocol, the store, or anything under `crates/`.

## decided, 31 dec

- the queue is 1024 slots, a ring rather than a promise, sized so a slow paint never fills it and a client that
  has stopped costs a few hundred kilobytes.
- it drops and counts, and never blocks.
- the dead-session classification above stands as written: two refused upgrades before `expired`, unknown close
  codes staying network forever, Slack's own word carried through. signing someone out on a flaky line is the
  worse of the two errors.
- v1 ships on the `error` line. `stale: "all"` is not being asked for now.

## for the handover page

`docs/live-session-handover.md` is the page Opus reads, and it lives on `theme/koi-port`, not on this branch, so
the item below is written here to be pasted in when the branches meet rather than added there by this branch.

> **optional, one arm in `apply.rs`.** `apply.rs:696` handles `stale` with `what` of `sidebar` or `emoji` and
> ignores the rest. adding `"all" => app.reload()` plus `app.ask("sidebar", {})` would let the sidecar say "you
> missed events, ask again for what is on screen" instead of putting a line on the status bar. until then the
> sidecar sends an `error` line naming the count, which is honest and uglier. no other change is needed on the
> sidecar side: it sends `stale` with `what: "all"` only once this arm exists.

## every wait in the sidecar, 1 jan

The UI's waits are rationed by `docs/memory.md` rule 5 and enforced by
`crates/oblak/tests/timers.rs`. These are the sidecar's, one line each, all allowed and all
bounded. A new one is a change to this list, not a line in a file.

- `client.go`, `know`: `time.NewTimer(nameWait)`, 1.5 s. A page waits this long for the names in
  it before going without them. Since 1 jan `wires` does not wait at all, so what is left is the
  sidebar's names, a person card and a channel's members.
- `client.go`, `look`: `time.After(limited.seconds)`. Slack's own `Retry-After`, waited once,
  inside a 20 s context.
- `live.go`, `keep`: `time.After(backoff + jitter)`, 1 s doubling to 30 s. The reconnect.
- `socket.go`, `run`: `time.NewTicker(deadline*2/5)`, 24 s. Our own ping against a 60 s read
  deadline, so a quiet workspace is not a dead one.
- `login.go`, `waitForDevTools`: `time.Sleep(250 ms)` for up to 30 s. Chromium writes
  `DevToolsActivePort` when it is ready and there is nothing to subscribe to.
- `login.go`, `runLogin`: `time.Sleep(2 s)` for up to the login timeout, ten minutes. Polling the
  throwaway browser for a signed-in tab.
- `demo.go`, `wait`: `time.After(t)`. The fake Slack's own pauses. Nothing ships it.
