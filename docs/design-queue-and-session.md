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
