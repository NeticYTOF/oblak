# Spec surface by surface, against what the sidecar answers

Every screen, pane, overlay and state in docs/ui-spec.md, and what answers it.
Written 24 dec 2026, branch `backend/sessions`: 65 IPC commands, 70 names
counting the aliases the spec uses. The point of the
page is the third column: a screen that needs something nothing answers is a dead
screen the day the UI lands.

Legend: **ok** = a command answers it and a test covers it. **gap** = nothing
answers it; the reason is given. **ui** = the UI draws it from data it already
has; no command needed.

## 10.1 boot, login, workspaces

| needs | answered by | state |
|---|---|---|
| stored workspaces, their state, no secrets | `workspaces` | ok |
| sign in with a browser | `oblak-sidecar.exe login` (CLI); an IPC `login` answers `use_cli` | gap by design |
| pick between workspaces found | not a command | gap |
| `checking session…` per workspace | `connect` / `connect_all`, `session` events | ok |
| expired / dead states | `session` events, `error` with `session_expired` | ok |
| `no workspaces found` | `workspaces` returning an empty list | ok |

**Gap: `login{start}` / `login{pick}` over the line protocol.** Signing in opens
a browser window with a throwaway profile and waits for a human, then writes a
DPAPI session record. It is a CLI command, not a line, because a UI that can
trigger a real sign-in is a UI that can trigger one by accident. What the UI does
instead: spawn `oblak-sidecar.exe login` and watch `workspaces`/`session`. Picking
between several workspaces a single browser session found is part of that flow
for the same reason. Recorded here rather than half-built.

## 10.2 the shell: rail, sidebar, header

| needs | answered by | state |
|---|---|---|
| sections and their order | `sidebar` (`users.channelSections.list`, local fallback) | ok |
| channels, kinds, DM names | `sidebar` (`client.userBoot` + `users.list`) | ok |
| unread and mention badges | `sidebar` (`client.counts`) | ok |
| muted | `sidebar` (`is_muted` from counts) | ok |
| who you are, and in which workspace | `sidebar` (`me`; its `presence` is usually `unknown`) | ok |
| presence dot on DM rows | `sidebar` for the first 50 people, `presence` for rows it left `unknown`, `presence_changed` after | ok |
| paged channel browser | `channels` / `channels_page` | ok |
| per-section channel paging | `section_id` accepted and ignored | ui |
| workspace rail across workspaces | `connect_all`, one socket per workspace | ok |

`section_id` is ignored on purpose: Slack has no per-section channel endpoint,
and the sidebar already gives the UI each section's channel ids, so filtering
locally costs nothing and a second round trip costs a request.

## 10.3 the conversation

| needs | answered by | state |
|---|---|---|
| header: name, members, topic, pin and bookmark counts | `conversation_open` (`channel_info` inside it) | ok |
| first page on open | `conversation_open` | ok |
| older page on scroll | `history` with `cursor`, or `latest` | ok |
| messages since the read cursor | `history` with `oldest` = `last_read` | ok |
| sender, text, time, edited marker | message row: `user_id`, `text`, `ts`, `edited_ts` | ok |
| thread summary row: 4 replies, last 2h ago | `reply_count`, `latest_reply`, `reply_users` | ok |
| reaction row | `reactions` on the message | ok |
| attachment chips with size | `files` on the message | ok |
| image preview | `save_thumb` to a path, then the UI decodes | ok |
| pinned count in the header | `conversation_open` / `channel_info` (`pins`, `-1` when unknown) | ok |
| unread divider | `history{oldest:last_read}` + `last_read` from counts | ok |
| link previews and bot cards | `cards` on the message (title, link, text, service, image), capped at 4 | ok |
| block-built bot messages | `text` only | gap |

**Gap: `blocks[]`.** A message built from Slack blocks arrives as its `text`
(which Slack fills with a plain fallback) and loses its layout. Attachments, which
cover link previews and most bot cards, are passed through as `cards` with only
the fields a terminal can draw. Blocks are a nested layout schema with buttons,
inputs and select menus; drawing them is a second renderer and the spec puts
rendering on the UI side, so they are dropped rather than half-shipped.

## 10.4 threads

| needs | answered by | state |
|---|---|---|
| thread page, root first | `thread` | ok |
| who is in the thread, for the header | `thread` (`participants`, everyone in the replies on the page - no fixed cap) | ok |
| reply in thread | `send` with `thread_ts` | ok |
| follow / unfollow | `follow_thread`, `thread_upsert` | ok |
| replies notify | `notify` with reason `thread_reply` | ok |
| broadcast a reply to the channel | `send` with `broadcast:true` | ok |

Broadcast is a flag on `send`, and it is dropped on a top-level message
rather than sent as something Slack would ignore.

## 10.5 the composer

