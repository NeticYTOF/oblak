# oblak

slack in a terminal. rust for the ui, go for the sidecar that holds the session,
because slack has no api for user clients and someone has to pretend to be the web
app.

the point is memory. the real slack client eats a gig to show text. this one is
supposed to sit under 70 mb for both processes with a channel open, and only
render what's on screen, only decode images that are visible, and only fetch
history when you scroll to it.

status: spec and skeleton. the interface is written down properly in
[docs/ui-spec.md](docs/ui-spec.md), the slack side is in
[docs/backend.md](docs/backend.md), the contract between the two halves is in
[docs/protocol.md](docs/protocol.md). the code is a workspace that compiles and
does nothing useful yet. don't believe anything in here that says otherwise.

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

## what's rough

everything. no login yet, no slack calls yet, the ui draws a frame with fake data
so the layout can be worked on. the sidecar has the ipc loop and the session
record type, nothing behind them.

slack's web session is not a supported api. it can break whenever slack feels
like it. all of that lives in the sidecar so a break is one file and a rebuild.
