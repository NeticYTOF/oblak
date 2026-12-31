[Reading 96 lines from start (total: 96 lines, 0 remaining)]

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
- activity, threads, later, scheduled, drafts, unread marks that slack knows about too
- several workspaces: one open, the others listened to for what is waiting in them.
  `f6` goes round them
- what makes a noise, per channel, and words of your own that count as a mention
- `/date yesterday` goes back to a day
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

## where it keeps things

between runs, and nowhere else:

- `%APPDATA%\oblak\state.json` (`~/.config/oblak/state.json` elsewhere) - the last channel of each workspace, the
  drafts, which sections are folded, the last emoji used, and whether pictures are on. written whole or not at all.
- `%APPDATA%\oblak\state.json.bad` - only if oblak could not read the old one. it is kept rather than deleted,
  because your drafts are inside it. it is a plain json file: fix it and rename it back to `state.json`, or delete it
  and start clean.
- `%APPDATA%\oblak\theme.toml` - the theme, if you changed one in settings.
- `%LOCALAPPDATA%\Microsoft\Windows Terminal\Fragments\oblak\oblak.json` - the see-through profile that
  `oblak translucent` adds to the new-tab menu.

no messages, channels or files are kept between runs.

## what's rough

- none of it has met real slack. the sidecar is tested against a pretend one built
  from [docs/backend.md](docs/backend.md), and the less common calls (sections,
  later, activity, bookmarks) are the likeliest to be wrong.
- the names slack uses for notification levels and keywords are from memory, not
  from a capture. they are the newest guesses in here.
- custom emoji show as their names.
- the memory numbers in [docs/memory.md](docs/memory.md) have not been measured.

slack's web session is not a supported api. it can break whenever slack feels
like it. all of that lives in the sidecar so a break is one file and a rebuild.