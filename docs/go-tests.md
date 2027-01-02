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

- 157 test files, 570 test functions, before the harness moved.
- **56 carry `//go:build manager`** after the rule was applied.
- **102 live** once `harness_test.go` exists. Of those, **32 reference the manager at all** - a call to
  `newServer(`, `managerWith(`, `managerWithUser(`, `managerWithURL(` or `serverWith(`, or a `*manager`,
  `*server` or `*live` in a signature - and those are the manager's tests whatever their subject:
  `bootlenient`, `botmessage`, `bounds`, `cache`, `caps`, `capstable`, `commandreply`, `dmname`, `dmnotify`,
  `emojichange`, `firstfive`, `frameguard`, `hintrace`, `kindscap`, `liverow`, `logout`, `loopguard`,
  `markallread`, `message`, `nestedframe`, `presence`, `readframe`, `reconnectcache`, `reconnecthints`,
  `renamecache`, `requeue`, `rss`, `session_local`, `stalecache`, `state`, `teamjoin`, `tsfield`.
- **70 live files reference the manager nowhere at all.** Those are this lineage's own tests and the only
  thing that was ever wrong with them was where the harness lived.

**Second correction, and it is the same mistake twice.** An earlier pass of this document said 40 manager-bound
and 61 that were not, and then 54 after a further look. Both were produced by a case-insensitive match:
`httptest.NewServer` contains the string `newServer`, so every test that starts a fake HTTP server was counted
as manager-bound. The extraction that built `harness_test.go` aborted on the same false positive before it was
fixed. The check is now case-sensitive, matches a call rather than a word, and refuses `x.NewServer`. **32 and
70 are the numbers that survive that check.**

**The two big files are the good news.** `forms_test.go` has 50 tests and **no manager reference at all**: it
calls `w.setTopic(ctx, args{...})`, `w.setPurpose(...)` and the rest on `*workspace`, which is this lineage's
type, and it builds its own fake Slack with `recordingSlack` in its own file. `files_test.go` is the same shape
with 25 tests over fetch, upload, thumb and shrink. **75 tests, and not one of them needed the manager.** They
were counted as casualties for an hour because of `NewServer`.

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


## Three mistakes in one shape

Every number in this file that was wrong, was wrong the same way: **a text check that was too loose, applied
with confidence.** `newServer` matched `httptest.NewServer` because the match was case-insensitive, and that
one mistake produced the 40/61 split, the 54 that replaced it, and the aborted extraction. A PowerShell
round-trip through `Get-Content` mangled a UTF-8 character literal in `main.rs`. And a loop that tagged every
file reporting `undefined:` never asked *why* it was undefined, so it tagged the one file whose problem was a
changed type rather than a missing name.

Each was caught by reading the result instead of the report - the diff, the compiled error, the file on disk -
and not one of them by re-reading my own summary. That is the sentence worth keeping: **a text check is a
hypothesis, and the file it just wrote is the evidence.**


## The 32, first pass: by test name, not by reading every body

What 04:00 needs is not a perfect triage, it is a list that says which files are worth porting. This is that,
made by reading each file's test names and the methods its tests call, and it is a first pass: a name can lie
about a body, and the files marked MIXED have to be split test by test before anything moves.

**PORT - the behaviour named is this side's, and the file needs no manager once the harness is out:**
`message_test.go` (10 tests: `toWireMessage`, `slackFile`, interactive blocks - the wire mapping, which is this
lineage's own), `hintrace_test.go` (5: hints that survive counts and failures), `caps_test.go` (2),
`capstable_test.go` (1), `commandreply_test.go` (2: one reply per command), `bootlenient_test.go` (1),
`dmnotify_test.go` (1), `firstfive_test.go` (1), `markallread_test.go` (1), `kindscap_test.go` (1),
`teamjoin_test.go` (1), `botmessage_test.go` (2), `rss_test.go` (1: the process's own working set).
That is 13 files and about 30 tests.

**MIXED - a few tests on this side, the rest on the manager's loop:** `bounds_test.go` (8, 3 of them sidebar
and heap budgets), `liverow_test.go` (3, 2 of them what a live message carries), `nestedframe_test.go` (3, 2
of them what a deleted or changed message reports), `session_local_test.go` (4, 2 of them the record),
`stalecache_test.go` (4, 2 of them refetch), `readframe_test.go` (2, 1 of them a badge). Splitting these is a
port each.

**TAG - the manager's frame loop and its caches, which this side does not have in that shape:** `cache_test.go`,
`emojichange_test.go`, `frameguard_test.go`, `loopguard_test.go`, `logout_test.go`, `presence_test.go`,
`reconnectcache_test.go`, `reconnecthints_test.go`, `renamecache_test.go`, `requeue_test.go`,
`state_test.go`, `tsfield_test.go`. Twelve files, and tagging them is already what they have.

**So the shape of the port, if he wants one:** 13 files and about 30 tests come across as they are, 6 files
need splitting (about 12 tests out of 24), and 12 stay with the manager. That is a day of work with a
compiler, not a rewrite - and it is worth saying that the two biggest single wins, `forms_test.go` and
`files_test.go` with 75 tests between them, are not in this list at all because they never needed the manager.

