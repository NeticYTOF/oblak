# what the spec asks for that the client does not do

The drawing is going to be replaced against the spec, so what matters is what the client can
do. **Corrected 26 dec:** the first version of this page listed paging back through a channel
as missing. It is not missing - `history_step` asks for it automatically when the cursor
reaches the top - and the row now says what is actually absent, which is the affordance. This page is the audit of that: every promise in the spec that the build does not keep,
with the evidence, and what closing it would take. It is a list of work, not a list of
wishes: each row names the command or the file that would change.

Checked 26 dec by grepping the tree and reading the coverage page, not by reading the spec's
own claims about itself.

## the gaps, worst first

| gap | evidence | what it takes |
| --- | --- | --- |
| **Notification settings** | `set_pref` and `prefs` are never sent (`findstr "set_pref" crates\oblak\src\main.rs` finds nothing); the settings list has no notification rows. | the real pref names, which only a live session can give: `prefs` answers with them and the rows are built from that answer. This is handover item 1. |
| **Sign out** | `findstr "logout" sidecar\ipc.go` finds nothing: the sidecar has no arm for it. | a `logout` arm in the sidecar first (a Go change and a protocol row), then a key and a confirm. Handover item 3. |
| **Activity mention rows** | the activity pane draws unreads and threads; mentions need Slack's own search modifier, which is not written down anywhere in the tree. | one live `search` with the modifier, then a third row kind. Handover item 2. |
| **`disconnect`** | never sent, and deliberately: quitting closes the pipe, which drops every connection the same way. | nothing. It is a row on the parity page because it is answered and not sent, not because anything is missing. |

## the store wiring, in the order it has to happen

`Store` bounds rows per channel (200 default, 2000 hard cap) and channels per process (eight), and
nothing on the paint path uses it: `App.messages` is a `Vec<Message>` the pane draws, bounded by its
own truncation. The memory claim is therefore true of the pane and not of the store, and the store is
a structure nothing reads. The steps, smallest first:

1. Done (review-log 334): `ChannelWindow::insert_older` evicted the oldest rows, which for a page of
   older history means dropping the page it was just handed. It evicts the newest now, and `place`
   is the shared insert that does not evict, so each caller chooses its own direction.
2. Done (review-log 335): `oblak_store::cap_rows` is the one rule, and `apply_open`, `apply_history`
   and `message_new` all go through it - paging back keeps the top, a live message keeps the bottom,
   and the cursor lands on a row that exists.
3. In progress. Done (review-log 349): `App` holds the `Store`, and `apply_open`, `apply_history` and
   `message_new` fill it, with `the_store_holds_what_the_pane_draws` asserting the store's window and
   the pane's rows are the same after each of the three. Left: the pane reads
   `store.channel(open_id)`, `App.messages` disappears, and 138 call sites for `app.messages` and 68
   for `msg_cursor` move with it - most of them in tests that assign `app.messages = vec![...]`
   directly, so this is a mechanical pass and not a redesign, but it is the one that must not be done
   in a hurry. Counted (review-log 350): 133 lines touch `app.messages` - 112 reads, 12 whole-list
   assignments, 4 pushes, 2 `mem::take`, 2 `iter_mut`, 1 `&mut` in a loop over two lists - and 62
   touch `msg_cursor`, which does not move. `ChannelWindow::edit` exists now for the two `iter_mut`
   sites, and `ChannelWindow::rows()` answers the `&[Message]` the 112 reads want - which is why the
   window's storage is a `Vec` and not a `VecDeque` (review-log 351). Left: three `App` methods
   (`messages()`, `set_messages`, `push_message`) and a scripted rewrite of the 133.

## decided, not missing

**Paging back says what it is doing.** This page used to carry it as a gap - "automatic, with
nothing on screen saying so". That was true until review-log 295: `history_step` sets
`loading older messages` when the request goes out and `beginning of the channel` when a short page
closes the door, with `paging_back_says_so` walking both on the session. The row stayed here for
a day after the fix, which is the same drift the doc audit exists to catch.

**The client never drives a sign-in.** `oblak-sidecar.exe login` is the person's own terminal
command and the client does not run it, spawn it or show its output. That is his rule - the
client does not handle his password - and it makes 10.1's "missing" row a decision rather
than a gap. Recorded 26 dec; the coverage page and the roadmap say the same thing now.

## the boundaries, checked

Spec 9.2 and 9.3 make seven promises about how the client behaves. Four were checked
mechanically today and hold:

- **No polling loop.** `findstr /S "sleep("` over both crates finds two hits, both inside
  `a_dead_sidecar_is_spawned_again` in `sidecar.rs`: a test's wait for a pipe to close and
  its wait for a retry. No sleep in production code.
- **No whole-channel collect in the message path.** `findstr "read_to_string"` over
  `crates/oblak-tui/src` finds nothing.
- **The store is the only source of truth for the screen.** Every draw reads `App`; nothing
  in the draw path sends a command. The one exception is a draw-time ask that sets a flag
  the loop turns into a request, which is the pattern the spec asks for.
- **The sidecar's caches are fixed-size.** `test_sidecar_cache_cap` and
  `test_queue_overflow` are still unwritten, so this one is a reading of the Go source, not
  a test: the caps are named constants and the maps evict.

Three are not checkable from here: render-only-visible-rows and decode-only-visible-images
are true by construction in the list and image cache but have no test that fails when broken,
and "never fetch to fill a list" is true only because nothing fetches at all - see the first
gap above, which is the other side of the same coin.

## what is not on this list, and why

- **The look.** Every pane, spacing and glyph is the interim drawing and is expected to be
  replaced. A gap that is only visual is not a gap in what the client can do.
- **Unphotographed panes** (10.2 rail/sidebar/header, 10.4 thread pane, 10.12 message
  actions, 7.3 confirmations). These are evidence gaps in `ui-coverage.md`, not missing
  function: each is built and each has a test, and the coverage page says which are seen and
  which are only read.
- **Anything needing a live login.** Six items are in `docs/live-session-handover.md` with
  what each needs and what to check the moment a session exists. They are not repeated here
  except where they are also functional gaps, which is why login, notifications, sign-out and
  mentions appear above.
