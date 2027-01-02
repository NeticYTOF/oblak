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

## aliases: not a parity goal (decided 2 january)

The sidecar was said to answer several names from one arm, and this table listed six of them. Measured
against every non-test `.go` file, the aliases are not there either: `channels_page`, `prefs_get`,
`notify_settings_get`, `prefs_set`, `notify_settings_set` and `search_files` appear in no sidecar file,
and only `subscribe_thread` of that table exists (`commands.go:57`). So the table was a claim about the
sidecar rather than a gap in the client, and the rows are gone.

The decision: **the aliases are not a parity goal.** If a name is worth answering, it is worth
answering under one name; a second spelling for the same arm is a compatibility promise this project
has not made to anybody. Anyone adding a command adds one name, and this page lists it only if the
client does not send it.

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

`own_profile` was a row here until 2 january and is deleted: the sidecar has no such command, and
every `sidebar` reply already carries `me` with the user's name, the team and this session's
presence, which is what the sidebar's heading draws. A row for a command that will never exist is a
row nobody closes.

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

## measured 2 january: the guard reads a file that has no commands in it

`the_parity_page_lists_what_the_client_never_sends` (`crates/oblak/src/main.rs:3404`) reads
`sidecar/ipc.go` for `case "..."` labels and this page for rows. `ipc.go` is 4,509 bytes of line
protocol - the `command` and `reply` structs, `maxLineBytes`, the reader and writer - and contains
**no case label at all**. The dispatch lives in `client.go`'s run switch (`hello`, `session`,
`connect`, `login`, `login_cancel`, `logout`) and in `commands.go`'s 77-entry map.

So the guard reports every row on this page as "is not a sidecar command" - thirteen of them - and
the red is the guard's fault, not the page's. Its twin, `every_sidecar_command_is_sent_or_listed`
(`main.rs:3292`), reads the same file, finds no cases, and passes while checking nothing. One guard
fails for the wrong reason and the other is vacuous.

What the sidecar actually answers, measured against every non-test `.go` file: of the thirteen names
below, **only `login` (`client.go:160`, `270`) and `subscribe_thread` (`commands.go:26`, `57`) exist**.
The other eleven are in no sidecar file.

### what each row would take, and what it costs

Written as prose rather than a table, because a line that starts with a pipe and a backtick is a
parity row as far as the guard is concerned, and these are not rows.

- **`login`** - nothing to wire; the command is real (`client.go:160`, `270`). Its row's claim that it
  answers `use_cli` is the one thing to settle, and that is live-session question 7 in `audits.md`
  37.4. Cost: none, or one sign-in.
- **`disconnect`** - the command does not exist. Wiring it means a `disconnect` case in `client.go`'s
  switch that closes the named workspace's socket, a key for it, and a test. A new command rather
  than a wiring: small, but not free, and it is the only row here a person could plausibly want.
- **`upload_begin`, `upload_commit`, `upload_finish`** - none of the three exists, and the one-shot
  `upload` runs the same steps in one call. The only reason to add them is a resumable upload, which
  is a sidecar feature. Cost: large, and not worth it for parity alone.
- **the six aliases** - deleted from this page on 2 January: they are not in the sidecar either, so
  the table was a claim about it rather than a gap. The decision is that aliases are not a parity
  goal.
- **`own_profile`** - deleted on 2 January. The sidebar already carries `me`, so the command has no
  purpose and the row would never close.

### the settings pane, which this page says is wired and is not

Line 79 says `prefs` and `set_pref` are sent now. Measured: neither is a command in the sidecar's
table. `prefs` at `commands.go:174` is a JSON field inside a `client.userBoot` payload, and at
`runtime.go:2759` it is the manager's answer shape; `set_pref` appears nowhere. The client's own
code already says this in two comments - `main.rs:1230` "set_pref is gone: nothing dispatches it,
so every switch in the settings card was writing to a socket that had no handler behind it", and
`main.rs:1311` "`prefs` is the one that is gone: no command in the table answers it".

So the settings card's notification switches change a status line and nothing else, and the page
that is supposed to be the honest list of what is not wired calls them wired. The manager has
`prefsGet` and `setPref` (`runtime.go:2755`, `2762`) - and the manager lineage is reachable only
from tests, which is the two-dispatch-layer finding this page sits under.

What wiring it would take: one `prefs` and one `set_pref` case in the workspace's command map,
each a few lines over `api.prefsGet` / `api.prefsSet`, plus the reply arm the client already has
for `prefs`. Cost: small in code, and it cannot be tested until the settings card has a fake that
answers both - so it is an hour, and it is the one row on this page a person would notice.

### the decision this leaves

Pointing both guards at `commands.go` plus `client.go` is the fix, and it is two `include_str!`
lines and a map-key extractor - but it changes what "a real sidecar command" means, and eleven rows
would then fail for a true reason instead of a false one. That is the owner's call, not a patch to
make at 16:20.

### what is left on this page, after the decisions

Rows: `disconnect`, `login`, `upload_begin`, `upload_commit`, `upload_finish`. Of those, only `login`
is a command the sidecar answers, so once the guards read `commands.go` and `client.go` this page will
be red on four rows for a true reason - the honest state, and better than a page that is red because
the checker is looking at a file with no commands in it.

The guard repoint itself is not in this commit: both tests in `crates/oblak/src/main.rs` have to be
read whole before they are edited, and half-reading a test that is supposed to catch loose checks is
how the loose check got there. It is the next piece of work on this page.

### the four commands that are neither sent nor listed (measured 2 january)

With both guards reading `commands.go` and `client.go`, the set is 85 commands: 79 keys in the map
plus the six names `client.go`'s run switch takes. Replicating the guard's own extraction in
PowerShell - the same search for `(*workspace).` and the same `case "` scan - and checking each name
against `main.rs`, `cards.rs`, `keymap.rs`, `complete.rs` and this page leaves **four**:

- `draft`, `edit_draft` - the single-draft commands. The client uses `drafts`, `save_draft` and
  `delete_draft`; these two answer one draft by id and nothing asks for one.
- `mark_thread` - the client marks a channel or everything read, not a thread.
- `statuses` - lists everybody's status; the client draws a status from the user record it already
  holds, so the list is not asked for.

None of the four is a defect. Each is a command the sidecar answers because the manager lineage had
it, and the client has a cheaper path. That is what the guard is for: it now says so out loud
instead of passing because it was reading a file with no commands in it.
