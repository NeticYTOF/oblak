# option 1: opus's UI onto tonight's backend

the plan for putting the interface on `backend/sessions` in front of the sidecar on `backend/audits`,
without touching the sidecar's names. it is a mapping and a list of what the interface stops asking
for, not the work itself.

**the ground rule: the interface changes, the backend does not.** every rename below is one line in
the Rust half. the backend keeps its names because 230 Go tests, `docs/protocol.md`,
`docs/audits.md` and the demo workspace all say them, and renaming them would put every one of those
out of date to save a match arm in Rust.

the two vocabularies were read out of the two branches: sessions' `sidecar/ipc.go` dispatch and
audits' `sidecar/commands.go` table. every name sessions' interface can send is one of the first
column.

## 1. same name, same meaning: nothing to do

`hello`, `session`, `connect`, `sidebar`, `history`, `send`, `edit`, `delete`, `react`, `unreact`,
`mark_read`, `pin`, `unpin`, `pins`, `bookmarks`, `reactions`, `files`, `thread`, `join`, `leave`,
`invite`, `kick`, `set_topic`, `set_status`, `set_presence`, `snooze`, `typing`, `person`,
`directory`, `search`, `emoji`, `channels`, `activity`, `channel_info`, `usergroups`, `permalink`,
`open_dm`, `save_file`, `upload`.

**38 of them are answered today, and this is the bulk of the port: it is free.** thirty-five are
entries in the sidecar's command map; `hello`, `session` and `connect` are answered by the client
itself (client.go:154-158) rather than by the map, so an ask for them still gets an answer. the
thirty-ninth name in the list, `channels`, is not a command on either side: it is `directory` with a
kind, and it is in the renames below. the count is read off `sidecar/commands.go` rather than
counted by hand, which is how it said 39 in one place and 42 in another.

one caveat worth checking first, because it is cheap: `history` takes `channel_id`, `before` or
`around`, and `limit` on both sides, but audits clamps `limit` to 50 by default and 200 at the most
(`TestPageCap`), so an interface that asks for 300 gets 200 and must not assume otherwise.

## 2. a different name for the same thing: one line in the UI

> measured on the merged tree 1 Jan: the sidecar answers both name sets, so these rows are not work that is owed. see "measured on the merged tree" at the foot of this page. four of the targets below are not commands the switch answers.

| opus's UI asks | tonight's backend calls it | note |
| --- | --- | --- |
| `conversation_open` | `open_dm`, or `history` | sessions has both this and `open_dm`, so one of them is opening a channel rather than a DM. check which before renaming |
| `people` | `directory` | audits' `directory` takes `kind`; `kind: "people"` is the same page |
| `members` | `directory` | `kind: "members"` with a `channel_id` |
| `channels_page` | `directory` | audits pages with `cursor`; the sidebar list itself is `sidebar` |
| `follow_thread` | `subscribe_thread` | same handler, two names, one of them has to go |
| `create_channel` | `create` | |
| `rename_channel` | `rename` | |
| `archive_channel` | `archive` | |
| `search_files` | `search` | audits' `search` takes `kind: "files"` |
| `save_thumb` | `thumb` | audits returns rgb rows to paint; sessions' name suggests a file on disk. check which the painter wants |
| `own_profile` | `person` | `person` with our own user id |
| `notify_settings_get` | `notify` | audits' `notify` both sets and reports the channel's level |
| `unsnooze` | `snooze` | audits' `snooze` with `minutes: 0` ends it (`dnd.endSnooze`) |

**13 renames.** each is one string in the Rust half and nothing else.

## 3. what the interface stops asking for

these have no equivalent, and pretending otherwise is how a port grows a second backend. each one
becomes a card or a status line that says the feature is not in this build, which is what
`docs/audits.md` already does for huddles, canvases and apps.

