# one session, in order, so nothing needs a second one

He gives this one session. Every item below is a keystroke and a thing to look at, in the
order that needs no backtracking: the readings first (they want an idle client), then the
panes, then the things that change something on Slack last. Anything that turns out to need
a second look gets written down as such rather than guessed at.

Start from `oblak-instinct` with a release build:

```
cargo build --release
```

## 1. sign in - his command, not the client's

```
oblak-sidecar.exe login
```

Then start the client. **Look at**: the header says `oblak · <his name>` and the team name on
the right; the sidebar lists channels with unread counts. If the header says `connecting`,
stop - nothing below means anything.

## 2. the numbers that need a live client

With the client idle on one channel, in another terminal:

```
powershell -NoProfile -Command "$p = Get-Process oblak; [math]::Round($p.WorkingSet64/1MB,1)"
powershell -NoProfile -Command "$p = Get-Process oblak-sidecar; [math]::Round($p.WorkingSet64/1MB,1)"
```

**Write down** both numbers. The budget is 40 MiB for the UI and 70 MiB for both. These are
the two readings `docs/performance.md` could not take.

## 3. switching, cached and cold

Open a channel, then another, then back to the first. **Look at**: the second visit to a
channel is instant and does not flash empty. If it flashes, the page cache is not being used
and `perf_switch_cached` would fail - say so, with the two channel names.

## 4. the activity pane with rows in it

Press `A`. **Look at**: rows for the unread channels, a count in the header, and no
`loading`. This is item 4 of the handover note and has never been seen with rows.

## 5. the mention modifier, by search

Press `ctrl+f`, type `has:mention`, press enter. **Look at**: whether the results are the
messages the Slack client itself shows under Mentions. Then try `<@` followed by his own
user id, and Slack's own mention search. **Write down** which of the three matched, and the
count each returned - a modifier that returns everything is not the one. This is the whole of
handover item 2, and it needs no code change to answer.

## 6. the files kind of search

`ctrl+f`, type a word a file name has, press `tab` until the line says `files`, press enter.
**Look at**: file names and sizes, the header count agreeing with the rows, and enter on a
row saving the file and saying where. Handover item 5.

## 7. drafts

Press `D`. **Look at**: whether it lists cloud drafts (write one in Slack on another machine
first if it is empty) or says there are none - both are answers, `drafts · ?` is not. Handover
item 6.

## 8. paging back

Open a busy channel, press `tab` to put the keys in the message list, then hold `k` until the
cursor reaches the top. **Look at**: `loading older messages` on the status line, then older
messages appearing above, and `beginning of the channel` when there is nothing older. If it
never says either, paging is not firing.

## 9. channel info and its member list

Press `tab` then `I`. **Look at**: name, kind, members, topic, purpose, pins, bookmarks for
the channel on screen. Then `m`: the member list, names not ids. Then `j`/`k` to move, `a`
for the invite picker (does it leave out people already in the channel?), `esc` twice.

## 10. rename, archive, create - the ones that change Slack

Only now, because these touch the workspace everyone sees.

- `E`: the prompt opens seeded with the channel's name. Add a `-test` suffix, press enter,
  **look at** the sidebar and header both showing the new name, then rename it back.
- `X` twice: the first press says `archive #channel? X again`; **do not** press it twice on a
  channel people use. Use a scratch channel, and note whether it disappears from the sidebar.
- `ctrl+n`: a new channel called `oblak-test`, enter, **look at** it appearing in the sidebar.

## 11. an upload, and what a failure looks like

`ctrl+o`, pick a small file, enter. **Look at**: `⇡ name N%` on the composer line, then the
message with the file. Then try a large one and cancel or let it fail: **look at** whether
the upload line clears or sticks - a stuck line is the state `review-log 299` fixed for
reconnects, and this is the same line without one.

## 12. connect every workspace

`ctrl+,` to settings, walk to the workspaces row, enter to open the picker, then `a`.
**Look at**: the picker's footer saying `a connects all`, and after it, each workspace's
state. This is the newest wiring and the least exercised.

## 13. what to write down

For each item: what you pressed, what you saw, and the one sentence you would say to someone
else about it. Anything that showed nothing gets its own line - "no rows" and "no answer" are
different findings and the difference is what the next pass needs.

## 14. the notification names, through `--ask`

The client never sends `prefs`, so the settings list has no notification rows to look at. The
client can now ask one command and print the reply, which is what this step needs. With the
team id from `oblak-sidecar.exe status`:

```
target\release\oblak.exe --ask prefs --args "{\"team_id\":\"<team id>\"}"
```

**Write down**: every `name` the answer carries, exactly as spelled, and each one's current
value. Those names are the whole of handover item 1 - a notification row is only drawn for a
name that came back, and a guessed name draws nothing.

