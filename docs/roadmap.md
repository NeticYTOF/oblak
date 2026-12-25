# Roadmap

Four tiers. Each one is usable when it is finished; none of them is a demo.

## Tier 0 - it runs and he can use it

- sidecar: session, `auth.test`, unread counts, channel list, history, websocket,
  `message` events
- store: channels, users, messages, window, drafts, `ui_state`
- UI: frame, rail, sidebar, message list, text composer, status line, reconnect
- login: browser window, workspace picker, DPAPI session record

**Done when**: he opens it on his laptop, reads three channels, sends a message,
watches a reply arrive live, and killing the sidecar does not lose his place.

## Tier 1 - it stops being a viewer

- threads, reactions, edits, deletes, message actions
- search, quick switcher, channel browser
- files: save, upload, image previews with the budget
- read state, unread divider, activity view

**Done when**: he can do a day's work in it without opening Slack.

## Tier 2 - the social surfaces

- person cards, profiles, DMs, group DMs
- presence, typing, notifications, do not disturb
- settings, diagnostics, help
- drafts including cloud drafts where available

**Done when**: nothing in the sidebar is a dead end.

## Tier 3 - the long tail

- pins, bookmarks, channel join/leave/create, user groups
- mrkdwn completeness, custom emoji, unfurls as text
- multi-workspace polish, per-workspace store partitioning, memory tuning

**Done when**: the numbers in docs/memory.md hold with three workspaces open.

## Where tier 0 stands

Written from the tree, not from memory (review-log 161).

- sidecar: session, `auth.test`, sidebar, history, websocket, message events, and the
  commands every screen needs. Green in Go tests, never run against a real workspace.
- store: `window` (bounded message window) and `ui_state` (the settings file) exist. The
  store does not hold channels, users or messages yet: the UI keeps them in `App`, so
  nothing survives a restart except settings. That is the gap between this tier and its
  done-when - "killing the sidecar does not lose his place" needs read cursors and the open
  channel on disk, and today they are memory.
- UI: frame, rail, sidebar, message list, composer, status line, thread pane, the overlays
  (keymap, settings, diagnostics, activity, drafts, browse, pins, bookmarks, person,
  reactions, workspace picker) and the keymap in 8.2 except `1..9`, `Ctrl+Tab` and the
  confirmations in 7.3.
- login: the sidecar answers `login`, and no workspace has been stored, so every screen has
  only ever drawn fixtures. This is the one thing that cannot be finished from here.

## Missing: there is no way to read older messages

`history` appears once in the client, in a comment in `boot.rs`. Nothing ever sends it, so the
list holds only the first page that `conversation_open` answered, and scrolling to the top
stops there. `docs/memory.md` says "only fetch history when you scroll to it", which is true
in the sense that nothing fetches it at all.

What it needs: a page request when the cursor reaches the first message (or the list is
shorter than the pane), keyed by the oldest ts held, appended *above* the current page without
moving the cursor off the message being read, and a stop when Slack answers `has_more: false`.
The window cap already exists (`store::window`, `test_window_cap`), so what is missing is the
trigger and the prepend, not the bound.

## Broken now: every failed reply is dropped

`apply.rs` matches `Line::Reply(Reply { id, ok: true, data: Some(data), .. })` and has no
branch for `ok: false` - the wire's `Reply` carries `error: Option<WireError>` with a code and
a message, and nothing in the client ever reads it. So a rate limit, a dead session, a
refused command, `use_cli`, a workspace that is not connected: all of it is silence, and the
key that caused it looks like it did nothing.

This is above `mark_read` in the queue, because a silent failure hides every other problem -
including the ones the next few items fix. What it needs: a branch for `ok: false` that puts
the error's message in the status line (and for `session_expired`, sets the state so the
person is asked to sign in rather than being left guessing), plus tests for both. The wire
error is `{code, message}`; the sidecar already maps Slack's own codes through
(`errorCode` in `ipc.go`), so the message is Slack's words, which is what a person should see.

