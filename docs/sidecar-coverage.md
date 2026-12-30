
# What this sidecar does today

Branch `backend/sessions`, cut from `main` at 0e29468. Every row below is
implemented against Slack's web-session endpoints and covered by a test that runs
against a local fake Slack server, not a real account.

## Driving this from a UI

The sidecar is a process the UI owns, not a service it polls. One line in, one
line out, newline-delimited JSON on stdin/stdout.

- Spawn `oblak-sidecar.exe` with stdin and stdout piped, nothing else. It
  answers `hello` with the protocol version; refuse to talk to a different one.
- Send `{"kind":"command","id":N,"cmd":"history","args":{...}}`. Every command
  comes back as `{"kind":"reply","id":N,"ok":true,"data":...}` or
  `{"ok":false,"error":{"code":...,"message":...}}`, in any order, so match on
  `id`, never on arrival order. `id` is yours to allocate and only has to be
  unique within the process.
- Events arrive unsolicited as `{"kind":"event","seq":N,"event":"message",...}`.
  `seq` is monotonic per process: if a gap appears, the UI reloads the channel
  it is showing instead of guessing what it missed. Events never carry a reply
  `id`.
- Nothing is cached on the UI side that the sidecar already holds: `sidebar`
  gives the sections and badges, `history` gives one page of a channel. Ask for
  a page when it scrolls into view; do not walk history at start-up.
- Reads may take up to 30s while a rate limit is waited out. Show a slow state
  rather than a failure, and never retry a write on your own: a write that
  comes back `ratelimited` was not sent, a write that times out may have been.
- `error.code` is one of five sidecar codes: `no_such_workspace` (ask which
  workspace), `session_expired` (show sign-in and stop calling),
  `ratelimited` (carries `retry_after`), `unknown_upload` (that upload id is not
  pending, begin it again), `failed` (everything else). Anything
  else is Slack's own code passed through unchanged, e.g. `not_in_channel`,
  `channel_not_found`, `missing_scope`, `already_reacted`, `invalid_arguments`;
  show the code, not a guessed sentence.

## Commands

