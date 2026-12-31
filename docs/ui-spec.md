# oblak - Slack in the terminal: UI specification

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
- **Slack-shaped, not Slack-pixel-perfect.** The layout, the ordering, the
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
| **Workflow Builder, app modals, shortcuts** | No verified contract for invoking or answering an app from a web session. A button that does nothing is worse than no button. | App messages render their text and files, and a message whose blocks are interactive draws one dim line under the row: `app buttons can't be pressed from oblak` (review-log 393). The sidecar counts the interactive blocks and does not ship them, so nothing here draws a button that cannot be pressed. What is still not built is answering one: pressing `⏎` on such a message does what it does on any other. |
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

A character grid. No gradients, no shadows, no images in chrome. Corners are square, except
that a look draws its boxes with its own line (4.3). The design comes from alignment, spacing, colour weight and one accent
per job.

- **Slack's dark palette, not a new one.** He knows Slack's colours; matching
  them is one less thing to learn.
- **Two weights of text.** Normal and dim. No italics anywhere (terminals
  disagree about them). Bold is allowed for one thing only: an unread channel
  name.
- **Borders only for overlays.** Panes are separated by a one-column gutter of
  the ground colour. A box means "this is modal".
- **Alignment is the design.** Every list row has the same column plan: name
  left, badge right. Every message row: gutter, body, timestamp right.
- **No emoji in chrome.** Emoji are double width and break alignment. Chrome
  uses single-width glyphs (4.3). Emoji appear inside message text, reactions and
  the picker, where width is measured with a real East Asian width table.

### 4.2 Palette

Truecolor, with a 256-colour fallback. Colours are Slack's own brand and dark
theme values so the client feels like Slack, not like a generic TUI.

| Token | Hex | 256 | Used for |
|---|---|---|---|
| `ground` | `#1a1d21` | 234 | Window background, gutters, rail |
| `panel` | `#222529` | 235 | Sidebar, message pane and overlay background |
| `raised` | `#2c2d30` | 236 | Selected row |
| `line` | `#35373b` | 237 | Overlay borders, dividers |
| `text` | `#d1d2d3` | 252 | Primary text |
| `dim` | `#9b9c9e` | 246 | Timestamps, metadata, secondary |
| `faint` | `#6b6d70` | 241 | Placeholders, disabled |
| `accent` | `#36c5f0` | 81 | Where the keys go: the cursor's `▌`, the focused pane's edge, the mark of the line being typed on |
| `mention` | `#e01e5a` | 197 | Mention badges, unread DM badge |
| `ok` | `#2eb67d` | 78 | Connected, sent, presence active |
| `warn` | `#ecb22e` | 214 | Reconnecting, rate limited |
| `danger` | `#e01e5a` | 197 | Errors, destructive confirmation |
| `badge_bg` | `#cd2553` | 161 | Unread count pill background |
| `badge_fg` | `#ffffff` | 231 | Text on a pill |

Where the code differs from that table, checked against `palette.rs` (review-log 165):

- The table is the dark theme. There is a light theme too (`slack light`), with Slack's own
  light greys, and it is a setting; the tokens are the same twelve names.
- `badge_bg` and `badge_fg` are not tokens. A badge is drawn from `mention` and `text`,
  which is why the table has fourteen rows and the palette has twelve.
- The 256-colour fallback is built (review-log 381): `palette::set_depth` picks a depth at
  start-up from `OBLAK_COLOR`, `COLORTERM` and `TERM`, and every token goes through `fit()`, which
  hands an 8-bit terminal `nearest_256()` of its rgb and a 16-colour one `nearest_16()`. Before
  that, every colour was `Color::Rgb` and a terminal without truecolor got whatever the library
  made of an rgb value.

Rules:

- A channel with unreads: name in `text` bold, badge in `mention`. A channel with
  no unreads: name in `dim`. The open channel: name in `text` with a `raised`
  row background. Focused pane: its selected row gets `accent` on the left edge
  (one column, a `▌` glyph).
- `accent` says where the keys go (review-log 718). A head over rows is `faint`, in the
  sidebar and in every box, and so is the mark of what is open and has not the keys: the open
  channel's `▌`, the current workspace's `●`, the rail's `▎`. The places outside that rule are
  the ones this document names one by one: your own name and your own reactions, `new`, the
  new replies line and a transfer's share of the rule. Two more were in the code and not
  decided here: the sidebar's `✎` and the login command on the first run. Both are settled now (30 dec, his word): the pencil marks an action and not a place, so it is `text`, and the first-run command is the one thing the eye and the keys go to on that screen, so it stays `accent` with everything else there in `text`.
- Sender names are never coloured by identity. Own name `accent`, others `text`.
- Colour never carries meaning alone. Every state that uses colour also has a
  glyph or a word.
- `faint` is an ink for words in every look, so no stroke is drawn in it: a rule, a pane's
  edge and a box are `line` (review-log 709, 710).
- A look's scene is behind the conversation only where nothing is said. A row with words is
  on the paper to the pane's edge (review-log 708).

### 4.3 Glyphs

Single width only. The allowed set for chrome:

```
● active      ○ away       ◌ dnd          ? unknown presence
# channel     ⌗ private    @ person       ⊞ group dm
★ starred     ⚑ pinned     ⌦ muted        ▸ collapsed    ▾ expanded
⊙ unread      • unread dot ⬤ mention dot  ⟳ syncing
✓ sent        ✓✓ read      ⚠ warning      ✕ failed
│ quote       ─ divider    ▌ focus edge   ⋯ more
↑ older       ↓ newer      ⏎ send         ⌫ delete (twice)
```

Box drawing for overlay frames and file cards: `┌ ┐ └ ┘ ─ │ ├ ┤`. One cell, `line` colour.
A look draws a box with its own line instead, which in koi is `╭ ╮ ╰ ╯ ─ │`, and a file card
with round corners (review-log 712).

### 4.4 Spacing and rhythm

- One blank column of `ground` between panes.
- List rows are one line, no inner padding, starting at the pane's first column.
- Message rows: the edge, the sender's name in a column of its own, the words, the time. A
  run of messages from one sender is told by the ink of the names (10.3).
- No blank line between messages or between runs: it costs a row of words
  (review-log 708).
- The composer sits at the bottom of the message pane with a one-line `line`
  divider above it.

### 4.5 Time and dates

- Timestamps in a column at the right of the message, as wide as the widest on the
  screen: `14:32` today, `Tue 14:32` this week,
  `12/18` older, `12/18/25` across years. Right-aligned.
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
┌──┬────────────────┬─────────────────────────────────────────────┬───────────┐
│  │                │  # general            ⊙ 3   ⚑ 2   ⋯         │  Thread   │
│R │  Sidebar       ├─────────────────────────────────────────────┤  in       │
│a │  (sections,    │                                             │  #general │
│i │   channels,    │  Messages                                   │           │
│l │   DMs)         │                                             │           │
│  │                │                                             │           │
│  │                ├─────────────────────────────────────────────┤           │
│  │                │  ▸ Message #general                         │           │
│  │                └─────────────────────────────────────────────┴───────────┘
└──┴────────────────┴─────────────────────────────────────────────────────────┘
   ▲ status line: connection, typing, unread total, rate limit            ▲
```

- **Rail** (3 columns, 1 below 60): one glyph per workspace, the active one marked with a
  `▎` edge and its initial, on the row of the sidebar's heading. `1`-`9` jump. A workspace with any mention shows a
  dot above its glyph.
- **Sidebar** (default 28, min 18, max 40): sections in Slack's own order, each
  with its channels; then DMs.
- **Main**: channel header, message list, composer.
- **Thread pane** (default 45% of the main width, min 30 columns, max 80%; the 60 that stood here
  was the older line and 10.15 names the clamp explicitly, so the settings widths 62 and 75 stay
  reachable - review-log 593): opens
  on `t` or Enter on a message with replies; closes on `Esc` or `t`.
- **Status line** (one line, `ground`): left is mode and connection; centre is
  what is happening (typing, syncing, rate limit); right is unread totals.

**The terminal's title** says `oblak \u00b7 <team> \u00b7 #<channel> \u00b7 <n> unread`, leaving out the parts the client
does not have, and it is written only when it changes (review-log 450).

### 5.2 What collapses, in order

At narrow widths the frame gives up things in this order, and never in another
order:

