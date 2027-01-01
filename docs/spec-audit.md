# the ui spec against the code

2 jan, before the window. `docs/ui-spec.md` is the first deliverable of this build: Opus writes the
interface from it without reading the tree. A spec that states something the code does not do costs a
day in the wrong direction, which is the comment fault one level up.

This pass checks the claims that reading can settle: command names, the fields a command carries, what
the sidecar answers, and whether the surface the spec describes exists. It does **not** check the
visual and numeric claims (sections 4, 5, 7, 9 and the frame sketches in 10) - those need a frame, and
none has been drawn since the merge.

## the ten, in the order they would cost a builder

1. **10.1's workspace picker has no handler on the live side** (seventh). `connect_all` is manager-only,
   and the login events the picker needs do not exist. A whole first-run screen with no middle.
2. **10.12 offers delete on somebody else's message** (sixth). The card draws it; the spec forbids it;
   the sidecar refuses it. The one fault here that a person can press.
3. **Five data lines name manager-only or nonexistent things** (eighth, ninth, tenth): `channels_page`,
   `conversation_open`, `SendResult`, `upload_begin`/`upload_finish`, `prefs_get`/`prefs_set`,
   `notify_settings_get`/`notify_settings_set`, `unsnooze`, `FileShared`. Every one is now corrected in
   place with the correction marked.
4. **`downloading (42%)` cannot be drawn** (ninth). No progress event exists on the live side; it is the
   `save_progress`/`upload_progress` gap seen from the screen.
5. **Diagnostics is promised and the key does nothing** (second). The arm is empty by design until the
   sidecar's answer grows or the pane shrinks.
6. **`mark_all_read` is promised in 10.11 and unasked everywhere** (first). One sentence, one control.
7. **Presence is never fetched** (third). The socket pushes it; nothing asks.
8. **Typing in a thread shows in the channel** (fifth). `thread_ts` is sent and dropped.
9. **The events are named in two vocabularies** (tenth). PascalCase in the spec, snake_case on the wire,
   no table between them.
10. **12.3 called built things out of scope** (fourth). Fixed; listed because it was the one a reader
    would have believed without checking.

## where the spec promises something nothing implements

**1. `mark_all_read` exists in 10.11 and nowhere else.** Line 925: "A `Mark all read` action exists
behind a confirm." Nothing in the client sends `mark_all_read` - no `c.send`, no `app.outbox` ask - and
the spec's own appendix row (line 1234) says it is waiting on a screen. The same document says both
things. The sidecar has the command (`commands.go:56`, `markAllRead`); what is missing is the control.

**2. Diagnostics is promised as a screen and the key does nothing.** 10.16 promises sidecar version,
protocol version, session state, socket state, the last 20 errors, RSS of both processes, queue depth,
image cache bytes, row counts, copyable with `y`. `Ctrl+Shift+D` does return `Action::Diagnostics`
(`keymap.rs:264`), and `main.rs`'s arm for it is empty except for a comment saying why: the workspace's
`diagnostics` answers a thinner shape than the pane draws, so wiring it now would be a pane that looks
broken (`main.rs:1219-1227`). The spec should say the screen is waiting, the way the appendix does for
five commands, or the pane should be drawn to the answer the sidecar actually gives.

**3. Presence is never fetched.** 10.13: "Presence is fetched only for DMs in the visible sidebar
range, never for the whole workspace." No code sends `presence` - not from the loop, not from the
outbox. The client learns presence only from the websocket's `presence_change` and writes it with
`set_presence`. The command exists in the sidecar (`commands.go:60`) and the spec's command table lists
`presence` as asked by `app.rs, apply.rs, ui.rs`, which are matches on the *event* name rather than a
send. So a DM row shows a dot when Slack happens to push one and nothing when it does not.

**4. "Out of scope for v1" names things that are built.** 12.3 lists scheduled messages and reminders
as out of scope. The client asks `schedule`, `scheduled`, `remind`, `reminders`, `unschedule` and
`finish_reminder` (`cards.rs`, `complete.rs`), the sidecar answers all six, and the appendix gives each
a row. Either the appendix is right and 12.3 is stale, or the surfaces should not be there.

## where the spec is silent about what the code does

- **The outbox.** Nothing in the spec says that a card's ask is sent verbatim and unchecked. That is
  the mechanism behind both payload faults found tonight (`save_file`'s missing `to_path`, `open_dm`'s
  dropped `say`), and a builder reading the spec would not know the rule it has to follow: a payload
  must be complete at the moment it is pushed.
- **`team_id`.** No handler in the workspace runtime reads it, and almost no ask sends it. The spec's
  12.1 table says where fields come from but never says which of them the sidecar ignores.
- **The five commands with no surface** are listed in the appendix and not in the screens. A builder
  reading 10.11 will build the `Mark all read` control the appendix says does not exist yet.

## checked and correct

The appendix command table's 83 rows agree with the sidecar's `commands` map, and the five it calls
unasked (`draft`, `login_cancel`, `mark_all_read`, `mark_thread`, `statuses`) really are unasked by
either path. 12.1's sources for messages, reactions, pins, bookmarks, read cursor, search and files all
match the handlers that fill them.

## what this pass did not settle

- Nothing now: the typing question was settled after the rest of this page, and it is a fifth fault.

**5. Typing says start and never says stop, and a thread's typing is not a thread's.** 10.13 describes
`typing{start}` on the first keystroke after a second, `typing{stop}` after four seconds idle or on
send, and "typing in a thread shows only in that thread pane". What the code does: the loop sends
`typing {team_id, channel_id, start: true, thread_ts}` (`main.rs:825-830`), the `args` struct has no
`Start` field so `start` is dropped on decode, and `workspace.typing` (`commands.go:958-959`) sends one
frame, `{"type": "user_typing", "channel": in.ChannelID}`, with no thread and no stop. The manager's
version had the flag (`runtime.go:1715`); the workspace's lost it in the port.

The missing stop is probably harmless, because Slack expires typing on its own, and `uievents_test.go:161`
already records that nothing emits `typing_stop`. The dropped `thread_ts` is not: typing in a thread
shows in the channel, which is the one place 10.13 says it must not. Two lines in the handler - carry
`in.ThreadTS` into the frame - and the spec sentence becomes true.
- Every visual and numeric claim. Section 9's budgets, section 5's regions and the three frame
  sketches need a drawn frame, and the last one predates the merge.

## the sixth fault, found after the spec was fixed

**10.12 promises no delete row on somebody else's message, and the card draws one.** The section says
"a message from another user has no edit or delete row", and the message card
(`cards.rs:1146-1149`) pushes `Edit it` only when the message is ours - and then pushes `Delete it`
unconditionally, outside that branch. So a destructive action is offered on a message the session
cannot delete, which is worse than a missing row: pressing it sends a `delete` the sidecar will refuse,
and the person is told Slack said no about a message that was never theirs.

That is a UI change, so it is written here and not made: the `Delete it` push belongs inside the same
`if ours` as `Edit it`, or beside it with its own condition if a channel manager is meant to be able to
delete others' messages (the sidecar's `remove` would refuse that today).

The same card is also narrower than 10.12's sketch in three places - no `pin`, no `copy text`, no
`reply in thread` row - and wider in four the sketch does not name: who reacted, links and files,
follow the thread, about the person. That is not a fault either way; it is the card and the sketch
having drifted, and it is worth one pass to decide which is right before a frame is drawn from the
sketch.

