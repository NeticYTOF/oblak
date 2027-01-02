# Memory boundaries

oblak's whole reason to exist is that the real client costs a gigabyte to show
text. That only holds if laziness is structural, not a habit. This file is the
list of things a later contributor is not allowed to quietly break, where each
one lives, and how a test catches it.

**On this branch, 31 dec:** four of the bounds below name modules that are not in
this tree - the image cache, the sidecar's fixed-size caches, the notifier and the
socket's frame queue - and eight of the test names below have no function here. The
perf readings in the table at the end have no producer on this branch either: there is
no `--frame-time` and no rss flag in `crates/oblak/src/main.rs`.
`docs/audits.md` says which, and what a green run on this branch does and does not
prove. The rules have not changed; the tree has not caught up with them.

## The rules

### 1. The store holds a window, not a history

- Per channel: 200 messages by default, 2000 hard cap, oldest evicted first.
- The two numbers are `DEFAULT_CAP` and `HARD_CAP`, in `crates/oblak-store/src/window.rs`.
- **Corrected 2 jan.** This rule used to say the caps were enforced in `apply.rs` by functions
  called `arrive` and `page`, that `window.rs` had been deleted, and that no test proved any of
  it. All three were wrong. `ChannelWindow::insert` places the message in ts order and trims
  from the front while it is over its cap, so the newest are kept and the oldest go;
  `insert_older` does the opposite on purpose, dropping the newest, because somebody paging
  back is reading upward and the page they just asked for must not be the one thrown away
  (review-log 334); `set_cap` moves the windows already in hand, not only the next one made.
  There is no `arrive` and no `page` in this tree.
- Test: `test_window_cap_keeps_the_newest_and_drops_the_oldest` in `window.rs` inserts 5,000
  and asserts the length is `DEFAULT_CAP`, the newest is the last one in, and the oldest is
  exactly `5,000 - cap` in. Also `inserting_a_known_ts_replaces_in_place`,
  `out_of_order_inserts_land_in_ts_order` and `a_cap_of_zero_is_one`.
- What is still unproven: nothing refuses a history request past `HARD_CAP`. `HARD_CAP` is
  read only by the store, so the client can ask for page after page and the window will keep
  answering; the cap bounds what is held, not what is asked for. That is the gap this rule
  leaves, and it is smaller than the one it claimed.

### 2. History is fetched one page at a time, on demand

- 50 by default, 200 maximum, one page per request.
- Enforced in the sidecar's `history` handler (`clampPage`, `api.go`) and in the UI at `apply.rs:1118`, which asks
  for one page with `before` when the top of the list is reached. There is no function called `load_older` in this
  tree; the page says so because this line used to name one.
- Test: `TestPageCap` in `sidecar/api_test.go` clamps nine asked-for limits, literal, and
  `test_no_prefetch` in `crates/oblak-tui/src/apply.rs` asserts one `history` ask when the top is
  reached, none while it is still out, and the next one once it has landed. Both written on 1 jan,
  neither compiled yet.

### 3. Nothing decodes off screen

- A picture is decoded when its row is drawn and it is not already held, and at most 48 of them
  are held at once (`PICTURES`, in `crates/oblak-tui/src/app.rs`, enforced by `keep_picture`).
- The bound is a **count, not bytes**. At the limit the whole map is dropped rather than one entry:
  a picture is cheap to ask for again, and a flush cannot grow.
- What 48 weigh is `width * height * 3` each, where the width and height are what the painter asked
  for with `thumb`. At a 120x60 thumb that is about 1 MB; at 400x200, about 11.5 MB.
- **Corrected 2 jan: this branch does have `crates/oblak-tui/src/imgcache.rs`, and it is the
  stronger rule.** `ImageCache` is a byte budget, 32 MiB by default (`DEFAULT_BUDGET`), with
  least-recently-used eviction inside `put`, so it is over its budget never - it tracks `peak` and
  the test asserts the peak, not the average. There is no `PICTURES` constant and no `keep_picture`
  in this tree; the count of 48 was the other lineage's rule.
- Test: `test_cache_cap` and `test_image_budget` in `imgcache.rs`. The first proves a third entry
  that does not fit pushes one out and that the peak never exceeded the budget; its own comment
  says what it does not prove, which is the eviction *order* - a plant that evicted the most
  recently used entry left it green.

### 4. Startup loads four things

- Workspace list, sidebar sections, unread counts, the open channel's first page.
- Nothing else. No user directory, no channel directory, no emoji table beyond
  the cached one.
- The commands are hello, session, connect, sidebar and one history page, each
  asked for by the answer to the one before.
