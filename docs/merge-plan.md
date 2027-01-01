# merging the three branches: what is actually there

written on paper, before any of it is run, because the window should execute a list and not make
thirty judgements at five in the morning. every number here came out of git, and the commands that
produce them are named so anybody can check a row without trusting this page.

## the numbers

- `main` is `e249738`, 31 dec 21:05, "opus's theme work, committed as it stood on 31 dec".
- `backend/audits` is main plus **262 commits**, and **behind main by 0**. main is an ancestor of it.
  the number moves every time work lands, so the gate reads it rather than trusting this line:
  `git rev-list --count main..HEAD`, and `git merge-base --is-ancestor main HEAD` for the second.
- `backend/sessions` is **1,626 commits ahead of main and 7 behind**. main is not an ancestor of it.
- both branches left `0e29468` on 24 dec, three hours apart: sessions at 18:36, audits at 21:32.
- sessions stopped on 29 dec 15:49. audits is live.

**so `#2` is a fast-forward.** `git merge --ff-only backend/audits` on main has no conflicts, no
resolution and no judgement: the commits land and the tree is audits'. that is the whole of #2.

**`#3` is the only real merge in the set**, and it is the one this page is about. `#1` targets
sessions and is untouched - and it is worth knowing that its branch is not *based* on sessions:
`git merge-base --is-ancestor origin/theme/koi-port origin/backend/sessions` exits 1, so retargeting
it would be a second real merge with its own conflicts, not a fast-forward.
sessions and is untouched.

## why it is not a 30-file merge

`git merge-tree --write-tree origin/backend/sessions origin/backend/audits` reports 30 paths.
the command is the number. it read 31 for part of 1 jan, because `sidecar/presence_test.go` existed on
both branches and was a conflict whichever way it was resolved. the file on this branch is now
`sidecar/presence_store_test.go`, named for what it holds, and the list is back to 30. the
count is right and the shape it suggests is wrong, because the two branches are not two attempts at
the same files. they are two whole clients.

they are not all the same kind of conflict either, and the kinds need different hands: **4 modify/delete**
(the four files this branch does not have: window.rs, palette.rs, boot.rs, cache.go), **2 add/add**
(sidecar/reconnect_test.go and sidecar/session_test.go - a file each branch wrote on its own, where the answer is to keep one side whole
rather than to merge hunks), and **24 content** conflicts. `git merge-tree` prints the kind in the CONFLICT line,
so the count is read rather than assumed.

the two add/add files, resolved by reading both sides rather than by picking one:

- **`sidecar/reconnect_test.go`**: ours is one test - a reconnect says the counts on screen are stale
  (`stale{sidebar}`). theirs is two - a socket drop reconnects, and the socket stops when the session is
  dead. different questions and both worth holding. **keep both**: theirs stays at that name, ours moves
  to `sidecar/reconnect_stale_test.go`.
- **`sidecar/session_test.go`**: ours is the store - nine tests over one record per workspace, the
  record not being the token in the clear, no temporary file left behind, one unreadable record not
  hiding the others. theirs is the path and the connect - four tests over the session directory, a
  record that will not open, and a traversal id being refused. **keep both**: ours stays, and the four
  move to `sidecar/session_local_test.go`. the two "unreadable record" tests ask different things -
  ours that the others still load, theirs that it is counted - so neither is redundant.

checked before writing this: none of their six test function names exists among our 266, so landing both
files cannot put two functions of the same name in the package.

**two sidecars that speak different vocabularies.** the command names each side dispatches:

- both have: `sidebar`, `history`, `thread`, `send`, `edit`, `delete`, `react`, `pin`, `pins`,
  `bookmarks`, `join`, `leave`, `invite`, `kick`, `open_dm`, `search`, `files`, `typing`, `upload`,
  `save_file`, `person`, `directory`, `channel_info`, `permalink`, `usergroups`, `reactions`,
  `set_status`, `set_presence`, `snooze`, `emoji`, `activity`, `channels`, `unreact`, `set_topic`.
- sessions only: `conversation_open`, `people`, `workspaces`, `upload_begin`, `upload_commit`,
  `upload_finish`, `upload_cancel`, `save_thumb`, `follow_thread`, `members`, `drafts`, `save_draft`,
  `delete_draft`, `create_channel`, `rename_channel`, `connect_all`, `presence`, `dnd`,
  `channels_page`, `diagnostics`, `mark_all_read`, `unsnooze`, `prefs`, `set_pref`, `own_profile`,
  `search_files`, `archive_channel`, `disconnect`, `logout`, `login`.
