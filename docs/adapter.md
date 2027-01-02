# The adapter: this backend, that interface

Written 2 jan, after the 09:00 gate, from reading both trees. It is a design, not code, and it says which of
its own claims were checked against the trees and which are inference. Nothing here was built.

**Decided, 2 jan 2027, by him: option 1, and Opus's interface for all three projects.** So this is not a
proposal any more, it is the plan, and the shape it takes is the one below called A: teach this branch's
`apply.rs` the reply arms, and the five-file interface drops in with no adapter at all. Nobody re-litigates
that. The work is taken in the order the hard parts are listed at the end, and each commit names the one it
closes.

## What it is for

The lineage question has two sides. This branch's sidecar speaks one protocol; the interface on `main` - the one
Opus wrote - was written against another. Option 1 was "tonight's backend plus that interface behind an
adapter". This is what the adapter is, where it sits, and what it costs.

## The seam is one function

A client and a sidecar talk in JSON lines over a pipe. On this branch the whole crossing is one line in the
loop, in `crates/oblak/src/main.rs`:

```rust
ipc::Drain::Line(line) => oblak_tui::apply_line(app, &line),
```

Everything the sidecar says reaches the interface through `apply_line`, and everything the interface asks for
leaves through `ipc::send`. That is the seam: **the adapter is a function with that signature, and it does not
need to be anything else.** It is not a process, not a socket, not a thread. A translator that takes one line
and returns what the interface should be told.

## What actually differs, measured

Three sets, read out of both trees at `origin/main` and this branch:

- **The sidecar emits 29 event names** (`channel_gone`, `channel_upsert`, `elsewhere`, `error`, `hello`,
  `login`, `members_changed`, `message_changed`, `message_deleted`, `message_new`, `notify`, `pinned`,
  `presence`, `presence_changed`, `rate_limited`, `reaction`, `reactions_changed`, `read`,
  `read_state_changed`, `save_progress`, `send_result`, `session`, `snooze`, `stale`, `thread_upsert`,
  `typing_start`, `upload_failed`, `upload_progress`, `user_upsert`).
- **This branch's `apply.rs` handles 40 names.** Every one of the 29 emitted is among them; the rest are reply
  kinds it also applies.
- **`main`'s `apply.rs` handles 61 names.** 37 of those this branch does not handle, and the list is the
  interesting part: `hello`, `history`, `person`, `thread`, `usergroups`, `directory`, `send`, `session`,
  `connect`, plus the error codes - `no_session`, `not_in_channel`, `msg_too_long`, `channel_not_found`,
  `time_in_past`, and the rest.

**Those 37 are replies, not events.** On `main` the interface applies a command's answer to its own state; on
this branch the answer is applied where the command was sent, in the loop. So the two interfaces do not
disagree about what the sidecar says - they disagree about **where a reply becomes state**.

That is the whole of the adapter's real work, and it is worth naming plainly because it changes the estimate:
this is not a translation of 29 events into some other vocabulary. It is one question - who applies a reply -
answered in one direction.

## The two shapes the adapter can take

**A. Teach this branch's `apply.rs` to apply replies.** Port the 37 arms from `main`'s `apply.rs`. Then
`apply_line` means the same thing on both sides, and `main`'s interface can be dropped in with no adapter at
all: the seam is already the same function. Cost: one file in the interface crate, the arms themselves, and the
tests `main` already has for them - which is the reason this is the cheap shape rather than the expensive one.
The risk is the one this branch keeps meeting: two places that apply a reply is a duplicate pair, and a
duplicate pair drifts.

**B. A translator between the two.** Keep replies at the call site, and have the adapter turn each reply into
the event `main`'s interface expects - `history` into the sidebar and message rows, `person` into a person
upsert, and so on. Cost: a new module in the bin crate, one mapping per reply kind, and a second place where a
reply's shape is written down. It buys nothing that A does not, and it puts the mapping in the one place no
test can reach, because the loop has no harness - the same gap that let `Effect::Open` sit undrained.

**The design's recommendation is A, and the reason is not the file count.** A leaves one owner for a reply. B
creates a second and hides it in the loop.

## Which side owns which state

- **The sidecar owns:** the session and its token, the socket, the per-workspace caches (people, pages, names,
  emoji), the event queue, and the drafts file (`kept.rs`, wired on this branch at `120a6e5`).
- **The interface owns:** the `App` - rows, the open channel, the composer, the overlays, the theme, the
  scenery - and nothing that survives a restart except through `kept`.
- **The adapter owns nothing.** A translator with state is a third owner, and the first thing to go wrong when
  the two sides disagree about who is right.

## What that interface needs from this backend that it does not get

Read off this branch's interface crate, and each is a real gap rather than a preference:

1. **`App::tab` is written nowhere.** The rail's three views exist and two places read the field
   (`ui/side.rs:30`, `app.rs:3107`); nothing sets it, so the activity view cannot be reached. This is the
   interface's own gap, but it needs a fact from the backend: which tab the person is on has to survive a
   restart, and that is `kept`'s business, not the view's.
2. **`backdrop` is called by nothing.** The module that asks the terminal for its ink and paper, gives them
   back on exit, and writes a translucent Windows Terminal profile is 160 lines with no caller on this branch.
   Whichever interface wins, that call has to exist somewhere in the loop, and this branch's loop is where.
3. **Twenty-one public functions in the interface have no caller**, five of them second copies of a key's
   behaviour. A port has to decide, per function, which copy is the one.
4. **The five-file interface** (`ui/side.rs`, `ui/talk.rs`, `ui/card.rs`, `ui/write.rs`, `ui/tests.rs`) reads
   the store directly for messages and windows. The store is shared, so nothing crosses the adapter for it -
   worth saying because it is the largest thing that does *not* need translating.

## The hard parts, named

1. **Replies against events** - the section above. It is the decision the whole design rests on.
2. **Two places that own the open channel.** `kept` writes it on this branch; the other interface may keep it
   in `ui_state`. One of them has to lose, and the loser's file has to be deleted rather than left writing.
3. **The activity view.** This backend emits `notify`, `read_state_changed`, `dnd`, `away`, `active`; the other
   interface's activity pane was built against a different set. This is the one place where the vocabulary
   genuinely differs rather than the ownership.
4. **Drafts, twice.** This branch writes drafts into `state.json` and also asks Slack to keep a cloud copy
   (`sync_cloud_draft`). Two stores for one draft is a conflict the adapter cannot fix, only expose.
5. **The loop has no test.** Whatever goes in the adapter is unproven by construction. That is the argument for
   putting as little there as possible - which is recommendation A again.

## What it costs, in files

- **A:** one file in the interface crate (the 37 reply arms), plus whatever the existing tests for those arms
  need. No new module, no new process, nothing in the loop.
- **B:** a new module in the bin crate, one mapping per reply kind, and a test harness for the loop that does
  not exist today.

Either way the estimate that matters is not files but **the names this branch handles and `main` does not.**
By the same arm reading that is sixteen, and they are not all events: `members_changed`, `send_result`,
`thread_upsert`, `upload_progress`, `upload_failed`, `save_progress`, `notify`, `rate_limited` and
`read_state_changed` are event names; `dnd`, `away`, `active`, `all`, `dms` and `nothing` are values read out of
a presence or do-not-disturb reply, and the arm reader cannot tell the two apart. So the honest count is
**nine event names the other interface has to learn**, and the other six are a reminder that an arm is not a
name. Reading the other tree is the job that settles it, and it is a reading job, not a translation one.
