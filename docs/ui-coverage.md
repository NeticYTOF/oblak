# What is on screen, and what is behind it

Every surface the spec names, what draws it, what it sends, and where it stands. Read out of
the tree - grep the state field, the draw function, the command name - rather than out of the
spec's own list, because the spec is a wish and this is a record. "read" means checked by
reading during the compiler pause: none of it has been run since.

## The screens, 10.1 to 10.16

| spec | surface | state | drawn by | sends | where it stands |
| --- | --- | --- | --- | --- | --- |
| 10.1 | first run, no workspace | (derived: `team_id` empty) | `draw_first_run` | - | photographed at 80x20 and 180x50 from `fixtures/first-run.jsonl`: the sentence wraps at 80 and fits at 180, no clipping |
| 10.1 | workspace picker | `ws_open` | `draw_workspaces` | `workspaces`, `switch` | read; `0c9204a`; in the 7.1 box titled `workspaces` and sized to its rows since 348, the last pane that was a full view |
| 10.1 | login | - | - | - | **not built, by decision (26 dec)**: the client never drives a sign-in - `oblak-sidecar.exe login` is the person's own terminal command, because the client does not handle his password. Nothing here to build |
| 10.2 | rail, sidebar, header | rows, `sidebar_wanted`, `me` | `draw_rail`, `draw_sidebar`, `draw_header` | `sidebar`, `channels`, `presence` | read; the header drops the topic below 40 columns of window (273); the sidebar heading names the account from the sidebar's `me` - `hackclub · aarav`, or `aarav` alone when the sidebar is narrow (264), photographed at 80x20 and 180x50 |
| 10.3 | conversation | messages, `open_channel` | `draw_messages`, `draw_conversation` | `conversation_open` | photographed at 80x20, 100x30, 180x50 and at 25, 30 and 40 columns, where the time rides on the first row of a run and the status line drops its count whole (271); rich fixture `fixtures/rich.jsonl` (long text, file with a pixel size, reaction, deleted row carrying words that must not show, system, edited, thread root, mention), photographed at 80x20 and 180x50: the deleted row reads `this message was deleted` and its words are gone, the edited row says `(edited)` after the time, the thread root says `↳ 2 replies`, and a mention, a channel reference and a shortcode draw as `@Aarav Singh`, `#pxl` and the emoji rather than as Slack's wire form (368); the fixture the row used to name was not in the tree, which is why the claims went unchecked; code spans and fenced blocks draw as code now - backticks never reach the screen, and a fence gets the `│` edge and its language label when the message is read in full (371); bold and italic draw as styled runs on the row and in the body read in full - `*bold*` is bold and `_italic_` is plain with its markers gone, because a terminal has no italic to give it (372), and a message read in full keeps those styles (373); `>` quotes draw behind a `|` edge in `dim` when the message is read in full, `>>>` quotes to the end, and a `>` inside a line stays the character (373); older pages on `history` with a `before` bound (245); the list itself is `draw_conversation`, because search is drawn over it rather than in it (338) |
| 10.4 | thread pane | `thread_open`, `thread_root` | `draw_thread` | `thread` | photographed at 100x30 from `fixtures/perf_200.jsonl` with `--answers fixtures/answers.jsonl --keys "tab,t"`: the root and its two replies in the right column, and `thread · 2 replies · 3 i…` on the row that has them (354). The header cut and the root pinning are held by `the_thread_header_is_cut_with_an_ellipsis` and `the_thread_root_stays_at_the_top` |
| 10.5 | composer | draft, `completing`, `editing` | `draw_composer` | `send`, `typing`, `upload`, `edit`, `save_draft` | photographed at 80x20 and 180x50 with a draft: the label reads `Message #general` and the text follows it; below 40 columns of window it is one line with a `↵` marker and no help row (272); a letter typed with the list focused moves focus to the composer and is text (265) |
| 10.6 | emoji picker | `emoji_picking`, `reacting` | `draw_emoji`, `draw_react` | - | photographed at 80x20 and 180x50 in both grids: the cells line up whatever the glyph's width (269); custom workspace emoji are loaded now: the picker asks `emoji` the first time it opens, keeps the table for the session, and lists it after the built-in grid marked `⌗` (357). Photographed at 100x30 from `fixtures/custom-emoji.jsonl` with `--keys ":"`: three `⌗` cells after the built-ins. The shortcode is not on the cell - the head shows the one under the cursor - which is true of the built-ins too and is the grid's shape, not something this row changed |
| 10.7 | files, attachments, images | message files, `expanded`, `last_saved` | inside `draw_conversation` | `save_file`, `save_thumb` | **part built**: previews `989bdf8`, save-to setting 154, saving and `o` work; the file line carries name and size (`📎  screen.png 20 KB`, 261) and an expanded message draws 10.7's card line per file (`▤ runbook.pdf  403 KB  o saves it`, 279); the spec's card line and its `1920x1080` are built now (363): the sidecar's `slackFile` reads `original_w`/`original_h` - a number or a string - its `wireFile` carries `width`/`height`, `FileRef` keeps them, and an expanded row draws `▤ screen.png  403 KB  1920x1080  o saves it`, photographed at 100x30 from `fixtures/own-message.jsonl` with `--keys "esc,space"`. A file whose size nobody sent draws no `0x0` |
| 10.8 | search | `searching`, `search_open`, hits, `search_page`, `search_kind` | `draw_search` for the answer, `draw_header` for the query, `draw_composer` for the typed line | `search` | the results pane photographed at 40x20, 60x20, 80x20 and 180x50 with hits from a long and a short channel name: the name is cut so the text keeps its share (274); photographed at 80x20 and 180x50: the line reads `/ deploy▏` with `files ▾` right-aligned after `tab`, and `tab` asks again under the new kind (266); the files kind draws name and size and enter saves the file (267); paging present (`SearchPage`); the answer is a 7.1 box over the conversation with the screen behind it dimmed rather than blanked, so the message being read stays visible, and the box leaves 25 usable columns at a 40-column window, which is why the channel-name test runs at 60 (338); the box is as tall as its rows up to the 80% ceiling (339); re-photographed at 40x20, 60x20 and 100x30 after the store switch, and at 40 columns a result's date now gives way whole rather than being cut to `2025-12-1` (367) |
| 10.9 | people, profiles, presence | `person`, `person_open` | `draw_person` | `person`, `directory`, `people` | photographed at 100x30 from `fixtures/perf_200.jsonl` with `--answers fixtures/answers.jsonl --keys "tab,i"`: a box titled `person · alice`, six rows (name, real name, title, timezone, status, email) and `esc closes` last (355). Before the harness it was only ever seen loading - `--fake` had nothing to answer the ask with |
| 10.10 | DMs and group DMs | `RowKind::Dm`, `GroupDm` | `draw_sidebar` | - | rows draw; enter on a person card sends `open_dm` |
| 10.11 | activity | `activity_open`, `activity_stale` | `draw_activity` | `activity` | photographed at 100x30 from `fixtures/perf_200.jsonl` with `--answers fixtures/answers.jsonl --keys "tab,A"`: `activity · 2 unread · filter all`, a row `general ⊙ 2` and a muted `C3`, footer `⏎ open · j/k move · esc close` (355). The `C3` row shows an id because the perf fixture's sidebar carries two channels and not three - a fixture gap, not a client one. Until the harness the pane was only ever photographed loading (258) |
| 10.12 | message actions | `editing`, `deleting`, `reacting`, `reactions_open` | `draw_react`, `draw_reactions` | `edit`, `delete`, `react`, `unreact`, `permalink` | photographed at 100x30 from `fixtures/own-message.jsonl`: `esc,e` turns the composer into `Edit #general` with `editing · ⏎ saves · esc cancels`, and `esc,d` says `press d again to delete this message`, the second `d` returning `Delete("1766000100.000200")` (360). The fixture carries `user_id` in the session line, which is where `self_id` comes from - without it every message is someone else's and both keys answer `not your message`. `esc,R` draws the reactions box at 100x30 from the same fixture with `--answers fixtures/answers.jsonl`: `reactions · 3`, `:tada: 2` over `alice, bob`, `:eyes: 0` with no people and still listed, `esc closes` (361). `l` sends `Permalink(ts)`; the copy and its toast happen in the loop, so a `--keys` dump shows the action and not the toast - keymap 3175 holds the permalink path. Pin and unpin (`shift+p`, 209), follow (`f`), leave with a confirm (`x`, 242) |
| 10.13 | presence and typing | `dnd_on`, `typing`, `typing_at` | header, composer | `set_presence`, `dnd`, `typing` | typing photographed at 80x20, 100x30 and 180x50: names two people and counts the rest, `typing_stop` takes one off, six seconds of silence clears the rest (263); photographed at 100x30 from `fixtures/presence.jsonl`: the composer reads `Alice Mehta and Bob Chen are typing…`, the sidebar draws `● alice` and `○ bob` for active and away, and the status line reads `do not disturb on, 42m left`; the settings box at the same size shows `presence unknown`, `do not disturb on, 42m left`, `show presence in sidebar on` (362). Two fixture traps in 362: a `people` reply carrying `next_cursor` goes to the directory and not to the names, and a `display_name` equal to its id reads as unknown |
| 10.14 | notifications | none | - | - | **not built**: the settings pane draws no notification rows at all, and `prefs` / `set_pref` are never sent - see `docs/live-session-handover.md` for what a session has to answer first |
| 10.15 | settings | `ui` (11 rows) | `draw_settings` | `set_status`, `set_pref` (not yet) | photographed at 80x20 from `fake_rich.jsonl` with `--keys "ctrl+comma"`: groups `account`, `appearance`, `reading`, 11 rows, the two arrows only on the changeable ones, footer `j/k moves · enter changes · esc closes · 9 below`; rows persist in `ui_state` (145-155); the status row sets it through the prompt (`main.rs:781`); the `session` group carries `sign out <team>` with a press-twice confirm, photographed at 120x40 with `--keys "ctrl+comma,j...,enter"`: `sign out  hackclub · enter again  ⏎` and `sign out of hackclub? enter again, esc cancels` on the status line (364) |
| 10.16 | diagnostics | `diag_open` | `draw_diagnostics` | `diagnostics` | photographed at 80x20 and 180x50 from `fixtures/diagnostics.jsonl`: 10 rows, labels aligned, `esc closes` last, no defect |
| 10.18 | quick switcher | `switching` | `draw_switch` | - | the same screen as the 8.2 row: it was specified in 8.2 before it had a section of its own, and 10.18 is that section |
| 10.19 | file picker | `picking`, `pick_entries` | `draw_pick` | `upload` | photographed at 100x20: the path line, folders first, `enter attaches` |
| 10.20 | channel browser | `browse_open`, `browse_asked` | `draw_browse` | `browse`, `join` | the same screen as the 8.7 row, which has the photograph and the 100x20 and 40x20 runs |
| 10.17 | channel info | `info_open`, `members_open` | `draw_channel_info` | `channel_info`, `members`, `kick`, `invite` | the member list is photographed at 80x20 from `fake_members.jsonl` with `--keys "tab,I"`: ` members · 3`, three rows (ids, because that fixture carries no `people` reply), `m closes the list · esc closes`; `j` on the last row asks the sidecar for the next page when it gave a cursor, and the page is added to the list (340); the end of a paged list says `more members · j loads them` (341). the info rows are photographed at 100x30 from `fixtures/perf_200.jsonl` with `--answers fixtures/answers.jsonl --keys "tab,I"`: a box titled `channel`, ten rows (channel, kind, members 42, topic, purpose, pins, bookmarks, archived, private) and `m members · esc closes` last; `tab,I,m` adds `members · 5` and five rows above `m closes the list · esc closes` (354). Until review-log 354 this row read `asking the sidecar`, because `--fake` answered nothing after startup; `channel_info_reply_fills_the_pane` and `the_channel_info_pane_draws_its_rows` still hold the rows |
| 7.3 | confirmations | `mark_armed`, `deleting`, `leave_armed`, `kick_armed`, `archive_armed` | the pane that asked | - | built and held by tests, **not photographed**: press-twice with no y/n dialog (24 dec), and each arm has one - `mark_armed` (3391), `leave_armed` (3804), `kick_armed` (2263), `archive_armed` (2339), `deleting` (3984). photographed at 100x30 from `fixtures/perf_200.jsonl` with `--keys "ctrl+b,x"`: `leave #pxl? x again to confirm, esc cancels` on the status line. The sidebar is `ctrl+b` (8.2), not `tab`, and `esc` from the composer does hand the keyboard to the list - 359 corrects 358 on both points |
| 7.4 | toasts | `toast`, `toast_at` | `draw_status` | - | built (356): one line, right end of the status line, `raised`, three seconds, never more than one - `App::raise_toast` and `toast_live` with `TOAST_SECONDS = 3`. Raised for the results 7.4 names (`copied <text>`, `copied`, `saved to <path>`); errors stay in the status line, as 7.4 says. Photographed at 100x30 with `--toast "copied link"`, and the unread count gives way to it whole, held by `a_toast_covers_the_unread_count_and_then_leaves` |

