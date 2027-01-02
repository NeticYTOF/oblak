# after the first green run

the list of what happens once the 04:00 window has compiled everything and the tests pass, in the
order it should happen. it exists because "green" is the most dangerous moment in this project: it
is the point where the code looks finished and nothing has yet touched a real workspace.

## what green means, and what it does not

green means: `gofmt` clean, `go test ./...` passing, the two benchmarks recorded, `cargo test
--workspace` passing. it means the tree builds and the tests written without a compiler were
right or were fixed.

it does not mean oblak works. nothing in this repository has ever talked to a real workspace, and
`docs/rulack.md` is the story of a client that had 662 tests and had never done that either.

## the first thing, and it is ten minutes

**one sign-in, and the six unknowns in `docs/audits.md` 37.4 answered in that one sitting.**

1. `drafts.list` - form or JSON body on a free plan.
2. `search.messages` - does a free workspace answer it at all.
3. `start_args` - which keys for typing and presence; a wrong one is silent.
4. `message_changed` - does it fire for somebody else's edit.
5. `user_change` - does it fire for your own display name change (`set_profile`).
6. `conversations.replies` - does a reply's own ts answer with that reply or with the thread root.

four of the six are one action each; two are only a look at what comes back. every one of them has a
row in the audits that says what the answer changes.

## what the sign-in will break, and what to do about each

the sidecar sends what the documentation says Slack accepts. a real workspace is where the
documentation stops being the authority, so expect some of these and have the fallback ready
rather than discovering it live:

- `drafts.list` in a form when it wants JSON: send JSON, which the other private methods already use.
- `search.messages` refused on a free plan: the search card says so in words and the feature is
  marked missing in the coverage table, rather than pretending.
- `start_args` missing a key: typing and presence stop working and nothing else does. the socket
  still carries messages, so this is a degraded feature and not a broken client.
- `conversations.replies` answering with the root: `one()` already keeps only a matching message,
  so the effect is a reply fetched that way being dropped - and `one()` no longer depends on it.

## the first real run of the client

what to look at, in this order, because each one is cheap and each one can be wrong:

1. does the sidebar arrive, and does it look like the workspace.
2. open a channel: does the first page come, and does the unread line land where it should.
3. send a message: does it appear at once (optimistic), and does the echo replace it rather than
   duplicate it.
4. edit it: the sidecar emits `message_changed` itself, so the edit should appear before Slack
   echoes anything back.
5. mark a channel read and watch the phone: `mark_read` only goes out when the window is focused,
   the channel is at the bottom and nothing newer is waiting (`docs/protocol.md`).
6. file both ways: a download, and an upload of something small.
7. leave it running for an hour on one channel: memory should not climb. `docs/memory.md` says what
   is bounded and what is not; `App.people` is the one that grows.

if those seven hold, the client works in the sense `docs/rulack.md` says matters.

## the design decisions queued behind it

- **the store** (`docs/audits.md` 34, option 2): one real `ChannelWindow` holding `App.messages` and
  `App.replies.messages`, with the `client_id` dedupe that `apply.rs::insert` has. this is the design
  the old store crate described and it is better than the two lists, but it changes the shape of the
  UI's state and it should be decided by somebody who has seen the client run.
- **the unbounded `people` map** (`37.7`): `meet()` is called for every person in every directory
  page and the client's map has no cap. the cap, if there is one, belongs with the store decision
  because it is the same question: what does the client keep, and what does it let go.
- **huddles, canvases, calls, apps and workflows** have no card and the channel card says "Open it
  in Slack". that is the right answer for a terminal and it should stay the answer.

## the tests still to write

- the trim in rule 1 of `docs/memory.md`: a run of `message_new` past `DEFAULT_CAP` asserting the
  length and that the oldest went. it replaced a test that was deleted with `window.rs`.
- the five tests `docs/memory.md` names and does not have (audits 38): `test_page_cap` and
  `test_no_prefetch` for rule 2, `test_queue_overflow` for rule 6, `perf_frame_time` for rule 7,
  `test_cache_cap` for rule 8. the two that would catch a regression rather than describe a feature
  are written: `the_client_does_not_poll` in `crates/oblak/tests/timers.rs` for rule 5, and
  `pictures_are_bounded_by_a_count_and_a_flush` in `apply.rs` for rule 3.
- whatever the first window finds broken in the batch written on 1 jan. the list of what is unproven
  is in the 04:00 prompt and in `docs/audits.md` 32, and in `docs/merge-plan.md` for the merge.
- `tellOurProfile` (`commands.go:1571`), the three lines that let `set_profile` say the new name without waiting on a frame that may never come, has no test. it is new code and it is the one piece of 1 jan work with nothing behind it at all.

## what would make this document wrong

if the sign-in shows that a real workspace refuses something the sidecar depends on structurally -
the socket's `start_args`, or `conversations.history` on a free plan - then the order above is
wrong and the fix comes first. this list assumes the plumbing is right and the questions are at the
edges, which is what reading the code says and not what running it will.

- `Ctrl+C` in the composer no longer throws the draft away (1 jan, uncompiled). it now cancels
  an edit and otherwise only says how to quit. prove it with a test that types, presses ctrl c,
  and finds the text still there, and one that starts an edit, presses ctrl c, and finds the
  message unchanged and the composer's own draft still in it.
- the fake Slack paged nothing (1 jan, fixed in `demo.go`): `conversations.replies` ignored
  `limit`, `oldest`, `latest` and `cursor` and answered with the whole thread, so the client's
  cursor loop in `thread` (`commands.go:509-527`) was never exercised by a test. the fake now
  honours all four and returns `has_more` and `next_cursor`, and the loop has its two tests:
  `TestAThreadLongerThanOnePageIsFollowedToTheEnd` (300 replies across two pages) and
  `TestAThreadStopsAtFivePagesOfReplies` (1,200 stop at 1,000, the thousandth last). both uncompiled.
- six decisions of 1 jan, written and uncompiled, each needing its proof: `history` and `around` no
  longer wait on names, so a cold channel whose senders are new answers inside 400 ms and the names
  arrive as `user_upsert` after the reply; absent `is_member` is unknown and unknown draws as a member
  in `wire.go` alone, so a workspace that omits the field cannot empty the sidebar and only an
  explicit false offers a join; `huddle_thread` is a system subtype, so a huddle draws as a system
  line; thumbnails fall back 480, 360, 800; Later and Activity answer from a 60-second cache that
  `save`, `unsave` and `mark_read` drop; a display name falls back through the real name to the
  handle (`TestAUserWithNeitherNameFallsBackToTheirHandle`).
