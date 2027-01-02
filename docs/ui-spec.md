# oblak - Slack in the terminal: UI specification
> **What this document is, on this branch.** It was written against `merge/sessions-option1` on
> 2 January 2027, and every file, symbol and line reference in it was checked against that tree on
> that date (section 39 below has the result). Nothing in it has been compiled: the tree has not
> been built since 09:00 that day, so a sentence here describes intent, not a running program.
> Anything that is a plan rather than a description is marked as a plan where it stands.


This document is the whole interface. Someone builds it from this and nothing
else, without asking questions. If something here is wrong, the fix belongs in
this file first, then in the code.

Read with it: [architecture.md](architecture.md) (the two processes and the
memory boundaries), [backend.md](backend.md) (what Slack actually is),
[protocol.md](protocol.md) (every command and event the UI can use).

## 1. What oblak is

A Slack client that runs in a terminal, on Windows first, that a person can use
all day instead of the desktop app. Not a viewer, not a dashboard, not a bot
console. Channels, DMs, threads, search, files, reactions, edits, presence,
typing, notifications and the settings that matter, all keyboard-driven, in about
a tenth of the memory the real client takes.

### The constraints, stated once

- **Terminal only.** A character grid, a keyboard, and optionally a mouse.
  Nothing renders outside it. No webview, no images in chrome.
- **Low memory is a requirement, not a goal.** Idle with one channel open: under
  40 MiB resident for the UI process. The whole thing (UI + sidecar) under
  70 MiB idle. A busy channel with images on screen: under 120 MiB.
- **Fast.** Key to paint under 16 ms at 200x60. Switching channels under 100 ms
  when the channel has been seen before, under 400 ms cold. Scrolling never
  blocks on the network.
- **Lazy by construction.** Only what is on screen is rendered, decoded or
  fetched. History loads on demand. Images load on demand and are culled.
  Nothing loads a whole workspace.
- **One window.** Multiple workspaces live in one window behind a rail, like
  Slack, not in multiple processes or tabs.
- **Slack's shape, janem's material.** The colours, the lines and the scenery are
  janem's looks, brought over whole (4.2). The layout, the ordering, the
  vocabulary and the behaviour follow Slack, because that is what his hands know.
  A terminal cannot reproduce Slack's pixels and this spec does not pretend to.

## 2. The two halves

The UI talks only to the sidecar, over the protocol in
[protocol.md](protocol.md). It never opens a socket to Slack, never holds a
token, and never sees a Slack field name.

What that means for whoever builds the UI:

- Everything you can draw comes from the entities in protocol.md section 1.
- Everything you can do is a command in section 2.
- Everything that happens to you is an event in section 1.
- If a screen needs a field that is not in the protocol, the screen is not built
  yet; do not invent local state that will disagree with the server.

## 3. What is achievable, what is not, and what is ours

The limit is the web session, not an API key. This section is the line between
"build it" and "say why not". Screens later cite it.

### 3.1 What the session gives us

Everything a normal user can do in the Slack web client: read and send messages,
threads, DMs and group DMs, reactions, edits and deletes within the window Slack
allows, files up and down, search, pins, bookmarks, read state, presence,
typing, drafts, profiles, channel join and leave, user groups, notification
preferences and do-not-disturb. That is the product.

### 3.2 Not built, and why

| Surface | Why | What the UI does |
|---|---|---|
| **Huddles** | Audio and screen share are outside what a terminal client can host, and he does not want them. | Nothing. A huddle already running shows as a system line in the channel. No join button, no stub screen. |
| **Slack AI** | A hosted entitlement behind Slack's own product, with no session contract. | No summaries, no recaps, no "ask Slack AI". Never label our own search as Slack AI. |
| **Workflow Builder, app modals, shortcuts** | No verified contract for invoking or answering an app from a web session. A button that does nothing is worse than no button. | App messages render their text and files. Interactive blocks show a single dim line: `app buttons can't be pressed from oblak`. |
| **Calls, screen share, clips recording** | Same as huddles. | Nothing. |
| **Admin and compliance screens** | Workspace-plan and role gated; not a client's job. | Not present. |
| **Notification banners from the OS** | A terminal cannot draw them. | Terminal bell, window title, and an optional toast line in the UI. Section 10.14. |

### 3.3 Ours by design

These are local, and the UI says so where it could confuse:

- Drafts (synced to Slack's cloud drafts only if the workspace has them; otherwise
  local, and the draft list says `on this device`).
- Pane widths, collapsed sections, last open channel, scroll position.
- The image cache and its budget.
- The keymap and the theme choice.
- Notification rules beyond what Slack exposes.

## 4. The terminal as a design surface

### 4.1 What the screen is made of

A character grid. The shape is Slack's in a browser: a bar to jump from across
the top, a rail of places down the left, and one card with everything else in it.
The material is the look's.

- **The paper is the terminal's own.** A look asks the terminal for its background
  (OSC 11) and fills nothing, so a see-through terminal stays see-through. It is
  given back on the way out. A terminal that will not listen gets the paper painted.
- **Only what is meant to be solid is filled:** the open channel, the row the keys
  are on, a count, a reaction, code, a mention, an avatar, the send button.
- **One card.** Sidebar, conversation and thread share one outline in the look's
  own hand (stitch, inlay, brush, seam...), with plain uprights between them.
- **Bold means something:** a name, a heading, an unread channel, `*bold*`. Italic
  is only ever `_italic_`.
- **Alignment is the design.** Every list row: sign, name, badge right. Every
  message: avatar, then words, all starting in one column.
- **No emoji in chrome.** Chrome uses single-width glyphs (4.3). Emoji appear in
  message text and reactions, where width is measured.

### 4.2 Themes

There are thirteen, and they are janem's: creme, marble, porcelain, sakura, matcha,
dusk, koi, tide, rain, aurora, lagoon, kintsugi, mango. A theme is a place rather
than a palette: its paper, inks, line and ornament, and a small living scene that
goes on in the empty parts of the window and softly behind the conversation.

`looks.rs`, `theme.rs`, `scenery/`, `motion.rs`, `backdrop.rs`, `icons.rs` and
`paint.rs` in `oblak-tui` are janem's modules. A look is changed in both or neither.

Nothing in the interface names a colour. A widget asks for a token:

| Token | Used for |
|---|---|
| `bg` | the paper, and words on anything solid |
| `border`, `border_focus` | the card, rules / the composer at rest, popups, thumbs |
| `accent_dim` | the accent at low weight, in the look's own palette. a theme file can set it; no widget asks for it yet |
| `text`, `text_strong` | message bodies / names, titles, unread, the draft |
| `muted`, `faint` | read channels, headings / times, hints, muted channels |
| `accent` | the open channel, where the keys are, us, thread links, send |
| `ok`, `warn`, `danger` | active / reconnecting / dnd, counts, the New line |
| `info`, `code` | links, channels, other people's mentions / code |

Rules:

- Every token reads on its paper at 4.5 to 1 or better, and every word on a ground
  of its own at 4.3 or better, in all thirteen. Tests hold both.
- Until one is kept, oblak opens in a different theme each time, as janem does.
- `F2` keeps the next one. `Ctrl+T` (or `C` outside the composer, or the mark on the
  rail) opens the list, which wears each theme as the cursor passes it: Enter keeps
  it, Esc puts the old one back. It stands to one side so the room can be seen.
- `F3` turns the scenery off and on.
- `theme.toml` in `%APPDATA%\oblak` holds `look`, `scenery`, `motion`, `fill`,
  `icons`, and a `[color]` section that can change any single token.
- An unread channel is bold. A count of mentions is a `danger` pill, turned inside
  out on the open row. Muted channels are `faint` and have no count.
- Senders' names are all `text_strong`. Who is who is the avatar's job: a four by
  four face made from the user id, in one of the look's eight hues.
- Colour never carries meaning alone.

### 4.3 Glyphs

Single width only. The allowed set for chrome:

```
● active      ○ away       ◌ dnd          ? unknown presence
# channel     ⌗ private    @ person       ⊞ group dm
★ starred     ⚑ pinned     ⌦ muted        ▸ collapsed    ▾ expanded
⊙ unread      • unread dot ⬤ mention dot  ⟳ syncing
✓ sent        ✓✓ read      ⚠ warning      ✕ failed
│ quote       ─ divider    ▌ focus edge   ⋯ more
↑ older       ↓ newer      ⏎ send         ⌫ delete
```

