# Memory boundaries

oblak's whole reason to exist is that the real client costs a gigabyte to show
text. That only holds if laziness is structural, not a habit. This file is the
list of things a later contributor is not allowed to quietly break, where each
one lives, and how a test catches it.

## The rules

### 1. The store holds a window, not a history

- Per channel: 200 messages by default, 2000 hard cap, oldest evicted first.
- Across channels: nothing bounds how many windows the store holds. Every channel opened stays
  held until something calls `forget`, so the rows in memory grow with the number of channels
  visited, not with the screen. Two hundred channels x fifty messages is 10,000 rows; five
  hundred channels at the full 200 each would be 100,000. Measured, not guessed:
  `crates/oblak-store/tests/scale.rs` writes 10,000 rows across 200 channels in 50 ms and reads a
  full window in 1.3 us, so the cost is memory, not time. A channel cap is **open**: the number
  is the owner's to pick, because every channel kept is one that does not re-ask Slack when it is
  reopened.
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

- Event queue: 4096 frames. On overflow, coalesce counts and presence, and mark
  channels stale rather than growing.
- Frame limit: 8 MiB both directions; over that is fatal.
- Enforced in `crates/oblak/src/ipc/queue.rs` and the sidecar's `ipc` package.
- Test: `test_queue_overflow`, `test_frame_limit`.

### 7. Paint allocates per frame

- The frame buffer is allocated once and reused. No `String` per message row
  inside the draw path; text is written into the buffer.
- Enforced in `crates/oblak-tui/src/paint.rs`.
- Test: `perf_frame_time` (p99 under 16 ms at 200x60) plus an allocation counter
  that fails if the frame allocates more than 64 KiB.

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

Every rule above names the test that catches it. Checked by grepping the tree for each
name (review-log 158). Written today: `test_boot_commands`, `test_frame_limit`,
`test_window_cap`. Not written, so the rule they name is a rule nobody is enforcing yet:
`test_page_cap`, `test_no_prefetch`, `test_no_timers`, `test_cache_cap`,
`test_queue_overflow`, `test_sidecar_cache_cap`, `test_image_budget`, and every `perf_*`
number in the table below. The numbers in that table are targets, not measurements,
until the tests that produce them exist.

## How to argue with this file

If a feature genuinely needs more than a window, more than one page, or a decode
off screen, the change is to this file first, with the measurement that justifies
it. Not to the code with the file left behind.