- A workspace that is not open costs a socket, one unread count and one read of its
  mutes, eight workspaces at most. Nothing said in it is kept (`sidecar/quiet.go`).
- Enforced in `crates/oblak-tui/src/apply.rs`, from `App::begin`.
- Test: `test_boot_commands` in the same file asserts the exact sequence.

### 5. No polling

- Allowed timers: websocket ping (sidecar), reconnect backoff, typing expiry,
  one unread refresh 60 s after a reconnect, and the bounded wait for a dead sidecar's last words
  (`crates/oblak/src/ipc.rs`, `last_words`: ten looks of 15 ms, only after the child's stdout has closed, so a child
  that closes stdout and keeps running is still reported gone at once). The fifth was added on 1 jan with section
  31.3, and it is a wait rather than a poll: it ends as soon as there is something to say, and the alternative was a
  sidecar that died without the window noticing. There is a second wait of the same kind:
  `Ipc::drop` waits up to 300 ms for a child to leave before killing it. `crates/oblak/tests/timers.rs` walks both
  crates' source and fails on any wait that is not one of these, which is the enforcement this rule asks for.
- Enforced by review and by `rg "sleep\("`; every hit must be one of those five
  and carry a comment naming it. Since 1 jan that is enforced by `crates/oblak/tests/timers.rs`
  (`the_client_does_not_poll`), which walks both crates' source, skips everything after a file's
  `#[cfg(test)]`, and fails on any wait that is not one of the five. Five are allowed; two are compiled.
- Test: `test_no_timers` fails on an unlisted `sleep`/`interval` call site.

### 6. Bounded queues, bounded frames

- Event queue: 4096 frames. On overflow, coalesce counts and presence, and mark
  channels stale rather than growing.
- Frame limit: 8 MiB both directions; over that is fatal.
- Enforced in `crates/oblak/src/ipc.rs` (`QUEUE_DEPTH = 4096`, line 12) and the sidecar's `ipc.go`. This line used to
  name `crates/oblak/src/ipc/queue.rs`, which is not a path in this tree.
- Test: `test_frame_limit` exists and proves the limit. `test_queue_overflow` in
  `crates/oblak/src/ipc.rs` fills a `sync_channel` of `QUEUE_DEPTH` with 4096 frames and proves the
  4097th is refused rather than the queue growing - **written 2 jan** and green, along with
  `a_full_queue_drops_the_line_and_never_waits` (a blocking send would fail the suite rather than
  hang it) and `what_a_full_queue_dropped_is_counted_once`.

### 7. Paint allocates per frame

- The frame buffer is allocated once and reused. No `String` per message row
  inside the draw path; text is written into the buffer.
- Enforced in `crates/oblak-tui/src/paint.rs`.
- Test: `perf_frame_time` in `crates/oblak-tui/src/ui/tests.rs` draws a 200x60 frame a hundred
  times after five warm ones and fails if the 99th is over 16 ms. written on 1 jan, not compiled,
  and it is the one test here that can fail on a busy machine rather than on a regression.
- The allocation counter exists now: `a_frame_allocation_is_measured_and_does_not_grow` in
  `ui.rs` wraps one draw in `alloc_probe::measure`. **Measured 2 jan at 200x60: 91,838 bytes with
  messages and 72,391 without**, against a 96 KiB budget, so there are 6,466 bytes left. The
  December figures in that test's comment were 81,251 and 66,388, which makes this a 13% and 9%
  growth with no line in this file saying so.

### 8. The sidecar's memory does not grow with the workspace

- Fixed-size caches, and **corrected 2 jan**: this line used to read "4 channels x 200 messages, 2000
  users, 500 channels, enforced in the sidecar's `cache` package, one struct, no globals". There is
  no `cache` package in `sidecar/`, and two of the three numbers were not caps. What is there:
  `maxCachedUsers = 2000` (`client.go:18`), `maxCachedPresence = 500` (`runtime.go:58`),
  `maxUserNames = 200` (`runtime.go:500`), `historyMax = 200` (`api.go:24`), `maxThreadTimes = 512`
  and `maxFollowedThreads = 200` (`notify.go:38`, `254`), `maxEmojiNames = 4000` (`client.go:22`),
  8 MiB frames both ways (`ipc.go:17`, `api.go:21`), `maxUpload = 1 GiB` and `maxThumbBytes = 6 MiB`
  (`files.go:27-29`).
