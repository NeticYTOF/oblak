# oblak

slack in a terminal. rust for the ui, go for the sidecar that holds the session,
because slack has no api for user clients and someone has to pretend to be the web
app.

the point is memory. the real slack client eats a gig to show text. this one is
supposed to sit under 70 mb for both processes with a channel open, and only
render what's on screen, only decode images that are visible, and only fetch
history when you scroll to it.

status: it does nearly everything the web client does, against a made-up
workspace. it has not been run against real slack yet, see [what's rough](#whats-rough).

the interface is written down in [docs/ui-spec.md](docs/ui-spec.md), the slack side
in [docs/backend.md](docs/backend.md), and the contract between the two halves in
[docs/protocol.md](docs/protocol.md).

## what it does

- messages: send, edit, delete, forward, schedule, copy, link, pin, save for later,
  remind. drafts are kept per channel and per thread
- threads, beside the channel, with "also send to the channel"
- reactions and an emoji picker, with skin tones and the workspace's own emoji by name
- `@` `#` `:` `/` complete as you type. slash commands, the workspace's too
- search for messages and files, a switcher, a channel browser, a people directory
- channels: create, join, leave, rename, topic, members, invite, remove, archive,
  mute, star, bookmarks, your own sidebar sections
- dms and group dms, profiles, status, presence, typing, do not disturb
- activity, threads, later, scheduled, unread marks that slack knows about too
- files: send, save, and pictures drawn in the terminal

not there: huddles and calls, slack ai, workflows, canvases, app buttons and forms,
admin screens.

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

try it, with a made-up workspace and nothing leaving your computer:

```
cargo build && cd sidecar && go build -o ../target/debug/oblak-sidecar.exe . && cd ..
cargo run -p oblak -- --demo
```

without `--demo` it opens on a sign-in card. that opens a browser window where you
sign in to slack, and keeps the session on this computer, encrypted for your windows
account.

it takes the sidecar from `--sidecar PATH`, then OBLAK_SIDECAR, then next to the
binary, then PATH.

## how it looks

slack's shape in a browser, in janem's thirteen themes, scenery and all. until you
keep one it opens in a different theme every time. `f2` flips to the next, `ctrl t`
lets you try them on, `f3` turns the scenery off, `f1` lists the keys.

```
cargo run -p oblak -- --fixture --theme koi
```

`oblak translucent` adds a see-through windows terminal profile just for oblak.

## what's rough

- none of it has met real slack. the sidecar is tested against a pretend one built
  from [docs/backend.md](docs/backend.md), and the less common calls (sections,
  later, activity, bookmarks) are the likeliest to be wrong.
- one workspace is open at a time.
- custom emoji show as their names.
- the memory numbers in [docs/memory.md](docs/memory.md) have not been measured.

slack's web session is not a supported api. it can break whenever slack feels
like it. all of that lives in the sidecar so a break is one file and a rebuild.
