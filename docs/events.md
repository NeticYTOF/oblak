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

Nothing. All nine are closed, in the order they mattered:

- `stale` - the sidebar is marked as wanted and the status line says which surface may be out of date; the loop sends the request when the flag is up.
- `login` - the card that asks for a sign-in shows the sidecar's own lines instead of opening blank.
- `error` - a failure with no reply to carry it says so on the status line.
- `reaction`, `presence` - onto the arms that already existed, with the live payload read as well as the manager's. A reaction somebody else made no longer draws as mine.
- `read` - the row's own read marker and counts are corrected to what Slack sent.
- `channel_gone` - the row is dropped and every index that points into rows is renumbered with it, so the cursor cannot land on whichever row moved up into the gap.
- `pinned` - the open channel's pin list is marked unloaded.
- `snooze` - the status line says until when, or that it is off.

The check stays because the list is empty rather than gone: a new event emitted without an arm fails it, which is the only way the next nine do not happen.

## the rule

Adding an event to the sidecar without an arm in `apply.rs` fails the test. That is deliberate: the default arm in `apply.rs` is `_ => {}`, which is right for a payload we do not know yet and wrong as a way to ship a new event nobody draws.
