# The sidecar's dark test corpus

Written 2 jan after the 09:00 gate, from reading only. **Nothing in this file was checked by a build**: the
window shut at 09:00 and the next one opens at 04:00. Everything here is static evidence - which file names
which symbol, and which helper returns which type - and the numbers are counts of files, not of passing tests.

`docs/audits.md` section 28 is the finding. This is the plan that comes out of it.

## The correction that matters first

Section 28 said 85 live test files name neither the excluded manager symbols nor this lineage's, and called
them unaffected. **That count was measured by names in the file and it is wrong**, because it counted what a
file writes, not what its helpers reach. Fifteen test helpers are defined *inside* files that carry
`//go:build manager`, and live files use them: `newSafeBuf` in 28 live files, `newFakeSlack` in 26,
`managerWithUser` in 19, `events` in 8, `managerWith` in 6, `managerWithURL` in 6, `muxServer` in 6,
`waitForEvent` in 3, `serverWith` and `runLines` in 2, `writeJSON` in 2, `dispatchMsg` in 2, `codeOf`,
`notifies` and `closeCodeSocket` in 1 each.

So tagging `runtime_test.go` and `slackerrors_test.go` took the harness away from 101 live files, and the
residue section 28 counted was a floor for that reason, not only because the compiler stops at ten errors.

## The split the tag rule actually needs

A helper belongs with the side whose types it builds, and the file that holds it belongs to the side that
holds the helper.

**Generic - usable by either lineage, so it must live in an untagged `harness_test.go`:**
`newSafeBuf`, `newFakeSlack` (an `httptest` fake Slack with `userBoot`, `counts` and the rest),
`writeJSON`, `muxServer`, `events`, `dispatchMsg`, `notifies`, `codeOf`, `waitForEvent`,
`deadSocketServer`, `closeCodeSocket`.

**Manager-bound - it returns a `*manager` or a `*server`, so it stays with the tagged files:**
`managerWith`, `managerWithURL`, `managerWithUser`, `serverWith`, `newServer`.

That extraction is the next window's first job: move the generic set into `harness_test.go` with no tag,
leave the manager-bound set where it is, and rebuild. Nothing is deleted and no test changes.

## The 20 mixed files

Counted by what they assert and what they build. `PORT` means the subject is this lineage's and the file needs
the generic harness; `TAG` means it builds a `*manager` or a `*server` and is the manager's test whatever its
subject looks like; `READ` means the subject is shared and the file has to be read before either.

