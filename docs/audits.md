# what was checked on this branch, and what this tree does not have

Every number and every test name in these pages is a claim about the code. This page is the record of the
checks that tie them to the tree in front of you, so a bound that moves or a test that is renamed shows up as a
mismatch rather than as a page that still reads well. Run on 31 dec against this branch.

## The bounds that hold here, with the line that holds them

| the page says | the constant | where |
|---|---|---|
| 200 messages per channel, 2000 hard cap | `DEFAULT_CAP = 200`, `HARD_CAP = 2000` | `crates/oblak-store/src/window.rs`, test `test_window_cap_keeps_the_newest_and_drops_the_oldest` |
| event queue 4096 frames | `QUEUE_DEPTH = 4096` | `crates/oblak/src/ipc.rs:12` |
| frame limit 8 MiB both directions | `maxLineBytes`, `maxResponseBytes` | `sidecar/ipc.go:17`, `sidecar/api.go:21`; both are now held by `sidecar/ipc_test.go` (the frame over the limit refused, the frame at it written) and `sidecar/files_test.go` (a response over `maxResponseBytes` refused) |
| history page 200 maximum | the request's `limit` is clamped to 200 | `sidecar/api_test.go:105` asserts the clamp |
| uploads 1 GiB, thumbnails 6 MiB, 4096 a side | `maxUpload = 1 << 30`, `maxThumbBytes = 6 << 20`, `maxThumbSide = 4096` | `sidecar/files.go:27-31`; held by `sidecar/files_test.go`, the upload refusals and the picture tests |
| the boot commands, and nothing else | `BOOT` | test `test_boot_commands`, `crates/oblak-tui/src/apply.rs:1285` (this row used to name `crates/oblak/src/apply.rs`, which is not a path in this tree) |

The one claim no constant can hold is the heap reading - that is a measurement from a run, and it stays a
measurement.

## What the pages describe that this tree does not have

This branch is main: the client as it stood on 24 dec, plus the theme work. The pages were written for a tree
that has grown for another week, and four of their bounds name modules that are not here at all:

| the page says | needs | in this tree |
|---|---|---|
| 32 MiB of decoded image bytes, LRU | an image cache module | absent - there is no `imgcache` here |
| 4 channels x 200 messages cached, 2000 users, 500 channel ids | the sidecar's fixed-size caches | absent - there is no `sidecar/cache.go` here |
| dedupe across re-delivered frames, 512 keys | the notifier | absent - there is no `sidecar/notify.go` here |
| the socket's own 1024-frame queue | the socket's frame queue | absent - there is no `sidecar/sessions.go` here |

The same gap in the store: `roadmap.md`'s Tier 0 gives it five surfaces - channels, users, messages, window, drafts,
`ui_state`. This tree's store is three files (`lib.rs`, `message.rs`, `window.rs`) with no drafts, no `ui_state`, and
no channels or users of its own; those live in the client. Said here so nobody reads the roadmap as a description of
this branch.

`architecture.md` was read the same way and its checkable figures hold: 200 messages a channel with a hard cap of
2000, a frame over 8 MiB refused, Go 1.23, and the session and download paths now corrected above. Its "about 40
endpoints" is consistent with the 33 Slack method names written literally in `commands.go` and `api.go`, the rest
being passed through variables. The two things in it that this tree does not have - the 32 MiB image cache and the
store's drafts and `ui_state` - are the rows above.

Eight test names the pages cite have no function anywhere in this tree either: `test_image_budget`,
`test_no_timers`, `test_no_prefetch`, `test_cache_cap`, `test_page_cap`, `test_queue_overflow`,
`test_sidecar_cache_cap`, and the short form of the window-cap name (now written in full above, in
`memory.md` and in `ui-spec.md` 9.1).

Two of those names are names only, and the behaviour they promise is tested here under other ones:
`memory.md` 2 asks for `test_page_cap` and `test_no_prefetch`; the sidecar's clamp is asserted in `api_test.go`
(a request for 9999 comes back as 200), and the client's "one page per scroll, nothing else" is asserted in
`crates/oblak-tui/src/apply.rs` where the outbox is read back as exactly `["history"]`. So the paging claim holds
here; the names in the page do not.

**What that means, plainly.** A green run on this branch is not the coverage these pages describe. It is this
branch's own suite - which is smaller - plus one new test. The gap is not a mistake to rename away: either the
tests and modules come to this branch, or the pages say which claims are unproven here. That decision belongs to
whoever owns the merge, not to this page.

## The names, checked

- `backend-gaps.md` does not exist on this branch; the page and its 78 `ok` rows live on the branch that added
  them.
- Protocol coverage in both directions: the sidecar's own tests keep `docs/protocol.md` from naming an event or
  command that nothing implements, and `crates/oblak/tests/commands.rs` fails when the client sends a command the
  page never names. Forty-nine commands are sent and every one is named.

## 1. Error codes, done 31 dec

Every code the sidecar can put on the wire, against what the client says for it. The sidecar's own codes here are
`no_session`, `unknown_cmd`, `login_already_open`, `message_not_found`, `bad_args`, `unknown_field`,
`not_a_slack_file`, `file_has_no_download`, `no_files`, `not_a_slack_upload` and `not_a_picture`
(`client.go`, `commands.go`, `files.go`), plus Slack's own codes carried through unchanged.

The client answers with `words()` (`crates/oblak-tui/src/apply.rs:370`), which has a sentence for thirty of them
and two fallbacks: the code with its underscores turned into spaces when there is no message, and Slack's own
message otherwise. **No code reaches a person as silence.** The sidecar codes that take the fallback are
`unknown_cmd`, `bad_args`, `unknown_field`, `no_files`, `not_a_slack_upload` and `not_a_picture`. Three of those
are programmer errors a person cannot cause; the other three are reachable - pressing `o` on a message with no
files says `no files`, and a file that is not a picture says `not a picture`. The worst-reading of them is
`not_a_slack_upload`, which arrives as those four words. That is a wording question for whoever owns the UI, not
a defect this page can fix, and it is written here rather than acted on.

Test: none. `words()` has no test of its own on this branch; the mapping is data, and a table test over every
code the sidecar can emit would hold it. That is the next thing to write here if the mapping is to be kept.

## 2. The paging merge rule, done 31 dec

`memory.md` 2 says a page arriving drops the newest rows and never the row being read. On this branch that rule is
not in the store. `crates/oblak-store/src/window.rs` has `insert_older` (line 58) written for it, and **nothing in
the tree calls it**: the client imports only `DEFAULT_CAP`, `Message` and `Sending` from the store
(`crates/oblak-tui/src/app.rs:11`) and keeps its own `Vec<Message>`. `ChannelWindow` is exercised only by its own
tests here, so its paging path is dead code on this branch.

The rule lives in `fn history()` (`crates/oblak-tui/src/apply.rs:916`), which does two different things:

- a page asked for with `before` goes in message by message in ts order (`insert`, apply.rs:944-946), so older rows
  land before what is held and the row being read is not moved;
- a page with no `before` takes the place of the span it covers: what is held inside that span is dropped and the
  page put back in its place (apply.rs:949-955), so a message deleted during the gap goes, and a page that does not
  meet what is held replaces all of it. Sends still in flight are lifted out before the swap and put back after, so a
  message you sent while a page was arriving is not lost.

Test: `a_page_of_what_was_before_goes_before_and_the_newest_page_takes_away_what_is_gone` (apply.rs:1489) asserts
both halves - an older page adds one row at the front and leaves the rest as it was, and a newest page that omits
one of the last two drops exactly that one. The claim is under test on this branch; nothing new to write for it.

What the claim does not cover: the cap. `DEFAULT_CAP` is 200 (window.rs:10) and it is applied in one place,
`App::open` (app.rs:699-700), when you leave a channel - the list is trimmed to 200 from the front and the rest goes
into `held`, which keeps 8 channels (app.rs:330). Staying in one channel and paging up does not trim `app.messages`.
Whether that is a memory problem is for whoever owns app.rs; it is noted here and not changed, because app.rs is the
UI crate.

## 3. The sidecar's own tests, done 31 dec

Fifteen Go source files under `sidecar/`. Four have a test beside them, and between them 24 test functions:

- `api_test.go` (6): the token and cookie go on the call, a dead session and a rate limit each come back as their
  code, an HTML body is refused rather than parsed, history pages and clamps `limit` to 200, and the base URL is
  worked out from the session.
- `client_test.go` (6): six flows end to end against a fake Slack - nothing works before a session, session and
  sidebar and history, writing and reacting and replying, channels and people and oneself, files both ways, and a
  session that goes nowhere else.
- `quiet_test.go` (8): the other workspace heard without being open, a failed switch leaving nothing open behind it,
  how much is told and which words count, a held-up sidebar saying so, a troubled Slack not being a dead session, a
  quiet socket kept open by our own ping, events going out in the order they are numbered, and what is seen through
  showing what is under it.
- `socket_test.go` (4): the client fingerprint in the socket URL, the frame envelope, frames delivered in order with
  the cookie, and backoff capped.

Eleven have no test at all. By what a test could hold without his account:

| file | functions | what a test could take |
|---|---|---|
| `wire.go` | 21 | the conversions from Slack's JSON to ours: `slackMessage.wire`, `slackAttachment.text`, `blocksText`, `richText`, `system`, and the four `wire()` methods. No network, no account. This is where the tolerant field-by-field decoding rule lives, so it is the cheapest and the most valuable. |
| `commands.go` | 88 | most of it is `func (w *workspace) x(ctx, args)` over the client, and `client_test.go`'s six flows already drive those end to end against a fake Slack. The pure helpers - `said`, `done`, `inOrder`, `level`, `passing`, `listed` - have no test of their own, and they are what a new test should take first. |
| `session.go` | 6 | `loadAllSessions`, `saveSession`, `deleteSession`, `sessionDir`, `sessionPath`: a temp directory and a round trip. Nothing today checks that a session saved comes back or that delete removes it. |
| `session_crypto_windows.go`, `session_crypto_other.go` | 3, 2 | encryption at rest, split by platform, with no test on either side. |
| `ipc.go` | 9 | `conn.put` refuses a frame over `maxLineBytes` (ipc.go:72) and `serve` reads with that buffer (ipc.go:136). The limit is tested on the client side (`test_frame_limit`, `crates/oblak/src/ipc.rs:159`) and not on the sidecar's, so an oversized emit is covered on one side of the wire only. |
| `files.go` | 11 | `maxUpload` and `maxThumbBytes` and the upload path; files going both ways are covered through the fake in `client_test.go`, the two limits are not. |
| `live.go` | 9 | the socket's loop over the client, which `quiet_test.go` drives from the outside. |
| `login.go` | 11 | needs a real sign-in, which stays his to run. The cookie-to-token step could be held if it were split out; as written the file is not testable without an account. |
| `demo.go` | 27 | the demo workspace, which is not the shipped path. |
| `main.go` | 1 | flag parsing. |

Test: none for those eleven, by definition. The one to write first is `wire.go`, because the decoding rule is the
thing most likely to break without a sound, and a fixture from Slack's own documentation costs nothing to hold. The
sidecar's frame limit (`ipc.go:72`) is the second, because it is the one bound with a test on only one side.

## 4. Replies the client parses, done 31 dec

A reply does not carry the name of the command that asked for it. The sidecar answers with `kind: "reply"` and the id
it was asked under (`sidecar/ipc.go:129`), and the client looks that id up in `app.pending` to get back the `Ask` it
sent, then dispatches on `ask.cmd` in `answered()` (`crates/oblak-tui/src/apply.rs:224`). A reply nobody asked for -
the case of a file of lines with no questions in it - is guessed from its shape by `shape()` in the same file
(`sections` means sidebar, `messages` means history, `replies` means thread), and only when no workspace is live.

`answered()` names 32 commands. Everything else falls to `_ => app.fill_card(ask, data)` (apply.rs:367), and
`fill_card` does nothing at all unless the ask carried a card number and that card is still the open one
(`cards.rs:276-277`). Two things happen before the match, whatever the command: the ask's own status line is shown
(`ask.said`), and errors never arrive this way - an error reply goes to `refused()` in `apply_line` regardless of what
was asked.

The client sends at least 57 distinct commands. 28 of them are named in `answered()`. The other 29 are say-and-forget:
each is sent with its status line already written - "archived", "you have left", "saved, and due ...", "unpinned" -
so the payload is dropped on purpose and the person still sees an answer. That is a design, not a gap.

Five are sent by plain `App::ask` with no card and no status line, so their payloads are dropped with nothing put in
their place:

- `mark_read` (apply.rs:1155), `mark_thread` (apply.rs:788, 1040) and `typing` (`complete.rs:393`): the sidecar's
  answer is an empty acknowledgement, and an error would still reach `refused()`. Dropping it loses nothing.
- `login_cancel` (`keymap.rs:154`): the same, and the sign-in state arrives again as `login`, `error` and `elsewhere`
  events.
- `edit` (`complete.rs:407`): the client still drops the reply, but as of 31 dec that is no longer a hole. When
  Slack is not delivering - no socket, or a socket dialled and still waiting for `hello` - the sidecar emits
  `message_changed` for the edited message itself, the shape the socket sends, right after `chat.update` succeeds.
  Once `hello` has arrived it stays silent, because Slack's own frame is coming and two of them would draw the edit
  twice. The reply stays dropped because the event carries the same message and one path for an
  edit is better than two. The narrow case left open: a socket that dies between the check and Slack's frame leaves
  that one edit unseen, which is the old hole, smaller.

Test: none for the mapping. The only test near it is apply.rs:1478, which asserts that the Pinned card asks `pins`.
What would hold this is a list of the commands the client sends, sitting beside `answered()`, and a test that walks it
so a new command with neither an arm nor a card is caught where it is written. That is a change inside the UI crate
and it is not mine to make.

For completeness: the sidecar's table has 66 commands (`sidecar/commands.go:36`). A sweep of literals in the client
named 57 of them, which is a floor - several are passed through variables rather than written at the call. Section 6
settles it: all 66 are reachable, none is left over.

## 5. The login path, done 31 dec

`backend-gaps.md` on the other branch calls the IPC `login` "a gap by design that answers `use_cli`". This tree does
not do that, and `use_cli` appears nowhere in it; the only occurrence on this branch is that sentence in my own note
above.

Here the IPC `login` is a real sign-in. `client.go:141-142` sends it to `k.login()` (`client.go:224-247`), which calls
`runLogin` (`login.go:308`): `startLogin` opens a browser window, four lines go out as `login` events saying that a
window is open, that sso and 2fa happen on Slack's own page, that nothing is typed for him and his own browser profile
is not touched, and that it is waiting. It then polls `capture` every two seconds for up to ten minutes and answers
with the session list on success. It is single-flight - a second ask gets `login_already_open` (client.go:227-231) -
and cancellable through `login_cancel` (client.go:143-147).

So the gap that page names is not in this tree. Either that page describes a tree that grew differently or it is
stale; either way it is not a description of this branch, and it should not be repeated about it. The command was not
run, which is his to do.

Test: `TestNothingWorksBeforeASession` (`client_test.go`) covers the state before a sign-in. Nothing covers `runLogin`
itself, because it needs a real browser and a real account. That is the limit, not an omission.

## 6. Every command, and what reads its answer, done 31 dec

All 66 commands in `sidecar/commands.go:36` are reachable from the UI, and every one of their answers has somewhere
to go. This corrects section 4: the count there was a floor taken from a sweep of literals written at the call, and
the true answer is that nothing is left over.

What a reader can be:

- `answered()` - a named arm in `apply.rs:224`, which reads the payload itself;
- the card it opened - the command is asked from a card (`Do::Ask`, `asked`, `searched`, or `ask_and` on a card), so
  its answer fills that card through `fill_card` (`cards.rs:276`);
- the status line - the ask carried its own words ("archived", "saved, and due ...", "unpinned"), which `answered()`
  shows before the match, and the payload is dropped on purpose;
- nothing - the ask carried neither a card nor words.

| command | what reads its answer |
|---|---|
| `activity` | the card it opened |
| `add_bookmark` | the card it opened |
| `archive` | the card it opened |
| `bookmarks` | the card it opened |
| `channel_info` | `answered()` |
| `close_dm` | the card it opened |
| `commands` | `answered()` |
| `create` | `answered()` |
| `create_section` | `answered()` |
| `delete` | the card it opened |
| `delete_section` | `answered()` |
| `directory` | `answered()` |
| `edit` | nothing; with no socket up, the sidecar says `message_changed` itself |
| `emoji` | `answered()` |
| `files` | the card it opened |
| `finish_reminder` | the card it opened |
| `forward` | `answered()` |
| `history` | `answered()` |
| `invite` | the card it opened |
| `join` | `answered()` |
| `kick` | the card it opened |
| `leave` | the card it opened |
| `mark_read` | nothing |
| `mark_thread` | nothing |
| `mark_unread` | `answered()` |
| `move` | `answered()` |
| `mute` | `answered()` |
| `notify` | `answered()` |
| `open_dm` | `answered()` |
| `permalink` | `answered()` |
| `person` | `answered()` |
| `pin` | the status line |
| `pins` | the card it opened |
| `react` | the status line |
| `remind` | the card it opened |
| `reminders` | the card it opened |
| `remove_bookmark` | the card it opened |
| `rename` | `answered()` |
| `save` | the card it opened |
| `save_file` | `answered()` |
| `saved` | the card it opened |
| `schedule` | the card it opened |
| `scheduled` | the card it opened |
| `search` | the card it opened |
| `send` | `answered()` |
| `set_keywords` | `answered()` |
| `set_presence` | the card it opened |
| `set_profile` | the card it opened |
| `set_purpose` | the card it opened |
| `set_status` | the card it opened |
| `set_topic` | the card it opened |
| `sidebar` | `answered()` |
| `slash` | `answered()` |
| `snooze` | the card it opened |
| `star` | `answered()` |
| `subscribe_thread` | the card it opened |
| `thread` | `answered()` |
| `threads` | the card it opened |
| `thumb` | `answered()` |
| `typing` | nothing |
| `unpin` | the card it opened |
| `unreact` | the status line |
| `unsave` | the card it opened |
| `unschedule` | the card it opened |
| `upload` | the card it opened |
| `usergroups` | `answered()` |

The four with nothing are `edit`, `mark_read`, `mark_thread` and `typing`. Three of them answer with an empty
acknowledgement and an error would still reach `refused()`. `edit` used to be the one that carried something a person
would want - the edited message - and dropped it, so with the socket down an edit showed nothing. Since 31 dec the
sidecar says `message_changed` itself when no socket is up, and the drop costs nothing.

Test: none. A list of commands and the reader each expects, held beside `answered()`, would catch a new command added
with neither an arm nor a card. That is a change inside the UI crate, so it is written down and not made.

## Next, in order

1. ~~**Error codes.**~~ Done above.
2. ~~**The paging merge rule.**~~ Done above.
3. ~~**The sidecar's own tests.**~~ Done above.
4. ~~**Replies the client parses.**~~ Done above.
5. ~~**The login path.**~~ Done above.

Each item ends either with a test named, or with a line here saying there is none and why.

## The next five

All of these are writing, in the sidecar or in a page, none of them in a UI crate.

1. ~~**`sidecar/wire_test.go`.**~~ Written: 24 tests, hand-written Slack fixtures.
2. ~~**`sidecar/ipc_test.go`.**~~ Written: 10 tests, the frame limit and the bad-JSON line.
3. ~~**`sidecar/session_test.go`.**~~ Written: 8 tests, the round trip and one bad record.
4. ~~**`commands.go`'s pure helpers.**~~ Written: 11 tests in `sidecar/commands_test.go`.
5. ~~**A command-to-reader table.**~~ Done in section 6, which also settles the count: all 66 are reachable.

All five are done and written on 31 dec. The four test files - `wire_test.go` (24), `ipc_test.go` (10),
`session_test.go` (8) and `commands_test.go` (11) - are on this branch and have never been run. They parse and are
gofmt clean, which is not the same as compiling; `go test ./...` in `sidecar/` at 04:00 is their first run, and its
output belongs here.

The `words()` table test from item 1 waits: `words()` is in `crates/oblak-tui`, which is the UI crate.

## 7. docs/backend.md against this tree, done 31 dec

The page describes Slack's side rather than ours, so most of it cannot be checked here at all. What could be, and
holds: the call is a form post to `<base><method>` with the token in the body and `Cookie: d=...` (`api.go`); the base
is taken from `auth.test`'s `url` (`api.go:147-157`); `client.userBoot` (`commands.go:169`), `client.counts`
(`api.go:191`) and `users.channelSections.list` (`commands.go:247`) are the calls the page names; the socket is
`wss://wss-primary.slack.com` with `lazy_channels=1` and `gateway_server=<team>-1` (`socket.go:20,35,36`); the read
deadline is 60 seconds and every message, ping and pong resets it (`socket.go:90-103`); and login opens a browser with
`--user-data-dir` and `--remote-debugging-port=0`, reads `Network.getAllCookies` and `localStorage.localConfig_v2`,
and deletes the temporary profile (`login.go:75,76,243,263,84,128`).

Three things did not hold:

- **Where a session is written.** The page says `%LOCALAPPDATA%\oblak\session\<team>.json`. The code uses
  `os.UserConfigDir()` (`session.go:37`), which on windows is `%APPDATA%`, that is `AppData\Roaming`, not
  `AppData\Local`. The page and the file's own header comment both said the wrong one; both are corrected.
- **`chat.scheduleMessage`.** The page calls it "not used in v1". The `schedule` command uses it
  (`commands.go:773`).
- **What login opens.** The page says `https://app.slack.com/`; the code opens `https://app.slack.com/client`
  (`login.go:27`).

The same wrong session path was in two more places, found by following the first one: `backend.md`'s login walkthrough
and `architecture.md`'s table of where state lives. Both corrected. `architecture.md` also said downloaded files go to
`%LOCALAPPDATA%\oblak\files\`; `saveFile` puts them in `~/Downloads` unless a path is asked for (`files.go:148`), so
that row is corrected too. Its next row, logs under `%LOCALAPPDATA%\oblak\log\`, has no writer in this tree at all -
that is recorded here and left alone, because a log folder is a decision rather than a correction.

One number the page does not give and the tree does: our own ping goes out every 24 seconds (`socket.go:109`, two
fifths of the 60 second deadline), which is what keeps a quiet workspace from being taken for a dead one.

Test: none of this is under test - it is a page about a service, and the parts that are ours are cited above.

## The five after those

1. **`sidecar/files_test.go`.** The two size limits - `maxUpload` 1 GiB (`files.go:27`) and `maxThumbBytes` 6 MiB
   (`files.go:28`) - and `api.go`'s `maxResponseBytes` cap on an answer, wherever the check happens before anything is
   sent, so no account is needed. These are the bounds the page lists with no test behind them.
2. **A direct test of the crypto split.** `protect` then `unprotect` gives the plaintext back, the sealed bytes are
   not the plaintext, and an empty input is refused rather than sealed. Today it is only covered through
   `saveSession`.
3. ~~**The rest of `wire.go`.**~~ Written: five more cases in `wire_test.go`, now 29 tests. One thing they pin:
   `wireChannel.Presence` is never filled by the conversion, and `commands.go` fills `Notify` at line 288 and
   `wireUser.Presence` at 722 - so the channel's own presence field has no producer in this tree.
4. ~~**A claim sweep of `docs/backend.md`**~~ Done in section 7, which turned up three wrong claims and two more of
   the same kind in `architecture.md`.
5. ~~**The store's dead paging path.**~~ Decided 31 dec: the client keeps its own `Vec<Message>`, because that list
   is what the UI draws from, so `Window::insert_older` (`window.rs:58`) stays where it is, documented as having no
   caller. Nothing is deleted. Revisit only if the store grows a second consumer.

## 8. What the tests taught the pages, done 31 dec

Written only where a test turned up something the page had wrong.

- `docs/protocol.md` gave three session states: live, reconnecting, expired. The sidecar also sends `connecting`
  (`client.go:218,221`), and never sends `dead` at all - `dead` is the client's own word for a sidecar that has gone
  (`apply.rs:738,1056`). The page now lists the four the sidecar sends, and the audits page says where the fifth comes
  from.
- The same page's example of a `hello` event left out `seq`. `Event` in the protocol crate requires it, with no
  default, so the example as written would not have parsed. Corrected, and `an_event_from_the_sidecar_parses_here`
  now holds the shape.
- `loadAllSessions` reads every `.json` in the session directory and takes the team id from inside the file rather
  than from its name (`session.go:58-90`). A record copied to another name still loads, under its own team. That is not
  a defect; it is worth knowing before anyone reasons from file names.

## The next five, after those

1. ~~**The sidebar's reply shape and the history paging flags.**~~ Already covered, and I wrote this list before
   checking: `TestSessionSidebarAndHistory` (`client_test.go:155-205`) holds the section order, a dm named after its
   person, a group dm named after everybody in it, muted and private and unread, a channel nobody joined left out, and
   history with `limit`, `before` and `around`. Nothing to add.
2. **The card shapes the demo already answers**, through the same rig: `bookmarks.list`, `pins.list`, `files.list`,
   `search.messages`, `reminders.list` and `chat.scheduledMessages.list` (`demo.go:593-1075`). The client's cards read
   those six, and no test goes near them.
3. ~~**`socket.go`'s `send`**~~ The `offline` refusal is written: `TestSayingSomethingWithNoSocketIsOffline`. Sending
   on a live socket still needs one, and is not written.
4. **A claim sweep of `docs/architecture.md` and `docs/roadmap.md`** against this tree, the way `backend.md` was done.
   `architecture.md` has already given up two wrong rows, so the rest of it is worth reading with the same eye.
5. **`demo.go` is left alone on purpose.** It is the fake workspace, not the shipped path, and `client_test.go`'s six
   flows already run through a fake of their own. Written down here so the absence is a decision rather than an
   oversight.

## 9. docs/roadmap.md against this tree, done 31 dec

Read line by line against what is here, the way `backend.md` was.

What the tiers promise on the sidecar's side and this branch has: session and `auth.test` (`session.go`, `api.go`);
unread counts (`client.counts`); the channel list (`client.userBoot`); history; the socket and its message events;
threads, reactions, edits and deletes; search and the channel browser; files saved, uploaded and turned into
thumbnails; read state; person cards, profiles, DMs and group DMs; presence, typing, notifications and do not
disturb; pins, bookmarks, join, leave, create and user groups; custom emoji by name.

What it promises that this branch does not have: the store's channels, users, drafts and `ui_state` (already recorded
above); cloud drafts, which the page itself lists as still open; the diagnostics screen, which is a UI surface and not
this crate's to build; and the workspace picker, which does not exist at all - `login.go:351` saves every workspace it
validates, without asking. That last one was also in `backend.md`, and both pages are corrected.

What holds outright: "the surfaces of all four are built and run against `--demo`" - both binaries take a demo flag
(`sidecar/main.go:48`, `crates/oblak/src/main.rs:45`), and "no tier is done by its own test yet" is still true.

## The next five, again

1. **Every remaining say-and-forget command's form.** `forms_test.go` holds five of them (topic, purpose, leave,
   mark_read, invite). The rest are the same shape and the same risk: mute, notify, star, set_presence, snooze,
   subscribe_thread, save, unsave, schedule, unschedule, set_keywords, set_status, set_profile, kick, archive,
   close_dm, add_bookmark, remove_bookmark, remind, finish_reminder.
2. **The three that go through `changed`** - join, create, rename - which also fetch the channel and emit
   `channel_upsert`, so their test needs a workspace with somewhere for that event to go.
3. **`search`'s arguments**: `query`, `kind` and `page`, and that a page below one is asked for as one.
4. **`api.go`'s `history` arguments**: `limit`, `oldest`, `latest` and `cursor` as the client sends them, which the
   paging test only covers from the client's end.
5. **A pass over `docs/ui-spec.md`** for the claims that are about the protocol rather than the drawing - the fields a
   screen reads - and leave everything that is about how it looks alone.

## 10. docs/ui-spec.md, the commands and fields only, done 31 dec

Only the protocol side of it was read: which commands a screen sends and which fields it reads. Nothing about how
anything looks was touched, and nothing in that document was changed.

Five command names in it are not in this tree's table (`sidecar/commands.go:36`):

- `conversation_open` (ui-spec 584, 658) - opening a channel here is `channel_info`;
- `upload_begin` and `upload_finish` (748, 800) - one `upload` does both: `uploadOne` gets the URL and posts the
  bytes, then `files.completeUploadExternal` finishes it (`commands.go:181-195`);
- `notify_settings_get` and `notify_settings_set` (982) - one `notify` does both (`commands.go:1251`).

Every other command it names is in the table: `mark_read`, `set_presence`, `subscribe_thread`, `snooze`, `save_file`,
`directory`, `history`, `edit`.

`expires_at` (ui-spec 947) is not a field of anything on the wire. The sidecar sends `typing_start` with `channel_id`,
`thread_ts` and `user_id` (`live.go`), and the client keeps its own clock - `TYPING`, six seconds, in `apply.rs`. So a
screen cannot read an expiry; it is local.

## The five after the five

1. **`upload` end to end**, through the demo rig with a real temporary file: the URL is asked for, the bytes are posted
   to the URL that came back, and the reply carries the file's id. The upload path has no test of any kind today.
2. **`save`'s two calls**: `saved.add`, and `saved.update` when Slack says it was already saved.
3. **`schedule`'s whole form**, which is the longest one in `commands.go`.
4. **`move`'s JSON body**: `users.channelSections.channels.bulkUpdate` with an `insert` list and a `remove` list, and
   what it sends when there is no section at all.
5. **`saveFile` refusing a sign-in page**: a `text/html` answer is `errNotAJSON`, not a file written to disk, and half a
   file is removed when the copy fails (`files.go:155-170`).

## The five after that

1. **`justBefore`**, the ts one microsecond under another, which `mark_unread` is built on: the ordinary case, the
   rollover into the second below, and a ts that is not shaped right coming back unchanged.
2. **`clientCounts` and `authTest`**: the fields each reads, through a recording server, so a renamed field in Slack's
   answer is a failing test rather than an unread count that quietly stops moving.
3. ~~**`boot`'s parse of `client.userBoot`.**~~ Already covered by `TestSessionSidebarAndHistory`, which reads the
   sidebar back after a boot: the sections, the conversations, a channel nobody joined left out.
4. **`place`'s refusal** after a thousand files of the same name, which is the one branch of the download path nothing
   reaches today.
5. **`threads`' shape**: the root message with its unread replies, which no test reads.

## The five after that one

1. **`thread`'s shape**: `conversations.replies` turned into a root and its replies, with the count the client draws.
2. **The three writes with no test**: `edit`, `delete` and `forward`, each a form of its own.
3. **`react` and `unreact`**: the name and the timestamp, and that they are two methods.
4. **`pin` and `unpin`**: `pins.add` and `pins.remove`, and which timestamp they carry.
5. **`directory`'s two shapes**: users and channels, with and without a cursor.

## The five after that

1. **`activity`'s shape**: the mentions and reactions it builds, and the order they come back in.
2. **`saved`'s shape**: `saved.list` turned into the list the Later card draws.
3. **The content of `bookmarks` and `pins`**, which today are held only by the key they answer under.
4. **`slash` and `slashList`**: the command form, and the fact that Slack sends the command list as a list on some
   workspaces and a map on others.
5. **The prefs-to-habits mapping**: which preferences decide what is muted, what makes a noise and which words count.

## The five after that

1. **`one`**, the single-message read: `limit=1` and `inclusive=true`, and the empty page that means the message is
   gone. Everything that fetches a saved or mentioned message goes through it.
2. **`each`'s bounds**: six at a time and no more, and a message that cannot be read left out rather than put in as an
   empty row.
3. **`search`'s page echo**: the page the answer says it is, and that a page below one is asked for as one.
4. ~~**A dm whose person nobody has met.**~~ Covered by `TestADirectMessageToSomebodyWeDoNotKnowIsNamedByTheirId`,
   which is exactly that case: the channel is named by the user id until the lookup lands.
5. ~~**A static pass over the test corpus.**~~ Done by grep: every `w.<method>` the tests call exists on the workspace
   (66 names; the only four that do not are `rw.Header`, `rw.Write`, `rw.WriteHeader` and `resp.Close`), and every
   `args` field the tests set is in the struct.

**The corpus stops growing here until the 04:00 window has run it.** 158 tests written in one night, none compiled, is
a bet worth making once; making it twice without a run behind it is not. What is left for the window: the Go suite
first, then main's tree, then this branch's gate.

## 11. The two READMEs, done 31 dec

`docs/README.md` said "four documents" and listed four. The folder holds seven, so the page that tells a reader
where to start never pointed at `memory.md`, `roadmap.md` or this file. Fixed in 49facd0, with a line saying what
this file is for: a claim in another page that this one contradicts is wrong until that page is fixed.

The root `README.md` holds up where it can be checked from here. Every flag it shows is in `main.rs` (`--demo`,
`--fixture`, `--theme`, `--sidecar`, plus `--fake` and `--dump-frame` it does not mention); `oblak translucent`
is real, with `--remove`; drafts are real and survive a restart (`crates/oblak/src/kept.rs`, a test writes a draft
into C2, reloads, and finds it); the crate it names in `cargo run -p oblak` is the crate. Two claims were not
checked: the image cache in its build diagram (there is no such crate; whatever decoding exists lives inside
`oblak-tui`), and "janem's thirteen themes", which needs a count of `app.themes()` rather than a grep.

## 12. `sidecar/live.go` and `sidecar/socket.go`, line by line, done 31 dec

The loop, as written: `keep` dials, publishes the socket under the mutex, runs it, clears it, tells the client
`reconnecting`, waits 1, 2, 4, 8, 16 then 30 seconds with up to half a second of jitter, and goes round again; the
attempt counter resets after a connection has lived a minute. `run` sets a 60 second read deadline, resets it on
every message and on every ping and pong, answers Slack's pings with a pong, and sends its own ping every 24 seconds
from a second goroutine. A send is a `WriteJSON` under the socket's own lock, with a 10 second write deadline.

Three bugs, in the order they would bite. The first two were fixed on 1 Jan, after this page was written - the event
queue in `b6e6e84`, the refused handshake in `5a2e17a` - and the third is still open. What follows is the reading as
it stood, because that is the record of what the bug was; the state machine and the patch that answered them are in
`docs/design-queue-and-session.md`.

1. **A client that stops reading stalls the socket, then causes a reconnect, and stalls every command with it.**
   `live.go:135` calls `onFrame` from the reader goroutine, `w.frame` ends in `w.emit`, and `emitWhile` (`ipc.go:106`)
   takes the connection's lock and writes to the client's stdin pipe. Fill that pipe - one long paint, a paused
   process - and the reader blocks. It is the same goroutine that answers Slack's pings (`socket.go:103`), so the
   pongs stop, Slack closes us, and when the client finally drains, `run` returns a timeout and `keep` reconnects.
   Every command's reply waits behind the same lock, so the stall is the whole sidecar, not just events. The fix is
   the buffered event queue with coalescing that `ui-spec` 9.1 calls `ipc::queue` and this tree does not have.
2. **A dead session looks like a bad network, for as long as the app is open.** `keep` treats every error the same:
   a refused upgrade (401, dead token) and a dropped connection both go to `lost()` and a retry, capped at 30 seconds,
   never giving up. `expired` is emitted only when something asks Slack and is refused: a command that comes back with
   a dead session (`client.go:171`), or `authTest` at connect time (`client.go:216`). A user sitting on one channel
   makes neither call, so the client is told `reconnecting` every 30 seconds indefinitely and has no way to learn it
   must sign in again. The comment at `client.go:221` - "no answer is not a dead session: the socket keeps trying" -
   is the intent, and it is right for a bad network; the loop just cannot tell the two apart.
3. **A send into a dead-but-unnoticed connection is lost and reported as success.** `say` (`live.go:73`) writes on
   whatever socket is set. On a connection that died without a FIN - a network change, a laptop lid - `WriteJSON` can
   succeed into the kernel buffer and the frame is gone. The window is up to the read deadline (60 seconds,
   `socket.go:92`) or until a ping write fails (24 seconds, `socket.go:111`). `typing` swallows the failure anyway
   (`done(w.say(v), "offline")`, `commands.go:875`), so the client is told it worked. Only typing and presence use
   this path, so what is lost is ephemeral, not messages.

Two things that are design, not bugs, and both worth knowing:

- **Nothing asks Slack for what was missed.** Recovery is the client re-asking on `live` (`hello` becomes
  `session: live`, `live.go:141`). A gap is therefore only as good as what the client re-asks for.
- **A socket exists before it is live.** Between `dial` succeeding (`live.go:33`) and the `hello` frame nothing is
  being delivered, which is why the `edit` gate in section 6 first had a hole wider than the one it named: an edit
  during the second or two of a reconnect was neither said by us nor, if Slack does not replay it, by Slack. Fixed:
  `live` is set by `hello` (`live.go:141`) and cleared when the socket goes (`live.go:40`), and `listening()` asks
  for both, so the gate now means "Slack is delivering" rather than "a socket object exists".

What cannot be checked without a real account: whether Slack answers our pings (if it does not, a healthy connection
reconnects every 60 seconds), and whether it replays anything after a reconnect.

## 13. the local store, read line by line, done 31 dec

There is less of it than the phrase suggests. Everything oblak writes to disk is in three places: `kept.rs`
(`crates/oblak/src/kept.rs`), `theme::keep` (`crates/oblak-tui/src/theme.rs:452`), and oblak's own Windows Terminal
fragment (`main.rs:368`). There is no disk cache of messages, channels or files anywhere in the tree, which answers
one of the questions before it can be asked.

**How it is written.** `Kept::save` (`kept.rs:63`) builds the whole state, returns early if nothing changed, writes
it to `state.json.new` and renames it over `state.json` (`kept.rs:75-78`). That is atomic, and the in-memory state is
only replaced when the write succeeded (`kept.rs:79`). The comment on it - "whole or not at all: a file that is half
written is no file" - is true of this file. It is not true of the other two: `theme::keep` reads the file, patches one
top level key and writes it back in place with `std::fs::write`, which truncates first. A crash in between leaves a
truncated `theme.toml`.

Five things worth knowing. The first two were fixed on 1 Jan (`830a110`, planned in `docs/design-store.md`); the
other three are still open.

1. **A state file that cannot be read is treated as no state, and then overwritten.** `Kept::read` (`kept.rs:41`)
   does `read_to_string(...).ok()` and then `from_str(...).ok()`, and falls back to the defaults. Corrupt is handled
   the same as absent, and so is unreadable - a file held open by a backup tool, or one whose permissions changed.
   The first save after that (on exit, `main.rs:92`; on focus loss, `main.rs:275`; on a channel change, `main.rs:288`)
   writes the defaults over it. Every draft, the last channel, the folded sections and the recent emoji are gone, with
   no message and no copy left behind. The half-written case is handled properly and this one is not, which is the
   asymmetry to fix.
2. **A failed save is silent.** `save` returns nothing; `written.is_ok()` only decides whether the in-memory copy is
   updated. A read-only profile folder, a full disk, or a rename refused because something else holds the file: drafts
   stop being kept and nothing says so, this run or the next.
3. **Drafts are saved on focus loss, on a channel change and on exit - not on typing.** Those are the three call
   sites (`main.rs:92`, `275`, `288`). A message half written and then a kill, a crash or a power cut takes the draft
   with it. Saving on every keystroke would be wrong, since each save rewrites the whole file; a debounce after a few
   seconds of quiet is the shape.
4. **`pictures` defaults to true only when the file is missing.** `State` carries `#[serde(default)]` (`kept.rs:10`),
   so a `state.json` written before that field existed parses `pictures` as `false`, while a missing or corrupt file
   gets `true` (`kept.rs:44`). Upgrading therefore turns pictures off for exactly the people who used oblak before,
   which is backwards.