| 8.7 | pins pane | `pins_open`, `pins_loaded` | `draw_pins` | `pins`, `unpin` | photographed at 80x20 and 180x50 with two pins (`pinned · 2`), and at 100x20 in the loading state |
| 8.7 | bookmarks pane | `bookmarks_open`, `bookmarks_loaded` | `draw_bookmarks` | `bookmarks` | photographed at 80x20 and 180x50 with two bookmarks (`bookmarks · 2`) |
| 8.7 | channel browser | `browse_open`, `browse_asked` | `draw_browse` | `browse`, `join` | photographed at 100x20 and 40x20 with three channels (`channels · 3`, `join` on every row) |
| 8.7 | drafts pane | `drafts_open`, `drafts`, `drafts_wanted` | `draw_drafts` | `drafts` | photographed at 100x30 from `fixtures/perf_200.jsonl` with `--answers fixtures/answers.jsonl --keys "tab,D"`: `drafts · 2` and two named rows, footer `⏎ open · j/k move · esc close` (355). The rows come from the cloud drafts reply, so this shows the pane draws an answer, not that a live session returns one - handover item 6 stays open for the live half |
| 8.2 | quick switcher | the jump line on `Ctrl+K` | `draw_switch` | - | photographed at 100x20: `jump to:` and the channels it offers |
| 10.16 | help | `help_open`, `help_page` | `draw_help` | - | photographed at 100x20: `keys · page 1 of 5`, the groups and their keys |
| 10.7 | file picker | `picking`, `pick_dir`, `pick_entries` | `draw_picker` | `upload` | photographed at 80x20 and 180x50: the directory, its entries and the key line |
| - | the frame | - | `draw_main` | - | the container: header, list and composer. Not a surface of its own; every pane above draws inside it |