| asks for | why it goes |
| --- | --- |
| `upload_begin`, `upload_commit`, `upload_finish`, `upload_cancel` | audits' `upload` takes a path and does ticket, bytes and complete in one command. the chunked path was sessions' own design; a cancelled upload is a command that does not come back rather than one that is withdrawn |
| ~~`drafts`, `save_draft`, `delete_draft`~~ | these stay, and the row is struck rather than deleted: the backend gained them on 1 Jan (`drafts`, `save_draft`, `edit_draft`, `delete_draft`), so the interface's asks now have an answer. `App.drafts` is still the copy that survives a crash |
| `workspaces`, `connect_all` | audits' sidecar keeps other workspaces quiet (`quiet.go`) and has no command to list or connect them; the interface shows one workspace |
| `presence`, `dnd` | presence arrives on the socket and `person` carries it; there is no separate command to ask |
| `diagnostics` | there is no diagnostics surface on this backend |
| `mark_all_read` | audits has `mark_read` per channel; a bulk one is new backend work, not a rename |
| `prefs`, `prefs_get`, `set_pref`, `prefs_set` | audits splits this into `notify`, `set_keywords`, `mute` and `star`. the prefs screen narrows to those four, or it waits for a new command |
| `logout`, `login` | audits' `login` is a subcommand of the binary, not a line on the protocol. signing in from the interface needs a new command before the sign-in card can work |
| `upload_finish` | same as the split upload above |

**nine groups.** the interface loses a drafts screen, a workspaces switcher, a diagnostics card, a
prefs page in its present shape, and signing in from inside the client. those are the real cost of
option 1, and they are features, not renames.

## 4. what tonight's backend has that the interface never asks for

free to leave alone, and free to use later: `saved`/`unsave`, `threads`, `mark_unread`,
`mark_thread`, `slash`, `schedule`/`scheduled`/`unschedule`, `forward`, `remind`/`reminders`/
`finish_reminder`, `move`, `create_section`/`delete_section`, `close_dm`, `add_bookmark`/
`remove_bookmark`, `set_profile`, `set_purpose`, `mute`, `set_keywords`, `star`, `channels`,
`commands`.

## 5. the order the work goes in

1. **the 38 that already match.** change nothing, run the interface against the demo sidecar
   (`oblak demo`), and find out what breaks. it will be the reply shapes, not the names: audits'
   `thumb` answers rgb rows, `directory` answers `users` plus `next_cursor`, `history` answers
   `messages` plus `has_more`.
2. **the 13 renames.** one commit, mechanical, and each one is provable by the demo answering.
3. **the eight that go.** one commit that deletes the ask sites and puts a card where the screen was.
   nothing here should touch the sidecar.
4. **only then**, if he wants them: `mark_all_read`, a `login` command, and a prefs command. those
   are backend work with tests, and they belong in the same queue as everything else the sidecar
   owes.

## 6. what this plan assumes, and what would break it

- it assumes the interface's ask sites are a subset of what sessions' sidecar dispatches. they are,
  by construction: the interface was written against that sidecar.
- it assumes the two sides agree on the *shape* of a reply where the names agree. that is the one
  assumption not yet tested, and step 1 is where it gets tested. if a reply's shape differs, the fix
  is in the interface's deserialiser, not in the backend.
- it does not assume anything about opus's theme, which is already on main (`e249738`) and which the
  interface carries. nothing in this plan touches `palette.rs`, `theme.rs` or a single colour.

## 7. what is not decided here

whether option 1 is the right option at all. `docs/merge-plan.md` says what choosing it costs: the
1,626 commits on `backend/sessions` stop being the trunk, and the sidecar they were written against
stops being the one that ships. this page only says how, if that is the choice.

## three commands nothing in the interface asks for

Checked by taking every command name in the map and looking for it in the Rust half: 70 of the 73
appear there and three do not. `draft` (one draft by id - the interface asks for the list and reads
it), `reactions` (the message carries its own `reactions` field, so nothing asks for them again), and
`statuses` (specified below and not drawn yet). The first two are backend answers with no caller and
that is fine; the third is the one with work left.

## a card for statuses, for whoever draws it

The command exists and nothing in the interface asks for it. What the card needs to know, and no
more:

- it asks `statuses{}` and gets `{"statuses": [{user_id, name, display_name, status_emoji,
  status_text}], "count": n}`. The list is already sorted by `name`, so the card draws it in order
  and does not sort again.
