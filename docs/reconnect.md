# what survives a reconnect

The socket loop is `live.go`'s `keep`. It dials, runs the socket, and when the socket ends it clears `w.sock` and `w.live`, records the close code, and dials again after a backoff of `min(attempt, 5)` seconds plus up to half a second of jitter. A connection that lasted more than a minute resets the attempt counter, so a flapping link does not climb to a five-second wait and stay there.

## what survives, and why

- **The presence watch.** `w.watched` holds the people whose presence this session asked for. It is memory, not socket state, so it survives by construction - and the `hello` handler re-sends it as a `presence_sub` frame after every connection, not only the first. Without that the people on screen would go quietly stale, which is the failure mode a reconnect is most likely to hide.
- **Who is around.** Presence changes are written onto the person record as they arrive (`setPresence`), so a directory read after a reconnect answers with what the socket already said instead of nothing until each person is asked for one at a time. A person not met yet is deliberately not created from a presence event: that would be a name nobody has.
- **The session, the team, the token.** Obviously, but worth saying: a reconnect does not touch the session record or the api client.
- **Thread subscriptions.** `subscribe_thread` is Slack's own state, keyed to the account rather than to a socket, so it survives a reconnect without anything here doing a thing.

## what does not survive, and what is said about it

- **The socket itself.** `w.sock` is nil and `w.live` is false while the link is down. A command that needs the socket answers `offline` rather than hanging, and the UI is told `session` with state `reconnecting` on the way down and `live` when it is back.
- **The counts on screen.** Whatever was marked read while the socket was down was missed, so the badges are stale. On the *second and later* hello - `w.hellos > 1` - the sidecar emits `stale` with `what: "sidebar"`. That is the signal the design is built on: the gap is not pretended away, and the UI asks again for what it has on screen.
- **Nothing else is re-fetched by the sidecar.** The open channel, the thread pane and the activity list are all the UI's to re-ask for. The sidecar's job is to say the link came back and that the screen's numbers are old.

## the gap this reading found

The signal is emitted and **nothing in the TUI acts on it.** `apply.rs` handles `session` with `reconnecting` and `live`, and reads a `stale` *field* inside an activity answer, but there is no handler for a `stale` **event**. So on this tree the contract in the comment - "the UI asks again for what it has on screen" - is honoured by one side only: the sidecar says the numbers are old, and the client draws them anyway.

It is closed. `apply.rs` has a `stale` arm that sets `sidebar_wanted` and says on the status line which surface may be out of date, and the loop **already** sends `sidebar` when that flag is up (`main.rs:477`) - so the re-ask that this page said was owed was in the loop all along. The flag had no writer, not no reader; the arm is the writer.

What is still owed is the re-ask: the request cycle in `main.rs` has to send `sidebar` again when `sidebar_wanted` is up, the same request it already makes at boot. It stays undone tonight because the request cycle is the one place in the TUI where a wrong change is a loop, and that is a change to make with the compiler awake.

## the other edge

Two refused handshakes in a row - `refused(err)` twice - end the loop and emit `session` with state `expired`, because no number of retries fixes a dead session and only a new sign-in does. A websocket error that is not a refusal keeps retrying: a flapping link is not something the person sending a message can do anything about.