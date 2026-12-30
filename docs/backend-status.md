# Backend status, 24 dec 2026

One page. What is proven, what is written but unproven, what is deliberately
missing, and what nobody knows yet. Branch `backend/sessions`.

The rule this page exists to keep: **nothing here is called working because it
builds.** "Tested" means a Go test drove it against a local fake Slack server.
"Unproven" means the code is written and compiles but has never spoken to a real
workspace, because the sign-in is his to run.

## Proven, by tests

282 test functions, `go test ./...` green with Go 1.27.1 on Windows, also
green from a fresh clone of the branch with nothing but the repo on disk. The
count is a moving number and it is written down here only because the page said
100 for a day after it stopped being true.

The race detector is **not** available on this machine: `go test -race` needs
cgo and there is no C toolchain here, so it fails before running a test. This
page used to claim a clean race run on Windows, which cannot have happened here.
What is claimed now: the suite has been run under `-race` in the Linux sandbox,
and every change since then is proved by plain `go test ./...` on his laptop.
Anyone about to trust a concurrency change should know that gap is real. The fake covers every
endpoint the sidecar calls, so these are behaviour tests, not mocks of our own
functions:

- **Session.** Store, load, per-workspace records, DPAPI round-trip on Windows,
  `status`/`logout` through the CLI. A dead session is detected before any retry
  and stops retrying, so a revoked cookie does not become a request loop.
- **Reads.** Sidebar (sections, channels, DM names, badges), history (sorting,
  cursor, ts bounds, the 45s page cache), thread pages, search, file search,
  channel and people directories, members, pins, bookmarks, files, reactions,
  usergroups, channel info, prefs, own profile, permalink, drafts, emoji, dnd.
- **Writes.** Send (idempotent by `client_msg_id`), edit, delete, react/unreact,
  mark read, mark all read, pin/unpin, follow thread, join/leave, create/rename
  channel, set topic, archive, invite (bounded), kick, open DM and group DM,
  upload, save file, save draft, presence, status, snooze/unsnooze, set pref.
- **Events.** Socket frames become events: `message_new`, `message_changed`,
  `message_deleted`, `reactions_changed`, `presence_changed`, `typing_start`,
  `notify`. Unknown frames are dropped. `reactions_settled` is not a frame: it is
  Slack's answer about one message, asked for after our own reaction on a cut list.
- **Notifications.** Reasons (mention, dm, thread_reply), own messages ignored,
  one notification per message, dedupe across re-delivered frames, hints reset
  by the sidebar and by mark read, bounded dedupe set.
