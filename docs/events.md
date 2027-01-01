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

Eight events the binary emits and the screen drops, each with its cost in the test. The worst two:

- `reaction` - the drawing code exists at `apply.rs:1931` and is keyed to `reactions_changed`, which only the manager emits. So reactions are handled on a path the binary never takes.
- `login` - `client.go` emits the line to show while signing in, and nothing reads it. The sign-in card opens blank, which is the one flow nobody can work around.

The reverse direction finds one: `typing_stop` is handled at `apply.rs:1895` and nothing in the sidecar ever emits it. `live.go` sends `typing_start` and there is no stop to match. It goes unnoticed because the hint does not need one - `app.rs` keeps `typing_at` and the loop drops the notice after silence - so the arm is unused rather than wrong. It is listed, not deleted: taking away a screen's only clear is a UI decision, and the test now fails if a new arm arrives with no emitter.

`stale` was the ninth and is closed: `apply.rs` marks the sidebar as wanted and says on the status line that the counts may be out of date. Re-asking for it is still owed and named in `docs/reconnect.md`.

## the rule

Adding an event to the sidecar without an arm in `apply.rs` fails the test. That is deliberate: the default arm in `apply.rs` is `_ => {}`, which is right for a payload we do not know yet and wrong as a way to ship a new event nobody draws.
