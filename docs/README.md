# oblak docs

Nine documents, in the order someone should read them.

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

Rules for changing these:

- The spec is the source of truth for the interface. Change it first, then the
  code, in the same commit.
- The protocol is a contract. Adding a field is fine; changing the meaning of one
  is a version bump.
- backend.md records what was checked and when. If a Slack behaviour changes, the
  date and the source go in the file, not in a commit message nobody reads.
- audits.md is the check on the other six. A claim in any page that audits.md
  contradicts is wrong until the page is fixed, and the fix goes in the page, not
  in audits.md alone.