1. Below 120 columns: the thread pane opens *over* the main pane instead of
   beside it, and closes back to it.
2. Below 100 columns: the sidebar collapses to 18 columns and channel names
   truncate. A closed section keeps its count.
3. Below 80 columns: the sidebar hides entirely; `Ctrl+B` brings it back over
   the main pane for as long as it has the keys, with the composer's rows left in
   view. It takes the whole pane when fewer than 10 columns would be left beside it.
   A width he has set hides the same way once the conversation would have fewer than
   24 columns (review-log 709).
4. Below 60 columns: the rail collapses to 1 column with the active workspace
   only; timestamps move from their column to a dim suffix on the first line of a
   run.
5. Below 40 columns: the channel header drops the topic, badges become counts
   without labels, and the composer shows one line with a `↵` marker. Nothing
   else is removed, because everything left is load-bearing.

6. Inside a pane, the key line gives way in its own order: the movement keys
   first, then the second action, then the labels shorten so the pane's own key
   and the way out still fit on one row (`⏎ switch · esc`). The line is cut with an
   ellipsis only when even that does not fit. A pane whose line names no way out
   is a box a person cannot leave, which is worse than any count or second action
   it could have shown instead.

Below 20x6 the app draws one line: `oblak needs a bigger window`.

### 5.3 Focus

Three focusable panes: the sidebar, the main list, and the thread pane while a thread
is open. Each keeps its own cursor, so walking a thread never moves the message
selection underneath it - a thread longer than the pane needs a cursor of its own,
and one scroll key shared by both panes would be a cursor that moves something you
are not looking at. (Decided 28 dec; this section used to say the thread pane was
never a separate focus.)

- `Ctrl+B` focuses the sidebar; `Esc` or `Tab` returns to the main list.
- `Tab` cycles the main list and the thread pane while a thread is open, and nothing
  else: the composer takes the keyboard when you type, as 10.5 says.
- Inside the sidebar, `↑`/`↓` move, `→`/`←` expand/collapse a section or move
  between sections and their channels.
- Inside the main list, `j`/`k` move the message selection; the selection is a
  `raised` row with a `▌` edge, and it is what `r`, `e`, `⌫` and `t` act on.
- Inside the thread pane, `j`/`k`, `Ctrl+D`/`Ctrl+U`, `g g` and `G` move its own
  cursor over the replies; `r`, `e`, `⌫` and `i` act on the reply it is on; `Esc`
  takes focus back to the main list and leaves the thread open.
- Two panes draw an edge, and it is `accent` while that pane has the keys and `line`
  otherwise (it was `faint` until review-log 709): the sidebar's last column, and the thread pane's left column. Both sit
  inside the pane they belong to, so neither moves a column of anything beside it.
  The main list draws no edge: an edge there would cost a column of every message,
  and its focus already has a signal the other panes do not - the selection, a
  `raised` row with a `▌` edge, which is what `r`, `e`, `⌫` and `t` act on. Said
  here because "the focused pane's border edge" used to promise an edge on a pane
  that has no border (review-log 495).

### 5.4 Resizing

`Ctrl+Shift+←`/`→` resize the sidebar, `Ctrl+Shift+↑`/`↓` resize the thread pane,
in two-column steps, persisted. There is no mouse drag; a terminal mouse drag on
a divider is a source of bugs for no gain.

## 6. How state is announced, once

One vocabulary, used everywhere, so the user learns it once.

| State | Where it appears | Words |
|---|---|---|
| connecting | status line left | `connecting to <team>…` |
| live | status line left | `● <team>` in `ok` |
| reconnecting | status line left + one toast | `⚠ reconnecting` then `back, catching up` |
| session expired | full-pane, not a toast | `session expired. run oblak-sidecar login in a terminal.` |
| rate limited | status line centre | `slack is rate limiting us, retrying in 12s` |
| syncing a channel | channel header right | `⟳` |
| loading older | top of message list | `↑ loading older…` then nothing |
| no more history | top of message list, once | `start of channel` |
| sending | message row, right | `✓` dim |
| send failed | message row, right | `✕ failed, press Enter to retry` in `danger` |
| someone typing | composer placeholder area | `alice is typing…` / `alice, bob and 2 others are typing…` |
| offline | status line left | `⚠ no network`, for connection failures only - DNS, dial, refused, timeout reaching Slack - and `⚠ reconnecting` for everything else including a Slack 5xx. **Decided 28 dec** by him: a person reading "no network" needs it to mean their side, and a Slack outage is not their side |
| empty channel | message area centre | `nothing here yet. say something.` |
| no results | results pane centre | `no results for "<query>"` |
| not a member | message area centre | `you're not in this channel. press ↵ to join.` |

Rules:

- A state is announced once per transition, not per frame. A status that persists
  is not re-printed.
- A sentence on the status line goes after 8 seconds. It stays while a confirm waits for
  its second press, and while there is no session, because then it is the reason
  (review-log 713). Said again while it is up, it has 8 seconds from then
  (review-log 714).
- Anything that can be fixed by an action shows the action's key.
- Nothing is announced in a toast if it belongs in the status line, and nothing
  is announced twice in two places.

## 7. Overlays, dialogs, toasts

### 7.1 Overlay rules

- An overlay is a centred box, `panel` background, `line` border, one column of
  inner padding, never wider than 80% of the window or 72 columns and never taller than 80%.
  **What the code does today.** Every overlay draws that box. The bookmarks and pinned views
  were the last two drawing a header row and a body over the whole main pane, and they are
  boxes now (review-log 526, 527). The rest - the
  switcher, search, the reaction detail, the message menu, the emoji picker, the attach picker,
  the channel browser, the person card, settings, help, the drafts, the activity, the
  diagnostics, the workspaces and the channel card - build their rows first and have the box
  drawn to their height (`overlay`, `overlay_box`, `overlay_sized`, `box_draw`; `overlay_soft_rows` was the old name for
`overlay_box` and was gone by review-log 681; review-log
  347, 523, 524).
  This section is the brief the UI pass is written against, so the box is what the
  rewrite builds; the interim panes are not a reason to soften this.
- A box says what it is once, in its border, with its counts: `╭ workspaces · 2 ──`. There is
  no head row under it with the same words. A first row inside is for something else: what
  is typed in the switcher, the counts in activity, the page in help (review-log 712).
  A count that has to be asked for is `?` until its answer lands (review-log 747).
- The cursor is the same in every list in a box: the row on `raised` to the edge, with `▌` in
  `accent` in its first column. In an emoji grid the cell is lit that way and not the row.
  While the cursor is on a message inside an open activity row, that row keeps a `faint` `▌`
  (review-log 717).
- A line that is typed on is marked as the composer's is: what it asks for in `accent`, the words
  in `text`, and `▏` where the next one lands. A search that is kept and not typed on has its mark
  in `dim` and no `▏`. Where a letter goes to the line from the start, the line is there from the
  start (review-log 718).
- A row in a list is `text`, on the cursor and off it. In settings the label is the row, and its
  value is `dim` (review-log 718).
- A count in a list has the sidebar's inks: `mention` for mentions, `dim` for unreads.
- In a pane too short for a box - under three rows, which is 20x6 - there is no interior
  to draw in, and every overlay draws one line instead: ` widen the window`. A frame that
  is two borders and nothing between says nothing, and eight panes drew exactly that
  before review-log 538 and 539.
- Only one overlay at a time. Opening another replaces it.
- `Esc` always closes. `Enter` activates the default action. `Tab` cycles focus
  inside.
- The area outside keeps what it showed, mixed half way toward `ground`. On a terminal
  with 256 colours or fewer it is drawn in `dim` instead. No blur, no shadow.
- A list overlay (switcher, search, picker) has a query line at the top, results
  below, and a footer with `↑↓ move · ⏎ choose · esc close`.

### 7.2 The overlay types

