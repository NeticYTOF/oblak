# oblak docs

Four documents, in the order someone should read them.

| File | What it answers |
|---|---|
| [backend.md](backend.md) | What Slack actually is, what a web session is made of, which endpoints and socket we use, what breaks. Read this before touching the sidecar. |
| [architecture.md](architecture.md) | The two processes, why the sidecar is Go, where state lives, the memory boundaries. |
| [protocol.md](protocol.md) | Every entity, command and event between the UI and the sidecar. The contract. |
| [ui-spec.md](ui-spec.md) | The whole interface: frame, palette, keys, every screen, every state, the performance contract, build order. |

Rules for changing these:

- The spec is the source of truth for the interface. Change it first, then the
  code, in the same commit.
- The protocol is a contract. Adding a field is fine; changing the meaning of one
  is a version bump.
- backend.md records what was checked and when. If a Slack behaviour changes, the
  date and the source go in the file, not in a commit message nobody reads.
