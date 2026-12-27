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
| `disconnect` | closes the workspace it names, or every connection when no team id is given. The client never sends it: quitting closes the pipe, which does the same. A row here rather than a key, because a key that drops every connection is a worse `Ctrl+Q`. |
| `login` | nothing to wire: it answers `use_cli` on purpose, because signing in is the sidecar's own CLI (`oblak-sidecar.exe login`) and the first-run screen says so. |
| `files` | lists one channel's files with a cursor (`ipc.go:715`). The client shows the files on a message and saves them; a channel-wide file list is a screen `ui-spec.md` does not draw, so this is a spec decision before it is wiring. |
| `upload_begin` / `upload_commit` / `upload_finish` / `upload_cancel` | **the percent question is answered** (review-log 376). Slack's documented flow is three steps - `files.getUploadURLExternal` for a URL and a file id, a POST of the bytes to that URL, then `files.completeUploadExternal` to finish - and neither Slack method carries a percent: the byte POST does, so the sidecar counts the body as it is read and emits `UploadProgress` with `sent`, `total` and `percent`. Both paths run the same three steps; `upload` holds them inside one call and `upload_begin`/`upload_commit` expose them. The client sends `upload`, which now reports progress too (it was suppressed, and the composer's `⇡ name 40%` line never filled). These four stay unsent because the one-shot does the same flow; the one thing only they can do is cancel a ticket between begin and commit, and no key does that yet |

## a card the spec draws and the store cannot feed

- **10.7 the attachment card: built** (review-log 375). The card is a box, the name on the left
  with the weight and the pixel size on the right, and the preview inside it. It took a sidecar
  change that has since landed: `original_w` and `original_h` reach the client as `width` and
  `height` on `wireFile` (`runtime.go:175`, `api.go:526`), which is what puts `1920x1080` on the
  card. The one thing the spec asks for and the card does not do is `⏎ open` on a non-image: the
  key that saves a file is `o`, and `Enter` on a card is not wired.

## the two that used to need a session

`prefs` and `set_pref` are sent now: the settings pane asks the workspace for its preferences when it
opens and draws a switch for each boolean one whose name says notification, sending `set_pref` when
a row changes (review-log 374). What is left is curation rather than code - which of Slack's names
deserve a friendlier label - and that is handover item 1.