| Overlay | Opened by | Contents |
|---|---|---|
| Quick switcher | `Ctrl+K` | Channels and DMs, fuzzy, most recent first, unread marked |
| Search | `Ctrl+F` | Query line, filters, results by kind |
| Emoji picker | `:` in composer, `r` on a message | Recent, then by category, fuzzy by name |
| Reaction detail | `R` on a message | Who reacted with what |
| Message actions | `⋯` or `Ctrl+Enter` on a message | The action list for that message |
| File picker | `Ctrl+O` in composer | Local paths, drag-and-drop paths where the terminal types them, recent |
| Confirm | destructive actions | The key pressed twice, as 7.3 says: the status line says what the second press does. No `y`/`n`, no dialog |
| Channel browser | `Ctrl+Shift+L` | All channels, paged, join on Enter |
| Person card | `Enter` on a name | Profile, status, DM button, presence |
| Settings | `Ctrl+,` | The settings list (10.15) |
| Help | `?` | Keymap, paged |
| Diagnostics | `Ctrl+Shift+D` | Sidecar version, protocol, state, cache, last error (10.16) |
| Channel info | `I` | The channel on screen: name, kind, members, topic, purpose, pins, bookmarks (10.17) - **added 26 dec, not in the original brief** |

This table is the target, not a report on the build: which of these exists today, and in what
state, is `docs/ui-coverage.md`'s business and not the brief's. The one thing worth saying
here is that the interim drawing of several of these panes is expected to be replaced when
the UI is written against this section, so a builder should not take the current screen as
the answer.

### 7.3 Confirmations

Only for things that cannot be undone or that other people will see:

**The confirm is the key pressed twice**, not a `y/n` prompt. The first press arms the
action and the status line says exactly what the second press will do and that `esc`
cancels; the second press does it. One key pressed deliberately beats a two-key letter
prompt, it is what the rest of the client already does, and it is what the build already
has. Decided 26 dec.

- Deleting a message (others see it gone): `d` or `⌫` twice, with the first line of the
  message quoted in `dim` in the status line. The build already says `press d again to
  delete this message`, so this row and 8.4's are the same key and the same rule.
- Leaving a channel: `x` twice on the sidebar row.
- Archiving a channel: `X` twice, and only on a channel that is not a DM.
- Removing someone from a channel: `x` twice in the member list.
- Deleting a draft: no confirmation; undo for 5 seconds instead.

Everything else is immediate and undoable by doing the opposite.

### 7.4 Toasts

One line, bottom right, over the status line, `raised` background, 3 seconds,
never more than one at a time. Used only for results that have no other home:
`copied link`, `saved to C:\Users\…\Downloads\x.png`, `reconnected`. Errors go in
the status line or the message row, not in a toast.

## 8. Keys

### 8.1 Priority

1. Overlay keys, when an overlay is open.
2. Composer keys, when the composer has focus.
3. Pane keys.
4. Global keys.

`Esc` always means "back one level": overlay -> close, thread -> close, sidebar
focus -> main, otherwise nothing. `q` never quits from a screen where it could be
typing; quitting is `Ctrl+Q` anywhere, with a confirm only if a draft is
non-empty.

### 8.2 Global

```
Ctrl+Q        quit (confirms if a draft has text)
Ctrl+K        quick switcher
Ctrl+F        search
Ctrl+,        settings
Ctrl+Shift+D  diagnostics
Ctrl+B        focus/toggle sidebar
Ctrl+Shift+L  channel browser
Ctrl+O        attach file (in composer)
1..9          switch workspace
Ctrl+Tab      next workspace
?             help
Esc           back
```

Wired today: the settings row `workspaces` opens a picker and Enter switches the whole
client. `1..9` and `Ctrl+Tab` are not bound yet, and the rail draws one workspace rather
than one column per workspace, so the picker is the way to switch until those land.

### 8.3 Sidebar

```
↑ ↓ / k j     move
→ ←           expand section / collapse, or into a section
Enter         open channel
n / N         next/previous row with something unread
Alt+↑ Alt+↓   the same, for a hand that is already on the arrows. Only while the sidebar has the
              keys: elsewhere its cursor is not drawn (review-log 704)
m             mark read
x             leave channel (twice, which is the confirm)
X             archive channel (twice)
M             mark every unread channel read (twice)
ctrl+n        create a channel: one line for the name
Shift+Esc     mark all read in this section (twice)
```

### 8.4 Message list

```
j k ↑ ↓       move selection
g g / G       first / last loaded
Ctrl+U Ctrl+D page up/down
Enter         open thread. The person card is `i`, not Enter on a name: the list cursor is
              a row and there is no column to be on, so "Enter on a name" cannot be said
              (review-log 399)
t             thread
T             set the channel's topic
r             react (picker)
R             reaction detail
e             edit own message
⌫ / d         delete own message, twice - the second press is the confirm
p             pin/unpin
l             copy permalink
o             open the first file/attachment
y             copy message text
m             mark this channel read, from the message list (review-log 442)
Left/Right    in the sidebar: close or open the section the cursor is in (review-log 469)
Alt+u         mark the channel unread from the selected message (review-log 463)
Alt+m         mute or unmute the open channel on this device: a muted channel stops
              counting in the unread total and the title (review-log 453)
Space         expand a collapsed attachment or long message
```

### 8.5 Composer

```
Enter         send
Shift+Enter   newline
Ctrl+J        newline too, for a terminal that swallows Shift+Enter and never reports the
              SHIFT modifier (review-log 401)
Alt+Enter     send to thread: the thread of the message under the cursor, without opening
              the pane, quoting the selection above the words as `> ` lines, one per line of
              the range (review-log 398, 435)
Ctrl+E        edit last message
:             emoji picker
@             mention completion
#             channel completion
Ctrl+O        attach
← / →         move the caret in the draft (review-log 433)
Shift+← / →   select, growing the range from where the caret was; a plain arrow drops it
              (review-log 434)
Home / End    the start or the end of the draft
↑             edit the last message you sent (Slack's behaviour), and only while the draft is
              empty - with words in it the arrow belongs to the cursor (review-log 397), and `↑`
              and `↓` move the caret a line at a time and keep the column (review-log 443)
Esc           with an edit open, cancel the edit and stay in the composer; otherwise leave
              the composer, keeping the draft. One press does one of the two, never both, and
              the key row says which it will be (review-log 746). The second press leaves
Tab           accept completion; with no completion open it leaves the composer like
              Esc, and the draft stays (review-log 402)
```

**Every key in 8.3-8.5 is bound now**, checked by grepping the keymap for the key rather
than by reading the list above (review-log 161, 202). `g g` / `G`, `Ctrl+U` / `Ctrl+D` and
`Ctrl+E` were the last three to land, and `:` (the emoji picker) the one before them. The
one key that is not as written is `Shift+Esc` (mark all read in this section): mark-all-read
is `M`, pressed twice, which is the confirm. This paragraph said "every key is bound" for a
day while `↑` in the composer was not - it was in the table above and the keymap had no arm for
it, and the test that would have caught it did not exist. Bound in 397, with the arm that
makes it safe: on an empty composer only.

### 8.6 Forbidden

- No key that only works with a mouse.
- No key that does something destructive without either a confirm or an undo.
- No key that changes meaning between the sidebar and the message list.

### 8.7 One-key aliases and pane keys

The keys that are not in 8.2-8.5 because they are aliases or belong to one pane. They are
all bound today, and `docs/key-audit.md` is the mechanical list of every key against this
section.

```
A             activity: threads, mentions, unreads
C  L          channel browser, the same as Ctrl+Shift+L
D             drafts
b             bookmarks
d             delete your own message (twice, which is the confirm)
a             attach a file by typed path
P             the list of pinned items
i             person card for the message under the cursor
n  N          next / previous row with something unread
M M           mark every unread channel read (twice, which is the confirm)
f             start typing a search in the search pane
h  l          previous / next value on a settings row
```

## 9. The performance contract

The numbers are the product. A screen that is right but slow is wrong. Each rule
names where it is enforced and how a test catches it.

### 9.1 Budgets

