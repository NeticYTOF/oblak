![rust](https://img.shields.io/badge/rust-stable-dea584) ![go](https://img.shields.io/badge/go-1.23%2B-00ADD8)

slack in a terminal. rust for the ui, go for the sidecar that holds the session,
because slack has no api for user clients and someone has to pretend to be the web
app.

the point is memory. the real slack client eats a gig to show text. this one is
supposed to sit under 70 mb for both processes with a channel open, only render
what is on screen, only decode images that are visible, and only fetch history
when you scroll to it. the release binary is 1.44 mb and the last time it was
measured a one-frame run peaked between 2.6 and 9.8 mb of working set, with a
frame drawn in 0.24 ms at the middle and 0.49 ms at the 99th. those numbers and
the commands that made them are in [docs/performance.md](docs/performance.md), and
what they do not cover is written next to them.

status, as of the tree you are reading: the sidecar is built and tested against a
fake slack, and the client draws every screen it has from fixtures. **no workspace
has ever been logged in**, so nothing here has been seen against real slack. the
one thing that has to happen before any of it is true is `oblak-sidecar.exe login`,
which is the sidecar's own command: the ui never drives a sign-in and never sees a
password. that is a decision, not a gap.

what works today, in the ui: the sidebar with sections and counts, the message list
with threads, reactions, edits, deletes, pins, bookmarks, search, the quick
switcher, the channel browser, the activity view, cloud drafts, attachments and
saved files, image previews under a message you open, a person card, a settings
list, a diagnostics pane, a workspace picker that can connect every workspace at
once, a channel info pane with its member list, invite and kick, rename, archive
and create channel, paging back through history, user groups in the `@` completion,
and the keymap itself on `?`.

what is rough, honestly:

- every pane draws as a full-window view with a header row. the spec asks for
  centred overlay boxes; those panes are interim and a UI pass written against
  [docs/ui-spec.md](docs/ui-spec.md) is expected to replace them. the spec was not
  softened to match the interim drawing.
- three things cannot be finished without a login: the notification setting names
  (they come from slack's own `prefs` answer), the search modifier that means
  "mentions of me", and sign out (the sidecar has no `logout` command for the ui to
  send). [docs/first-session-checklist.md](docs/first-session-checklist.md) is one
  ordered pass through everything that needs a live session, with the keystroke and
  the thing to look at for each.
- there is no login screen (see above), the rail draws one workspace rather than one
  column per workspace, `1..9` and `ctrl+tab` are not bound, there are no `y/n`
  confirmations (destructive keys are pressed twice instead), and the store keeps
  settings but not messages, so a restart forgets where you were.
- a failed write to the sidecar's pipe is swallowed in 57 places; a dead process is
  noticed by the loop, a closed pipe with a live process is not.
  [docs/failure-paths.md](docs/failure-paths.md) has the four paths and what each
  one does.

## how it's built

```
oblak.exe          rust    ui, store, image cache, keymap
oblak-sidecar.exe  go      cookies, http, websocket, paging
```

ndjson over stdio between them. the ui never talks to slack and never holds a
token. the sidecar never draws anything and keeps no history.

## build

needs rust (stable) and go 1.23+.

```
cargo build --release
cd sidecar && go build -o ../target/release/oblak-sidecar.exe .
```

run it:

```
cargo run -p oblak
```

it looks for the sidecar next to the binary, then on PATH, then at OBLAK_SIDECAR.

sign in once, which the sidecar does on its own:

```
oblak-sidecar.exe login
```

then `oblak-sidecar.exe status` says which workspaces it holds.

## poking at a live session

one command, one reply, printed as json, then out. this is how the things the ui
cannot ask get answered:

```
oblak.exe --ask prefs --args "{\"team_id\":\"T123\"}"
```

it skips the sidecar's greeting and prints the first reply. missing sidecar, closed
pipe and no answer in 25 seconds each say so and exit.

## tests

```
cargo test                          # 41 in the binary, 2 protocol, 11 store, 187 ui
cd sidecar && go test ./...         # the slack side, against a fake
```

every important test in this tree was made to fail once before it was trusted, and
the review log says which ones and how. the numbers in the performance page were
taken with `--frame-time` and a stopwatch around the process, not guessed.

## the documents

the interface is written down in [docs/ui-spec.md](docs/ui-spec.md), the slack side
in [docs/backend.md](docs/backend.md), the contract between the halves in
[docs/protocol.md](docs/protocol.md), the memory rules in
[docs/memory.md](docs/memory.md), and every review pass with what it found and what
it broke on purpose in [docs/review-log.md](docs/review-log.md). the review log is
the honest one: where a document and the code disagree, the log says which is wrong.

what the client can and cannot do is [docs/functional-gaps.md](docs/functional-gaps.md);
what it does when the connection misbehaves is
[docs/failure-paths.md](docs/failure-paths.md); what it costs is
[docs/performance.md](docs/performance.md); which command the ui never sends and why
is [docs/ui-parity-gaps.md](docs/ui-parity-gaps.md); and what is left for a real
login is [docs/live-session-handover.md](docs/live-session-handover.md) with
[docs/first-session-checklist.md](docs/first-session-checklist.md) beside it.

slack's web session is not a supported api. it can break whenever slack feels like
it. all of that lives in the sidecar so a break is one file and a rebuild.