Box drawing for overlay frames: `┌ ┐ └ ┘ ─ │ ├ ┤`. The corners and lines are the look's own (4.2).

### 4.4 Spacing and rhythm

- Panes share one outline, with a plain upright between them.
- List rows are one line, no inner padding, starting at the pane's first column.
- Message rows: a four by two avatar, then the words from column 7. Grouped
  messages (same sender within 5 minutes) show no name and no avatar.
- One blank line between message groups, never between messages in a group.
- The composer is a box at the foot of the pane, with who is typing under it.

### 4.5 Time and dates

- The clock time beside the sender's name, `14:32`. The day is the divider's job.
- Day dividers: `Today`, `Yesterday`, `Tuesday, 23 December`.
- Everything in the machine's local timezone. Slack sends epoch seconds; the UI
  formats. Never trust a server-rendered time string.

### 4.6 Width and Unicode

- Every width decision goes through one function that knows East Asian width and
  combining marks. No `chars().count()` anywhere in layout code.
- Truncation is by display width with `…`, never mid-grapheme.
- CJK and emoji in a message body must not shift the timestamp column.

## 5. The frame

### 5.1 Regions

```
                     Jump to... in hackclub          ctrl k            * creme
  HA   +------------------+-----------------------------+------------------+
       | hackclub         | # general   topic   members | Thread  #general |
 Home  |------------------|-----------------------------|------------------|
       | v Starred        |                             |  root            |
  DMs  |   # general    1 |  messages                   |  --- 3 replies --|
       | v Channels       |                             |  replies         |
Activ. |   # help         |                             |                  |
       |                  | +-------------------------+ | +--------------+ |
 Theme |                  | | Message #general   send | | | Reply...     | |
  us   +------------------+-----------------------------+------------------+
 * hackclub  18 unread  <what just happened>                    keys that work
```

- **Top bar** (1 row): the jump field, which opens the switcher, and the theme's name.
- **Rail** (10 columns): the workspace, with a count on its corner when something
  waits in another one, then Home, DMs and Activity, which change
  what the sidebar lists: everything in its sections, only people, only what is
  unread. At its foot, the theme's mark and us.
- **Sidebar** (30): sections in Slack's order, each with its channels.
- **Main**: channel header, messages, composer.
- **Thread** (42% of what is left, 32 to 60 columns): opens on `t` or Enter.
- **Status line** (1 row): connection, unread, what just happened, and the keys
  that work where the keys are.

- **Rail, below Activity**: More, a menu of everything there is to do (`Ctrl+P`),
  and at the foot our own picture, which opens our status and profile.
- **Sidebar, above the sections**: Threads, Later and Scheduled.

Everything that can be clicked has a key.

### 5.2 What collapses, in order

At narrow widths the frame gives up things in this order, and never in another
order:

1. When fewer than 78 columns are left beside the sidebar (about 111 columns of
   window with the sidebar showing): the thread opens *over* the conversation, and
   closes back to it.
2. Below 100 columns: the sidebar is 22 columns and names truncate.
3. Below 80 columns: the sidebar is there only while the keys are in it (`Ctrl+B`),
   and it is 26 columns wide when it is.
4. Below 60 columns: the rail goes.
5. Below 14 rows: the top bar goes. Below 16 rows the composer loses its row of
   marks (`crates/oblak-tui/src/ui/write.rs`).

Below 32x10 the app draws one line: `oblak needs a bigger window`.

### 5.3 Focus

Three places the keys can be: the sidebar, the messages and the composer, where
they start. An open thread takes the composer with it, and has a draft of its own.

- `Ctrl+B` goes to the sidebar and back. `Tab` goes round.
- `Esc` or `up` in an empty composer goes to the messages; `Esc` there goes back.
- In the messages, `j`/`k` move a selection with a wash and a `▌` edge, which is
  what `t` acts on. Any other letter is somebody who has started to write, and goes
  in the composer.
- The composer's outline is `accent` while it has the keys.

### 5.4 Resizing

`Ctrl+Shift+←`/`→` resize the sidebar, `Ctrl+Shift+↑`/`↓` resize the thread pane,
in two-column steps, persisted. There is no mouse drag; a terminal mouse drag on
a divider is a source of bugs for no gain.

## 6. How state is announced, once

One vocabulary, used everywhere, so the user learns it once.

| State | Where it appears | Words | Built, 1 jan |
|---|---|---|---|
| connecting | status line left | `connecting to <team>…` | yes |
| live | status line left | `● <team>` in `ok` | yes |
| reconnecting | status line left + one toast | `⚠ reconnecting` then `back, catching up` | yes, without the toast |
| session expired | full-pane, not a toast | `session expired. press ↵ to sign in again.` | other words: the status line |
| rate limited | status line centre | `slack is rate limiting us, retrying in 12s` | other words: the status line |
| syncing a channel | channel header right | `⟳` | not built |
| loading older | top of message list | `↑ loading older…` then nothing | not built |
| no more history | top of message list, once | `start of channel` | not built |
| sending | message row, right | `✓` dim | yes |
| send failed | message row, right | `✕ failed, press Enter to retry` in `danger` | other words: Enter opens the card, it does not retry |
| someone typing | composer placeholder area | `alice is typing…` / `alice, bob and 2 others are typing…` | yes |
| offline | status line left | `⚠ no network` | other words: `not connected` |
| empty channel | message area centre | `nothing here yet. say something.` | yes |
| no results | results pane centre | `no results for "<query>"` | not built |
| not a member | message area centre | `you're not in this channel. press ↵ to join.` | other words: `you are not in that channel`, and joining asks first |

**State, 1 jan:** the last column is what the program does today. `not built` means the
state has no line of its own in the client. `other words` means it does, in the words
quoted, and those are the words to build from. Where a row is not built, the state is
either silent or lands in the status line.

Rules:

- A state is announced once per transition, not per frame. A status that persists
  is not re-printed.
- Anything that can be fixed by an action shows the action's key.
- Nothing is announced in a toast if it belongs in the status line, and nothing
  is announced twice in two places.

## 7. Overlays, dialogs, toasts

### 7.1 Overlay rules

- An overlay is a centred box, on the paper, outlined in the look's hand, one column of
  inner padding, never wider than 80% of the window and never taller than 80%.
- Only one overlay at a time. Opening another replaces it.
- `Esc` always closes. `Enter` activates the default action. `Tab` moves down the
  list.
- The area outside is veiled halfway to the paper, except behind the themes.
- A list overlay (switcher, search, picker) has a query line at the top, results
  below, and a footer with `↑↓ move · ⏎ choose · esc close`.

### 7.2 The overlay types

| Overlay | Opened by | Contents |
|---|---|---|
| Quick switcher | `Ctrl+K` | Channels and DMs, fuzzy, most recent first, unread marked |
| Search | `Ctrl+F` | Query line, filters, results by kind |
| Emoji picker | `:` in composer, `r` on a message | Recent, then by category, fuzzy by name |
| Reaction detail | `R` on a message | Who reacted with what, paged |
| Message actions | `⋯` or `Ctrl+Enter` on a message | The action list for that message |
| File picker | `Ctrl+O` in composer | Local paths, drag-and-drop paths, recent |
| Confirm | destructive actions | What will happen, `y` / `n` |
| Channel browser | `Ctrl+Shift+L` | All channels, paged, join on Enter |
| Person card | `Enter` on a name | Profile, status, DM button, presence |
| Settings | `Ctrl+,` | The settings list (10.15) |
| Help | `?` | Keymap, paged |

### 7.3 Confirmations

Only for things that cannot be undone or that other people will see:

- Deleting a message (others see it gone). The card asks `Delete this message for
  everybody?`, answered with `Enter` to do it or `Esc` to leave it.
- Leaving a channel. `Leave the channel?`, the same two answers.
- Deleting a draft. No confirmation; undo for 5 seconds instead. Not built, 1 jan:
  there is no undo, and no key throws a draft away either - `Ctrl+C` cancels an edit
  and otherwise only says how to quit.

Everything else is immediate and undoable by doing the opposite.

### 7.4 Toasts

One line, bottom right, over the status line, 3 seconds,
never more than one at a time.

**Not built, 1 jan:** there is no toast in `oblak-tui`. Results land in the status
line, which is the thing this section says they must not do. Used only for results that have no other home:
`copied link`, `saved to C:\Users\…\Downloads\x.png`, `reconnected`. Errors go in
the status line or the message row, not in a toast.

## 8. Keys

### 8.1 Priority

