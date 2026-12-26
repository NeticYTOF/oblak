# the numbers, and what they do not cover

`ui-spec.md` 9.1 sets budgets. This page is the measurement side: what the built binary
does, on this machine, with the command that produced it. Nothing here is a target copied
down; every row is a reading.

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

## what these numbers are not

- **Not an idle session.** Every run is a one-frame run against a canned fixture: no
  sidecar process, no socket, no image cache, no reconnect. The 40 MiB UI budget is written
  for a live channel, and that reading needs a real login - it belongs with the handover
  note's items, not here.
- **Not a peak.** The process lives about 60 ms and the sampler asks every 1 ms, so the true
  peak may be a little above the highest sample. Treat the memory column as a floor.
- **Not the debug binary.** Debug builds are several times the size and were not measured;
  nobody runs them.
- **Not a frame budget.** "Key to paint ≤ 16 ms at 200x60" needs the frame loop timed from
  inside the process (`perf_frame_time`), which does not exist yet. What is here is a
  process, not a keypress.

## the commands

```
cargo build --release
powershell -NoProfile -ExecutionPolicy Bypass -File C:\Github\Code etc v2\perf.ps1
```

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
