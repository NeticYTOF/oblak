# events

The sidecar speaks in events, the TUI draws from them, and nothing has ever checked that the two lists match. This page says how to read the check and what it currently finds.

## the check

`sidecar/uievents_test.go`, three questions:

- every event name a **live** emitter can produce - `main.go`, `client.go`, `live.go`, `ipc.go`, `commands.go`, which is the binary - is either handled in `apply.rs` or listed in the test's `unhandled` map with what the person loses.
- nothing on that list is handled any more (the list only shrinks) and nothing on it has stopped being emitted (the list holds no ghosts).
- every arm in `apply.rs` has an emitter somewhere in the sidecar, so an arm written against a name the fake invented fails here instead of looking like coverage.

`apply.rs:1448` is the only place a `Line::Event` is matched. The test finds the arms by their indentation, because a match inside an arm is also a string compared to a name, and reading one of those as an event is exactly how this check would pass on a name nobody handles.

## why "live" is the split

`runtime.go`, `sessions.go`, `notify.go` and `quiet.go` are the manager. `newManager` has no non-test caller, so events emitted only there reach the fake and the tests, never the person. A handler written against one of those names is the same fault as the manager command suite: it describes a layer the binary does not run.

## what it finds now

Four events the binary emits and the screen drops, each with its cost in the test:

- `read` - a read on another device never clears the unread mark here. Only our own `mark_all_read` moves it, through `read_state_changed`, so the screen and Slack disagree about what has been seen.
- `channel_gone` - a channel someone removes us from stays in the sidebar until the next full sidebar request, and a message sent into it fails with no explanation of why.
- `pinned` - a pin added or removed elsewhere does not change the pane.
- `snooze` - a dnd snooze set elsewhere does not move the clock on screen.

Four more were closed in the same night the check was written, because each needed only an arm: `login` (the card that asks for a sign-in now shows the sidecar's own lines instead of opening blank), `error` (a failure with no reply to carry it now says so on the status line), `reaction` and `presence` (both onto arms that already existed, with the live payload read as well as the manager's).

`stale` was the ninth and closed first: `apply.rs` marks the sidebar as wanted and says on the status line that the counts may be out of date. Re-asking for it is still owed and named in `docs/reconnect.md`.

## the rule

Adding an event to the sidecar without an arm in `apply.rs` fails the test. That is deliberate: the default arm in `apply.rs` is `_ => {}`, which is right for a payload we do not know yet and wrong as a way to ship a new event nobody draws.
