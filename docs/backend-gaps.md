# Spec surface by surface, against what the sidecar answers

Every screen, pane, overlay and state in docs/ui-spec.md, and what answers it.
Written 24 dec 2026, branch `backend/sessions`, 47 commands. The point of the
page is the third column: a screen that needs something nothing answers is a dead
screen the day the UI lands.

Legend: **ok** = a command answers it and a test covers it. **gap** = nothing
answers it; the reason is given. **ui** = the UI draws it from data it already
has; no command needed.

## 10.1 boot, login, workspaces

| needs | answered by | state |
|---|---|---|
| stored workspaces, their state, no secrets | `workspaces` | ok |
| sign in with a browser | `oblak-sidecar.exe login` (CLI) | gap over IPC |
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
| presence dot on DM rows | `presence` for the visible range, `presence_changed` after | ok |
| paged channel browser | `channels` / `channels_page` | ok |
| per-section channel paging | `section_id` accepted and ignored | ui |
| workspace rail across workspaces | `connect_all`, one socket per workspace | ok |

`section_id` is ignored on purpose: Slack has no per-section channel endpoint,
and the sidebar already gives the UI each section's channel ids, so filtering
locally costs nothing and a second round trip costs a request.

## 10.3 the conversation

| needs | answered by | state |
|---|---|---|
| header: name, members, topic | `conversation_open` (`channel_info` inside it) | ok |
| first page on open | `conversation_open` | ok |
| older page on scroll | `history` with `cursor`, or `latest` | ok |
| messages since the read cursor | `history` with `oldest` = `last_read` | ok |
| sender, text, time, edited marker | message row: `user_id`, `text`, `ts`, `edited_ts` | ok |
| thread summary row: 4 replies, last 2h ago | `reply_count`, `latest_reply`, `reply_users` | ok |
| reaction row | `reactions` on the message | ok |
| attachment chips with size | `files` on the message | ok |
| image preview | `save_thumb` to a path, then the UI decodes | ok |
| pinned count in the header | `pins` | ok |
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
| reply in thread | `send` with `thread_ts` | ok |
| follow / unfollow | `follow_thread`, `thread_upsert` | ok |
| replies notify | `notify` with reason `thread_reply` | ok |
| broadcast a reply to the channel | `send` posts with `thread_ts` only | gap |

**Gap: `reply_broadcast`.** Slack accepts `reply_broadcast=true` on
`chat.postMessage`; the sidecar does not send it, so a reply stays in its thread.
Small, deliberate: nothing in the spec asks for the checkbox, and a broadcast is
the kind of thing that should be an explicit key, not a default.

## 10.5 the composer

| needs | answered by | state |
|---|---|---|
| send text | `send` | ok |
| send with attachments | `send` with `files[]`, or `upload` | ok |
| idempotent retry | `client_id`, echoed in `send_result` | ok |
| typing indicator | `typing` with state start/stop | ok |
| edit in place | `edit` | ok |
| drafts | `drafts`, `save_draft` | ok |
| upload progress for a big file | nothing | gap |
| channel completion | `channels`, `directory`, `members` | ok |
| emoji completion | `emoji` | ok |

**Gap: upload progress.** `upload` is one command: ticket, bytes, complete, post.
There is no half-way event, so a 40 MiB file shows a spinner and no bar. Doing it
properly means splitting it into begin/bytes/commit and streaming the file, which
is a real change to the protocol for a case the spec does not draw.

## 10.6 emoji picker / 10.7 files

| needs | answered by | state |
|---|---|---|
| workspace emoji table | `emoji` | ok |
| react / unreact | `react`, `unreact`, `reactions` | ok |
| who reacted | `reactions` (names resolved) | ok |
| file list in a channel | `files`, `search_files` | ok |
| save a file to disk | `save_file` | ok |
| thumbnail bytes for a preview | `save_thumb` | ok |

## 10.8 search

| needs | answered by | state |
|---|---|---|
| message search, paged | `search` | ok |
| file search | `search{kind:"files"}` / `search_files` | ok |
| a result's permalink | carried in the result | ok |
| "search isn't available on this workspace" | the Slack error code, unchanged | ok |

## 10.9 people / 10.10 DMs

| needs | answered by | state |
|---|---|---|
| profile card | `person` (name, title, email, tz, status, avatar) | ok |
| presence on demand | `presence` (50 at a time) | ok |
| people directory, paged | `directory` | ok |
| open a DM | `open_dm{user_id}` | ok |
| open a group DM | `open_dm{user_ids}` | ok |
| add someone to a group DM | `invite` | ok |

## 10.11 activity

| needs | answered by | state |
|---|---|---|
| unread channels with mention counts | `activity` | ok |
| followed threads | `activity` (`threads`) | ok |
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
| unread hint for a badge | `notify.unread_hint`, reset by `sidebar` | ok |
| dnd state | `dnd` | ok |
| snooze, unsnooze | `snooze`, `unsnooze` | ok |
| mute a channel | nothing | gap |
| notification prefs | `prefs`, `set_pref` (aliases `notify_settings_get/set`) | ok |
| custom status | `set_status` | ok |
| diagnostics | `diagnostics` | ok |

**Gap: muting a channel.** Slack's web client stores channel mutes somewhere the
documented API does not expose; `users.prefs.set` takes a named preference, and
guessing which one holds mutes is how a preference gets silently rewritten. The
sidebar reports `muted` from `client.counts`, so the UI can honour an existing
mute; it cannot create one. That is the one notification control missing, and it
is missing on purpose.

## Summary

Three gaps worth a decision, one worth a change:

- **login over IPC** — deliberate; the browser flow stays a CLI command.
- **blocks passthrough** — attachments (link previews, bot cards) now arrive as
  `cards`; Slack blocks do not, because drawing them is a second renderer.
- **mute a channel** — no documented endpoint; not guessed at.
- **upload progress** — worth splitting `upload` into begin/commit if the UI
  wants a bar, because the current shape cannot show one.