- audits only: `unsave`, `saved`, `mark_unread`, `mark_thread`, `threads`, `create`, `rename`,
  `set_purpose`, `archive`, `mute`, `notify`, `set_keywords`, `star`, `move`, `create_section`,
  `delete_section`, `close_dm`, `add_bookmark`, `remove_bookmark`, `set_profile`, `remind`,
  `reminders`, `finish_reminder`, `thumb`, `slash`, `schedule`, `scheduled`, `unschedule`,
  `forward`, `commands`, `sections`.

**two source sets that are disjoint where it matters.** sessions has `cache.go`, `log.go`,
`notify.go`, `runtime.go`, `sessions.go`, `rss_other.go`, `rss_windows.go`, and none of `client.go`,
`commands.go`, `demo.go`, `files.go`, `live.go`, `queue.go`, `quiet.go`, `wire.go`. audits has
exactly the other way round. `serve` has a different signature on each side: two arguments on
sessions, three on audits (`serve(r io.Reader, c *conn, k *client)`).

**two UIs.** sessions: `imgcache`, `mrkdwn`, `palette`, `preview`, `rss`, `ui_state`, `window`.
audits: `icons`, `looks`, `markup`, `motion`, `paint`, `scenery`, `theme`, `ui/` as four modules.

a merged tree therefore carries two sidecars, two UIs, and a Rust half that can drive neither
sidecar of the other branch, because the command names differ by about twenty. resolving thirty
files hunk by hunk cannot fix that: the resolution has to be one lineage, whole, and then whatever
the other side has that is worth keeping gets ported by hand.

## the four modify/deletes, not two

| path | sessions | audits | resolution if main keeps audits |
| --- | --- | --- | --- |
| `crates/oblak-store/src/window.rs` | modified, +182/-10 | deleted in `2cf857b` | stays deleted. the commit that deleted it says nothing ever called the store |
| `crates/oblak-tui/src/palette.rs` | modified, +373/-12 | deleted in `bef456c` | stays deleted. audits' theme is `theme.rs`, which sessions does not have |
| `crates/oblak/src/boot.rs` | modified, +8/-5 | deleted in `bef456c` | stays deleted. audits' `main.rs` does not call it |
| `sidecar/cache.go` | modified, +258/-22 | deleted in `6d99bc5` | stays deleted. audits' sidecar caches in `quiet.go` and `queue.go` |

the earlier note to him said two. it is four, and the reason each stays deleted is the same: audits
deleted the file because the thing it did moved somewhere else, and the somewhere else is in the
tree.

## the thirty paths

verdicts are by lineage, plus the one fact that decides each row. "audits" means the merged tree
takes audits' version of the path; the sessions column then says what does not come across.

| path | sessions changed | audits changed | resolution |
| --- | --- | --- | --- |
| `.gitignore` | adds `sidecar/*.jsonl` | removes it | audits: `sidecar/test.jsonl` is a committed fixture there |
| `Cargo.lock` | +193/-1 | +260/-9 | neither. regenerate from the merged `Cargo.toml`s, never hand-merge |
| `README.md` | +92/-15 | +73/-12 | audits: it describes audits' tree |
| `crates/oblak-store/src/lib.rs` | +55/-4, adds `Store`, `UiState`, `window` | +23/-72, message types only | audits |
| `crates/oblak-store/src/message.rs` | +66 | +155/-7 | audits |
| `crates/oblak-tui/src/app.rs` | +2873/-9 | +1130/-40 | audits |
| `crates/oblak-tui/src/apply.rs` | +4667/-154 | +1559/-127 | audits |
| `crates/oblak-tui/src/fixture.rs` | +83/-13 | +11/-59 | audits |
| `crates/oblak-tui/src/keymap.rs` | +8058/-58 | +933/-102 | audits |
| `crates/oblak-tui/src/lib.rs` | six modules, sessions' | eight modules, audits' | audits: its module list is the files that exist |
| `crates/oblak-tui/src/text.rs` | +88/-4 | +27/-6 | audits |
| `crates/oblak-tui/src/ui.rs` | +11765/-182 | +344/-318 | audits |
| `crates/oblak/src/ipc.rs` | +379/-23 | +140/-39 | audits |
| `crates/oblak/src/main.rs` | +3649/-24 | +366/-51 | audits |
| `docs/architecture.md` | downloads to `%LOCALAPPDATA%\oblak\files` on explicit save; logs behind `OBLAK_LOG` | `~/Downloads` by default (`files.go:148`); logs rotated and capped | audits: `files.go` exists only there, and the page must describe the tree |
| `docs/memory.md` | +65/-10 | +54/-21 | audits |
| `docs/protocol.md` | sessions' command table | audits' command table | audits: the page must describe the sidecar that ships |
| `docs/ui-spec.md` | +532/-45 | +251/-205 | audits: it is the spec audited on 1 jan |
| `sidecar/api.go` | +1825/-16 | +40/-35 | audits |
| `sidecar/api_test.go` | +57/-2 | +5/-5 | audits |
| `sidecar/ipc.go` | +829/-35, `serve(r, c)` | +73/-31, `serve(r, c, k)` | audits |
| `sidecar/main.go` | two-argument serve | `demo` subcommand, `hello` frame | audits |
| `sidecar/socket.go` | +60/-7 | +71/-9 | audits |
| `sidecar/session.go` | +87/-8 | +12/-2 | audits: the comment names `docs/backend.md` 5, which exists |
| `sidecar/reconnect_test.go` | added, 103 lines | added, 38 lines | audits: its rig is the one in the tree |
| `sidecar/session_test.go` | added, 96 lines | added, 192 lines | audits |

