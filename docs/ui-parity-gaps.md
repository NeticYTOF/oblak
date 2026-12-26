# what the client never sends

Every command the sidecar answers is on `docs/sidecar-coverage.md`. This page is the
other direction: the commands the UI never names, and why. It exists because "26
never sent" is a number, and a number is not a work list.

Two rules keep it honest, and `the_parity_page_lists_what_the_client_never_sends`
holds both: every command on this page is a real `case` in `sidecar/ipc.go`, and
none of them is named in `crates/oblak/src/main.rs`, which is where every command
the client sends is written. The day one of these is wired, the test fails and this
page has to change with it.

## aliases: nothing to wire

The sidecar answers several names from one arm. The client sends one of them, so the
rest are not gaps.

| command | why it is not sent |
| --- | --- |
| `channels_page` | same arm as `channels`, which the client sends |
| `subscribe_thread` | same arm as `follow_thread`, which the client sends |
| `prefs_get` / `notify_settings_get` | same arm as `prefs` |
| `prefs_set` / `notify_settings_set` | same arm as `set_pref` |
| `search_files` | same arm as `search`: `kind: files` calls `searchFiles` (`ipc.go:338`), which is the second kind the search line's `tab` selects |

## the overlay box

- **7.1's centred box: decided, not open.** The section asks for a centred box with a
  `line` border, `raised` background, one column of padding, never more than 80% of the
  window. Every overlay draws as a full-pane view with a header row instead: settings,
  help, the quick switcher, the file picker, the emoji grids, the search results,
  activity, pins, bookmarks, the drafts pane and the channel browser. Those are interim.
  The spec is the brief for the UI pass, so it stays as written and the rewrite builds
  the box; the interim panes are not rebuilt first. Decided by Aarav, 26 Dec, in the
  review-log entry 280.

## covered another way

`own_profile` was on this page as "one line somewhere - who this session is signed in
as". It is not needed: every `sidebar` reply already carries `me` with the user's name,
the team and this session's presence (`runtime.go:99`), and the client draws the name in
the sidebar's heading now - `hackclub · aarav` when the sidebar is wide enough and
`aarav` alone when it is not (264). The command itself is still never sent.

## not wired, and what it would take

Ordered by what a person would miss first.

| command | what wiring it would take |
| --- | --- |
| `members` | the member list itself, paged. `channel_info` now gives the count (`I`, 10.17) but not the names; a paged list needs a pane with its own cursor, and the person card already covers "who is this one". |
| `rename_channel` | the same prompt as `set_topic`, on the name, with the same `sidebar` refresh. |
| `create_channel` | a prompt for the name, then the browser refreshes with the new channel in it. |
| `invite` / `kick` | a person picker on the member list, with a confirm for `kick`, which is destructive. |
| `archive_channel` | a confirm, like `leave`, and the sidebar again after it. |
| `usergroups` | nothing draws them yet: a mention of a group is a different thing from a person, and the composer's `@` completion would need them to be right. |
| `connect_all` | the client connects one workspace at a time. This is what a picker with more than one workspace would use, and the picker exists but switches rather than connecting all. |
| `disconnect` | closes every connection (`closeAll`). The client never sends it: quitting closes the pipe, which does the same. A row here rather than a key, because a key that drops every connection is a worse `Ctrl+Q`. |
| `login` | nothing to wire: it answers `use_cli` on purpose, because signing in is the sidecar's own CLI (`oblak-sidecar.exe login`) and the first-run screen says so. |
| `files` | lists one channel's files with a cursor (`ipc.go:715`). The client shows the files on a message and saves them; a channel-wide file list is a screen `ui-spec.md` does not draw, so this is a spec decision before it is wiring. |
| `upload_begin` / `upload_commit` / `upload_finish` / `upload_cancel` | two protocols, not one. `upload` is a one-shot call that takes `paths` and runs `s.m.upload` (`sidecar/ipc.go:363`); these four are the step-by-step one - begin, then commit or finish with an `upload_id`, or cancel. the client only sends `upload`, so nothing here can drive a half-finished upload. which of the two carries the percent the upload line draws is not established by this page. |

## a card the spec draws and the store cannot feed

- **10.7 the attachment card.** The spec draws a card: `▤ screenshot.png  1920x1080 ·
  412 KB`, an image preview under it, and for anything else one line with name and
  size. The row carries the size (`📎  screen.png 20 KB`, 261) and an expanded message draws
  the card line with the name, the size and the key that saves it (279), but the card
  box, the preview inside it and the dimensions are not built: Slack's `original_w` and `original_h` are not on `wireFile` (runtime.go:175),
  so `1920x1080` needs a sidecar change before the card can be finished (260, 261).

## the two that need a session, not code

`prefs` and `set_pref` have no row above because the client does not send them and
the reason is not code: what Slack calls each notification preference is unknown
until a live session answers it. That is the first item on
`docs/live-session-handover.md`.