| Budget | Value | Enforced in | Test |
|---|---|---|---|
| UI idle RSS, one channel open | ≤ 40 MiB | process, measured | `perf_rss_idle`, not written. A hand reading on 29 dec: **9.1 MiB steady** on the release binary with a channel open against a fake sidecar (9.6 on the debug one), at 3 s and 8 s (`docs/performance.md`). Still a floor rather than a pass: no socket, no history page, no decoded image |
| Whole app idle RSS | ≤ 70 MiB | both processes | `perf_rss_idle` |
| Key to paint | ≤ 16 ms at 200x60 | frame loop | `perf_frame_time`, 1000 frames, p99 - and since 29 dec `--key-time`, which times the key itself. **At 200x60 on the release binary: 1.21 ms p50, 1.26 ms p99** for a seven-key script, and 1.13 / 1.38 ms across six channel switches (`docs/performance.md`). Measured again at `d004c25` after the visual pass: 0.62 ms p50 and 1.34 ms p99 for the same seven keys, 0.37 / 0.56 ms across two switches and 0.52 / 1.09 ms across six. The budget is 16 ms |
| Channel switch, cached | ≤ 100 ms | `store::open_channel` | no cached path, not worth building - see review-log 670. A switch back to a channel already held costs what the first one did: per key at 200x60, 18.2 ms for the first open of 200 rows and 21.9 ms back to it on the debug binary, 1.94 / 1.66 ms and 2.01 / 2.43 ms on the release binary (738). The shape holds and the way back is paid again, so a cache would save the page build; the 15 ms of row painting this row used to explain it with was a debug reading, and the frame itself is 0.6 ms at 200x60 on the release binary |
| Channel switch, cold | ≤ 400 ms to first paint | `store` + sidecar | `perf_switch_cold`, written 29 dec from the per-key figures: 18.2 ms for a 200-row page and 30.3 ms for 500 on the debug binary, 1.7 to 2.0 ms and 5.9 to 8.6 ms on the release binary (738), all `--key-time --key-times` at 200x60, `--fake` with a canned reply. It is a floor, not a cold switch: the reply is a canned line, so there is no IPC and no network in the number, and the sidecar's own latency is not in it |
| Messages held per channel | 200 default, 2000 hard cap | `store::window` | `test_window_cap` |
| Decoded image bytes | 32 MiB default, evicted LRU | `imgcache` | `test_image_budget` |
| Sidecar cached channels | 4 x 200 messages | sidecar | `test_sidecar_cache_cap` |
| Event queue | 4096 frames, then coalesce/drop | `ipc::queue` | `test_queue_overflow` |
| History page | 50 default, 200 max | sidecar | `test_page_cap` |

**Which of those tests exist today.** Checked by grepping the tree for every name this
table and `memory.md` claim (review-log 158). Written: `test_window_cap`, `test_image_budget`, and (named in memory.md) `test_boot_commands` and
`test_frame_limit`. Five of the names below are written under other names, and this
paragraph said they were not (review-log 297): the cache cap is
`TestPageCacheIsBounded` and `TestPageCacheOrderStaysBounded`, the page cap is
`TestAPageKeepsNoMoreMessagesThanTheCap`, queue overflow is
`TestQueueingNeverWaitsOnAStuckWriter` and `TestADroppedFrameLeavesAGap`, the
cached page is `TestHistorySecondCallIsServedFromCache`, and the timer rule is
`test_no_timers`, which walks the three crates and fails on any `sleep(` outside
a test module. `test_no_prefetch` and `test_cache_cap` were written
on 26 dec (review-log 298) and both were seen failing. Still not written, and
therefore not evidence of anything: `perf_rss_idle`, `perf_rss_busy`,
`perf_switch_cached`, `perf_switch_cold`. `perf_frame_time` is a flag rather than a
test (`--frame-time`), with a test that the harness counts what it counts. The numbers above are targets, not measurements,
until those exist. The hand measurements live in `docs/performance.md`, with the command
that produced each one: peak working set 2.6-9.8 MiB, 57-90 ms to a first frame on a
one-frame run, and the frame loop itself timed from inside (`--frame-time`) at p99 0.33-0.49
ms against the 16 ms budget. None of those is the idle figure this table budgets for, and the
frame reading is the draw alone, not the whole of a keypress.

### 9.2 The boundaries

1. **Render only the visible rows.** The message list is a virtual list: it asks
   the store for the rows in `[first_visible - 1, last_visible + 1]` and builds
   nothing else. There is no "format every message then draw some".
2. **Decode only visible images.** An image is decoded when its row enters the
   visible range and evicted when it leaves by more than one screen. Metadata
   (dimensions, mime, blurhash) may be held for the whole window; pixels may not.
3. **Never fetch to fill a list.** A list shows what it has and offers `load
   more`. Nothing prefetches the next page of anything.
4. **No polling loop.** Timers are: websocket ping (sidecar), reconnect backoff,
   typing expiry, and a 60 s unread refresh after a reconnect. A `sleep(100ms)`
   redraw loop is a bug.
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
- `rg "sleep\(" `: every hit must be one of the four allowed timers.
- The frame loop must be the only caller of the paint functions.

## 10. The screens

Each screen gives layout, states, keys and data. Data names the protocol fields
and commands; nothing else may be read.

### 10.1 Boot, login, workspaces

**Not built, and the sidecar refuses it.** `login` over the line protocol answers
`use_cli`: "run oblak-sidecar.exe login; the UI never drives a sign-in". So the two
screens below - the browser sign-in and the workspace picker at boot - cannot be drawn
against today's sidecar, and the first run of the client is a screen that says what to do
(`draw_first_run`), not an empty sidebar.

**Decided 26 dec: the client never drives a sign-in.** It does not spawn the sidecar with
`login`, does not show a browser sign-in and never holds a password - `oblak-sidecar.exe login`
is the person's own terminal command, by his own rule. So there is no login screen to build:
the first run says what to run and where, and everything after it waits for the `session`
events that `connect` and `connect_all` bring. This section's job is that sentence and the
first-run screen below, not a form.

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

**States**

- `no session`: the two-line menu above.
- `signing in`: a line saying a browser window opened, and `esc cancel`. The
  sidecar opens the window; the UI never draws a login form and never sees a
  password.
- `validating`: `checking session…` per workspace, one line each.
- `expired`: `session expired. run oblak-sidecar login in a terminal.` A full
  pane, not a toast, because nothing else works. There is no key hint: the client
  has no login of its own, and login stays the sidecar's command. **Decided 28 dec**
  by him, in those words, after the row was found promising a key that cannot work.
- `dead`: `couldn't reach slack. r to retry.` with the last error in `dim`. Any other
  key says that only `r` and `ctrl+q` work.
- `signed out`: `signed out. r looks for another workspace.` `r` asks for the stored
  list and connects to one that is in it (review-log 713).
- `no workspaces`: after a login that found none, `no workspaces found. ↵ to try
  again.` `↵` asks for the stored list and connects to one that is in it
  (review-log 714).

**Keys**: `↵` sign in / add selected, `␣` toggle, `Esc` cancel, `r` retry, `q`
quit.

**Data**: `login{start}`, `login{pick}`, `SessionState`, `Session`. The browser
window is the sidecar's business; the UI only reports what the sidecar says.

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

- A section header is `▾`/`▸` plus its name, `faint`. A closed section with something in it
  is `dim` with a number on the right: its mentions in `mention`, or else its unread in
  `dim`. A muted channel counts only for its mentions (review-log 709).
- A channel row: one-column glyph, name, and on the right either a mention pill
  (`mention` on `badge_bg`) or a `•` for unreads with no mention, or `⌦` when
  muted.
- The open channel's row is `raised` with a `faint` `▌`. The cursor's is `raised` with an
  `accent` one, so with the keys in the sidebar the two are told apart. The unread dot is
  `text` and a presence of active is `ok`: only a mention is in `mention`.
- A DM row shows presence (`●` active, `○` away, `◌` dnd, `?` unknown) and the
  other person's display name.
- `More (12)` is a row, not a truncation: it opens the channel browser filtered to
  that section. Nothing is hidden silently.

**Header** (one line): `# general` in `text`, the topic in `faint` truncated, then
at the pane's right edge: member count, `⚑ n` when pinned, `⊙ n` when unread mentions, `⋯`.
The counts give way before the name does, the filter last (review-log 710).
In a DM: presence glyph, name, status emoji and text. In a thread: `# general ›
thread` and a `✕` hint.

**States**

- `loading sidebar`: sections drawn from cache, a `⟳` in the header. Never a
  spinner over the whole pane.
- `no unreads`: no badges anywhere; the words "Threads/Mentions" keep their
  counts at 0 in `faint`.
- `offline`: badges freeze, a `⚠` appears in the status line; the sidebar does not
  empty. The client has no state by that name: the line draws `reconnecting` with `⚠` while the
  socket is being re-established and `disconnected` with `✗` once the session is dead
  (`ui.rs:3405`), which is the same promise in the client's own words (review-log 392).
- `channel not a member`: the row is `dim`, Enter offers join.
- `archived`: `⌦` and the name in `faint`; Enter opens read-only.

**Keys**: as 8.3.