5. **Two writers, two policies.** `kept.rs` writes atomically and `theme::keep` does not. The theme case is not
   silent - `load` reports `theme <path>: <toml error>` as a warning and uses the default (`theme.rs:286-291`) - but
   the person's whole theme is gone and there is no `.new` to recover. `main.rs:368` writes oblak's Windows Terminal
   fragment in place as well; that one is a file of oblak's own in the Fragments folder, not the user's settings, so
   the worst case is a missing menu entry.

The first two of those five are planned as a patch in `docs/design-store.md`; the other three stay here.

**Can a stale cache be drawn as current before `hello`?** No, and the reason is that nothing is cached. What survives
a restart is the last channel id per workspace, the drafts, the folded sections, the recent emoji and the pictures
flag. The last channel is only honoured when the sidebar already has a row for it (`apply.rs:538`), which is after
`boot`/`sidebar` has come back over IPC, so the file cannot put a channel on screen before the sidecar has spoken.
`Kept::load` runs before `wire.start` (`main.rs:64-65`), which is exactly why that guard in `apply.rs` matters.

## 14. the window, 1 jan 04:00-04:22, and what it proved

The first time anything in this repo was compiled. One attempt per tree, no retry with different flags, free memory
around 1.3 GB throughout, nothing failed on memory.

| what | command | result |
|---|---|---|
| sidecar | `cd sidecar && go test -p 1 -count=1 ./...` | `ok github.com/NeticYTOF/oblak/sidecar 122.049s`, exit 0 |
| `main` at `e249738` | `cargo test --workspace`, `CARGO_BUILD_JOBS=1` | 128 passed, 0 failed, exit 0 |
| this branch at `043691e` | `cargo test --workspace`, `CARGO_BUILD_JOBS=1` | 142 passed, 0 failed, exit 0 |

Per binary: `main` - oblak 4, oblak-protocol 2, oblak-store 7, oblak-tui 115. This branch - oblak 4,
tests/commands.rs 2, oblak-protocol 9, oblak-store 12, oblak-tui 115. The sidecar held 190 test functions in 13
files, 166 of them new here; with the twelve new Rust tests that is 178. Every one of the twelve passed on its first
run. There is no `scripts/` folder on this branch or on `main`, so the gate is `cargo test --workspace`.

What it cost, and both are worth remembering:

- **One compile error**: `forms_test.go:1213: declared and not used: seen`. A static check the night before counted
  uses of a name per file and passed it, because another test in the same file uses a `seen`; the compiler counts per
  function. A text check is not a compiler, and saying so at the time did not make the file compile.
- **Five failing tests, all five the test's model rather than the code**: the extra reaction names are alternatives
  tried while Slack says `invalid_name` (`commands.go:884`); threads and members resolve their names after the page
  they came with; the fake answers every message read with the same message, so a second saved message could only be
  checked by a fake that reads the request; and an upload's `files` are `{file, user_id, at}` wrappers
  (`commands.go:1204`) because the card draws who put the file there and when. All five were fixed by correcting the
  test, and the PR body names each one.

What changes now that the tree is proved:

- **the event queue is the top item** (section 12's first bug), designed in `docs/design-queue-and-session.md` with
  its tests on `backend/queue-tests`; the dead session follows it, same page.
- **the store patch after that** (`docs/design-store.md`, tests on `backend/store-tests`). The `pictures` default in
  section 13 is still nobody's plan and is the one a person actually feels.
- **PR #2 is open and unmerged** (`backend/audits` into `main`). His folder is checked out on `main` at `e249738`,
  and main does not move until he has seen it.

## 15. the 04:00 window on 2 jan, and what it is for

The branch is not the tree that was proved at 04:22 on 1 jan any more. Four patches landed after it (`830a110`,
`5a2e17a`, `b6e6e84` and the docs), and the tests for them came with them: nine in the sidecar
(`queue_test.go` 4, `queue_socket_test.go` 1, `session_death_test.go` 4) and four pasted into `kept.rs`. That is 199
sidecar tests and 146 Rust tests on this branch, against 190 and 142 that were green.

So this window is not a regression check, it is the first compile of:

- `sidecar/queue.go` and the `emit`/`flush` wiring around it,
- `dialError`, `refused`, the refusals counter and the `stop` channel,
- `kept.rs`'s `aside`, the new `save` signature and its three call sites in `main.rs`.

The order, one attempt each, failures verbatim:

1. `cd sidecar && go test -p 1 -count=1 ./...`. These nine test files have never been compiled, so a compile error is
   the likeliest result and the only thing to fix in the window - then the suite again, once.
2. `cargo test --workspace` with `CARGO_BUILD_JOBS=1` and debug off. `main`'s tree does not need a second run: it was
   proved at `e249738` and has not moved.

What each new test is there to catch, so a failure reads as information rather than noise:

- `TestASlowClientDoesNotKillTheSocket` waits five seconds for a pong from a fake Slack while the client's stdout is
  an unread pipe. If it fails, the queue is not doing its job, and the failure message says which goroutine is stuck.
- `TestTheReaderNeverWaitsOnAWrite` and `TestADroppedEventIsCountedAndSaidOnce` hold the queue's two promises: push
  never waits, and what is dropped is counted and said once.
- `TestTwoRefusedHandshakesInARowEndTheSession`, `TestABadNetworkIsNeverASignIn` and
  `TestAGoodConnectionBetweenRefusalsResetsTheCount` hold the state machine's invariant: only a refusal is a sign-in.
- `TestAnApiThatSaysTheSessionIsDeadStopsTheLoop` holds the `stop` channel, and is the one that would catch a
  `cancel()` creeping back in place of it.
- The four in `kept.rs` hold the store's two: what cannot be read is kept, and what cannot be written says so.

A failure here is the result we wanted. Nothing gets softened to make it pass: if a test is wrong, the commit that
changes it says which side was wrong and why, the way the five Go models were named on 1 jan.

## 16. the next list, after the 2 jan window

Written before the window runs, so the morning has an order instead of a decision.

1. **The two test branches are now here.** `backend/queue-tests` and `backend/store-tests` were merged onto this
   branch on 1 jan (`f0423f9`, `4cbd190`). Once the window is green they are duplicates of what is in this branch, and
   deleting them from origin is a question for him, not a thing to do quietly.
2. **One path for `emit`, not two.** `emit` says things straight out when a workspace has no queue, which exists
   because the tests build workspaces by hand. Once the queue is proved, the test helper can build a queue (or a
   `newWorkspace`) and the fallback can go, so there is one way an event reaches the client and not two.
3. **The theme file's in-place write** (`theme.rs:452`) is planned in `docs/design-store.md` section 7 and waits on a
   ruling, because it is in `crates/oblak-tui`.
4. **`client.go` read line by line.** It is the last big file nobody has read end to end: the command loop, the
   workspace switch, `hush`/`overhear`, and what happens to a command that arrives while a switch is in flight.
5. **`upload` and `saveFile` against the limits in `files.go`.** `maxUpload`, `maxThumbBytes` and `maxResponseBytes`
   are enforced somewhere; whether a file over the limit is refused with a sentence a person can act on, or fails
   halfway, has not been read.

6. **`Effect::Restart`, drained 2 jan.** `Do::Restart` pushes it (`cards.rs:755`) and nothing read
   `app.effects`, so restarting the sidecar from the interface did nothing at all. The loop now takes the
   vector once a frame and runs `todo_of` on each: `Effect::Restart` calls `Sidecar::restart`, which drops
   the pipe and sets the wait to now, so the `tick` that already respawns a dead sidecar does it on the next
   frame; the attempt count is left alone, so a restart that keeps failing still backs off. The mapping has
   a test (`a_cards_effect_becomes_something_the_loop_does`); the loop itself has no harness, and that is
   said here rather than implied by the green run.
7. **`Effect::Open`, drained 2 jan, the same way.** A link in a message pushes it (`cards.rs:793`) and
   nothing took it. The loop now hands it to `open::with_desktop`, after the same `open::link_allowed`
   check the `OpenLink` action uses, and says so on the status line either way.
   **Copy and Bell are the other half of the same finding, and they are not fixed by draining.** The enum
   names them and nothing constructs them: a copy goes through `pending_copy`, which the loop already
   drains, and no key raises a bell. Two variants with no producer, left in place because deleting a variant
   is the UI's call and this is a backend one.
8. **`App::tab` is written nowhere.** The field exists with the rail's three views and two places read it:
   the rail's own title (`ui/side.rs:30`) and `mark_row` (`app.rs:3107`), which rebuilds the order when the
   activity view is the one on screen. Nothing sets it, so the rail is inert and the activity view cannot be
   reached. Setting it is the UI's call, not a backend one.


### the store and the interface were built against different Messages, 2 jan

`crates/oblak-store`'s `Message` had none of the five fields the interface reads off a message: no `sending`,
no `pinned`, no `is_broadcast`, no `client_id`, no `bot_name`. `Sending` did not exist in the store at all,
while `cards.rs` and `complete.rs` imported it from there and nine sites read `message.sending`. The two
sides of this crate were written against two different ideas of what a message is, and neither side could
have compiled against the other, whatever was fixed on the interface side.

Fixed on 2 jan in the store, in main's shape rather than an invented one: `Default` in the derive and
`#[serde(default)]` on the struct so a message that arrives without the fields still decodes, the four
plain fields, and `sending: Sending` with `#[serde(skip)]`, because how far one of our own messages has got
is something this client knows and Slack does not send. The five literals that build a `Message` by listing
fields now end in `..Default::default()`; the three in `ui.rs` already built theirs on `Message::text` and
needed nothing.

What found it: the same sweep that checks `use crate::module::{...}` one level in, run one level out -
`use oblak_store::{Message, Sending}` against what that crate actually publishes. `Sending` was the only
name that did not resolve, and pulling that thread turned up the rest of the shape. Worth remembering:
a missing method in the interface is a small thing next to a type the two sides disagree about.

### the wire, read side by side, 2 jan

The limit of this list, first: it compares names and tags only. It cannot see a name that decodes
into the wrong Rust type, and it cannot see a field the Go side omits under `omitempty` against a
Rust field that defaults, which is most of them. Do not read it as "the wire is fine now".

Every Go struct in `sidecar/` that carries json tags, against the Rust struct each event is decoded
into. No renames on the Rust side, so a serde field name is the wire name exactly. Biggest first.

Status, 2 jan: 1 to 6 are fixed (`567a7a0`, `2612c31`, `0e85286`). 7 is open and is the next
work. 8 is by design.

1. **`deleted` against `is_deleted`.** `wireMessage` sends `deleted,omitempty`; `WireMessage` reads
   `is_deleted`. Every message Slack reports deleted decodes as a live one. Silent, wrong on screen,
   and a delete event would look like it did nothing.
2. **A person's clock.** `wireUser` sends `tz`; the person card is built by reading `timezone`, so
   every person's timezone is empty and the card's local-time line is blank for everybody.
3. **`is_deleted` against `deleted`, on a person.** The same fault one struct over: a person who has
   left the workspace draws as present.
4. **`is_archived` against `archived`, on a channel.** `wireChannel`, the sidebar struct, sends
   `is_archived`; `SidebarChannel` read `archived`, so every archived channel drew as active.
   Fixed. The channel page is a different shape: `channelRowOf` (`runtime.go:651`) builds a map
   that spells the same fact `archived`, and `apply_browse` read that correctly all along.
5. **`is_member`, and the member flag.** `wireChannel` sends `is_member`, and `SidebarChannel` had
   no member field at all: the sidebar row was hardcoded `member: true`, so every channel claimed
   you were in it, while the channel page (`runtime.go:655`, spelling it `member`) was read
   correctly. The sidebar now carries `member` off `is_member`. The finding underneath is the Go
   side's: one fact has two spellings depending on which function built the payload, so a client
   cannot read one name everywhere. Making both paths read `is_member` broke the page; that revert
   is in the same commit as this line, and the page keeps `member`.
6. **Four fields sent and never read:** `pinned`, `is_broadcast`, `client_id`, `bot_name`. Fixed: all
   four are read now, on the live event and on all three page paths. What that changes on screen is
   the UI's to say - the field is filled, whether the row draws it is not this file's question.
7. **Sent and ignored, with no reader yet:** `subtype`, `latest_reply`, `permalink`, `reply_users`,
   and `user_name` on a message.
8. **Deliberate:** `wireCard`'s `image` is dropped, because a terminal cannot fetch a picture nobody
   asked for.

What matches: `threadPayload`, `historyPayload`, `sidebarPayload`, `wireReaction`, `wireFile`,
`wireSection` and the envelope (`kind`, `seq`, `event`, `data`).

What this list cannot see: a name that decodes into the wrong Rust type, and a field the Go side omits
under `omitempty` that Rust does not default. Rust defaults nearly everything on the way in, which is
why those do not appear here. Items 1 to 4 were one-word fixes each and are made; the fault worth
remembering is item 5, where the sidecar itself used two names for one fact.

### the builder decides the name, not the struct, 2 jan

The method fault, named plainly, because it bit me twice in twenty minutes: I compared Rust field
names against Go struct tags without asking which builder produces the payload the Rust path
decodes. The channel page and the person card are both maps built by their own functions, both were
already read correctly, and both got "fixed" wrong before I found the builder. The Rust side reads
the name of the payload it decodes, and the builder is decided by the command, not by the struct.
Before changing a name, find the function that builds that answer and read the key it writes.

The same fact, two spellings, split by builder. Go side, not fixed tonight:

- `member`: `channelRowOf` (`runtime.go:655`, the channel page and the channel header) writes
  `member`. `wireChannel` (`wire.go:39`, the sidebar), every `channel_upsert` event
  (`runtime.go:2313`, `2330`, `2467`) and the fake Slack (`demo.go:589`, `984`) write `is_member`.
- `archived`: `channelRowOf` writes `archived`, and so does the archive event (`runtime.go:2912`).
  `wireChannel` (`wire.go:39`), the channel info struct (`wire.go:437`) and the fake Slack write
  `is_archived`.
- `deleted` on a person: the person card (`runtime.go:1587`) and the people search rows
  (`runtime.go:2277`) write `deleted`. `wireUser` (`wire.go:70`, the users list) writes
  `is_deleted`.
- `timezone` on a person: the card writes `timezone`. `wireUser` and the fake Slack (`demo.go:159`)
  write `tz`.
- `is_bot`, `client_id`, `pinned`, `is_broadcast`: one spelling each, no disagreement.

One fault of the same family was fixed in `bc781b1`: `apply_history` wrote `is_deleted: false` into
every row it built, so a deleted message in a history page read as live however the wire spelled it.
Checked against the builder first, the way it should have been done the other two times: the history
page carries `[]wireMessage` (`runtime.go:561`), built by `toWireMessage` (`runtime.go:698`), which
sets `Deleted = subtype == "tombstone"` and blanks the text. The name it sends is `deleted`, and the
row now reads it.

### the envelope kinds, enumerated, 2 jan

Every `emit` in the sidecar, with the receiver or without it, literals only: 29 distinct kinds.
Matched against the arms of the event match at `apply.rs:1473`.

Two the sidecar sent and the client dropped on the floor. Both have arms now (`4f36ae3`):

- `elsewhere` (`quiet.go:67`, `quiet.go:112`). Fixed: the arm fills the `Elsewhere` entry for that
  workspace - unread, mention count, or expired. Whether a row draws a dot is the UI's; the state
  is true now, which is what it needed to draw from.
- `notify` (`notify.go:377`). Fixed: the arm sets the mention notice the loop already rings the
  bell for (`main.rs:461`), so a notification is one bell and a status line naming the channel.
  Deliberately nothing more.

One arm the sidecar never sends:

- `typing_stop` (`apply.rs:2054`). The sidecar only emits `typing_start` (`live.go:223`,
  `runtime.go:1081`); nothing sends a stop, so a typing line can only be cleared by the clock. A
  Go-side gap: written down, not patched on this side.

Everything else matches one for one, including `presence` and `reaction`, which the sidecar does
send (`live.go:232`, `236`, `215`) and which are aliases here rather than dead code.

The limit: literals only. A kind built by concatenation would not appear in this list, and none was
found; the two emit sites that take a variable (`live.go:319`, `sessions.go:556`) carry only names
that also appear as literals.

One more of my own faults, recorded because it is the same family twice over: I first read
`"sidebar"` and `"emoji"` at `apply.rs:1731` and `1735` as event arms with no sender. They are
arms of the inner match on `what` inside the live `stale` arm, so they were never dead and needed
nothing. A line-number list of `"x" =>` patterns does not tell you which match a line belongs to;
read the shape of the match, not the line.

### the commands, enumerated, 2 jan

The sidecar accepts 77 in the workspace table (`commands.go:39-76`) plus five at the client level
(`client.go:152-171`: `hello`, `session`, `connect`, `login`, `login_cancel`, `logout`). The client
sends 69 of them.

How the client set was built, because the first two attempts were wrong: a name is written in three
shapes. Inline (`self.ask_and("notify", ...)`), multi-line (`c.send(` then `"thread",` on the next
line, 28 commands), and through a helper with a variable (`self.asked(title, hint, "reminders",
json!({}))`, `let cmd = if ours { "unreact" } else { "react" }`). Matching only the inline shape
missed 39 commands and produced a list of 24 "never sent" that were nearly all sent. This is the
fourth time tonight that matching a name against a list gave a plausible wrong answer.

**Nothing the client sends is unaccepted.** `connect`, `login`, `logout`, `session` and `hello` are
not in the workspace table because they are handled before it, in `client.go:152-171`. No dead
buttons of that kind.

**Accepted, and the client cannot reach them.** Four command names do not appear anywhere in the
client crate, in any shape:

- `draft` (one draft by id). `drafts` is sent; the single-draft read is not.
- `mark_all_read`. Nothing in the client asks for it, so there is no "mark everything read".
- `mark_thread`. The thread is marked by `mark_read` with a `thread_ts`, so this one may be
  redundant rather than missing; the sidecar has both.
- `statuses`. The status picker shows what the client already has; it never asks Slack.

Four more appear only as a label or a decode and never in a request: `dnd`, `presence`, `threads`,
`diagnostics`.

`diagnostics` has a key binding (`app.rs:64`) and a card label (`app.rs:1801`) and no sender, and
checking the card against the handler says do not wire it yet: **there are two diagnostics in the
sidecar and the command routes to the thin one.**

- The pane (`apply_diagnostics`, `apply.rs:1027`) is written against `manager.diagnostics`
  (`runtime.go:1287`): `state`, `session_record`, `page_cache`, `page_messages`, `followed_threads`,
  `cache`, `last_error`, and the error ring. Its own comment says so.
- The command table points `diagnostics` at `workspace.diagnostics` (`commands.go:1938`), which
  answers `sidecar`, `protocol`, `team_id`, `user_id`, `user_name`, `socket`, `connected`,
  `queue_depth`, `caps`, `rss_sidecar`, `users_cached` - and `"errors": []obj{}`, hardcoded empty.

So a wired button would draw six of the pane's thirteen rows as nothing, and the error ring - the
thing the screen exists for after a failure - could never fill. The fix is not the wiring: it is a
case in `client.run` (`client.go:152-171`, beside `hello` and `session`) that answers `diagnostics`
from the manager, and then the button. Until then the row stays a button that does nothing, which is
the honest state and better than a pane that looks broken.

The other three stay unwired on purpose: `dnd` is `snooze`, `presence` is `set_presence` plus the
presence events, and `threads` is `activity` filtered to followed threads, which the client does
send.

The payload shapes are read in the next section, handler by handler. Reading a name only proves the
button is wired; it says nothing about whether the arguments are the ones the handler reads.

### the command payloads, read handler by handler, 2 jan

Each command the client sends, against the `args` struct (`client.go:33-69`, 35 fields) and the
handler that reads it. The faults are all one shape: a key the client writes that the sidecar has
no field for, so it decodes as zero and the command runs on a default.

1. **`save_file` sent `path`; the handler reads `to_path`** (`files.go:142`). Saving a file always
   went to `~/Downloads`, whatever folder was chosen. Fixed in the client, both sites.
2. **`set_status` sent `expires_at`; the handler reads `at`** (`commands.go:1651`). Latent rather
   than live: the value sent was 0, which means no expiry either way. Fixed in the client.
3. **`thumb` sends `file_id` and `path`; the handler reads `url`** (`files.go:301`). Not fixed: the
   client does not have the URL at that call site, so this is a call-site or Go-side decision, not a
   rename. Whatever asks for a thumbnail today gets nothing.
4. **`open_dm` with a message sends `say`; the handler reads only `users`** (`commands.go:1584`).
   `/msg @somebody hello` opens the conversation and never says hello. Not fixed: the words have to
   be sent after the conversation opens, which is a handler change.
5. **`files` never sends `page`.** The handler pages with `page` (`commands.go:1442-1444`) and its
   comment says why a cursor would be wrong; the client asks once, so a channel shows its first
   fifty files forever. Fixed (`32bef5f`): the ask carries `page`, and `files_next` holds the next
   page number from `pages > page`. The screen that asks is unchanged.

Everything else matches. Six the automated diff flagged and this pass cleared by reading the call
site: `mute`/`star` build `on` through a `with(...)` helper, `unpin`/`unsave` build `channel_id` and
`ts` through `here`, `add_bookmark` sends all of `channel_id`, `url`, `name`, `forward` sends `to`,
`move` sends `to`, `files` sends `user_id`, `schedule` sends `thread_ts` from the slash form. A diff
that scans forward from a command name picks up the next call's keys; all six were that false
positive, which is the fifth time tonight a name-plus-neighbours heuristic gave a confident wrong
answer and the fifth time reading the call site fixed it.

### every way a failure reaches the client, 2 jan

The family that decides whether a person ever learns something failed. Each path the sidecar has for
saying no, and what the client does with it:

| the sidecar says | the client |
| --- | --- |
| reply `ok:false` with `error{code,message,retry_after}` | shown: the status line carries Slack's own words, with the retry count when there is one. Also drives `send_failed` (the words go back into the composer), `save_error` on its card, the edit-window sentence, and the expired state for `session_expired`/`invalid_auth`/`token_revoked`/`not_authed` (`apply.rs:1234-1306`) |
| reply `ok:false` with no error object | shown: "the sidecar refused that" |
| reply `ok:true` with partial work (`marked`/`skipped`/`failed`) | shown: one line counting all three |
| `error` event: `bad_json`, a frame that panicked, a page partly unreadable (`partial`) | shown in the status line |
| `rate_limited` with `wait` | shown: "slack is rate limiting us, retrying in Ns" |
| `upload_failed` | shown, and the upload state is cleared |
| the sidecar's stdout closing | shown: state Dead, the reason from `side.died()`, waiting ids dropped, and a respawn with its own line (`main.rs:392-413`) |
| `stale` | shown: which surface may be out of date |
| frames the reader skipped | shown: a count |

Two paths were not honest. Both are fixed:

1. **`send_result` carrying `error` was ignored** (`runtime.go:800`). A send that failed before
   Slack took it emits the same event with `error` and no `ts`, and the client only cleared the
   upload state. So the composer cleared, the message never went, and nothing said so: a fake
   success, which is worse than a silent failure because the person believes it landed. Fixed: the
   arm reads `error` and the status line says `not sent: ...`.
2. **A `session` event's `error` text was dropped.** The state went to Expired and the sign-in card
   appeared, which is the right next step, but Slack's own sentence for why was shown nowhere.
   Fixed on the status line (`signed out: ...`), so the card stays the UI's to draw.

One gap that was not a path but the absence of one: **the client had no timeout on a request**. If
the sidecar stopped answering without dying, `send_wait` waited forever and the screen said
nothing. Fixed: `Ipc` keeps the requests it has sent, forgets each one when a reply for its id
arrives, and `overdue` hands back the oldest one past 45 seconds - the sidecar puts 30 on its own
calls - and the loop says `the sidecar has not answered <cmd> in 45 seconds`. A calm screen that
waits forever is the same fault as a fake success, only slower.

What that fix does not do, said plainly: it says the words and does not unblock anything. A
`history` the sidecar never answered still leaves `history_asked` set, a card still waits, a send
still sits at `Sending`. Section 31.1 describes the other lineage's answer to that - an `Ask`
carrying the moment it went out, and `refused()` with a `no_answer` code letting go of what the ask
held - and none of it exists on this branch: there is no `app.pending` here. So the honest state is
that the person is told, and the state behind the line is still stuck until the next ask replaces
it or the sidecar answers late. Wiring `refused()`-style release onto this branch's `overdue` is
the next step and it is not tonight's: it is the same change set that the window may have to cut
loose, and adding to it before it has ever compiled is how a window is lost.

### the reply dispatcher, and a shape it could not tell apart, 2 jan

A reply has no command name on it: `apply_line` picks a handler by which keys the data carries, in
a fixed order (`apply.rs:1338` onward, twenty-odd branches). So two answers that share their leading
keys cannot be told apart by them, and the one that arrives first in the order wins.

Found and fixed: **a files search was drawn as the channel's files.** The files list answers
`{files, page, pages, total}` (`commands.go:1455`) and the files search answers `{files, total}`
(`commands.go:1387`) - the same two keys at the front, and the search does not echo the `query` it
was given. The branch that meant to catch searches required `query` on the answer, so it never fired,
and every files search fell through to the list: the search pane stayed empty and the channel's
files were replaced with the search hits. Fixed by asking for `page` or `pages`, which only the list
carries (`3f0004c`).

The patch is a patch, not the design. The design fix is Go-side and small: **a reply should echo the
command name it answers.** Every ambiguity above comes from the client inferring the shape from the
keys it happens to carry, and every future one will come from the same place - two answers that share
a leading key, a shape that gains a field and moves to an earlier branch, a search that stops echoing
its query. One field, `"cmd"`, beside `id` and `ok`, and the whole twenty-branch chain becomes a
lookup. It is not tonight: it touches every handler and the protocol number.

Two more, not fixed because neither changes what a person sees:

- **`apply_people` is unreachable.** The client asks `directory` for people (`cards.rs:958`), which
  answers `{users, next_cursor}`; and a `{people, next_cursor}` would be caught earlier by the
  directory branch, whose guard accepts `people` as well as `users`. The `PeoplePayload` branch is
  dead code that looks alive, in the same family as the dead event arms.
- **The Activity answer's `stale` is not read.** The sidecar caches the feed for a minute and, on a
  cached answer, copies the stored object and adds `stale: true` (`commands.go:1288`). The client's
  own comment says `stale` is left empty rather than guessed, so a cached Activity screen cannot say
  it is showing what was true a minute ago. The code knows; the screen does not.

### five stubs that said a command was gone, 2 jan

`main.rs` had five action arms that did nothing, each with a comment saying why: the command is gone,
nothing dispatches it. Checked against this sidecar's command table, two of the five claims were
false, and a third was false in the same sentence.

- **`mark_all_read`** was claimed gone. It is in the table (`commands.go:61`) and its answer has been
  decoded on this side all along (`apply_mark_all_read`: marked, skipped and failed on one line, with
  a test). So the `M` key, its two-press confirm and the decoder were all present and the middle was
  a comment. Wired (`715f442`).
- **`dnd`** was claimed gone, in the settings arm. It is in the table and answers
  `{enabled, snooze, snooze_remaining, next_end}` (`commands.go:1845`), which is the snooze row the
  settings screen draws. Asked for on the way in (`715f442`).
- **`presence`** was claimed gone in the same sentence, and it is in the table too: it answers
  `{presence: {<id>: state}}` (`commands.go:1852`), which is exactly what `apply_own_presence` reads.
  Asked for the one id that matters (`e1c05b3`).

True claims, left alone: `channels` (the browser uses `directory` with `kind: "channels"`),
`set_pref` (the setters are `notify` and `set_keywords`), `upload_cancel`, and `workspaces` (the
picker is `session`, which answers `sessions`).

The pattern is the merge's shadow: a comment written while reading the other lineage's sidecar, left
in place as if it described this one. It reads as diligence and it kills a feature.

**The rule that comes out of it: any comment that makes a claim about the sidecar's behaviour is a
claim that can be checked in one grep. Check it when you write it, and check it again when you rely
on it.** A stub is a claim about the sidecar like any other. The lineage question is settled, so a
comment written while reading the other sidecar is suspect until it has been checked against this one
- and the ones above were not wrong because they were careless, but because they were true of a
sidecar that lost.

One more found while sweeping, not a comment but the same shape: **`uploadCancel` exists and nothing
can call it.** `manager.uploadCancel` (`runtime.go:1998`) gives back a ticket and stops a transfer,
and the client has `Action::CancelUpload`; the command is not in the workspace table and not in the
`client.run` switch, so no name reaches it. `m.workspaces()` (`runtime.go:2229`) is in the same
position, though the picker gets its list from `session` and does not need it. Two functions that look
alive from the Go side and cannot be reached from the client - which is why "the sidecar has no
handler for it" was half true: it has one, and nothing dispatches it.

### two runtimes in one sidecar, and only one of them is constructed, 2 jan

The largest thing found tonight, and the one a compiler cannot see.

- `main.go:47` builds `k := newClient(c)`; `main.go:58` runs `serve(os.Stdin, c, k)`. That is the whole
  production wiring.
- `newManager(c)` - the constructor for the other runtime, the one in `sessions.go`, `runtime.go`,
  `live.go`, `notify.go` and `quiet.go` - is called in exactly one place in the tree:
  `emitstall_test.go:58`. A test. Nothing in the binary calls it.

So the manager half is compiled, unit-tested in isolation, and dead in the real process. What runs is
the `client`/`workspace` half: `client.go`, `commands.go`, `drafts.go`, `files.go`, `login.go`,
`socket.go`, `wire.go`, `demo.go`, `ipc.go`.

Consequences, each of which corrects something written above:

1. **Events only the manager emits never fire in production**: `send_result`, `upload_progress`,
   `upload_failed`, `save_progress`, `members_changed`, `thread_upsert`, and the manager's `error`.
   The workspace runtime has its own names for the rest - `reaction` for `reactions_changed`,
   `presence` for `presence_changed`, `read` for `read_state_changed` - which is why the client
   reading both vocabularies was the right call. There is no second name for a failed send, an upload
   in progress, a member count, or a followed thread.
2. The `send_result` error path fixed tonight (`285192a`) reads an event nothing emits in the binary.
   The fix is right and the source is absent. Same for the client's thread-follow state and the
   header's member count. All three are left in, marked **correct but waiting**: they are written
   against the names the client reads, and the work after the window is to make the workspace
   runtime emit those names. Nobody should read them as live.
3. The diagnostics finding is the other way round from how it was written above: the rich answer
   belongs to a manager that is never built, so the fix is not "route the command to the manager" -
   it is to grow the workspace's answer, or to construct the manager.
4. `uploadCancel` (`runtime.go:1998`) is unreachable for this reason too, not only because no name
   reaches it.

A green build is green with half the sidecar dead, which is worth knowing before anything is merged to
main.

**Decided, 2 jan: the workspace runtime wins.** It is what `main.go` builds, it is what this
branch's Rust side was written against, and it is the lineage option 1 chose. So the manager is the
losing sidecar's runtime and it gets deleted, not constructed - and the events it emits get added to
the workspace runtime instead: `send_result`, `upload_progress`, `upload_failed`, `save_progress`,
`members_changed`, `thread_upsert`, and the manager's `error`. That is its own workstream after the
gate, about a day, and it is named here so it is not discovered by someone else in a week.

## 17. `sidecar/client.go` end to end, done 1 jan

The command loop, the workspace switch and the people cache. Six things, one of them a bug.

Line numbers here were taken on 1 jan. The connect rewrite (section 19) landed after this was written and
moved everything below `connect`, so the citations in items 1, 2, 3 and 4 point a few dozen lines early; the
code they name is all still there, and where an item was fixed the fix is cited at its current line.

1. **A switch to a team whose session is dead logs you out of the team you were using.** `connect` calls
   `k.swap(nil)` (`client.go:213`) *before* `authTest`, and only puts the new workspace in place if the test passes.
   So picking a team whose session Slack has refused closes the session that was working, and the client is left with
   nothing open at all. The fix is the other order: build the workspace, test it, and swap only when it answers - the
   old one stays on screen until then, which is also what a person would expect.
   **Fixed 2 jan** by section 19 below: `connect` builds the candidate and asks Slack before anything on screen
   changes (`client.go:200-251`). The only `k.swap(nil)` left is in `stop` (`client.go:115`) and `logout`
   (`client.go:289`), where losing the session is the point.
2. **`user_upsert`, merged, 2 jan - and it was already merged before this doc was written.** `mergeKey`
   carries `user_upsert` keyed by user id (`queue.go:59-66`), and `queue_test.go:217-245` proves it: two
   upserts for U1 and one for U2 arrive as two events, the newest U1 and U2. So the claim above - that a page
   of people can push message events out of a full queue - is false in this tree. Left here as a correction
   rather than deleted, because the fault it describes is the one this whole document is about, and it is
   worth seeing one of them that a fix reached.
   **The same event carries two payloads, and only one of them merges.** `client.go:383` and `:398` send
   `{"user": wireUser}`, which is what the key above reads. `runtime.go:2358` sends
   `{"id": ..., "status_text": ..., "status_emoji": ..., "status_expires": ...}` - a patch for our own
   account - which carries no `user`, so it gets no key and is never merged. That is the right answer for a
   patch: two status changes in a row are two facts, and the second is not a correction of the first. Worth
   knowing that the merge is decided per call site and not per event name, which is the lesson this document
   keeps relearning.
3. **A person who cannot be looked up is asked for again on every page that names them.** `look` gives up after one
   non-rate-limit error (`client.go:409`) and nothing records the failure, so `know` starts a fresh lookup next time.
   Not a bug - the cost is one API call - but it is the shape that becomes a bug if a workspace has many of them.
4. **`meet` evicts a random person at two thousand** (`client.go:341`). Someone on screen can be evicted and then
   re-asked for by the next page. Documented as "this side does not grow with the workspace", and it is; worth
   knowing that the eviction is random rather than oldest.
5. **The flush after a command drains whatever workspace is current *after* the command, not the one it ran on.** For
   `connect` and `logout` that is a different workspace, or none. Harmless today: a swapped-out workspace's queue is
   drained by its own shutdown, and the events a swap emits go through `k.out.emit` directly rather than the queue.
   Worth knowing before anything else is moved onto the queue.
6. **`switching` is held for the whole `authTest`,** up to twenty seconds, and commands do not take it: they read
   `k.current()`, which is nil mid-switch, so they answer `no_session` rather than blocking. That is the right trade,
   and it is worth stating because it is the difference between a UI that waits and one that says why.

## 18. files, both ways, done 1 jan

`files.go` end to end, and the upload path in `commands.go`. Five things, three of them worth a fix.

Line numbers here were taken before the two fixes below landed, so they are early by ten to eighty lines. The
fixed items carry their current lines; the rest are named by function as well as number for that reason.

1. **A picture over six megabytes is reported as "not a picture".** `thumb` reads through an `io.LimitReader` of
   `maxThumbBytes` (`files.go:277`) and then decodes what it got, so the stream ends early, the decode fails, and the
   person is told their PNG is not an image. It is. The fix is to look at `Content-Length` when the answer carries one,
   and otherwise read `maxThumbBytes + 1` bytes and say `picture_too_large` when there is one more.
   **Fixed 2 jan:** `thumb` reads `Content-Length` when the answer carries one (`files.go:308`), otherwise reads
   `maxThumbBytes + 1` and refuses past it (`files.go:311-315`), and the message names both sizes (`files.go:340`).
2. **An upload that fails partway leaves the earlier files in Slack, invisible.** `upload` (`files.go:178`) uploads
   each path in turn and returns on the first failure, so files already sent are never completed with
   `files.completeUploadExternal` - they sit in the workspace counting against storage and cannot be seen or deleted
   from the client. Either complete what succeeded before returning the error, or name the ones that did in the
   message.
   **Fixed 2 jan, and stronger than the plan above:** every path is weighed before any byte is sent
   (`files.go:200-204`), so a folder as the fifth of five costs nothing; and a failure partway posts what landed
   and says how many (`completeWhatLanded`, `files.go:223-233`).
   message.
3. **`shrink` costs one `At()` call per source pixel** (`files.go:293`), on the sidecar's goroutine, inside the
   sixty-second patience. A 4096 by 4096 picture is sixteen million calls before the first row of the thumb exists.
   Bounded, not unbounded, but it is the one place a single command can hold the sidecar for a noticeable time.
4. **The upload path itself is the shape the memory rule asks for:** the size is checked against `maxUpload` before
   Slack is asked for a URL (`files.go:203`), the bytes are streamed with a `Content-Length` rather than read into
   memory, and an over-size file is refused with "over a gigabyte" rather than failing halfway. Worth stating because
   the opposite is what a client of this size usually does.
5. **The download side handles the three cases that usually go wrong:** a session Slack no longer knows comes back as a
   sign-in page with a 200 and is treated as a dead session (`files.go:155`), `place` never writes over an existing
   file, and a half-written file is removed (`files.go:168`). The one gap is a redirect to a host that is not Slack's:
   the cookie is dropped (`files.go:70`) and the fetch carries on, which is right for a CDN and wrong for nothing.

## When the window answers, in this order

The window is one attempt per tree, so the order of what to do with an answer matters more than the answer.

1. **A Go compile error in a new test file**: fix that error and nothing else. The test's logic is a claim written
   unrun, so a compile error says nothing about whether the claim is right; rewriting both at once loses which one
   was wrong.
2. **A new test that compiles and fails**: read the code the test calls before touching the assertion. Every one of
   these was written from the source, so a failure is usually the test's model of the code rather than the code.
   Loosening an expectation to make it pass is the one move that makes the whole corpus worthless.
3. **Main's tree fails to build**: report the exact line and exit code and stop there. Main is not mine to fix, and
   a failed main is a fact worth more than a patched one.
4. **The gate fails**: the exact error line and the exit code, verbatim, no retry with different flags. A second
   attempt at the same tree with a different flag set hides whether the first failure was real.
5. **Green**: the PR body's unrun count becomes a run count, and the four unknowns above stay open. Green says the
   tests pass; it says nothing about whether they test the right thing, and nothing at all about Slack.
6. **Then the first piece of real work: the event queue.** Designed in `docs/design-queue-and-session.md`.
   Section 12's first bug - a client that stops reading
   blocks the socket reader, and with it every command behind the same lock - is fixed by a buffered queue between
   the socket and the writer, with coalescing for what can be dropped (`stale` and presence can; `message_new` and
   `message_changed` cannot). That is the shape `ui-spec` 9.1 already calls `ipc::queue`. It is not a patch: it
   changes the order events reach the client, and it needs a test that fills the pipe and watches the reader keep
   reading.
7. **Section 12's second bug** is a design question, and it is answered in `docs/design-queue-and-session.md`:
   which signals tell a refused upgrade from a bad network, what a person is shown in each case, and where a retry
   becomes a sign-in prompt.

## What no check can settle here

Every test in this tree runs against a fake Slack that answers what the test told it to answer. That proves how
the sidecar handles a reply. It cannot prove what Slack actually replies. Four things need a real account and a
real token, and each is small enough that the first sign-in settles it.

- Whether the draft endpoints take what the sidecar now sends. **the five draft commands were written on
  shapes inferred from another client** (c3-oss/slack-mcp-server, `pkg/provider/edge/drafts.go`, whose comments
  say they were verified live) and from the other branch of this repository, not from an answer we have seen: a
  form post for `drafts.list`, `blocks` plus `destinations` plus `is_from_composer` for `drafts.create`, and a
  `client_last_updated_ts` padded to microseconds for `drafts.delete`. one sign-in confirms or kills all three at
  once, and Slack's own `error` code says which. if `drafts.list` wants JSON, the post helper in `client.go` is the
  one place to change.
- Whether `search.messages` works with an `xoxc` token on a free plan. The command exists and reports Slack's
  code when it refuses, which is what makes the fallback message possible. `invalid_auth` there means the plan
  or the token, and the message should not claim to know which.
- Which keys `start_args` carries for typing and presence on this client version. The sidecar sends the keys the
  docs name. If the real socket wants different ones, typing and presence go quiet with no error, so that is the
  failure to look for first rather than a crash.
- Whether `message_changed` arrives for other people's edits. The socket does deliver them. What is unproven is
  that the payload puts the new text where the decoder looks, so an edit may land as an unchanged or blank line.

None of the four blocks a build or a merge. Each is a question the first real sign-in answers in a minute, and
each is written down here so the answer lands in one place instead of in a memory of what was tried.

## 19. `connect` takes the session away before it knows the new one works, done 2 jan

**In the tree.** The body below is what `client.go:200-251` does now, and it closes item 1 of section 17.

Found reading `client.go` end to end. `connect` changes what is on screen before it asks Slack
anything, so a switch to a team Slack refuses costs the person the session that was working.

Three separate bites, one order:

1. `connect`'s swap to nil before the auth test swaps to nil before `authTest`. A refused team therefore leaves nothing open:
   the working workspace is cancelled, the refused one is not installed, and every command
   answers `no_session` until the person connects again. The person did nothing wrong and the
   thing they were using is gone.
2. A connect that gets no verdict at all (500, connection refused, the 20s timeout) still
   installs the candidate and cancels the old one, so a network blip during a switch costs the
   session that was working.
3. `defer k.overhear(who.TeamID)` runs with the refused team as "open". After a refused connect
   the team that is still open gets a quiet workspace started on top of it, so `quiet[T1]` holds
   a second workspace for T1 while T1's real one is open, and every count it hears is drawn
   twice.

The order to change to: build the candidate, ask Slack, then change what is on screen.

### the body

Everything from `k.switching.Lock()` to the last return becomes this. The lookup above it
(`who`, `errNoSession`) is untouched.

```go
	k.switching.Lock()
	defer k.switching.Unlock()

	// build the candidate and ask Slack about it before anything on screen changes: a
	// session Slack refuses must not take away the one that was working
	w := newWorkspace(who, k.out)
	ctx, cancel := context.WithTimeout(w.ctx, 20*time.Second)
	_, err := w.api.authTest(ctx)
	cancel()
	if err != nil {
		// no verdict from Slack is not a dead session. With one already open, that one
		// stays and the switch is refused here; on a cold start the socket keeps trying,
		// which is what a person opening the app with the network down needs. Only the
		// paths that return shut the candidate; the cold start keeps it.
		if ended(err) || k.current() != nil {
			w.cancel()
			if ended(err) {
				_ = k.out.emit("session", who.public("expired"))
			}
			return nil, err
		}
	}
	k.hush(who.TeamID)
	k.swap(w)
	_ = k.out.emit("session", who.public("connecting"))
	k.overhear(who.TeamID)
	go w.listen()
	return who.public("connecting"), nil
```

What moved and why:

- `k.swap(nil)` is gone. Nothing is cancelled until Slack has answered.
- `k.hush(who.TeamID)` moved after the answer: it cancels a quiet workspace for the team being
  opened, and there is no reason to stop listening to it when the open is refused.
- `defer k.overhear(who.TeamID)` is gone, replaced by one call on the path that opens. The
  refused path changes nothing that is open, so there is nothing to restore; and the call now
  always names the team that is actually open, which is the third bite.
- the cold start keeps today's behaviour on purpose: no verdict and nothing open still installs
  the workspace, emits `connecting` and listens, so the socket's retry loop is still reachable.
  Only a connect with something already open is refused.
- the `session` events are the same shape as today. The one difference is that `sessions()`
  still reports the old team as open, which is the truth.

### the tests

New fake in `forms_test.go`, next to `aSlackThatAnswers`: same shape, but it answers by the
token it is sent, because the whole of these tests is one good session and one bad one.

```go
// aSlackThatAnswersPerToken answers by the token it is sent, so one saved session can be good
// and the next refused, which is the whole of what connect is tested for here.
func aSlackThatAnswersPerToken(t *testing.T, answer func(token string) (int, string)) (*httptest.Server, func() []posted) {
	t.Helper()
	var mu sync.Mutex
	var all []posted
	srv := httptest.NewServer(http.HandlerFunc(func(rw http.ResponseWriter, r *http.Request) {
		_ = r.ParseForm()
		method := strings.TrimPrefix(r.URL.Path, "/api/")
		mu.Lock()
		all = append(all, posted{method: method, form: r.PostForm})
		mu.Unlock()
		status, body := answer(r.PostForm.Get("token"))
		rw.Header().Set("Content-Type", "application/json")
		rw.WriteHeader(status)
		_, _ = rw.Write([]byte(body))
	}))
	t.Cleanup(srv.Close)
	return srv, func() []posted {
		mu.Lock()
		defer mu.Unlock()
		return append([]posted(nil), all...)
	}
}
```

The test the fix is for: the old session is still open and still answers after a refused connect.

```go
func TestAConnectSlackRefusesLeavesTheOpenSessionWorking(t *testing.T) {
	var srv *httptest.Server
	srv, _ = aSlackThatAnswersPerToken(t, func(token string) (int, string) {
		if token == "xoxc-one" {
			return 200, `{"ok":true,"team_id":"T1","user_id":"U1","user":"aarav","url":"` + srv.URL + `/"}`
		}
		return 200, `{"ok":false,"error":"invalid_auth"}`
	})
	var buf bytes.Buffer
	k := newClient(newConn(&buf))
	defer k.stop()
	k.load = func() []session {
		return []session{
			{TeamID: "T1", TeamName: "acme", Token: "xoxc-one", Cookie: "d=one", APIBase: srv.URL + "/"},
			{TeamID: "T2", TeamName: "other", Token: "xoxc-two", Cookie: "d=two", APIBase: srv.URL + "/"},
		}
	}
	if _, err := k.connect("T1"); err != nil {
		t.Fatalf("the first connect: %v", err)
	}
	was := k.current()
	if was == nil {
		t.Fatal("T1 did not open, so there is nothing to keep")
	}

	if _, err := k.connect("T2"); err == nil {
		t.Fatal("a team Slack refuses was connected")
	} else if !said(err, "invalid_auth") {
		t.Errorf("the refusal came back as %v, wanted invalid_auth and not no_session", err)
	}

	if k.current() != was {
		t.Fatal("the refused connect took away the session that was working")
	}
	if was.ctx.Err() != nil {
		t.Error("the working session was shut")
	}
	if _, err := was.api.authTest(context.Background()); err != nil {
		t.Errorf("the working session no longer answers Slack: %v", err)
	}
	k.mu.Lock()
	_, eavesdropping := k.quiet["T1"]
	k.mu.Unlock()
	if eavesdropping {
		t.Error("the refused connect started a second workspace on the team that was open")
	}
}
```

A blip is not a refusal, and costs nothing either:

```go
func TestAConnectWithNoVerdictLeavesTheOpenSessionWorking(t *testing.T) {
	var srv *httptest.Server
	srv, _ = aSlackThatAnswersPerToken(t, func(token string) (int, string) {
		if token == "xoxc-one" {
			return 200, `{"ok":true,"team_id":"T1","user_id":"U1","user":"aarav","url":"` + srv.URL + `/"}`
		}
		return 500, `{"ok":false,"error":"internal_error"}`
	})
	var buf bytes.Buffer
	k := newClient(newConn(&buf))
	defer k.stop()
	k.load = func() []session {
		return []session{
			{TeamID: "T1", TeamName: "acme", Token: "xoxc-one", Cookie: "d=one", APIBase: srv.URL + "/"},
			{TeamID: "T2", TeamName: "other", Token: "xoxc-two", Cookie: "d=two", APIBase: srv.URL + "/"},
		}
	}
	if _, err := k.connect("T1"); err != nil {
		t.Fatalf("the first connect: %v", err)
	}
	was := k.current()

	if _, err := k.connect("T2"); err == nil {
		t.Fatal("a connect that got no answer from Slack was installed anyway")
	}
	if k.current() != was {
		t.Fatal("a 500 from Slack cost the session that was working")
	}
}
```

And the guard against the fix over-reaching, that a cold start with no answer still opens:

```go
func TestAConnectWithNoVerdictOnAColdStartStillOpens(t *testing.T) {
	srv, _ := aSlackThatAnswersPerToken(t, func(token string) (int, string) {
		return 500, `{"ok":false,"error":"internal_error"}`
	})
	var buf bytes.Buffer
	k := newClient(newConn(&buf))
	defer k.stop()
	k.load = func() []session {
		return []session{{TeamID: "T9", TeamName: "acme", Token: "xoxc-nine", Cookie: "d=nine", APIBase: srv.URL + "/"}}
	}
	got, err := k.connect("T9")
	if err != nil {
		t.Fatalf("a cold start with no answer from Slack: %v", err)
	}
	if k.current() == nil {
		t.Fatal("nothing is open after a cold start that got no answer")
	}
	if m, ok := got.(obj); !ok || m["state"] != "connecting" {
		t.Errorf("the cold start answered %v, wanted the session as connecting", got)
	}
}
```

Seen failing, before the fix, so the fix is the thing being tested:

- the first test fails today at `k.current() != was`: `connect` swaps to nil, so `current()` is nil.
- the second fails today too: a 500 falls through to `k.swap(w)`, so `current()` is T2.
- the third passes today by design: it is the guard, not the fix.

### what to check by eye, not by test

- `demo.go` has its own `auth.test` answer and its own connect path. Grep it for the same
  `swap(nil)`-before-the-answer order and report what it does; the fake above cannot reach it.
- the UI side is not mine. If the screen clears the open conversation on any `session` event
  whose team is not the open one, this fix will still look like a reset to the person even
  though the session survived. Note it for Opus rather than touching it.
- `listen()` against the fake answers `invalid_auth` to whatever it dials, so T1's socket is
  refused twice, says `session expired` for T1 and stops dialling (`live.go`). It does
  not cancel the workspace, which is why `was.ctx.Err()` stays nil and why `was.api.authTest`
  still answers afterwards. Do not add an assertion on the socket events here: this test is
  about the order of the swap.

## 20. what was written on 1 jan after the 04:00 window, and what it expects

Six commits, none of them compiled. The 2 jan window is their first compile, so this is the
list to read against the compiler's answer.

| commit | what it does | tests it brings |
| --- | --- | --- |
| `8f73a64` | pictures default in the saved state | a state.json with no pictures key still loads |
| `f0c8f31` | a send into a dead socket answers offline and closes it | the close is faked, and the test says so |
| `034007d` | drafts saved at most every three seconds | a throttle, not a debounce |
| `87e3d8f` | the theme written in place, write path only | no `.toml.new` is left behind |
| `b8b573c` | a picture over the limit says too large and by how much | 8 MB, once with a Content-Length and once chunked |
| `34317a1` | `user_upsert` merges by user id | two records of one person, one of another |
| `3cf6f10` | `connect` asks Slack before it changes the screen | refused, no verdict, and cold start |
| `0b2a9f3` | an upload that fails partway posts what landed | a folder second in the list; a refusal at the bytes |
| `40cd73e` | `shrink` reads pixels without an interface per pixel | same bytes both ways, plus two benchmarks |
| `f61c1be` | a download over a gigabyte stops at the limit | the copier, not the gigabyte |

What each of the new tests would fail on today, so a pass is not taken for a fact:

- the two `connect` tests for a refusal and for no verdict fail against the old order (`current()`
  is nil after a refused connect, and is the new team after a 500). The cold-start test passes
  against both orders by design: it is the guard against the fix over-reaching.
- the picture-too-large test fails against the old `LimitReader`-then-decode, which answered
  `not_a_picture`.
- the upload tests fail against the old loop: the folder case would have asked for an upload link
  for the first file, and the partway case would never call `files.completeUploadExternal`.
- the shrink test is not a fix test, it is a sameness test: it must pass before and after, and if
  it fails, the shortcut is wrong, not the picture.
- the `user_upsert` test fails against a `mergeKey` without that case: three events, not two.

What is still open, and why it is not done:

1. **One path for `emit`, §16 item 2.** The conn-level `emit` already just calls `emitWhile`
   (`ipc.go`); the second path is the workspace fallback at `live.go`, which writes straight
   out when a workspace has no queue. Tests that read the output synchronously depend on it, and
   the queue has never compiled. It waits for a green window, as §16 says.
2. **A person who cannot be looked up is asked for again on every page**, §17 item 3. Still true.
   The fix is to remember the miss for a while, and the cost of getting it wrong is a name missing
   for as long as the memory lasts, so it wants its own plan rather than a line in a batch.
3. **`meet` evicts a random person at two thousand**, §17 item 4. Still true, documented, not a bug.
4. **The flush after a command drains the workspace that is current after it**, §17 item 5. Still
   true and still harmless: a swapped-out workspace's queue is drained by its own shutdown, and a
   swap's events go through `k.out.emit` directly. It matters the moment anything else moves onto
   the queue, which is why it is written down.

## 21. a person who cannot be fetched is asked for again on every page, planned 1 jan

§17 item 3, written up because the cost of getting it wrong is a name that goes missing rather
than an error someone sees.

`know` (`client.go`) starts a `look` for every id it has not met and is not already asking
about. `look` (`client.go`) retries a rate limit three times and, for any other error, returns
without recording anything. So an id that `users.info` will never answer for - a deactivated
account, a guest from another workspace, a wrong id in a message - is asked for again by the next
page that names them. A page of two hundred messages names dozens of people, the sidecar draws a
page every few seconds while someone scrolls, and each of those is one API call.

The fix is to remember the miss for a few minutes, not forever: a person who is temporarily
unreachable is asked for again later, and a person who will never answer stops costing anything.

### the code

A field on the workspace, next to `users`:

```go
	missed map[string]time.Time // ids that could not be fetched, and when
```

A constant next to `maxCachedUsers`:

```go
	// lookAgain is how long a person who could not be fetched is left alone. Long enough that
	// scrolling a channel does not ask again on every page, short enough that a person who was
	// briefly unreachable comes back without restarting anything.
	lookAgain = 5 * time.Minute
```

`know`, after the check for someone already met:

```go
		if when, missed := w.missed[id]; missed && time.Since(when) < lookAgain {
			continue
		}
```

`look`, where it gives up on a non-rate-limit error:

```go
		if err == nil {
			w.meet(u)
			return
		}
		// a person who cannot be fetched is remembered for a while: a page that names them
		// must not ask again on the next one
		if w.ctx.Err() == nil {
			w.forget(id)
		}
		return
```

and the two small methods:

```go
// forget records that a person could not be fetched, for a while.
func (w *workspace) forget(id string) {
	w.mu.Lock()
	defer w.mu.Unlock()
	if w.missed == nil {
		w.missed = map[string]time.Time{}
	}
	if len(w.missed) >= maxCachedUsers {
		// full is forgotten whole rather than by a rule nobody can predict: they are asked
		// for again, which is what would have happened anyway
		w.missed = map[string]time.Time{}
	}
	w.missed[id] = time.Now()
}
```

`meet` drops the id from the list, inside the lock it already takes, so a person who arrives by
another route (a `user_upsert` from a page, say) is not held back by an old miss:

```go
	delete(w.missed, u.ID)
```

`newWorkspace` gets `missed: map[string]time.Time{}` in its literal, and `forget` still copes with
a workspace built by hand.

### the test

```go
func TestAPersonWhoCannotBeFetchedIsNotAskedForAgainOnEveryPage(t *testing.T) {
	srv, seen := aSlackThatAnswers(t, map[string]string{
		"users.info": `{"ok":false,"error":"user_not_found"}`,
	})
	var buf bytes.Buffer
	w := newWorkspace(session{APIBase: srv.URL + "/", Token: "xoxc-a-token", Cookie: "d=a"}, newConn(&buf))
	defer w.cancel()

	w.know("U404")
	w.know("U404") // the next page names the same person
	if got := howMany(seen(), "users.info"); got != 1 {
		t.Fatalf("users.info was asked %d times for one person who cannot be found, wanted once", got)
	}

	// and it is not forever: once the wait is over the person is asked for again
	was := lookAgain
	lookAgain = 0
	defer func() { lookAgain = was }()
	w.know("U404")
	if got := howMany(seen(), "users.info"); got != 2 {
		t.Fatalf("users.info was asked %d times after the wait was over, wanted twice", got)
	}
}
```

`howMany` is three lines over the `posted` list the fake already returns:

```go
func howMany(all []posted, method string) int {
	n := 0
	for _, call := range all {
		if call.method == method {
			n++
		}
	}
	return n
}
```

### what to check before calling it right

- `lookAgain` is a package-level `var`, not a `const`, only so the test can set it to zero. Nothing
  else in the tree should write it; if that changes, the test stops proving anything.
- the test must be seen failing before the fix: two `know` calls against the current code ask
  `users.info` twice.
- the first `know` waits for the lookup to finish (`nameWait`), so the second one runs after the
  miss is recorded. If that ever stops being true the test becomes a race, and the fix is to wait
  on the same channel `know` waits on rather than sleeping.
- a rate limit is not a miss: `look` already waits and retries three times, and recording it would
  turn a busy minute into five minutes of missing names.

## 22. `commands.go` end to end, done 1 jan

The last file in the sidecar nobody had read line by line: 1467 lines, one function per thing the UI
can ask of Slack. Six findings, one of them worth a fix before the window.

1. **A rate limit while reading saved items or the activity feed is drawn as "those messages are
   gone".** `each` runs up to six `conversations.replies` at a time and throws
   every error away: `out[i], _ = w.one(...)` in its goroutine. A `saved` screen is up to forty of those
   calls (`:1017`), an `activity` screen another forty (`:1112`), and Slack's rate limit for that
   method is per minute per workspace. When it bites, the messages are dropped from the list and
   the person is shown a saved list with holes in it, with no word about why. It is the same class
   as the picture that said "not a picture": a plausible screen that is wrong. The fix is for
   `each` to return the error it saw (or a count of what it could not read) and for the two callers
   to pass it on; a partial list plus one sentence beats a silent hole.
2. **`one` assumes `conversations.replies` with a reply's own ts answers with that reply**
   (in `one`). It asks with `ts=<reply ts>&limit=1&inclusive=true` and keeps only a message whose ts
   matches. If Slack answers with the thread's root instead - which is what that method is
   documented to take, a parent ts - then `one` finds nothing, answers `message_not_found`, and
   every reply fetched this way is dropped by `each` without a word. That covers saved replies and
   the activity feed. This cannot be settled here: it needs his account and one reply. It is the
   fifth thing to add to the list of what only a real session can answer.
3. **`findUsers` shows people the paged list hides.** The search path (in `findUsers`) appends every person
   Slack's search box returns; the paged path below it skips anyone with `Deleted` set. So a
   deactivated colleague appears when searched for by name and not when scrolled to. Either is
   defensible; having both is not.
4. **`setKeywords` shadows the `form` function with a local called `form`** (in `setKeywords`). It works, and
   it means that function cannot use the helper every other command uses. Worth renaming so the
   next reader is not caught by it.
5. **`markUnread` is `markRead` one microsecond earlier** (in `justBefore`). `justBefore` returns its input
   unchanged when the ts is not `seconds.micros`, so a malformed ts marks the message *read*, the
   opposite of what was asked, and says the wrong `last_read` back. A `bad_args` refusal would be
   the honest answer.
6. **The rest is in better shape than the size suggests.** `sidebar` runs its three calls in
   parallel and only fails on errors that will not be there next time (`passing`), keeps unread DMs
   past the fifty shown, and puts a section back if Slack's own list is broken (`inOrder`). Every
   write that is already true is treated as done rather than failed (`done` with its codes), which
   is what keeps a second click from looking like an error. The private methods each say what
   happens when they are refused, and the ones that can fall back do: `activity` falls back to
   searching for one's own mention, `boot` falls back to `users.conversations` when `client.userBoot`
   is refused.

What this read does not cover: nothing here was run. Findings 1 and 2 need a run to prove, 3 to 5
are visible in the source. Finding 1 is the one worth doing first, and it wants its own test - a
fake that answers a rate limit to one of the six and the message that comes back to the person.

## 23. `docs/protocol.md` against the code, done 1 jan

The protocol doc is the contract the UI is written against, so a place where it promises more than
the sidecar does is a bug in one of them. Four checks, one gap.

What agrees, checked rather than assumed:

- **The 8 MiB line limit.** `maxLineBytes` is 8 MiB (`maxLineBytes`), the scanner's buffer is raised to
  it (`serve`'s scanner buffer), and a write over it is refused (`ipc.go`). Without the `Buffer` call the
  scanner would stop at 64 KB, which is the usual way this doc and the code drift apart.
- **`history` is 50 by default and at most 200** (`api.go`), and nothing else pages.
- **Every event in §3 has an emitter.** `message_new` looked like it had none until the frame
  handler was read: `frame`'s `message` arm names it in a variable and emits it from there. A grep for
  `emit("message_new"` answers zero and is wrong; the check has to be for the name anywhere.
- **Reads run beside writes, eight at once** (`serve`): ordered commands go through a
  256-buffered channel to one goroutine, everything else gets a slot out of eight.

The gap:

**`ordered` covers 31 commands and the doc claims every command that changes something.** Thirteen
that change something are missing from it: `create`, `invite`, `kick`, `archive`, `move`,
`create_section`, `delete_section`, `open_dm`, `close_dm`, `add_bookmark`, `remove_bookmark`,
`remind`, `finish_reminder` (`commands.go`). Each of those runs in the eight-wide pool, so two of
them can be in flight at once and a later one can finish first: an `archive` can overtake a `rename`
of the same channel, an `invite` can overtake a `kick` of the same person.

Whether that matters is a judgement, not a fact: none of these pairs is likely to be clicked twice
in the same second, and Slack resolves the last write. But the doc says "things that change
something are done one at a time in the order they were asked for", and that is not what the code
does. Either the thirteen go into `ordered` - one line each, and the cost is that a slow
`create_section` waits behind a slow `invite` - or the doc says which commands are ordered and
which are not. I would put them in `ordered`: the promise in the doc is the better behaviour, and
the list is a map of names, so the change cannot break a caller.

Also worth knowing while reading this file: `slow` (`upload`, `save_file`) only means "no sixty
second patience", not "ordered". Two uploads can run at once, which is right, and a `send` can
overtake an upload, which the doc says is also right.

## 24. the thirteen mutating commands that can overtake each other, planned 1 jan

§23's gap, and the ruling on it: the doc's promise is the better behaviour, so the thirteen go into
`ordered` rather than the doc being weakened. One commit, after the window is green.

### the change

`ordered` (`commands.go`) gains thirteen names, one line, no other edit:

```go
	"create": true, "invite": true, "kick": true, "archive": true, "move": true,
	"create_section": true, "delete_section": true, "open_dm": true, "close_dm": true,
	"add_bookmark": true, "remove_bookmark": true, "remind": true, "finish_reminder": true,
```

What that costs: those thirteen now wait behind each other and behind a slow ordered command. None
of them is slow (all are one call), so the queue a person can build by clicking is a queue of
single calls, and the writes channel holds 256 before it blocks the reader.

What it buys: the order someone clicked in is the order Slack sees, for every command that changes
something, which is what the protocol doc has promised the UI all along.

### the test

The claim to prove is "an archive cannot overtake a rename of the same channel". Arrival order at
the fake is not enough to prove it - two concurrent requests can still arrive rename first. The
proof is that the archive does not arrive *at all* while the rename is unanswered.

```go
func TestAnArchiveCannotOvertakeARenameOfTheSameChannel(t *testing.T) {
	arrived := make(chan string, 4)
	release := make(chan struct{})
	srv := httptest.NewServer(http.HandlerFunc(func(rw http.ResponseWriter, r *http.Request) {
		_ = r.ParseForm()
		method := strings.TrimPrefix(r.URL.Path, "/api/")
		arrived <- method
		if method == "conversations.rename" {
			<-release // the rename is in Slack's hands and has not answered
		}
		rw.Header().Set("Content-Type", "application/json")
		_, _ = rw.Write([]byte(`{"ok":true,"channel":{"id":"C1","name":"renamed"}}`))
	}))
	t.Cleanup(srv.Close)

	var buf bytes.Buffer
	out := newConn(&buf)
	k := newClient(out)
	w := newWorkspace(session{TeamID: "T1", UserID: "U1", APIBase: srv.URL + "/", Token: "xoxc-a", Cookie: "d=a"}, out)
	k.open = w

	in, err := io.Pipe()
	if err != nil {
		t.Fatalf("pipe: %v", err)
	}
	go func() { _ = serve(in, out, k) }()

	rename, _ := json.Marshal(map[string]string{"channel_id": "C1", "name": "renamed"})
	archive, _ := json.Marshal(map[string]string{"channel_id": "C1"})
	fmt.Fprintf(in, `{"kind":"cmd","id":1,"cmd":"rename","args":%s}`+"\n", rename)
	if got := <-arrived; got != "conversations.rename" {
		t.Fatalf("the first call was %q", got)
	}
	fmt.Fprintf(in, `{"kind":"cmd","id":2,"cmd":"archive","args":%s}`+"\n", archive)

	select {
	case got := <-arrived:
		t.Fatalf("%q arrived while the rename was still unanswered: the two are not ordered", got)
	case <-time.After(100 * time.Millisecond):
	}

	close(release)
	select {
	case got := <-arrived:
		if got != "conversations.archive" {
			t.Errorf("after the rename answered, the next call was %q", got)
		}
	case <-time.After(2 * time.Second):
		t.Fatal("the archive never arrived after the rename answered")
	}
}
```

Seen failing before the change, which is the point: with `archive` outside `ordered`, the archive is
dispatched into the eight-wide pool and reaches the fake inside the 100 ms, so the first `select`
takes its `Fatalf` branch.

Two details that matter for the test being worth anything:

- the fake must answer `conversations.info` too, because `rename` goes through `changed`, which reads
  the channel back afterwards. The handler above answers every method the same way, which is enough
  for `changed` (it wants `channel.id`), and the arrival channel records the extra call, so the
  test should read `arrived` until it has seen `conversations.rename` rather than assuming it is
  first.
- `serve` blocks on stdin, so the pipe is never closed and the goroutine outlives the test. Close
  the writer with `t.Cleanup` and let `serve` return; `k.stop()` runs on the way out.

If either of those turns out to be more scaffolding than the claim is worth, the fallback is a
direct test of the loop's dispatch rule: `ordered["archive"]` is true, which is one line and no
behaviour, and the honest thing to write in the doc is that the overtaking is proved by reading the
code and not by a test.

## 25. `docs/ui-spec.md` against the sidecar, done 1 jan

Claims only. Nothing here touches the drawing: layout, colour, glyphs, spacing and the screens
belong to whoever writes the UI, and this read did not form an opinion about any of them. What was
checked is every place the spec says the sidecar will give the UI something.

Two entries: one thing the spec promises that the sidecar does not do, and one correction of something I wrote earlier in this section.

1. **The queue depth is right, and I said it was wrong.** `QUEUE_DEPTH` in `crates/oblak/src/ipc.rs` is 4096 and `queueDepth` in `sidecar/queue.go` is 1024, and they are two different queues: the UI's bounded channel between the reader thread and the interface, and the sidecar's own queue between the socket reader and the writer. The spec's row is about `ipc::queue`, which is the first. Both numbers are right and nothing needs changing. This paragraph used to say one of the two was wrong and that the sidecar's should be raised; that was my misreading of which queue the row named, found by reading the Rust side, and the window chain has been corrected with it.

2. **`reactions.get` is named and never called** (ui-spec §12.1, "reactions | message payload,
   `reactions.get` on demand"). Nothing in the sidecar calls it and no command exists to ask for
   it, while `docs/protocol.md` says of a Reaction "Slack can leave people out of a long list". So
   when a message has more reactors than Slack sends, the UI has a count it cannot open: the people
   behind the number cannot be fetched. The fix is one command (`reactions{channel_id, ts}`) and
   one test; it is a real hole rather than a doc slip, because the doc admits the truncation and
   then offers no way round it.

One that is doc drift rather than a hole:

- **`users.prefs.get` is named and never called** (§12.1, "prefs"). The prefs the UI draws do
  arrive - `keywords`, `groups` and `notify` come back in `sidebar`, which reads them from
  `client.userBoot` (`boot`). The table names the wrong source; the data is there.

Checked and fine, each because a grep that answers zero would have been wrong:

- **"a 60 s unread refresh after a reconnect"** (§9.2, the allowed timers). Nothing in the sidecar
  does this, and nothing needs to: it is a timer the UI is allowed to run, and `sidebar` is what
  answers it. The sidecar's own ping is real and better than the spec asks: a ping every 24 seconds
  and a 60 second read deadline reset by every frame (`socket.go`).
- **"History page 50 default, 200 max"** (§9.1) matches `api.go`, and nothing else pages.
- **`client.userBoot`, `conversations.list`, `users.conversations`, `users.channelSections.list`,
  `client.counts`, `files.info`, `pins.list`, `bookmarks.list`, `search.messages`, `search.files`,
  `users.info`, `users.list`, `users.getPresence`** are all called, in the places the table says.
- **`drafts.list`** is not called, and §12.2 already says why: it is one of the four unknowns that
  only his account can settle.
- **`imgcache`, the sidecar's channel cache, the notifier's dedupe** (§9.1, §9.2) do not exist
  here, and §9.1 already says so in its own note. The sidecar keeps no message cache at all: the
  only fixed-size map is `users` at `maxCachedUsers` (`maxCachedUsers`).

What this read cannot say: whether the spec's screens are right. That is not a question about the
sidecar, and it is not mine.

## 26. `docs/backend.md` against the sidecar, done 1 jan

The doc that says what the session can do. Read against the code, one claim is not kept, and it is
the one the doc itself warns about.

### the claim that is not kept

§4 ends with: "Reconnect: refetch unread counts and the open channel's last page. Do not pretend the
gap did not happen."

On a reconnect the sidecar emits `session{live}` and re-subscribes presence (`frame`'s `hello` arm:
`go w.watch(ids)`). It does not refetch `client.counts`, and it says nothing to the UI about the
counts being stale. A socket that dropped while someone read three channels comes back with badges
that are three channels out of date, and nothing in either process is told to fix them. The UI's
own 60 second timer after a reconnect (§9.2 of the UI spec) covers it only if the UI implements
that timer, and the sidecar cannot rely on that.

The fix is small and uses an event that already exists for exactly this: on the second and later
`hello`, emit `stale{what: "sidebar"}`. The UI already knows what to do with it - it is what the
sidecar sends when a channel is renamed or joined - and `mergeKey` already coalesces it.

```go
// in the workspace
	hellos int // frames of hello, so the first is not a reconnect

// in frame, case "hello", after w.live = true and the session event
	w.mu.Lock()
	w.hellos++
	again := w.hellos > 1
	w.mu.Unlock()
	if again {
		// a reconnect missed whatever was marked read while the socket was down: the counts
		// on screen are stale and the doc says not to pretend the gap did not happen
		emit("stale", obj{"what": "sidebar"})
	}
```

The test: a workspace whose frames are fed two `hello` frames emits exactly one
`stale{what:"sidebar"}`, on the second and not the first, and a `session` event each time. It runs
through the same fake socket frame path the other live tests use, so it does not need Slack.

Not applied: it is another unrun change, and it belongs in the window with the rest.

### what the doc claims and the code keeps

- **Two secrets, both required** (`backend.md` §2). Every call goes through `api.call`, which sets
  the token in the form and the `d` cookie on the header (`api.call`). Nothing sends one
  without the other.
- **Grid base from `auth.test`'s `url`, never hardcoded** (§2). `apiBaseFrom` (`apiBaseFrom`) turns
  the url into the base and `login` where it stores the base stores it per workspace, so a Grid workspace gets its own
  host. Tested at the auth-test base test.
- **`auth.test` is the validity check and a dead session is said, not retried forever** (§2).
  `ended(err)` covers `invalid_auth`, `not_authed` and `token_revoked`; `connect` refuses rather
  than installing, and the socket stops dialling after two refusals.
- **The login** (§5): the window opens `https://app.slack.com/client` (`login.go`, exactly), it
  polls every two seconds (`login`'s poll), gives up at ten minutes (the timeout in `main.go`), validates each
  workspace it found and keeps all of them with no picker (`login.go`), and the throwaway
  profile is removed on every path.
- **The socket** (§4): a 60 second read deadline reset by both a pong and a ping handler
  (`socket.go`), which is the shape the doc asks for. The code also pings every 24 seconds;
  the doc says Slack pings about every 30 and does not mention our own ping, so the doc is behind
  the code here rather than ahead of it.
- **`client.userBoot` is a starting picture, not a directory** (§3): `boot` falls back to
  `users.conversations` pages when it is refused, which is what that sentence means in practice.

### two housekeeping notes

- **Six endpoints §3 names are never called**: `conversations.view`, `conversations.listPrefs`,
  `drafts.create`, `drafts.list`, `reactions.list`, `reactions.get`. Four are deliberate - the
  client hydrates with `conversations.history` and `conversations.replies`, drafts are local, and
  prefs come from `client.userBoot`. `reactions.get` is the hole recorded in §25.
- **The line citations rot.** §3 cites `commands.go` for `chat.scheduleMessage`; it is at
  `commands.go` now. Every line number in these docs is a promise that the file has not moved,
  and none of them are checked by anything. Either they go, or a test checks them, and until then
  they should not be trusted when reading the doc alone.

## 27. `docs/design-queue-and-session.md` against what was built, done 1 jan

The design the queue and the socket loop were written against. Symbols, not line numbers, from here
on: a line number rots in a week and a symbol survives a refactor.

### the one that matters

**The close code is never recorded, and the design calls it the only evidence there will ever be.**
The classification table says a close code in Slack's auth range is "refused once an API answer
confirms it", and that the code should be kept because it costs nothing. What the code does:
`refused` in `socket.go` matches only a `dialError` whose status is 401 or 403. A
`websocket.CloseError` from `socket.run` is passed to `refused`, matches nothing, and is treated as
network: the loop backs off and dials again, forever, and the code Slack sent is dropped on the
floor.

What that costs: a session Slack revokes while the app is idle can reconnect forever with no
prompt, and the one piece of evidence that would settle which codes Slack uses for a revoked token
is thrown away every single time it arrives. The design's own safe branch - unknown code means
network - is right; forgetting the code is not.

The fix does not need the answer and does not guess: keep the close code on the error the loop
already has, record it, and leave the classification as it is. A field on the error, one place that
sets it, and one test that a close code survives to where the loop decides. Then a real account can
settle the table later, which is what the design asks for.

### the queue, against its own description

- **Depth.** The design says "a fixed ring of 1024 slots"; `queueDepth` is 1024, so the code follows
  this doc. The UI spec's §9.1 says 4096. The two docs disagree and the code follows this one. The
  window is going to raise it to 4096 by his ruling, and when it does, the "1024 slots" sentence here
  has to change in the same commit or this doc becomes the one that lies.
- **Ring.** It is not a ring: `queue.held` is a slice grown by `append` up to the depth and the
  oldest is dropped at the cap. Same order of memory, one allocation per push until it settles, and
  the design's "allocated once" is not what happens. Not worth changing; worth knowing.
- **Coalescing** matches the table exactly, through `mergeKey`: `stale` by `what`, `session` with no
  key, presence by user id, messages never. Plus `user_upsert` by user id, which the table does not
  list and which was added on 1 jan for the reason §17 gives. The design should record it, because
  a coalescing rule that exists only in code is the kind of thing that gets "cleaned up" later.
- **Dropping** matches, including the sentence a person reads: `sayDrops` says how many were dropped
  and that leaving the channel and coming back reloads it. Dropping happens at push time, so a
  dropped event never takes a `seq` and the client never sees a gap - the property the design says
  is worth keeping.
- **Marshalling in the writer** matches: `push` stores the event and its data, `emitWhile` marshals.

### the session state machine

Matches the table. `connecting`, `live`, `reconnecting` and `expired` all exist, and each moves on
what the table says it moves on: `frame`'s `hello` arm to `live`, the socket loop to `reconnecting`,
and `handle`'s dead-session path to `expired`. The one state the table gives a time to - "after two
minutes it also says for how long" - is not implemented: nothing in the sidecar counts how long it
has been reconnecting. That is a UI line, and the UI has no number to draw unless the sidecar sends
one. Either the design drops the sentence or `reconnecting` gains the seconds since the loop
started; I would send them, because the design's reason ("reconnecting with no end is what makes
people quit an app") is a good one and the sidecar is the only side that knows.

### housekeeping

The doc cites `apply.rs` by line number for the UI crate. Same ruling applies: name the arm, not the
line. That file is not mine to edit; the note is for whoever does.

## 28. the Rust protocol crate against the Go side, done 1 jan

Read for one question only: what does the UI's own description of a line say the Go side will send,
and does the Go side send it. Nothing about drawing.

### the finding

`oblak_protocol::Session` requires seven fields:

```rust
pub struct Session {
    pub team_id: String,
    pub team_name: String,
    pub team_domain: String,
    pub api_base: String,
    pub user_id: String,
    pub user_name: String,
    pub state: SessionState,
}
```

The Go side's `wireSession` sends five: `team_id`, `team_name`, `user_id`, `user_name`, `state`. No
`team_domain`, no `api_base`, and neither field has `#[serde(default)]`. So a real `session` event
does not deserialise into this struct: it is missing two fields that are required.

It does not break anything today, and the reason is worth writing down: nothing deserialises it.
`apply.rs` reads a session event straight out of the JSON `Value` (`text(data, "team_id")` and the
rest), so the typed struct is a description of the wire that no code uses. That is why a three-way
disagreement has sat there quietly:

- `protocol.md` says a Session is "team_id, team_name, user_id, user_name, state" - it agrees with
  the Go side.
- the Go side sends exactly that.
- the crate that calls itself "the only place that knows the shape of a line" says seven fields.

Two of the three are right, and the wrong one is the one with the authoritative comment on it.

### the plan, and why it is not applied

The fix is small: either drop `team_domain` and `api_base` from the struct, or mark them
`#[serde(default)]` and have `session.public` send them. Dropping is right unless the UI wants the
domain on the workspace card - `Session.team_domain` exists in the crate for a reason, but nothing
reads it, and `protocol.md` deliberately leaves it out. I would drop both and add the test the crate
is missing:

```rust
// written as the sidecar writes it (sidecar/wire.go, session.public), the same way the
// three reply tests above are
#[test]
fn a_session_from_the_sidecar_parses_here() {
    let text = r#"{"kind":"event","seq":4,"event":"session","data":
        {"team_id":"T1","team_name":"acme","user_id":"U1","user_name":"aarav","state":"live"}}"#;
    match serde_json::from_str::<Line>(text).unwrap() {
        Line::Event(e) => {
            let s: Session = serde_json::from_value(e.data).unwrap();
            assert_eq!(s.team_id, "T1");
            assert_eq!(s.state, SessionState::Live);
        }
        _ => panic!("not an event"),
    }
}
```

That test fails against the struct as it stands, which is the point: the crate's other three seam
tests are written from the sidecar's side and this is the fourth one, missing.

Not applied because the crate is not mine to change: it is the shared protocol, and the rule about
the UI is that I do not touch it without a word. One line from him and it is a five-minute commit.

### what matches, checked

- `PROTOCOL_VERSION` 1, `MAX_LINE_BYTES` 8 MiB, `PAGE_DEFAULT` 50, `PAGE_MAX` 200 - the same four
  numbers the Go side holds (`protocolVersion`, `maxLineBytes`, the page sizes), and the crate has a
  test pinning them.
- `WireError` is `code`, `message`, optional `retry_after`, `fatal` - exactly what `failWith` builds,
  including `fatal` only for a dead session.
- `Reply` omits `data` on a failure and `error` on a success, which is what `reply` and `fail` do.
- `Command.args` defaults to null, and the Go side reads a null `args` as "no arguments"
  (`len(cmd.Args) > 0`).

### one more thing seen while reading

`SessionState` has a fifth variant, `Dead`, which the wire never carries: the Go side sends
`connecting`, `live`, `reconnecting` and `expired`, and `protocol.md` lists the same four. `Dead` is
the UI's own word for "there is nobody to ask any more" (`app.rs`, `cut_off`). Sharing one enum for
both jobs is fine; what is not fine is a reader of the crate believing `dead` is something the
sidecar will say. A comment on the variant would do it.

## 29. the Rust store and the TUI's event handling, read for the seam, done 1 jan

Only the parts that make a claim on the sidecar: what the store expects to receive, what the TUI
reads out of an event or a reply, and what it does when a line does not parse. Nothing about drawing.

### what holds, and how it was checked

- **Every event the sidecar emits has an arm in the UI's event match**, all seventeen: session,
  login, user_upsert, presence, snooze, typing_start, message_new, message_changed, message_deleted,
  reaction, pinned, read, channel_upsert, channel_gone, elsewhere, stale, error. Nothing is sent
  that the UI drops, and nothing is handled that is never sent.
- **Every key the UI reads out of an event or a reply is a key the sidecar sends.** The list is
  short - channel, channel_id, channels, id, keywords, last_read, mention, message, name, names, on,
  open, path, presence, protocol, rgb, state, team_id, text, thread_ts, ts, unread, until, url, user,
  user_id, user_name, users, what - and each one has a sender on the other side.
- **The typed payloads are all defensive.** `WireChannel`, `WireSection`, `Message`, `Reaction` and
  `FileRef` each carry `#[serde(default)]` at the container, so a field the sidecar omits is a
  default rather than a parse failure. That matters because the sidecar omits empty fields
  everywhere (`omitempty`), including `topic`, `purpose`, `presence`, `last_read` and `notify` on a
  channel, and a section's `id` on the three sections Slack does not name.
- **The sidecar's discovery is right**: `--sidecar PATH`, then `OBLAK_SIDECAR`, then the same
  directory as the UI, then `PATH` (`main.rs`, `sidecar_path`), and the README's build line puts
  `oblak-sidecar.exe` next to the UI, which is the case that has to work.
- **The startup hello is real and nobody depends on its order**: the sidecar emits it before
  `serve` (`main.go`), and the UI also asks for it as a command, so a sidecar that failed before
  writing it still answers.
- **A reaction is a delta and the UI applies it as one**: the sidecar sends
  `{channel_id, ts, name, user_id, on}` and the UI finds the row and calls `Message::react`, matching
  an alias to the name the pill already has. The window's comment that reactions "land by replacing
  a row" is about edits; the delta path is the one that runs.

### two near-misses worth recording as discipline

1. **A serde attribute sits on the line above the struct.** I twice read a struct without its
   `#[serde(default)]` line - because the context I printed started at the struct - and twice
   concluded the sidebar and the message list could not parse real data. Both times the attribute
   was there. The rule that would have saved both: print from three lines before the struct, not
   from the struct.
2. **Two queues with two numbers are not a contradiction.** `QUEUE_DEPTH` in the UI and `queueDepth`
   in the sidecar are different queues. §25 has the correction.

### one marginal note

`Message::order_key` parses a ts into an `f64` and orders rows by it. An `f64` holds about 15 to 16
significant digits and a Slack ts at 1.7e9 carries 16, so the resolution is roughly a quarter of a
microsecond against Slack's microsecond fractions: two messages a microsecond apart still sort
correctly, and two messages a hundred nanoseconds apart cannot exist because Slack's fractions are
microseconds. It works, and it works by about a factor of four. If the window ever needs a tie
breaker, compare the ts as two integers rather than as a float; there is no bug today.

## 30. `each` throws every error away, done 1 jan (heading corrected 2 jan)

§22's finding, written up because it needs a run to prove and because the fix has a limit that should
be said out loud.

`each` reads many messages at once - six at a time - and keeps only the ones that came back:
`out[i], _ = w.one(...)`. A rate limit in the middle of a saved list or an activity feed therefore
looks exactly like a message that is gone, and the person gets a screen with holes and no word about
why. Two screens pay for it: `saved` (up to forty calls) and `activity` (another forty), and
Slack's limit for `conversations.replies` is per minute per workspace.

### what not to do

Returning the error from `each` would lose the whole screen to explain one missing row, which is
worse than the hole. The list stays; the missing ones are said.

### the design

Count what failed and why, after the goroutines finish, and say it once:

```go
func (w *workspace) each(ctx context.Context, at [][2]string) []wireMessage {
	out := make([]wireMessage, len(at))
	errs := make([]error, len(at))
	... // the same six-wide loop, with errs[i] = err instead of discarding it
	all.Wait()

	gone, limited, other := 0, 0, 0
	for _, err := range errs {
		var rl *rateLimit
		switch {
		case err == nil:
		case said(err, "message_not_found"):
			gone++
		case errors.As(err, &rl):
			limited++
		default:
			other++
		}
	}
	// a message that is gone is not a problem: the list is allowed to be shorter than the
	// ids it was asked for. A rate limit is the app's problem and has to be said.
	if limited+other > 0 {
		w.emit("error", obj{"code": "partial", "message": sentence(limited, other, len(at))})
	}
	...
}
```

`sentence` says the dominant reason, in the words the person needs:

- all rate limits: `"3 of the 40 messages here could not be read: slack is rate limiting us"`
- anything else: `"3 of the 40 messages here could not be read"`
- both: the rate-limit sentence, because that is the one with a cause worth knowing.

The UI already puts an `error` event on the status line (`apply.rs`, the `"error"` arm), so this
needs no UI change and no new key.

### the limit, said plainly

An `error` event is one line on the status bar, not a marker beside the row that is missing. So the
person is told the list is short and why, and not which row. A row-level marker needs the UI to draw
one, which is not mine. That is the honest reach of a sidecar-only fix, and it is much better than
silence: today the screen looks complete.

### the test

A `saved` reply with two items where the fake answers `conversations.replies` with a 429 and a
`Retry-After` for one ts and a message for the other. Then:

- the reply is `ok` and carries exactly the one message that came back, because losing the screen is
  the thing the design avoids;
- one `error` event was emitted and its message contains `rate limiting`;
- a second `saved` where the failing answer is `message_not_found` emits no `error` at all, because
  a gone message is not a fault.

The fake needs to answer by `ts`, which `aSlackThatAnswers` cannot: the test wants the same
`posted`-shaped handler `aSlackThatAnswersPerToken` uses, keyed on `r.PostForm.Get("ts")`. That
helper already exists from §19's work and is the reason this test is cheap now.

### applied

`79809ce`, the same day, with two differences from the sketch above and both of them smaller: the
sentence is built inline in `sayWhatCouldNotBeRead` rather than through a `sentence` helper, and
the count is `limited+other` against `len(errs)`, so the wording is "3 of the 40 messages here
could not be read: slack is rate limiting us" exactly as designed.

`partial_test.go` holds both cases: a `saved` whose replies are one 429 with a `Retry-After` and
one message, where the reply still carries the message that came back and one `error` event
mentions rate limiting; and one where the failing answer is `message_not_found`, where nothing is
said at all, because a gone message is not a fault.

this section said "not applied" for six hours after it was applied. that is its own small lesson
and the reason section 32 exists: a document that describes a plan has to be updated when the plan
lands, or the next reader trusts it and the work looks undone.

## 31. the client's half of the same seam

29 read the store's half and 30 the sidecar's. this is the binary's: `main.rs`, `ipc.rs`,
`kept.rs`. the question is the same one turned around - where does the client assume something
of the sidecar that the sidecar never promised. read only, nothing run, and every finding says
what a run would prove. five findings and a list of what it already gets right.

### 31.1 an answer that never comes is never noticed

`app.pending` is a `HashMap<u64, Ask>` that only ever loses a member in two ways: a reply with
that id arrives (`apply.rs:181`, `:186`), or `refuse()` drains it (`apply.rs:1064`). there is no
deadline on it anywhere. `tries` is not one - it counts rate-limit retries and stops at four.

so an ask whose reply is lost stays pending for the life of the session, and what it was
blocking stays blocked:

- a `history` that never comes leaves `app.paging = true`, and `page()` returns early on
  `paging` for ever. scrolling to the top of that channel asks for nothing more, and nothing
  says why.
- a card's `waiting` stays on, so the card spins.
- a message stays at `Sending::Sending`, drawn as the ellipsis in `icons.rs`, instead of being
  marked failed or coming back as unsent.

two places produce a lost reply, and both are reachable:

1. the sidecar's `put` refuses a frame over `maxLineBytes` and returns before writing anything
   (`ipc.go:72`), so the reply to that id is not written. this one is already handled: the
   command loop answers the same id with `too_large` when its reply could not be written
   (`client.go:139`, `:140`), and that reply is small enough to go out. checked while writing
   this, and it corrects what i expected.
2. the client drops a line it cannot parse without a word: `Err(IpcError::BadJson(_)) => {}`
   in `ipc.rs`. a truncated or corrupt reply is silently discarded, and its id is lost with it.

both sides use 8 MiB today - `MAX_LINE_BYTES` in `oblak-protocol/src/lib.rs:13`, `maxLineBytes`
in `ipc.go:17` - so the numbers agree. nothing ties them together. the rust constant is pinned
by a test; the go one is only used by a test, so a change on the go side alone would not be
caught, and the symptom would be a stuck ask rather than a failed test.

the fix, and what this branch actually has of it (measured 2 jan):

- `Ask` carries `sent: Option<Instant>`, set in `App::sent`, which is the one place an ask goes
  out and so the only place that could know when.
- `App::tick` gives up on any ask older than its patience: twenty seconds for a screen, ninety
  for a send and an upload, because a send given up on while it was in fact on its way would
  come back as a draft and then again as its own echo.
- giving up goes through `refused()` with a `no_answer` error, and that is the point of it: that
  is the one path that already lets go of what an ask was holding. a `history` clears `paging`
  so the channel pages again, a card clears `waiting`, a send keeps its text. one sentence on
  the status line says what happened, and it is said once because the ask is out of `pending`
  by then.
- a reply that arrives after the deadline is the one thing this does not handle, and it was
  written down wrongly the first time. `apply_line` answers an unknown id only when the app is
  not live (`let guess = (!app.live).then(...)`), so in a live session a reply for an ask that was
  given up on is dropped without a word. for a `send` that is harmless - the socket's own echo
  carries the `client_id` and puts the message right - but for a `history` the page is lost and
  the channel has to be scrolled again. the fix is to remember the ids that were given up on and
  shape a reply for one of them the same way the `--fake` path does; applied since: `App.gave_up` keeps a given-up ask by id,
  bounded to 32, and `apply_line` answers a reply from it before falling back to the shape guess.
  the kept ask is the real one, so its args are the real args: a late page is applied to the
  channel it was asked for, and `history`'s own guard drops it if that channel has been left.
  one test gives up on an ask ten minutes old and then delivers its page.

**what is on this branch, read at `app.rs:3832-3842` and swept for by name:** the field `sent:`
`Option<Instant>` exists, and its comment says it is there so that an ask which is never answered can
be given up on. **Nothing sets it.** `App::ask` and `App::ask_sent` both build `Ask::default()`, so
every ask carries `None`, and there is no `gave_up`, no patience constant, no give-up pass in `tick`,
and no `no_answer` anywhere in the tree. So the paragraph above describes a fix that is not here: the
field and its comment are the whole of it, which is this project's fault family once more - a thing
written, commented as if it worked, and connected to nothing.

the work it breaks into, in order: (1) `App::sent` sets `sent: Some(Instant::now())`, which is one
line and makes the field mean what its comment says; (2) a give-up pass in the frame tick that takes
any ask older than its patience - twenty seconds for a screen, ninety for a send or an upload - and
puts it through the refusal path with `no_answer`; (3) `App.gave_up`, bounded to 32, so a reply that
arrives after the deadline is still read rather than dropped in a live session, which is the one thing
this design does not otherwise handle. (1) is safe alone; (2) is what makes the screens stop lying;
(3) is what keeps a slow page from being thrown away.

**applied the same afternoon, 2 jan:** step one at `bd63abd` (`App::sent` sets the moment); steps two
and three at `2946a8b` (`patience`, `give_up_on_silence`, `App.gave_up` bounded to 32, and
`apply_line` looking in `gave_up` when `pending` has nothing); and the drain both of them hang off at
`621ca06`, which was not part of this design because nobody had noticed that nothing drained the due
queue at all - `later` pushed, three places cancelled, and no frame ever fired one. A card's typed
query and a name lookup were both dead for that reason, not this one.


the sidecar half needs nothing: `client.go:139` already answers an id whose reply could not be
written with `too_large`.

what a run would prove: a fake sidecar that answers one `history` and swallows the next. today
the page never loads again. after this the status line says the answer did not come, and the
channel asks again. the test plants an ask ten minutes old rather than sleeping for one, and a
second test checks that a fresh ask is left alone.

### 31.2 quitting does not do what a dead sidecar does

the two paths are not the same, and the difference is a message the person typed.

when the sidecar dies, `Input::Gone` reaches `run`, which clears `wire.ipc` and calls
`app.cut_off(..)` (`main.rs:288`). `cut_off` calls `refuse()`, and `refused()` treats a `send`
with care: it finds the message by `client_id` and marks it failed, or, if it is not on screen,
puts the text back through `app.unsent` (`apply.rs:418`). nothing typed is lost.

when oblak quits there is no `refuse()` anywhere. `run` returns, `app.leave()` and `kept.save`
run (`main.rs:89`), `give_back` gives the terminal back, the process exits, and `Ipc::drop`
closes stdin, waits up to 300 ms (twenty sleeps of 15 ms), then kills the child. anything still
in `app.pending` at that moment is dropped without being looked at, and anything the sidecar had
not yet answered is gone with it.

that is a narrow window and a real one: type a message, press enter, press ctrl-c. the send is
in the pipe; the sidecar may not have reached slack; the terminal is already being given back.
the person believes they sent it.

`Ipc::drop` also kills at 300 ms whether or not the writer thread has finished. the channel is
drained first - `self.lines = closed` drops the sender and the thread still yields what was
buffered - so the bytes do reach stdin in the ordinary case. it is not guaranteed, and nothing
waits to find out.

what a run would prove: a fake sidecar that reads a `send` and never answers. type, quit, and
see whether anything is on disk about it. today nothing is.

the fix is smaller than the choice above first looked, because `leave()` was already being
called after the loop and it already does the right thing with a failed message: `gather()`
pulls every `Failed` message out of the list and puts its text back through `unsent()`, which
lands in that channel's draft, and `keep_drafts()` then puts it in `state.json`. the one thing
missing was that nothing had marked the message failed, because `refuse()` was never called.

so the fix is one call, inside a function that owns the order:

```rust
pub fn close(&mut self, app: &mut App) -> Option<String> {
    app.refuse();   // nothing will answer now
    app.leave();    // so what was on its way goes back to where it was written
    self.save(app)
}
```

`main.rs` calls `kept.close(&mut app)` where it used to call `leave` then `save`. the test calls
`close` itself, so deleting the `refuse()` line makes it fail - which is the point of testing
the sequence and not the mechanism. applied, unproven, and in the 04:00 window's chain.

**measured 2 jan, on this branch:** applied. `Kept::close` (`kept.rs:127-134`) calls `refuse`, then
`keep_drafts`, then `leave`, then `save`, and `main.rs:1582` calls it on the way out. Unproven:
nothing in this tree has run since 09:00.

### 31.3 a sidecar that closes stdout and stays alive is never reported dead

in `ipc.rs` the reader thread ends its loop when stdout closes, then does
`complaints.join()` before sending `Input::Gone`. `complaints` is the stderr thread, and it
ends only when stderr closes or the child exits.

a child that closes stdout and keeps running - hung, or crashed with a grandchild holding the
handle - therefore never produces `Gone`. the client stays `live`, the frame loop sits at
`STILL`, and the screen waits for answers that cannot come. the person sees a still window, not
a dead session.

the fix, applied: the last complaint lives in an `Arc<Mutex<String>>` that the stderr thread
writes and the reader thread reads, so `join` is off the path to `Gone` entirely. a crash writes
its last words before it exits, so the reader gives them ten turns of fifteen milliseconds and
then says whatever it has - bounded, and never as long as the child is alive. the two tests count
the turns instead of sleeping through them: one checks that a complaint arriving on the third
look is what the news says, the other that a child which never complains costs exactly the bound
and no more.

what a run would prove: a fake sidecar that prints nothing, closes stdout and sleeps ten
seconds. today the window stays quiet; it should say the sidecar stopped.

**measured 2 jan, on this branch:** the fault is not here, and neither is the code this section
describes. There is no `complaints` thread, no `Input::Gone` and no `Arc<Mutex<String>>` anywhere in
the tree. This branch reads a closed stdout as `ipc::Drain::Closed` from `next()`, and `main.rs:348-352`
turns that into `sidecar_dead` whatever the child is doing - so a sidecar that closes stdout and stays
alive is noticed here. The section stays as the record of the tree it was written about.

### 31.4 what the client tells slack you have read, and when it does not

`mark_read` (`apply.rs:1138`) fires only when all of these hold: the window is focused, the
channel is scrolled to the bottom, no newer messages are waiting, the page is loaded, the row is
one the person is a member of, and the last finished message is newer than the row's `last_read`.

so the ordinary reading of a busy channel - scroll up, read, leave - never marks it read on
slack, and the badge stays on the phone. the same is true of a channel that arrives while the
terminal is in the background. that is defensible: you have not read what you have not seen at
the bottom. it is not written down anywhere, and it is the sort of thing that looks like a bug
from the other device.

`last_in` in `state.json` is a second, local notion - the last open channel per workspace - and
it only decides where the cursor starts next time. it is not slack's read mark and is not
compared with it.

the fix, applied: one paragraph in `docs/protocol.md` after the command table, saying when the
client asks and when it deliberately does not. it sits with the commands because the client is
their only caller, and because this is the kind of thing that looks like a bug from the other
device.

### 31.5 what it already gets right

worth writing down, because four of the five above are faults and the balance matters:

- the turn number. a line from a sidecar that has been replaced carries the old turn and is
  ignored (`main.rs:287`), so a dying sidecar's last words cannot be taken for its successor's.
- `kept.save` runs before `give_back`, so a draft is on disk before the terminal is given back,
  which is the order that matters when the write is the slow part.
- `aside()` keeps a state file that cannot be read, under `.bad`, and refuses to write over it
  if it cannot even be moved. a corrupt file never costs the drafts in it.
- the queue is bounded at 4096 and a thread does the writing, so a sidecar that is behind holds
  a thread and never the interface. the same thread is why a full pipe cannot stall a frame.
- `next_line` reads at most the limit plus one byte, so a sidecar that never sends a newline
  cannot make the client eat memory.

### what is left

31.1 and 31.2 are the two that can lose something a person cares about: an answer, and a
message. 31.3 is a still window where there should be a sentence. 31.4 is a paragraph. 31.5
needs nothing.

all four are applied and none of them is proven. 31.1's deadline is in `apply.rs`, 31.2's
`Kept::close` in `kept.rs`, 31.3's `last_words` in `ipc.rs`, and 31.4 is a paragraph in
`protocol.md`. every code change carries a test written without a compiler, so the 04:00 window
is the first time any of it is checked. 31.5 needed nothing.

with this the seam is read from all three ends - the store (29), the sidecar (30), the binary
(31) - and the five findings here are the only places where one end assumes something the other
never promised.

## 32. the unproven batch, and where it would break first

**measured on this branch, 2 jan:** of the four code items this section is about, two are here and
two are not as described. 31.2 is here (`Kept::close`, `kept.rs:127-134`) and 31.4 is here
(`protocol.md:128-129`). 31.1's deadline was **absent** on this branch until it went in this
afternoon (`bd63abd`, `2946a8b`); 31.3's `last_words` does not exist at all, because this branch
reads a closed stdout as `ipc::Drain::Closed` instead of joining a stderr thread. The name check
below - `PATIENCE`, `no_answer`, `last_words`, `LAST_WORDS_TURNS` - finds none of them in this tree,
which is how that was noticed. So the list is a record of the other tree's window; what this
branch needs checked first is the reply-arms port (section 29) and the two things added today.


everything written today has been written without a compiler. this is the list of what could
break in the window, in the order it is likely to, with what was checked by reading so the window
does not have to check it again. it is not a substitute for the compiler; it is what can be done
before one is allowed to run.

### what was checked by reading, and holds

- imports. `Instant` is already imported in `app.rs` (`use std::time::{Duration, Instant}`), and
  `Duration` in `apply.rs`. nothing new was imported for the deadline.
- name collisions, which is how the last batch of written-but-uncompiled code failed. `close` on
  `Kept` collides with nothing - `App` has `close_thread` and `close_overlay`, different type,
  different name. `patience`, `no_answer`, `last_words`, `LAST_WORDS_TURNS` and `PATIENCE` each
  appear once in the workspace, checked across every `.rs` file.
- every `Ask { .. }` literal in the tree already ends in `..Ask::default()`, thirteen of them, so
  the new `sent` field cannot break a construction. `Option<Instant>` satisfies the three derives
  on `Ask` (`Default`, `Clone`, `PartialEq`) - `Instant` is `Copy`, so the `is_some_and` in the
  filter takes a copy rather than moving out of a borrow.
- `kept` is already a `mut` binding in `main.rs`, because `save` took `&mut self` before `close`
  did.
- the sweep in `tick` is placed before the `if !self.live { return; }` on purpose: a dead sidecar
  has already had `refuse()` called on it, so the sweep finds nothing, and a live one that has
  gone quiet is exactly the case this is for.

### what could break first, in order

1. `apply.rs`'s two tests build `App::new("x")`, which may have `live == false`. `tick` then
   returns right after the sweep, which is what the tests want; but if the window finds the sweep
   has been put after the `live` check, the first test fails on `paging`. the fix is to move the
   call, not to soften the assertion.
2. `kept.rs`'s test reaches `oblak_tui::app::Ask` from outside the tui crate. `app` is a public
   module and `Ask` is `pub` with `pub` fields, checked; the fixture app must also open `C2` and
   not be editing, which the existing tests in that module already depend on.
3. `ipc.rs`: `last_words` is called with a closure that sleeps, and the `Arc<Mutex<String>>` is
   moved into the stderr thread while the reader thread holds a clone. if the borrow checker
   objects, the shape it wants is a second clone before the move, not a `static`.
4. `sidecar/small_test.go` has never been through gofmt. it is the first step in the window for
   that reason, and a formatting diff is not a finding.
5. the deleted-person test answers `search.modules` with `items` as a list of people, which is
   what `find` unmarshals into `[]slackUser`; the field it depends on is `deleted`. if the fake's
   shape is wrong the test fails on the count, which is the assertion doing its job.

### the honest limit

this page can tell the window where to look first. it cannot tell anyone that any of it works.
twenty-four commits today and not one of them compiled, which is the same criticism rulack earned
and the reason `docs/rulack.md` exists. the difference is that these are written to be broken by
the compiler on purpose, one small thing at a time, rather than a thousand lines at once.

## 33. apply.rs, where a line becomes a screen

this is the only place a wire payload becomes something the interface draws, so a field read
wrongly here is a wrong screen with no error anywhere - which is worse than a crash, because
nothing tells anybody. read end to end at last, 1,502 lines, with the sidecar's side checked
wherever a claim depended on it.

### the policy it follows, and follows consistently

every payload struct is `#[serde(default)]`, every field Slack might leave out is an `Option`, and
every conversion filters rather than panics: `meet` drops a user with no id, `upsert` returns
`None` for a channel with no id, `history` and `thread` do nothing at all when the payload does
not parse. `apply_line` ignores an event it has never heard of on purpose, and a reply with no
`data` is answered against `Value::Null` rather than skipped. that is rule 1 of the six, applied
without exception.

the one piece of invention is deliberate and small: a reply that arrives when nothing is waiting
(`or(guess)`) is matched to a command by the shape of its data - `sections`, `messages`,
`replies` - and only when the app is not live, which is the `--fake` path. a file of lines has no
questions in it.

### what it gets right, worth naming

- `insert()` is the only place a message joins a list, and it dedupes by ts or by `client_id`, so
  an echo, a reply and a socket event for the same message cannot make two rows.
- `history()`'s `meets` rule: a page that overlaps what is held replaces only the range it covers,
  so a message deleted meanwhile goes and the rest of the list is not thrown away. a page that
  does not overlap replaces everything, which is the only honest thing to do.
- `arrive()` counts unread behind an `order_key` guard, so a duplicate cannot be counted twice,
  and an own message sets the row's `last_read` forward instead of adding to the count.
- `first_unread()` falls back to `len - unread` when there is no `last_read`, which is the only
  way to place the unread line in a channel that has never been read here.
- the `moving` filter in `apply_line` drops every event except `session`, `login`, `error` and
  `elsewhere` while a workspace switch is in flight, so a half-switched screen cannot be painted.

### finding 1: a reply that nothing handles is a reply nobody sees

`answered()` ends in `_ => app.fill_card(ask, data)`. when the ask has no card, `fill_card` does
nothing, so any command without its own arm is answered into silence. the list today: `archive`,
`leave`, `kick`, `invite`, `set_topic`, `set_purpose`, `close_dm`, `snooze`, `set_status`,
`set_presence`, `set_profile`, `remind`, `save`, `unsave`, `pin`, `unpin`, `subscribe_thread`,
`threads`, `activity`, `search`, `files`, `upload`.

for most of them the silence is right, because the socket carries the visible effect, and that is
checkable in `live.go`: `channel_joined`, `channel_rename`, `channel_unarchive` and the
`channel_topic` / `channel_purpose` / `channel_name` subtypes all call `refresh`, which emits
`channel_upsert`; `channel_left`, `channel_archive`, `channel_deleted` and the `im_close` family
emit `channel_gone`; `star_added`, `pref_change` and the `channel_section` family emit
`stale{sidebar}`, which the client answers by asking again. so archive, leave, topic, purpose and
rename all reach the screen through the socket and not through the reply.

two are left with no route at all: `invite` and `kick`. neither has an arm, neither produces a
socket event that calls `refresh`, and neither is in the list that asks for the sidebar again. a
member count on screen stays as it was until something else refreshes the channel. that is a
small wrong screen rather than a lost action, and the fix is one arm: `"invite" | "kick" =>
app.ask("channel_info", json!({"channel_id": ...}))`.

### finding 2: two places write `last_read` from the wire without checking it is there

`mark_unread`'s arm sets `row.last_read = text(data, "last_read")`, and the `read` event does the
same. an absent field is `""`, which wipes the read position - and an empty `last_read` parses as
`0.0`, so every message becomes newer than it and the row is re-marked read at the next
opportunity.

it is safe today, and only because the other process always sends it: `commands.go:1161` answers
`obj{"last_read": in.TS}` and `live.go:242` emits `last_read: e.TS`. so the safety of this field
lives in the sidecar, one process away from the code that depends on it, and nothing in either
process says so. the fix is to keep the old value when the new one is empty, which is what
`upsert()` already does for the same field.

### finding 3: a mention is matched by prefix

`meant_for_us` asks `message.text.contains(&format!("<@{}", app.me))`. a text that mentions
`<@U123ABCD` contains `<@U123ABC`, so an id that is a prefix of another counts as a mention of
us. inside one workspace every id is the same generation and the same length, so this cannot bite
in practice - it would bite on a hand-written payload, which is exactly what the fake is. a
boundary check is one line and belongs with the same tidy-up as finding 2.

### finding 4: the fake path can lose a thread

`thread()` returns early unless the open channel is the payload's channel. in a `--fake` file the
thread can come before the sidebar that opens its channel, and then it is dropped. the real path
is unaffected, because a thread is only ever asked for from an open channel. it matters because
`--fake` is how the interface is tested end to end without Slack, so a fixture that puts the
thread first silently draws nothing.

### what a run would prove, and what only a workspace would

findings 1 and 2 are wrong screens that a fake can prove in one test each: a `channel_info`
answered after an `invite` with no member count on screen, and a `read` event with no `last_read`
leaving the row's position alone. findings 3 and 4 are one-line hardenings with no visible
symptom today.

nothing here found a field read wrongly that is wrong on a real screen right now. that is a
smaller result than the section started out to find, and it is the true one: the decode layer is
the most careful code in this repository, and its weakness is not in what it reads but in the two
places where it silently does nothing.

### applied after writing this

1, 2 and 3 are fixed in the tree. `invite` and `kick` ask for their channel again. `mark_unread`
and the `read` event keep the position they had when the wire carries none. a mention is matched
with `mentions()`, so an id that merely starts the same way is somebody else, and the six cases
of that are a test with literals rather than a message built in the fixture.

finding 4 is left alone: it only affects the `--fake` path, and the fix belongs in the fixture
that puts a thread before its sidebar, not in loosening a guard that protects the real path.

**measured on this branch, 2 jan:** of the three fixes this section says were applied, one was not
here, one was half here, and one is here under another name.

- finding 1 (`invite` and `kick` ask for their channel again) was **absent**: neither command had an
  arm, and neither produces a socket event that refreshes the channel. In now, at `8ab90b7`.
- finding 2 (a `last_read` that arrives empty keeps the old position) was **half**: the `read` event
  had the guard (`apply.rs:2001`) and the `mark_unread` arm did not - and that arm is one this branch
  only got today, with the reply-arms port. In now, at `d854caa`.
- finding 3 (a mention matched by boundary rather than prefix) is here under **another name**: this
  branch's matcher is `App::mentions_me` (`app.rs:3705`), which checks the boundary and also takes
  the keyword list, so searching for `mentions()` finds nothing and the fix is present.
- finding 4 is left alone, as the section says, because it only affects the `--fake` path.

## 34. the store crate is not the store

**measured on this branch, 2 jan: the difference runs the other way.** Here the store is what the
screen reads. `App.store` is an `oblak_store::Store` (`app.rs:948`), written through
`self.store.channel_mut(...)` in `app.rs`, `apply.rs` and `keymap.rs`, its cap set at startup
(`main.rs:285`) and from the settings row (`keymap.rs:1242`), and `scale.rs` exercises `Store` and
`ChannelWindow` directly, including the two-hundred-channel hold. `App::messages()` reads the open
channel's window rather than a `Vec` field, and a page of history is built into `Message`s and put in
the store (`apply.rs:2998`).

So the choice this section puts to the owner is already made on this branch, in the direction it
prefers: option 2, the store is the source of truth. What is still true here is smaller - the
`client_id` dedupe lives in `App::push_message` (`app.rs:3312`) rather than in the window, whose
`place()` matches on ts alone (`window.rs:61-65`), so the window would show an optimistic message and
its echo as two rows if anything inserted through it directly. Nothing does today.


`crates/oblak-store/src/lib.rs` opens with this:

> The store is the only source of truth for the screen: a redraw reads the store, never the
> network. It holds a bounded window per channel (see docs/memory.md, rule 1) and nothing else
> grows.

and `window.rs` opens with "`Window::insert` is the only way in". neither sentence is true of the
code that ships. this section is the grep that says so, and it is the plainest false claim found
in the repository so far.

### what the tree actually uses

every `oblak_store` import in the workspace, in full:

```
crates\oblak-tui\src\ui\talk.rs:13      use oblak_store::{FileRef, Message, Sending};
crates\oblak-tui\src\ui\tests.rs:4      use oblak_store::{FileRef, Message, Reaction, Sending};
crates\oblak-tui\src\app.rs:11           use oblak_store::{DEFAULT_CAP, Message, Sending};
crates\oblak-tui\src\apply.rs:10         use oblak_store::{DEFAULT_CAP, HARD_CAP, Message, Sending};
crates\oblak-tui\src\cards.rs:14          use oblak_store::{Message, Sending};
crates\oblak-tui\src\complete.rs:11       use oblak_store::{Message, Sending};
crates\oblak-tui\src\keymap.rs:11         use oblak_store::{Message, Sending};
```

seven files, and not one of them imports `Store` or `ChannelWindow`. `Store` appears in exactly
two places in the whole tree: its own definition and its own tests. `ChannelWindow` is the same,
plus the one line in `lib.rs` that re-exports it.

what holds the messages instead is `App`: `messages: Vec<Message>` and `replies.messages:
Vec<Message>` in `app.rs`, with the dedupe and the ordering done by `apply.rs`'s own `insert()`,
and the caps applied by hand where they are needed - `arrive()` trims to `DEFAULT_CAP` when the
live end is on screen, `page()` refuses to ask for more past `HARD_CAP`. that is a working design.
it is simply not the one the store crate describes, and the store crate is not part of it.

### why this is worth a section

the two implementations have already drifted, and the drift is in the interesting direction. the
one that ships, `apply.rs::insert`, dedupes by ts *or* `client_id`, which is what makes an
optimistic message and its echo one row. the one with the doc comment, `ChannelWindow::insert`,
dedupes by ts alone, so it would show a message twice. the code with no doc is the better code,
and the code with the doc is dead.

the six tests in that crate - two in `lib.rs`, four in `window.rs` - test nothing the client runs.
they are green, they are counted, and they prove nothing about the shipped client. that is the
rulack pattern of test count as currency, sitting in the one crate whose doc is most confident.

### what i would do about it

two honest endings, and the choice is his because one of them changes the shape of the UI's
state:

1. delete `Store` and `ChannelWindow`, keep the crate as the message types and the two caps, and
   rewrite the crate doc to say exactly that. six tests go with them. nothing else changes,
   because nothing calls them.
2. move `App.messages` and `App.replies.messages` into `ChannelWindow`, and give `insert()` the
   `client_id` rule it is missing. that is the design the docs describe and it is a better one,
   but it touches the UI's state and the whole apply path, so it is a window of its own.

until one of them happens the doc comment has to stop claiming what the code does not do, which
is rule 4 of his six: every doc claim tested or marked unverified.

### one smaller thing, for the record

`Message::order_key()` parses the ts into an `f64`. an epoch second needs 31 bits and the
fraction gets what is left of 52, so the resolution is a bit under a microsecond. Slack's ts is
unique per microsecond inside a channel, so two messages cannot collide in practice; the value is
only used to order and to test ranges, and a collision would put two messages in the same place
rather than in the wrong order. noted because it is the kind of thing that reads as exact and is
not, not because it needs changing.

### what happened

option 1, taken the same evening: `Store`, `ChannelWindow`, `window.rs` and their six tests are
deleted, and the two caps moved into `lib.rs`. the crate doc now says what the crate is - the
message types and the two numbers - says why the store went, and points at this section so the
next person to open it meets the reason instead of rediscovering it. the deletion needed no
compiler to be right, only to be built.

option 2 is queued rather than dropped: one real `ChannelWindow` holding `App`'s two lists and
the `client_id` dedupe. it changes the shape of the UI's state, and the thing that should decide
it is a real workspace - which is the same sign-in that would settle four other questions in this
document.

## 35. keymap.rs, the keys and what they do without asking

**measured on this branch, 2 jan:** two of the three are not here, and one is in now.

- 35.1 (a confirmation before Enter joins a channel the person is not in) was **absent**, and is
  in now at `5a76041`: `Do::Confirm` is the type for it and says so in its own comment ("joining a
  channel is the case this exists for"), and nothing raised it from the composer. janem's client
  raises the same confirmation for the same key, so the two can be compared line for line; this is
  the branch's copy of that behaviour, not a new decision.
- 35.2 (`hold_status` keeps a rate-limit sentence on screen until it resolves) has **no premise
  here**: there is no single `app.status.clear()` at the top of `handle`, the clears are per arm
  (`keymap.rs:791`, `:828`, and others), so a held status has nothing to be held against. What this
  branch has instead is that a rate-limit sentence survives until a key in the same arm clears it,
  which is the behaviour the section wanted, arrived at differently.
- 35.3 (mark read from the sidebar uses the newest message rather than this clock) was **absent**:
  `Do::ReadAll` built one ts from `chrono::Utc::now()` for every row (`cards.rs:704`). In now, at
  `60ad4fe`, with the store's newest message per channel and the clock only where the store holds
  nothing for it.


894 lines of input handling, and the first thing to say is that it is the best-behaved file in the
repository about its own claims: the help overlay is not a document, it is `HELP` at the top of
this file, and it is the only thing the overlay reads. so the help cannot describe a key the code
does not have. that is rule 4 applied by construction, and it is worth copying everywhere else.

the findings are about three keys that do something a person would not expect, and one that
removes a sentence too soon.

### 35.1 enter joins a channel you are not in, and everybody sees it

`composer_keys` looks at the open channel before it looks at the key:

```rust
let outside = app.open_row().filter(|row| !row.member).map(|row| row.id.clone());
...
KeyCode::Enter => match outside {
    Some(channel) => app.ask_and("join", json!({"channel_id": channel}), "you are in"),
    None => app.send(alt),
},
```

so in a channel the person is not a member of, Enter does not send and does not refuse: it joins.
no card, no question, one keystroke. and joining is not private - everybody in that channel sees
somebody arrive, and it changes what Slack sends them from then on.

how a non-member channel comes to be open is worth stating, because it is not exotic. `gone()`
keeps a channel that has left the sidebar - one that was left, or archived, or where the person
was removed - and it can still be opened and looked at. that is the right design: a link to a
channel should show you the channel. but then a Tab to the composer and an Enter puts you back in
a channel you deliberately left, and the only trace is the row moving back into the sidebar.

what a run would prove: leave a channel, open it again from a link, press Tab then Enter, and ask
whether `join` went out. it will.

### 35.1 applied

`Do::Sure` already asks first and already puts the cursor on "No, leave it", but its question was
`&'static str`, so it could not name the channel. it is `String` now - a confirmation that cannot
say what it confirms is the same defect in a smaller place - and the seven call sites take
`.into()`. Enter in a channel the person is not in runs `Sure("Join #x? everybody in it will see
you join")` around the same `Do::Ask("join")`, so nothing is joined without a deliberate move and
Esc closes the card with the row still open and the outbox still empty.

three tests, and they drive `handle()` rather than `composer_keys`, which is the difference
between testing the keys and testing a function the keys call: the card names the channel and
nothing has been asked of Slack; Up then Enter puts `join` with that channel in the outbox; Esc
leaves the outbox empty and the channel open; and a channel you are in still sends with no card.

### 35.2 the status line is cleared by any key, including a refusal that has not been read

`handle` starts with `app.status.clear()`, and the comment says why: "a line that was said is
there until the next key". that is right for a confirmation - "copied the text" should not
outlive the moment. it is wrong for the one message that has a wait attached to it. a rate limit
sets `slack is rate limiting us, again in 12s` and then the next key wipes it; the retry fires
twelve seconds later, fails again, and sets it again, so what the person sees is a sentence that
appears and disappears as they type.

the distinction the code does not make is between a line about something that has finished and a
line about something still going on. a `Due::`-shaped retry already knows it is still going on,
and the status it sets could be marked as staying until it resolves.

applied: `App` carries `hold_status`. `refused()` sets it in the branch that schedules a retry
behind a rate limit, and `answered()` and the final refusal clear it, so the sentence stays while
there is another try coming and goes as soon as one lands. `handle()` clears the status only when
nothing is being held. the test sends a `ratelimited` reply through `apply_line` and then presses
a key.

### 35.3 marking read from the sidebar uses this computer's clock

`KeyCode::Char('m')` in the sidebar marks the row read up to `chrono::Utc::now()`. that is the
right idea - "mark it read" means now, not the newest message - but it sends a ts built from the
local clock. a machine whose clock is ahead of Slack's sets a read position in the future, and
until the next message arrives every message in that channel is older than it. Slack's own `read`
event puts it back, so this heals, but the window between is a channel that cannot show unread.

the cheap fix is to use the newest message's ts when there is one and now only when the channel is
empty, which is what Slack's own clients do.

applied, exactly that: the newest finished message of that channel when the channel is the open
one, and this machine's clock only when there is nothing to take a ts from.

### 35.4 the two things the help says that the code qualifies

neither is a bug and both are the kind of thing the help cannot express:

- `f2  ctrl t` is described as "next theme, try them on", but `f2` is ignored while an overlay is
  open (`KeyCode::F(2) if app.overlay.is_none()`), so f2 in the theme list does nothing.
- `ctrl w  ctrl u` is described as deleting a word and a line, and the code binds them with
  `!typed`, which is ctrl *or* alt. alt+w and alt+u do the same thing and are not in the list.

### what it gets right

- the help table as the single source, described above.
- `typed` is computed as `ctrl == alt`, which is the one-line way to make AltGr type a character
  instead of firing a chord. that is the kind of detail that is usually wrong in a terminal app.
- `next_unread` skips muted rows, starts one past the current one, and wraps both ways.
- a paste is cleaned of control characters and never becomes a send, and is refused entirely
  while the sign-in card is up.
- `KeyCode::Down` at the last message moves to the composer instead of doing nothing, which is
  the small thing that makes a list feel finished.
- the wheel over the sidebar scrolls the sidebar, over a message scrolls messages, over a
  completion list moves the choice, and anywhere else scrolls what is being read.

all four are applied now. 35.1 was the one worth fixing first and it was the only place in the
file where a keystroke told other people something without asking first; the other three are the
kind of thing that is only wrong on a bad day, which is why they are worth fixing on a quiet one.

## 36. cards.rs, and the cost of one change made in a hurry

1,269 lines, and the good news is that almost all of it is data: a card is a title, a hint, a list
of lines, and what each line does. nothing here draws. that is why section 35's join confirmation
was two lines and a type rather than a screen, and it is the single best decision in the interface
crate - the painter reads the card, and a feature is a list.

what this section turns up is smaller than the last two, and one of the findings is mine.

### 36.1 the confirmation I widened is tinted as a warning

`Do::Sure` renders two lines, and it tints the Yes line `Token::Danger` - red - because every
confirmation it had until tonight was destructive: sign out, delete a message, remove somebody
from a channel, archive, leave. a red Yes was right for all five.

then 35.1 made joining a channel go through the same machinery, and joining is not destructive. so
the card that asks whether to join now offers a red "Yes" under a sentence that says everybody
will see you join. the sentence is right and the colour is now wrong, which is a small thing that
is entirely my doing and belongs on the record before somebody sees it and wonders whether joining
is dangerous.

applied, as the second of the two: `Do::Confirm` is the same two lines with an untinted yes, and
both variants now go through one `ask_first(question, does, danger)` so the difference between
them is one bool in one place. the six destructive confirmations still say `Sure` and still go red;
joining says `Confirm`. adding a variant rather than a field was the smaller risk, because it
leaves the six that were already right untouched.

### 36.2 a draft can become invisible without being lost

`drafts_card` builds its lines with

```rust
let place = self.rows[self.row_of(channel)?].title();
```

inside a `filter_map`. the `?` is the whole finding: a draft whose channel is not in the sidebar
is dropped from the list. the draft is still in `state.json` and still comes back when the channel
is opened again, but "what is half written" is a card whose job is to be complete, and it silently
is not.

reachable the ordinary way: write something in a channel, leave the channel, open the drafts card.
the draft is gone from the list and the only way back to it is to remember which channel it was in
and open it.

applied: the title falls back to the channel's id when the row is unknown, so the draft is listed
and can be opened from there.

### 36.3 "everything is read" uses this machine's clock, and now disagrees with `m`

`Do::ReadAll` marks every row with something unread read to
`format!("{}.000000", chrono::Utc::now().timestamp())`. that is the same local-clock problem 35.3
fixed for the sidebar's `m`, and here it cannot be fixed the same way: the whole point of marking
everything read is the channels that are not open, and their messages are not held, so there is no
ts to use. so `now` is the only option, and the honest thing is to say so in the code rather than
leave two places doing the same thing two ways.

it is worth naming anyway, because the two are now inconsistent on purpose and a later reader will
assume one of them is a mistake.

### 36.4 two smaller things, for the record

- `Show::Person` calls `asked(...)`, which sets `waiting: true`, and then fills `card.items` with
  what is already known. so the card shows a spinner over a list that is not empty, until the
  reply lands. nothing is wrong with the data; the spinner is just saying "there is more" while
  showing what there is, which is arguably true.
- a link to a channel the sidebar does not have falls through to the browser. that is right for a
  channel in another workspace and slightly wrong for one in this one that has not been loaded;
  `channel_info` would have opened it here. small, and the browser is never the wrong answer, only
  a slower one.

### what it gets right

- every card is data, and the painter is the only thing that knows a card is a screen.
- `Do::Without` takes the line out of the card it was chosen from, so "no longer saved" removes
  the row from the Later card in the same keystroke that tells Slack.
- `Do::Sure` starts its cursor on the No line, so a confirmation cannot be accepted by a stray
  Enter. that is the property that made 35.1 cheap.
- `then` prompts all carry a hint that is an example of the syntax they accept, not a description
  of it - "in 2h, at 17:00, tomorrow 9am" rather than "a time".
- `follow_link` parses a Slack permalink properly: the channel, the `p` digits split into seconds
  and micros at the last six, and a `thread_ts` out of the query.

36.1 is the one to fix, and it is mine. 36.2 is worth a line of code. 36.3 and 36.4 are notes.

measured 2 jan, after the fix. this section was written the night the finding was made and its
numbers have moved since, so what follows is the tree, not the draft.

- 36.1 is in, and the draft's count is right: six `Do::Sure` constructions survive - four in
  cards.rs (sign out 989, delete this message 1179, remove them from the channel 1251, and the
  leave/archive closure at 1124, called at 1127 and 1129) and two in complete.rs (archive 535,
  leave 539). `ask_first` is at 783 and takes the bool: `Do::Sure` passes true at 659, `Do::Confirm`
  false at 660. the cursor-on-No property the "gets it right" list credits is inside `ask_first`
  itself (`selected = 1` at 790), so both variants inherit it instead of each remembering to.
- the new use of it is a single `Do::Confirm` construction, in keymap.rs at 857 - the Enter arm,
  above the send. cards.rs's `Do::Confirm` at 660 is the match arm, not a second call site.
- 36.2 is in: 580 falls back to the channel id. the same `?` was fixed at 350 while the card was
  open, which the draft does not mention because it was found second.
- 36.3 was right when written and is wrong now: "here it cannot be fixed the same way" stopped
  being true at `60ad4fe`, which takes the newest held message per channel and falls back to this
  clock only where the store has none (713-727), with that reasoning in the code above it. the two
  places now agree on purpose. the permanent inconsistency the draft described lasted about an hour,
  and leaving the paragraph as it stands would have taught a later reader the opposite of the code.
- 36.4 stands as written: 900 calls `asked(...)` and then fills `card.items` from `person_items`,
  so the spinner and a non-empty list are on screen together; 801 is the `row_of(channel).is_some()`
  that sends a channel this client has not loaded to the browser.
- the draft's line count is 1,269; the file is 1,313 today, the difference being this section's own
  two fixes.

## 37. coverage, surface by surface

started 1 jan night, to be finished. the rule for every row: the proof is a file and a function, or
the commit that added it, or both. a row that cannot be proved from the tree says `guess` and says
what would settle it. "partly" always carries its gap in the same row, because "partly" on its own
is the word that hides everything. and the value this table turns on is `built, shown by the
socket`: a command the sidecar can send whose only visible effect comes back as a gateway event
rather than as the reply. a good number of the 73 are that - the count is the command map, captured in
`docs/coverage-raw.md` and regenerated rather than remembered - and calling them "built"
without the distinction would overstate the client.

the raw lists are in `docs/coverage-raw.md`: the command map, the gateway switch, the
`Do`/`Show`/`Then` variants, and the two greps 37.3 is built on. they were captured on 1 jan and are
only as good as the commit they came from. the keymap's `HELP` table is a const in the repo and
does not need capturing.

### 37.1 the gateway, complete

every case in `live.go`'s frame switch, what the sidecar does with it, and the client arm that
takes it. this section is finished and every row is provable.

| Slack event(s) | the sidecar | the client |
| --- | --- | --- |
| `hello` | `session{live}`, plus `stale{sidebar}` on a reconnect | `heard("session")`, `heard("stale")` |
| `message`, ordinary | `message_new` | `heard("message_new")` → `arrive` |
| `message` subtype `message_deleted` | `message_deleted` | `heard("message_deleted")` |
| `message` subtype `message_changed`, `message_replied` | `message_changed`, with the new message out of `e.Message` | `heard("message_changed")` |
| `message` subtypes `channel_topic`, `channel_purpose`, `channel_name` and their group twins `group_topic`, `group_purpose`, `group_name` | `refresh` → `channel_upsert` | `heard("channel_upsert")` → `upsert` |
| `reaction_added`, `reaction_removed` | `reaction` | `heard("reaction")` |
| `user_typing` | `typing_start` | `heard("typing_start")` |
| `presence_change`, `manual_presence_change` | `presence` | `heard("presence")` |
| `dnd_updated` | `snooze` | `heard("snooze")` |
| `channel_marked`, `im_marked`, `group_marked`, `mpim_marked` | `read` | `heard("read")` |
| `channel_joined`, `group_joined`, `mpim_joined`, `im_open`, `mpim_open`, `im_created`, `channel_unarchive`, `group_unarchive`, `channel_rename`, `group_rename` | `refresh` → `channel_upsert` | `heard("channel_upsert")` |
| `channel_left`, `group_left`, `im_close`, `mpim_close`, `group_close`, `channel_archive`, `group_archive`, `channel_deleted`, `group_deleted` | `channel_gone` | `heard("channel_gone")` → `gone` |
| `user_change`, `user_profile_changed`, `user_status_changed` | `user_upsert` | `heard("user_upsert")` → `meet` |
| `pin_added`, `pin_removed` | `pinned` | `heard("pinned")` |
| `emoji_changed` | `stale{emoji}` | `heard("stale")`, only when emoji were asked for |
| `pref_change`, `star_added`, `star_removed`, any `channel_section*` | `stale{sidebar}` | `heard("stale")` → asks again |
| anything else | nothing is emitted | nothing arrives |

two things this table makes plain. the first is that the switch has a `default` that ignores
everything it does not know, which is the right shape for an undocumented event stream and the
reason a Slack change cannot crash the socket. the second is that `message` is the only event that
needs a subtype dispatch inside the sidecar, and it carries three of the five ways a message can
change under the person's eyes.

not yet covered here and next: whether each of these fires for other people's actions in a way the
socket delivers - the fourth of the account-side unknowns, `message_changed` for somebody else's
edit, is the one row in this table that cannot be proved without a workspace.

### 37.2 the command map, classified

sixty-seven commands in `commands.go`'s `commands` map. the client answers a reply in one of four
ways, and the classification is which:

- **by the reply**: `answered()` in `apply.rs` has an arm and does something with the data.
- **by the socket**: no arm, and the visible effect arrives as a gateway event (37.1).
- **as a card**: no arm; the reply fills a card that asked for it (`fill_card`), which is correct
  for the screens.
- **into silence**: no arm, no card, and no socket event. this is the class section 33 found, and
  after that fix `invite` and `kick` are no longer in it. anything still here is a defect.

by the reply, tonight: `hello`, `session`, `login`, `logout`, `connect`, `sidebar`, `history`,
`thread`, `send`, `forward`, `channel_info`, `create`, `open_dm`, `join`, `rename`, `mark_unread`,
`person`, `directory`, `emoji`, `usergroups`, `commands`, `permalink`, `slash`, `save_file`,
`thumb`, `create_section`, `mute`, `notify`, `star`, `move`, `delete_section`, `invite`, `kick`,
`set_keywords`.

as a card: `pins`, `saved`, `activity`, `search`, `files`, `bookmarks`, `scheduled`, `reminders`,
`threads`, `reactions`, `usergroups`, `channels` and `users` by way of `directory`.

the remaining commands are the ones to check one at a time next, because for each of them the
question is only whether 37.1 covers it: `edit`, `delete`, `schedule`, `unschedule`, `react`,
`unreact`, `pin`, `unpin`, `save`, `unsave`, `mark_read`, `mark_thread`, `subscribe_thread`,
`leave`, `set_topic`, `set_purpose`, `kick`, `archive`, `close_dm`, `add_bookmark`,
`remove_bookmark`, `set_status`, `set_presence`, `set_profile`, `snooze`, `typing`, `remind`,
`finish_reminder`, `upload`.

i am not going to fill those in tonight from memory of reading them an hour ago. each needs its
`live.go` case or its absence checked, and a wrong `built, shown by the socket` is exactly the row
that makes the whole table untrustworthy.

### 37.3 the sidecar emits exactly one optimistic event, and it is `edit`

before filling in the twenty-nine rows one at a time, the thing that decides most of them: grepping
every `emit` in `commands.go` returns two lines.

```
  821 edit                   w.emit("message_changed", said)
 1093 sayWhatCouldNotBeRead  w.emit("error", ...)
```

so of the sixty-seven commands, exactly one tells the client what it did without waiting for Slack:
`edit` emits `message_changed` itself, so an edited message changes on screen at the moment it is
edited rather than when the socket echoes it back. `sayWhatCouldNotBeRead` emits an `error`, which
is a report rather than an optimistic update.

every other mutating command's visible effect is Slack's to send, which means the twenty-nine rows
divide in two and the division is not about oblak at all:

- the ones whose effect arrives as a gateway event 37.1 already lists - `delete`, `react`,
  `unreact`, `pin`, `unpin`, `save`, `leave`, `set_topic`, `set_purpose`, `archive`, `set_status`,
  `set_presence`, `snooze`, `mark_read`, `mark_unread`, `mark_thread`, `subscribe_thread`,
  `add_bookmark`, `remove_bookmark`, `kick` (member counts, if the socket says so), `schedule` and
  `unschedule` (a scheduled message that is later sent arrives as `message_new`). these are
  `built, shown by the socket` and the proof is the row in 37.1 plus the call in `commands.go`.
- the ones that need Slack to echo something 37.1 does not list: `close_dm` (no `im_close` for
  somebody else's action), `typing` (nothing comes back, and nothing should), `upload` (the file
  message arrives as `message_new`), `remind` and `finish_reminder` (a reminder due arrives as a
  message from Slackbot, which is `message_new`), `set_profile` (`user_change` fires for your own
  profile - probably). the last one is a `guess` and a workspace settles it in one action.

that is the honest state: twenty-two of the twenty-nine can be written tonight with 37.1 as their
proof, six need a sentence of care, and one - `set_profile` - is a guess until somebody changes
their display name on a real workspace and watches for `user_change`.

measured 2 jan at `34d836a`. three numbers in this section were wrong, and the third is a finding.

- the map is **77** commands, not sixty-seven. counted from `commands.go` line 39 to its closing
  brace, keys whose value is a method expression: 77, no duplicates. the "73" in this section's own
  opening is wrong for the same reason. the map is the count, and `docs/coverage-raw.md` needs
  regenerating against this commit rather than trusted.
- all twenty-nine named above are keys in that map - none was invented - and none has a reply arm
  in `apply.rs`. the only literals any of them has there are `kick` at 1548 (the `"invite" | "kick"`
  arm that 33's fix added, because the invite card wants the result) and one `mark_read` at 3463,
  which is a test asserting an ask went out, not an arm. so the grouping stands: twenty-eight of
  the twenty-nine are by the socket or into silence, and `kick` is by the reply.
- "the sidecar emits exactly one optimistic event" is wrong. `commands.go` emits three things:
  `message_changed` at 849 (`edit`), `error` at 1127 (`sayWhatCouldNotBeRead`), and
  `read_state_changed` at 1931 (`markAllRead`). the draft's 821 and 1093 are from before the
  reply-shape work moved them.

### 37.5 the second optimistic event is half-wired

`markAllRead` emits `{"all": true, "channels": [...], "skipped": [...]}`. the client's
`read_state_changed` arm at `apply.rs` 1972 reads `channel_id` and `latest`, finds neither, and
returns without touching a row.

the command still works for the person: every channel it marked produces `channel_marked`
(`live.go` 243), which is the `read` event (`apply.rs` 2013), which moves that row. so this is not
a broken feature - it is an event that was added so one answer could clear every row at once, and a
reader that cannot read it. the same fault as section 33's ported arms, one layer out: not an arm
reading the wrong field, but an emitter and a reader that never agreed on the fields at all.

it is `built, shown by the socket` and stays that way. what it is not is the shortcut it was meant
to be, and a later reader who trusts the arm will think the shortcut works.

fixed 2 jan at `
b0228bc
`. the arm reads `channels` now and clears the counts on the rows it names;
it leaves the marker where it was, because the event does not say what the marker became, and
inventing one is the thing this file keeps finding. the test applies the shape the sidecar actually
sends - `{"all":true,"channels":["C1"],"skipped":[]}` - and checks that a row it does not name keeps
its counts and its marker. the heading above keeps "half-wired" because that is what it was when the
section was written; the code no longer matches the heading, and this paragraph is the correction.

### why the arm was written to the wrong shape

The fix above is a symptom. The manager emits `read_state_changed` with `channel_id` and `latest`
(`runtime.go:1074`, `1279`); the workspace emits the same event name with `all`, `channels` and
`skipped` (`commands.go:1960`). The client's arm read `channel_id` and `latest` - the manager's shape -
which means it was written against the lineage that is reachable only from tests, and the shape the
binary actually emits was never compared against it.

That is the two-dispatch-layer finding (`docs/README.md`, `audits.md`'s section on it) showing up in the
wire format rather than in a command name: one event name, two shapes, and the client built for the one
that does not run. Any event with two emitters deserves the same check, and the way to make it cheap is
to diff the emitters' keys rather than to read each arm's intent.

what is still unwitnessed: that the Rust compiles. it is the first change in this arm since the
port, it is in the file the whole client runs through, and 04:00 is the first thing that will have
an opinion about it.
the one read that was stored and never shown: `user_change`, `user_profile_changed` and
`user_status_changed` keep a status on the user record, and until 1 jan nothing listed them all -
a person could see one by opening a profile and never the set. `statuses` lists them now
(`commands.go`, `statuses_test.go`), and it is labelled by what the bridge gives: the emoji and the
words, sorted by name, with no expiry, because our record carries none. **built**, and the expiry
stays an unknown until the record reads one.

### 37.4 the account-side unknowns, in one place

every question in this document that the tree cannot answer, collected so that one sign-in settles
them together rather than one at a time. this is the list to read before touching a real workspace,
and the reason a ten-minute session is worth more than another night of reading.

1. **do the draft endpoints take what the sidecar now sends?** the five draft commands (`drafts`, `draft`,
   `save_draft`, `edit_draft`, `delete_draft`) are written on **inferred** shapes: a form post for `drafts.list`,
   `blocks` + `destinations` + `is_from_composer` for `drafts.create`, and a `client_last_updated_ts` padded to
   microseconds for `drafts.delete`. they come from another client that says it verified them live, not from an
   answer we have seen here. one `drafts.list` on a real workspace settles the first, one `save_draft` settles the
   second, and the third only matters when a draft was changed on another device. (section 22)
2. **does `search.messages` work at all on a free plan?** the command exists; whether a free
   workspace answers it is Slack's to say. (section 22)
3. **which keys does `start_args` take for typing and presence?** the socket is opened with a
   guessed set, and a wrong one is silent. (section 22)
4. **does `message_changed` fire for somebody else's edit?** 37.1 lists the event and the client
   handles it; whether Slack sends it for another person's edit is not provable here, and it is the
   one row of the gateway table that depends on it.
5. **does changing your own display name fire `user_change`?** added tonight, from 37.3. one action
   on a real workspace answers it. (`set_profile`)
6. **does `conversations.replies` answer a reply's own ts with that reply, or with the thread root?**
   `one()` no longer depends on the answer, but the row is still unknown. (section 22)
7. **what does the runtime answer a login request with?** `docs/ui-parity-gaps.md` says the `login`
   command answers `use_cli` on purpose, so that signing in stays the sidecar's own CLI. No `.go`
   file contains that string: the only files that do are five documents. One `{"cmd":"login"}`
   against a real session settles it - whether the answer is a CLI handoff at all, and under which
   code - and until then the parity page is describing an answer nobody has seen.

four of the seven are one action each on a real workspace; the other three need only a look at what
comes back. none of them is a reason to write more code first, which is the conclusion
`docs/rulack.md` reached from the other direction.

### 37.5 the keymap, against what the help says

`HELP` is four tables in `keymap.rs` and the overlay reads nothing else, so this is not "does the
document lie" - the document is the code's own const. it is "does the code behind each line do what
the line says", which is a different question and the one worth asking. every row is proved from
`handle`, `sidebar_keys`, `main_keys`, `message_keys`, `composer_keys` or `overlay_keys` in
`keymap.rs`, and the completion ones from `complete.rs`.

| the help says | built? | the proof, and the gap if there is one |
| --- | --- | --- |
| `ctrl k` jump to a channel or person | built | `handle` → `open_overlay(OverlayKind::Switcher)`; the list is `places()` |
| `ctrl f` search messages | built | `handle` → `show_card(Show::Search)` |
| `ctrl p` everything there is to do | built | `handle` → `show_card(Show::Everything)` |
| `f4` this channel: topic, members, pins | built | `handle` → `channel_card`, whose items are Topic, Description, Members, Pins, Bookmarks, Files |
| `ctrl b` sidebar, and back | built | `handle` flips `Focus` between `Sidebar` and `Composer` |
| `alt 1 2 3` home, DMs, activity | built | `handle` → `show(Tab::ALL[n])`; there are three tabs, so 1-3 is all of them |
| `alt up down` next unread, either way | built | `next_unread` skips muted rows, starts one past the current one, wraps both ways |
| `alt left right` back, and forward again | built | `handle` → `app.retrace(true/false)` |
| `f5` fetch it all again | built | `refresh`, which restarts the sidecar when the session is dead instead |
| `f6` the next workspace | built | `next_team`, which says so when there is only one |
| `f2 ctrl t` next theme, try them on | **partly** | `ctrl t` opens the theme list; `f2` calls `next_look` only while no overlay is open, so f2 in the theme list does nothing. the help cannot say "unless a card is up" |
| `f3` scenery on or off | built | `handle` → `toggle_scenery` |
| `f1` this | built | `handle` → `open_overlay(Help)` |
| `ctrl q` quit | built | `handle`, before the overlay check, so it quits from anywhere |
| `enter` send | built | `composer_keys` → `app.send(alt)`; in a channel the person is not in it asks first (35.1) |
| `shift enter` `ctrl j` new line | built | `Enter if shift`, and `Char('j') if !typed` |
| `alt enter` reply, and to the channel too | built | `composer_keys` → `app.send(alt)`, and `alt` is the broadcast flag |
| `@ # : /` people, channels, emoji, commands | built | `complete.rs`: `'@'` at 232, `'#'` at 238, `':'` at 243 (needs two characters), `'/'` at 256 (only at the start, and not while editing) |
| `+:tada:` react to the last message | built | `complete.rs:412`, and a test at 807 asserts `run("+:tada:")` asks `react` |
| `ctrl o` send a file | built | `handle` → `run(Do::Write(Then::Upload))` |
| `ctrl up` change what you said last | built | `edit_last`, which says so when nothing of yours is in the channel |
| `ctrl w ctrl u` delete a word, a line | built | `Char('w')/('u') if !typed`; `!typed` means ctrl **or** alt, so alt does them too and the help does not say so |
| `esc up` to the messages | built | `Esc` sets `Focus::Main`; `Up` on an empty composer does the same, or `Replies` in a thread |
| `j k g G` down, up, first, last | built | `main_keys`: `step(±1)`, `Char('g')|Home` → `MIN`, `Char('G')|End` → `newest` or `MAX` |
| `t enter` open the thread | built | `message_keys` → `Do::Reply(at)`, which opens the root |
| `r 1-9` react, toggle one that is there | built | `Char('r')` opens the emoji card; `1..9` toggles the nth reaction already on the message |
| `e d` edit, delete | built | `Do::Edit(at)`; `app.delete`, which asks first |
| `y l` copy the text, the link | built | `Do::Copy(markup::whole(...))`, `Do::CopyLink(at)` |
| `s R` save for later, remind me | built | `Do::Ask("save")`, `Show::Remind` |
| `f p` forward, pin | built | `Show::Forward`, `Do::Pin` |
| `u` unread from here | built | `Do::MarkUnread`, which also drops a due `Due::Read` |
| `o` open its links and files | built | `Show::Links` |
| `w` who reacted | **partly** | `Char('w') if !message.reactions.is_empty()`; on a message with none the key does nothing and says nothing, which reads as a broken key rather than an empty list |
| `.` all of these, in a menu | built | `Show::Message` |
| `left right` the channel, the thread beside it | built | `main_keys`: `Left` in the thread returns to the channel, `Right` opens the thread when one is open |
| `esc` close the thread, back to writing | built | `Esc if thread.is_some()` closes it, `Esc` alone returns to the composer |
| `enter` open, or fold a section | built | `sidebar_keys` → `enter`, which folds a section and opens a row |
| `m` mark it read | built | `sidebar_keys` → `mark_row`, to the newest message's ts since 35.3 |
| `.` what can be done with it | built | `Show::Channel` |

### keys the code has that the help does not

the help is the code's own const, so it cannot be wrong - but it can be incomplete, and these are
the keys `handle` answers that no line of `HELP` mentions:

- `?` and `C` in the sidebar and in the messages open the help and the theme list.
- `space` in the sidebar does what `enter` does.
- `i` in the messages goes to the composer, the same as `esc`.
- `PageUp` and `PageDown` move a page anywhere outside an overlay.
- `Delete` in a list overlay runs the line's `drop`, which is what removes a bookmark, a saved
  message, a reminder or a section.
- `alt` with any of `j w u a e c` in the composer is the same as `ctrl` with it, including `c`,
  which clears what is being written.

that is not a defect in the help so much as a measure of how much of the keymap is reachable
without being taught. whether the extra keys should be taught is a question for him, not for the
table.

### 37.6 the cards, one row per shape

`Show` has thirty-one variants and `Then` fourteen, and between them they are the whole of what can
be chosen from rather than typed. every row below is proved by the arm in `show_card` or `written`
that answers it, by line, tonight's `cards.rs`.

#### what a card can show

| the card | what it is for | proof |
| --- | --- | --- |
| `Everything` | the hub: search messages and files, threads, mentions, Later, drafts, scheduled, reminders, remind me, browse channels, people, files, new channel, new private channel, upload, send later, go back to a day | `everything()`, 829 |
| `Channel` | join, topic, description, members, add somebody, search in it, pins, bookmarks, files, star, mute, notify level, move to a section, copy link, open in Slack, rename, leave, archive, close the conversation | `channel_card()`, 830 |
| `Message` | react, reply, forward, save, remind, mark unread, pin, copy text, copy link, who reacted, links and files, follow thread, about the author, edit, delete | `message_card()`, 831 |
| `Emoji` | the emoji list, searched, with the recent ones first | 832 |
| `Who` | who reacted, one line per person, and "and N more" when Slack truncated the list | 838 |
| `Forward` | the channels and people the person is in, channels first | 853 |
| `Remind` | five fixed times, and "another time" for a written one | 865 |
| `Links` | the files and links of one message; opens the only one, asks which when there are more | 878 |
| `Person` | presence, status, name, handle, title, pronouns, email, phone, then message them, their files, remove from the channel | 879 |
| `Members` | a directory listing of one channel | `asked`, 887 |
| `Invite` | a search that adds whoever is chosen | `searched`, 888 |
| `Sections` | the standard sections to move a channel into, and out of | 892 |
| `Pins`, `Bookmarks`, `Files`, `FilesOf` | the three listings, one per channel or person | `asked`, 911-915 |
| `Threads`, `Activity`, `Later`, `Scheduled`, `Reminders` | the five saved-things screens | `asked`, 916-923 |
| `Search`, `SearchIn`, `SearchFiles` | messages, one channel, files; the first two ask as you type after a 250 ms pause | 924-951 |
| `Drafts` | what is half written, one line per channel or thread | `drafts_card()`, 935 |
| `Notify` | nothing, mentions, everything | 936 |
| `Channels`, `People` | a search over the directory, asked at once | `searched`, 952-953 |
| `Teams` | the workspaces, with sign out behind a confirmation | 954 |
| `Status` | five usual ones with their times, something else, and clear it | `status_card()`, 976 |
| `Snooze` | pause notifications for a fixed set of spans, and turn them back on | 977 |

#### what a prompt can be written for

| the prompt | what it sends | proof |
| --- | --- | --- |
| Topic, Description | `set_topic`, `set_purpose`, with the current text in the field | `written()`, 477-489 |
| Rename, New channel, New private channel | `rename`, `create`; the name is lowercased and dashed by `channel_name` | 485-495 |
| New section, Bookmark | `create_section`; `add_bookmark` from "url and a name", refused unless it is a web address | 495-505 |
| Upload | `upload`, with what is written going along with the file | 507 |
| Send later, Remind me, Remind me about this | `schedule`, `remind`, `save`; every one of them parsed by `when` | 511-521 |
| Status | `set_status`, with `:emoji: words in 3h` read as three parts | 523 |
| Go back to a day | jumps to the first message of that day; sends nothing | 524 |
| Words that count as a mention | `set_keywords` | 525 |
| What you do, What you are called | `set_profile` with `name` and `text` | 526 |

#### what the surface says about Slack

three things are worth stating as coverage rather than as code.

1. **every prompt refuses empty input in words the person can act on**, not with a code: "it needs a
   name", "it needs a link, and then what to call it", "say when: in 2h, at 17:00, tomorrow 9am,
   monday 10:30". the hint in the card is an example of the syntax, not a description of it.
2. **huddles, canvases, calls, apps and workflows have no card at all.** the channel card's last
   line is "Open it in Slack", noted "huddles, canvases", which is the surface admitting what it
   does not do. that is honest and it is also the largest gap in this table: those are the parts of
   Slack that a terminal cannot draw, and pretending otherwise would cost more than it buys.
3. **`Drafts` is the only card that is entirely the client's own.** everything else either reads
   from Slack or asks it to do something; the drafts card is built from `state.json` and works with
   no connection at all, which is why 36.2's bug in it mattered.

`Then` and `Show` are also the cleanest measure of how much of the interface is data: thirty-one
plus fourteen shapes, and the painter knows none of them by name. a new feature is a variant and an
arm, which is what section 36 said and what makes the table short enough to keep true.

### 37.7 the store, and the screens

#### what is held, where, and what bounds it

`docs/memory.md` rule 1 is about a bounded window per channel, so this is the table that says
whether the rule holds after 34 deleted the store that was supposed to enforce it. short answer:
the caps hold for messages and nothing else holds a cap at all.

| what is held | where | bound | proof |
| --- | --- | --- | --- |
| the open channel's messages | `App.messages`, a `Vec<Message>` | `DEFAULT_CAP` 200, trimmed in `arrive`; `HARD_CAP` 2000, refused in `page` | `apply.rs` |
| the open thread's replies | `App.replies.messages` | the same two numbers, by the same two places | `apply.rs` |
| the sidebar | `App.rows`, `App.sections` | **none** - one row per channel the sidebar names | `sidebar()` |
| people | `App.people`, a `HashMap` | **none** - every `user_upsert`, `directory` page and `person` reply adds | `meet()` |
| emoji names and their aliases | `App.own_emoji`, `App.emoji_alias` | **none** | `answered("emoji")` |
| drafts, folded sections, the last channel of each workspace, pictures on or off, the recent emoji | `state.json`, through `kept.rs` | **none** | `Kept::save` |
| what waits in the other workspaces | `App.elsewhere` | one entry per workspace | `heard("elsewhere")` |
| asks given up on | `App.gave_up` | 32, oldest out | `give_up_on_what_was_never_answered` |

the two unbounded rows that matter are `people` and `rows`, and of the two `people` is the one worth
thinking about: a workspace of thirty thousand people, a `directory` search that returns a page of
them, and `meet` is called for every one. the sidecar has its own cap on what it keeps (section
17's note about two thousand), but the client's map has none, and the client is the one that has to
stay small. **guess:** how large this gets in practice depends on how often `directory` and
`user_upsert` fire in a busy workspace, which is a real workspace's answer and not this document's.

`rows` is bounded in practice by the sidebar Slack sends, which is a list of the channels the person
is in; a person in five thousand channels is the only way that row goes wrong.

#### the screens

| the screen | what it is | the data, and where it comes from |
| --- | --- | --- |
| three tabs: Home, DMs, Activity | a filter over the sidebar | `Tab::ALL`, `app.rs:30`; the filter is over `Row::is_channel` and the activity ordering |
| the sidebar list | four kinds of stop: the views, the sections, the rows | `Stop`, `app.rs:143`; the sections and rows come from the `sidebar` command by way of `sidebar()` |
| the channel | the messages, with a thread beside them when one is open | `history`, `apply.rs::history` |
| the thread | its root and its replies | `thread`, `apply.rs::thread` |
| the four views | Threads, Later, Scheduled, Activity - each a card | `View`, `app.rs:151`, whose `show()` maps to `Show::*` |
| everything else | one overlay, whatever the `Show` asked for | `cards.rs`, 37.6 |

two things this table makes visible and neither is a bug:

- `Tab::Activity` and `View::Activity` are different things with the same name. the tab is a filter
  over the sidebar; the view is the mentions-and-reactions card. both are right and one of them will
  be misread by whoever opens `app.rs` next.
- there are three tabs and four views, so "the screens" is nine things in total once the channel,
  the thread and the overlay are counted - which is a small interface, and it is small because the
  cards absorb everything that would otherwise be a screen.

this section does not cover the painter: `ui.rs`, `ui/side.rs`, `ui/talk.rs`, `ui/card.rs` and
`paint.rs` draw what these tables describe, and they are not mine to change. sections 29 and 31
covered the seams they sit on.

### 37.8 the twenty-nine, one row each, and a correction to 37.2

37.2 said a reply is answered one of four ways and then listed four that were the wrong four. the
right four, after going through the commands one at a time:

- **by the reply's arm**: `answered()` in `apply.rs` does something with the data.
- **by the ask's own sentence**: `ask_and(cmd, args, said)` sets the status line from `said` when
  the reply arrives, so the command needs no arm to be confirmed to the person.
- **by the socket**: the visible effect is a gateway event from 37.1.
- **into silence**: none of the above, which is right for `typing` and wrong anywhere else.

the sentence route is the one 37.2 missed, and it is the busiest one: it is how most of the
mutating commands confirm themselves. that is a good design - it costs one string per call site and
no match arm - and it is invisible to anyone reading `answered()` looking for what a command does.

| command | route | built? | proof |
| --- | --- | --- | --- |
| `edit` | socket, and optimistically before it | built | `commands.go:821` emits `message_changed` itself; `heard("message_changed")` |
| `delete` | sentence + socket | built | `Do::Sure(…, "deleted")`; `message_deleted` in 37.1 |
| `react`, `unreact` | optimistic + socket | built | `toggle_reaction` changes the message then asks; `reaction` in 37.1 |
| `pin`, `unpin` | optimistic + sentence + socket | built | `Do::Pin`; `pinned` in 37.1 |
| `save`, `unsave` | sentence | built | `Do::Ask("save", …, "saved. it is under Later")`; the Later card asks again when opened |
| `mark_read` | optimistic + socket | built | `mark_row` sets the row then asks; `read` in 37.1 |
| `mark_unread` | optimistic + sentence | built | `Do::MarkUnread`; `answered("mark_unread")` sets unread to at least one |
| `mark_thread` | silence, deliberately | built | `arrive` asks it on every reply that arrives while the thread is open, so a sentence would be noise on each one; the thread's own row is already right |
| `subscribe_thread` | sentence | built | `Do::Ask(…, "following it")` |
| `leave`, `archive` | sentence + socket | built | `sure(…, "you have left")`, `sure(…, "archived")`; `channel_gone` in 37.1 |
| `set_topic`, `set_purpose` | sentence + socket | built | `ask_and(…, "the topic is set")`; the topic subtype refreshes the channel |
| `kick` | sentence + a re-ask | built | the sentence names the person and the channel; 33's fix asks `channel_info` again for the member count |
| `close_dm` | sentence | **guess** | the sentence says "closed"; whether `im_close` also fires for your own close is not provable here |
| `add_bookmark`, `remove_bookmark` | sentence | built | the Bookmarks card asks again when opened |
| `set_status` | sentence + socket | **guess** | the sentence is sure; whether your own status change comes back as `user_change` is the same unknown as `set_profile` |
| `set_presence` | sentence + socket | **guess** | the sentence is sure; `manual_presence_change` should echo it, and one press on a real workspace settles it |
| `snooze` | sentence + socket | built | `dnd_updated` → `snooze` in 37.1 |
| `typing` | silence, deliberately | built | nothing should come back; `Do::Ask` for typing sets no sentence on purpose |
| `remind` | sentence | built | `"slack will remind you …"`, with the time in it |
| `finish_reminder` | sentence + the line going | built | `Do::Without` removes the line in the same keystroke |
| `upload` | sentence + socket | built | the status is set at once; the file message arrives as `message_new` |
| `schedule`, `unschedule` | sentence | built | `"it will be sent …"`; the draft is taken in the same call |
| `set_profile` | sentence | **guess** | 37.4's fifth unknown: whether `user_change` fires for your own profile |

so: twenty-three built, two partly-or-guess on the socket question, four guesses that one session
settles. there is no defect in the twenty-nine. i wrote that `mark_thread` was one before reading
`arrive` again: it is asked automatically on every reply that arrives while the thread is open, so
a sentence there would be noise on each one, and its silence is the same deliberate silence as
`typing`'s.

this is what the whole of 37 was for. the honest summary of the surface: the client can reach
sixty-seven commands, sixty of which it can show an effect for, and the seven that cannot are one
deliberate silence, one small gap, and five questions a real workspace answers in ten minutes.

## 38. the other six memory rules, checked the same way

`docs/memory.md` has eight rules, each with an enforcement point and a test named for it, and a
table of six numbers at the end. rule 1 and rule 5 were fixed tonight (see the commits around
`4e584ad`). this is the rest, checked against the tree: does the file it names exist, does the
function it names exist, and does the test it names exist.

| rule | the enforcement point it names | there? | the test it names | there? |
| --- | --- | --- | --- | --- |
| 1 the store holds a window | `oblak-store/src/window.rs` | **deleted tonight**, repointed at `apply.rs` | `test_window_cap_keeps_the_newest_and_drops_the_oldest` | gone with the file |
| 2 one page at a time | `clampPage` in `api.go:222`, `apply.rs::page` | yes | `test_page_cap`, `test_no_prefetch` | **both missing** |
| 3 nothing decodes off screen | `oblak-tui/src/imgcache.rs` | **missing** | `test_image_budget` | **missing** |
| 4 startup loads four things | `apply.rs::begin` | yes | `test_boot_commands` | yes |
| 5 no polling | `ipc.rs`, the sidecar | yes | `test_no_timers` | **missing** |
| 6 bounded queues and frames | `ipc.rs::QUEUE_DEPTH`, `ipc.go` | yes | `test_queue_overflow`, `test_frame_limit` | one of the two |
| 7 paint allocates per frame | `paint.rs` | yes | `perf_frame_time` | **missing** |
| 8 the sidecar does not grow | "the sidecar's `cache` package" | **missing** | `test_cache_cap` | **missing** |

and the numbers table names `perf_rss_idle`, `perf_rss_busy`, `perf_frame_time`,
`perf_switch_cached` and `perf_switch_cold` as its producers. none of the five exists on this
branch, which the page's own 31 dec note already says; what it could not say is that four of the
eight rules have the same problem, because nobody had gone through them one at a time.

### the two that are wrong in a more interesting way than "missing"

**rule 3 is enforced, by something else, and the something else is not what the rule describes.**
there is no `imgcache.rs` and no 32 MiB budget. what exists is `PICTURES: usize = 48` in `app.rs`,
and `keep_picture`:

```rust
pub(crate) fn keep_picture(&mut self, id: String, picture: Picture) {
    if self.pictures.len() >= PICTURES {
        ...
        self.pictures.clear();
    ...
    self.pictures.insert(id, picture);
```

so the bound is a **count of pictures, not bytes**, and the eviction is **a flush of all of them**,
not an LRU. that is a defensible design - it is simple, it cannot grow, and a picture is cheap to
fetch again - but it is not the rule, and the rule's number (32 MiB) cannot be computed from the
code because nothing counts bytes.

how big 48 pictures can be is a **guess**: each is `width * height * 3` bytes, and the width and
height are whatever the painter asked the sidecar for with `thumb`. a thumb of 120x60 is about
21 KB, so 48 of those is 1 MB; a thumb of 400x200 is 240 KB, so 48 of those is 11.5 MB. the range
is wide enough that the honest statement is the formula, not a budget.

**rule 8's numbers are real but its file is not.** there is no `sidecar/cache` package. the caps
that exist are in the sidecar's own maps - section 17's note about `meet` evicting a person at two
thousand is one of them - and where the other two numbers in the rule (4 channels x 200 messages,
500 channels) are enforced is not something this document can say from the tree. **guess:** they may
be aspirational in the same way `window.rs` was.

### measured 2 jan: the table above describes a tree this is not

every row was checked against this branch, file by file and name by name, and most of the
"missing" is not missing here. the table matches a tree where `window.rs` and `imgcache.rs` do not
exist; on this one they do, and with the tests the rules name. this is the fifth section today
written while reading the other tree, and it is the worst of the five, because it says the project's
stated reason to exist is unmeasured while the code that measures it is in the repository.

- rule 1: `crates/oblak-store/src/window.rs` exists, and
  `test_window_cap_keeps_the_newest_and_drops_the_oldest` is in it. the row's "deleted tonight" is
  not true here.
- rule 2: `clampPage` is at `sidecar/api.go:290`, `test_page_cap` at `api_test.go:150`,
  `test_no_prefetch` at `crates/oblak/src/main.rs`. what is wrong is the Rust half of the
  enforcement point: `apply.rs` has no `fn page` at all.
- rule 3: `crates/oblak-tui/src/imgcache.rs`, 309 lines. `DEFAULT_BUDGET = 32 * 1024 * 1024`,
  `bytes_of` counts a preview at six bytes a cell plus the line vectors and says in its own comment
  that it counts high on purpose, and `put` evicts before it counts. `test_image_budget` and
  `test_cache_cap` are both in that file. so the budget the rule names is the budget the code has,
  and the paragraph above - "a count of pictures, not bytes", "a flush of all of them, not an LRU",
  "32 MiB cannot be computed from the code" - is wrong on all three counts. `PICTURES` does not
  exist anywhere in the tree and the only `keep_picture` is a test at `ui/tests.rs:232`, so the code
  it quotes is not here either. that paragraph is kept above as the record of a wrong reading.
- rule 4: `test_boot_commands` is in `boot.rs`, and the enforcement point is not `apply.rs::begin` -
  `apply.rs` has no `fn begin`; `begin` is at `app/mod.rs:281`.
- rule 5: `test_no_timers` is in `crates/oblak/src/ipc.rs` and `main.rs`. the file the table names as
  `ipc.rs` is real, in `crates/oblak`, not `crates/oblak-tui`.
- rule 6: `QUEUE_DEPTH` at `crates/oblak/src/ipc.rs:14`, with `test_queue_overflow` and
  `test_frame_limit` in the same file. both of the two, not one.
- rule 7: `perf_frame_time` is in `crates/oblak-tui/src/ui/tests.rs`.
- rule 8: `sidecar/cache` is genuinely absent, and so are `perf_rss_idle`, `perf_rss_busy`,
  `perf_switch_cached` and `perf_switch_cold`. those five are the only real gaps the table found.

so the corrected count is: six of the eight rules have both their enforcement point and their named
test on this branch, one has its test and a misnamed enforcement point, and one names a package that
does not exist. that is the opposite conclusion to the one the section drew, and it was reachable in
one pass of file-exists and name-in-file checks - which is what this pass was.
### what holds

rule 4 is the only one that holds end to end: `App::begin` asks `hello` and `session` and nothing
else, the rest follows from the answers one at a time, `quiet.go` exists for the workspaces that are
not open, and `test_boot_commands` asserts the sequence. rule 6 holds in code on both sides of the
seam - 4096 frames, 8 MiB both directions, and `test_frame_limit` proves the limit. rule 2 holds in
code: `clampPage` exists and `page` asks for one page with `before`.

so: three rules hold in code with no test, one holds completely, two name files that are not in the
tree, and two describe a mechanism that is not the mechanism. the page's disclaimer was right about
the scale of the problem and wrong about the shape of it, and that is now written down where the
next person will find it.

### the fix, and why it is a rule rather than a patch

adding seven tests and repointing two rules would take a window of its own, and it is worth doing
for one reason: this file is the project's stated reason to exist. a memory budget nobody measures
is a wish. but the deeper fix is the one now at the top of `docs/README.md`: a plan that lands takes
its document with it, in the same commit. every one of tonight's three stale documents was written
in good faith, described work that then happened, and was not touched when it did.

## the fake's error codes, and which of them a test reaches

The fake answers eighteen of Slack's own codes, plus `invalid_auth` when the token is wrong. A code
the fake can answer and no test ever provokes is a code the client's path for it has never run, so
this is the list of what is actually exercised, kept next to the fake rather than in a report.

| code | where the fake raises it | reached by |
| --- | --- | --- |
| `invalid_auth` | the token check, before any method | `api_test.go` |
| `channel_not_found` | every method that needs a channel, and `conversations.rename` | `demo_errors_test.go` |
| `no_text` | `chat.postMessage` with blank text | `demo_empty_message_test.go` |
| `not_in_channel` | `chat.postMessage` into a channel we are not in | `demo_not_in_channel_test.go` |
| `message_not_found` | `chat.update`, `chat.delete`, reactions | `demo_gone_message_test.go` (edit); delete and react are held as "already so" in `client_test.go` |
| `thread_not_found` | `conversations.replies` on a root that is not there | `demo_refusals_test.go` |
| `draft_not_found` | `drafts.delete` on a draft that is gone | `demo_draft_errors_test.go` |
| `user_not_found` | `users.info` for somebody who is not there | `demo_refusals_test.go`, `plain_words_test.go` |
| `time_in_past` | `chat.scheduleMessage` with a time that has passed | `demo_schedule_save_test.go` |
| `already_saved` | `saved.add` for something already saved | `demo_schedule_save_test.go`, as "already so" |
| `name_taken` | `conversations.create` for a name in use | `client_test.go` |
| `invalid_name` | `users.prefs.set` with a name other than `highlight_words` | nothing, see below |
| `invalid_arguments` | `files.completeUploadExternal` with no channel or no files; `drafts.create` with no channel, no text, or no `is_from_composer` | nothing, see below |
| `file_not_found` | `files.info` | nothing: no command in the client calls `files.info` |
| `unknown_method` | the end of the api switch | nothing: the client never sends a method it does not know |

Three of these are dead on purpose and stay dead. `unknown_method` and `file_not_found` answer
methods the client never calls, which costs nothing. `invalid_name` and `invalid_arguments` are
guarded by our own handlers before Slack sees them, so the fake's copy of them is unreachable: that
is the right shape, because a refusal we can word ourselves is better than one that comes back as a
code, but it means these two lines in the fake will never fail a test.

- **The draft delete guard now applies on the path that runs most.** `delete_draft` sends
  `client_last_updated_ts`, so a draft somebody changed on another device is not deleted out from
  under them. `sync_cloud_draft` used to pass an empty one, because `CloudDraft` never kept the
  stamp. A draft now carries its stamp the whole way: `date_updated` (or `date_created` when the
  answer has no change time) becomes `ts` on the wire draft, `CloudDraft.ts` keeps it, and the edit
  passes it to the delete. An answer with neither time sends no stamp and the delete goes without a
  guard, which is the honest failure rather than a made-up number.

## two dispatch layers, and which one the binary uses

Found on 1 January while asking, of each of the night's Go changes, which test would fail if the change were reverted. One answer was "none", and the reason is bigger than the change.

`main()` builds a `client` and calls `serve`, which reaches `client.run`. That switches on six names - `hello`, `session`, `connect`, `login`, `login_cancel`, `logout` - and looks everything else up in the `commands` map. That is the live path.

There is a second path: a `manager` with its own methods, reached through a `server` wrapper that the tests build. `newManager` has no non-test caller at all - four test call sites and its own definition in `sessions.go`. So `runtime.go`'s 64 manager methods, `sessions.go`'s 15 and `notify.go`'s 1 - 80 in all - are reachable only from tests.

That is why the Activity mismatch survived: the layer that answers `{channels, threads, unread_channels, mentions, stale}` is the manager, and `TestActivityRoutesOverIPC` builds a manager. The binary asks the workspace, which answered `{found, why}` until tonight. A test asserting a shape on the manager layer is asserting a shape the binary does not produce.

What this does not mean: the manager code is not necessarily wrong, and deleting 80 methods is not a night's work. It means every test that builds a manager should say which layer it is talking to, and the ones that describe a reply shape should be written against the live path - a client, a workspace, and a fake Slack, which is what `TestActivityRoutesOverIPC` looks like one line away from being.

The check that produced this, so it can be repeated: `grep -n 'newManager(' sidecar/*.go` returns its definition and four test sites and nothing else, and `main()` names `newClient` and `serve`. If a caller outside the tests appears later, this paragraph is wrong and should be corrected with it.
## the eighty manager methods, sorted

Each of the eighty was matched against the `commands` map, and the ones that did not match by name were read. Four groups.

**Thirty-one with a live twin of the same name** (the job exists in the map, the method exists because a test calls it): `activity`, `bookmarks`, `channelInfo` (`channel_info`), `deleteDraft`, `directory`, `drafts`, `emoji`, `files`, `history`, `invite`, `kick`, `markRead`, `openDM` (`open_dm`), `permalink`, `person`, `pin`, `pins`, `react`, `saveDraft`, `saveFile`, `search`, `send`, `setPresence`, `setStatus`, `setTopic`, `sidebar`, `snooze`, `thread`, `typing`, `upload`, `usergroups`.

**Twenty-three that are the manager's own plumbing, not commands** (the client has its own of each, or does not need one): `closeAll`, `closeOne`, `connect`, `connectAll`, `dispatch`, `dispatchSafe`, `emit`, `errorsFor`, `frameLoop`, `get`, `guardLoop`, `lastErrorFor`, `markExpired`, `note`, `noteError`, `notifier`, `putUploadBytes`, `queueDepth`, `queueFrame`, `reactionsFor`, `recoverFrame`, `startSocket`, `takeUpload`.

**Nineteen command-shaped with a live twin under a different name**: `archiveChannel` (`archive`), `channels` (`sidebar`), `conversationOpen` (`open_dm`), `createChannel` (`create`), `deleteMessage` (`delete`), `editMessage` (`edit`), `followThread` (`subscribe_thread`), `joinChannel` (`join`), `leaveChannel` (`leave`), `members` (`directory` with kind members), `people` (`directory` with kind users), `ownProfile` (`person`), `renameChannel` (`rename`), `saveThumb` (`thumb`), `searchFiles` (`search` with kind files), `unsnooze` (`snooze`), `uploadBegin`, `uploadCommit`, `uploadCancel` (all three are `upload` on the live path).

**Seven with no live twin at all**: `diagnostics`, `dnd`, `markAllRead`, `prefs`, `presence`, `setPref`, `workspaces`.

That last group is the paragraph that matters. Those seven are the manager's command set, and they are exactly the names this TUI was asking into a switch that had no handler for them - the same list that came out of the adapter audit as nine dead sends, with `connect_all` and `upload_cancel` alongside. The TUI was written against the manager layer, the layer the binary does not build. That is why nine of its asks went nowhere, why the renames were repair rather than tidying, and why the Activity card drew empty while a test said its shape was right.

Two ways forward, and they are the same choice as the reply-shape one: either the live layer grows the seven commands the TUI wants, or the TUI stops asking for them. Tonight did the second for all seven, with a comment at each site. If the first is what he wants, the work is seven handlers in `commands.go`, and this page says which seven.
## the seven with no live twin: four grown, three left

Grown on the live layer, on 1 January night:

- **`dnd`** - reads `dnd.info` for the signed-in user, and sets or ends a snooze with `dnd.setSnooze` and `dnd.endSnooze`. A `minutes` above zero sets, below zero ends, absent reads.
- **`presence`** - up to fifty people, one `users.getPresence` each and in order, `unknown` for anyone Slack will not answer for. `set_presence` remains the write; this is the read the DM list makes.
- **`mark_all_read`** - one `client.counts`, then one `conversations.mark` per unread channel at its newest message, capped, with what was skipped and what failed named in the answer rather than swallowed.
- **`diagnostics`** - this process's own state: version, protocol, session, socket, cache occupancy, caps, and rss when the OS answers. It asks Slack nothing, because a screen that needs the network cannot tell you why the network is the problem.

Left out, with the reason in the map:

- **`prefs` and `set_pref`** - Slack has no API that writes a preference. The read is `notify`, and a settings card that offers a switch with nothing behind it is the bug this whole night was about.
- **`workspaces`** - this sidecar is one team. A list of one is not a list.

That closes the seven. What is still owed is a test for each of the four, of the kind written tonight: one that fails when the handler is reverted, on the live path, with the fake Slack answering.
## the three-place read over every handler, 1 January night

A value can be lost at the socket (never asked for), at the store (asked for and dropped), or at the answer (kept and not sent). Read across the 77 names in the `commands` map.

Twenty-seven handlers return `done(...)` and nothing else - ok, or ok with a code. For a write that is the honest answer and not a loss: `react`, `pin`, `unpin`, `save`, `unsave`, `star`, `invite`, `kick`, `leave`, `delete`, `edit`, `mark_read`, `mark_thread`, `add_bookmark`, `remove_bookmark`, `close_dm`, `archive`, `create_section`, `delete_section`, `move`, `remind`, `finish_reminder`, `subscribe_thread`, `unsubscribe`-shaped calls, `set_topic`, `set_purpose` and `snooze`.

Three of those were losing something worth keeping, and the difference is visible beside them:

- **`set_topic`** and **`set_purpose`** passed `nil` for the answer and returned `done(...)`. `conversations.setTopic` and `conversations.setPurpose` both return the channel, so the new topic was thrown away and a card that had just set one had to ask for the channel again to draw it. `rename` sits directly beside them and goes through `changed(ctx, method, form)`, which keeps the channel and re-reads it. Both now do the same.
- **`save`** discards two answers (`saved.add`, and `saved.update` when the date moves). Left alone: `saved.add` answers ok and nothing else, so there is nothing to keep.

What this pass does not cover, said plainly: it reads for a discarded answer and an ok-only reply. It does not read every field of every answer against the UI that draws it - that is the `apply_*` audit in `docs/adapter-plan.md`, and between the two pages a handler is checked at both ends.

## the overdue rule and the two slow commands

Read 2 jan, after the spec pass. `ipc.rs` keeps every command that has gone out and not been answered
(`inflight`, `ipc.rs:92`), and the loop asks once a frame whether the oldest one has waited too long:
`c.overdue(Duration::from_secs(45))` (`main.rs:501`). When one has, the status line names the command,
which is the right shape - "the sidecar has not answered `history`" is something a person can act on.

The rule does not know which commands are slow. The sidecar's own timeout has that distinction:
`slow = {upload, save_file}` (`commands.go:37`) are the two that move bytes and they run without the
60-second patience cap. So a large upload over a slow link legitimately takes longer than 45 seconds,
and the client tells the person the sidecar has stopped answering while the transfer is working
perfectly. It is a false alarm on the one screen where a person is most likely to believe it.

The patch, for after the gate: give `overdue` the same exception the sidecar has - either a
`const SLOW: [&str; 2] = ["upload", "save_file"]` consulted before reporting, or simply do not push
those two into `inflight` in `send`, since neither has a reply anybody waits on. Two lines, and the
second version also keeps `inflight` from holding a string for a transfer that may run for minutes.

**A second, smaller thing in the same list.** `inflight` grows by one entry for every command sent,
including `typing` (every four seconds while somebody types) and `presence`. Entries clear when the
reply arrives, so a healthy pipe stays short. A sidecar that stops answering without dying - the exact
case `overdue` exists for - leaves every entry behind it, and the loop keeps sending typing frames: an
hour is 900 entries, each holding a command name. Not a leak worth a workstream, but a cap of a few
hundred is a one-line guard, and `overdue` already walks the list every frame.

## the composer's send has no client id, and the other send path has one

`workspace.send` reads `in.ClientID` and puts it on the wire as `client_msg_id`, then echoes it back
on the message it answers with (`commands.go:788`, `:809`). That field does two jobs: Slack drops a
duplicate of the same send, and the client matches the message that comes back to the row it already
drew.

`complete.rs:504` sends it, built by `say()` at `complete.rs:468` from two `RandomState` hashes.
`send_args` (`main.rs:1825`) - the composer's path, the one every message a person types goes through -
does not send it at all. So a message from the composer has no `client_msg_id`: Slack cannot drop a
double send, and the `message_new` that comes back carries `client_id: ""`, so nothing can match it to
anything. The screen's own optimistic row is drawn by the other path and not by this one, which is why
nobody has seen the second symptom yet.

That is the third time tonight that one action has two paths and only one of them is complete
(`save_file`'s destination, the thread send's request id, and now this).

The patch, for after the gate, in the shape that leaves one generator rather than two:

```rust
// lib.rs, beside the other public helpers
/// A fresh id for a message this client is about to send. Slack drops a duplicate of the same send,
/// and the sidecar echoes it back so a row on screen can be matched to the message that came back.
pub fn client_id() -> String {
    let lot = std::collections::hash_map::RandomState::new();
    let (a, b) = (lot.hash_one(0u8), lot.hash_one(1u8));
    format!(
        "{:08x}-{:04x}-4{:03x}-8{:03x}-{:012x}",
        a >> 32,
        a >> 16 & 0xffff,
        a & 0xfff,
        b >> 48 & 0xfff,
        b & 0xffff_ffff_ffff
    )
}
```

then `say()` uses `Some(crate::client_id())` and `send_args` adds `"client_id": oblak_tui::client_id()`.
Three files, none of them drawn, and it is not a change to make blind at three in the morning: the
generator has to move before the second caller appears, or the format string ends up in two places and
drifts the first time one of them is touched.

## expanding an unread asks for `after`, and the sidecar reads only `before`

`Action::ExpandUnread` is what the Activity view does when somebody opens a channel's unread messages:
it takes the row's read cursor and sends `history {team_id, channel_id, limit, after}` (`main.rs:1395-1419`).
`workspace.history` (`commands.go:488-500`) reads `in.Around`, `in.ChannelID`, `in.Before` and `in.Limit`,
and calls `w.api.history(ctx, in.ChannelID, in.Before, in.Limit)`. `in.After` is not read anywhere.

So the ask succeeds and answers the newest page of the channel. The person asked "what did I miss" and
is shown the last fifty messages, most of which they have already read, with no error to say the
question was not the one answered. A silent wrong answer is worse than the refusal `open_dm` gives,
because a refusal at least stops.

The fix is two files: `history` reads `in.After` and passes it, and `api.history` gains the parameter and
sets `oldest` on the form when it is non-empty (`conversations.history` takes `oldest` for exactly this).
It is written here rather than made because it changes an API signature in a file nobody has compiled
since the merge, and the window has enough of those already.

## the preview decoder allocates the whole photograph, and the comment says it does not

`preview.rs` opens with "Everything is scaled to the cell grid it will be drawn into, so a 6000-pixel
photograph costs the same as a small icon" (line 11). The scaling happens in `blocks()`, which runs
*after* `decode()` has allocated the whole image: `vec![0; output_buffer_size()]` for a png
(`preview.rs:83`) and the decoder's own full-size buffer plus a `Vec<[u8; 3]>` of every pixel for both
formats. A 6000x4000 photograph is 24 million pixels, which is 72 MB in the `Rgb` alone and as much
again inside the decoder, before a single cell is drawn.

The input is a sidecar thumbnail, capped at 6 MiB on the wire (`files.go:28`, `maxThumbBytes`), and
Slack's own thumbnail is already resized, so the ordinary case is small. The bound that is missing is on
*pixels*: six megabytes of a well-compressed jpeg is a very large image, and nothing between the file and
`decode` looks at the dimensions before the allocation.

Two things to do after the gate, in this order: make the comment true by checking the dimensions from
`read_info` / `decoder.info()` and refusing (or scaling on decode) above a pixel budget - the numbers
already exist, `maxThumbBytes` is the byte cap and a pixel cap belongs beside it - and then decide
whether a refused preview says anything to the person or is silently a shape, as it is today.

The one-line version, if the gate leaves time: a `const MAX_PIXELS: u32 = 16_000_000;` and a check after
`read_info()`, which is before any pixel buffer is allocated.

## 17. The draft a close keeps is the open channel's, not the channel it was written for

`kept::close` refuses the sends that were still going and then keeps the composer as a draft. On
this branch `refuse` puts the text back through `send_failed`, which fills the composer and says
"offline" - there is no per-channel outbox, by decision. So a message that was going to another
channel comes back in the composer of the channel that is open, and is saved under that channel's
key. The text is kept, which is the thing the test is named for; the channel it was written for
is not.

Found on 2 January while fixing `a_message_still_on_its_way_when_the_window_closes_comes_back_as_a_draft`.
Not fixed: it needs either the outbox, or a `refuse` that puts each going text away under its own
channel id instead of going through the composer.

## 18. `name_of` reads the names list and not the people map

`App::name_of` is what a mention is drawn through: `markup::reference` asks it for `<@U3>`. It
searches `App::names`, a `Vec<(id, name)>` filled by the names answer, and it never looks at
`App::people`, the map the directory and the person card fill. So a workspace where a person
arrived through `people` and not through the names answer draws them as `@U3`.

Found on 2 January: the fixture had no people at all, which is how five tests in `complete.rs`
and `markup.rs` were failing, and filling `people` did not fix them because the lookup goes to
`names`. The fixture now fills both lists.

Not fixed, and it needs a decision rather than a patch: making `name_of` read `people` first is
one line, and it changes which name wins where both are filled - a test that sets `names` alone
and expects that name would then be overruled by the person. Slack's display name is the better
answer for a screen, but that is the same question as the one stored name, and it is the owner's
to settle.

## 19. The scenery is in the tree and has never been compiled

`scripts/sweep.ps1` fails on this branch with one fault, and it is not the sweep:

    UNDECLARED oblak-tui/scenery/

`crates/oblak-tui/src/scenery/` holds `mod.rs`, `canvas.rs` and `scenes.rs`, 126 KB between them,
and **no `mod scenery;` declares it anywhere in the crate**. Nothing references it either: every
hit for the word in the rest of `src` is `theme.scenery`, the on/off switch, which is a different
thing. So those three files are not part of the build.

That is very likely why the koi frames have no pond in them. The switch exists, the art exists,
and the two have never been connected on this branch. Found on 2 January by running `sweep.ps1`
for the first time, which is the point of the script and the reason it is worth running.

Not fixed here: putting a module back into the build and calling it from the pane is drawing code,
and the drawing belongs to whoever owns the UI. It is written down so that the lineage question
has this in it.

`scripts/check-docnames.ps1` also reports four names that docs mention and the tree does not have:
`test_queue_overflow`, `test_sidecar_cache_cap`,
`TestCallRetryingTellsTheClientAboutARateLimit`, `TestNetworkFailuresAreToldApartFromSlacks`. It
prints them and exits 0, so nothing is gated on it. Either the docs are describing tests that were
never written or the tests were lost in a merge; that is the next thing to check.

## 20. The scenery compiles

Asked and answered on a scratch branch, thrown away afterwards: `mod scenery;` added to
`crates/oblak-tui/src/lib.rs`, `cargo check -p oblak-tui` run, branch deleted.

**It builds.** `Finished dev profile ... in 10.73s`, warnings only, no errors, and none of the
warnings are about the scenery's own code - the 96 on the library were there before. So the 126 KB
in `scenery/` is not stale art: it is a working module that nothing declares. Whoever owns the UI
has a pond to hook up rather than a rewrite to do, and the only thing missing between the switch
and the art is a `mod scenery;` and a call from the pane.

Not done: wiring it in, changing a scene, or keeping the branch. Compiling was the question.

## 21. The four test names the docs carry

`scripts/check-docnames.ps1` names four. `git log --all -S` settles what each one is:

- `test_sidecar_cache_cap` - **renamed, and the test exists**: `TestCacheCap` in
  `sidecar/client_test.go:435`, with `TestTheOnesOnScreenSurviveTheCap` beside it.
- `TestCallRetryingTellsTheClientAboutARateLimit` - **renamed, and the test exists**:
  `TestCallMapsRateLimit` in `sidecar/api_test.go:53`, written by `63103dc` under the longer name
  the docs kept.
- `TestNetworkFailuresAreToldApartFromSlacks` - **renamed, and the behaviour is tested**:
  `TestABadNetworkIsNeverASignIn` and `TestAGoodConnectionBetweenRefusalsResetsTheCount` in
  `sidecar/session_death_test.go`, from `f8814e0`.
- `test_queue_overflow` - **never written**, on either side of the wire. `crates/oblak/src/ipc.rs`
  has `QUEUE_DEPTH = 4096` and three `sync_channel` calls and no test about what happens when the
  channel is full. The nearest thing is `TestQueueingNeverWaitsOnAStuckWriter`
  (`sidecar/emitstall_test.go:56`), which is the sidecar's emit queue, not the client's channel.
  That is the one real gap of the four, and a full client queue dropping a frame is exactly the
  sort of thing that shows up as a stuck pane rather than an error.

So three are doc lines that did not follow a rename and one is a promise nobody kept. The docs rule
that stops this is worth having run: `check-docnames.ps1` prints and exits 0, so nothing is gated
on it, and three of these four have been wrong for weeks without anyone noticing.

## 22. The sidecar binary, run for the first time on this branch

`cargo` never builds `oblak-sidecar.exe` on its own here, and it was not in `target`. Built with
`go build` and run:

- **`selftest`**: `selftest ok: 230 bytes sealed, round trip matches`. The sealing path works.
- **`demo`**: the real line protocol, over stdin and stdout, against the fake Slack. Sent
  `connect`, waited, then `sidebar` and `history`:

      hello        {"protocol":1,"sidecar":"0.1.0"}
      connect      ok, session state "connecting", and a `session` event
      session      state "live" - a second event, after the reply
      sidebar      ok, channels with topic, member_count, is_member, unread, mention, last_read
      history      ok, messages with channel_id, ts, user_id, text
      events       user_upsert, presence, elsewhere

Three things worth knowing, all seen rather than assumed:

1. **`connect` answers `ok` before the session is live.** The reply carries `state: "connecting"`
   and a `session` event with `state: "live"` follows. A client that asks for the sidebar on the
   strength of the reply alone gets `no_session`: that is what happened when all three commands
   went in at once. The client here gates on `Live`, so it is right, and this is the proof of why
   that gate has to stay.
2. `elsewhere` came twice with identical data (`mention: 1, team_id: T2, unread: true`) in the
   demo run. Either the demo emits it twice on purpose or something emits per subscriber; not
   chased, and recorded because a duplicate event is the kind of thing that shows up as a bell
   rung twice.
3. The demo's message text arrives as `\u003c!here\u003e`: Go escapes `<` in JSON. serde decodes
   it back to `<` before markup sees it, so nothing on this side has to know.

`scripts/prove.ps1` stays unrun: it needs a workspace somebody is signed in to, and the sidecar's
`login` is his to run. What it needs is in its own header - a `oblak-sidecar.exe`, a channel, and
30 seconds.

## 23. What the sidecar costs, measured

Nothing has measured memory on this branch since the merge. `oblak-sidecar.exe`, built with
`go build`, driven through `demo` over its real stdin/stdout, resident set read from
`Process.WorkingSet64` at four points:

| point | working set | private bytes |
|---|---|---|
| started, before anything | 10,432 KB (10.2 MB) | 47,092 KB (46.0 MB) |
| after `connect`, session live | 13,588 KB (13.3 MB) | 50,036 KB (48.9 MB) |
| after `sidebar` and 50 messages | 17,564 KB (17.2 MB) | 54,256 KB (53.0 MB) |
| after 20 more pages, about 1,000 messages through the loop | 17,960 KB (17.5 MB) | 54,608 KB (53.3 MB) |

Peak working set 17,968 KB (17.5 MB).

**The number that matters is the last two rows together: twenty times the traffic cost 396 KB.**
The page cap holds, which is what the cap is for.

Read it honestly: this is the demo fixture, not a real workspace, so the message sizes and the
number of people are not his. Working set is what a person sees in Task Manager; private bytes is
what the process has asked the system for and Go's runtime keeps a lot of that reserved. And it is
the sidecar alone - the client's own cost is not measured here, because it wants a terminal and
`look` draws one frame rather than running the loop.

A fault of the measuring script, recorded because it looked like a fault in the sidecar: the first
run reported "did not exit on stdin close". It was the script redirecting the child's stdout and
never reading it, so the child blocked on a full pipe after twenty pages. Tested properly, **both
the plain and the demo sidecar exit on stdin close with code 0**, which is what `Ipc::drop` waits
for.

### The client's frame, measured on this tree

`alloc_probe::measure` wraps one `draw` at 200x60 in the counting allocator, which is what
`docs/memory.md` rule 7 is about. Run on this tree:

    frame allocation 200x60: 91,838 bytes with messages, 72,391 without

The last figure on record, from 26 December, was **81,251 with messages and 66,388 without**. So
the frame has grown **10,587 bytes with messages (+13%) and 6,003 without (+9%)** since then, and
the test's budget is 96 KiB (98,304 bytes). It passes, and there are 6,466 bytes of headroom left.

That is not a fault, and it is not nothing either: the comment above that test still quotes the
December numbers as if they were current, and the budget was set as "the measured floor plus
room". At 93% of it, the next feature that allocates in the draw path has nowhere to go. Worth
knowing before somebody adds one, which is the only reason to write it down.

## 24. The duplicate `elsewhere` is noise, not a bell rung twice

The demo run emitted `elsewhere` twice with identical data (`{"mention":1,"team_id":"T2","unread":true}`,
seq 4 and 5). Chased, because a duplicate event is usually a duplicate side effect:

- **The sidecar emits it unconditionally.** `quiet.go:103` `report()` walks the tally and calls
  `w.emit("elsewhere", ...)` on every count, with no comparison against what it last said. Two
  counts of the same workspace therefore say the same thing twice.
- **The client only sets state on it.** `apply.rs:1801` writes `elsewhere[team].unread`,
  `.mention` and `.expired` and does nothing else: no bell, no notice, no status line.

So a duplicate costs one line on the pipe and one idempotent write, and nothing a person can see.
Written down because the day somebody makes `elsewhere` ring, this becomes a double bell, and the
reason it does not today is one handler in `apply.rs` and nothing on the sidecar's side.


## 25. `cargo clippy`, run 2 jan, and the dead list it hands you

It runs. `CARGO_BUILD_JOBS=1 cargo clippy --workspace --all-targets` on this tree exits 0 with no errors, in
20.32s warm. That is worth knowing on its own: nothing here blocks a lint gate later.

What it generated, per target: `oblak-tui` lib 66 warnings, `oblak` bin 27, `oblak` bin test 23 (21 of them
duplicates of the bin), `oblak-tui` lib test 77 (63 duplicates), `oblak-tui` manifest 2. Three kinds inside that
pile are worth naming and the rest are style.

1. **Three `warning[E0133] unsafe_op_in_unsafe_fn`,** at `crates/oblak-tui/src/alloc_probe.rs:27`, `:31` and `:35`.
   That is the allocation probe added for the memory measurements. Rust 2024 wants an explicit `unsafe` block
   inside an `unsafe fn`. It compiles and measures today, so this changes nothing now; it is the one warning here
   that turns into an error on an edition bump, and the fix is three blocks.
2. **Two unused dependencies** in `oblak-tui`'s manifest: `base64` and `rayon`. Clippy suggests removing them.
   Left alone: a dependency list is not a doc claim, and nothing asked for it.
3. **The dead list, thirteen items with no caller.** This is the part worth reading, because a name with no
   caller is this project's recurring fault and clippy finds them for free.

**And one of the thirteen is the fault again, at full size.** `crates/oblak/src/kept.rs` is declared at
`main.rs:8`, and no file outside it names a `Kept`: nothing calls `Kept::load` and nothing calls `Kept::nowhere`.
Clippy reports both, plus `yes` (`kept.rs:32`) and both constants (`kept.rs:27`, `:28`), as never used. So the whole
persistence layer is written and never connected: the file
beside the theme, the drafts it carries between runs, the setting whose default has to be on, and the sentence
said once when the file cannot be read. 11 tests in that file build a `Kept` themselves, which is why the
suite is green over it. **On this branch the client saves nothing between runs and reads nothing back.**

The rest are small: `fill_card`, `items`, `found` and `person_item` (`app.rs:3848`, `:3850`, `cards.rs:188`,
`:192`, `:205`, `:283`), `str_of` (`complete.rs:359`), `each` (`motion.rs:60`) and `show` (`motion.rs:114`), each a
helper left behind by a change. A test that reads a private helper keeps it alive; none of these has one.

So the honest one-line state of this tree after clippy: it builds, it lints clean, and it keeps nothing across
restarts. The second clause is the one that would cost a person something, and it is the next thing to fix.



## 26. The shape of this project's faults, swept for on purpose, 2 jan

Four things tonight were the same fault: a thing written, complete, and named by nothing outside itself.
`render-frame.ps1` had never run (a parse error), `scenery/` compiled and was never declared, `kept.rs`
had eleven tests and no caller, and the parity page had thirteen commands with no sidecar behind them. So
the shape was swept for rather than waited for.

**The method, so it can be run again.** For every `mod X;` in a `lib.rs` or a `main.rs`, count the files
other than `X.rs` whose text contains `X::`. For every `.ps1` and `.cmd` under `scripts/`, count the files
other than itself that name it, keeping docs and code apart. And the cheap half, `cargo clippy
--workspace --all-targets`, whose dead list is section 25. 33 modules and 7 scripts, on this branch, at
`120a6e5`.

**One module is named by nothing, and it is 160 lines: `crates/oblak-tui/src/backdrop.rs`.** It is declared
`pub mod backdrop;` at `lib.rs:8` and no file anywhere contains `backdrop::`. That is the whole module:
`wear` (the OSC 10, 11 and 12 asks that change the terminal's ink, paper and cursor), `GIVE_BACK` (the same
three, given back when oblak leaves), `deaf` and `page` and `named` (whether this terminal will listen at all,
and whether it is a page in an app that draws slowly), `send`, and `profile`/`profile_path` (a Windows
Terminal profile with `opacity: 78` and `useAcrylic`, which is the only way a Windows Terminal window can be
seen through). On this branch the terminal's paper is never asked for and never given back, and that profile
is never written. `Theme::wear` is a different method on a different type and does not reach any of it.

**The blind spot, named plainly: `pub mod` blindness.** `pub mod` and `pub fn` in a library crate are
public API, and rustc's dead-code pass does not look at public API. clippy inherits that exactly. So a
whole module can be complete, documented, tested against itself, and called by nothing, and every green
run in this tree will say nothing about it. That is why four of these sat through a suite that was green
for days: the compiler sees a private helper nobody calls and says so; it does not see a public module
nobody calls, because that is what a library is supposed to be full of. **A green run is evidence about the
tests, and no evidence at all about whether anything calls the code the tests build by hand.** The sweep
above is the only thing in this repository that asks the second question.

**And it may be alive on main, which changes what the lineage decision costs.** It is a UI module and this
branch's UI is sessions'; the callers may be on the other lineage. So the honest finding is "nothing on this
branch calls it", not "nothing calls it anywhere" - and checking main is his, not mine.

What that means for the koi question, said as plainly as it can be: the module that asks the terminal for
its ink, its paper and its cursor, gives all three back on exit, and writes a translucent Windows Terminal
profile is 160 lines that nothing on this branch calls. That is not a screenshot problem. It is the
difference between a terminal application that looks like itself and one that looks like a default console.
If the other lineage calls it, then choosing that lineage buys the paper and choosing this one buys tonight's
backend - and the price of the choice goes up in both directions. He should know that before he picks.

**The scripts are all alive, with one thing worth knowing.** Seven of them, every one named in the docs.
`check.cmd` is the only one anything automated runs: `.githooks/pre-push` calls it on every push and
`push.cmd` calls it before pushing. The other five - `balance.ps1`, `check-docnames.ps1`, `prove.ps1`,
`render-frame.ps1`, `sweep.ps1` - are run by hand and named only in markdown. That is what they are for, but
it means nothing checks that they still run, which is exactly how `render-frame.ps1` sat with a parse error
that nobody saw.

**What this sweep cannot see**, said plainly so the next person does not trust it further than it goes: a
call site behind a `cfg` or a feature flag, a script invoked through a name built from a string, a module
reached only through a trait object, and anything on the other lineage. It counts text, not behaviour.

**The tally for the night.** Four of the family found: `render-frame.ps1`, `scenery/`, `kept.rs`, and now
`backdrop`. Three of them by accident, one by looking. `kept.rs` is wired as of `120a6e5`; the other three
are findings, not fixes - `scenery/` is declared, `render-frame.ps1` is fixed, `backdrop` is his to decide
because it is UI.


## 27. The same sweep one level down, at functions, 2 jan

**Twenty-one public functions have no caller anywhere, every one of them in the interface and none in the
backend. The backend is wired; the surface has holes in it.** That sentence describes where this branch
stands better than any test count does.

Section 26 asked which modules and scripts nothing names. This asks it of every public function: for each
`pub fn NAME` under `crates/`, count the occurrences of `NAME(` in every `.rs` file, minus the definition
itself. Method-call syntax counts, so a zero means no caller of any kind - not `thing::NAME`, not
`thing.NAME`. Trait methods are skipped by name (`fmt`, `clone`, `eq`, `next`, and the rest).

The list follows. What matters first is the split: no `pub fn` in `crates/oblak/src` (the backend) or in
`oblak-store` is uncalled, so every hole is in the interface.

**Five of the 21 are second copies of what a key already does inline.** `toggle_section_at_cursor`
(`app.rs:2244`) does exactly what `keymap.rs:2601-2619` does by hand with `section_at_cursor` and
`toggle_section`. `choose_item` (`cards.rs:448`), `drop_item` (`cards.rs:458`), `next_team` (`cards.rs:562`)
and `move_choice` (`complete.rs:365`) have the same shape: a verb written on the type, and the key handler
doing the same work next to it. Nothing calls them, so nothing is broken today; the risk is a later caller
picking the copy that has since drifted, and then a key that behaves two ways depending on who called it.

**A duplicate pair is the dangerous kind, and worse than a hole.** A hole is a thing that does nothing, and
nothing is what a hole is supposed to do. A duplicate pair is two implementations of one key that will drift,
and the one a later caller picks decides the behaviour - so the same keystroke behaves two ways depending on
which copy someone reached for, and no test covers the pair because each copy has its own. The five above are
that kind: none of them is a hole that stays a hole.

**Two accessors nothing reads:** `ui` and `ui_mut` (`lib.rs:51`, `:57`) and `current_workspace`
(`app.rs:1380`). Callers read the field directly instead.

**Ten drawing helpers nothing calls:** `avatar` (`talk.rs:566`), `quiet`, `seal`, `upright` and `shelf`
(`paint.rs:79`, `:123`, `:198`, `:231`), `unfold` and `breath` (`motion.rs:152`, `:231`), `pad_into`
(`text.rs:112`) and `too_large` (`preview.rs:82`). Plus `backdrop`'s own four, already counted in section 26:
`page_here`, `deaf_here`, `fine_here`, `profile_path`.

**What this is, and what it is not.** It is a map of what a lineage decision has to re-connect: two
interface lineages were merged, this branch's drawing path calls some of what came with the other one, and
the rest is left standing with nothing reaching it. It is not a delete list - deleting a public function
whose caller lives on the other branch is how a merge becomes a rewrite. Nothing here is mine to change:
all 21 are in `oblak-tui`, and the interface is his and Opus's.

**The method's own blind spots**, the same as section 26 plus one: a function reached only through a
function pointer or a `dyn` call reads as uncalled, and one called from a macro would not be counted as a
plain `NAME(`. Neither appears in this tree at the moment; the first would be worth a second look if the
interface ever grows a callback table.


## 28. The sidecar's test suite does not build, found 2 jan while checking something else

`go test -count=1 ./...` in `sidecar/` fails at the build step, not at a test:

```
.\api_errors_test.go:64:25: e.Temporary undefined (type *apiError has no field or method Temporary)
.\emoji_test.go:17:9: undefined: muxServer
.\emoji_test.go:21:5: undefined: writeJSON
.\last_error_test.go:14:61: undefined: server
.\notify_test.go:10:66: undefined: manager
.\sidebar_me_test.go:14:49: undefined: presenceEntry
```

**The cause is a tag that went on one side only.** `sessions.go`, `runtime.go` and `notify.go` carry
`//go:build manager` - tagged out of the default build at the 04:00 gate on 2 jan, with
`docs/manager-deletion.md` naming the deletion as its own workstream and saying in as many words not to
remove the tag as tidiness. Their tests were left in the default build, so the test binary cannot link.

**The scale.** 157 test files and 570 test functions in that directory. Tagging the failing files out one at
a time got to 36 files before I stopped, and the loop had only reached `emoji_test.go` alphabetically - so at
least 36 files are dark and the enumeration is not finished. **Not one of the 570 test functions has run
since the tag went in at 04:00 on 2 jan.** The 247-test figure in the project notes predates that.

**One of them is not a tagging problem.** `api_errors_test.go:64` calls `e.Temporary` on `*apiError`, and this
lineage's `apiError` has no such method. So part of the corpus is the other lineage's tests rather than
this one's tests that happen to be untagged, and no amount of tagging will make that file pass.

**The rule was then applied, and the tree carries it now.** A test file takes the same build tag as the code
it tests, matched by the symbols it uses and not by the failure list: **56 test files carry `//go:build
manager`**, each one naming only symbols that live in `sessions.go`, `runtime.go` or `notify.go`. That is a
mechanical rule and it was applied mechanically. Nothing was deleted, nothing was moved.

**One was mis-tagged and put back.** `attach_test.go` names a missing harness *and* three fields this
lineage's `slackAttachment` does not have, and a loop that could only see "undefined" tagged it - which
would have hidden a real gap behind a tag. It is untagged again, and that mistake is the reason the rule is
"the tag of the code it tests" and not "the tag that makes the build pass".

**What is left, which is the number that matters: two files, and it is a floor, not a total.** The build now
stops at ten errors, all of them in these two, so files later in the alphabet have not been reached:

- `api_errors_test.go`: `e.Temporary` - `*apiError` on this lineage has no such method.
- `attach_test.go`: `ImageURL`, `TitleLink`, `ServiceName` missing from `slackAttachment`; `Thumb64`
  missing from `slackFile`; `slackReaction` undefined.

Those two are this lineage's own tests, written against types this lineage then changed or dropped. Fixing
them means deciding, field by field, whether the type should grow the field back or the test should stop
asserting it - which is a judgement about which lineage's message shape this sidecar is meant to speak, and
that is the same question as the lineage decision. **So the count to carry forward is: at least two test
files, and the enumeration stops at the compiler's ten-error limit.** Running the same loop with the tag
rule and no stopping would finish it in an hour.

would run `go test`, see it pass, and read that as coverage of a suite that is mostly not running. Tagging the
whole corpus would gut it silently. `git checkout -- sidecar` put every file back as it was; nothing in this
section is a change to the tree.

**The triage, so the decision is cheap.** Every test file was read for the names the excluded code took with it
(`manager`, `server`, `presenceEntry`, `muxServer`, `writeJSON`, `serverWith`, `runLines`) against the names this
lineage builds (`client`, `workspace`), counting code lines only:

- **52 files name only the excluded things.** These are the manager lineage's tests. They are the safe half:
  they take the same `//go:build manager` tag as the code they test, and nothing else changes.
- **20 files name both.** These are the work: each one tests behaviour that exists on both sides and has to be
  read before anything is decided about it. `presence_test.go`, `quiet_test.go` and `session_death_test.go` are
  in here, and those three are the ones worth reading first, because presence, quiet and session death are
  behaviours this lineage also has.
- **85 files name neither** and are not affected either way.

So 72 of 157 files are dark, not 36 - the loop's count was the alphabetical prefix of the same set.

**What it needs is its own workstream, next to `docs/manager-deletion.md`:** per test file, decide whether it
tests this lineage (then port it to `client`/`workspace`) or the manager's (then it takes the same tag as the
code it tests). Until that is done, `go test` cannot run at all, `check.cmd` fails at the Go step as well as
at the Rust parity test, and the sidecar's tests are dark - which also means every Go change made since 04:00
has been unproven, including anything I do there.

**What this means for the branch, said plainly.** Every Go test number quoted for this tree - the 247 in the
project notes, and any I gave tonight before finding this - predates 04:00 and describes a suite that no
longer links. A green Rust count does not cover the sidecar and never did. So of the two lineages on offer,
one of them is carrying **570 Go test functions that have not run since the merge**, and the other one's
tests are the ones that do run. That belongs in the lineage decision next to the `backdrop` question, because
it is the same kind of fact: what a choice buys, and what it costs.

**How it turned up.** Checking Â§17 item 2's claim that `user_upsert` was the one event the queue could not
merge. The claim was false, and the check for it found a suite that cannot run. That is the argument for
checking a claim rather than trusting the sentence it sits in.


## 29. The reply-arms port, and the four shapes its reading found, 2 jan

Between 09:00 and 14:00 on 2 January the interface's way of reading an answer was ported into this
branch: **every reply is now read by the command that asked it, not by the shape of its payload.**
Fourteen commits, none compiled, because the window is 04:00 to 09:00. What follows is what the port
changed, what its reading found, and what none of it proves.

### What changed

1. **An ask is kept under the id it goes out with.** `App::sent` had exactly one caller in the tree
   and it was a test (`complete.rs:778`, a hardcoded id 70); every real ask left through the outbox
   drain with `let _ = c.send(...)` and the id was discarded, so `pending` was empty in a running
   client and no answer could find the command that asked it. The drain records it now, and the asks
   the loop sends itself - `hello`, `connect` - are recorded through `App::ask_sent`. Same fault
   family as `kept.rs` and `Effect::Open`: written, never connected.
2. **`answered(app, ask, id, data)` dispatches on the command**, at the top of the `ok: true` arm,
   with `app.fill_card` called first for every answer. Anything without an arm falls through to the
   shape checks that were already there, so the port could not stop anything that worked.
3. **Two things that were written and called by nothing are connected.** `fill_card` was mentioned
   only in its own definition, so a card that asked the sidecar for its list kept its spinner for
   ever; and nothing set `app.commands`, so `/` offered nothing in a real session.
4. **Two payload fields the client dropped are read.** The sidebar's `keywords` and `notify`
   (`commands.go:415`) and the reply to `set_keywords` (`commands.go:1542`), which are what the bell
   reads; and the emoji answer's `names` and `aliases`, which fill `own_emoji` and `emoji_alias` -
   read by the `:` completion and the picker, written by nothing since they were initialised.
5. **A sent message arrives from the answer when the socket does not echo it.** The sidecar's `send`
   returns the posted message and does not emit it (`commands.go:787-811`), so while the socket is
   down the answer is the only copy; nothing read it.

### The four shapes the reading found

The reading is `docs/port-review.md`, one entry per commit including the ones that found nothing.
Four faults came out, and the shape of each is worth more than the fix:

1. **An arm that trusts the wrong side of the pipe.** The `emoji` arm routed to a decoder for
   `{emoji: {name: url}}`, which is Slack's raw answer, not what this sidecar sends
   (`654a638`). The `send` arm took the channel from the ask, which for a forward is the channel the
   message came from rather than the one it went to (`295e317`). Both were found by reading the arm
   against the Go builder, not against the arm's own comment.
2. **A ported arm that closes a branch this client already handled better.** `save_file`'s arm set
   the status line and returned, skipping the branch that hands the path to the desktop's opener and
   keeps it on the card that asked (`bbc38e0`). `main`'s arm is thin because `main`'s loop does that
   elsewhere; porting the thin arm here took the thick behaviour away.
3. **A fixture that agrees with its test instead of with the builder.** The `commands` test asserted
   a `/deploy` name, which is Slack's shape; `slashList` strips the slash before answering
   (`commands.go:949`), so a name crosses the pipe as `deploy` (`abb1a35`).
4. **A decision that looked like a move.** `send` and `forward` were on the port's list as the fourth
   move. They are not a move: this branch applies a sent message from the `message_new` event and
   `main` applies it from the reply. Doing both naively inserts a second copy in a client that works
   today. The evidence that settled it is that the sidecar does not emit its own sends
   (`commands.go:810`), so the answer is the only copy when the socket is down - and `push_message`
   already replaces a row with the same ts (`window.rs:61-65`), which is what makes both doors one
   row.

### What none of it proves

- **Nothing here has been compiled.** Every claim above is a reading. The first build is 04:00 and it
  will have fourteen commits of unbuilt code to get through; the arms' field types were read out of
  `app.rs` and the Go handlers, not out of a compiler.
- **No test has run**, including the six written with the port. Their fixtures are the sidecar's
  shapes as read, which is the best available and is not the same as a green run.
- **The two Go shape files stay his**: `api_errors_test.go` (`apiError.Temporary`) and
  `attach_test.go` (`ImageAttachment` fields, `slackFile.Thumb64`, `slackReaction`).
- **The `hello` arm cannot fire yet**, because the greeting is asked by `Sidecar::start`
  (`sidecar.rs:71`), which has no `App` to record the ask in.

### The one method note

Three of the four shapes above are invisible to a compiler and to a green test run. They are visible
only by reading a change against the thing on the other side of it. That is the same conclusion §26
and §27 reached from the other direction, and it is why the reading was pulled forward rather than
left for the window.

### The commit rule, 2 jan

Written down because a commit message claimed a test the commit did not carry.

**A commit message may only claim a test when that test's file is in the same commit's diff.** Before
the word "Test:" goes in, the staged change is read for the test file. If it is not there, the
sentence does not go in - and when a test is dropped while writing it, the message changes in the
same breath, not in a later commit. The same holds for "verified" and "proven": until the 04:00 build
has run, nothing in this branch has been proven, and the word does not appear.

The failure: `d350b34` claimed a boot test that was dropped as flaky while it was being written, and
the message was not changed to match. Caught by reading the message against the diff, which is the
only thing that catches it.

One instance, not two. The first draft of this paragraph said two, because the same day also had a
script report an edit it had not saved - a code claim, caught by reading the file back before
anything was committed. Writing a tidy pair where one instance exists is the same fault one layer up.


### The next list, written 2 jan 14:59

In order. The first two are the window's, the rest is daytime work that needs no compiler. Anything
marked **his** is not mine to take.

1. **04:00: build the Rust tree first.** Fifteen commits of unbuilt code, the reply-arms port among
   them. Read the failures, not the summary. An arm whose field type was read wrong is one line.
2. **04:00, after that: the Go suite.** `harness_test.go` has never been compiled, 56 test files
   carry `//go:build manager`, and the last measured state is that the suite does not link. Count
   what compiles and report the number as measured, not as expected.
3. **Make `hello` reachable.** `Sidecar::start` (`sidecar.rs:71`) sends the boot asks with no `App`
   to record them in, which is why the `hello` arm cannot fire. Giving `start` the app is small and
   closes the last arm that exists but cannot be answered. It also puts the boot answers on the same
   path as every other answer, which is the whole point of the port.
4. **§30: `each` throws every error away.** The design and the test are already written in that
   section; nothing has been applied.
5. **§31.1-31.3**: an answer that never comes is never noticed; quitting does not do what a dead
   sidecar does; a sidecar that closes stdout and stays alive is never reported dead. Three
   client-side seam faults, all readable without a compiler.
6. **his**: the two Go shape files (`api_errors_test.go`, `attach_test.go`), `App::tab`, `backdrop`
   and the 21 uncalled UI functions, the parity page test that is red on purpose, and any merge.

The rule for the daytime ones is the one this section is about: read the change against the thing on
the other side of it, and write down what the reading found even when it found nothing.

## 39. the command table, counted against the client's reply dispatch

The sidecar's map answers 79 commands. The client reads a reply in one of three ways, and this is
the count of which:

- **by name** - a labelled arm in `apply.rs`. Seventeen labels cover 26 commands (`"send" | "forward"`,
  `"mute" | "notify" | "star" | "move" | "delete_section"`, `"invite" | "kick"`, and the single ones).
- **by shape** - no name, and a chain of 19 `else if data.get("...")` branches decides instead, on
  which keys the answer carries: `query`+`files`, `members`, `purpose`, `sidecar`+`protocol`,
  `snooze`, `prefs`, `presence`, `reactions`+`ts`, `files`, `next_cursor`+`channels`, `marked`,
  `emoji`, `unread_channels`, `next_cursor`, `connected`, `usergroups`, `user`.
- **not at all** - the reply arrives and nothing looks at it. For a mutating command that is fine when
  a gateway event carries the effect (section 37.1); for a query it is the fault section 33 found.

Counted from the tree on 2 january: 26 commands have a named arm, 4 are not sent by the client at all
(`draft`, `edit_draft`, `mark_thread`, `statuses`), and 49 have no named arm. Of those 49, nine are
named somewhere else in `apply.rs` - `bookmarks`, `channel_info`, `drafts`, `files`, `mark_read`,
`pins`, `prefs`, `reactions`, `threads` - so their replies are read, by a shape branch or by a card.
That leaves **40** commands whose reply has no named arm and whose name appears nowhere in `apply.rs`.

That list is not a list of unread replies, and saying it was would be the mistake this document keeps
catching itself in. A reply is read by shape when its keys match one of the nineteen branches, and the
branches already account for several of the 40 without naming them:

- `mark_all_read` answers `{marked, skipped, failed, cap, candidates}`, and the `marked` branch reads
  it - which is also why the arm that reads `channels` (37.5) matters less than it looked.
- `search` answers `{query, page, total, results}`, and `query`+`files`... does not cover it: that
  branch wants `files`, so the plain message search is read by the `query` key only if another branch
  takes it. **To check.**
- `channel_info` answers `{channel, members, ...}` and is named in `apply.rs` (line 1556), so it is
  read by name after all - it is in the nine, not the forty.
- `activity`, `saved`, `scheduled`, `reminders`, `diagnostics`, `set_pref` are in the forty with no
  shape branch that obviously matches them. Each needs its handler's answer keys read against the
  nineteen branches. **This is the next pass and it is a per-name read, not a grep.**

What this section does establish: the client's reply dispatch is **two mechanisms, not one**, and any
check that looks only for a named arm will call 49 commands unread when nine of them are read by shape
and several more by a card. The count that matters is not "how many have an arm" but "how many replies
nothing looks at", and that number needs the per-name pass.

The four residue commands from the parity page, for the record: `draft` and `edit_draft` are a rename
away from being useful (the client sends `drafts`, `save_draft`, `delete_draft`; a single draft by id
is what a draft pane would want), `mark_thread` is cheap to wire (the ts is already in the row that
would send it) and `statuses` is pointless while the client draws a status from the user record it
holds. None is worth doing for parity; all four are cheap to name if he ever wants them.

### the third mechanism, and the seven that looked like gaps

The pass above assumed two mechanisms. There are three. A reply also finds the ask that is waiting
for it by id and hands the answer to `fill_card` (`apply.rs:1669`, `cards.rs:283`), and `items()`
builds the card's rows from seven keys whatever the command was called: `found`, `files`, `channels`,
`users`, `bookmarks`, `scheduled`, `reminders` (`cards.rs:301-355`). A card's reply therefore never
names its command in `apply.rs` and is read anyway - which is why the forty looked so large.

Measured, one at a time, for the seven that looked most like real gaps:

- **`saved`** answers `{found, due}` (`commands.go:1160`) and `found` is the first key `items()`
  reads. **Read.**
- **`scheduled`** answers `{scheduled: [...]}` (`commands.go:884`) and `scheduled` is read at
  `cards.rs:347`. **Read.**
- **`reminders`** answers `{reminders: [...]}` (`commands.go:1755`) and `reminders` is read at
  `cards.rs:355`. **Read.**
- **`activity`** folds the feed into `channels`, `threads` and `mentions` (`commands.go:1343`) and the
  card reads `channels`. **Read**, at least the channel rows; whether the other two columns are drawn
  from the same answer is the card's business and it draws them.
- **`search`** answers `{files, total}` for the file kind and the message shape for the other; the
  search pane has its own branch and `a_search_reply_fills_the_pane` proves the reply lands. **Read**
  by shape, and the one test in the tree that proves a reply of this kind arrives.
- **`prefs`** answers `{prefs: {...}}` and the `prefs` shape branch at `apply.rs:1753` reads it.
  **Read** by shape - which is how the settings card gets its switches, before today's wiring gave
  them a way to write.
- **`set_pref`** answers `done(...)` - nothing at all. **Nothing to read**, and that is correct for a
  mutation: the switch is redrawn from `prefs` the next time the screen opens. The status line is the
  only feedback, which is why it says what it says.

**Open: `diagnostics`.** The map has it (`commands.go`), and no function called `diagnostics` exists
by that name in `commands.go`, so its handler is somewhere else and its answer keys are not written
down here yet. It is the one of the seven that this pass cannot close, and it is a one-name read for
the next one.

What that leaves of the forty: the card keys account for the query commands, the shape branches for
the rest, and the mutating bulk (`archive`, `delete`, `edit`, `join`, `leave`, `pin`, `react`, `save`,
`set_topic`, `set_purpose`, `set_status`, `set_presence`, `typing`, `mark_all_read`, `subscribe_thread`,
`add_bookmark`, `remove_bookmark`, `close_dm`, `open_dm`, `create`, `rename`, `schedule`, `unschedule`,
`remind`, `finish_reminder`, `upload`, `save_file`, `save_draft`, `delete_draft`, `unpin`, `unreact`,
`unsave`) is by the socket, which section 37.1 lists event by event. The count that matters - replies
nothing looks at - is now zero among the seven checked and unproven only for `diagnostics`.


### the forty, one line each

Answer keys read out of each handler in `commands.go`, matched against the three mechanisms. `card` means
`fill_card` reads a key the handler answers; `shape` means one of the nineteen branches; `socket` means
the visible effect is a gateway event in 37.1; `nothing` means the answer is empty and nothing else
carries it, which is right for a mutation whose screen re-asks and worth saying for each one.

| command | answer keys | read by | the proof |
| --- | --- | --- | --- |
| `activity` | channels, found, threads | **card** | the card reads `channels` |
| `add_bookmark` | none | **nothing** | no event, no answer key; the bookmarks card re-asks when reopened |
| `archive` | none | **socket** | `channel_gone` |
| `close_dm` | none | **socket** | `channel_gone` (`im_close`) |
| `create` | none | **socket** | `channel_upsert` |
| `delete` | none | **socket** | `message_deleted` |
| `delete_draft` | none | **nothing** | the drafts card re-asks |
| `diagnostics` | sidecar, protocol, connected, caps | **shape** | the `sidecar`+`protocol` branch |
| `edit` | none | **socket** | `message_changed`, and the sidecar emits it itself (37.3) |
| `finish_reminder` | none | **nothing** | the reminders card re-asks |
| `join` | none | **socket** | `channel_upsert` |
| `leave` | none | **socket** | `channel_gone` |
| `mark_all_read` | marked, skipped, failed, cap | **shape** | the `marked` branch |
| `open_dm` | none | **socket** | `channel_upsert` (`im_open`) |
| `pin` | none | **socket** | `pinned` |
| `react` | none | **socket** | `reaction` |
| `remind` | none | **socket** | the reminder due arrives as `message_new` from Slackbot |
| `reminders` | reminders | **card** | `cards.rs:355` |
| `remove_bookmark` | none | **nothing** | the bookmarks card re-asks |
| `rename` | none | **socket** | `channel_upsert` |
| `save` | none | **nothing** | the saved card re-asks |
| `save_draft` | none | **nothing** | the drafts card re-asks |
| `save_file` | none | **socket** | `save_progress`, then the file lands on disk |
| `saved` | found, due | **card** | `found`, `cards.rs:301` |
| `schedule` | at, id | **socket** | the message arrives as `message_new` when it is due |
| `scheduled` | scheduled | **card** | `cards.rs:347` |
| `search` | files, found, page, total | **card** | `found` and `files`; the pane has its own branch too |
| `set_pref` | none | **nothing** | `done(...)`: the switch is redrawn from `prefs` on reopen |
| `set_presence` | none | **socket** | `presence` |
| `set_profile` | none | **socket** | `user_upsert` (`user_change`) |
| `set_purpose` | none | **socket** | `channel_upsert` via the refresh |
| `set_status` | none | **socket** | `user_upsert` (`user_status_changed`) |
| `set_topic` | none | **socket** | `channel_upsert` via the refresh |
| `subscribe_thread` | none | **socket** | `thread_upsert` |
| `typing` | none | **nothing** | fire and forget: nothing comes back, and nothing should |
| `unpin` | none | **socket** | `pinned` |
| `unreact` | none | **socket** | `reaction` |
| `unsave` | none | **nothing** | the saved card re-asks |
| `unschedule` | none | **socket** | nothing to show, and the scheduled card re-asks |
| `upload` | none | **socket** | the file message arrives as `message_new` |

Counted from the rows: **5 read by a card** (`activity`, `reminders`, `saved`, `scheduled`, `search`),
**2 by a shape branch** (`diagnostics`, `mark_all_read`), **24 by the socket**, and **9 that answer
nothing** (`add_bookmark`, `delete_draft`, `finish_reminder`, `remove_bookmark`, `save`, `save_draft`,
`set_pref`, `typing`, `unsave`). Forty in total.

Every one of the nine has a screen that asks again when it is reopened, or is a mutation with nothing
to show. So no reply in the forty is unread, and the fault section 33 found - a command whose answer
nothing looks at - is not in this list. The first version of this paragraph carried wrong totals and
argued with itself about them; the rows were right and the sum was not, which is the failure mode of
every table in this document.

## 40. the sidecar's Go, read for what the client cannot use

Five areas, read end to end rather than where a client fix happened to touch them, with one question
for each: if this goes wrong, what does the screen show, and does anything say so.

### 40.1 the session store: right shape, and one silent path that is covered

`saveSession` marshals, encrypts with DPAPI, writes a temp file and renames it, so a crash cannot leave
half a session behind (`session.go:93-111`). `deleteSession` ignores only `IsNotExist`. Both good.

`loadAllSessions` skips a record it cannot read - undecryptable, or not JSON - with no record of
having done so (`session.go:57-88`). That looked like the fault `design-store.md` was written about,
and it is not: `loadSessionsReport` counts the unreadable records, `connect` consults
`sessionRecordUnreadable(teamID)` when the team is not found and answers `errUnreadableSession` rather
than "no such workspace" (`sessions.go:326-330`). So the person is told. What is not covered: a
*second* workspace whose record is unreadable is invisible in the list, and nothing says so until
somebody asks for it by id. The list is built from the records that opened.

### 40.2 the reconnect loop: the backoff is right, and the re-ask is in the loop

`keep` dials, counts consecutive refusals, gives up after two with `session{expired}`, resets the
attempt counter after a minute of a live socket, and waits `backoff(min(attempt,5))` plus up to 500 ms
of jitter (`live.go:30-77`). That is a correct loop.

On the first frame after a reconnect it emits `session{live}` and, when it was not the first hello,
`stale{sidebar}` (`live.go:196-203`). **Corrected the same evening:** this section first said nothing
re-asked for the sidebar and that the counts stayed wrong until the person switched channel. That was
wrong, and the source of the error was a comment rather than the code. The client's `stale` arm sets
`sidebar_wanted` (`apply.rs`), the loop sends `sidebar` whenever that flag is up (`main.rs:569`), and
`docs/reconnect.md` says the same thing in its own words: "the loop already sends `sidebar` when that
flag is up - the flag had no writer, not no reader". So the re-ask works, and the comment in the arm
that claimed otherwise has been corrected in the code.

The lesson is the one this document keeps learning: a comment is a claim, and this one was stale by the
time it was read. The code and the page agreed with each other; only the comment disagreed, and the
comment was believed first.
### 40.3 token expiry: three paths, all of them say so, none of them persist it

A refused handshake twice ends the socket loop with `session{expired}` (`live.go:56-63`); an API call
that answers `invalid_auth`, `not_authed`, `token_revoked`, `token_expired` or `account_inactive` goes
to `markExpired`, which sets the state and emits once, and does nothing on a second call
(`sessions.go:278-288`); a quiet workspace says `elsewhere{state: expired}` (`quiet.go:67`). Three
paths, one state, and the screen is told each time.

What none of them does is mark the stored record. So the next start loads the dead session, dials it,
is refused twice, and says expired again - correct, but it costs a handshake and a second of the
person's time on every launch until they sign in. A field on the record (`expired_at`) would let the
client say so before dialling. Worth knowing; not worth doing before the build.

### 40.4 history paging: one parameter missing, and a duplicate at every boundary

`api.history` sets `latest` from `before` and nothing else (`api.go:289-297`). Slack's
`conversations.history` treats `latest` as **inclusive** by default, so asking for the page before
`X` returns `X` again. `around` shows the author knew the parameter - it passes `inclusive: "true"`
deliberately for the older half (`commands.go:506`). The fix is one line, `form.Set("inclusive",
"false")` when `before != ""`, and it should wait for the build to prove the current state first,
because a client that merges by ts may already hide the duplicate.

`thread` pages with a cursor up to five times of 200 (`commands.go:525-528`), which is a real bound
with a comment saying so. `around` fetches two pages of 30 and reports `has_newer`.

### 40.5 four values computed in Go that the client never reads

This is the class the parent asked about, and it has five members:

- **`notify.reasons`** - the sidecar works out whether a notification fired for a mention, a dm, or a
  followed thread reply (`notify.go:369-381`) and puts the list on the wire. The client reads only
  `channel_name`/`channel_id` (`apply.rs:2153-2172`), so a thread reply and a direct mention ring the
  same bell and say the same sentence. The work is done and thrown away.
- **`notify.unread_hint`** - the count the notifier just bumped, never read.
- **`notify.at`** - the time, in seconds, never read. Nothing draws it, so the type does not matter
  yet; if something draws it, it is an `int64` where every other time on the wire is a `ts` string.
- **`session.snooze_minutes`** - two emitters send it (`runtime.go:1555`, `2378`) and the client's
  `session` arm reads team, user, protocol, sidecar and state, not this (`apply.rs:2173-2200`). So the
  settings screen's do-not-disturb row does not move when a session event carries the minutes.
- **`around.has_newer`** - the newer half of an around-page is reported and no client code reads the
  key, so a jump-to-message can page older and not newer.

None of the five is a crash. Each is a decision somebody made in Go that the screen does not honour,
which is the same shape as `read_state_changed` this morning: a value on the wire with no reader.

### 40.6 what is fine, written down so it is not re-read

The queue's frame loop, the notifier's dedupe before counting (`notify.go:360-367`), `apiError.Error`
returning code-or-message with no token in it, `safeErrorText` on every log line and on the error
record, the retry-once-with-the-token-in-the-body path with its log line (`api.go:117-133`), and
`clampPage`'s default and cap. Those were read and are right.

### 40.7 files.go and drafts.go: read, and files.go is the careful one

`files.go` is the most defensive file in the sidecar and it deserves saying so:

- `trusted` allows `https` on `slack.com` or any `*.slack.com`, plus the session's own API host
  (`files.go:33-44`). `fetch` refuses anything else with `not_a_slack_file`.
- Redirects are capped at five and the cookie and the bearer are **stripped the moment a redirect
  leaves those hosts** (`files.go:58-67`), which is the check that matters: a Slack link that
  redirects to a CDN is normal, and one that redirects to somebody else must not carry the session.
- `plainName` maps control characters and the nine characters a Windows path is made of to `_`, trims
  leading and trailing dots and spaces, truncates to 120 runes keeping the extension, and prefixes the
  reserved device names (`CON`, `PRN`, `AUX`, `NUL`, `COM1-9`, `LPT1-9`) so a download cannot become a
  device (`files.go:88-112`).
- `place` opens with `O_CREATE|O_EXCL` and numbers the name up to a thousand times rather than
  overwriting (`files.go:115-132`). `saveFile` removes the half-written file when the copy fails
  (`files.go:171`). `copyAtMost` reads one byte past the limit so "too big" is detected rather than
  silently truncated (`files.go:184-194`).

Two things worth knowing, neither a defect:

- a redirect to an untrusted host is still **followed**, just without credentials. Refusing it would
  break Slack's own CDN hops; the choice is defensible and it is a choice, not an oversight.
- `maxThumbSide = 4096` means one preview can be 4096x4096x3 bytes - about 48 MB - for the moment it
  is decoded and shrunk. The bound exists; it is just larger than the picture cache's whole budget.

`drafts.go` reads as the shape it is: a `draftSeconds` unmarshaller that accepts both a number and a
string for a time, `padDraftTS` padding to the microseconds Slack's delete guard wants, and
`draftRefusal` turning Slack's codes into sentences. Nothing there contradicts section 22's account of
it, and its five commands are the ones the client sends except `draft` and `edit_draft`, which the
parity page already lists.

### 40.8 runtime.go is the other lineage; the test build's break is go-tests.md's, plus one file

`runtime.go` is 2,969 lines and begins with `//go:build manager`. It is not in the shipped
binary: `main.go` builds `newClient(c)` and runs `serve(os.Stdin, c, k)`, and `newManager` is
called from one test and nowhere else. The shipped command suite is `commands.go`'s
`var commands = map[string]handler` over `(*workspace)` methods, 1,984 lines; `api.go` (313) is
the Slack web-session client under it, with `live.go` (330), `queue.go` (156), `quiet.go` (189),
`session.go` (123), `client.go` (615), `ipc.go` (181), `files.go` (418), `drafts.go` (298) and
`login.go` (406) around them. `notify.go` (431) is manager-only as well, and the shipped
`notify` is `(*workspace).notify` at `commands.go:66`, so the command is answered in both.

Read that way, runtime.go is not the largest untouched surface, it is the largest *dead* one,
and the two copies have already drifted: `maxThumbBytes` is 16 MiB at `runtime.go:1735` and
6 MiB at `files.go:28`, and the shipped one is the one that runs.

The test build is broken too, and `docs/go-tests.md` already carries this in far more detail
than a section here can: `managerWithUser` is defined in `notify_test.go`, which is tagged, and
nineteen untagged test files call it, so `go test ./...` stops at compile before a test runs.
That document has the plan - the generic helpers out into the untagged `harness_test.go`, the
manager-bound ones left where they are, then the tag for whatever still fails - and the counts
behind it. This section does not reopen it.

One thing that plan does not cover, and it is why extracting the harness will not by itself make
the corpus compile: `message_test.go` reaches past the helper. It calls `m.conversationOpen`
(line 170), `m.saveThumb` (183, 199, 206) and `errBadArgs` (170, 206), and all three exist only
under the manager tag. Moving `managerWithUser` cannot fix a file that names manager methods
directly; that file is either tagged as a whole, losing the seven tests in it that only touch
the wire types, or its three manager tests are split out. The nineteen that call the helper are
the first pass; the ones that also name a manager symbol are what the harness move leaves behind.

What the screen would show if this went unfixed: the 04:00 gate's Go step stops with
`undefined: managerWithUser` and nothing runs. `go build ./...` is unaffected, because no
untagged non-test file mentions any of the manager's names.

### 40.9 login.go: three ways it goes wrong that the screen cannot tell apart

`login.go` is 406 lines, shipped rather than tagged, and it is the one file in the sidecar that
opens a browser on the person's own machine. Its boundary is honest and stated: it creates a
throwaway profile, opens Slack's own page, waits, reads the `d` cookie and the `xoxc-` tokens
out of that profile, validates each workspace with `authTest`, saves it, then kills the browser
and deletes the profile (login.go:3-9). The parts that are careful are worth naming before the
three that are not: a token that is not `xoxc-` is skipped rather than stored (login.go:327), a
workspace that fails `authTest` is reported by name and the rest carry on (login.go:384-386),
nothing validated means "no workspace validated; nothing was saved" rather than a silent success
(login.go:400-402), and every line the file says reaches the card as a `login` event
(client.go:270-272, read by `apply.rs:1926`).

**A closed window and an unsigned-in one look the same.** `runLogin` loops until its deadline,
calling `capture` every two seconds (login.go:362-373), and every error from `capture` takes the
same branch: "no slack tab is open" (login.go:186), a refused connection once the browser is
gone, and a page that simply has no cookie yet are indistinguishable. Nothing asks whether the
process `startLogin` launched is still alive, though `s.cmd` is right there (login.go:58). A
person who closes the window at second ten therefore gets "waiting for a signed-in workspace..."
for the rest of the ten minutes (client.go:270) and then "nothing signed in before the timeout;
nothing was saved" (login.go:375) - a sentence that blames them for not signing in when what
happened is that the window they closed was never noticed.

**A wedged debugging port hangs login past both of its deadlines.** `targets` asks the CDP port
with `http.Get` (login.go:163): the default client, no timeout, no context. The ten-second
context `capture` is handed (login.go:365) reaches the websocket's read deadline (login.go:217)
and not this call. A port that accepts and then does not answer stops the login goroutine with
no way out: `login_cancel` cancels the context (client.go:166) and the goroutine never sees it,
and the next `login` is refused with `login_already_open` (client.go:260). The card stays on
"waiting for a signed-in workspace..." until the process ends.

**The profile that could not be deleted says so where nobody is looking.** `Close` retries the
delete twenty times over two seconds and, when it still fails, writes the folder's path to
stderr (login.go:133-136). The sidecar's stderr is inherited into the client's terminal
(crates/oblak/src/ipc.rs:127) rather than carried as an event, so the interface never shows it -
and the login card has closed by then. The one promise this file makes, "a login profile left on
disk is a session left on disk" (login.go:121-122), can fail silently. `removeprofile_test.go`
proves the retry works; nothing proves what the person sees when it does not.

None of the three is a Slack-shape problem and none needs a decision from him: the first wants
`capture` to notice that the process it started has exited, the second wants `targets` to take
the context and a client with a timeout, the third wants the failure emitted as a `login` event
beside the `say` lines already there. All three are the day's shape again - the fault exists on
disk or on stderr, and nothing puts it on the screen.