| needs | answered by | state |
|---|---|---|
| send text | `send` | ok |
| send with attachments | `send` with `files[]`, or `upload` | ok |
| idempotent retry | `client_id`, echoed in `send_result` | ok |
| typing indicator | `typing` with state start/stop | ok |
| edit in place | `edit` | ok |
| drafts | `drafts`, `save_draft` | ok |
| upload progress for a big file | `upload_begin` + `upload_commit`, `upload_progress` events | ok |
| cancel an attachment before it is sent | `upload_cancel` | ok |
| channel completion | `channels`, `directory`, `members` | ok |
| emoji completion | `emoji` | ok |

Uploads are split: `upload_begin` takes the ticket, `upload_commit` streams the
bytes and emits `upload_progress` per whole percent, and the old one-call
`upload` still works because it is now a wrapper over the two.

## 10.6 emoji picker / 10.7 files

| needs | answered by | state |
|---|---|---|
| workspace emoji table | `emoji` | ok |
| react / unreact | `react`, `unreact`, `reactions` | ok |
| who reacted | `reactions` (names resolved) | ok |
| file list in a channel | `files`, `search_files` | ok |
| save a file to disk | `save_file` | ok |
| thumbnail bytes for a preview | `save_thumb` | ok |

**The message block now matches the struct.** It lists what `wireMessage` sends and
nothing else, and `TestTheWireTypeBlocksMatchTheStructs` keeps it that way. Two things
in it are deliberately not per-row: `channel_id`, because the history payload carries
it once for the page, and `blocks`, which are dropped rather than shipped to a renderer
that cannot draw them. `deleted`, `is_system`, `pinned` and `permalink` are sent - the
first two derived from the subtype, `pinned` from the message's own `pinned_to`, and
`permalink` built from the workspace domain instead of asked for per row.


**A live message is the same row as a fetched one.** `message_new` used to be built by
hand at the emit site with five fields, so a file or a card posted while the user was
looking at the channel arrived without them. The frame now decodes into `socketFrame`
and the event is `liveMessageData(channel, toWireMessage(...))`, so the live row and
the fetched row cannot drift apart (entry 97).

**The channel row and the page are one shape.** `channels_page` and the header build
the row through `channelRowOf`, the sidebar derives its `kind` from the same
`channelKind`, and the page lists exactly what they carry - with `pins` and `bookmarks`
marked header-only and unread pointed at the counts reply (entry 103).

## 10.8 search

| needs | answered by | state |
|---|---|---|
| message search, paged and sorted | `search` with `count`, `page`, `sort` | ok |
| file search | `search{kind:"files"}` / `search_files`, same parameters | ok |
| a result's permalink | carried in the result | ok |
| the thread a result replies to | `thread_ts` in the result | ok |
| "search isn't available on this workspace" | the Slack error code, unchanged | ok |

## 10.9 people / 10.10 DMs

| needs | answered by | state |
|---|---|---|
| profile card | `person` (name, title, email, tz, status, avatar) | ok |
| names for a page of senders | `people` (50 at a time, cached per session) | ok |
| presence on demand | `presence` (50 at a time) | ok |
| people directory, paged | `directory` | ok |
| open a DM | `open_dm{user_id}` | ok |
| open a group DM | `open_dm{user_ids}` | ok |
| add someone to a group DM | `invite` | ok |

## 10.11 activity

| needs | answered by | state |
|---|---|---|
| unread channels with mention counts | `activity` | ok |
| followed threads, with channel name and time of the last reply | `activity` (`threads`: `channel_name`, `last_ts`, both empty when not known yet) | ok |
| expand a channel's unreads | `history{oldest:last_read}` | ok |
| mark one read | `mark_read` | ok |
| mark all read | `mark_all_read`, capped at 25, reports skips | ok |
| a mention list across channels | `search` only | gap |

**Gap: a workspace-wide mention list.** Slack has no endpoint that lists "messages
that mention me" the way its Activity pane does; that pane is built from an
internal activity service the web client talks to. Our options are `search` with
a query, or walking channels, and walking channels at start-up is exactly what
the memory rule forbids. The UI's mention filter therefore shows what search
returns, and says so.

## 10.12 message actions / 10.13 presence and typing

| needs | answered by | state |
|---|---|---|
| react, pin, edit, delete | `react`, `pin`, `edit`, `delete` | ok |
| copy link | `permalink` | ok |
| copy text | ui (OSC 52) | ui |
| follow thread from an action | `follow_thread` | ok |
| presence for a DM | `presence`, `presence_changed` | ok |
| own presence | `set_presence` | ok |
| typing in a channel and in a thread | `typing` with `thread_ts` | ok |

## 10.14 notifications / 10.15 settings / 10.16 diagnostics