## What the sidecar answers and the client never asks

73 commands are wired on the sidecar side. 26 of them are never sent by this client, counted on
26 dec by pulling every `case` label out of `sidecar/ipc.go` and grepping all of `crates/` for it -
the grep has to cover the binary crate as well as `oblak-tui`, because the send mapping lives
there. They are not all gaps - most are surfaces v1 does not have - so here they are sorted by
that.

Needed, and missing:

| command | what it would give | where it is written down |
| --- | --- | --- |
| `prefs`, `prefs_get`, `prefs_set`, `set_pref` | the notification rows in settings doing something | 10.14. the one command family left that the spec asks for and the client does not send; it needs a live session to learn Slack's own pref names |
| `notify_settings_get`, `notify_settings_set` | the same surface from the other side | 10.14. the sidecar exposes both shapes; which one Slack honours is a live question |
| people picker | starting a DM with somebody who is not on screen | 10.9. `open_dm` is sent (182), but only from a person card you can already see |
| `login` | signing in | roadmap. it is a process the client spawns, not a command it sends |

Done since the first count, so they are off this list: `mark_read` (176), `history` (177),
`open_dm` (182), `pin` and `unpin` (10.12), `follow_thread` (184), `leave` (190) and
`set_status` (185).

Not for v1, and why: `archive_channel`, `create_channel`, `rename_channel`, `set_topic`,
`invite`, `kick`, `members`, `channel_info`, `usergroups` are admin and membership surfaces
the spec puts out of scope (3.2). `search_files` is file search, which 10.8 does not ask for.
`own_profile` is only needed by a settings screen that shows the signed-in person, which
settings does not. `connect_all` and `disconnect` belong to a session manager the spec does
not have. `login` is a process the client spawns, not a command it sends (roadmap).
`upload_begin`/`upload_commit`/`upload_cancel`/`upload_finish` are the chunked upload path that
`upload` and `send` already cover in one call. `channels_page` is the browser's next page, which
the client gets from `browse` with a cursor. `subscribe_thread` is `follow_thread`'s older
shape, and `follow_thread` is the one wired.

## What a fixture can photograph

`--fake` applies its lines at startup and then presses the keys, and no sidecar answers
afterwards. So a pane whose key clears the answer it already holds can only ever be
photographed saying `loading`: `person`, `reactions` and the workspace browser clear
`*_asked` on the key (keymap.rs 125, 141, 1614, 1673), and `pins`, `bookmarks` and
`activity` clear `*_loaded` (1541, 1575, 1593). Pins and bookmarks keep their rows and
still draw them, so their photos are real; the other four are not photographable this
way and belong in `docs/live-session-handover.md`. `opening_the_person_pane_asks_again`
pins the person case: the key asks and the card in hand is not the answer.

## How to keep this true

The three greps that produced it, and that will catch drift: the state fields are
`pub [a-z_]+: (bool|Option<)` in `app.rs`, the surfaces are `fn draw_` in `ui.rs`, and the
commands are `case "..."` in `sidecar/ipc.go` counted against `"..."` in `crates/`. A screen
added without a row here is the same class of drift as a key without a test (review-log 161).
