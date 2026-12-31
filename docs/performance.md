# the numbers, and what they do not cover

`ui-spec.md` 9.1 sets budgets. This page is the measurement side: what the built binary
does, on this machine, with the command that produced it. Nothing here is a target copied
down; every row is a reading.

## what the numbers cost to build

`Cargo.toml` sets `[profile.release]` to `lto = "thin"`, `codegen-units = 1`, `panic = "abort"` and
`strip = true`. That is right for the binary that ships - the measurements above are all from it -
and it is also why a release build takes minutes and pegs every core while it links. The suite and
the frame dumps use the dev profile, which has none of that; when the machine is shared, `cargo test`
and `cargo build` are the cheap ones and `cargo build --release` is the one to schedule.

## what was measured

The release binary, `target\release\oblak.exe`, 1,505,792 bytes (1.44 MiB), built
`cargo build --release` on 26 dec. Five runs per fixture, `--fake <fixture> --dump-frame
80x20`, wall time from process start to exit and peak working set sampled every 1 ms while
the process lived.

| fixture | messages | wall, ms (five runs) | peak working set, MiB |
| --- | --- | --- | --- |
| `perf_0.jsonl` | 0 | 138.8, 60.5, 69.9, 57.0, 118.5 | 2.6, 4.47, 6.98, 2.6, 7.02 |
| `perf_200.jsonl` | 200 | 74.8, 63.2, 88.9, 70.5, 68.1 | 6.9, 7.1, 7.11, 6.53, 7.1 |
| `perf_2000.jsonl` | 2000 | 69.2, 86.2, 79.5, 63.3, 90.4 | 8.17, 4.93, 9.84, 5.94, 9.52 |

Reading it straight:

- **Memory: 2.6 to 9.8 MiB peak, for any of the three.** The UI budget is 40 MiB idle with
  one channel open, and the whole-app budget is 70 MiB. Nothing measured comes near either,
  and 2,000 messages costs about 2 MiB more than an empty channel rather than ten times the
  empty figure.