| needs | answered by | state |
|---|---|---|
| mention, dm, thread reply, as events | `notify` with reasons | ok |
| who and where, for the toast | `notify.user_name`, `notify.channel_name`, empty when not known yet | ok |
| unread hint for a badge | `notify.unread_hint`, reset by `sidebar` | ok |
| dnd state | `dnd` | ok |
| snooze, unsnooze | `snooze`, `unsnooze` | ok |
| mute a channel | nothing | gap |
| notification prefs | `prefs`, `set_pref` (aliases `notify_settings_get/set`) | ok |
| custom status | `set_status` | ok |
| diagnostics | `diagnostics` | ok |
| the last thing Slack refused, per workspace | `diagnostics` (`last_error`, absent when nothing has failed) | ok |

**Gap: muting a channel.** Slack's web client stores channel mutes somewhere the
documented API does not expose; `users.prefs.set` takes a named preference, and
guessing which one holds mutes is how a preference gets silently rewritten. The
sidebar reports `muted` from `client.counts`, so the UI can honour an existing
mute; it cannot create one. That is the one notification control missing, and it
is missing on purpose.

## 10.17 the commands with no gap entry

These are answered and each has a row in `sidecar-coverage.md`, with the Slack method
behind it and the events it answers with. None of them needs a gap entry of its own, and
naming them here is so that a UI author looking for one of them does not have to wonder
whether it was left out on purpose: `archive_channel`, `create_channel`, `rename_channel`,
`set_topic`, `join`, `leave`, `kick`, `open_dm`, `subscribe_thread`, `unpin`,
`usergroups`, `own_profile`, `prefs_get`, `prefs_set`, `notify_settings_get`,
`notify_settings_set`, `delete_draft`, `upload_finish`, `hello`, `disconnect`.

Two of those are not UI surfaces in the usual sense: `hello` is the handshake a UI gets
when it connects, and `disconnect` closes every socket and drops the live sessions.

## Summary

Three gaps worth a decision:

- **login over IPC** — deliberate; the browser flow stays a CLI command.
- **blocks passthrough** — attachments (link previews, bot cards) now arrive as
  `cards`; Slack blocks do not, because drawing them is a second renderer.
- **mute a channel** — no documented endpoint; not guessed at.

## commands the switch answers that had no row above

These are answered by the `commands` map in `commands.go` and were missing from this page, which is the same failure as a command with no handler: the page is what a UI is written against, and a command it does not mention is a command nobody can find. The endpoint column is read out of each handler rather than remembered, so it names the method the handler actually calls, including the ones that reach Slack through a helper: `create` and `rename` through `changed`, `mute` and `notify` through `told`, `set_profile` through `profile`, `forward` through `send`, and `star` choosing between add and remove.

| Command | Verdict | Slack endpoint |
|---|---|---|
| `add_bookmark` | answered | `bookmarks.add` |
| `archive` | answered | `conversations.archive` |
| `close_dm` | answered | `conversations.close` |
| `commands` | answered | `commands.list` |
| `create` | answered | `conversations.create` |
| `create_section` | answered | `users.channelSections.create` |
| `delete_section` | answered | `users.channelSections.delete` |
| `draft` | answered | `drafts.list` |
| `edit_draft` | answered | `drafts.create`, `drafts.delete` |
| `finish_reminder` | answered | `reminders.complete` |
| `forward` | answered | `chat.postMessage` |
| `login_cancel` | answered | no Slack method: it stops a login that is waiting |
| `mark_thread` | answered | `subscriptions.thread.mark` |
| `mark_unread` | answered | `conversations.mark` |
| `move` | answered | `users.channelSections.channels.bulkUpdate` |
| `mute` | answered | `users.prefs.setNotifications` |
| `notify` | answered | `users.prefs.setNotifications` |
| `remind` | answered | `reminders.add` |
| `reminders` | answered | `reminders.list` |
| `remove_bookmark` | answered | `bookmarks.remove` |
| `rename` | answered | `conversations.rename` |
| `save` | answered | `saved.add` |
| `saved` | answered | `saved.list` |
| `schedule` | answered | `chat.scheduleMessage` |
| `scheduled` | answered | `chat.scheduledMessages.list` |
| `set_keywords` | answered | `users.prefs.set` |
| `set_profile` | answered | `users.profile.set` |
| `set_purpose` | answered | `conversations.setPurpose` |
| `slash` | answered | `chat.command` |
| `star` | answered | `stars.add`, `stars.remove` |
| `statuses` | answered | no Slack method: it reads the store |
| `thumb` | answered | no Slack method: it fetches the picture the answer carried |
| `unsave` | answered | `saved.delete` |
| `unschedule` | answered | `chat.deleteScheduledMessage` |

| Command | Verdict | Slack endpoint |
|---|---|---|
| `dnd` | answered | `dnd.info`, `dnd.setSnooze`, `dnd.endSnooze` |
| `presence` | answered | `users.getPresence` |
| `mark_all_read` | answered, capped | `client.counts`, `conversations.mark` |
| `diagnostics` | answered from this process | none: it asks Slack nothing |