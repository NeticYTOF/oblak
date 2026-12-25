slack in a terminal. rust for the ui, go for the sidecar that holds the session,
because slack has no api for user clients and someone has to pretend to be the web
app.

the point is memory. the real slack client eats a gig to show text. this one is
supposed to sit under 70 mb for both processes with a channel open, only render
what is on screen, only decode images that are visible, and only fetch history
when you scroll to it.

status, as of the tree you are reading: the sidecar is built and tested against a
fake slack, and the client draws every screen it has from fixtures. **no workspace
has ever been logged in**, so nothing here has been seen against real slack. the
one thing that has to happen before any of it is true is `oblak-sidecar.exe login`,
which is the sidecar's own command: the ui never drives a sign-in and never sees a
password.

what works today, in the ui: the sidebar with sections and counts, the message list
with threads, reactions, edits, deletes, pins, bookmarks, search, the quick
switcher, the channel browser, the activity view, cloud drafts, attachments and
saved files, image previews under a message you open, a person card, a settings
list, a diagnostics pane, a workspace picker, and the keymap itself on `?`.

what does not: there is no login screen (see above), the rail draws one workspace
rather than one column per workspace, `1..9` and `ctrl+tab` are not bound, there are
no `y/n` confirmations (destructive keys are pressed twice instead), and the store
keeps settings but not messages, so a restart forgets where you were.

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

## the documents

the interface is written down in [docs/ui-spec.md](docs/ui-spec.md), the slack side
in [docs/backend.md](docs/backend.md), the contract between the halves in
[docs/protocol.md](docs/protocol.md), the memory rules in
[docs/memory.md](docs/memory.md), and every review pass with what it found and what
it broke on purpose in [docs/review-log.md](docs/review-log.md). the review log is
the honest one: where a document and the code disagree, the log says which is wrong.

slack's web session is not a supported api. it can break whenever slack feels like
it. all of that lives in the sidecar so a break is one file and a rebuild.
