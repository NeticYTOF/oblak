# what the client never sends

Every command the sidecar answers is on `docs/sidecar-coverage.md`. This page is the
other direction: the commands the UI never names, and why. It exists because "14
never sent" is a number, and a number is not a work list.

Two rules keep it honest, and `the_parity_page_lists_what_the_client_never_sends`
holds both: every command on this page is a real `case` in `sidecar/ipc.go`, and
none of them is named in `crates/oblak/src/main.rs`, which is where every command
the client sends is written. The day one of these is wired, the test fails and this
page has to change with it.

## settings and keys the client keeps on this device

Four things the client now does itself, stored in its own `ui_state` and never sent anywhere:
`notify me`, `keywords`, `quiet hours` (review-log 459, 458, 460) and `alt+u`'s unread mark
(463). They survive a restart on this machine and no other device sees them. The workspace's
own preferences still arrive over the wire and sit under the same `notifications` heading, so
the pane mixes two kinds of row; the review log says which is which and the key audit marks the
unread mark as local.

Why they are not sent: the sidecar has no verified command for any of the four, and a command
written against a guess would be a claim nobody tested. When a live session is available the
first thing to check is whether the preferences command carries them; until then the honest
state is "local, and the row says so".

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

| command | why it is not sent |
| --- | --- |
| `own_profile` | every `sidebar` reply already carries `me` with the user's name, the team and this session's presence (`runtime.go:99`), and the client draws the name in the sidebar's heading - `hackclub · aarav` when the sidebar is wide enough and `aarav` alone when it is not (264). It was a sentence on this page rather than a row until 391, which is why the guard could not see it: the test reads rows. |

## not wired, and what it would take

Ordered by what a person would miss first.

| command | what wiring it would take |
| --- | --- |
| `disconnect` | closes the workspace it names, or every connection when no team id is given. The client never sends it: quitting closes the pipe, which does the same. A row here rather than a key, because a key that drops every connection is a worse `Ctrl+Q`. |
| `login` | nothing to wire: it answers `use_cli` on purpose, because signing in is the sidecar's own CLI (`oblak-sidecar.exe login`) and the first-run screen says so. |
| `upload_begin` / `upload_commit` / `upload_finish` | **`upload_cancel` is sent now** (review-log 377): esc while a transfer is moving stops it, and the sidecar cancels the POST itself, not only the ticket, so a big file stops going out at once. These three stay unsent because the one-shot `upload` runs the same three documented steps in one call, and the percent question is answered: it comes from the byte POST, not from either Slack method |

## a card the spec draws and the store cannot feed

- **10.7 the attachment card: built** (review-log 375). The card is a box, the name on the left
  with the weight and the pixel size on the right, and the preview inside it. It took a sidecar
  change that has since landed: `original_w` and `original_h` reach the client as `width` and
  `height` on `wireFile` (`runtime.go:175`, `api.go:526`), which is what puts `1920x1080` on the
  card. `⏎` on a card saves it and `⏎` on a row opens the thread, which is what the spec asks
  for and what 377 wired; `o` still saves from the composer. Before 377 this bullet said `Enter` on
  a card was not wired, which stopped being true the day it landed.

## the two that used to need a session

`prefs` and `set_pref` are sent now: the settings pane asks the workspace for its preferences when it
opens and draws a switch for each boolean one whose name says notification, sending `set_pref` when
a row changes (review-log 374). What is left is curation rather than code - which of Slack's names
deserve a friendlier label - and that is handover item 1.

## checked 2 january

Every path and backticked symbol here was searched for in the tree. 3 paths, all present; 40
symbols, 8 not in the source. Four of those are line references (`api.go:526`, `ipc.go:338`,
`runtime.go:175`, `runtime.go:99`) and three are the already-corrected command names
(`notify_settings_set`, `prefs_set`, `upload_finish`). The eighth is a finding:

- `use_cli`, which line 64 says the `login` command answers on purpose. No `.go` file contains that
  string; the only files that do are documents (`audits.md`, `backend-gaps.md`,
  `live-session-handover.md`, `review-log.md`, `roadmap.md`). So either the login answer carries a
  different code or it carries none, and the sentence tells a reader the wrong thing about what a
  client sees when it asks the runtime to sign in. This is a live-session question to settle, not a
  code change to guess at.