- **Slack's own error shapes.** A fake that answers like a real workspace on a
  bad day: 429 with `Retry-After` on a read (waits once, then data) and on a write
  (no retry, because a retried write posts twice), `invalid_auth` arriving
  mid-session (one `session` event, `session_expired` after), `channel_not_found`
  and `not_in_channel` (that channel's problem only), and a socket closed with a
  close code (reconnects, does not expire).
- **Failure behaviour.** 429 with `Retry-After` surfaces as `ratelimited`, reads
  wait one out and retry, writes never retry. Reconnect backs off 1s to 30s and
  re-primes counts. A login page instead of JSON is treated as an expired
  session, not a parse bug.
- **Uploads report progress.** `upload_begin` takes the ticket, `upload_commit`
  streams the bytes and emits `upload_progress` per whole percent, and the
  one-call `upload` still works because it is now a wrapper over the two.
- **Cards, not blocks.** Link previews and bot cards arrive as `cards` with title,
  link, text, service and image, capped at four; Slack blocks are dropped.
- **A message row says what it is.** `deleted` (a tombstone, its text withheld),
  `is_system` (a join or a topic change, not something a person typed), `pinned`
  (from the message's own `pinned_to`) and `permalink` (built from the workspace
  domain, so no request per row) are on every row.
- **Fresh clone.** A clone of `backend/sessions` into an empty folder builds and
  passes the whole suite, so the branch carries everything it needs.
- **The line protocol.** One end-to-end test drives the real loop with real JSON
  lines through the real router into the fake Slack, and asserts the replies and
  the events. That is the test that catches a wiring mistake between the UI's
  commands and Slack.

## Bounds, and the tests that hold them

The pitch is that oblak stays small. `bounds_test.go` builds a workspace that is
big on purpose (500 channels, a 1,000 message page, 50 members, a 50 reply
thread) and asserts the bounds rather than describing them:

| bound | asserted |
|---|---|
| sidebar is two requests, and never walks history | 500 channels in, 0 history requests, 1 counts request |
| a page is clamped to 200 whatever Slack sends | a 1,000 message response keeps 200 |
| the page cache does not grow with use | 20 channels opened, cache holds at most 4 |
| learned channel kinds do not grow with use | 550 channels in, at most 500 held |
| a row costs a handful of allocations, not a copy per field | `toWireMessage` under 4 allocations per row, `testing.AllocsPerRun` |
| a long thread comes back whole and in order | 50 replies, sorted |
| heap stays near the caps | 20 channels loaded, heap after two GCs grew under 16 MiB |

Two real bugs came out of writing them, both fixed rather than the test loosened:

- a history response that ignores `limit` was held whole. Slack honours it; a
  proxy, a retry or a wrong endpoint does not. The page is now trimmed to the
  bound before anything else sees it.
- a sidebar drawn before `connect` showed no badges at all, because counts are
  normally primed by connect. It now fetches them when the cache is empty: one
  request instead of a screen that looks broken.

What is not measured here: per-frame UI cost and idle RSS, because those belong
to the Rust side and its own fixtures. What a Go test can honestly measure is
allocation counts and heap after GC, and that is what these assert.

- **A hard reconnect cycle leaks nothing.** Five reconnects with close codes, a
  mid-session expiry, ten page loads and a disconnect, then the goroutine count
  has to come back to where it started, and nothing may dial again after the
  disconnect. This test found three real problems, all fixed: starting a socket
  on a workspace that already had one left the old reconnect loop running;
  `time.Sleep` in the backoff ignored cancellation, so a disconnected workspace
  kept a goroutine alive for up to 30 seconds; and the two test-mutable socket
  globals were read by a live reconnect goroutine, which `-race` caught.

## Written, compiles, unproven

These have never run against a real workspace. They are the first things to try
once he signs in, in this order:

1. `oblak-sidecar.exe login`, then `status`, then the IPC `hello` + `connect`.
2. `sidebar` on a workspace with many channels: sections come from
   `users.channelSections.list`, with a local fallback if Slack refuses.
3. The socket: send a message from another client and watch `message_new`, then
   kill the network and watch the backoff.
4. `upload` on a real file, and `save_file` back down.
5. `search` with an `xoxc` token. If it 403s on his plan, the UI shows "search
   isn't available on this workspace" and points at the channel browser.
6. `drafts`: a workspace without cloud drafts answers `available:false` and the
   UI keeps its own.

## Deliberately not implemented

- Scheduled messages, reminders, canvases, lists, Slack AI, huddles, calls, app
  modals and buttons, admin and compliance, Slack Connect invitations, mobile
  push. Service-bound or outside a terminal.
- Muting a channel. Slack stores mutes somewhere the web client does not expose
  as a documented endpoint, and guessing at `users.prefs.set` fields is how a
  preference gets silently rewritten. The sidebar shows `muted` from
  `client.counts`; changing it is the one notification control the UI cannot
  offer yet.
- Reading a channel's messages across a workspace-wide "all unreads" list in one
  request: `mark_all_read` walks channels one at a time and is capped at 25 for
  exactly that reason.
- Permalinks built locally. Search results carry Slack's; everything else asks
  `chat.getPermalink`.

## Open questions, with what is known now

1. **Does `drafts.list` exist on his workspace?** Unknown until sign-in. Fallback
   is in place: `available:false`, local drafts labelled "on this device".
2. **`start_args` for typing and presence.** We send the full set from
   backend.md. Typing is best effort and never retried; if it stops working it is
   one frame to fix, not a redesign.
3. **Does `search.messages` work with `xoxc`?** Unknown. The command returns the
   Slack error code unchanged, so the UI can show it rather than pretend.
4. **Enterprise Grid.** `auth.test` gives the base URL; `gateway_server` falls
   back to `-1`. Untested: there is no Grid workspace to test against.
5. **`message_changed` for other people's edits.** The sidecar maps the frame if
   Slack sends it, and also maps the standalone `message_changed`/`message_deleted`
   types. If a workspace only sends the parent `message` with a subtype, the UI
   refetches the page on an unknown subtype, which is the fallback in the spec.

## Where the boundaries are

- One `api` type owns every Slack endpoint. A break in Slack's private API is a
  change to one file, not a hunt.
- One `manager` owns session state, caches and event emission. The UI never sees
  a Slack payload; it sees the shapes in docs/protocol.md.
- Every cap is a constant in one place: 4 cached channels, 200 messages each,
  2000 users, 500 channel ids, 200 names asked for once per session, 40 MiB
  uploads, 1 GiB saved files, 16 MiB thumbnails, 512 dedupe keys, 1024 queued socket
  frames, 25 channels per mark-all-read, 45s page cache.
- Nothing walks history at start-up. A channel costs one request when it is
  opened and nothing when it is not.

## Running it

```
cd sidecar
go build -o oblak-sidecar.exe .
go test ./...
.\oblak-sidecar.exe selftest     # DPAPI round-trip on this machine
.\oblak-sidecar.exe login        # the sign-in, his to run
.\oblak-sidecar.exe status
```

The sidecar is spawned by the UI with no arguments and speaks NDJSON on stdin and
stdout. docs/sidecar-coverage.md has the command table and the shape of every reply.
docs/backend-gaps.md walks every screen in the spec against what answers it, and
names the four things nothing answers with the reason.