- **Startup to first frame: 57 to 90 ms warm, 119 to 139 ms on the first run** (cold file
  cache and the antivirus's first look at a new binary). There is no budget for this in
  9.1, and it is not the same thing as "key to paint" - it is the whole of process start,
  fixture parse, store build and one frame.
- **A ten-times larger history page costs nothing measurable.** 200 and 2,000 messages sit
  in the same band on both columns. The window cap (200 default, 2,000 hard) is what that
  shows: the store holds the page, the draw walks only what fits on the screen.

## 27 dec, after the pane began drawing the store's window

The store switch (review-log 352) changed what the paint path reads, so the numbers were taken
again. Release binary, `cargo build --release` 27 dec, `target\release\oblak.exe`, three runs per
row. The fixtures are regenerated (`fixtures/perf_0.jsonl`, `perf_200.jsonl`, `perf_2000.jsonl`):
one channel open, N plain messages, 60 characters each. Peak working set sampled from PowerShell
while the process lived, which is coarser than the 1 ms sampler the 26 dec rows used.

| fixture | messages | peak working set, MiB (three runs) |
| --- | --- | --- |
| `perf_0.jsonl` | 0 | 7.28, 7.25, 7.25 |
| `perf_200.jsonl` | 200 | 7.55, 7.53, 7.53 |
| `perf_2000.jsonl` | 2000 | 10.26, 10.25, 10.26 |

**Note, 28 dec (review-log 591).** These working sets were measured with a window of 2,000 per
channel, not 200: `App::new` built the store at `HARD_CAP`, so `perf_2000.jsonl` was the shape every
channel really had. The `history per channel` row now sets the store's window and defaults to 200, so
the rows above are an upper bound rather than the current shape. Re-measuring needs a release build,
which is his window to give; until then the numbers stand as the worst case.

| fixture | messages | p50 | p99 | max |
| --- | --- | --- | --- | --- |
| `perf_0.jsonl` | 0 | 0.254 ms | 0.447-0.491 ms | 0.577-0.700 ms |
| `perf_2000.jsonl` | 2000 | 0.616-0.634 ms | 1.120-1.659 ms | 1.752-4.431 ms |

Reading it:

- **Memory did not move.** 7.25 MiB idle, 10.26 with 2,000 messages: the same band as the 26 dec
  rows (2.6-9.8), and 2,000 messages still costs about 3 MiB rather than ten times the empty
  figure. The UI budget is 40 MiB idle, so this is a fifth of it.
- **The busy frame is not the 26 dec number, and the fixture is not the same.** p50 0.63 ms against
  0.236 ms, p99 1.12-1.66 ms against 0.333 ms. The empty frame is identical to three decimal places
  (0.254 vs 0.253), so nothing changed in the fixed cost of a frame; the difference is in the row
  loop, and the two fixtures carry different text, which changes how much of each row is measured
  and cut. So this is either the longer text or the store read, and the honest position is that the
  two readings are not comparable until the same fixture is run through both binaries.
- **Still twenty-five times inside the budget.** 16 ms at 200x60, worst frame 4.4 ms. Nothing here
  is close enough to matter yet, but the row loop is now the thing to watch.
- Wall time is not reported this time: the harness that sampled memory adds about 900 ms of its own
  per run (every fixture, empty or 2,000, came back at 1,020 ms), so it measures PowerShell, not
  startup. The 26 dec wall column stands as the reading until a harness that does not pay that cost
  is written.

## the frame loop, timed from inside

`--frame-time N WxH` draws the whole frame N times into a test backend at that size and
prints the distribution, with one warm frame first so the first draw's allocation is not
counted as painting. Release binary, 1,000 frames at 200x60 (the size 9.1 budgets for):

| fixture | messages | p50 | p99 | max |
| --- | --- | --- | --- | --- |
| `perf_0.jsonl` | 0 | 0.253 ms | 0.491 ms | 0.737 ms |
| `perf_200.jsonl` | 200 | 0.239 ms | 0.446 ms | 0.743 ms |
| `perf_2000.jsonl` | 2000 | 0.236 ms | 0.333 ms | 0.400 ms |

Measured again on 31 dec at `8bbaafc`, after the visual pass (708 to 729), same binary, same size, same
count:

| fixture | messages | p50 | p99 | max |
| --- | --- | --- | --- | --- |
| `perf_0.jsonl` | 0 | 0.224 ms | 0.494 ms | 0.919 ms |
| `perf_200.jsonl` | 200 | 0.686 ms | 1.382 ms | 1.905 ms |
| `perf_2000.jsonl` | 2000 | 0.636 ms | 1.230 ms | 1.490 ms |

The empty frame is unchanged, so the cost is the row loop: a row is now built as a styled line with its
run, its time column and its reactions instead of being written straight into the buffer, which is the
same change that took the frame's allocation from 81,251 to 112,311 bytes (`docs/memory.md`). The worst
frame is 1.91 ms against a 16 ms budget, so it is eight times inside it and the visual pass is affordable;
the row loop is the thing to watch from here, as it was after 292.

Where the bytes are, measured on 31 dec (round 734) with a throwaway probe that drew the frame and
printed the allocation, the message list holding 40 one-word messages:

| window | empty | 40 one-word | 40 x 200 chars | 40 one-word, thread open |
| --- | --- | --- | --- | --- |
| 200x60 | 92,555 | 186,009 | 219,009 | 269,542 |
| 100x60 | 58,803 | 140,065 | 161,705 | 230,302 |

So a row costs about 2,336 bytes at 200 columns and 2,032 at 100, and a message 200 characters long adds
only about 800 more than a one-character one. **The cost is per row and almost independent of the words in
it**: it is not the text handling, and it is not the width either, since halving the window takes only 13%
off a row.

The second probe found something worse than the per-row cost. Counting messages instead of window rows:

| window | 0 messages | 40 messages | 200 messages |
| --- | --- | --- | --- |
| 200x60 | 92,587 | 186,041 | 497,855 |
| 200x20 | - | 181,423 | 492,575 |

**A frame builds a styled line for every message in the page, not for the rows on screen.** A 20-row window
with 200 messages allocates 492,575 bytes, almost exactly what a 60-row window with the same page does, and
each message costs 2,026 bytes whether it is drawn or not. At the 2,000-message cap that is about 4 MiB a
frame, which is why the allocation test - which draws the five-message fixture - never saw it. `docs/
performance.md` said the list was virtual and this says it is not; the row loop has to find its window
first and build only what fits, and the allocation test needs a case with a long page to hold it.

What was tried at it, and did not move the referee (31 dec, round 733): cutting the second copy of a
message's text in `body_text` when it has no mention and no emoji. The allocation test read byte for byte
the same 112,311 with messages and 92,587 without, and two runs of `--frame-time` came back 0.686 and
0.593 p50 on the same binary, so the timing is noise at this size. It was reverted. What that says is
worth keeping: the fixture's five messages cost 19,724 bytes of the 112,311, which is about 3.9 KiB a row,
and no single string in a row is that size. The bytes are not in the row's own text handling, so the next
attempt should measure where they are (a counter around the row loop) before changing anything.

The budget is 16 ms at 200x60. The worst frame measured is 0.74 ms, which is twenty-two
times inside it, and a 2,000-message page draws no slower than an empty one - the list is
virtual, so the draw walks the visible rows and not the page.

What this does not cover: it times `ui::draw` into a `TestBackend`, which is the draw and
nothing else. It is not the event loop, not the store read that precedes a redraw, and not
the terminal's own write to the screen. Those are the rest of "key to paint", and they are
not measured here; the honest reading is that the drawing has a wide margin, not that a
keypress lands in 0.24 ms.

```
target\release\oblak.exe --fake perf_2000.jsonl --frame-time 1000 200x60
```

## 29 dec, an idle client, not a one-frame run

The readings above are one-frame runs. This one leaves the client running with a channel open
against a fake sidecar and asks the process what it weighs:

```
target\debug\oblak.exe --fake fixtures\rich.jsonl
powershell -NoProfile -Command "Get-Process oblak | Select-Object Id,@{n='WS_MiB';e={[math]::Round($_.WorkingSet64/1MB,1)}}"
```

| build | when | working set | peak |
| --- | --- | --- | --- |
| debug | 3 s after start | 9.6 MiB | 9.6 MiB |
| debug | 9 s after start | 9.6 MiB | - |
| release | 3 s after start | 9.1 MiB | 9.1 MiB |
| release | 8 s after start | 9.1 MiB | - |

The release row is the one 9.1 asks for; the debug row is here because it was taken first and the
difference between them is the whole reason the page says debug builds are not evidence.

What that is: a real event loop, a real store window (the rich fixture's fourteen messages),
the sidebar, the composer and the frame loop, with no sidecar process, no socket and no
decoded image. What it is not: the 40 MiB budget's live session - a websocket, a full history
page, image previews and a reconnect path are all still missing from it - and it is the
**debug** binary, which the page above says nobody runs. It is the first reading of an idle
loop rather than a single frame, and it is a floor, not a pass.

## 29 dec, key to paint, in the loop

`--frame-time` times the draw alone. This one times what 9.1 budgets: the key arriving to the frame
that answers it drawn and flushed. `--script` feeds keys into the live loop, one per iteration, and
`--key-time` prints the summary:

```
target\release\oblak.exe --fake fixtures\perf_200.jsonl --answers fixtures\answers.jsonl \
  --script "tab,j,enter,j,enter,j,enter" --key-time
```

| build | keys | p50 | p99 | max |
| --- | --- | --- | --- | --- |
| release | 7 | 0.652 ms | 0.965 ms | 0.965 ms |
| release | 7 (second run) | 0.642 ms | 0.895 ms | 0.895 ms |
| debug | 7 | 7.133 ms | 11.911 ms | 11.911 ms |

And a switch, with the sequence a person actually uses - `ctrl+b` takes the keys to the sidebar, `k`
or `j` moves, `enter` opens:

| build | script | keys | p50 | p99 | max |
| --- | --- | --- | --- | --- | --- |
| release | `ctrl+b,k,enter,ctrl+b,j,enter` (two switches) | 6 | 0.595 ms | 0.808 ms | 0.808 ms |
| release | the same, three times (six switches) | 18 | 0.576 ms | 1.060 ms | 1.060 ms |

Measured again on 31 dec at `d004c25`, after the visual pass, release binary, same commands:

| script | keys | p50 | p99 | max |
| --- | --- | --- | --- | --- |
| `tab,j,enter,j,enter,j,enter` | 7 | 0.619 ms | 1.342 ms | 1.342 ms |
| `ctrl+b,k,enter,ctrl+b,j,enter` | 6 | 0.374 ms | 0.563 ms | 0.563 ms |
| the same, three times | 18 | 0.524 ms | 1.088 ms | 1.088 ms |

So the draw got slower (the row loop is 2.7 times the 26 dec figure) and the key to paint did not: the
draw is a small part of it, and the store read and the loop around it are unchanged. The worst key is
1.34 ms against a 16 ms budget.

The switch budgets are 100 ms cached and 400 ms cold, and this is neither: the fixture answers the open
immediately, so there is no sidecar round trip and no cold read in it. It is a floor under
`perf_switch_cached` - the client's own cost for the keys that switch - and the page says so rather than
putting it in those rows.

`--size WxH` hands the same loop a fixed-size test backend, so the reading can name its size. At
**200x60**, which is what 9.1 budgets, on the release binary:

| script | keys | p50 | p99 | max |
| --- | --- | --- | --- | --- |
| `tab,j,enter,j,enter,j,enter` | 7 | 1.208 ms | 1.264 ms | 1.264 ms |
| `ctrl+b,k,enter,ctrl+b,j,enter` (two switches) | 6 | 1.147 ms | 1.250 ms | 1.250 ms |
| the same, three times (six switches) | 18 | 1.130 ms | 1.384 ms | 1.384 ms |

The budget is 16 ms at 200x60 and these meet it with room. What they are still not: a channel switch
with a cold store read or a sidecar round trip behind it - the fixture answers the open immediately -
so the switch budgets' own rows stay unwritten and this is the floor under them. And the debug
binary's 11.9 ms is why the release numbers are the ones that count.

## what these numbers are not

- **Not an idle session.** Every run is a one-frame run against a canned fixture: no
  sidecar process, no socket, no image cache, no reconnect. The 40 MiB UI budget is written
  for a live channel, and that reading needs a real login - it belongs with the handover
  note's items, not here.
- **Not a peak.** The process lives about 60 ms and the sampler asks every 1 ms, so the true
  peak may be a little above the highest sample. Treat the memory column as a floor.
- **Not the debug binary.** Debug builds are several times the size and were not measured for memory;
  nobody runs them. The switch and key-to-paint sections carried debug readings until 738, which is why
  every table on this page now names the profile it came from.
- **Not a frame budget.** The frame loop is now timed from inside and reported above, but it
  times the draw alone. "Key to paint" also includes the event that caused it and the store
  read behind it, and neither is in these numbers.

## the commands

```
cargo build --release
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\perf.ps1
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\perf.ps1 -Frames 100 -Runs 3
```

`scripts\perf.ps1` is the script the 31 dec rows were taken with, in the tree so the numbers can be
taken again: `-Frames 0` (the default) uses `--dump-frame`, which is the 26 dec method, and `-Frames 100`
draws a hundred frames so the 1 ms working-set sampler cannot miss the process (739). The 26 dec rows
came from a copy of the same idea kept outside the repository, at `C:\Github\Code etc v2\perf.ps1`,
which is why this page cited a path nobody else has.

`perf.ps1` runs each fixture five times, times `Start-Process ... -WaitForExit` with a
stopwatch, and polls `WorkingSet64` every millisecond while the process lives. The fixtures
are `perf_0.jsonl`, `perf_200.jsonl` and `perf_2000.jsonl`, written by the same script that
generated this table: a session event, a sidebar reply and one channel reply carrying the
messages.

## what would make this a test rather than a reading

`perf_rss_idle` and `perf_frame_time` in 9.1 are still unwritten. A test that asserts a
memory ceiling is a test that fails on someone else's machine for reasons that have nothing
to do with the change in front of them, so the honest order is: measure by hand, write the
number down with its command, and only turn it into a test once it has been stable across
a few weeks and more than one machine. Until then this page is the evidence and 9.1's
table is still the target.

## switching a channel

`target\debug\oblak.exe --fake fixtures\rich.jsonl --answers fixtures\answers-one.jsonl --key-time --size 200x60 --script "ctrl+k,enter"`

`ctrl+k` opens the quick switcher and `enter` opens the row under the cursor; the frame shows the
switcher with `#pxl` under it, and the frame after `enter` shows the 500 canned messages. That
sequence is the one every row below was taken with. The earlier `ctrl+b,k,enter` rows in review-log
661-663 moved the sidebar cursor up from `#general`, which is already the top row, so they re-opened
the channel that was already open and switched nothing.

| run | p50 | max |
| --- | --- | --- |
| no reply, no hold | 11.0 ms | 11.0 ms |
| one 500-message reply, applied in the keypress | 30.9 ms | 30.9 ms |
| one 500-message reply, held until after the paint | 8.8 ms | 8.8 ms |
| two switches, no hold | 30.3 ms | 31.2 ms |
| two switches, held | 9.2 ms | 14.7 ms |

The 30.9 is the store load inside the keypress and 8.8 is the same two keys with the load held out
of it, so about 22 ms is the read and the row build for 500 messages. Paint on its own is not the
cost: `--frame-time 300 --size 200x60` reads p50 14.7 ms at `perf_200` and 14.8 ms at `perf_2000`,
because the pane shows about twenty rows whatever the store holds.

The two-switch rows above open `#pxl` twice while the reply is for `#general`, so they measure the
same page applied twice and say nothing about caching. Corrected by review-log 667: `ctrl+k,down,enter`
opens `#general`, and doing it twice reads one ~30 ms spike across six keys (p50 7.4, max 29.7) - the
second open of the channel already on screen costs nothing, because `apply_open` takes its `was_open`
path. Whether a switch back to a channel that is held but not on screen is cheap is not measured: the
answer file keys replies by action name, so two channels cannot hold different pages yet.

Still a floor, not a cold switch: the reply is a canned line, not a sidecar round trip, so there is
no IPC or network in it.

With two channels in the answer file (`fixtures/answers-two.jsonl`, `C1` 200 rows and `C2` 500),
`--key-times` attributes the cost to the key:

| key | ms |
| --- | --- |
| ctrl+k | 10.5 |
| enter, opens C1 (200 rows) | 21.6 |
| enter, opens C2 (500 rows) | 34.8 |
| enter, back to C1 | 19.1 |

So a page costs about 21 ms per 200 rows and is paid again on the way back: there is no cache, and
that is the number a cache would save.




## 31 dec, round 736: the list builds only what fits

The row loop walked every message in the window and pushed a `Line` for each, so a page of 200 cost
2,026 bytes a message whether the row reached the screen or not. It now stops once the pane is full.

`cargo test -p oblak-tui --lib -- --nocapture a_frame_allocation_is_measured_and_does_not_grow`,
dev profile, allocation counter around one `draw`:

| frame | before | after |
| --- | --- | --- |
| 200x20, 200 messages | 492,575 | 103,207 |
| 200x60, the fixture's five messages | 112,311 | 112,311 |

Both cases are asserted in that test against the same 128 KiB budget, so the long page on a short pane
is held by a test rather than by this paragraph.

The timing did not move, and it is written down rather than rounded up. Release binary rebuilt 31 dec,
`target\release\oblak.exe --fake fixtures\perf_2000.jsonl --frame-time 1000 <size>`, two runs each:

| size | before (731) p50 / p99 | after p50 / p99, two runs |
| --- | --- | --- |
| 200x60 | 0.636 / 1.230 | 0.636 / 1.346 and 0.652 / 1.304 |
| 200x20 | not measured before | 0.223 / 0.466 and 0.220 / 0.505 |

So the bytes are real and the milliseconds are not visible at either size on this machine: 400 KiB a
frame that the allocator was already serving warm does not show against the layout work. No before
reading was taken at 200x20, because a release rebuild costs two minutes each way.

What is still per-message: `shown` collects every kept index into a `Vec<usize>` before the window is
worked out, 8 bytes a message and 16 KiB at the 2,000 cap, and the filter path still tests every
message. Both are small beside the 2,026 bytes a row, and neither is done yet.


## 31 dec, round 738: the channel switch is 2 ms on the release binary, not 21

The hold/no-hold rows above, the per-key table and the sentence after it - "a page costs about 21 ms per 200 rows and is paid
again on the way back: there is no cache, and that is the number a cache would save" - are readings from
the DEBUG binary. `docs/ui-spec.md` says so in the budget row; this page did not, and read as a property
of the product.

The same command on the release binary, rebuilt 31 dec, two runs:

`target\release\oblak.exe --fake fixtures\rich.jsonl --answers fixtures\answers-two.jsonl --key-time
--key-times --size 200x60 --script "ctrl+k,enter,ctrl+k,down,enter,ctrl+k,enter"`

| key | debug (the table above) | release, run 1 | release, run 2 |
| --- | --- | --- | --- |
| ctrl+k | 10.5 | 0.61 | 0.75 |
| enter, opens C1 (200 rows) | 21.6 | 1.94 | 1.66 |
| ctrl+k | - | 1.12 | 1.22 |
| down | - | 0.92 | 1.18 |
| enter, opens C2 (500 rows) | 34.8 | 5.85 | 8.62 |
| ctrl+k | - | 0.80 | 1.00 |
| enter, back to C1 | 19.1 | 2.01 | 2.43 |
| whole script, p50 / p99 / max | - | 1.12 / 5.85 / 5.85 | 1.22 / 8.62 / 8.62 |

So the shipped binary opens a 200-row channel in about 2 ms and a 500-row one in 6 to 9 ms, against a
16 ms budget, and the way back is the same 2 ms. The debug profile is 8 to 12 times slower on this path,
which is what a store insert and a row build cost unoptimised. There is nothing here for a cache to
save: the ceiling is about 8 ms on a 500-row page, and a cache would have to be right about every live
message to save most of a millisecond.

What stands from the earlier reading: the cost scales with the page (2 ms at 200 rows, 6 to 9 at 500) and
the way back is paid again, because nothing is cached. What does not stand is the size of it.

### the frame timing after 737, taken with the same binary

737 removed the per-frame `Vec<usize>` of kept indices. Two `--frame-time 1000` runs each on
`perf_2000.jsonl`, release binary rebuilt 31 dec:

| size | after 736 | after 737 |
| --- | --- | --- |
| 200x60 | 0.636, 0.652 | 0.661, 0.729 |
| 200x20 | 0.223, 0.220 | 0.267, 0.229 |

Flat within the spread of two runs, as 736 was. The allocation is the number that moved in both rounds
(492,575 -> 103,175 bytes a frame at 200x20 with 200 messages, and no growth at 2,000); the draw's
milliseconds were never mostly the rows.

## 31 dec, round 739: working set on the binary that ships today

The 26 and 27 dec tables above are stale: the store's window is 200 per channel now, the pane stopped
drawing the whole page (736, 737), and the binary has changed under all of it. Re-measured on the release
binary rebuilt 31 dec.

Method: `target\release\oblak.exe --fake fixtures\<fixture>.jsonl --frame-time 100 80x20`, peak working
set sampled every 1 ms from PowerShell while the process lived, three runs each. `--frame-time 100` rather
than the single `--dump-frame` the 26 dec rows used, because a one-frame process is too short to sample:
one of the `perf_200` runs below read 2.6 MiB with `--dump-frame`, which is the sampler missing the
process, not the process using less.

| fixture | messages | peak working set, MiB (three runs) |
| --- | --- | --- |
| `perf_0.jsonl` | 0 | 2.6, 2.6, 2.6 |
| `perf_200.jsonl` | 200 | 6.41, 7.88, 6.98 |
| `perf_2000.jsonl` | 2000 | 11.02, 10.68, 11.02 |

Against the 27 dec rows (7.28 / 7.55 / 10.26 with the window at 2,000): the empty channel is 2.6 MiB
where it was 7.28, the 200-message channel is about the same, and the 2,000-message one is 10.7 to 11.0
where it was 10.26, so the smaller window did not show up in the peak at the top end. What the peak is
mostly made of at 2,000 messages is not established here, so this page does not say: the fixture holds
2,000 messages as text before the window caps what the store keeps, and that would put the peak in the
parse rather than in the rows, but that is a hypothesis and not measured.

Against the budgets in `docs/memory.md`: the UI budget is 40 MiB idle with one channel open and the
whole-app budget is 70 MiB. The worst reading here is 11.02 MiB, and the empty channel is 2.6.

## 31 dec, round 740: startup to first frame, today's binary

Same shape as the 26 dec rows and the same command - `--fake fixtures\<fixture>.jsonl --dump-frame 80x20`,
wall time from process start to exit, five runs each - on the release binary rebuilt 31 dec:

| fixture | messages | 26 dec | 31 dec |
| --- | --- | --- | --- |
| `perf_0` | 0 | 138.8, 60.5, 69.9, 57.0, 118.5 | 83.7, 79.0, 66.8, 76.0, 70.4 |
| `perf_200` | 200 | 74.8, 63.2, 88.9, 70.5, 68.1 | 78.7, 68.6, 79.0, 87.0, 76.0 |
| `perf_2000` | 2000 | 69.2, 86.2, 79.5, 63.3, 90.4 | 144.9, 133.6, 138.9, 159.9, 138.4 |

The empty and 200-message channels are the same band as they were, 67 to 87 ms. The 2,000-message channel
is about twice the 26 dec reading, 134 to 160 ms against 63 to 90. That is not a like-for-like comparison:
the fixtures were regenerated on 27 dec with 60-character messages, so today's `perf_2000` is a heavier
file than the one the 26 dec row ran. It is written down because it is the one row that moved, and a
channel page in real use is 200 messages, which is the 69 to 87 ms row.

There is no startup budget in `docs/ui-spec.md` 9.1, so nothing here is over or under one. The number is
recorded so the next person does not have to guess whether startup grew.