1. Overlay keys, when an overlay is open.
2. Composer keys, when the composer has focus.
3. Pane keys.
4. Global keys.

`Esc` always means "back one level": overlay -> close, thread -> close, sidebar
focus -> the composer, otherwise nothing. `q` never quits from a screen where it could be
typing; quitting is `Ctrl+Q` anywhere, at once: drafts are kept, so there is
nothing to confirm.

The keys as they are built. `F1` shows the same list, from `HELP` in
`crates/oblak-tui/src/keymap.rs`.

### 8.2 Global

```
Ctrl+K        jump to a channel or person
Ctrl+F        search messages
Ctrl+P        everything there is to do
F4            this channel: topic, members, pins
Ctrl+B        sidebar, and back
Alt+1 2 3     Home, DMs, Activity
Alt+↑ Alt+↓   next unread, either way
Alt+← Alt+→   back, and forward again
F5            fetch it all again, or start the sidecar again
F6            the next workspace
F2  Ctrl+T    next theme, the list of themes
F3            scenery on or off
F1            help
Ctrl+N        a new channel
Ctrl+Shift+G  the workspace's user groups
Ctrl+U  Ctrl+D  up or down one screen
Alt+M         mute, or unmute, this channel
Ctrl+Q        quit. Drafts are kept, so there is nothing to confirm
Esc           back
```

### 8.3 Sidebar

```
↑ ↓ / k j     move
Enter         open, or fold a section
m             mark it read
.             what can be done with it
```

### 8.4 Message list

```
j k  g G      down, up, first, last
t  Enter      open the thread
r  1-9        react, toggle one that is there
w             who reacted
e  d          edit, delete (asks first)
y  l          copy the text, the link
s  R          save for later, remind me
f  p          forward, pin
u             unread from here
o             open its links and files
.             all of these, in a menu
← →           the channel, the thread beside it
```

### 8.5 Composer

```
Enter                   send
Shift+Enter  Ctrl+J     new line
Alt+Enter               in a thread: reply, and to the channel too
@  #  :  /              people, channels, emoji, commands. Tab takes one
+:tada:                 react to the last message
Ctrl+O                  send a file
Ctrl+↑                  change what you said last
Ctrl+W  Ctrl+U          delete a word, a line
Ctrl+C                  cancel an edit; it never throws the draft away
Esc  ↑                  to the messages, the draft stays
```

### 8.6 Forbidden

- No key that only works with a mouse.
- No key that does something destructive without either a confirm or an undo.
- No key that changes meaning between the sidebar and the message list.

## 9. The performance contract

The numbers are the product. A screen that is right but slow is wrong. Each rule
names where it is enforced and how a test catches it.

### 9.1 Budgets

| Budget | Value | Enforced in | Test |
|---|---|---|---|
| UI idle RSS, one channel open | ≤ 40 MiB | process, measured | `perf_rss_idle` in CI on a fixed fixture |
| Whole app idle RSS | ≤ 70 MiB | both processes | `perf_rss_idle` |
| Key to paint | ≤ 16 ms at 200x60 | frame loop | `perf_frame_time`, 1000 frames, p99 |
| Channel switch, cached | ≤ 100 ms | `store::open_channel` | `perf_switch_cached` |
| Channel switch, cold | ≤ 400 ms to first paint | `store` + sidecar | `perf_switch_cold` |
| Messages held per channel | 200 default, 2000 hard cap | `store::window` | `test_window_cap_keeps_the_newest_and_drops_the_oldest` |
| Decoded image bytes | 48 pictures, flushed when full | `app.rs` | `pictures_are_bounded_by_a_count_and_a_flush` |
| Sidecar cached channels | 4 x 200 messages | sidecar | `TestCacheCap` (sidecar, `client_test.go`) |
| Event queue | 4096 frames, then coalesce/drop | `ipc::queue` | `TestQueueingNeverWaitsOnAStuckWriter`; **no test drives the queue to overflow** (2 jan) |
| History page | 50 default, 200 max | sidecar | `TestPageCap` (sidecar, `api_test.go`); `test_page_cap` was the old name |

**State on this branch, 1 jan:** almost every `perf_*` and `test_*` in the last column above
is a name to write, not a name that exists. The three that do exist are `test_frame_limit`,
`test_boot_commands`, and `pictures_are_bounded_by_a_count_and_a_flush`, which is the image
budget's and was written 1 jan. Three of the module paths in the third column are not paths in
this tree either: `store::window` was deleted (`docs/audits.md` 34), `imgcache` was never here
and pictures are bounded by a count in `app.rs` (38), and `ipc::queue` is
`crates/oblak/src/ipc.rs` (memory.md rule 6). The budgets themselves are still the budgets;
what is missing is the instrument that would say whether they hold.

**On this branch, 31 dec:** three rows above name things this tree does not have -
`imgcache` (the decoded-image budget), the sidecar's caches, and the notifier's
dedupe - and five of the test names in the table have no function here. The bounds
that do hold, with the line that holds each one, are in `docs/audits.md`.

### 9.2 The boundaries

1. **Render only the visible rows.** The message list is a virtual list: it asks
   the store for the rows in `[first_visible - 1, last_visible + 1]` and builds
   nothing else. There is no "format every message then draw some".
2. **Decode only visible images.** An image is decoded when its row enters the
   visible range and evicted when it leaves by more than one screen. Metadata
   (dimensions, mime, blurhash) may be held for the whole window; pixels may not.
3. **Never fetch to fill a list.** A list shows what it has and offers `load
   more`. Nothing prefetches the next page of anything.
4. **No polling loop.** While the scenery is on and the window is being looked at
   there is a frame every 33 ms. Unfocused, or with the scenery off, nothing is drawn
   until something happens. Other timers are: websocket ping (sidecar), reconnect backoff,
   typing expiry, and a 60 s unread refresh after a reconnect. A `sleep(100ms)`
   redraw loop is a bug. The list above is what is allowed: two waits are compiled
   today, both in `crates/oblak/src/ipc.rs`, and `crates/oblak/tests/timers.rs`
   fails on any other.
5. **Paint allocates per frame, not per message.** The frame buffer is reused;
   text is written into it. No `format!` inside the draw path for anything that
   repeats per row.
6. **The store is the only source of truth for the screen.** A redraw reads the
   store; it never asks the network. If data is missing, the row shows a skeleton
   and the store schedules a fetch.
7. **The sidecar's memory does not grow with the workspace.** Its caches are
   fixed-size maps with eviction, named in one struct, not scattered globals.

### 9.3 What a reviewer should check

- `rg "read_to_string|collect::<Vec" src/` in the message path: any whole-channel
  collect is a bug.
- `rg "sleep\(" `: every hit must be one of the two waits in `crates/oblak/src/ipc.rs` (`last_words`
and `Ipc::drop`). The rules allow up to five; two exist, and
`crates/oblak/tests/timers.rs` fails on any other.
- The frame loop must be the only caller of the paint functions.

## 10. The screens

Each screen gives layout, states, keys and data. Data names the protocol fields
and commands; nothing else may be read.

### 10.1 Boot, login, workspaces

**Layout**

```
                    oblak
                    ─────
        signing you in to hackclub
              ⟳ checking session

        or, with no session:

        add a workspace
        ───────────────
        ↵  sign in with a browser
        q  quit
```

After login, a workspace picker, because a person can be in several:

```
        workspaces found                    3
        ─────────────────────────────────────
        ▌ hackclub          aarav      ✓
          netic             aarav
          ysws              aarav
        ␣ toggle   ↵ add selected   esc cancel
```

**Waiting, 2 jan**: the picker above is not built and cannot be yet. `connect_all`, the command that
would bring several workspaces up, is answered only by the manager lineage (`runtime.go:2512`, `manager.connectAll`) and the
workspace runtime has no case for it, and the sidecar's login emits prose (`login{text}`) and nothing
else, so there is no `login{start}` and no `login{pick}` to open it. What exists is the sign-in card
(`cards.rs:1002`) and one saved workspace, which is what `docs/spec-audit.md` describes.

**States**

- `no session`: the two-line menu above.
- `signing in`: a line saying a browser window opened, and `esc cancel`. The
  sidecar opens the window; the UI never draws a login form and never sees a
  password.
- `validating`: `checking session…` per workspace, one line each.
- `expired`: `session expired. press ↵ to sign in again.` Not built as a pane, 1 jan: the status line
  says `session expired: <team>`, and the error line says `slack has ended this session.
  run oblak-sidecar login to sign in`. The full pane, with a key of its own, is not built.
