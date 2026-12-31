# what was checked on this branch, and what this tree does not have

Every number and every test name in these pages is a claim about the code. This page is the record of the
checks that tie them to the tree in front of you, so a bound that moves or a test that is renamed shows up as a
mismatch rather than as a page that still reads well. Run on 31 dec against this branch.

## The bounds that hold here, with the line that holds them

| the page says | the constant | where |
|---|---|---|
| 200 messages per channel, 2000 hard cap | `DEFAULT_CAP = 200`, `HARD_CAP = 2000` | `crates/oblak-store/src/window.rs`, test `test_window_cap_keeps_the_newest_and_drops_the_oldest` |
| event queue 4096 frames | `QUEUE_DEPTH = 4096` | `crates/oblak/src/ipc.rs:12` |
| frame limit 8 MiB both directions | `maxLineBytes`, `maxResponseBytes` | `sidecar/ipc.go:17`, `sidecar/api.go:21`, test `test_frame_limit` |
| history page 200 maximum | the request's `limit` is clamped to 200 | `sidecar/api_test.go:105` asserts the clamp |
| uploads 1 GiB, thumbnails 6 MiB | `maxUpload = 1 << 30`, `maxThumbBytes = 6 << 20` | `sidecar/files.go:27,28` |
| the boot commands, and nothing else | `BOOT` | test `test_boot_commands`, `crates/oblak/src/apply.rs` |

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

## Next, in order

1. ~~**Error codes.**~~ Done above.
2. ~~**The paging merge rule.**~~ Done above.
3. **The sidecar's own tests.** Which of its files have a test beside them and which have none - `client.go`,
   `login.go`, `live.go` and `commands.go` are the ones to look at.
4. **Replies the client parses.** Every reply shape it reads against every command it sends, so a command whose
   answer nothing reads is visible.
5. **The login path.** `backend-gaps.md` (on the other branch) calls the IPC `login` a gap by design that answers
   `use_cli`; confirm that is what this tree does rather than assume it.

Each item ends either with a test named, or with a line here saying there is none and why.

## What no check can settle here

- Whether `drafts.list` wants a form post (what the sidecar sends) or a JSON body. The failure is visible on the
  first real sign-in as Slack's own error in the `error` field.
- Whether `search.messages` works with an `xoxc` token on a free plan. The command exists and reports Slack's
  code when it refuses, which is what makes the fallback message possible.