that is 26 content and add/add paths plus the four above: thirty.

## what does not come across, and is the real cost

by the command list, choosing audits drops these features outright: a split upload protocol
(`upload_begin`, `upload_commit`, `upload_cancel`), drafts, the people and workspaces lists,
`diagnostics`, `mark_all_read`, the prefs surface, `own_profile`, `search_files`, and a `login`
and `logout` command in the sidecar. by the file list it drops sessions' 109 test files, against
audits' 25, and the whole of opus's UI.

none of that is recoverable by resolving a file. it is ported or it is lost.

## what the window should do

1. `#2` first, and as a fast-forward: on main, `git merge --ff-only backend/audits`. no
   conflicts, no judgement, 202 commits. this is the only merge in the set that is safe at 04:00.
2. `#3` only if he has chosen sessions over audits. then the merge is the other direction and this
   page is the wrong page: main takes sessions' tree and audits' 202 commits are the ones at risk.
3. `#1` untouched.
4. if either merge is attempted, `Cargo.lock` is regenerated and never resolved by hand, and
   `git merge --abort` is the answer to any doubt.

## what only he can decide

- **main is audits.** its sidecar, its UI, opus's theme as it stood on 31 dec. sessions' 1,626
  commits stay off main and opus's UI never lands.
- **main is sessions.** opus's UI and sessions' sidecar, and audits' sidecar, its 25 test files,
  the fixes of 1 jan and tonight's twelve commits do not land. the sidecar work would be redone
  against a sidecar that stopped on 29 dec.
- **a third way, and it is a project, not a window:** main is audits now, and sessions' UI is
  ported deliberately later, which needs an adapter for about twenty command names and a UI that
  knows audits' shapes.

this page does not choose. it says the choice exists, with the numbers, so the window is not the
place where it gets made by accident.

## the 24 content paths, one decision each

The rule behind the table, because twenty-four separate judgements at four in the morning is how a merge
becomes an improvisation: **`sidecar/` and `docs/` resolve to this branch**, because the sidecar is one
client and this one is live - merging hunks from two sidecars produces a file that compiles and lies about
which backend it is. **`crates/` resolves to sessions**, because that is option 1 of `docs/adapter-plan.md`:
their interface, on this backend, with the thirteen renames and eight removals applied afterwards. Build
files are regenerated, not resolved.

Where both sides changed the same function, the whole file goes to one side rather than the hunks being
stitched. That is true of every `sidecar/` file below and it is the point: `api.go`, `ipc.go`, `socket.go`
and `session.go` are each one design, and half of one design plus half of another is the failure mode this
table exists to prevent.