- a row shows the display name, falling back to the handle, then the emoji and the words. **No
  expiry and no "until"**: the bridge gives the emoji and the words and nothing about time, so a
  card that implies "back at 3pm" would be inventing the one thing a person would plan around.
- an empty list says "nobody has one set". That is a fact about the workspace, not a failure, and
  it must not look like the screen that failed to load.
- a `user_upsert` for somebody in the list means ask again rather than patch the row: the event
  carries the profile, and the presence and ordering in the answer come from the session.
- somebody who has a status and is no longer in the workspace does not appear, because the command
  skips deleted people. The card does not need to filter.

That is the contract. The layout, the keys and the empty state's wording are Opus's.




## measured on the merged tree, 1 January

this sidecar dispatches a command in three places: the `commands` map in `commands.go`, a switch on the request name in `client.go`, and another in `queue.go`. a `case` label anywhere else is not dispatch - `commands.go:606` has `case "members"` inside `directory`'s kind switch, and reading that as a handler is how two earlier drafts of this section got it wrong.

Dispatch answers 82 names: 73 in the map and 10 in the two name switches.

`everyCommand`, the hand-written list in `sidecar/commandreply_test.go`, carries 73. 39 of the map's names are in the list, so 34 names the sidecar answers are missing from it:

add_bookmark, archive, close_dm, commands, create, create_section, delete_section, draft, edit_draft, finish_reminder, forward, mark_thread, mark_unread, move, mute, notify, remind, reminders, remove_bookmark, rename, save, saved, schedule, scheduled, set_keywords, set_profile, set_purpose, slash, star, statuses, threads, thumb, unsave, unschedule.

And 28 names in the list are dispatched nowhere:

archive_channel, channels, channels_page, conversation_open, create_channel, diagnostics, disconnect, dnd, follow_thread, mark_all_read, members, notify_settings_get, notify_settings_set, own_profile, people, prefs, prefs_get, prefs_set, rename_channel, save_thumb, search_files, set_pref, unsnooze, upload_begin, upload_cancel, upload_commit, upload_finish, workspaces.

That second group is the thirteen renames and the eight removals in one list, and it is why both were work rather than tidying. `conversation_open`, `people`, `members`, `follow_thread`, `unsnooze`, `create_channel`, `rename_channel`, `archive_channel`, `save_thumb` and the four `upload_*` names go out into nothing on this sidecar: the socket takes them, finds no handler, and answers an error the TUI shows as a status line. A rename fixes that, and a removal fixes it for the ones nobody wants. The renames are in on `merge/sessions-option1`; the removals are not, because a command the TUI no longer offers is a card that has to say so, and cards are not mine to draw.

Two tests lean on `everyCommand`: every command answers exactly one reply, and every command has a verdict in `backend-gaps.md`. Neither describes this sidecar, because 34 names it answers are not in the list and 28 names in the list are not commands. Both tests pass while covering the wrong surface, which is the failure the list's own comment names: adding a command without adding it to the list is the one-line miss the test cannot see. It has happened 34 times one way and 28 the other.

Fixing the list is a test change, so it waits for 4am. It is the first thing in the window after the build.

What is still owed on the reply side: `directory` answers `{"users": [...], "next_cursor": "..."}` and this TUI reads `data["people"]`. The ask now says `directory`, so the ask lands; the decode still looks for the old key and draws an empty card rather than a wrong one. That is the next piece of work, in `apply.rs`.
## every apply read against its handler, 1 January night

Thirty `apply_*` functions live in `apply.rs`, sixteen of them take the reply value. Each one's `.get("x")` keys were compared against two sets: the keys its handler returns in its `obj{...}` literals, and the 219 `json:"..."` tags the sidecar's wire structs carry, so that a row-level key is not reported as missing merely because it lives on a struct rather than in the literal. The dispatch used is the `commands` map plus `client.go`'s six.

Five functions were flagged and one of them is real.

