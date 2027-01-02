# The port, read back

Nine commits of this branch were written between 09:00 and 14:00 on 2 January, with no compiler,
because the build window is 04:00 to 09:00. This is the reading of each one afterwards: what was
checked, against what, and what it found. A commit that found nothing says so, because the list is
meant to be the thing 04:00 starts from rather than a guess.

The reading rule: a commit is checked against the code it touches and against the builder on the
other side of the pipe - the Go handler that makes the payload, or `main`'s own arm - never against
`docs/adapter.md`. That table has been wrong twice (`recomplete` was called missing when it is at
`complete.rs:220`; `apply.rs`'s shape ladder was called the loop's when part of it was here).

## 019c6e6 - the refusal sentences

Read: `sentence()` against the ladder's fallback, and the test against both.

Nothing found. The order is what it should be: the interface's sentence for a code it names, Slack's
own message otherwise, the bare code when Slack sent no message, and a sentence when there is
nothing at all. The test covers one code in the table, one that is not, and one with an empty message.

## 82aa706 - the ask kept under its id, and the arms

Read: the outbox drain in `main.rs` as code, not as a diff, and the `ok: true` arm's first six lines.

Two things checked hard because they are the shape of the mistake already made once today (a block
pasted into the right function at the wrong place):

- The drain destructures `ask.args` before `save_args` can move it, sends a clone, and keeps the
  original under the id. `save_args` takes `&App` and the reborrow from `&mut App` is fine.
- `app.fill_card(&ask, data)` and `answered(...)` are inside `if let Some(ask) = app.pending.remove(id)`,
  before `send_wait` is cleared, and `return` leaves the function - so a handled arm skips the ladder,
  which is the intent.

Found, later and separately: the `save_file` arm closed a branch this client handles better
(`bbc38e0`), and a comment describing four arms sat over `set_keywords` (`1b4e689`).

## c6c69cd - sidebar, history, thread routed

Read: the three arms against `apply_sidebar`, `apply_history`, `apply_thread`, and the ladder's own
branches for the same payloads.

Nothing found in the arms. The routing calls the same function the ladder calls, and a payload that
does not parse returns `false` so the ladder still gets its turn. The new behaviour (a sidebar with
no `sections` is read rather than dropped) rests on `#[serde(default)]` on that field, which is there.

Not verified: whether the test's fixture opens `C1`, which is what the assertion needs. 04:00 answers it.

## f7f6fc5 - keywords

