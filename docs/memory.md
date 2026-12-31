# Memory boundaries

oblak's whole reason to exist is that the real client costs a gigabyte to show
text. That only holds if laziness is structural, not a habit. This file is the
list of things a later contributor is not allowed to quietly break, where each
one lives, and how a test catches it.

## The rules

### 1. The store holds a window, not a history

- Per channel: 200 messages by default, 2000 hard cap, oldest evicted first.
- Across channels: **eight**, oldest forgotten first (`MAX_HELD_CHANNELS` in
  `crates/oblak-store/src/lib.rs`). Decided by the owner on 26 dec, and the reason is that every
  channel kept is memory spent to avoid one page request: eight windows is 1,600 rows at the
  default cap, well under a megabyte, and a channel older than eight switches re-asks for one
  page which the sidecar's own four-channel page cache usually answers anyway. If eight ever
  feels slow in a session it becomes a settings row; it does not get built before that.
  Test: `the_ninth_channel_evicts_the_oldest`, and `ten_thousand_messages_across_two_hundred_channels`
  asserts the store holds eight after two hundred are written.
- The pane holds its channel the same way: it draws the store's window for the open channel, and
  that window is opened at the 2000-row hard cap, because paging back forty times must not hold
  forty pages. There is no second `Vec` beside it - `app.messages` is gone (review-log 352). A page
  arriving drops the newest rows, never the row being read. Test:
  `paging_back_holds_the_hard_cap_and_keeps_the_reader`, `a_live_message_at_the_cap_drops_the_oldest`.
- Enforced in `crates/oblak-store/src/window.rs`. `Window::insert` trims.
- Test: `test_window_cap` inserts 5000 and asserts both the length and that the
  oldest are gone.

### 2. History is fetched one page at a time, on demand

- 50 by default, 200 maximum, one page per request.
- Enforced in the sidecar's `history` handler and in the UI's `load_older`.
- Test: `test_page_cap` in the sidecar, `test_no_prefetch` in the UI (a fake
  sidecar asserts exactly one `history` command per scroll to the top).

### 3. Nothing decodes off screen

- Images decode when their row enters the visible range plus one screen.
- Enforced in `crates/oblak-tui/src/imgcache.rs`: `decode(row)` is only called
  from the paint path with the visible range.
- Budget: 32 MiB of decoded bytes, LRU eviction.
- Enforced in `crates/oblak-tui/src/imgcache.rs`: the eviction happens inside `put`, before
  the new entry is counted, so there is no moment when the process holds more than it
  promised.
- Test: `test_image_budget` decodes 200 images through the cache and asserts that the peak,
  not only the final figure, is inside the budget.
- What is still missing: previews are decoded when a message is opened, not from a visible
  range, so "off-screen rows hold metadata only" is true today by construction rather than
  by a test.

### 4. Startup loads four things

- Workspace list, sidebar sections, unread counts, the open channel's first page.
- Nothing else. No user directory, no channel directory, no emoji table beyond
  the cached one.
- Enforced in `crates/oblak/src/boot.rs`, which is a fixed list of commands.
- Test: `test_boot_commands` asserts the exact command sequence on a fake
  sidecar.

### 5. No polling

- Allowed timers: websocket ping (sidecar), reconnect backoff, typing expiry,
  one unread refresh 60 s after a reconnect.
- Enforced by review and by `rg "sleep\("`; every hit must be one of those four
  and carry a comment naming it.
- Test: `test_no_timers` fails on an unlisted `sleep`/`interval` call site.

### 6. Bounded queues, bounded frames

- Event queue: 4096 frames. On overflow the client drops the line and counts it - it does not
  block, because a reader that blocks stalls the sidecar behind it. The sidecar does the
  coalescing (counts and presence), which is where the state to coalesce lives.
- A dropped line can be the reply a pane is waiting for, so the count is taken once a frame: the
  status line says `the ui fell behind: N replies dropped` and the loop clears its in-flight
  state, or paging would wait for a page that was thrown away.
- Frame limit: 8 MiB both directions; over that is fatal. A line under the limit that is not
  JSON is not: the frame boundary is the newline, so an unreadable line costs that line, is
  counted, and the status line says `the sidecar sent a line this client could not read`. Closing
  the pipe over one bad line turned a cosmetic problem into a respawn.
- Enforced in `crates/oblak/src/ipc.rs` and the sidecar's `ipc` package. (This line used to name
  `crates/oblak/src/ipc/queue.rs`, which has never existed - corrected 26 dec, review-log 317.)
