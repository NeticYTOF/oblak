# What this sidecar does today

Branch `backend/sessions`, cut from `main` at 0e29468. Every row below is
implemented against Slack's web-session endpoints and covered by a test that runs
against a local fake Slack server, not a real account.

## Commands

| Command | Does | Slack endpoints | Events emitted |
|---|---|---|---|
| `hello` | protocol + sidecar version | - | `hello` |
| `workspaces` | stored sessions and their state, no network | - | - |
| `session` | stored session records | - | - |
| `connect` | validate a stored session, open the socket, prime counts | `auth.test`, `client.counts` | `session` |
| `sidebar` | sections, channels, badges, DM names | `client.userBoot`, `client.counts`, `users.channelSections.list` (fallback when unavailable), `users.list` | - |
| `history` | one page of a channel, oldest first, clamped 50/200 | `conversations.history` | - |
| `thread` | one thread page, root first | `conversations.replies` | - |
| `send` | post a message, idempotent by `client_msg_id` | `chat.postMessage` | `send_result` |
| `edit` | edit one of your messages | `chat.update` | `message_changed` |
| `delete` | delete one of your messages | `chat.delete` | `message_deleted` |
| `react` / `unreact` | add or remove a reaction; `already_reacted` is not an error and emits nothing | `reactions.add`, `reactions.remove` | `reactions_changed` |
| `mark_read` | move the read cursor | `conversations.mark` | `read_state_changed` |
| `person` | profile card fields | `users.info` | - |
| `search` | server-side message search, paged | `search.messages` | - |
| `typing` | send the web client's typing frame over the socket; best effort | socket | - |
| `upload` | ticket, bytes, complete, one message | `files.getUploadURLExternal`, `POST upload_url`, `files.completeUploadExternal` | `send_result` |
| `save_file` | download one file to a path you name | `files.info` | - |
| `pins` | pinned messages in a channel | `pins.list` | - |
| `pin` / `unpin` | pin or unpin one message | `pins.add`, `pins.remove` | - |
| `bookmarks` | channel bookmarks | `bookmarks.list` | - |
| `follow_thread` | follow or unfollow a thread | `subscriptions.thread.add` / `.remove` | `thread_upsert` |
| `disconnect` | close every socket and drop the live sessions | - | - |

Socket frames mapped to UI events: `message` (with `message_changed` and
`message_deleted` subtypes), `reaction_added`/`reaction_removed`,
`presence_change`, `user_typing`. Unknown frame types are dropped.

## Behaviour that is not a command

- **Session expiry.** A socket that dies triggers `auth.test` before any retry.
  `invalid_auth` or `token_revoked` puts the workspace in `expired` and stops
  retrying, so the UI can ask for a sign-in instead of a client that quietly
  hammers Slack.
- **Reconnect.** Backoff 1s, 2s, 4s ... capped at 30s, and every reconnect
  re-primes counts, because the socket does not replay what was missed.
- **Rate limits.** `429` carries `Retry-After` through to the UI as
  `ratelimited` with the wait, rather than a generic failure.
- **Dead sessions served as HTML.** Slack answering a login page instead of JSON
  is treated as an expired session, not a parse bug.
- **Bounded memory.** Four channels of 200 messages, 2000 users, all counts, one
  session per workspace. Uploads are capped at 40 MiB in memory.

## Not implemented here

- Paging the people directory beyond the first 200 (`users.list` cursor).
- `conversations.members`, channel join/leave/create, user groups.
- Cloud drafts (`drafts.list` / `drafts.create`).
- Presence setting, status setting, do-not-disturb.
- Scheduled messages, reminders, canvases, lists, Slack AI, huddles.
- Multi-workspace socket fan-out (the manager holds one socket per workspace,
  but nothing drives several at once yet).