**`activity` is wrong.** It reads `unread_channels`, `mentions`, `threads`, `channels`, `stale`, `channel_name`, `last_ts`, `muted`, `root_ts`, `channel_id` and `last_read`. The handler answers `{"found": [...], "why": {"<ts>": "replied" | "mentioned you" | "<@U> reacted :name:">}}`. `found` is the messages the feed named and `why` is the reason per message. None of the keys the decoder wants exists, so the Activity card draws empty on this sidecar rather than wrong - the same quiet failure as `directory` before its fallback, one screen further along.

**`directory` was wrong and is fixed**: `users` first, `people` as the fallback.

**`connect_all` and `diagnostics` are dead decoders, not wrong ones.** Neither name is dispatched anywhere in the sidecar, so their `apply_*` functions can never run. They are left in place with this note rather than deleted, because removing a decoder is a UI decision and either command may come back.

The other twenty-five agree with their handlers.

The limit of the check, said plainly: it compares key names. It cannot see a key that exists on the wrong struct, and it cannot see a value of the wrong type under a right name. `activity` is the case it can prove; the rest are unproven but not contradicted.
## activity: what the card wants and the answer does not carry

The handler in `sidecar/commands.go` answers `activity` with `{"found": [...], "why": {"<ts>": "replied" | "mentioned you" | "<@U> reacted :name:">}}`. `found` is the messages the feed named, read one at a time through `each`, and `why` is the reason for each, keyed by the message's ts.

The card was written against a different answer: `channels[]` with `channel_id`, `mentions`, `muted`, `last_read`; `threads[]` with `channel_id`, `root_ts`, `channel_name`, `last_ts`; and `stale`, `unread_channels`, `mentions` at the top. Not one of those keys exists in what this sidecar sends, so the card drew empty.

The decode now folds `found` onto its channels: one row per channel, the newest ts as `last_ts`, and a mention count that counts only the reasons that are exactly `mentioned you`. A reaction is a reason but it is not a mention, and the reason strings are the sidecar's own words, so this reads its vocabulary rather than inventing one.

These fields the card draws and the answer does not carry. They are left at their empty value rather than filled with something plausible:

- `channel_name` - the messages carry the channel id, not its name. Filling it means a second request per row.
- `muted` - nothing in the answer says whether the channel is muted.
- `last_read` - the read cursor is not in the answer, so the card cannot say how much is unread below the newest message.
- `root_ts` - a thread reply arrives with the reason `replied` and no root, so a thread row cannot be built from it. Every row is `Unread` for that reason, and that is a card decision rather than a decode one.
- `stale` - the answer has no staleness flag; the sidecar caches the answer for its own screen window and says nothing about it.
- `unread_channels` and `mentions` in the header - these were Slack's counts, and the feed answer carries no counts at all. The header has no source on this sidecar until the handler starts sending one.

Two ways out, both of them someone else's call: the handler grows the counts and the names, which is a sidecar change, or the card draws a list of messages with a reason each, which is a card change. This page exists so that choice is made rather than assumed.
## activity: the decision, and what was built

The two ways out at the foot of the section above were a choice, and the choice is made: the sidecar is ours, so the handler grows rather than the card shrinking.

`activity` now answers all of it:

- `channels[]`, one row per channel the feed named, with `channel_id`, `channel_name`, `mentions`, `muted`, `last_read` and `last_ts`. The name, the mute and the read cursor come from one `conversations.info` per channel, and a failure there leaves that column empty rather than losing the screen, because a name is not worth the list.
- `threads[]`, one row per reply the feed named, with `channel_id`, `channel_name`, `root_ts` and `last_ts`. The root is the message's own `thread_ts`, which the message store already carried; nothing new is asked for.
- `mentions` and `unread_channels`, counted from the page of the feed that was read. Said out loud in the code, because the feed asks for 25 items and Slack counts the whole workspace: these are counts of what is on screen, not of what exists.
- `stale`, which is no longer empty. The answer is held for the screen's minute, and a copy served from that hold now carries `stale: true` while the stored answer keeps saying what it said when it was made.
- `found` and `why` are still in the answer. They are the evidence the fold was made from, and a card that wants to draw messages with a reason each can read them without a second request.

The TUI reads the channels path as the primary one and the fold over `found` stays as the fallback, so a reply of either shape draws.