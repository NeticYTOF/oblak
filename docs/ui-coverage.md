# What is on screen, and what is behind it

Every surface the spec names, what draws it, what it sends, and where it stands. Read out of
the tree - grep the state field, the draw function, the command name - rather than out of the
spec's own list, because the spec is a wish and this is a record. "read" means checked by
reading during the compiler pause: none of it has been run since.

## The screens, 10.1 to 10.16

| spec | surface | state | drawn by | sends | where it stands |
| --- | --- | --- | --- | --- | --- |
| 10.1 | first run, no workspace | (derived: `team_id` empty) | `draw_first_run` | - | read; `2cd4e03`, uncompiled |
| 10.1 | workspace picker | `ws_open` | `draw_workspaces` | `workspaces`, `switch` | read; `0c9204a` |
| 10.1 | login | - | - | - | **missing**: nothing spawns `oblak-sidecar.exe login` yet, roadmap |
| 10.2 | rail, sidebar, header | rows, `sidebar_wanted` | `draw_rail`, `draw_sidebar`, `draw_header` | `sidebar`, `channels`, `presence` | read |
| 10.3 | conversation | messages, `open_channel` | `draw_messages` | `conversation_open` | read; **no older pages** (review-log 171) |
| 10.4 | thread pane | `thread_open`, `thread_root` | `draw_thread` | `thread` | read |
| 10.5 | composer | draft, `completing`, `editing` | `draw_composer` | `send`, `typing`, `upload`, `edit`, `save_draft` | read |
| 10.6 | emoji picker | `picking` | `draw_picker` | - | read; **no custom emoji**: the `emoji` command is never sent, so only the built-in table exists |
| 10.7 | files, attachments, images | message files, `expanded`, `last_saved` | inside `draw_messages` | `save_file`, `save_thumb` | read; previews `989bdf8`, save-to setting 154 |
| 10.8 | search | `searching`, `search_open`, hits, `search_page` | inside `draw_header`/`draw_messages`/`draw_composer` | `search` | read; paging present (`SearchPage`) |
| 10.9 | people, profiles, presence | `person`, `person_open` | `draw_person` | `person`, `directory`, `people` | read |
| 10.10 | DMs and group DMs | `RowKind::Dm`, `GroupDm` | `draw_sidebar` | - | rows draw; **no way to open one**: `open_dm` is never sent |
| 10.11 | activity | `activity_open`, `activity_stale` | `draw_activity` | `activity` | read |
| 10.12 | message actions | `editing`, `deleting`, `reacting`, `reactions_open` | `draw_react`, `draw_reactions` | `edit`, `delete`, `react`, `unreact`, `permalink` | read; **no pin, no follow, no leave** (below) |
| 10.13 | presence and typing | `dnd_on`, `typing`, `typing_at` | header, composer | `set_presence`, `dnd`, `typing` | read |
| 10.14 | notifications | settings rows | `draw_settings` | - | **rows are inert**: `prefs` and `set_pref` are never sent |
| 10.15 | settings | `ui` (11 rows) | `draw_settings` | - | read; rows persist in `ui_state` (145-155). no status row: `set_status` never sent |
| 10.16 | diagnostics | `diag_open` | `draw_diagnostics` | `diagnostics` | read |
| 7.3 | confirmations | `mark_armed`, `deleting` | the pane that asked | - | read |
| 7.4 | toasts | `status` only | `draw_status` | - | **status line only**, no stack; the spec's toast list is not built |

## What the sidecar answers and the client never asks

64 commands are wired on the sidecar side. 25 of them are never sent by this client. They are
not all gaps - most are surfaces v1 does not have - so here they are sorted by that.

Needed, and missing:

| command | what it would give | where it is written down |
| --- | --- | --- |
| `mark_read` | the badge clearing when a channel is read | review-log 168 |
| `history` | older pages above the first one | review-log 171. the only occurrence in the tree is a protocol test, so the client truly never sends it |
| `open_dm` | opening a DM from a person's profile | 10.9. done in 182; the people picker for starting a DM with somebody who is not on screen is still missing |
| `pin`, `unpin` | pinning a message and taking it back (`pins` lists them) | 10.12. both were missing; a grep for `case "x"` counted only the first label on `case "pin", "unpin"`, so the coverage list said one command where there were two |
| `follow_thread` | following a thread so its replies reach activity | 10.11 |
| `leave` | leaving a channel | 8.3. done in 190 |
| `prefs`, `set_pref` | the notification rows doing something | 10.14 |
| `set_status` | a status row in settings | 10.15 |

Not for v1, and why: `archive_channel`, `create_channel`, `rename_channel`, `set_topic`,
`invite`, `kick`, `members`, `channel_info`, `usergroups` are admin and membership surfaces
the spec puts out of scope (3.2). `search_files` is file search, which 10.8 does not ask for.
`own_profile` is only needed by a settings screen that shows the signed-in person, which
settings does not. `connect_all` and `disconnect` belong to a session manager the spec does
not have. `login` is a process the client spawns, not a command it sends (roadmap). and
`upload_begin`/`upload_commit`/`upload_cancel` are the chunked upload path that `upload` and
`send` already cover in one call.

## How to keep this true

The three greps that produced it, and that will catch drift: the state fields are
`pub [a-z_]+: (bool|Option<)` in `app.rs`, the surfaces are `fn draw_` in `ui.rs`, and the
commands are `case "..."` in `sidecar/ipc.go` counted against `"..."` in `crates/`. A screen
added without a row here is the same class of drift as a key without a test (review-log 161).
