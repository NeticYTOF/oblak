# Architecture

oblak is a Slack client for the terminal, on Windows first. Two processes, one
protocol, and a hard rule about what each of them is allowed to hold.

```
oblak.exe            (Rust)   terminal UI, store, cache, image decode, config
oblak-sidecar.exe    (Go)     the Slack session: cookies, HTTP, websocket
        \             /
         \  NDJSON  /
          over stdio
```

The UI process never speaks to Slack. The sidecar never draws anything and never
keeps history beyond what it needs to answer a request.

## Why the sidecar is Go

The thing the sidecar has to do is hold a Slack *web* session and keep it alive.
That needs, in order of how much trouble it causes:

1. an HTTP client with a persistent cookie jar, form-encoded POST bodies, and
   per-request cookies that are not shared with anything else;
2. a WebSocket client that can set custom headers and cookies on the upgrade and
   read a high-rate stream of small JSON frames without allocating per frame;
3. on Windows, a way to get the session out of a real browser: launch a browser
   with a throwaway profile, drive it over CDP, read the `d` cookie and the
   workspace token, then delete the profile;
4. paging and retry over ~40 endpoints whose response shapes are Slack's, not a
   published schema, so every decoder has to be defensive and cheap to change.

Go wins on 3 and 4, and ties on 1 and 2. Two existing Go programs already do
exactly this job and their source is public: `slackdump` (EZ-Login opens a
Chromium window, captures the token and cookie, and pages the same endpoints) and
`slk` (a Slack TUI that authenticates with `xoxc` + `d`, opens
`wss://wss-primary.slack.com` with the web client's own query string, and runs in
about 60 MB for a live multi-workspace session). That is a reference for the
shapes we cannot document and a check on our reading of them. Nothing from either
is copied; the wire facts they establish are the point.

Rust would also work and would save maybe 10 MB of RSS. It loses on 3: the
browser/CDP and Windows cookie work is a week of risk in Rust and a day in Go,
and it is the part most likely to change when Slack changes a login page.

The cost of Go, stated plainly: a second toolchain, a second binary, and a GC
that makes the sidecar's floor about 15 MB instead of 5. That is the whole
budget of the sidecar and it is paid deliberately. The sidecar does no rendering
and holds no history, so its footprint does not grow with the workspace.

Rust owns everything else: the TUI, the store, the cache, the image pipeline, the
keymap, the protocol types on our side. Go owns only the session.

## Why two processes at all

- A session bug, a panic, or a Slack-shaped edge case kills the sidecar, not the
  UI. The UI shows `reconnecting` and the session comes back; the window, the
  scroll position and the drafts survive.
- The sidecar can be restarted or upgraded without losing the UI's state.
- The boundary is auditable. Every byte that leaves this machine as the user goes
  through one process with one small surface.
- It keeps the UI honest: anything the UI cannot get through the protocol does
  not exist for the UI. There is no "just call the API from the TUI" escape
  hatch that quietly grows a second network stack.

## The protocol

Newline-delimited JSON, one object per line, both directions, over the sidecar's
stdin/stdout. Bounded: a frame over 8 MiB is a protocol error, and the sidecar
dies rather than growing a buffer. Full definition in [protocol.md](protocol.md).

- UI -> sidecar: commands, each with an `id`.
- sidecar -> UI: replies to those ids, plus one event stream with monotonic
  sequence numbers.
- No request blocks the UI. A command either returns quickly (an accepted ack or
  an error) or is answered later by events.
- The sidecar is a child process of the UI. It exits when stdin closes.

## Where state lives

| State | Owner | Disk |
|---|---|---|
| Session (token, cookie, team, user) | sidecar | `%LOCALAPPDATA%\oblak\session\<team>.json`, DPAPI-encrypted |
| Messages, channels, users, threads | UI | SQLite at `%LOCALAPPDATA%\oblak\store.db` |
| Drafts | UI | same DB, `drafts` table |
| Read cursors, sidebar collapse, pane widths, last open | UI | same DB, `ui_state` |
| Decoded images | UI | memory only, LRU with a byte budget |
| Downloaded files | UI | `%LOCALAPPDATA%\oblak\files\` on explicit save only |
| Logs | both | `%LOCALAPPDATA%\oblak\log\`, rotated, capped. The sidecar writes `sidecar.log` only when `OBLAK_LOG=1`: one generation of 1 MiB, start-up, session state changes and panics, and nothing the person wrote |

The sidecar keeps nothing on disk except the session record. Everything else is
the UI's, which means the store survives a sidecar restart and the sidecar can be
wiped without losing anything the user can see.

Today the store is in memory: a bounded window per channel and nothing else. The
SQLite cells above are the plan for when messages are persisted, and nothing in
them is built. The one exception is `ui_state`: the store keeps the settings list's
values in a JSON object of short strings at `%LOCALAPPDATA%\oblak\ui_state.json`,
written to a neighbour file and renamed over the old one, so a crash mid-write
leaves the previous settings rather than half a file. A file that will not parse
loads as empty and says why; a key this version does not know is kept and written
back.

## The memory boundaries

These are the rules a later contributor is not allowed to quietly break. Each one
has a named place in the code where it is enforced, and a test that fails if it
is removed.

1. **The UI never holds a whole conversation.** The store keeps a bounded window
   per channel (default 200 messages, configurable, hard cap 2000) and pages from
   SQLite. Older rows are evicted, not kept.
2. **The sidecar never returns more than one page.** Every list response carries
   at most the page size asked for. A response bigger than the page is a bug.
3. **Nothing decodes off screen.** Images are decoded only for rows in the
   visible range plus one screen above and below. Decoded bytes are capped
   (default 32 MiB) and evicted LRU. Metadata (size, mime, blurhash) is free;
   pixels are not.
4. **No eager directory loads.** Channels, users and members are paged on demand.
   Startup loads: the workspace list, the user's sidebar sections, the unread
   counts, and the open channel's first page. Nothing else.
5. **No polling.** The only timers allowed are: websocket ping, reconnect
   backoff, typing expiry, and a slow unread-count refresh after reconnect. Every
   other update arrives as an event.
6. **Bounded queues.** The event queue between sidecar and UI is a fixed-size
   ring. If the UI falls behind, the sidecar coalesces (counts, presence) or
   drops and marks the channel stale, rather than growing memory.
7. **The renderer allocates per frame, not per message.** Frames are built into
   reused buffers; no per-message String is built during paint.

Section 9 of the UI spec turns these into numbers and tests.

## Build and run

- Rust: stable, Windows GNU or MSVC target. One cargo workspace.
- Go: 1.23 or newer, `sidecar/` module, built to `oblak-sidecar.exe`.
- `cargo run -p oblak` looks for the sidecar next to the binary, then on `PATH`,
  then at `OBLAK_SIDECAR`.
- No Electron, no WebView in the normal path. A browser window is opened once, at
  login, and closed.

## What we do not build

Slack huddles, Slack AI, Workflow Builder, and app modals are out of scope for
v1. They are not stubbed with fake UI; the surfaces that would open them say what
they are. See UI spec section 3.2.