**Data**: `sidebar{}`, `channels_page{section_id, cursor}`, `Channel`, `Unread`,
`User`, `directory{kind:"channels"|"users"}`, `conversation_open`.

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

- **Day dividers.** The sketch above draws `Today` with a rule under it; the client draws
  the same thing on one line, `── Today ──`, with `Today` and `Yesterday` spelled out and
  older days dated by the same formatter the timestamps use. It appears only where the day
  changes, never above the first message on the screen (review-log 476). The rule is `line` and
  the day `dim`. Where the unread divider falls in the same place the two are one row:
  ` new ── Today ──` (review-log 708).
- **Runs.** One row per message, name first, not the header over a body that the sketch
  draws: it costs a row for each run. The first name of a run is `text`, or `accent` when it
  is his own, and the rest are `faint`. Compact density leaves the rest out. A different
  sender, a new day, the unread divider or a system line starts a new run
  (review-log 708).
- **The time.** `dim`, and `faint` when it is the same as the row above in the run.
- **No avatars** in the message list, and no column for an initial; avatars are a
  person-card thing (10.9). This is a deliberate memory and alignment decision.
- **Body.** Slack mrkdwn rendered: `*bold*`, `_italic_` as plain (no italics in
  terminals), `` `code` ``, fenced blocks with a `│` edge and a dim language
  label, `>` quotes with a `│` edge, links as `text (domain)` with the URL
  underneath in `dim` when it differs, `<@U123>` as `@name`, `<#C123|general>` as
  `#general`, emoji shortcodes as the emoji when the terminal width allows and as
  `:name:` otherwise.
- **Threads and files.** `↳ 4 replies` and a file's name and size are `dim`, after the words,
  and a long message is cut before they are. With fewer than 16 columns left for the words
  they have a row of their own under them. Enter opens the thread. A reply that was also
  sent to the channel says `↳ from a thread` (review-log 708).
- **Reactions.** One line under the body, starting in the words' column when it has 40
  columns there: each reaction as `emoji count`, ours in `accent`, others `dim`, then `+`.
- **Edits and deletes.** `(edited)` in `dim` after the words, in the list and in a thread. A deleted message
  becomes `this message was deleted` in `faint` and stays in place.
- **System messages** (`X joined`, `X set the topic`): one centred line in `dim`,
  no gutter, no timestamp on the right.
- **Unread divider.** A `line` rule with `new` in `accent` where the read cursor
  was. It does not move while the channel is open; it clears when the channel is
  closed or marked read.
- **Selection.** The selected row is `raised` with a `▌` `accent` edge in the
  gutter. Scrolling with the mouse wheel moves the view, not the selection.

**States**

- `cold open`: header and composer drawn immediately; the list shows the cached
  page if there is one, else `⟳ loading` in the middle for up to 400 ms, then
  the first page.
- `empty`: `nothing here yet. say something.`
- `not a member`: `you're not in this channel. press ↵ to join.` with the header
  still visible. With words in the composer the same key joins and then sends them. They
  stay in the composer until the join works (review-log 716).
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
`HistoryPage`, `MessageNew`, `MessageChanged`, `MessageDeleted`,
`ReactionsChanged`, `ReadStateChanged`, `TypingStart`, `Channel`, `Unread`.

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

- The root is always drawn at the top, even when scrolled down, in a `raised`
  band so it is never lost.
- There is no `── 4 replies ──` rule under the root, though the sketch has one: the band ends
  there and the header has the count, so it would cost a reply (review-log 711).
- Replies page upward like the main list; names, times, `(edited)` and reactions are inked
  and placed as they are there (10.3).
- A reply is wrapped and never cut, with its time on its first line. A root longer than half
  the pane is cut with a count of the lines left out, until the cursor is on it (review-log 702).
- A message taller than the pane is read by line: `j`/`k` scroll it while the cursor is on it, and
  move to the next message at its end (review-log 703). `k` from the message below comes in at
  its last line (review-log 704).
- Following state: `following` / `not following` in the thread header, toggled
  with `f`. Threads you were mentioned in are followed by default, as in Slack.
- A narrow thread pane drops the header's facts in one order: the participant count first,
  then the reply count. `following` / `not following` is never the thing that goes, because it
  is the one fact that changes under the reader; the shortest form is ` thread · not following`
  (review-log 544).
- The pane has a floor beside that order: its inside is never under 36 columns, whatever share
  the list keeps, so the header's middle form (` thread · 4 replies · not following`) is what a
  default-size pane shows and the shortest form is only what a genuinely narrow window gets.
  Above the floor the share decides the split as before (review-log 545).
- New replies while open append at the bottom if you are at the bottom; otherwise
  a `↓ 3 new replies` line appears above the composer, `accent` on `raised` to the
  pane's edge, and Enter jumps.

**States**: `no replies` shows only the root and `no replies yet` in `faint`.
`root deleted` shows the root as deleted and keeps replies. `closed` returns focus
to the main list with the root selected.

**Keys**: `t` closes. `Tab` moves focus into the pane and `Esc` moves it back out to
the main list, leaving the thread open; `Esc` on the main list still closes the
thread, which is what it did before the pane could take focus. With focus in the
pane, `j`/`k`, `Ctrl+D`/`Ctrl+U`, `g g` and `G` move its own cursor, and `r` react,
`e` edit own, `⌫` delete own and `i` the person card act on the reply under it. `f`
follows and unfollows from either focus. `Enter` in the composer sends to the thread.

**Data**: `thread{channel_id, root_ts}`, `ThreadPage`, `ThreadUpsert`,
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

- The rule above it is `line` in every state. During an upload or a save the share that has
  gone is `accent` on that rule (review-log 710).
- Its `▌` and label are `accent` while the keys go to the draft and `dim` while they do not.
- One line tall until the text wraps, then grows to at most 8 lines, then
  scrolls internally with a `↑ 3 more lines` marker.
- A reply context line above, when replying: `↩ alice: morning all` with `Esc` to
  drop it.
- Attachment chips on their own line above the input: `screenshot.png 412 KB ✕`.
- The character count appears only past 3500 of Slack's 4000. It is on the key row, before the
  keys, so below 40 columns, where that row is not drawn, there is none (review-log 744).
- The key row says what `⏎` does: `⏎ send`, `⏎ save` during an edit, and `⏎ join to post` in a
  channel he has not joined (review-log 744).
- Formatting is Slack's own syntax typed directly: `*bold*`, `_italic_`,
  `` `code` ``, `>` quote, ```` ``` ```` blocks, `:emoji:`. There is no toolbar;
  a terminal toolbar is slower than typing the marker. A `format help` line is in
  `?`.

**Completion**: typing `@`, `#` or `:` opens an inline completion list above the
composer (max 8 rows), filtered by what follows, `Tab`/`↑↓` to move, `Enter` to
accept, `Esc` to dismiss. Completion reads only users/channels/emoji already in
the store, and schedules a directory page when the filter has no match.

**States**

- `empty`: placeholder `Message #general`, `dim`.
- `draft restored`: the text is there and a `dim` line says `draft restored`.
- `sending`: the input clears at once, the message appears as pending in the list.
- `send failed`: the message row shows `✕ failed`, the text is put back in the
  composer if the composer is empty, and the status line says why.
- `send lost`: the sidecar died before it answered. The words are not put back, because
  they may have gone; the status line says `a send to #general may not have gone`
  (review-log 713).
- `rate limited`: the message stays pending with `queued, slack is rate limiting
  us`; it sends when the window clears.
- `too long`: the count turns `danger` and Enter refuses with a status line line.
- `uploading`: per-file progress `⇡ 42%` on the chip; cancel with `Esc` on the
  chip.
- `editing`: the composer replaces the target message in place, header says
  `Editing`, `Esc` cancels, `Enter` saves. The first `Esc` cancels and leaves the composer in
  place, with what it held before the edit put back; the second leaves the composer, as it does
  when nothing is being edited (review-log 746).
- `not a member / archived / read-only`: the composer is replaced by one line
  saying why, and the reason is a key: `↵ join to post`.

**Keys**: as 8.5. `Ctrl+J` also inserts a newline for terminals that swallow
`Shift+Enter`.

**Data**: `send{channel_id, text, thread_ts?, files[], client_id}`, `SendResult`,
`upload_begin`/`upload_finish`, `edit`, `Draft` (store), `directory{kind:"users"}`,
`directory{kind:"channels"}`, emoji from the store's emoji table.