| file | tests | builds | verdict |
| --- | --- | --- | --- |
| `activity_test.go` | 10 | `newServer`, `live`, `newCache` | TAG (tagged now; subject is activity over IPC, worth a read at 04:00) |
| `activity_threads_test.go` | 4 | `manager`, `fakeSlack` | TAG (tagged now) |
| `bootlenient_test.go` | 1 | `managerWithURL`, `muxServer` | TAG |
| `bounds_test.go` | 8 | `serverWith`, `managerWithURL` | TAG |
| `commandreply_test.go` | 2 | `newServer`, `live`, `newCache` | TAG |
| `connect_test.go` | 3 | `newServer` | TAG (the subject is Â§19's connect, which is fixed on `client` - a port would be worth it) |
| `dmname_test.go` | 2 | `newFakeSlack`, `managerWithUser` | TAG |
| `files_no_paging_test.go` | 1 | `newServer` | TAG |
| `files_paging_test.go` | 1 | `newServer` | TAG |
| `files_test.go` | 25 | `newServer` | TAG (25 tests over fetch, upload, thumb and shrink - the richest file in the corpus, and all of it is behaviour this lineage has) |
| `firstfive_test.go` | 1 | `newServer`, `live`, `newCache` | TAG |
| `forms_test.go` | 50 | `newServer` | TAG (50 tests of command forms - the biggest single loss, and the most portable) |
| `hintrace_test.go` | 5 | `managerWithURL` | TAG |
| `logout_test.go` | 1 | `serverWith`, `runLines` | TAG |
| `markallread_test.go` | 1 | `managerWithURL` | TAG |
| `presence_test.go` | 2 | `managerWithURL`, `presenceEntry` | TAG |
| `queue_socket_test.go` | 1 | `writeJSON` only | PORT (tests `queue.go`, which is this lineage's) |
| `quiet_test.go` | 8 | `newServer`, `live` | TAG (quiet is on both sides; the section 19 rewrite is the manager's) |
| `runtime_test.go` | 47 | everything | TAG (tagged now) |
| `session_death_test.go` | 4 | `newServer` | TAG |

## The corpus, by the numbers

- 157 test files, 570 test functions.
- **56 carry `//go:build manager`** after the rule was applied.
- **101 live.** Of those, **40 use a manager-bound helper** - they build a `*manager` or a `*server` and are
  the manager's tests, whatever their subject: `api_errors`, `bootlenient`, `botmessage`, `bounds`, `cache`,
  `capstable`, `caps`, `commandreply`, `connect`, `dmname`, `dmnotify`, `emojichange`, `files_no_paging`,
  `files_paging`, `files`, `firstfive`, `forms`, `frameguard`, `hintrace`, `kindscap`, `liverow`, `logout`,
  `loopguard`, `markallread`, `message`, `nestedframe`, `presence`, `quiet`, `readframe`, `reconnectcache`,
  `reconnecthints`, `renamecache`, `requeue`, `rss`, `session_death`, `session_local`, `stalecache`, `state`,
  `teamjoin`, `tsfield`.
- **61 live files use only generic helpers or none at all**, and seven of those touch a manager-side type
  anyway - `live` in `client_test.go`, `close_test.go`, `commands_test.go`, `queue_test.go`, `uievents_test.go`
  and `wire_test.go`, and `newCache` in `peopleorder_test.go` - so they are not cleanly this side's either.
  **That leaves 54 files** whose only obstacle is where the generic helpers live. They are this lineage's own
  tests, and they should compile as soon as the harness moves out of the tagged files. They are the number
  that matters: **54 files, about 180 test functions by a rough count, that are this lineage's and currently
  cannot build.**

## The two files that are not a tagging problem

`api_errors_test.go` and `attach_test.go` fail on type shape, not on a missing name:

- `*apiError` on this lineage has no `Temporary`. The test asserts that a temporary failure is distinguishable
  from a permanent one. Either `apiError` grows the flag or the test stops asserting it - and that is a
  question about how this sidecar reports a retryable failure, which is a behaviour question, not a test one.
- `slackAttachment` has no `ImageURL`, `TitleLink` or `ServiceName`; `slackFile` has no `Thumb64`;
  `slackReaction` does not exist. Those are fields this lineage's wire types do not carry, so the test is
  asserting a message shape this side does not speak.

Both are the lineage decision in miniature: whether the type grows the field back or the test stops asking.
Not decided here.

## What the next window does, in order

1. Extract the generic helpers into `harness_test.go`, untagged. Rebuild. The 61 should compile.
2. Re-run the tag rule over whatever still fails: the 40 manager-harnessed files take the tag.
3. Only then is there a real count of this lineage's tests, and only then does `check.cmd` mean anything for
   the sidecar.
4. The two shape files stay open until he rules on them.


## What was moved after the window shut, and is unverified

`sidecar/harness_test.go` now holds the generic harness, with no build tag: `safeBuf`, `newSafeBuf`,
`fakeSlack`, `newFakeSlack`, `writeJSON`, `events`, `muxServer` and `notifies`. They came out of
`runtime_test.go`, `slackerrors_test.go` and `notify_test.go`, which keep their `//go:build manager` tag, and
`runtime_test.go` lost the six imports that only those declarations used. Each of the eight was checked
against the manager-side names before it moved - `newServer(`, `newManager(`, `managerWith`, `serverWith(`,
`*manager`, `*server`, `*live`, `newCache(`, `pageCache` - and none of them mentions one. The one apparent hit
was `httptest.NewServer`, which is not the manager's constructor.

**Not moved, because they are manager-bound:** `managerWith`, `managerWithURL`, `managerWithUser`,
`serverWith` and `runLines` (it takes a `*server`). Still to sort, and small: `codeOf`, `dispatchMsg`,
`deadSocketServer`, `waitForEvent`, `closeCodeSocket`.

**This is unverified.** No build ran: the window shut at 09:00 and the next one opens at 04:00, which is the
proof. What was checked is what a text can check - each declaration now exists in exactly one file, the brace
counts balance in all four, every import in the new file is used, and nothing in it names a type that only a
tagged file defines. What a text cannot check is whether `newFakeSlack`'s handlers depend on the manager's
request shapes; if they do, the 04:00 build will say so in one line and the file comes back out.

**The first thing the 04:00 window does:** `go test -count=1 ./...` in `sidecar/`, and the number of files
that now compile is the real count this document could not produce.