- `dead`: `couldn't reach slack. r to retry.` with the last error in `muted`.
- `no workspaces`: after a login that found none, `no workspaces found. ↵ to try
  again.`

**Keys**: `↵` sign in / add selected, `␣` toggle, `Esc` cancel, `r` retry, `q`
quit.

**Data**: `login{text}` - a line of prose, and the only login event there is. `login{start}` and
`login{pick}` are not emitted anywhere; the browser window is the sidecar's business and the UI only
reports what the sidecar says, which today is what the browser flow printed. `SessionState` and
`Session` are right.

### 10.2 The shell: rail, sidebar, header

**Sidebar layout**, in Slack's order:

```
▌ H  hackclub                     ⚙
────────────────────────────────────
  Threads                       4
  Mentions                      3
  Drafts & sent
────────────────────────────────────
▾ Priority
    # pxl
    # general                    ⊙
    @ aarav mehta                •  2
▾ Channels
    # announcements
    # help
    ⌗ leadership
  ▸ More (12)
────────────────────────────────────
  Direct messages                +
    ● alice                      •  1
    ○ bob
    ⊞ design team
```

- A section header is `▾`/`▸` plus its name, `muted`; collapsed sections keep their
  unread total on the right.
- A channel row: one-column glyph, name, and on the right either a mention pill
  (`mention` on `badge_bg`) or a `•` for unreads with no mention, or `⌦` when
  muted.
- The open channel's row is solid `accent`, as in Slack.
- A DM row shows presence (`●` active, `○` away, `◌` dnd, `?` unknown) and the
  other person's display name.
- `More (12)` is a row, not a truncation: it opens the channel browser filtered to
  that section. Nothing is hidden silently.

**Header** (one line): `# general` in `text`, the topic in `muted` truncated, then
on the right: member count, `⚑ n` when pinned, `⊙ n` when unread mentions, `⋯`.
In a DM: presence glyph, name, status emoji and text. In a thread: `# general ›
thread` and a `✕` hint.

**States**

- `loading sidebar`: sections drawn from cache, a `⟳` in the header. Never a
  spinner over the whole pane.
- `no unreads`: no badges anywhere; the words "Threads/Mentions" keep their
  counts at 0 in `faint`.
- `offline`: badges freeze, a `⚠` appears in the status line; the sidebar does not
  empty.
- `channel not a member`: the row is `muted`, Enter offers join.
- `archived`: `⌦` and the name in `faint`; Enter opens read-only.

**Keys**: as 8.3.

**Data**: `sidebar{}` (sections, channels, counts), `channel_upsert`, `message_new`,
`directory{kind:"channels"|"users"}`. **Corrected 2 jan:** this line named `channels_page{section_id,
cursor}` and `conversation_open`, which are manager-only - the workspace runtime answers the whole
sidebar in one `sidebar` and keeps it current with `channel_upsert`.

### 10.3 The conversation

**Layout**

```
# general                                       48 members  ⚑ 2  ⊙ 3  ⋯
──────────────────────────────────────────────────────────────────────────
  Today
  ────────────────────────────────────────────────────────────────────
  ▌ A  alice  14:32
     morning all
     ↳ 4 replies  last reply 2h ago                    (thread summary row)
  ▌ B  bob  14:35
     the deploy is green :tada:
     ┌──────────────────────────────────────────────┐
     │ screenshot.png   1920x1080 · 412 KB          │
     └──────────────────────────────────────────────┘
     ❤ 3   🚀 2   +
  ▌ C  carol  14:36
     @aarav can you look at #pxl?
  ────────────────────────────────────────────────────────────────────
  ▌ Message #general
```

Rules that matter:

- **Grouping.** Same sender within 5 minutes: one header, following lines aligned
  under the body. A different day, a different sender, or more than 5 minutes
  starts a new group with name and time.
- **The gutter.** A four by two face made from the user id (4.2). No image avatars
  in the message list; those are a person-card thing (10.9). This is a deliberate
  memory and alignment decision.
- **Body.** Slack mrkdwn rendered: `*bold*`, `_italic_`, `~strike~`, `` `code` ``, fenced blocks with a `│` edge and a dim language
  label, `>` quotes with a `│` edge, links as `text (domain)` with the URL
  underneath in `muted` when it differs, `<@U123>` as `@name`, `<#C123|general>` as
  `#general`, emoji shortcodes as the emoji when the terminal width allows and as
  `:name:` otherwise.
- **Threads.** A message with replies shows a thread summary row under it: `↳ 4
  replies  last reply 2h ago`, `accent` when unread. Enter opens it.
- **Reactions.** One line under the body: each reaction as `emoji count`, ours in
  `accent`, others `muted`, then `+`.
- **Edits and deletes.** `(edited)` in `muted` after the time. A deleted message
  becomes `this message was deleted` in `faint` and stays in place.
- **System messages** (`X joined`, `X set the topic`): one centred line in `muted`,
  no gutter, no timestamp on the right.
- **Unread divider.** A `danger` rule ending in a `New` pill where the read cursor
  was. It does not move while the channel is open; it clears when the channel is
  closed or marked read.
- **Selection.** The selected message has a wash of `accent` with a `▌` `accent` edge in the
  gutter. Scrolling with the mouse wheel moves the view, not the selection.

**States**

- `cold open`: header and composer drawn immediately; the list shows the cached
  page if there is one, else `⟳ loading` in the middle for up to 400 ms, then
  the first page.
- `empty`: `nothing here yet. say something.`
- `not a member`: `you're not in this channel. press ↵ to join.` with the header
  still visible.
- `archived`: header says `archived`, composer is replaced by `this channel is
  archived.`
- `loading older`: `↑ loading older…` at the top; if it fails, `couldn't load
  older messages. r to retry.`
- `start of channel`: `start of channel` once, then nothing.
- `reconnecting`: a `warn` line above the composer: `⚠ reconnecting, messages may
  be behind`. The list keeps what it has.
- `stale`: after a reconnect the list jumps to the newest message, and the
  divider is recomputed. Scroll position is not preserved across a reconnect.
- `error`: `slack said: <code>. r to retry.` in `danger` above the composer.

**Keys**: as 8.4.

**Data**: `conversation_open{channel_id}`, `history{channel_id, before}`,
`HistoryPage`, `message_new`, `message_changed`, `message_deleted`,
`reactions_changed`, `read_state_changed`, `typing_start`, `Channel`, `Unread`.

### 10.4 Threads

**Layout**: a right pane, same row anatomy as the main list, with a header that
names the root and a composer at its foot.

```
  Thread  in  # general                                    ✕
  ────────────────────────────────────────────────────────────
  ▌ A  alice  14:32
     morning all
  ── 4 replies ────────────────────────────────────────────────
  ▌ B  bob  14:35
     @alice same
  ▌ C  carol  14:36
     shipping it now
  ────────────────────────────────────────────────────────────
  ▌ Reply…
```

- The root is always drawn at the top, even when scrolled down, in a washed
  band so it is never lost.
- Replies page upward like the main list; the same grouping rules apply.
- Following state: `following` / `not following` in the thread header, toggled
  with `f`. Threads you were mentioned in are followed by default, as in Slack.
- New replies while open append at the bottom if you are at the bottom; otherwise
  a `↓ 3 new replies` line appears above the composer and Enter jumps.

**States**: `no replies` shows only the root and `no replies yet` in `faint`.
`root deleted` shows the root as deleted and keeps replies. `closed` returns focus
to the main list with the root selected.

**Keys**: `t` or `Esc` close, `f` follow/unfollow, `j`/`k` move, `r` react, `e`
edit own, `⌫` delete own, `Enter` in composer sends to the thread.

**Data**: `thread{channel_id, root_ts}`, `ThreadPage`, `thread_upsert`,
`subscribe_thread`, `send{thread_ts}`, `TypingStart{thread_ts}`.

### 10.5 The composer

**Layout**

```
──────────────────────────────────────────────────────────────────────
  ▌ Message #general                                        :  @  #  ⏎
    ┌────────────────────────────────────────────────────────────────┐
    │ typing here                                                    │
    └────────────────────────────────────────────────────────────────┘
    0/4000        Ctrl+O attach · ⏎ send · ⇧⏎ newline
```

- One line tall until the text wraps, then grows to at most 8 lines, then
  scrolls internally with a `↑ 3 more lines` marker.
- A reply context line above, when replying: `↩ alice: morning all` with `Esc` to
  drop it.