- Test: `dropped_lines_are_counted_and_taken_once`, `a_dropped_line_is_said_on_the_status_line`,
  `test_frame_limit`, and on the sidecar's side `test_queue_overflow`'s real names, which are in
  the audit list at the end of this file.

### 7. Paint allocates per frame

- The frame buffer is allocated once and reused. No `String` per message row
  inside the draw path; text is written into the buffer.
- Enforced in `crates/oblak-tui/src/paint.rs`.
- Test: `perf_frame_time` (p99 under 16 ms at 200x60) for the time, and
  `a_frame_allocation_is_measured_and_does_not_grow` for the bytes, through a counting allocator
  that exists only in the test build (`crates/oblak-tui/src/alloc_probe.rs`).
- **Budget: 128 KiB per frame.** Measured 26 dec, 200x60: 81,251 bytes with messages, **66,388 with
  no messages at all**. The second number is why the budget was 96 and not 64: the empty frame alone
  cost 66 KiB, so the drawing machinery is the floor and the message rows were only about 15 KiB on
  top of it. Borrowing instead of copying in `text::visible` (it copied every string in every frame
  to prove it had no control character) took 82,206 down to 81,251.
  Measured again on 31 dec, after the visual pass: **112,311 with messages and 92,587 without**. The
  floor itself grew, because every row is now built as a styled line rather than written straight into
  the buffer. This is a measurement, not a target: the budget is the measured floor plus room, and the
  test fails above it. The rise from 96 to 128 KiB is a real cost of the visual pass and he can
  overrule it.
  Measured again on 31 dec, rounds 736 and 737: **112,279 with messages at 200x60**, and at 200x20
  **103,175 with 200 messages and 103,178 with 2,000**, because the pane now builds only the rows that
  fit. The frame no longer grows with the page: what is left is the floor plus the rows on screen, and
  the test holds a 2,000-message page within a kibibyte of a 200-message one.

### 8. The sidecar's memory does not grow with the workspace

- Fixed-size caches: 4 channels x 200 messages, 2000 users, 500 channels.
- Enforced in the sidecar's `cache` package, one struct, no globals.
- Test: `test_cache_cap` drives 50 channels and asserts the numbers.

## The numbers

| Measure | Budget | Where measured |
|---|---|---|
| UI RSS, idle, one channel | ≤ 40 MiB | `perf_rss_idle` |
| Both processes, idle | ≤ 70 MiB | `perf_rss_idle` |
| Both processes, images on screen | ≤ 120 MiB | `perf_rss_busy` |
| Key to paint, p99 | ≤ 16 ms at 200x60 | `perf_frame_time` |
| Channel switch, cached | ≤ 100 ms | `perf_switch_cached` |
| Channel switch, cold | ≤ 400 ms to first paint | `perf_switch_cold` |

These are printed in the commit message whenever they move, and a regression
over 10% fails the check. There is no CI: nothing runs on a push but the local gate
(`scripts/check.cmd`, called by `scripts/push.cmd` and by the pre-push hook). Until there is
CI, "fails CI" means "fails when someone runs the gate on a machine that has the toolchains",
which is a weaker promise and should be read as one.

## Which of the tests named here exist

Every rule above names the test that catches it. Audited again on 26 dec by pulling every
`test_`/`Test` name out of `docs/*.md` and grepping the tree for each one - `scripts/check-docnames.ps1`,
which is the audit and not a test: 97 names, and the only three that match nothing are the ones
written under other names. `test_page_cap` is `TestAPageKeepsNoMoreMessagesThanTheCap`,
`test_queue_overflow` is `TestQueueingNeverWaitsOnAStuckWriter` and `TestADroppedFrameLeavesAGap`,
and `test_sidecar_cache_cap` is `TestPageCacheIsBounded` and `TestPageCacheOrderStaysBounded`;
`docs/ui-spec.md` carries the same list.
Written since the paragraph this replaced: `test_no_prefetch`, `test_cache_cap`, `test_no_timers`,
`test_image_budget`, `test_boot_commands`, `test_frame_limit`, `test_window_cap`. Still not
written, so the rule they name is a rule nobody is enforcing yet: every `perf_*` number in the
table below, and those need a live session. The numbers in that table are targets, not
measurements, until the tests that produce them exist.

## How to argue with this file

If a feature genuinely needs more than a window, more than one page, or a decode
off screen, the change is to this file first, with the measurement that justifies
it. Not to the code with the file left behind.