### 10.6 The emoji picker

**Layout**: an overlay, 40 columns, 12 rows: a query line, then results as a grid
of 4 columns of `emoji  name`, then a footer naming every key the grid binds:
`⏎ insert · 1-6 tone · type to filter · arrows move · esc cancel`, or
`⏎ react · ⌫ unreact · …` in reaction mode. The footer takes a second row
when one will not hold the list, and only when even two rows are too narrow does it drop
the tail - arrows and esc first, then the filter key - so a key is never cut mid-word
and never lost without a sign (review-log 551). The switcher's three-key footer takes the
same rows (review-log 552). Recent emoji
first, then the ones this workspace uses most, then categories by name search.

- Reaction mode (opened with `r`) and insertion mode (opened with `:`) share the
  same overlay; the title in its border says `react` or `insert`, with the shortcode under
  the cursor. Insertion mode opens on an empty
  draft only: with words in the draft `:` is a colon and the picker stays shut, because a
  composer key that always opened a picker would steal a character (review-log 534).
- Typing a name filters by substring across the emoji table already loaded.
  Custom workspace emoji come from `emoji.list`, and their cell carries `:name:`
  rather than the `⌗` glyph: the name is what a person types to filter, so it is the
  useful half (review-log 550). The grid's cell width is the longest name in the set,
  capped at 17 columns with the tail ellipsized, and every cell is that width so the
  columns stay aligned. The overlay grows past its 40 columns, up to 72, only for such names
  (review-log 702). A window too narrow for four of those cells falls back to the
  glyph grid, `⌗` and all, where only a name short enough for the cell is still drawn
  (review-log 703).
- Skin tones: `1`-`6` on a highlighted emoji pick a tone; the choice is
  remembered for the session.
- Reacting to a message that already has that reaction removes it.

**States**: `no match` -> `no emoji called "xyz"`. `custom emoji unavailable` ->
they simply are not listed, with no error.

**Data**: the store's emoji table (loaded once per session, cached), `react`,
`unreact`, `ReactionsChanged`.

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
- Decoded today: png and jpeg, which is what people send. The format is decided by the
  bytes, not the name. Anything else draws `no preview in a terminal` and keeps its
  filename, and a file that will not decode costs its own preview and nothing else.

**Upload**: `Ctrl+O` opens a path picker (a text line with completion over the
filesystem, plus `recent` from the store). Paths can be pasted or typed. Multiple
files are allowed; each becomes a chip. Images pasted as a path are read and
uploaded as-is; no clipboard image capture in v1.