The same lens on the other half: 39 of the 42 `send` calls in `main.rs` discard their result
with `let _ =`. A write that fails because the pipe is closed is invisible - the `Dead` state
catches the common case (the reader channel closes too), but not a send that fails while the
channel is still open. When the failure branch goes in, the sends should report through it.

## A guard worth having: citations that resolve

Every document in here cites the review log by number, and a citation to an entry that does
not exist - or to the wrong one - is the same class of drift as a claim about a test. Checked
by hand once (review-log 169): all eight citations resolve and each points at the entry that
says what the sentence claims. That should be a test, not a habit: read the docs, read the
log's numbered entries, assert every `review-log N` points at an `N.` that exists. It is
twenty lines and it would have caught the two citations I wrote before writing their entries.

## Waiting on a person, not on code

- **The first real run.** `oblak-sidecar.exe login`, then `status`, then start the client.
  Nothing in the tree has ever seen real Slack: every screen has drawn fixtures. This is the
  one thing that cannot be done from here and it unblocks everything else.
- **The notification group in settings** needs the shape of a real `prefs` reply before its
  rows can be drawn honestly. `prefs` answers `{prefs: {...}}`; which keys Slack sends, and
  with what types, is not documented anywhere we can trust.
- **The rail.** The spec wants one column per workspace; today it draws one letter for the
  workspace on screen and the picker is how you switch. Which is better for three
  workspaces is a taste question, not a technical one.
- **Message persistence.** The store keeps settings (`ui_state`) and a message window in
  memory. Keeping messages across a restart is what turns "does not lose his place" from a
  sentence about the sidecar into a sentence about the app.

## Broken now: `m` marks read on screen and never tells Slack

Found by diffing the commands the sidecar answers against the ones the client sends
(review-log 168). `keymap.rs` returns `Action::MarkRead(channel_id)` and `main.rs` answers
`Action::MarkRead(_) | Action::None => {}` - so the badge clears locally, Slack is never
told, and the next sidebar refresh brings the unread count back. A key that looks like it
worked and did not is worse than a key that is missing.

Fix: send `mark_read{channel_id, ts}` with the newest ts on screen, and add the test that
the key produces the action *and* that the loop sends it. The same diff found four more
surfaces the sidecar answers and the client never asks for: `leave` (no way to leave a
channel), `pin` / `unpin` (pins list, no way to pin), `follow_thread`, `open_dm` (person
card, no "message this person").

## Queue right now, top first: verify the five uncompiled commits (173's opener and name
handling, 172's failure branch, 162's dead-sidecar drain, the first-run screen, and 161's key
audit fixes), then `mark_read` (168), then history paging (171), then the spawn machinery
below.

Next item: the sidecar can die and the UI does not notice

`drain` in `crates/oblak/src/main.rs` is `rx.try_recv().ok()`, which cannot tell "nothing
right now" from "the channel is closed". When the sidecar exits, the loop goes quiet: no
`disconnected` state, no respawn, no message. Tier 0's done-when - "killing the sidecar does
not lose his place" - is about exactly this.

What it needs, in order:

1. ~~a drain that reports closed~~ and a `Dead` state with a status line that says so (done,
   review-log 162, waiting on a compile).
2. a `sidecar` module in `crates/oblak` that owns the process: spawn, respawn with backoff
   (1s, 2s, 4s ... capped at 30s, the same numbers the sidecar uses for the socket), and the
   boot commands re-sent after a spawn. `run()` takes the module, not an `Option<&mut Ipc>`.
3. after a respawn: `connect`, `sidebar`, and `conversation_open` for the channel that was
   open, so the person is where they were. The messages never left memory, so this is one
   request and no scroll.
4. the same module spawns `oblak-sidecar.exe login` for the login screen (see 10.1), because
   spawning and watching a sidecar process is one piece of machinery, not two.

Tests: the backoff as a plain function (a table of attempt to delay), a closed channel
reported as closed rather than empty (written), and a respawn that re-sends the boot
commands in order against a fake process.

## Not on the roadmap

Huddles, calls, Slack AI, workflows, app modals, admin screens. See ui-spec 3.2.
