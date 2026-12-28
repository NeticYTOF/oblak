# the four ways a connection fails, and what the client does

A person on a flaky connection meets these, not the happy path. Each row is what the code
does today, where, and what the person sees. Audited 26 dec by reading the paths, not by
guessing at them.

## 1. The sidecar dies mid-send

A command is written into a pipe whose process is gone. `c.send(...)` returns a `Result`,
and 57 of its call sites in `crates/oblak/src/main.rs` are `let _ = c.send(...)`: the write
fails and nobody is told. What saves it is the loop: `side.died()` (`main.rs:159`) notices
the process is gone on the next tick and puts `sidecar stopped, retrying in 1s` on the
status line, and the respawn follows. So the person sees a message, but from the process
check rather than from the failed send, which means a pipe that closes while the process
stays alive - the sidecar shutting its end without exiting - is silent: the command is lost
and nothing says so.

**Fixed 26 dec** (`review-log 308`), and not by moving 57 call sites: `Ipc` counts its failed
sends and keeps the name of the last one, and the loop takes that failure once a frame
(`take_failure`) and says `a command could not be sent: the sidecar's pipe is closed`. A take
rather than a count is what makes it right across a respawn, where a fresh connection starts
counting at zero again (`review-log 575`). One place, one sentence, and the call sites stay as
they are. A dead process is still noticed by
`side.died()` first, which is the more useful sentence when the process is really gone.
**And the sentence names the command** (`review-log 309`): `Ipc` keeps the name of the last
send that failed, so the line reads ``could not send `history`: the sidecar's pipe is closed``
rather than "a command". The name was already in `send`'s signature - the call sites did not
have to pass anything.

## 2. A command that never answers

The client has no timeout of its own: it writes a command and waits for the reply to arrive
through the queue. Most of the time that is right - the sidecar owns the deadlines (20 to 30
seconds per Slack call) and answers with an error when one expires. The failure that is not
covered is a reply that never arrives at all, and the state it leaves behind depends on what
was in flight. Two of those states stuck forever:

- `history_asked` stayed true, so paging back in that channel never asked again.
- `upload_name` and `upload_percent` stayed set, so `⇡ big.png 43%` sat on the composer line
  for the rest of the session.

**Fixed 26 dec** (`review-log 299`): a session event that says `live` is a connection that
has just opened, and it clears both. A `reconnecting` event clears neither, because the
connection may still deliver and dropping the upload line mid-flight would be a lie.
**What is still not covered:** a reply that never arrives while the session stays up. The
sidecar's own deadlines make that unlikely, and the fix for it is a client-side deadline per
request, which is a bigger thing than it looks (it needs a clock the tests can move).

## 3. A reconnect during an upload

The upload line is drawn from `upload_name` and `upload_percent`, which are set by the
upload's own events and cleared by its end. A reconnect in the middle used to leave them
set - see above; a `live` session now clears them. The file itself is the sidecar's to
finish or fail, and the client shows nothing about it either way: it has no upload id to
ask after.

**Verdict:** the stuck line is fixed; a resumed upload is not a thing this client can do,
and it does not pretend to.

## 4. A page that comes back as an error

Handled, and handled well. `apply_line` matches `ok: false` and reads the error object
(`apply.rs:890`): `ratelimited` keeps its `retry_after` and says how long, `session_expired`,
`invalid_auth`, `token_revoked` and `not_authed` move the client to the state where it can
ask for a sign-in again, and a failure with no error object at all still says something
rather than nothing. Tests: `a_refused_command_says_what_slack_said` and the
`session_expired` case beside it.

**Verdict:** done, tested, nothing to add.

## what this audit did not cover

- The sidecar's own failure paths (its retries, its socket backoff, its queue overflow).
  Those have Go tests: `TestQueueingNeverWaitsOnAStuckWriter`, `TestADroppedFrameLeavesAGap`,
  `TestHistorySecondCallIsServedFromCache`.
- A real flaky network. Nothing here has been run against one; that is what his first live
  session is for, and `docs/live-session-handover.md` is where those checks live.