| path | take | why |
| --- | --- | --- |
| `.gitignore` | ours | this branch lists what this tree builds; check theirs for a path it needs before closing |
| `Cargo.lock` | regenerate | never hand-resolved: take either side, run cargo to regenerate, commit the result |
| `README.md` | ours | it describes this tree, and this tree is what lands first |
| `crates/oblak-store/src/lib.rs` | sessions | the interface and its store are theirs; the adapter plan then applies the renames and removals |
| `crates/oblak-store/src/message.rs` | sessions | the interface and its store are theirs; the adapter plan then applies the renames and removals |
| `crates/oblak-tui/src/app.rs` | sessions | the interface and its store are theirs; the adapter plan then applies the renames and removals |
| `crates/oblak-tui/src/apply.rs` | sessions | the interface and its store are theirs; the adapter plan then applies the renames and removals |
| `crates/oblak-tui/src/fixture.rs` | sessions | the interface and its store are theirs; the adapter plan then applies the renames and removals |
| `crates/oblak-tui/src/keymap.rs` | sessions | the interface and its store are theirs; the adapter plan then applies the renames and removals |
| `crates/oblak-tui/src/lib.rs` | sessions | the interface and its store are theirs; the adapter plan then applies the renames and removals |
| `crates/oblak-tui/src/text.rs` | sessions | the interface and its store are theirs; the adapter plan then applies the renames and removals |
| `crates/oblak-tui/src/ui.rs` | sessions | the interface and its store are theirs; the adapter plan then applies the renames and removals |
| `crates/oblak/src/ipc.rs` | sessions | the interface and its store are theirs; the adapter plan then applies the renames and removals |
| `crates/oblak/src/main.rs` | sessions | the interface and its store are theirs; the adapter plan then applies the renames and removals |
| `docs/architecture.md` | ours | the page describes this tree; where it describes their design the page says so |
| `docs/memory.md` | ours | the page describes this tree; where it describes their design the page says so |
| `docs/protocol.md` | ours | the page describes this tree; where it describes their design the page says so |
| `docs/ui-spec.md` | ours | the page describes this tree; where it describes their design the page says so |
| `sidecar/api.go` | ours | the sidecar is one client and this one is live; merging hunks from two sidecars makes a hybrid that compiles and lies |
| `sidecar/api_test.go` | ours | the sidecar is one client and this one is live; merging hunks from two sidecars makes a hybrid that compiles and lies |
| `sidecar/ipc.go` | ours | the sidecar is one client and this one is live; merging hunks from two sidecars makes a hybrid that compiles and lies |
| `sidecar/main.go` | ours | the sidecar is one client and this one is live; merging hunks from two sidecars makes a hybrid that compiles and lies |
| `sidecar/session.go` | ours | the sidecar is one client and this one is live; merging hunks from two sidecars makes a hybrid that compiles and lies |
| `sidecar/socket.go` | ours | the sidecar is one client and this one is live; merging hunks from two sidecars makes a hybrid that compiles and lies |

Two notes that are not decisions but checks before the merge is called done: `Cargo.lock` is regenerated by
running the build, never hand-edited; and `.gitignore` is worth reading on both sides once, because a path
their tree ignores and ours does not turns into a committed artefact that nobody notices for a week.

## the 4 modify/delete paths

Each of these is a file this branch deleted and sessions modified, so the merge has to say whether it comes
back. The same rule decides all four, and the interesting thing is that it splits them three ways against
one: three are under `crates/`, which is theirs, and one is under `sidecar/`, which is ours.

| path | what happens | why |
| --- | --- | --- |
| `crates/oblak-store/src/window.rs` | comes back as sessions has it | their store's window module; their interface and store land together |
| `crates/oblak-tui/src/palette.rs` | comes back as sessions has it | their palette; taking their `lib.rs` and `ui.rs` without it is a tree that does not name its own modules |
| `crates/oblak/src/boot.rs` | comes back as sessions has it | their boot path, and their `main.rs` calls it |
| `sidecar/cache.go` | stays deleted | this branch's sidecar keeps one cache - the users map in `client.go` - and nothing in it refers to this file |

The check that makes the first three safe is the same one as the add/add files: taking a `crates/` file from
sessions only works if the other `crates/` files taken from sessions are the ones that reference it, and they
are, because the whole subtree goes one way. The check for the fourth is that nothing in this branch's
sidecar names anything `cache.go` defined - it was deleted in `6d99bc5`, the commit that wrote the whole
client surface, and a grep for its symbols across `sidecar/` finds nothing.

## the merge-artifact sweep, 1 January night

The class of thing a merge creates and a compiler finds first: a name declared twice, a file nothing declares, an import left over from the side that lost.

**Found, and fixed.**

