# branches nothing can reach

2 jan, after the merge. The reply dispatcher (`apply.rs:1352-1490`) is a chain of `else if` guards on
the keys a reply carries, and the event handler (`apply.rs:1492` onwards) is a `match` on the event
name. Both were written against two runtimes. This page says which arms the live one can never reach,
and what to do with each.

Method: every guard's keys were listed, then looked for as a `"key":` literal in the sidecar's non-test
files. Where a key exists only in `runtime.go`, `sessions.go` or `notify.go` it belongs to the manager,
which is never constructed (`docs/manager-deletion.md`). Where it exists nowhere, the arm was written
for a shape that no longer exists at all.

**Nothing here has been deleted.** The verdicts are recommendations, and the one thing they all have in
common is that a reader should not mistake any of these for a working feature.

## the reply chain

| guard | handler | who answers it | verdict |
| --- | --- | --- | --- |
| `path` | `apply_saved` (inline) | `save_file`, `thumb` (`files.go:174`) | **alive** |
| `replies` | `apply_thread` | `thread` | **alive** |
| `query` + `files` | `apply_file_search` | nothing: `query` appears only in `runtime.go` | **delete** - the branch below it (`files` alone) is the one a search actually lands in, and the comment at `apply.rs:1413` already says `query` cannot tell the two apart |
| `results` | `apply_search` | `search` | **alive** |
| `workspaces` | `apply_workspaces` | `workspaces` | **alive** |
| `members` + `channel_id` + `next_cursor` | `apply_members` | `directory{kind:"members"}` | **alive** |
| `purpose` + `members` + `name` | `apply_channel_info` | `channel_info` | **alive** |
| `sidecar` + `protocol` | `apply_diagnostics` | `diagnostics` (`commands.go:1940`) | **alive**, though the pane is not drawn |
| `snooze` / `snooze_remaining` | `apply_dnd` | `dnd` (`commands.go:1845`) | **alive** |
| `prefs` | `apply_prefs` | nothing live: `prefs_get` is a manager method, and the only other `prefs` is the demo | **grow a source** - the settings rows that need Slack's own preferences have no command to ask |
| `presence` | `apply_own_presence` | `presence` (`commands.go:1875`) | **alive** |
| `reactions` + `ts` | `apply_reactions_detail` | `reactions` | **alive** |
| `permalink` | inline copy | `permalink` | **alive** |
| `files` + `page`/`pages` | `apply_files` | `files` | **alive** |
| `files` alone | `apply_file_search` | `search{kind:"files"}` | **alive** |
| `next_cursor` + `channels` | `apply_browse` | `directory{kind:"channels"}` | **alive** |
| `marked` | `apply_mark_all_read` | `mark_all_read` (`commands.go:1932`) | **alive**, unasked by the client |
| `forgotten` | `apply_forgotten` | nothing: the key appears in no file in the tree | **delete** |
| `emoji` | `apply_emoji` | `emoji` | **alive** |
| `unread_channels` | `apply_activity` | `activity` | **alive** |
| `drafts` | `apply_cloud_drafts` | `drafts` | **alive** |
| `next_cursor` + `users`/`people` | `apply_directory` | `directory{kind:"users"}` | **alive** |
| `connected` array + `failed` | `apply_connect_all` | nothing live: `connectAll` is a manager method (`runtime.go:2515`) | **keep, with a comment** - it is the decoder for the command the workspace picker needs, and deleting it would make that port bigger |
| `usergroups` | `apply_usergroups` | `usergroups` | **alive** |
| `people` | `apply_people` | nothing live: `people` appears only in the manager and the demo | **delete**, or grow a command that answers it |
| `display_name` + `id` | `apply_person` | `person` | **alive** |
| `bookmarks`, `pins` | `apply_bookmarks`, `apply_pins` | `bookmarks`, `pins` | **alive** |
| `sessions` | `apply_sessions` | `session` | **alive** |
| `sections` | `apply_sidebar` | `sidebar` | **alive** |
| `channel` | `apply_open` | **alive, and not what it looks like**: `changed()` (`commands.go:1461-1474`) answers `{channel}`, so `join`, `open_dm`, `create` and `invite` all land here. It sets the header and has no page; the page arrives as a separate `history` reply. The comment at `apply.rs:1481` still describes the manager's shape, where the page came in the same answer | **keep, comment corrected** |
| `messages` | `apply_history` | `history` | **alive** |

## the event arms

| arm | who emits it | verdict |
| --- | --- | --- |
| `thread_upsert` | `runtime.go:2221` only | **keep, with a comment**: the follow table moves into the workspace runtime as its own commit (`docs/manager-deletion.md` step 4), and this arm is what the move fills |
| `presence_changed`, `presence` | `live.go:232`, `client.go` | **alive** |
| `login` | `client.go:270` | **alive**, and it carries only prose (see `docs/first-run-trace.md`) |
| `error` | `live.go` has none yet | **keep, with a comment**: the workspace has no recover at all, so nothing can emit it until step 6 of the deletion plan |
| `rate_limited` | `sessions.go:337`, `:353` only | **delete or grow**: the workspace's `api` does not report a rate limit as an event, so this arm can never fire |
| `user_upsert` | `client.go:383`, `commands.go:479` | **alive** |
| `members_changed` | `runtime.go:2950`, `:2969` only | **keep, with a comment**: the two commands that would emit it are named in the deletion plan |
| `read_state_changed` | `commands.go:1931` | **alive** |
| `channel_upsert` | `live.go:327` | **alive** |
| `read` | `live.go:244` | **alive** |
| `channel_gone` | `live.go:250` | **alive** |
| `pinned` | `live.go:264` | **alive** |
| `snooze` | `live.go:242` | **alive** |
| `stale` -> `sidebar`, `emoji` | `live.go:203`, `:266`, `:269`, `:272`, `:275` | **alive, both of them** - this is the pair most likely to be guessed wrong, because the word "stale" reads like a leftover. The workspace emits `sidebar` four times and `emoji` once |
| `elsewhere` | `quiet.go:112` | **alive** |
| `notify` | `notify.go:377` only | **grow a source, and it is on the port list**: the workspace has no notifier, so a mention in a channel you are not looking at raises nothing, and the arm sits there reading as working. It belongs beside `thread_upsert`, `members_changed` and `error` in `docs/manager-deletion.md` - a bell wired to a source that does not exist is the same fault as a comment claiming a command is gone |
| `session`, `hello` | `client.go`, `main.go`, `live.go` | **alive** |
| `message_new`, `message_changed`, `message_deleted` | `live.go:289-320` through a variable | **alive** |
| `typing_start` | `live.go:223` | **alive** |

## what this changes

Six arms are dead today: three replies (`query`+`files`, `forgotten`, `people`) and three events
(`rate_limited`, `notify`, and `thread_upsert`/`members_changed`/`error` which are waiting on ports
rather than on nothing). Four more are alive but read as if they were not: `apply_open` (a header-only
open), `mark_all_read` (a decoder for a command the client never sends), `stale` (both arms fire), and
`apply_connect_all` (waiting on `connectAll`).

The rule that comes out of it: an arm is not dead because its name reads like history; it is dead when
no file in the live runtime writes the key. That is one grep, and it is worth running before anybody
deletes a decoder that a planned port will need.

