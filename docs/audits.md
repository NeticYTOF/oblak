# what was checked, and what holds

Every number and every test name in these pages is a claim about the code. This page is the record of the
checks that tie them together, so a bound that moves or a test that is renamed shows up as a mismatch rather
than as a page that still reads well. Run on 31 dec against the tree in this branch.

## The bounds

| the page says | the constant | where |
|---|---|---|
| 200 messages per channel, 2000 hard cap | `DEFAULT_CAP = 200`, `HARD_CAP = 2000` | `crates/oblak-store/src/window.rs` |
| 32 MiB of decoded image bytes, LRU | `DEFAULT_BUDGET = 32 * 1024 * 1024` | `crates/oblak-tui/src/imgcache.rs` |
| event queue 4096 frames | `QUEUE_DEPTH = 4096` | `crates/oblak/src/ipc.rs` |
| 4 channels x 200 messages cached | `maxCachedChannels = 4`, `maxMessagesPerCache = 200` | `sidecar/cache.go` |
| 2000 users, 500 channel ids | `maxCachedUsers = 2000`, `maxCachedChannelIDs = 500` | `sidecar/cache.go` |
| history page 200 maximum | `limit > 200` refused | `sidecar/api.go` |
| frame limit 8 MiB both directions | `maxLineBytes`, `maxResponseBytes` | `sidecar/ipc.go`, `sidecar/api.go` |
| uploads 40 MiB, saved files 1 GiB, thumbnails 16 MiB | `maxUploadBytes`, `maxDownloadBytes`, `maxThumbBytes` | `sidecar/runtime.go` |
| dedupe 512 keys, socket queue 1024 | `notifierSeenMax`, `frameQueueMax` | `sidecar/notify.go`, `sidecar/sessions.go` |

Two queues, not one: the client's is 4096 and the sidecar's is 1024. "The event queue is 4096" reads like
there is a single queue; there are two processes and each has a bound.

The one claim no constant can hold is the heap reading in `backend-status.md` - that is a measurement from a
run, and it stays a measurement.

## The names

- **`backend-gaps.md`**: all 78 rows marked `ok` were checked by looking for every backticked command and event
  name in them as a string in the Go. All present. One apparent miss, `edited_ts`, is a struct tag with
  `,omitempty` (`sidecar/runtime.go`), so a strict quoted-string check misses it - the edit marker is real and
  carried on the wire.
- **Test names**: `test_window_cap` was cited in `memory.md` and `ui-spec.md` while the function is
  `test_window_cap_keeps_the_newest_and_drops_the_oldest`; corrected in both. `test_boot_commands` and
  `test_frame_limit` exist. The `perf_*` names in 9.1 are targets, and the page says so.

## Test names this tree does not have

Eight names the pages cite have no function anywhere in this tree. They are listed here rather than quietly
corrected, because a page promising a test is a page promising coverage, and this tree does not have it:

| cited | where | in this tree |
|---|---|---|
| `test_image_budget` | `memory.md`, `ui-spec.md` 9.1 | absent |
| `test_no_timers` | `memory.md` | absent |
| `test_no_prefetch` | `memory.md` | absent |
| `test_cache_cap` | `memory.md` | absent |
| `test_page_cap` | `memory.md`, `ui-spec.md` 9.1 | absent |
| `test_queue_overflow` | `memory.md`, `ui-spec.md` 9.1 | absent |
| `test_sidecar_cache_cap` | `ui-spec.md` 9.1 | absent |

(The eighth is the short form of the window-cap name above, which is now written in full.)

These are not mysteries: they were written on the branch that has been adding tests since the 24th, and this
branch does not carry that work. What matters for anyone reading this branch is the direction of the gap - the
pages here promise coverage this tree does not have, so a green run on this branch is not the coverage the pages
describe. Either the tests come here, or the pages say which claims are unproven on this branch.
- **Protocol coverage**, in both directions: the sidecar's own `docevents_test.go` and `doccommands_test.go`
  fail when `docs/protocol.md` names an event or command that nothing implements, and
  `crates/oblak/tests/commands.rs` fails when the client sends a command the page never names. Forty-nine
  commands are sent today and every one is named.

## What no check can settle here

- Whether `drafts.list` wants a form post (what the sidecar sends, always) or a JSON body. The failure is
  visible on the first real sign-in as Slack's own error in the `error` field.
- Whether `search.messages` works with an `xoxc` token on a free plan. The command exists and reports Slack's
  code when it refuses, which is what makes the fallback message possible.