- **Four wire types declared twice in package main.** `wireMessage`, `wireReaction`, `wireFile` and `wireDraft` each existed in both `wire.go` and `runtime.go`. That is a redeclaration error before anything else in the tree is read. The copies were not identical: `wire.go`'s message carried `ChannelID`, `BotName`, `Broadcast` and `ClientID`; `runtime.go`'s carried `UserName`, `LatestReply`, `Subtype`, `Blocks`, `Cards`, `Deleted` and `Permalink`, and `drafts.go` was reading `Updated` from the runtime copy. So the definition is the union, and `runtime.go`'s four copies are gone. One name had to be chosen rather than merged: both copies had a field for `is_system`, called `IsSystem` in one and `System` in the other, and two fields with one tag is legal and silently wrong - the later field wins and the other is always zero. `IsSystem` is the name, and the three uses of `System` moved to it.
- **`rss_windows.go` had no build tag** while `rss_other.go` says `//go:build !windows`, so on Windows both compiled and `rssKB` was declared twice. Windows is the platform this runs on. Tagged.
- **Thirteen files in `oblak-tui/src` that `lib.rs` never declared**: `backdrop`, `cards`, `cloud`, `complete`, `draft`, `emoji`, `icons`, `looks`, `markup`, `motion`, `paint`, `theme`, `when`. Eleven of them are reached by `crate::cards`, `crate::theme`, `crate::paint` and the rest, so this was not dead code: an undeclared module has no path to resolve, and the crate could not compile. Declared.

**Dismissed, and why.**

- `sidecar/live.go` importing `math/rand/v2` looked unused to a check that takes the last path segment as the package name. The package is `rand`. Not a finding.
- `protect` and `unprotect` appear in both `session_crypto_other.go` and `session_crypto_windows.go`, and `rssKB` in `rss_other.go` and `rss_windows.go`. Those pairs are build-tagged and mutually exclusive - except the Windows one, which is the finding above.

**The limit.** This is a static sweep: it sees declarations, not types. It cannot see a call that no longer matches its signature, a field renamed on one side, or a trait implemented for the wrong type. The compiler finds those first and this page does not pretend to.
## the path sweep, one level down: seven types the merge lost

Every `crate::` path in `oblak-tui` was resolved against the module that should hold it, and every grouped `use crate::x::{...}` against the declarations in that module's file. 831 paths, 7 unresolved.

The check was proved before it was believed: given a body that declares `Real` and `made`, it finds both and flags `Nonesuch`, which is not there. It also produced one false positive worth naming - `looks::hex` is `pub(crate) const fn hex`, which the first version of the pattern missed because of the `const` before `fn`.

The seven real ones:

- `crate::app::View`, `Ask`, `At`, `Due`, `Effect`, `OverlayKind`, `SignIn`, imported by `cards.rs` line 7 and, for `At`, `Due` and `OverlayKind`, by `complete.rs` line 5.
- None of the seven is declared anywhere in the crate: not in `app.rs`, not in `ui.rs`, not under another name that the pattern would miss.

That is the merge rule coming apart at the seams. The content decision for `crates/` was "take one side", but `app.rs` is not that side: the two files asking for these types came from the side whose `app.rs` had them, and the `app.rs` in the tree is the other one. So this is not a rename or a decode - it is seven types that existed on one branch and were resolved away.

They are UI types, and the UI is not mine to invent. The honest options, for whoever draws it: take `app.rs` from the other side and lose whatever this one added, or port the seven types across and reconcile them with what `app.rs` has now. The second is the one that keeps both halves, and it needs someone who knows what `View`, `Ask`, `Due` and `OverlayKind` were meant to be rather than someone guessing at their shape.
## the field sweep: ten fields the merge lost

Every `app.FIELD` read in `oblak-tui` was resolved against the 206 fields and 124 methods the current `App` declares. 3549 reads, 11 names unresolved.

One was a false positive worth naming, because it is the kind that makes a sweep look wrong: `app.slack` in `cards.rs` is the string `https://app.slack.com/client/...` inside a `format!`, not a field.

The ten real ones, each a field of `9df865d`'s `App` with the type it had there:

| Field | Type |
|---|---|
| `commands` | `Vec<(String, String)>` |
| `complete` | `Option<Complete>` |
| `live` | `bool` |
| `motion` | `Motion` |
| `outbox` | `Vec<Ask>` |
| `overlay` | `Option<Overlay>` |
| `people` | `HashMap<String, Person>` |
| `reply_draft` | `Draft` |
| `theme` | `Theme` |
| `thread` | `Option<String>` |

Nine of the ten types they name already exist in the tree - `Complete`, `Motion`, `Person`, `Draft` and `Theme` are declared here, `Ask` is one of the seven ported tonight. Only `Overlay` is missing, and it is in `9df865d`'s `app.rs` where the rest came from.

So this half is small and it is not free: ten fields on a struct that has a constructor somewhere means ten initialisers, and that is where the next pass starts. The compiler will name each one it wants; this page says which ten they are so the names are not a surprise at 4am.