**States**: `remote` (no bytes), `downloading` (`⇣ 42%`), `saved` (`✓ path`),
`failed` (`✕ failed, ⏎ retry`), `too big` (Slack's own limit, said plainly),
`unsupported preview` (`no preview in a terminal`).

**Data**: `WireFile`, `save_file{file_id, to_path}`, `upload_begin`,
`upload_finish`, `FileShared`.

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
- Results are server-side, paged 20 at a time, loaded on `↓` past the last row.
  The query is not re-run on every keystroke: it runs on `Enter`, and a change to
  the query after results clears them.
- `Enter` opens the result in place (channel + message selected), and `Esc`
  returns to where you were, not to the top.
- A result has 4.3's mark for the place it is from, and a DM has its person's name. `people` and
  `channels` are filters over what is loaded, so they are never `searching` (review-log 745).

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
  │       🌴 On holiday                    │
  │       alice@example.com                │
  │  ────────────────────────────────────  │
  │  ⏎ message   @ mention   esc close     │
  └────────────────────────────────────────┘
```

- Fields come from `person{user_id}`. A field the workspace does not expose is
  absent, not blank.
- Presence is drawn on DM rows only: `●` active, `○` away, `◌` do not disturb, `?`
  unknown. The card does not carry it - `person{user_id}` has no presence flag, and presence
  reaches the client on DM rows through `PresenceChanged` (review-log 436).
- There is no local time on the card either: the wire carries Slack's `timezone` label
  (`IST`), which no arithmetic turns into a clock, so the card prints the label it has
  (review-log 436).
- `Enter` opens (or creates) the DM; `@` inserts a mention into the composer.

**Data**: `person{user_id}`, `User`, `UserUpsert`, `PresenceChanged`,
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
- A `Mark all read` action exists behind a confirm.

**Keys**: `f` cycles the filter (all, threads, unreads) and puts the cursor back at the
top; `Enter` opens a thread row's thread, or expands an unread row into the messages since
its read cursor; `o` opens the channel itself; `j`/`k` move; `esc` closes. The header names
the filter that is on.

**Data**: `client.counts` via the sidecar's `sidebar{}`/`Unread`, `search` for
mentions, `ThreadUpsert` for followed threads, `mark_read`.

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
- `PresenceChanged` updates the row in place. Presence is fetched only for DMs in
  the visible sidebar range, never for the whole workspace.
- Own presence is settable in settings (`active` / `away`) and through
  `set_presence`; the status line shows `◌ dnd` when a snooze is active.

**Typing**

- A `TypingStart` for the open channel replaces the composer's help line:
  `alice is typing…`, `alice and bob are typing…`, `alice, bob and 2 others are
  typing…`. It clears on `expires_at` or when a message from that person arrives.
- Typing in a thread shows only in that thread pane.
- We send `typing{start}` on the first keystroke after 1 s of no input and
  `typing{stop}` after 4 s idle or on send. Never more than one start per 4 s per
  channel: Slack rate-limits it and it is rude.
- Typing indicators are never shown for the sidebar, only for what is open.

**Data**: `TypingStart`, `typing`, `PresenceChanged`, `set_presence`,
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
- Keywords: a config list, matched case-insensitively on word boundaries, treated
  as a mention.

**Settings that affect it** live in 10.15: bell on/off, notify on `mentions |
dms | all | nothing`, keywords, quiet hours.

**Data**: `notify_settings_get`/`notify_settings_set`, `snooze`/`unsnooze`,
`Unread`, `Channel.muted`.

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
    theme                       slack dark      ← →
    density                     comfortable     ← →
    show presence in sidebar    on              ← →
    timestamps                  auto            ← →
  reading
    history per channel         200             ← →
    thread pane width           45%             ← →
    collapse long messages      after 12 lines  ← →
  files
    save to                     %USERPROFILE%\Downloads\oblak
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
- Wired today: `presence` (`set_presence`), `do not disturb` (`snooze` / `unsnooze`),
  `theme` (the two palettes and the thirteen looks, applied to every colour and kept in `ui_state`),
  `density` (`comfortable` / `compact`; compact names a run of messages from one person
  once and keeps the column, so the text still lines up),
  `timestamps` (`auto` / `clock` / `date`, kept in `ui_state`; `auto` is Slack's rule -
  the time for today, the weekday and the time for the six days before it, the day and month
  before that, the full date once the year turns),
  `thread pane width` (50 / 62 / 75, kept in `ui_state` and clamped to 30-80 so a value
  typed into the file by hand cannot leave the channel a sliver), `save to` (a path typed
  once into the same one-line prompt the attach key uses, defaulting to
  `%USERPROFILE%\Downloads\oblak`, which is where a saved file now goes instead of
  `%TEMP%`), `image previews` and `image cache budget` (16 / 32 / 64 / 128 MiB, applied
  to the live cache and clamped to 4-256 when read from the file) and the `about` row.
  `workspaces` (how many the sidecar holds; enter opens the picker when there is more
  than one, and says so when there is not), and `sign out` (`logout` for the workspace on
  screen, on the second press, with a confirm because it throws a stored session away and
  nothing in the client can undo that - review-log 364).
- The notification group is drawn (review-log 374): the pane sends `prefs` when it opens and draws
  a switch for every boolean preference whose name says notification, and a row appears only for a
  name that came back, so the list never shows a value that will not change. What is left is
  curation, not code - which of Slack's dotted names deserve a friendlier label, and whether any of
  the string-valued ones deserve a row of their own - and that needs a live `prefs` answer
  (`docs/live-session-handover.md` item 1). Ctrl+, opens over an open list (the list is
  still there on esc) and is kept out only by a prompt that is taking text.
- `theme` offers `slack dark` and `slack light`, then the thirteen looks: `creme`, `marble`,
  `porcelain`, `sakura`, `matcha`, `dusk`, `koi`, `tide`, `rain`, `aurora`, `lagoon`, `kintsugi`
  and `mango`, and round again. A look brings a scene with its colours; the two palettes have
  none (review-log 683).
- Changing `history per channel` or `image cache budget` takes effect
  immediately, and the store trims to the new bound without a restart.
- `sign out` removes that workspace's session record and asks the sidecar to
  forget it; it does not touch the store, and the UI says the history stays. Built 27 dec:
  the second press sends `logout{team_id}`, the reply puts `signed out of <team>; the history
  stays` on the status line and the session state to `dead` (review-log 364).
- `manage workspaces` opens the login flow again (10.1) for adding, not a fake
  list.

**Data**: `prefs_get`/`prefs_set`, `set_status`, `set_presence`, `snooze`,
`logout`, `diagnostics`, local `ui_state`.

### 10.16 Diagnostics and help

- **Diagnostics** (from settings, or `Ctrl+Shift+D`): sidecar version, protocol
  version, session state, websocket state, last 20 errors with codes, current RSS
  of both processes, event queue depth, image cache bytes, store row counts. Read
  only, copyable with `y`. This is the screen that answers "why is it slow"
  without a debugger.
- **Help** (`?`): the keymap in the same groups as section 8, paged, searchable
  with `/`. One page of "what oblak cannot do" pointing at 3.2, so the answer is
  in the product, not in a conversation.
- **The settings list** takes `j`/`k` to move, `h`/`l` (or the arrows) to change the value
  under the cursor, `enter` to open a row that has more behind it, `esc` to close. A row that
  only reads has no arrows, so the list never looks like it is hiding a control.

### 10.17 Channel info (added 26 dec)

A read-only pane on the channel on screen: name, kind, how many members, topic, purpose,
pins, bookmarks, and whether it is archived or private. `m` opens the member list under the
rows - the ids the `members` command pages, drawn with the names the people reply gave - and
`m` again closes it; `j`/`k` move the cursor and `x` twice removes the person under it; `a`
opens a picker over the workspace's people - everyone already in the channel left out, a
typed query narrowing it - and `enter` invites; a
list longer than the space left is cut with `and N more`, not scrolled. It is here because a real client shows it and the brief did not name it; `I` opens
it and `I` or `Esc` closes it. An empty
topic or purpose draws as `-`, not as a blank line, because a channel without a purpose is
an answer. A purpose longer than the line is cut, not wrapped.

### 10.18 Quick switcher

`Ctrl+K`. One query line, channels and DMs fuzzy-matched, most recent first, unread marked
with the same glyph the sidebar uses, its count at the right of the row (review-log 743). `↑↓` move, `⏎` opens and closes the overlay, `esc`
closes. It is the keyboard answer to "where was that channel" and it must never take more
than one keystroke to reach from anywhere, so it is global: the same key in the composer, the
message list and the sidebar.

### 10.19 File picker

`Ctrl+O` in the composer. The directory in the border, a line to type on as in 7.1, there from
the start (review-log 719), then what is in the directory, folders first with a trailing
separator then files, both sorted, and the row under the cursor lit. Typing a path narrows
the list; `backspace` walks up a directory; `⏎` attaches the file and closes; `esc` closes
without attaching. Drag-and-drop paths arrive here as if they had been typed, on a terminal
that types the path when a file is dropped onto it; this client has no drop handling of its
own and a terminal that reports drops some other way is outside what it can do (review-log
436).

### 10.20 Channel browser

`Ctrl+Shift+L`. Every channel in the workspace, paged, with whether the person is in it and
how many members it has. `↑↓` move, `⏎` joins a channel they are not in and opens one they
are, `esc` closes. It exists because the sidebar only shows what is already joined and a
person needs to find the rest without the Slack client.

### 10.21 Channel files (added 28 dec)

`F` on the message list. Every file shared in the open channel, newest first, paged:
`files{team_id, channel_id, cursor?, limit?}` answers `{files: [{id, name, mimetype, bytes,
user_id, created, permalink}], next_cursor?}`. The pane draws what that answer carries and
invents no count - there is no total on the wire, so the box says `and 14 more` only when a
page was cut, never `N files`.

An overlay in 7.1's box, titled `files · #channel`. One row per file: the name, then the
size, then the age, then who shared it. The name is what a person came for and the author is
the cheapest fact on the row, so the fields give way in that order - author, age, size - and
only the name is ever cut, with a marked ellipsis. At 24 columns the row is the name and the
size and nothing else.

`j`/`k` move, `⏎` opens the file's `permalink` in the browser, `y` copies that link, `esc`
closes. `↓` on the last row asks again with the cursor the last answer carried and appends;
`↑` at the top says `start of the list` rather than paging back, because the cursor is
forward-only. While a page is on its way the last row says `loading more…`; a page that comes
back empty sets `end of the list` and stops the ask.

States: `asking the sidecar` before the first answer and no count anywhere; `no files in this
channel` for an empty answer, with `esc closes` kept under it; an error draws the sidecar's own
words on one row with `r` to ask again. A file with no name falls back to its title, then to its
id, because a row with no name reads as a broken pane.

It draws no previews and fetches no images: a list of forty files is not the place for forty
thumbnails, and 10.7's card is where a file's preview belongs. It lists the open channel only;
`esc` then the switcher changes that.

### 10.22 Link previews and bot cards (added 29 dec)

Under a message's body, and over its buttons line. `cards` on the wire, which the sidecar
already flattens: `[{title, link, text, service}]`, with the GUI-only parts - fields,
buttons, colours - dropped on its side (`runtime.go:154`). A message with no card carries no
field and draws nothing, which is most messages.

```
  Alice Mehta the deck is up                          2025-12-18
  ▸ Deck final (PDF) · files.example.com
    The final deck, ready to send.
```

- One line for the title and where it came from, one for the text, both `dim`. The title is
  what a person reads; the source is the second half of that line and the first thing to go.
  A card with no title is named by the host it points at (`▸ example.com`), never by an empty
  arrow, and the host is not then repeated in the source half.
- The text is folded onto one line and cut to the width it is given, with a marked ellipsis.
  No wrapping: a preview is a signpost, not the article.
- Three cards per message, because a bot can attach a dozen and a row is not a page.
- `image` is not drawn. It is a URL to a picture, and fetching it would be a download nobody
  asked for - the same rule 10.7 keeps for files, which save only when a person says so.
- A card whose title, link and text are all empty is dropped rather than drawn.

`w` opens the first card's link. It is the same `OpenLink` the files pane already uses, not a
second opener: the desktop's own `open::with_desktop`, behind `open::link_allowed`, which checks
the scheme first so nothing but a link reaches Windows. The status line says `opened <url>`, or
`not a link this will open` when the scheme is one it will not hand over. A message with no card,
or a card with no link, says `no link on this message` and opens nothing.

`w` because the row's own letters are taken - `o` saves an attachment, `L` copies a permalink, `l`
copies the text, `v` opens the detail - and a card is a link to a web page, so the one letter left
that still reads as "web" is the one to use.

**States**: nothing on the card itself. The key has two answers on the status line, `opened <url>`
and `not a link this will open`, and `no link on this message` when there is nothing to open.

**Data**: `cards` on `wireMessage` (`runtime.go:142`), `wireCard` (`runtime.go:154`).

### 10.23 Broadcasts, links and groups in a body (added 29 dec)

Slack's angle brackets are its protocol, not words, and every form it uses is drawn as the
thing a person typed:

| on the wire | on screen |
| --- | --- |
| `<!here>`, `<!channel>`, `<!everyone>` | `@here`, `@channel`, `@everyone` |
| `<!subteam^S1\|@design>` | `@design`, the label the group was given |
| `<https://example.com/docs\|the docs>` | `the docs` |
| `<https://example.com/raw>` | `https://example.com/raw` |
| `<@U123>` | `@` and the name the client has for that id, or `@someone` when it has none yet |
| `<#C123\|general>` | `#general`; without a label the name is looked up in the sidebar, and a channel it cannot name reads `#a channel` |

- A labelled link draws its label; the url is what it points at, and the row has no room to
  carry both. An unlabelled link draws the url itself, without the brackets.
- A broadcast keeps its `@`: `here` alone would read as a word in a sentence.
- A group with no label after the `|` falls back to `@` and the word before the `^`.
- Anything else inside brackets that this does not recognise keeps its brackets rather than
  being guessed at, because a wrong guess is worse than Slack's own syntax.
- The same pass runs on a search result and on a message read in full, so a result never
  reads as protocol either.

**States**: none. This is a rewrite of text the row already has.

**Data**: the message `text`, the `people` and `channels` names the client already holds.

### 10.24 User groups (added 29 dec)

`Ctrl+Shift+G`. The workspace's user groups, as `usergroups{team_id}` answers them:
`{usergroups: [{id, handle, name, count?}]}`. A group is a handle a person types, not a page
to read, so the pane is a list of handles and the key that puts one in the draft.

```
  groups · 3
  ──────────────────────────────────────
  @design      Design team      4
  @oncall      On call
  @reviewers   Code reviewers   12
  ⏎ mention · j/k move · esc closes
```

- One row per group: the handle with its `@`, then the name. The handle is what gets typed, so it\n  is never the field that gives way: the name is cut first, and at a width too narrow for both the\n  row is the handle alone. Slack also sends a member count; the client does not keep it, because\n  the reply is stored once for `@` completion and a count nobody acts on is a field to keep true.
- `⏎` puts `@handle ` into the composer - with the trailing space, because a handle that runs
  into the next word is not a mention - and closes the pane. The draft keeps whatever was in it.
- `j`/`k` and the arrows move, `esc` closes. A group with no handle is not listed: a row that
  cannot be typed is not a group a person can use, and the sidecar sends the id regardless.
- The pane asks `usergroups` when it opens if the session has not answered yet, and uses the
  answer it already holds otherwise: the same reply feeds `@` completion, so a person who has
  typed a mention already has the list.

`Ctrl+Shift+G` because the plain letters are spoken for - `G` jumps to the end of the list in
the vim style the message list keeps - and the global overlay keys are the `Ctrl+Shift` family
already: `Ctrl+Shift+D` diagnostics, `Ctrl+Shift+L` the channel browser.

**States**: `asking the sidecar` before the first answer; `no user groups here` for an empty
answer, with `esc closes` kept under it; the sidecar's own error words on one row.

**Data**: `usergroups`, `App::groups` (id, handle, name), `send` into the composer.

### 10.25 What the store keeps per workspace (added 29 dec)

`ui_state` is one flat key-value file for the device, and three of its keys mean something
only inside a workspace: `last channel` is a channel id, `last section` is a section name,
and `collapsed sections` is a list of them. Written flat, one workspace's `last channel` opens
a channel in another the moment its id happens to match, and a section closed in one closes in
both.

- Those three are written as `<team_id>/<key>` and read back the same way. Everything else in
  `ui_state` stays bare and stays the device's: `workspace`, `save to`, the window size, the
  theme, the time format, the density, the notification switches this client keeps itself, the
  quiet hours and the unread mark.
- A value left under the bare key was written before this existed. It belongs to whichever
  workspace the session line names first, so it is moved there once, when that line arrives,
  and the bare key is dropped. No fallback read: a fallback would show that value in every
  workspace at once, which is the bug the partition exists to stop.
- Nothing is deleted. A workspace that never opens keeps its own keys, and they are there when
  it opens again.

**States**: none. A key with no value reads empty, and empty is what the client acts on.

**Data**: `ui_state`, `App::ws_key`, `App::adopt_workspace_keys`.

### 9.3 Key to paint, as a measurement (added 29 dec)

`--frame-time` times the draw alone, which is not the budget: 9.1's "key to paint" is the
interval from the key arriving to the frame that answers it, and the loop draws before it reads
an event, so the frame a key causes is the next iteration's. A draw number reported as the
switch budget would be a smaller number than the truth.

`--script` feeds keys into the live loop - not `--keys`, which runs before the loop starts and so
cannot time a paint - and `--key-time` measures the interval that matters, in that same loop.
`--size WxH` gives that loop a fixed-size test backend, so a reading can name the size it was taken
at instead of whatever console it happened to be in:

- the loop already handles one key per iteration and draws at the top of the next, so the
  harness stamps the clock when the key is taken and again when the frame that follows has been
  drawn and flushed;
- one sample per key, in the order the keys were given, printed at the end as
  `keys=<n> p50=<ms> p99=<ms> max=<ms>` beside the frame line;
- it reports nothing else, and it changes nothing about what is drawn: a harness that has to
  alter the frame it measures is measuring the wrong thing.

What it will not say: which part of the interval was the store, which was the sidecar and which
was the draw. A number that is too big sends a person to the code with a stopwatch, not to a
dashboard.

Both switch rows in 9.1 were written from this on 29 dec: the cold one from per-key figures, and
the cached one marked "no cached path, not worth building" with the reason in the row (review-log
669, 670). `--key-times` prints one line per key, because a median over several keys hides which key
was heavy.

## 11. Build order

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
    - built: pins and bookmarks panes, `join` from the browser (`Action::JoinChannel`), `leave` with
      the second-press confirm (`Action::Leave`), `create_channel` from the `ctrl+n` prompt
      (`Action::CreateChannel`), archive and rename, user groups (`Ctrl+Shift+G`, 651). Frames:
      `--script "ctrl+n" --dump-frame 80x24` draws `new channel: ▏` / `⏎ create · esc cancel`, and
      `--script "ctrl+b,x" --dump-frame 80x24` puts `leave #general? x again to confirm, esc cancels`
      on the status line.
14. Slack mrkdwn completeness, custom emoji, link unfurls as text.
    - mrkdwn through 647-649 (brackets, `@someone`, `#a channel`); custom emoji through the
      workspace table (10.6); unfurls built as cards: the sidecar decodes `attachments` into
      `wireCard` and `card_lines` draws site, title and one line of text, no image. Frame:
      `--fake fixtures/cards.jsonl --dump-frame 80x24` reads
      `▸ Deck final (PDF) · files.example.com` / `The final deck, ready to send.` and
      `▸ Deploy bot · deploybot` / `build 419 is green`.
15. Multi-workspace polish, per-workspace store partitioning, memory tuning to
    the 9.1 numbers.

### How each screen is verified

- A screen is done when a test drives the real UI against a recorded fixture (the
  sidecar replaced by a fake that replays protocol lines) and asserts the exact
  frame at 80x24, 120x40 and 200x60.
- Memory and timing are measured, not estimated: `perf_rss_idle` and
  `perf_frame_time` run on the fixture, and the numbers are printed in the commit
  message.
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

What the sidecar answers, as built (25 dec 2026):

1. `drafts.list` is called and the reply says whether the workspace has it:
   `available:true` with rows, or `available:false` with `error` carrying Slack's own
   code. So the UI does not have to guess a plan - it reads the flag. One thing is
   still unproven and written down in `review-log.md`: whether `drafts.list` wants a
   form post (what the sidecar sends) or a JSON body (what the one client I can read
   sends). The `error` field is what makes that visible on the first real sign-in.
2. The socket sends the full `start_args` set from backend.md section 4, because a
   partial set silently stopped typing frames. Nothing is configurable there.
3. Still open, and it needs a live session to settle: `search.messages` with an
   `xoxc` token on a free plan. The command exists and reports Slack's own code when
   it refuses, so the UI can show its fallback message from that code.
4. `auth.test.url` decides the API base (`apiBaseFrom`), and `gateway_server` is
   `<team id>-1`. Both are what the sidecar does, not a guess to be made by the UI.
5. Answered: the socket does deliver other people's edits and deletions as `message`
   frames with subtype `message_changed` or `message_deleted`, and the event carries
   the message's own `ts` and the new `text`, so the row can be redrawn without a
   refetch. The sidecar also drops that channel's cached page, so a refetch is
   correct too if the UI prefers it.

### 12.3 Out of scope for v1

Huddles, calls, Slack AI, Workflow Builder, app modals and buttons, admin and
compliance, Slack Connect invitations, canvas editing beyond reading, lists,
scheduled messages, reminders, and mobile push. Each is either service-bound or
outside a terminal; none gets a fake screen.

### 12.4 One page, for the impatient

Two processes: a Go sidecar that holds the Slack web session, and a Rust UI that
owns the store, the cache and the screen. They speak NDJSON. The UI never touches
the network.

The screen is a rail, a sidebar, a message list, a composer and an optional thread
pane, in Slack's dark colours. Keyboard-first, `Ctrl+K` to go anywhere, `Enter` to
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