Read: `words_of` and the arm against `commands.go:1542` (`{keywords: []string}`) and `commands.go:415`
(the sidebar's own copy).

Nothing found. The trim and the empty-drop are this client's rule for the line the settings row keeps,
and `App::keywords` reads the same line back.

## bf9b4db - the card fill, the command table, and four more arms

Read: the `fill_card` call's placement, the `commands` arm against `main`'s, the four routing arms,
and `apply_person`'s payload.

Found two faults:

1. The `emoji` arm routed to `apply_emoji`, which decodes `{emoji: {name: url}}` - Slack's raw
   `emoji.list` answer, which this sidecar does not pass on. It answers `{names, aliases, total}`
   (`commands.go:991-1004`). So the arm set `custom_emoji` to nothing every time, and `own_emoji` and
   `emoji_alias` - read by the `:` completion and the picker, written by nothing since they were
   initialised - stayed empty. Fixed at `654a638`.
2. `apply_person` returns early unless `app.person_open`. That is this branch's guard and it is right
   for this branch, but it means the person arm does nothing when the card is closed, where `main`
   would still record the person. Not changed: the guard is older than the port and it is the
   interface's own rule (review-log 678).

Checked and found correct: `fill_card` before dispatch (main fills on the way out of every answer),
`commands` formatted as `usage desc` trimmed, `directory`'s recomplete, `usergroups` against this
branch's three-part group rows.

## f255867 - thumb

Read: the extracted function against the inline block it replaced.

Nothing found. The ladder's own thumb branch ran first when the id was in `thumb_asks`, so the arm
only widens it: a thumb answer whose id has moved on is now read as a thumbnail instead of falling
into the save branch and opening the file.

## 382d959 - hello and connect recorded

Read: `ask_sent` and the connect loop.

Nothing found, one thing to say out loud: `connect_requests` also asks for a sidebar once the session
is live, and the `connect` arm asks for one too, so a startup now sends two. `main` behaves the same
way and a sidebar answer replaces the list rather than merging, so this is one wasted round trip, not
a wrong screen. Left as it is, written down here.

## 50bd4ad - send, forward, and one converter

Read: `message_of` against the mapping it replaced, and the arm against `commands.go:787-811`,
`commands.go:904-911` and `wire.go:219-224`.

Found one fault: the arm took the channel from the ask's own `channel_id`, which for a forward is the
channel the message came from - `forward` sets the destination before sending (`commands.go:909`) and
the wire message carries it (`wire.go:221`). A forwarded message would have been pushed into the wrong
window. Fixed at `295e317`: the message's own channel first, the ask's as the fallback.

Checked and found correct: the `client_id` twin handling in `push_message` (`app.rs:3208-3218`) and
`Window::place` replacing a row with the same ts (`window.rs:61-65`), which is what makes the answer
arriving after the event one row and not two.

## a8c7cb8 - the doc line

Read: the paragraph against the log.

Nothing found. Every hash it names is in `git log` on this branch.

## What is still not proven

- Nothing here has been compiled. Every claim above is a reading, not a run.
- `answered()`'s `hello` arm treats a missing protocol as no opinion; `main` treats it as a mismatch.
  Kept, because a sidecar that says nothing about its protocol is not one to accuse - but it is a
  difference, and it is written here rather than smoothed over.
- `mark_unread` sets `new_from` only when the ask carries a `ts`; `main` sets `Some("")` when it does
  not. This client's version leaves the old value in place instead of clearing it.
- The `_` default: `main` fills the card there. Here the card is filled before the dispatch, so the
  default is covered - but no test drives an answer that reaches `_` with a card open.


## The sweep for the wrong side of the pipe

The three faults above share one shape: an arm trusting the wrong side. So the arms were swept again
for that alone - which side of the pipe does each field come from, checked against the Go handler
that builds the answer, not against the arm's own reading of it.

| arm | reads | from | checked against | verdict |
| --- | --- | --- | --- | --- |
| `hello` | `protocol` | answer | `client.go:154` | right side; condition fixed at `939b9b5` |
| `connect` | nothing | - | - | the sidebar ask it made is gone, `337ca97` |
| `set_keywords` | `keywords` | answer | `commands.go:1542` | right side |
| `person` | `user` | answer | `main`'s own arm | right side |
| `directory` | `users` / `people` | answer | `apply_directory` | right side |
| `emoji` | `names`, `aliases` | answer | `commands.go:991-1004` | was wrong, fixed `654a638` |
| `usergroups` | `usergroups[{id,handle,name}]` | answer | `commands.go:1618-1633` | right side |
| `commands` | `commands[{name,usage,desc}]` | answer | `commands.go:925-955` | right side; the fixture was wrong, `abb1a35` |
| `send` / `forward` | `message`, and its `channel_id` | answer | `commands.go:787-811`, `wire.go:221` | was wrong, fixed `295e317` |
| `thumb` | `path` | answer | ladder's own branch | right side; the file id comes from `thumb_asks`, which is the ask's, correctly |
| `sidebar` / `history` / `thread` | the payload | answer | the handlers | right side |
| `permalink` | `url` | answer | `commands.go:900` | right side |
| `slash` | `text` | answer | `commands.go:922` | right side |
| `create_section` | `id` | answer | `commands.go:1576` | right side; the channel it moves is the ask's, correctly |
| `mark_unread` | `last_read` | answer | `commands.go:1228` | right side; `ts` and `channel_id` are the ask's, correctly |
| `mute` / `notify` / `star` / `move` / `delete_section` | nothing | - | - | they only ask for the sidebar again |

Two things the sweep found that were not in the four open items:

- **The `commands` fixture asserted Slack's shape, not this sidecar's.** `slashList` strips the
  leading slash before answering (`commands.go:949`), so a name crosses the pipe as `deploy`. The test
  had `/deploy`, which is what Slack's API returns. Nothing in the client changes - `offer_commands`
  trims a slash either way (`complete.rs:341`) - but a fixture that agrees with the test rather than
  with the builder is the fault this project keeps finding. Fixed at `abb1a35`.
- **A comment landed between `apply_line`'s arguments** when that fixture changed, and was moved at
  `795c3d5`. Legal Rust, wrong place.

## The four open items, decided

1. **`hello` and a missing protocol** (`939b9b5`). Now warns on any mismatch, as `main` does: this
   sidecar always answers with a protocol (`client.go:154`), so a zero means the field was not there,
   which is exactly the case the sentence is for. Stated in the code and here: the arm cannot fire
   today, because the greeting is asked by `Sidecar::start` (`sidecar.rs:71`), which has no `App` to
   record the ask in. It stays because it is the shape the arriving interface sends.
2. **`mark_unread` and `new_from`** (no change). `markUnread` refuses an ask whose ts it cannot read
   (`commands.go:1223-1225`), so a successful answer always carries one and the `map` never yields
   `None`. The difference from `main` cannot be reached.
3. **Two sidebar asks at startup** (`337ca97`). The arm's ask is gone. It fired on the connect answer,
   which arrives before the session line says the workspace is live, and asking then is the mistake
   `boot.rs:5-8` records in its own words: the sidecar answers `no_such_workspace`.
   `connect_requests` already asks once the session is live, guarded by that state.
4. **The two Go shape files** stay his, as he said.
