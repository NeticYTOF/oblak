> **Read this first.** This TUI was written against a layer `main()` never builds. The binary
> makes a `client` and calls `serve`; a `manager` with eighty methods sits beside it, reachable
> only from tests, and the names the TUI asks for are the manager's names. Nine of its asks went
> nowhere for that reason. `docs/audits.md` has the count and the sort; every page below should
> be read knowing which layer it describes.
# oblak docs

Eleven documents, in the order someone should read them.

| File | What it answers |
|---|---|
| [backend.md](backend.md) | What Slack actually is, what a web session is made of, which endpoints and socket we use, what breaks. Read this before touching the sidecar. |
| [architecture.md](architecture.md) | The two processes, why the sidecar is Go, where state lives, the memory boundaries. |
| [protocol.md](protocol.md) | Every entity, command and event between the UI and the sidecar. The contract. |
| [ui-spec.md](ui-spec.md) | The whole interface: frame, palette, keys, every screen, every state, the performance contract, build order. |
| [memory.md](memory.md) | Every limit in the app and where it is enforced: message caps, queue depth, upload size, line length, cache sizes. |
| [roadmap.md](roadmap.md) | What is built, what is next, and what is deliberately not being built. |
| [audits.md](audits.md) | What was checked against the tree, on what date, and what the other pages get wrong. Read it before trusting a number anywhere else. |
| [design-queue-and-session.md](design-queue-and-session.md) | The two fixes after the first green build, designed: the event queue between the socket and the writer, and telling a dead session from a bad network. |
| [design-store.md](design-store.md) | The two store fixes after that: a state file that cannot be read is kept rather than replaced, and a save that fails says so. |
| [after-green.md](after-green.md) | What happens once the tree builds and the tests pass: the six unknowns one sign-in settles, what it will break, what to look at in the first real run. |
| [rulack.md](rulack.md) | The client this one replaced, what it got wrong, and which of those oblak is repeating. |

Rules for changing these:

- **A plan that lands takes its document with it.** When a design page or an audits
  section describes work that is then applied, the document changes in the same
  commit as the code. Three documents in one night described intentions that had
  already happened: audits 30 said a plan was unapplied six hours after it landed,
  `oblak-store`'s own doc described a store nothing called, and design-store.md
  named a file that does not exist. A document that outlives its intention is worse
  than no document, because the next reader trusts it and the work looks undone.
- **Never round-trip a file through line arrays.** Read the whole text, insert into the
  string, write the whole text back. `ReadAllLines` and `WriteAllLines` rewrote every line
  ending in protocol.md twice in one night: a one-line addition came out as 200 insertions
  and 199 deletions, and the file had to be reverted and redone. The check is `git diff
  --stat` before the commit: one line added says one insertion, and anything else is the
  edit telling you it went wrong. **And check the endings of the file you are about to write:**
  this tree has both. `audits.md` is CRLF and `memory.md` is LF, so the same script that edits one
  correctly rewrote every line of the other on 2 jan - 196 insertions and 185 deletions for a
  thirteen-line change. The check catches it every time; the endings have to be read, not assumed.
  edit telling you it went wrong.
- **A value is lost in one of three places, and fixing one of them looks like fixing the
  bug.** At the socket: the event arrives, is passed to the interface, and is never kept.
  At the store: it is kept, and nothing reads it back out. At the answer: the command reads
  the store, but a fresher path - a list, a search - builds the answer from Slack and
  bypasses it. Presence on 1 jan was all three in a row: `presence_change` emitted and
  stored nothing; then it was stored and `directory` built its list from `users.list`, which
  carries no presence; then both were right and a `user_change` would still have wiped it,
  because `meet` writes a whole record from an answer that has no presence in it. When a
  field looks right in the code and empty on the screen, walk the three in that order.


- **A name that does not match the tree is a question about what the thing is called now, not proof
  that it does not exist.** Four checks in one afternoon asked "is this token in the source" and got
  four wrong answers: `test_sidecar_cache_cap` is `TestCacheCap` in `sidecar/client_test.go:435`;
  `notify_settings_set`, `prefs_set` and `upload_finish` appear only inside sentences that already
  say they are gone; four line references were reported as drifted when three of them pointed at the
  right code; and a search for `newServer` matched `httptest.NewServer`. Search for the thing the
  sentence describes, then read the sentence around the name. A false "missing" is worse than no
  check, because it sends the next person to build something that already works - and the reverse
  holds too, since a token that matches can sit in a sentence that says it does not exist. Count
  sentences, not names.
- **A line number needs its own check.** No line number is ever a literal in the source, so a
  name-shaped search reports every one of them as absent. Read the file at that line and say what it
  holds: `cards.rs:744` is the `Do::Draft` arm and the sign-in row the sentence meant is at 1002, and
  only reading both tells you which is which.
- The spec is the source of truth for the interface. Change it first, then the
  code, in the same commit.
- The protocol is a contract. Adding a field is fine; changing the meaning of one
  is a version bump.
- backend.md records what was checked and when. If a Slack behaviour changes, the
  date and the source go in the file, not in a commit message nobody reads.
- audits.md is the check on the other six. A claim in any page that audits.md
  contradicts is wrong until the page is fixed, and the fix goes in the page, not
  in audits.md alone.

## every edit is read back, and the window checks for a half-edited tree

A replace that matches nothing exits 0 and says nothing, so a script that reports success has reported that it ran, not that it changed anything. On this tree the trap is line endings, and the ending belongs to the file rather than to the crate: `crates/oblak/src/main.rs` and `crates/oblak-tui/src/app.rs`, `keymap.rs`, `ui.rs` and `apply.rs` take CRLF, while `theme.rs`, `cards.rs`, `complete.rs`, `cloud.rs` and the Go sidecar take LF, so a replace written with one ending silently misses in the other file, and two files in one crate can disagree. Three edits did exactly that in one night and all three were found by reading the file back, none by the exit code.

The rule is the same one the frames and the numbers already follow. Read every edit back from the file before believing it, and read the whole changed region rather than the line that was meant to move, because the failure is a change that did not happen.

The window carries the other half. Before it compiles anything it looks for the shape a half-applied edit leaves: a comment with no code under it, an import that nothing uses, a binding renamed in one arm and not its twin, a function whose only caller is gone. A tree that is half edited compiles into an error that reads like a real one, and at 4am the difference between a real error and a stale half is an hour.