- Attachment chips on their own line above the input: `screenshot.png 412 KB ✕`.
- The character count appears only past 3500 of Slack's 4000. Not built, 1 jan: the
composer has no count, and `Enter` does not refuse a long message.
- Formatting is Slack's own syntax typed directly: `*bold*`, `_italic_`,
  `` `code` ``, `>` quote, ```` ``` ```` blocks, `:emoji:`. Where Slack
  has a toolbar there is a row of the markers, each written in the style it makes.

**Completion**: typing `@`, `#` or `:` opens an inline completion list above the
composer (max 8 rows), filtered by what follows, `↑↓` to move, `Tab` or `Enter` to
accept, `Esc` to dismiss. Completion reads only users/channels/emoji already in
the store, and schedules a directory page when the filter has no match.

**States**

- `empty`: placeholder `Message #general`, `muted`.
- `draft restored`: the text is there and a `muted` line says `draft restored`.
- `sending`: the input clears at once, the message appears as pending in the list.
- `send failed`: the message row shows `✕ failed`, the text is put back in the
  composer if the composer is empty, and the status line says why.
- `rate limited`: the message stays pending with `queued, slack is rate limiting
  us`; it sends when the window clears.
- `too long`: the count turns `danger` and Enter refuses with a status line line.
- `uploading`: per-file progress `⇡ 42%` on the chip; cancel with `Esc` on the
  chip.
- `editing`: the composer replaces the target message in place, header says
  `Editing`, `Esc` cancels, `Enter` saves.
- `not a member / archived / read-only`: the composer is replaced by one line
  saying why, and the reason is a key: `↵ join to post`.

**Keys**: as 8.5. `Ctrl+J` also inserts a newline for terminals that swallow
`Shift+Enter`.

**Data**: `send{channel_id, text, thread_ts?, client_id}`, `edit`, `Draft` (store),
`directory{kind:"users"}`, `directory{kind:"channels"}`, `upload` for files (its own command, not a field
on `send`), emoji from the store's emoji table. **Corrected 2 jan:** `send_result` is manager-only - a
send is a command here, and its failure is that command's own `ok:false` - and
`upload_begin`/`upload_finish` exist nowhere.

### 10.6 The emoji picker

**Layout**: an overlay, 40 columns, 12 rows: a query line, then results as a grid
of 4 columns of `emoji  name`, then a footer with `↑↓ · ⏎ · esc`. Recent emoji
first, then the ones this workspace uses most, then categories by name search.

- Reaction mode (opened with `r`) and insertion mode (opened with `:`) share the
  same overlay; the header says `React` or `Insert`.
- Typing a name filters by substring across the emoji table already loaded;
  custom workspace emoji come from `emoji.list` and are marked `:name:` with a
  `⌗` glyph.
- Skin tones: `1`-`6` on a highlighted emoji pick a tone; the choice is
  remembered for the session.
- Reacting to a message that already has that reaction removes it.

**States**: `no match` -> `no emoji called "xyz"`. `custom emoji unavailable` ->
they simply are not listed, with no error.

**Data**: the store's emoji table (loaded once per session, cached), `react`,
`unreact`, `reactions_changed`.

### 10.7 Files, attachments, images

**Layout in a message**: an attachment card, 3 lines max:

```
  ┌──────────────────────────────────────────────┐
  │ ▤ screenshot.png          1920x1080 · 412 KB │
  │ [ image preview when the row is visible ]    │
  └──────────────────────────────────────────────┘
```

- Images: a preview block of the visible width and up to 10 rows, drawn with
  half-block glyphs when the terminal supports them, otherwise a grey block with
  the filename. Decoded only when visible, evicted when not (9.2).
- Files that are not images: one line, name, size, `⏎ open` which saves to disk
  and prints the path.
- `o` opens the first attachment; `Enter` on a card opens it.
- Saving is explicit. Nothing downloads because it scrolled past.

**Upload**: `Ctrl+O` opens a path picker (a text line with completion over the
filesystem, plus `recent` from the store). Paths can be pasted or typed. Multiple
files are allowed; each becomes a chip. Images pasted as a path are read and
uploaded as-is; no clipboard image capture in v1.