| Command | Does | Slack endpoints | Events emitted |
|---|---|---|---|
| `hello` | protocol + sidecar version | - | `hello` |
| `workspaces` | stored sessions and their state, no network | - | - |
| `session` | stored session records | - | - |
| `connect` | validate a stored session, open the socket, prime counts | `auth.test`, `client.counts` | `session` |
| `sidebar` | sections, channels, badges, DM names, and `presence` on DM and group DM rows for up to 50 people (DMs first), 5 at a time within 5s; a group is `active` when anyone else in it is; rows past the cap, failed lookups, groups Slack sent no members for and channels say `unknown`; `me` is who you are signed in as (`user_id`, `user_name`, `team_id`, `team_name`) from the session record, with `presence` only if this session already holds an answer under a minute old, else `unknown`, never a request of its own | `client.userBoot`, `client.counts`, `users.channelSections.list` (fallback when unavailable), `users.list`, `users.getPresence` per person | - |
| `history` | one page of a channel, oldest first, clamped 50/200; `oldest`/`latest` take Slack ts bounds so the UI can load only what is after a read cursor | `conversations.history` | - |
| `thread` | one thread page, root first; `participants` is up to 50 distinct ids: the senders on this page in the order they spoke (root author included, a bot id for an app message with no user), then anyone else in the root's `reply_users`. Slack may list only some repliers there, so it is not a full count | `conversations.replies` | - |
| `send` | post a message, idempotent by `client_msg_id`; `thread_ts` replies, `broadcast:true` also posts it to the channel, `files[]` goes down the upload path | `chat.postMessage` | `send_result` |
| `edit` | edit one of your messages | `chat.update` | `message_changed` |
| `delete` | delete one of your messages | `chat.delete` | `message_deleted` |
| `react` / `unreact` | add or remove a reaction; `already_reacted` is not an error and emits nothing | `reactions.add`, `reactions.remove` | `reactions_changed` |
| `mark_read` | move the read cursor | `conversations.mark` | `read_state_changed` |
| `person` | profile card fields, always asked fresh; the answer replaces what `people` has cached | `users.info` | - |
| `people` | `person` fields for up to 50 `user_ids` at once, as `people[]` in the order asked, duplicates dropped; whoever this session has already resolved costs no request and is not refreshed until a `person` call or a new session; ids Slack does not know are absent; more than 50 is `bad_args`; any other failure fails the whole reply and keeps what was resolved, so asking again only fetches the rest | `users.info` per person not cached, 5 at a time | - |
| `search` | server-side message search, paged with `count` and `page`; `sort` is `score` (default) or `timestamp`, anything else is sent as `score`; each result has `thread_ts`, the root of the thread it replies to, empty for a top-level message | `search.messages` | - |
| `typing` | send the web client's typing frame over the socket; best effort | socket | - |
| `upload_begin` | take the upload ticket and stop: returns `upload_id`, `name`, `bytes`, and moves no bytes. up to four tickets are held, oldest dropped, 30 min expiry | `files.getUploadURLExternal` | - |
| `upload_commit` / `upload_finish` | stream the bytes for one ticket, emitting `upload_progress` per whole percent, then complete and post; a ticket is single use | `POST upload_url`, `files.completeUploadExternal` | `upload_progress`, `upload_failed`, `send_result` |
| `upload_cancel` | drop the pending ticket for `upload_id` and free its slot, answers `accepted`; an id that is not pending (never begun, committed, already cancelled) answers `unknown_upload`. a transfer that is already moving bytes is stopped by cancelling the context behind its byte POST (`runtime.go:2012`), so a cancel stops a big file going out rather than only dropping a ticket, and no request goes to Slack because a ticket that is never completed posts nothing (review-log 377) | - | - |
| `upload` | ticket, bytes, complete, one message | `files.getUploadURLExternal`, `POST upload_url`, `files.completeUploadExternal` | `send_result` |
| `save_thumb` | fetch a file's thumbnail (480/360/160, whichever exists) to a path, because the urls in a message need the session cookie the UI does not have; a file with no thumbnail answers `available:false` | `files.info`, thumbnail url | - |
| `conversation_open` | header plus first page plus cursor in one reply, for the channel-open path; the header is best effort and `channel_error` says why if it failed; `channel` carries the same `pins` / `bookmarks` counts as `channel_info` | `conversations.info`, `pins.list`, `bookmarks.list`, `conversations.history` | - |
| `save_file` | download one file to a path you name | `files.info` | `save_progress` per whole percent, counted from the length the file host sends, and nothing at all when it sends none (review-log 378) |
| `pins` | pinned messages in a channel | `pins.list` | - |
| `pin` / `unpin` | pin or unpin one message | `pins.add`, `pins.remove` | - |
| `bookmarks` | channel bookmarks | `bookmarks.list` | - |
| `follow_thread` / `subscribe_thread` | follow or unfollow a thread; the two names are the same command | `subscriptions.thread.add` / `.remove` | `thread_upsert` |
| `channels` | channel directory, paged | `conversations.list` | - |
| `directory` | people directory, paged, filtered locally | `users.list` | - |
| `members` | channel members, paged | `conversations.members` | - |
| `join` / `leave` | join or leave a channel | `conversations.join`, `conversations.leave` | `channel_upsert` |
| `create_channel` | create a public or private channel | `conversations.create` | `channel_upsert` |
| `rename_channel` / `set_topic` | rename, set topic | `conversations.rename`, `conversations.setTopic` | `channel_upsert` |
| `drafts` | Slack cloud drafts, `available:false` when the workspace has none or the request was refused; `error` carries Slack's code in the second case, so an empty list and a wrong request shape are not the same answer | `drafts.list` | - |
| `channels_page` | page the workspace's channels, for a picker that is not the sidebar | `conversations.list` | - |
| `prefs_get` | read the workspace's stored preferences, as Slack keeps them | `users.prefs.get` | - |
| `prefs_set` | write one preference back, untyped, because a guessed type corrupts the account | `users.prefs.set` | - |
| `notify_settings_get` | read the notification settings out of the same preferences | `users.prefs.get` | - |
| `notify_settings_set` | write one notification setting back | `users.prefs.set` | - |
| `delete_draft` | remove one cloud draft, so a composer cleared to empty text does not come back with words in it | `drafts.delete` | - |
| `save_draft` | write one cloud draft: the words go in `blocks` as a rich text section, the target in `destinations`, and `is_from_composer:false` is sent because Slack refuses the request without it | `drafts.create` | - |
| `delete_draft{draft_id, ts}` | remove one cloud draft; `ts` is the row's `updated`, sent as `client_last_updated_ts` padded to microseconds so a draft somebody edited on another device is not deleted from under them. An Enterprise Grid workspace may refuse with `team_is_restricted` when the session holds a team-level token, and that code is passed through as Slack sent it | `drafts.delete` | - |
| `emoji` | workspace emoji table, kept on the session for 10 minutes; `refresh:true` fetches it again, and a refresh that fails is an error that leaves the previous table in place; a table that has expired is still served if the refetch fails, unless the session is dead | `emoji.list` | - |
| `presence` | presence for up to 50 named users | `users.getPresence` | - |
| `dnd` | do-not-disturb state | `dnd.info` | - |
| `set_presence` / `set_status` / `snooze` | presence, custom status, snooze | `users.setPresence`, `users.profile.set`, `dnd.setSnooze`, `dnd.endSnooze` | `presence_changed`, `user_upsert`, `session` |
| `connect_all` | connect every stored workspace, capped at five sockets | `auth.test`, `client.counts` | `session` |
| `open_dm` | open or create a DM (`user_id`) or group DM (`user_ids`, up to 8 people, duplicates dropped) | `conversations.open` | `channel_upsert` |
| `archive_channel` | archive a channel | `conversations.archive` | `channel_upsert` |
| `invite` | add up to 50 people to a channel, reports who was already in | `conversations.invite` | `members_changed` |
| `kick` | remove one person from a channel | `conversations.kick` | `members_changed` |
| `diagnostics` | state, socket, cache occupancy and the caps, from memory only, so it answers even when a workspace is idle; `last_error` is `{code, message, at}` for the newest command Slack refused in this workspace (the reply's code, `at` in unix seconds), kept through later successes and a failed sign-in, absent when there is none; text is cut at 200 characters with tokens and URLs replaced by `[removed]`; failures that never came from Slack are not recorded | - | - |
| `activity` | the activity view: unread channels with mention counts, followed threads, and a `stale` flag when the counts request failed; each thread row has `last_ts`, the newest reply that arrived on the socket this session (yours included, empty when none has), and `channel_name` as of the last `sidebar`, a DM by the person's name, empty before the first one or past 500 conversations | `client.counts` | - |
| `mark_all_read` | clear every unread channel, capped at 25 and reporting what it skipped | `client.counts`, one `conversations.history` per channel, `conversations.mark` per channel | `read_state_changed` |
| `unsnooze` | end a do-not-disturb window | `dnd.endSnooze` | `session` |
| `channel_info` | one channel's name (a DM's is its person's when this session knows it, else empty), `user` for who a DM is with, topic, purpose, member count, and `pins` / `bookmarks` counts; a count that could not be fetched within 5s is `-1` and the rest of the reply is unaffected | `conversations.info`, `pins.list`, `bookmarks.list` | - |
| `usergroups` | user groups and their members | `usergroups.list` | - |
| `reactions` | who reacted with what, names resolved | `reactions.get` | - |
| `files` | files in a channel, paged | `files.list` | - |
| `search_files` | file search, same `count`, `page` and `sort` as `search`; `thread_ts` is the thread of the newest share Slack listed, empty when that was top level or Slack listed none | `search.files` | - |
| `prefs` / `set_pref` | notification and UI preferences | `users.prefs.get`, `users.prefs.set` | - |
| `own_profile` | your own profile fields | `users.profile.get` | - |
| `permalink` | canonical link for a message | `chat.getPermalink` | - |
| `disconnect` | close the workspace it names, or every workspace when no team id is given | - | - |
| `logout` | forget one workspace: close it if it is live, then delete the stored record; refuses a team id with no record and an empty team id | - | settings · sign out |

Socket frames mapped to UI events. Unknown frame types are dropped quietly:
Slack adds them all the time and none of them may stop the socket.

Every event about a workspace carries its `team_id`, the ones a command emits too: all
connected workspaces write to one pipe and the UI shows one of them. `hello` has none, and
`error` has one only when it is about one workspace.

| frame | event | what it carries |
| --- | --- | --- |
| `message` | `message_new` | `team_id` and `channel_id` plus every field of a `Message` row, the same row `conversations.history` draws; plus `notify` when there is a reason (see below) |
| `message` with subtype `message_changed` | `message_changed` | `team_id`, `channel_id`, `ts` of the changed message, `subtype`, `text` |
| `message` with subtype `message_deleted` | `message_changed` | `team_id`, `channel_id`, `deleted_ts` as `ts`, `subtype` |
| `message_changed`, `message_deleted` (older shape) | `message_changed` | the same, read from the frame's own fields |
| `reaction_added`, `reaction_removed` | `reactions_changed` | `team_id`, `channel_id`, `ts` and `emoji` from the frame's `item` and `reaction`, `action` of `added` or `removed`, and `user_id`, who reacted; the reaction is put on the cached page, which is dropped when it cannot say whether it has it already (review-log 719) |
| `-` (not a frame: `reactions.get`, after our own reaction on a list Slack cut) | `reactions_settled` | `team_id`, `channel_id`, `ts` and `reactions`, each with `name`, `count` and `users` as ids; see "Settling a reaction count" (review-log 724) |
| `presence_change` | `presence_changed` | `team_id`, `user_id`, `presence`; the presence cache is updated first |
| `user_typing` | `typing_start` | `team_id`, `channel_id`, `thread_ts`, `user_id`, and `expires_at` six seconds out |
| `read_state_changed`, `channel_marked` | `read_state_changed` | `team_id`, `channel_id` and `latest`; the badge and the channel's hints are cleared first |
| `-` (not a frame: any read Slack rate limits) | `rate_limited` | `team_id`, and `wait`, the seconds Slack asked for, clamped to 30; emitted by `callRetrying` before it waits, because that is the only place that sees `retry_after` (review-log 516) |
| `emoji_changed` | - | the emoji table is emptied, so the next picker asks again |
| `user_change`, `team_join` | - | the person is dropped from the profile cache |
| `channel_rename`, `channel_archive`, `channel_unarchive` | - | the channel's cached page and its cached name are dropped |

The last three rows fix a cache and emit nothing: the UI learns the new name or
profile on its next `sidebar` or `person` call, which it makes anyway. Emitting a
partial row instead would mean inventing a payload shape the commands do not use.

## Settling a reaction count

On a message with very many reactions Slack cuts the list of who reacted (`count` is more
than the `users` it sends), and then a page cannot say whether our own reaction is in its
count. The sidecar asks `reactions.get` with `full=true` about that one message:

- when a reaction of ours is told and the last page the UI was sent had that emoji's list
  cut. The command and Slack's echo are one reaction and one ask;
- when a page lands within a minute after a reaction of ours, its list for that emoji is
  cut, and it does not show the reaction. This ask goes out after the page's line, so the
  event cannot come before the page it puts right.

A whole list never asks. An answer that crossed another reaction to the message is asked for
once more, and dropped if that one crossed too. An answer that does not show our reaction
is dropped. A refusal, a rate limit included, is dropped and reported nowhere.

Guesses about Slack, none of them seen against a real workspace:

- **`full=true` answers with everybody.** The argument's name says so, and nobody has
  compared it with a count here. If it is cut too and does not name us, nothing is sent and
  the count stays as it was: the guess being wrong costs a request, not a wrong number.
- **`users` shorter than `count` means the list was cut.** It is the only sign a page gives.
- **`reactions.get` knows of a reaction as soon as we are told of it.** A page can be made
  without one that was told before it was asked for, so this can be as well. Such an answer
  is dropped and not asked for again.
- **An answer has nothing the socket has yet to tell.** If somebody else's reaction is in the
  answer and its frame comes after, the UI counts it twice until the next page. Nothing in
  the answer would show it.

## Notifications

`notify` is emitted for a message that arrived on the socket and is worth
surfacing, with the reason stated: `mention` (the text contains `<@you>`),
`dm` (the channel is a DM or group DM the sidecar has opened or been told about
by `channel_info`), `thread_reply` (a reply in a thread you follow). One
message is one event, carrying every reason that applies, so a mention inside a
DM is one notification with two reasons, not two.

- Your own messages never notify and never count. Neither does a message with no
  reason: ordinary channel chatter is left to the channel view.
- A `G...` channel id is not guessed into a DM. Only ids confirmed by `open_dm`
  or `channel_info` (`is_im` / `is_mpim`) count, because guessing there is how a
  private channel turns into a notification for no reason.
- The payload carries `team_id`, and `channel_name` and `user_name` when this session already
  knows them: the channel as of the last `sidebar` (a DM by the person's name),
  the sender from `person` / `people` or that same `sidebar`. Unknown is an empty
  string, never a request, so show the id or ask `people` for it.
- The payload carries `unread_hint`, a count of messages seen in that channel
  since Slack's own counts were last read. It is a hint, not truth: `sidebar`
  resets every hint when `client.counts` comes back, and `mark_read` resets the
  one channel. A badge that can drift forever is worse than no badge.
- Frames are deduped by channel and timestamp in a bounded set (512 keys), so a
  frame Slack re-delivers after a reconnect notifies once. Slack does not replay
  what a dead socket missed, so nothing here tries to reconstruct it.
- Replying into a thread with `send` marks that thread followed locally, so the
  next reply there notifies without an explicit `follow_thread`.
- A reconnect empties the cached pages: `backend.md` tells the UI to refetch the open
  channel after a socket comes back, and that refetch must not be answered from a
  page cached before the outage. Slack's counts land at the same moment and the
  hints counted from frames go with them, so a message that arrived during the
  outage is not counted twice.
- A read cursor that moves on another client (`read_state_changed`,
  `channel_marked`) clears that channel's badge here and re-emits
  `read_state_changed`, so the open view moves its divider too. Nothing else would
  correct it until the next `client.counts`.
- Frames that change something already cached invalidate it instead of being
  dropped: `user_change` and `team_join` forget that profile (an id Slack once said
  it did not know would otherwise stay unknown for the session), `channel_rename`
  and the archive frames drop that channel's page, and `emoji_changed` empties the
  emoji table so a custom emoji added now is in the picker now.

## When Slack says no

Every failure reaches the UI as a reply with `ok:false` and a code, never as a
silent no-op. What the user sees, per shape:

| Slack says | what the sidecar does | what the UI shows |
|---|---|---|
| 429 with `Retry-After` on a read | waits once (capped 30s) and retries | the data, a second late |
| 429 on a write | never retries, because a retried write posts twice | `ratelimited` with `retry_after`, and the message stays in the composer |
| `invalid_auth`, `not_authed`, `token_revoked`, `account_inactive` | the workspace goes to `expired` and one `session` event is emitted, whatever command hit it | `session_expired` once, then a sign-in screen |
| `channel_not_found` | nothing else changes | `channel_not_found` on that channel only |
| `not_in_channel` | nothing else changes, no retry | `not_in_channel`, with the channel's join action offered |
| a login page instead of JSON | treated as a dead session, not a parse bug | `session_expired` |
| a proxy error page, a 5xx, a captive portal | reported as itself: only a JSON envelope gets to say the session is dead | `failed` with the status, the session stays `live` |
| a socket closed with a close code | `auth.test` first, then reconnect with backoff | `reconnecting`, not a sign-in |
| a socket that drops | same as above | `reconnecting` |
| anything else | passed through unchanged | Slack's own code |

A dead session is noticed in one place, so it is reported once no matter how many
commands were in flight. Every one of these rows has a test in
`slackerrors_test.go` that drives the real command loop against a fake Slack that
answers the way a real one does on a bad day.

## Names the spec uses

The spec names a few commands differently from the table above. The sidecar
answers to both, so the UI can be written from the spec without a translation
layer:

| spec | sidecar | note |
|---|---|---|
| `history{channel_id, before}` | `history{channel_id, latest}` | `before` and `after` are accepted as aliases for `latest` and `oldest` |
| `search{query, kind}` | `search{query}` / `search_files{query}` | `kind:"files"` routes to file search; anything else is message search |
| `save_file{file_id, to_path}` | `save_file{file_id, path}` | `to_path` accepted |
| `send{channel_id, text, files[]}` | `send{...}` / `upload{...}` | with `files[]` present, `send` goes down the upload path and posts one message |
| `prefs_get` / `prefs_set` | `prefs` / `set_pref` | same commands, both names |
| `notify_settings_get` / `notify_settings_set` | `prefs` / `set_pref` | notification settings are prefs; both names |
| `channels_page{section_id, cursor}` | `channels{cursor}` | `section_id` is accepted and ignored: Slack has no per-section channel page, and the section the UI already has is enough to filter |

One spec command is not a working IPC command: `login{start}` / `login{pick}`.
Sending `login` answers `{"ok":false,"error":{"code":"use_cli"}}` on purpose.
Signing in opens a browser window and writes a session record, so it is the CLI
(`oblak-sidecar.exe login`), not a line the UI sends. The UI's login screen asks
the user to run it, or spawns the sidecar with `login` as its argument, and then
watches for `session` events from `connect`/`connect_all`.

## Behaviour that is not a command

- **Session expiry.** A socket that dies triggers `auth.test` before any retry.
  `invalid_auth` or `token_revoked` puts the workspace in `expired` and stops
  retrying, so the UI can ask for a sign-in instead of a client that quietly
  hammers Slack.
- **Reconnect.** Backoff 1s, 2s, 4s ... capped at 30s, and every reconnect
  re-primes counts, because the socket does not replay what was missed.
- **Rate limits.** `429` carries `Retry-After` through to the UI as
  `ratelimited` with the wait. Reads wait it out once (capped at 30s) and retry;
  writes never retry blindly, because a retried write posts twice.
- **Page cache.** The last page of up to four channels is kept for 45 seconds, so
  switching back to a channel costs no request. A page fetched with `oldest` or
  `latest` is never stored: it answers a different question, and handing it back
  as the channel's last page would be a lie. A page that was on its way when an event
  of its channel was sent is asked for once more, and is stored only if nothing was sent
  during that ask, so a stored page is never older than an event the UI has
  (review-log 719).
- **Dead sessions served as HTML.** Slack answering a login page instead of JSON
  is treated as an expired session, not a parse bug.
- **Uploads can show a real bar.** `upload` is one call (ticket, bytes, complete,
  post) and stays that way for anyone already using it. It takes a ticket and moves
  the bytes for each file, then completes every file in one call with one message,
  so two screenshots and a caption are one message and not two. Its progress is not
  quiet: it emits `upload_progress` too, because the client sends this call and its
  composer draws a bar (review-log 376). Begin takes the ticket and returns; commit
  streams the file and emits
  `upload_progress` with `sent`, `total` and `percent` as the bytes actually leave,
  so a 40 MiB file is a bar and not a spinner. A ticket is single use, four are held
  at a time, and they expire after 30 minutes so a UI that begins and never commits
  cannot leak a slot.
- **Mark all read is the expensive one.** There is no Slack endpoint for it:
  each channel needs a history call to find its newest message and then a mark.
  The sidecar caps it at 25 channels, runs them one at a time, and returns
  `marked`, `skipped` and `failed` so the UI can say what actually happened
  instead of claiming everything was read.
- **Cards, not blocks.** A message's `attachments` (link previews, bot cards)
  arrive as `cards` with title, link, text, service and image, capped at four per
  message. Slack `blocks` are dropped: they are a layout schema with buttons and
  inputs, and drawing them belongs to the UI, not to a protocol field.
- **A message row is complete.** `history` and `thread` return the same message
  shape, and it carries what a row draws without a second request: `edited_ts`,
  `reactions` (name, count, users), `files` (name, mime, size, thumbnail url),
  `reply_count`, `reply_users`, `latest_reply`. An app message with no user id
  falls back to its bot id rather than an empty column.
- **Bounded memory.** Four channels of 200 messages, 2000 users, all counts, one
  session per workspace. Uploads are capped at 40 MiB in memory; a saved file is
  streamed to disk instead, so it is capped at 1 GiB on disk and costs a buffer in
  memory whatever its size.

## Command line

| Command | Does |
|---|---|
| `oblak-sidecar.exe` | the IPC loop the UI spawns |
| `oblak-sidecar.exe login` | the browser sign-in described in docs/backend.md |
| `oblak-sidecar.exe status` | stored workspaces, no secrets printed |
| `oblak-sidecar.exe logout <TEAM_ID>` | forget one workspace's session |
| `oblak-sidecar.exe selftest` | prove DPAPI round-trips on this machine |

## Not implemented here

- Scheduled messages, reminders, canvases, lists, Slack AI, huddles.
- Message permalinks are built on the row from the workspace domain, not asked for
  per row; `chat.getPermalink` is still there as the `permalink` command, which is the
  one to use on an enterprise grid where a built link can be wrong.