**Then prove a write reads back**:

```
target\release\oblak.exe --ask set_pref --args "{\"team_id\":\"<team id>\",\"name\":\"<one of them>\",\"value\":\"<the other value>\"}"
target\release\oblak.exe --ask prefs --args "{\"team_id\":\"<team id>\"}"
```

The second call must show the value you just set. A setting that writes without reading back
is a setting nobody has confirmed. **Change it back afterwards.**

## 15. sign out, and proof that it is absent

The sidecar had no `logout` arm when this step was written, and it was shown rather than
asserted - done on 26 dec, before any sign-in, with a real sidecar and no workspace:

```
target\debug\oblak.exe --ask logout --args "{}" --sidecar sidecar-live.exe
{"kind":"reply","id":3,"ok":false,"error":{"code":"unknown_cmd","message":"no such command","fatal":false}}
```

`unknown_cmd` is the evidence that handover item 3 is a build item, and it needs no login to
collect. The same run, for the record, answered `session` with `{"sessions":[]}`, `prefs` with
`no_such_workspace`, and `diagnostics` with `{"connected":false,"protocol":1,"state":"idle"}` -
so a first session can compare what it sees against those before it is signed in at all.

The arm exists since review-log 333 (`logout{team_id}` forgets one workspace: close, then delete
the record), so the command above answers `{"forgotten": ...}` now and this step has changed meaning:
what is left is the **key** and the **confirm**, and the thing to check in a session is that the
stored record is gone afterwards and `session` no longer lists it.

**Still worth doing in the session**, because it is the same command against a real workspace:

```
target\release\oblak.exe --ask logout --args "{\"team_id\":\"<team id>\"}"
```

**Write down**: the refusal, word for word. `unknown command` (or whatever the sidecar says
for an arm that does not exist) is the evidence that handover item 3 is a build item. If it
answers with anything that looks like success, stop and say so - the client is not the only
thing that has to change.

Do **not** run `oblak-sidecar.exe logout <team id>` unless you want that workspace gone: it
forgets the session, and nothing in the client can bring it back.

## what a signed-out sidecar says, measured

Run on 26 dec against a freshly built sidecar with no workspace at all, one `--ask` per command
(`--args "{}"`, absolute `--sidecar` path). This is the baseline a first session compares against:
if a command answers with data before it is signed in, something is wrong.

| command | answer |
|---|---|
| `hello` | `ok`, `{"protocol":1,"sidecar":"0.1.0"}` |
| `session` | `ok`, `{"sessions":[],"unreadable":0}` - `unreadable` counts records on disk that would not open |
| `workspaces` | `ok`, `{"workspaces":[],"unreadable":0}` - the picker's list plus the count of records that would not open |
| `diagnostics` | `ok`, `{"connected":false,"protocol":1,"socket":false,"state":"idle","team_id":""}` - and `session_record` says `ok`, `missing` or `unreadable` (added 26 dec, review-log 330) |

Every other read-only command answers `no_such_workspace` - `sidebar`, `history`, `thread`,
`person`, `search`, `pins`, `bookmarks`, `directory`, `members`, `drafts`, `emoji`, `presence`,
`channels`, `activity`, `channel_info`, `usergroups`, `prefs`, `own_profile`, `permalink`, `files`,
`search_files`, `reactions` - and two answer `bad_args` because their own arguments are missing
before the workspace matters: `conversation_open` (`missing argument`) and `people`
(`user_ids must be a list of at most 50 ids`). `logout` answers `unknown_cmd`.

None of them answers with data it does not have, which is the point of the table: a first session
that sees a populated `sidebar` before signing in is looking at a bug, not a cache.

The three commands that would touch a session, run the same way with a team id that does not exist:

| command | answer |
|---|---|
| `connect` `{"team_id":"T-NOT-A-TEAM"}` | `no_such_workspace` - a clean refusal, no crash, and `session` still answers afterwards |
| `connect_all` `{}` | `ok`, `{"connected":[],"failed":{},"unreadable":0}` - `unreadable` counts records that would not open |
| `disconnect` `{"team_id":"T-NOT-A-TEAM"}` | `no_such_workspace` - it refuses an id nobody is connected to (fixed 26 dec, review-log 327) |

`disconnect` takes the team id and closes only that workspace; with no team id it closes every
workspace, which is what the command meant before it took an id. It used to ignore the id and close
everything, and to answer `accepted` for an id nobody was connected to - both fixed on 26 dec
(review-log 327), and both were the kind of cheerful answer that hides a wrong argument.

## what this checklist deliberately does not do

- Sign out as a keystroke: step 15 shows why there is none to give.
- A notification row on screen: step 14 collects the names; drawing the rows from them is
  code that comes after, not something a session can do.