- The "4 channels x 200 messages" window is the **client's** store, not the sidecar's:
  `crates/oblak-store/src/window.rs`, with `test_window_cap_keeps_the_newest_and_drops_the_oldest`.
  500 channels is not a cap anywhere in the tree. So rule 8 is enforced, by nine constants in six
  files rather than by one struct - a weaker promise than "no globals" was meant to be, and worth
  knowing when the next cache is added.
- The cap is 2000 and it is enforced in `meet` (`client.go`). What goes when the map is full is the
  person who has gone longest without being met or read, and **never one the last answer drew**:
  `wires` calls `screenOn` with the people in the reply it is about to send, so the sidecar knows
  what the interface is looking at without the interface having to tell it. If every person held is
  on screen, the newcomer is not kept and the map stays at its cap. A person not kept costs one
  lookup when they are asked about; a row losing its name under the painter costs the person
  reading it.
- Test: `TestCacheCap` meets 2001 people and holds 2000; `TestTheOnesOnScreenSurviveTheCap` draws
  two, fills past the cap with 2500 more, and checks both are still there while the first met is
  gone; `TestWhenEverythingHeldIsOnScreenNobodyIsDropped` fills to the cap, draws all of it, and
  checks the newcomer is refused rather than a row being taken. All three in
  `sidecar/client_test.go`, written 1 jan, not compiled.
- Three more in this class were named in the coverage table on 1 jan, and each is now decided:
  - **`App.rows`, the sidebar, is not a leak.** `apply.rs:546` replaces it with every sidebar answer
    and a channel event appends one row, so it mirrors the workspace and its bound is the
    workspace's channel count. a cap would hide channels, which is the failure `is_member` was
    already changed to avoid, so it stays unbounded on purpose and the decision to bound it belongs
    to whoever owns the interface.
  - **the custom emoji names had no bound, and slack has none either** (its own help page states no
    limit; workspaces carry thousands). `emojiList` now keeps the first 4,000 by name and returns
    `total`, so a picker can say what it is not showing rather than quietly failing to find it.
    `TestEmojiNamesAreCappedAndSayHowManyThereWere` sends 5,000 and checks 4,000 kept, the total,
    and that the ones kept are the first by name.
  - **`state.json` is the only one here that grows across runs** rather than with the workspace.
    `kept.rs` keeps at most 200 drafts, cuts each at 64 KiB, and never drops a draft of the channel
    that is open; and a `recent` list read from a file is cut to the 12 the client keeps.
    `the_draft_being_typed_is_kept_and_the_rest_are_bounded`,
    `a_draft_over_the_size_bound_is_cut_rather_than_written_whole` and
    `a_recent_list_that_came_from_a_file_is_cut_to_what_the_client_keeps` prove all three.

## The numbers

| Measure | Budget | Producer on this branch |
|---|---|---|
| UI RSS, idle, one channel | 40 MiB | `scripts/perf.ps1` - a reading, client process only |
| Both processes, idle | 70 MiB | **none**: needs the sidecar process; the script starts only the client |
| Both processes, images on screen | 120 MiB | **none**: needs a live session and a decoded preview |
| Key to paint, p99 | 16 ms at 200x60 | `perf_frame_time`, in `crates/oblak-tui/src/ui/tests.rs` - the one test |
| Channel switch, cached | 100 ms | `scripts/perf.ps1`, answer held out of the keypress - a floor |
| Channel switch, cold | 400 ms to first paint | `scripts/perf.ps1`, answer inside the keypress - a floor |

**Corrected 2 jan.** This paragraph used to say five of the six have no producer and that there is
no `--frame-time` flag. Both were wrong: `crates/oblak/src/main.rs` has `--frame-time`,
`--key-time`, `--key-times`, `--answer-after` and `--size`, `docs/performance.md` has readings
taken with them, and `scripts/perf.ps1` (added 2 jan) runs the four that need nothing but a fixture.
What is missing is not a producer but a **test**: one of the six (`perf_frame_time`) asserts, the
rest are readings, and a reading nobody re-runs is how a budget becomes a wish. There is still no
rss flag in the binary and no CI that fails on a 10% regression, so the sentence below this table
has nothing behind it.

The two numbers measured by hand on this branch on 2 January are in `docs/audits.md` section 23:
the sidecar at 17.5 MB working set after a thousand messages through the loop, and a frame at
91,838 bytes with messages. Neither is from a real workspace.
**The sentence that stood here** - that these are printed in the commit message whenever they
move and a regression over 10% fails CI - was true where the four producers existed. Nothing
prints them on this branch, so nothing fails on them either.

## How to argue with this file

If a feature genuinely needs more than a window, more than one page, or a decode
off screen, the change is to this file first, with the measurement that justifies
it. Not to the code with the file left behind.