**States**: `remote` (no bytes), `downloading` (`⇣ 42%`), `saved` (`✓ path`),
`failed` (`✕ failed, ⏎ retry`), `too big` (Slack's own limit, said plainly),
`unsupported preview` (`no preview in a terminal`).

**Data**: `save_file{file_id, to_path}` and `upload`, which is one command and answers when it is done.
**Corrected 2 jan:** this line used to name `upload_begin`, `upload_finish` and `FileShared`, which
nothing emits - a shared file arrives as a `message_new` with `files` in it. The `downloading (42%)`
state above therefore cannot be drawn yet: no progress is reported, which is the `save_progress` gap in
`docs/manager-deletion.md` seen from this side.

### 10.8 Search

**Layout**: full-pane, replacing the message list, with the sidebar still there.

```
  search  deploy green                          messages ▾   in:anywhere
  ─────────────────────────────────────────────────────────────────────
  # general                                          alice · 2h ago
  the deploy is green, shipping it
  # pxl                                              bob · yesterday
  …deploy green… rollback done
  ─────────────────────────────────────────────────────────────────────
  12 results · ⏎ open · ↑↓ move · tab filters · esc close
```

- Kinds: `messages`, `files`, `people`, `channels`. `Tab` cycles; the header says
  which.
- Filters are typed into the query as Slack syntax (`in:#general`, `from:@alice`,
  `before:2026-12-01`) and shown as chips under the query line when recognised.
- Results are server-side, 40 at a time (the sidecar asks Slack for `count: 40`), loaded on `↓` past the last row.
  The query is not re-run on every keystroke: it runs on `Enter`, and a change to
  the query after results clears them.
- `Enter` opens the result in place (channel + message selected), and `Esc`
  returns to where you were, not to the top.

**States**: `idle` (`type to search`), `searching` (`⟳` in the header, results
from the previous query dimmed), `no results`, `rate limited` (status line),
`error` (`slack said: <code>`).

**Data**: `search{query, kind, cursor}`, results as `Message` plus its channel.

### 10.9 People, profiles, presence

**Person card**, an overlay on `Enter` over a name or in a DM header:

```
  ┌────────────────────────────────────────┐
  │  ▌ A  Alice Chen                       │
  │       she/her · Design                 │
  │       ● active · 🌴 On holiday         │
  │       alice@example.com                │
  │       local 14:32                      │
  │  ────────────────────────────────────  │
  │  ⏎ message   @ mention   esc close     │
  └────────────────────────────────────────┘
```

- Fields come from `person{user_id}`. A field the workspace does not expose is
  absent, not blank.
- Presence: `●` active, `○` away, `◌` do not disturb, `?` unknown.
- `Enter` opens (or creates) the DM; `@` inserts a mention into the composer.

**Data**: `person{user_id}`, `User`, `user_upsert`, `presence_changed`,
`conversations.open`.

### 10.10 DMs and group DMs

- DMs live in the sidebar's Direct messages section, ordered by recency, presence
  on the left, mention badge on the right.
- A group DM row uses `⊞` and the names, truncated with `+2`.
- Opening a DM with no history shows `this is the start of your conversation with
  alice` and the composer.
- Starting a new DM: `+` on the DM section header, or the quick switcher with a
  name that is not a channel, opens a people picker; Enter opens the DM via
  `conversations.open`.
- Group DM creation: select several people in the picker, `Ctrl+G` to create.
- A DM with yourself (Slack's "notes to self") behaves like a channel.

**States**: `closed DM` (not in the sidebar) is still openable from a search
result or a permalink; the header says `not in your sidebar` and `m` adds it.
`user deactivated` shows the name struck through in the header and blocks sending.

**Data**: `Channel{kind:"dm"|"group_dm"}`, `conversations.open`, `directory`.

### 10.11 Activity: threads, mentions, unreads

`Ctrl+Shift+A` (or the sidebar rows) opens the Activity view: one list, three
filters.

```
  Activity        threads 3 · mentions 2 · unreads 14        [all ▾]
  ────────────────────────────────────────────────────────────────────
  ⊙ # general   alice mentioned you                       2h
      "@aarav can you look at #pxl?"
  ⊙ thread in #pxl   bob replied                          4h
      "rollback done, all green"
```

- Rows are the same for all three filters; the filter changes what is included.
- `Enter` opens the message in its channel with the thread open when it is a
  reply. `m` marks that one read.
- Unreads are per channel, collapsed to one row per channel with a count, and
  expand with `→` into the messages since the read cursor (loaded on demand, not
  fetched up front).
- A `Mark all read` action exists behind a confirm. **Waiting, 2 jan:** nothing sends
  `mark_all_read` - not the loop, not the outbox - so the control is not drawn. The command is in the
  sidecar (`commands.go:61`) and the appendix lists it against this screen.

**Data**: `client.counts` via the sidecar's `sidebar{}`/`Unread`, `search` for
mentions, `thread_upsert` for followed threads, `mark_read`.

### 10.12 Message actions

`⋯` or `Ctrl+Enter` on the selected message opens a compact list next to it:

```
  ┌──────────────────────────┐
  │  r  react                │
  │  t  reply in thread      │
  │  y  copy text            │
  │  l  copy link            │
  │  p  pin                  │
  │  e  edit                 │  own only
  │  ⌫  delete               │  own only, confirm
  │  ⋯  more                 │
  └──────────────────────────┘
```

- Only actions the session can actually perform are listed. A message from
  another user has no edit or delete row; an archived channel has no pin row.
- Reacting uses the picker (10.6). Editing reuses the composer in place (10.5).
- Deleting shows the confirm from 7.3 and then a tombstone row.
- Pinning is a toggle with a toast: `pinned` / `unpinned`.
- Copying puts the text on the clipboard through the terminal's OSC 52 sequence,
  with a fallback to a `--copy-command` in config.

**States**: `action failed` -> status line `slack said: <code>`; the row is
unchanged. `edit window closed` -> `slack won't accept edits after a while; this
one is too old`, and the composer closes with the text preserved as a draft.

### 10.13 Presence and typing

**Presence**

- Shown on DM rows and in the DM header. Not shown next to message senders; Slack
  itself only shows it in the DM list and profiles, and a column of dots in a
  channel is noise.
- `presence_changed` updates the row in place. **Corrected 2 jan:** nothing fetches presence. No path
  sends the `presence` command, so a DM row shows a dot when Slack pushes one and nothing when it does
  not. Fetching it for the DMs in the visible range, and never for the whole workspace, is what this
  section asks for and what no code does yet.
- Own presence is settable in settings (`active` / `away`) and through
  `set_presence`; the status line shows `◌ dnd` when a snooze is active.

**Typing**

- A `typing_start` for the open channel replaces the composer's help line:
  `alice is typing…`, `alice and bob are typing…`, `alice, bob and 2 others are
  typing…`. It clears on `expires_at` or when a message from that person arrives.
- Typing in a thread shows only in that thread pane.
- We send `typing{start}` on the first keystroke after 1 s of no input, at most once
  every 4 s (`main.rs:1852-1866`). **Corrected 2 jan:** there is no `typing{stop}`. The client asks for
  one shape and `workspace.typing` (`commands.go:958`) sends one frame; Slack expires typing by itself,
  so the screen is right and this sentence was describing a frame nothing sends. The thread is not
  carried either: `thread_ts` is sent by the client and dropped by the handler, so typing in a thread
  shows in the channel. **Waiting:** that two-line fix in the handler.
- Typing indicators are never shown for the sidebar, only for what is open.

**Data**: `typing_start`, `typing`, `presence_changed`, `set_presence`,
`User.presence`.

### 10.14 Notifications

A terminal cannot draw a desktop banner, so notification means three things, each
opt-in:

1. **Bell.** `\a` on a mention or DM while the window is not focused. Off by
   default in config, on for mentions.
2. **Title.** The window title becomes `(3) oblak · #general` with the unread
   mention count; the terminal or tab shows it. Always on.
3. **In-app toast** on the status line for a mention in another channel:
   `alice mentioned you in #general`. One line, 3 seconds, click-free; `Ctrl+G`
   jumps to it.

Rules:

- Never notify for the channel that is open and focused.
- Never notify for your own messages, edits, or reactions.
- Honour Slack's own DND and per-channel mute: `m` on a channel mutes it, and a
  muted channel produces no bell, no title change and no toast.
- Keywords: Slack's own list, written with `set_keywords`, matched by Slack rather than here. It is
  not a local config list; a second copy on this device would disagree with the one that decides.

**Settings that affect it** live in 10.15: bell on/off, notify on `mentions |
dms | all | nothing`, keywords, quiet hours.

**Data**: `notify` (a channel's level, through `users.prefs.setNotifications`) and `snooze`
(`minutes: 0` turns it off), `Unread`, `Channel.muted`. **Corrected 2 jan:** this line used to name
`notify_settings_get`/`notify_settings_set` and `unsnooze`, which are manager methods the workspace
runtime does not answer - a client asking gets `unknown_cmd`.

### 10.15 Settings

`Ctrl+,`. One list, no tabs, grouped, each row a value you can change with
`←`/`→` or `Enter`. Every setting says what it costs.

```
  Settings                                        esc close
  ────────────────────────────────────────────────────────────
  account
    presence                    ● active        ← →
    status                      🌴 On holiday
    do not disturb              off             ⏎
  notifications
    notify me                   mentions        ← →
    bell                        on              ← →
    keywords                    (none)          ⏎
    quiet hours                 off             ⏎
  appearance
    theme                       creme           ⏎
    density                     comfortable     ← →
    show presence in sidebar    on              ← →
    timestamps                  auto            ← →
  reading
    history per channel         200             ← →
    thread pane width           45%             ← →
    collapse long messages      after 12 lines  ← →
  files
    save to                     %USERPROFILE%\Downloads
    image previews              on              ← →
    image cache budget          32 MiB          ← →
  session
    workspaces                  3               ⏎ manage
    sign out                    hackclub        ⏎
    diagnostics                 ⏎
  about
    oblak 0.1.0 · protocol 1 · sidecar 0.1.0
```

- Every value is persisted in `ui_state` except the account ones, which go to
  Slack (`set_presence`, `set_status`, `snooze`, `prefs_set`).
- `theme` opens the list of themes (4.2).
- Changing `history per channel` or `image cache budget` takes effect
  immediately, and the store trims to the new bound without a restart.
- `sign out` removes that workspace's session record and asks the sidecar to
  forget it; it does not touch the store, and the UI says the history stays.
- `manage workspaces` opens the login flow again (10.1) for adding, not a fake
  list.

**Data**: `dnd`, `presence`, `set_status`, `set_presence`, `snooze`, `logout`, `diagnostics`
(waiting), local `ui_state` for the rest. **Corrected 2 jan:** `prefs_get` is manager-only and
`prefs_set` exists nowhere; the account rows come from the commands named here and the appearance and
reading rows are local.

### 10.16 Diagnostics and help

- **Diagnostics** (from settings, or `Ctrl+Shift+D`): sidecar version, protocol
  version, session state, websocket state, last 20 errors with codes, current RSS
  of both processes, event queue depth, image cache bytes, store row counts. Read
  only, copyable with `y`. This is the screen that answers "why is it slow"
  without a debugger. **Waiting, 2 jan:** the key returns `Action::Diagnostics` and the arm is empty,
  because the workspace's `diagnostics` answers a thinner shape than this list asks for
  (`main.rs:1219-1227`). The pane is not drawn until one of the two moves.
- **Help** (`?`): the keymap in the same groups as section 8, paged, searchable
  with `/`. One page of "what oblak cannot do" pointing at 3.2, so the answer is
  in the product, not in a conversation.

## 11. Build order

The state of each is in [roadmap.md](roadmap.md). Section 10 is what was planned: where
it and the program differ, sections 5 and 8 and the `F1` list are what was built.

Ordered so that each tier is usable on its own. Do not start a tier before the one
before it runs.

### Tier 0: a client he can actually use

1. Sidecar: session load, `auth.test`, `client.counts`, `conversations.list`,
   `conversations.history`, websocket connect, `message` events.
2. Store: channels, users, messages, windowing, drafts, `ui_state`.
3. UI: the frame (5.1), sidebar (10.2), conversation (10.3), composer text-only
   send (10.5), status line, reconnect.
4. Login (10.1) with the browser window.

Exit test: open oblak on his laptop, read three channels, send a message, see a
reply arrive live, kill the sidecar and watch it recover.

### Tier 1: it stops being a viewer

5. Threads (10.4), reactions (10.6, 10.12), edits and deletes, message actions.
6. Search (10.8), quick switcher, channel browser.
7. Files: download, save, upload, image previews with the budget.
8. Read state, unread divider, Activity (10.11).

### Tier 2: the social surfaces

9. Person cards and profiles (10.9), DMs and group DMs (10.10).
10. Presence and typing (10.13), notifications (10.14).
11. Settings (10.15), diagnostics (10.16).
12. Drafts, including Slack's cloud drafts where the workspace has them.

### Tier 3: the long tail

13. Pins, bookmarks, channel join/leave/create, user groups.
14. Slack mrkdwn completeness, custom emoji, link unfurls as text.
15. Multi-workspace polish, per-workspace store partitioning, memory tuning to
    the 9.1 numbers.

### How each screen is verified

- A screen is done when a test drives the real UI against a recorded fixture (the
  sidecar replaced by a fake that replays protocol lines) and asserts the exact
  frame at 80x24, 120x40 and 200x60.
- Memory and timing are measured, not estimated: `perf_rss_idle` and
  `perf_frame_time` are meant to run on the fixture, and the numbers are meant to be printed in
  the commit message. On this branch neither exists, so nothing in this document is measured yet -
  see the note under the budget table.
- Nothing is called working because it builds.

## 12. Appendix

### 12.1 Where each field comes from

| UI field | Source |
|---|---|
| sidebar sections and order | `users.channelSections.list` |
| unread and mention counts | `client.counts` |
| channel list and names | `client.userBoot` + `conversations.list` pages |
| messages | `conversations.history` / `conversations.replies` |
| a user's name and avatar | `users.info` / `users.list` pages |
| presence | websocket `presence_change`, `users.getPresence` on demand |
| typing | websocket `user_typing` |
| reactions | message payload, `reactions.get` on demand |
| pins | `pins.list` |
| bookmarks | `bookmarks.list` |
| drafts | `drafts.list` where available, else local |
| read cursor | `client.counts.last_read`, `conversations.mark` to write |
| search | `search.messages` / `search.files` |
| files | message payload `files`, `files.info` on demand |
| prefs | `users.prefs.get` |

### 12.2 Open questions for whoever builds the sidecar

These are real unknowns. Each has a fallback so the UI can be built now.

1. Does this workspace's web session expose `drafts.list`? Fallback: local drafts,
   labelled `on this device`.
2. Which `start_args` keys are needed for typing and presence today? Fallback:
   send the full set from backend.md section 4.
3. Does `search.messages` work with an `xoxc` token on every plan? Fallback: the
   search screen reports `search isn't available on this workspace` and points at
   the channel browser.
4. Enterprise Grid base URL and `gateway_server` value per workspace. Fallback:
   `auth.test.url`, and `-1` if the team id does not resolve.
5. Does the socket deliver `message_changed` for edits by other users, or must we
   refetch? Fallback: refetch the page on a `message` subtype we do not know.

### 12.3 Out of scope for v1

Huddles, calls, Slack AI, Workflow Builder, app modals and buttons, admin and
compliance, Slack Connect invitations, canvas editing beyond reading, lists,
and mobile push. Each is either service-bound or outside a terminal; none gets a fake screen.

Scheduled messages and reminders are **in** v1, not out of it: the client asks `schedule`, `scheduled`,
`remind`, `reminders`, `unschedule` and `finish_reminder`, and the sidecar answers all six. This list
said otherwise until 2 jan, which is the sort of thing a builder reads once and believes.

### 12.4 One page, for the impatient

Two processes: a Go sidecar that holds the Slack web session, and a Rust UI that
owns the store, the cache and the screen. They speak NDJSON. The UI never touches
the network.

The screen is a rail, a sidebar, a message list, a composer and an optional thread
pane, in Slack's shape and one of janem's thirteen themes. Keyboard-first, `Ctrl+K` to go anywhere, `Enter` to
send, `Esc` to go back, `t` for threads, `r` to react.

Everything on screen comes from a bounded store: 200 messages per channel, one
page at a time, images decoded only when visible and capped at 32 MiB. Idle under
40 MiB for the UI, under 70 MiB for both.

Slack is reached the only way a real client can be: the web session's token and
cookie, its private endpoints, and its websocket. That is not supported by Slack
and can break; every Slack-shaped detail lives in the sidecar behind one
interface so a break is one file.

Nothing is called working because it builds. A screen is done when a frame at
80x24, 120x40 and 200x60 matches this document, and the memory and timing numbers
are measured.

## commands and the surface that asks for them

**Names in this document are the wire names exactly.** An event is `message_new`, not `MessageNew`; a
command is `save_file`, not `SaveFile`. The capitalised words that remain - `Channel`, `Message`, `User`,
`Unread`, `HistoryPage` - are the shapes of a reply, not names on the pipe. This paragraph exists because
the document used to name events in one vocabulary and the sidecar in another, with no table between
them, which left a builder to invent the mapping. Decided 2 jan: the spec describes what crosses the
pipe, so it uses the pipe's spelling.
One row per command the sidecar answers, with the files in the TUI that ask for it, read out of the sources rather than remembered. The test beside this page fails when a command has no row, because a spec that falls behind the surface is a page nobody can trust.

| Command | Asked by |
|---|---|
| `activity` | cards.rs, main.rs, ui.rs |
| `add_bookmark` | cards.rs |
| `archive` | cards.rs, complete.rs, main.rs |
| `bookmarks` | app.rs, apply.rs, cards.rs, keymap.rs, main.rs |
| `channel_info` | main.rs |
| `close_dm` | cards.rs |
| `commands` | complete.rs |
| `connect` | cards.rs, main.rs |
| `create` | cards.rs, complete.rs, imgcache.rs, main.rs, preview.rs |
| `create_section` | cards.rs |
| `delete` | app.rs, cards.rs, main.rs |
| `delete_draft` | cloud.rs, main.rs |
| `delete_section` | cards.rs |
| `diagnostics` | app.rs, keymap.rs, ui.rs |
| `directory` | cards.rs, complete.rs, main.rs |
| `dnd` | app.rs, apply.rs, complete.rs |
| `draft` | waiting on a screen: the drafts card opening one draft by id, which nothing draws yet |
| `drafts` | apply.rs, cloud.rs, complete.rs, kept.rs, keymap.rs, main.rs, ui.rs |
| `edit` | app.rs, complete.rs, main.rs |
| `edit_draft` | cloud.rs |
| `emoji` | apply.rs, cards.rs, complete.rs, look.rs, main.rs, ui.rs |
| `files` | app.rs, apply.rs, cards.rs, keymap.rs, main.rs, ui.rs |
| `finish_reminder` | cards.rs |
| `forward` | cards.rs |
| `hello` | apply.rs, boot.rs, ipc.rs, keymap.rs, main.rs, sidecar.rs, text.rs, ui.rs |
| `history` | commands.rs, ipc.rs, lib.rs, main.rs |
| `invite` | cards.rs, complete.rs, main.rs |
| `join` | cards.rs, complete.rs, main.rs |
| `kick` | cards.rs, complete.rs, main.rs |
| `leave` | cards.rs, complete.rs, main.rs |
| `login` | cards.rs, ui.rs |
| `login_cancel` | waiting on a screen: a sign-in card that can be cancelled while Slack is waiting |
| `logout` | cards.rs, main.rs |
| `mark_all_read` | waiting on a screen: a settings or activity control that marks every unread channel |
| `mark_read` | main.rs |
| `mark_thread` | waiting on a screen: a follow control in the thread pane |
| `mark_unread` | cards.rs |
| `move` | app.rs, cards.rs |
| `mute` | cards.rs, complete.rs |
| `notify` | app.rs, apply.rs, cards.rs, complete.rs, keymap.rs |
| `open_dm` | cards.rs, complete.rs, main.rs |
| `permalink` | apply.rs, cards.rs, keymap.rs, main.rs |
| `person` | cards.rs, main.rs, ui.rs |
| `pin` | app.rs, cards.rs, main.rs |
| `pins` | apply.rs, cards.rs, keymap.rs, main.rs, ui.rs |
| `presence` | app.rs, apply.rs, ui.rs |
| `react` | app.rs, cards.rs, complete.rs, keymap.rs, main.rs, ui.rs |
| `reactions` | apply.rs, keymap.rs, main.rs, ui.rs |
| `remind` | cards.rs, complete.rs |
| `reminders` | cards.rs |
| `remove_bookmark` | cards.rs |
| `rename` | cards.rs, complete.rs, main.rs |
| `save` | cards.rs, ui_state.rs |
| `save_draft` | cloud.rs, main.rs |
| `save_file` | cards.rs, main.rs |
| `saved` | cards.rs |
| `schedule` | cards.rs, complete.rs |
| `scheduled` | cards.rs |
| `search` | app.rs, cards.rs, complete.rs, keymap.rs, main.rs, ui.rs |
| `send` | app.rs, commands.rs, complete.rs, kept.rs, main.rs, tests.rs, ui.rs |
| `session` | app.rs, apply.rs, boot.rs, lib.rs, main.rs |
| `set_keywords` | cards.rs |
| `set_presence` | cards.rs, complete.rs, main.rs |
| `set_profile` | cards.rs |
| `set_purpose` | cards.rs |
| `set_status` | cards.rs, main.rs |
| `set_topic` | cards.rs, complete.rs, main.rs |
| `sidebar` | app.rs, ipc.rs, lib.rs, main.rs |
| `slash` | complete.rs, look.rs |
| `snooze` | apply.rs, cards.rs, complete.rs, main.rs |
| `star` | cards.rs, complete.rs |
| `statuses` | waiting on a screen: the people card, which lists who is around with the status this session already holds |
| `subscribe_thread` | cards.rs, main.rs |
| `thread` | app.rs, look.rs, main.rs |
| `threads` | app.rs, apply.rs, cards.rs, keymap.rs |
| `thumb` | main.rs, tests.rs |
| `typing` | complete.rs, main.rs |
| `unpin` | cards.rs, main.rs |
| `unreact` | cards.rs, main.rs, ui.rs |
| `unsave` | cards.rs |
| `unschedule` | cards.rs |
| `upload` | cards.rs, complete.rs, main.rs |
| `usergroups` | apply.rs, complete.rs, main.rs |
Five of the eighty-three are asked by nothing yet, and all five are kept: they are surfaces that have not been drawn rather than commands that should not exist. ``draft`` wants a drafts card that opens one; ``login_cancel`` wants a sign-in card that can be cancelled; ``mark_all_read`` wants a control that marks every unread channel; ``mark_thread`` wants a follow control in the thread pane; ``statuses`` wants the people card to say who is around. Each row in the table above says which screen it is waiting for, so the work is visible as work rather than sitting in a list of things nothing uses.False## three things a builder has to know about commands

1. **An ask goes out verbatim and nothing checks it.** A card or a key pushes to `app.outbox` and the
   loop sends it unchanged (`main.rs:349-356`). A payload has to be complete at the moment it is
   pushed, and `save_file` was not: the card sent a file id and the sidecar refused it for want of a
   destination, while the key built one. Both faults of that shape found on 2 jan are in
   `docs/outbox-payloads.md`.
2. **`team_id` is ignored by the workspace runtime.** No handler reads it, and almost no ask sends it.
   A command works without it because the handler is a method on the open workspace - not because the
   field is optional.
3. **A row in the appendix is not a reachable surface.** Five commands have no screen, and two more -
   `mark_all_read` and `diagnostics` - have a screen described in section 10 that is not drawn. The
   appendix says which commands are unasked; the marks above say which promises are waiting.

The visual and numeric claims in sections 4, 5, 7 and 9, and every frame sketch in section 10, need a
drawn frame to be evidence rather than intent. None has been drawn since the merge. The koi-mode
screenshot in the 04:00 window is the first one, and it does double duty: it shows the client and it
is what makes these sections checkable.

## 39. the name sweep, 2 january

Every path and every backticked symbol in this file was checked against the branch it sits on, by
searching the tree for the exact name. The count is 24 path-shaped tokens and 227 symbol-shaped ones.
This section is the result, so that a builder reading the document cold knows which sentences have
been stood behind and which have not.

### paths: all 24 exist

All 24 path tokens are real files, and `theme.toml` is the one that looked absent: it is not in the
repository because it is **created at runtime**, in `%APPDATA%\oblak` beside `ui_state.json`.
`theme::default_path` builds it (`theme.rs:447`) and the writer is at 536, so the line at 148 is
right and this section was wrong about it - a file the app writes is never in the tree, which is the
same shape as the line-reference mistake below. Line 1085 is not a contradiction: `ui_state` keeps
which look was chosen (`app.rs:2971`), and `theme.toml` holds the colours that look may change.

### symbols: 22 appear nowhere in the source

- **line references, checked one at a time** - a line reference is never a literal in the source,
  so the sweep counted all four as absent, which was wrong. What each holds today:
  `commands.go:958` is `func (w *workspace) typing` exactly as the sentence says; `commands.go:56`
  is the read-marking entries of the command map and `mark_all_read` is at 61, five lines below;
  `runtime.go:2515` sits inside the comment over `manager.connectAll` at 2512; and `cards.rs:744`
  is the `Do::Draft` arm, while the sign-in row the sentence means is at `cards.rs:1002`. The three
  that were off are repointed in the text above. Two were within a few lines and one was a different
  card entirely - which is why a line reference is worth less than a function name.
- **names that appear only inside a correction** - `notify_settings_set`, `prefs_set`, `upload_finish`,
  `FileShared`. None is in the sidecar's command map, and each is named in this file only by a
  sentence that says so: line 1044 ("manager methods the workspace runtime does not answer"), 1096,
  799, 851. This section's first version listed them as commands a builder would send, which was
  wrong: the corrections were already written on 2 Jan, and the sweep was matching tokens without
  reading the sentence around them - the same loose-check mistake it exists to catch.
- **a test name that describes a mechanism this branch does not use** -
  `pictures_are_bounded_by_a_count_and_a_flush`. The picture cache here is `imgcache.rs`, a byte
  budget with least-recently-used eviction, and its tests are `test_image_budget` and
  `test_cache_cap`. The name is a leftover from the count-and-flush design and the sentence around
  it should be read against `imgcache.rs`, not against that name.
- **wire fields that are real, with the tag to prove it** - `auth.test.url` (`sidecar/api.go:230`,
  `URL string \`json:"url"\``, and `apiBaseFrom` at 240 is the thing that reads it); `Channel.muted`
  (`commands.go:189`, `runtime.go:108`); `User.presence` (`commands.go:764`, `runtime.go:109`);
  `client.counts.last_read` (`wire.go:186` and 450, `LastRead string \`json:"last_read"\``).
  `workspace.typing` is real as a command - it is in the map and has a handler at the line
  the sentence gives (`commands.go:958`).
- **`last_words` and `Ipc::drop` are both gone, and the waits have other names.** Line 505 says every
  `sleep(` hit must be one of those two in `crates/oblak/src/ipc.rs`. No function called `last_words`
  exists, there is no `impl Drop for Ipc` anywhere in the crate, and the file does not call `sleep(`
  at all: it waits with `recv_timeout`, at 341 (inside a two-second loop in a test) and 555 (the read
  a caller blocks on). So the reviewer check the sentence describes has nothing to count, and what
  enforces the rule is `test_no_timers` in `crates/oblak/tests/timers.rs`. The sentence should name
  `recv_timeout` and that test.
- **`validating` has no string in the tree.** Line 556 says the word is "`checking session.` per
  workspace, one line each"; that string does not appear in the source. What exists is the session
  state itself (`SessionState`, drawn as `reconnecting` at `ui.rs:5714`), so the line describes a
  status line nobody has written. It is a plan, and the sentence does not say so.
- **`reconnected` is `reconnecting`, and it is a state, not a toast.** Line 350 offers `reconnected`
  as an example toast. The word in the code is `reconnecting` (`lib.rs:95`, `ui.rs:5714`) and it is
  the session state in the header, not a message that appears when a reconnect succeeds. If a toast
  on recovery is wanted, it is a plan; the example should say so.
- **`badge_bg` is `Token::MentionBg`.** Line 602 tints the mention count with a token by that name;
  the theme has no `badge_bg`. The mention pill is drawn as `theme.bold(Token::Accent).bg(theme.paper())`
  (`side.rs:162`) and the token for a row that mentions you is `Token::MentionBg` (`theme.rs:58`),
  whose theme-file name is `mention_bg`. Two names for one job is how a theme file ends up with a
  colour nobody can set.
- `downloading` is the one that was already qualified here: line 852 says the state cannot be drawn
  yet, because nothing reports progress.

### what this section does not say

It does not say the document is right. It says which names are in the tree and which are not - and
it counts names, not sentences, which is why the first version of it got four of them wrong.
A description can use every correct name and still describe behaviour the code does not have - that is
the fault section 38 of `audits.md` records, and the only defence against it is reading the code the
sentence points at, which is a longer pass than this one.