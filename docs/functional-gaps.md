# what the spec asks for that the client does not do

The drawing is going to be replaced against the spec, so what matters is what the client can
do. **Corrected 26 dec:** the first version of this page listed paging back through a channel
as missing. It is not missing - `history_step` asks for it automatically when the cursor
reaches the top - and the row now says what is actually absent, which is the affordance. This page is the audit of that: every promise in the spec that the build does not keep,
with the evidence, and what closing it would take. It is a list of work, not a list of
wishes: each row names the command or the file that would change.

Checked 26 dec by grepping the tree and reading the coverage page, not by reading the spec's
own claims about itself, checked again on 27 dec, which is when three rows below turned out to have
been fixed under it (review-log 364 and 365), and checked again on 28 dec, which is when the custom
emoji row, the thread header row and the overlay width row were closed under it (review-log 535,
544, 545, 550) and the quoting row's prose was brought up to what is built (review-log 556).



## the gaps, worst first

| gap | evidence | what it takes |
| --- | --- | --- |
| ~~search is an overlay with two kinds~~ **closed 28 dec** (review-log 568-574): the pane, the four kinds, the chips, the paging and the row actions are all built; the one wording difference left is that the count sits in the head rather than in the key line | 10.8 draws search as a full pane
replacing the message list, with a footer `12 results · ⏎ open · ↑↓ move · tab filters · esc close`,
four kinds (`messages`, `files`, `people`, `channels`), Slack filter syntax as chips, and results paged on
`↓` past the last row. The client draws a small `search` box over the list plus a `results for
<query>` pane beside it, and `search_kind` only ever holds `messages` or `files` - Tab flips between
those two. A built-exe frame for `ctrl+f,zzzz,enter` is a `search` box reading `no results for "zzzz".
esc closes this.` | **Closed 28 dec** (review-log 568-574). `search_chips` draws the filters (572), the answer list follows its cursor (573), the key line names `tab filters` (574), and `Enter` on a people or channels row opens the card or the channel (570). `↓` past the last row asks for the next page for messages and files; which the built exe logs as `SearchPage(2)` when `↓` goes past the last row (`--answers fixtures/answers.jsonl` answers `deploy` with three hits and `total: 7`). The result count is in the head rather than in the key line, which is the one wording difference from 10.8 left. What the row said while it was open: decide which is wanted: the pane 10.8 draws, with its kind cycle and chips, or 10.8
rewritten to the overlay that exists. The kinds are the smaller piece and the bigger one at once:
`people` and `channels` need their own request shapes and row renderers before a four-way cycle can
hold them, and until then Tab is honest about only two. Until 564 the box could not be opened from the
keyboard at all, so this row is the first honest look at it |
| ~~the emoji grid draws custom emoji as bare `⌗` marks~~ **fixed 28 dec** (review-log 550) | 10.6 says custom workspace emoji "come from `emoji.list` and are marked `:name:` with a `⌗` glyph", and `emoji_rows` does carry the name (`:shipit:`, `:party_parrot:`, `:hackclub:`). The grid draws the glyph only, so against `fixtures/custom-emoji.jsonl` the picker's last row is `⌗    ⌗    ⌗` - three cells a person cannot tell apart, and the name is what they would type to filter | show the name in the cell, which means either a wider cell or a name row under the grid. The grid's cells are fixed width (`emoji_cells_are_all_the_same_width`), so this is a layout decision before it is a fix. **Decided 28 dec by him:** show the name, not the glyph - the cell carries `:name:`, the width is the longest name in the set capped at 20 with the tail ellipsized, and a window too narrow for four of those cells keeps the glyph grid. Built in 550 |
| ~~the thread header cannot fit its own line at the default pane width~~ **fixed 28 dec** (review-log 544, 545) | 10.4 asks the thread header for `following` / `not following` (spec line 831), and `draw_thread` composes ` thread · 2 replies · 3 in it · not following` - 44 characters. The default pane is 45% of the main column (10.4's default), which is 40 columns inside at 120x80, so the built exe draws ` thread · 2 replies · 3 in it · …` and the following state is what gets cut, which is the one fact that changes when `f` is pressed | either the header drops ` · 3 in it` (the pane lists the people below it, so the count is the cheapest fact to lose) or 10.4's default width goes up to what the header needs. Both change something the spec says, so it is a decision before it is a fix. **Decided 28 dec by him:** keep 10.4's default width, drop the participant count first and then the reply count, and never let the following state be the thing that goes; the pane also gets a floor of 40 columns so the middle form fits at a default size. Built in 544 and 545, and the built exe at 120x40 now reads ` thread · 2 replies · not following` |
| ~~overlay boxes measure against the main pane~~ **fixed 28 dec** (review-log 535) | 7.1 says an overlay is "never wider than 80% of the window", and `box_rect` is handed the main pane, so at 80x20 the box's inner width is 44. On the built exe, `--keys "esc,?"` cuts four of the first nine keymap descriptions (`quick switcher: type a name, enter ope…`) and `--keys "esc,ctrl+comma"` cuts settings values (`theme  slack d…`, `density  comfort…`). The first attempt at the window width drew the box over the sidebar, because a background restyle leaves the sidebar's own glyphs showing and `overlay` does not clear its area (review-log 528) | Pass the window-wide rect to the blanking overlays in `draw_main`, add `Clear` to `overlay` so the sidebar band is erased, and re-check the help page arithmetic: `rows` comes from `area.height`, and with the window width the first page held five keys where the narrow box held ten. **Fixed 28 dec:** `draw_main` builds `wide` - the window's width across the list's rows - and every overlay branch takes it, so a box is 64 columns at 80x20; fifteen keymap descriptions were over 41 characters and are shorter now, guarded by `every_keymap_description_fits_the_help_box`. The page arithmetic was the false lead: the narrow box and the wide one page by the same rows, and the frame I compared them on had been printed without its top rows |


Checked again on 28 dec, after the thread pane and the diagnostics rows landed: what is left is one
row that needs a live session (the activity mention search modifier) and one that was never a gap
(`disconnect`). Everything else on this page is struck through, with the review-log entry that closed
it.

| gap | evidence | what it takes |
| --- | --- | --- |
| ~~the list's two top-of-history markers~~ **both fixed 28 dec** (review-log 506, 507) | `ui-spec.md` section 6's state table gives the message list `↑ loading older…` at the top while a page is on its way, then `start of channel` once. Neither string exists in `crates/`; grepping for either returns nothing. The fact behind the second is already known and kept: `App::reached_start` is set from the reply's own `reached_start` (apply.rs:2052) and from a page that comes back short (apply.rs:1953). | the second marker is a row above the list drawn when `app.reached_start`; the first needs a `loading_older` flag set where `history_step` asks and cleared when the page lands. Both have to be drawn outside the list's own line buffer: a line inserted at the top of that buffer moves every row the cursor and the scroll are counted against. **Corrected 28 dec:** the first is drawn - `draw_conversation` splits one row off the top of the list when `app.reached_start` and draws ` start of channel` there, leaving the list's buffer and its counting alone (review-log 506). **Corrected 28 dec, second time:** the loading line is drawn too - `history_asked` was already being set by `history_step` and cleared when the page lands, so the row only needed the line, and the two now share one row above the list with `start of channel` winning when both are true (review-log 507). Nothing on this row is left. |
| ~~the events the client drops~~ **all closed 28 dec** (review-log 511-515) | the sidecar emits eighteen event names; `crates/oblak-tui/src/apply.rs` matches fourteen of them. The one it does not is `presence_changed` (grepping the file for each literal finds nothing; `channel_upsert` was a fifth until review-log 511 and `read_state_changed` a sixth until 512). The most visible is presence: the sidebar's dot comes from `SidebarChannel.presence`, which `channelRowOf` never fills, so every DM row is `unknown` for the session, and the event that would fix it carries a `user_id` the row does not have either (`channelRow` has no `User` field and the sidebar payload sends no `user`). | four separate pieces. Presence needs the DM's user id on the sidebar row from the sidecar, then the event matched on it. The id is already in the sidecar's hand where the row is built - `runtime.go:232`'s `add` takes a `bootChannel`, which carries `User` - so the sidecar half is one field on that map, not a new call. The client half is a place to keep the id per row and a draw that reads presence through it rather than off `Row::presence`. **Corrected 28 dec, the same day:** the sidebar dot was never broken - `fillPresence` fills it at boot from a capped `users.getPresence` sweep and six Go tests already cover that - so what was missing was only the live update. `presence_changed` now moves the dot on the row whose `user` matches, and the sidecar half was one field on `sidebarChannel` (review-log 515). `read_state_changed` was closed by treating a moved marker as the row being read up to it, so its counts go with it (review-log 512). `members_changed` is closed by moving the header count and the open pane's list together (review-log 513). `user_upsert` is closed as a status refresh and not a name one: the event carries only `status_text`, `status_emoji` and `status_expires` for our own id, so it moves the settings row's status and cannot rename anybody (review-log 514). |
| ~~`⚠ no network`~~ **built 28 dec** (review-log 519), with `you're not in this channel` 509, `rate limiting` 516 and `session expired` 518: section 6's state table is now fully kept | the table gives the status line `⚠ no network`, `slack is rate limiting us, retrying in 12s` and `session expired. press ↵ to sign in again.`, and the message area `you're not in this channel. press ↵ to join.`. Grepping `crates/` for any of those sentences returns nothing. What exists is weaker: `draw_status` prints the bare words `connecting`, `reconnecting`, `session expired`, `disconnected`; the sidecar waits out a rate limit inside `callRetrying` and tells the client nothing; and nothing anywhere knows whether the open channel has this user in it. | four separate sources, not one change: an offline signal the sidecar does not produce, a `rate_limited` event carrying `retry_after` from `callRetrying` (the number is already parsed there), a membership flag on the channel payload, and a sign-in key path behind the expired state. **Corrected 28 dec, the same day:** the expired line is not the cheap one after all. The state exists, but the client has no login action to put behind the key and never has: login is the sidecar's own command by design (`ui.rs:39`), and every path that mentions it tells the person to run `oblak-sidecar.exe login` themselves. So that sentence could not be kept without deciding that the TUI sends `login` over the pipe, which is a decision about the sidecar's design and not a wording fix. **Decided 28 dec by him:** the TUI does not send `login` and does not pretend a key can start a browser flow; the line becomes `session expired. run oblak-sidecar login in a terminal.` and the pane says it (review-log 518). What is left on this row is `no network` alone, and it needs a decision before it needs code: the sidecar sets only `connecting`, `live`, `reconnecting` and `expired` (`sessions.go`), so a socket that cannot reach Slack arrives as `reconnecting` carrying an error string, which the client draws as `⚠ reconnecting`. Saying `no network` means deciding which errors count as the network rather than as Slack, and that is his call, the way the expired line was. **Decided 28 dec by him:** connection failures only - DNS, dial, refused, timeout reaching Slack - with `⚠ reconnecting` kept for everything else including a Slack 5xx, and if the sidecar's errors cannot be told apart cleanly the single reconnecting line stays rather than guessing at a substring. **Built 28 dec** (review-log 519): `offlineState` in `sidecar/api.go` classifies DNS, dial and deadline failures through `errors.Is`, both places the socket loop reports a failure choose their state through it, and the client maps the state to `SessionState::Offline`, whose status word is `no network`. `api_test.go` holds the classification and two frame tests hold the words. Nothing is left on this row. |
| ~~5.2 rule 1: the thread opens over the main pane below 120 columns~~ **fixed 28 dec** (review-log 520) | 5.2 says that below 120 columns the thread pane "opens *over* the main pane instead of beside it". The build split beside it whenever the list was 64 columns or wider, and showed the thread alone below that. | **closed:** the branch is on the window's width, `draw_main` takes it, and the list is cleared with `Clear` before the pane draws, because a style leaves the list's symbols in place under the pane - which is what put a message stamp on the thread header. The pane also paints its whole rect now. |
| ~~the `↵` marker at the narrowest window~~ **fixed 28 dec** (review-log 521) | 5.2 rule 5: "below 40 columns the composer shows one line with a `↵` marker". At 20x6 - the smallest window the app draws at all - the frame shows `▌ Message #genera` and no marker: the placeholder is clipped at the width and the marker sits past it. Seen on the built exe on 28 dec (`--fake fixtures\rich.jsonl --keys "tab" --dump-frame 20x6`); 40 and 60 columns are clean. | draw the marker first at a fixed right column and fit the text to `width - 1`, the way the help row already does. Small, and it only shows at the minimum size, which is why it has not come up. |
| **Activity mention rows** | the activity pane draws unreads and threads; mentions need Slack's own search modifier, which is not written down anywhere in the tree. | one live `search` with the modifier, then a third row kind. Handover item 2. |

| ~~`disconnect`~~ **not a gap** | never sent, and deliberately: quitting closes the pipe, which drops every connection the same way. | nothing. It is a row on the parity page because it is answered and not sent, not because anything is missing. |
| ~~the drafts list has no local half~~ **fixed 27 dec** | `ui-spec.md` 1.x says drafts sync to Slack's cloud drafts "only if the workspace has them; otherwise local, and the draft list says `on this device`". `draw_drafts` reads `app.cloud_drafts` and nothing else: a workspace without cloud drafts gets `no drafts` while half-written messages sit in `app.drafts`, one per channel, unlisted. | the pane merges the two lists, labels the local ones `on this device`, and `enter` on one puts it back in the composer. The local list already exists; nothing draws it. |
| ~~three diagnostics fields the sidecar does not send~~ **fixed 28 dec** (review-log 480, 482, 483) | `ui-spec.md` 10.16 asks for the current RSS of both processes, the event queue depth, the last 20 errors with codes, and image cache bytes. `runtime.go`'s `diagnostics` sends none of the four: it sends one `last_error`, a `caps` block, and a `cache` object that is the sidecar's own users/counts cache (drawn as `2 fields`). The client's own image cache (`app.previews`) has a budget and knows what it holds, so that one row could come from this side. | three sidecar fields - `rss_sidecar`, `rss_client` (or the client reads its own), `queue_depth`, and an `errors` array with codes - plus one local row for the image cache's bytes. The pane draws whatever arrives, so no client change is needed for the first three. **Corrected 27 dec:** the image cache row is drawn now - this side owns that cache, so `App::diag_lines` adds `image cache  N KB of M KB, K pictures` and `y` copies it with the rest (review-log 420); **Corrected 28 dec:** two of the three are closed - the sidecar keeps the last 20 errors and sends them as `errors`, and it reports `queue_depth` from the socket's frame queue, and the pane draws both (review-log 480). **Corrected 28 dec, again:** the last row is closed on the sidecar's half - `rssKB` reads the process's own working set through psapi and the reply carries `rss_sidecar` in kilobytes, drawn as `rss  N KB` (review-log 482). **Corrected 28 dec, third time:** the client's own half is closed too - `crates/oblak-tui/src/rss.rs` reads this process's working set through the same psapi call, declared locally rather than pulled in as a crate, and the pane draws `rss  N KB` (review-log 483). 10.16's diagnostics list is now fully sent and drawn; what it never had is a number the client could invent, and it does not. |
| ~~a paste is not a paste~~ **closed 27 dec** (review-log 425, 426) | the event loop answers `Event::Key` presses and nothing else (`main.rs:377`), so a terminal that reports a paste as `Event::Paste` has the text dropped, and a terminal that sends it as keystrokes types it in, newlines included - pasting three lines into the composer sends the first one. 10.19 and 10.7 both promise pasted paths. | **closed:** `Event::Paste` is answered and `keymap::paste` puts the text where the keys would have put it (review-log 425), and bracketed paste is asked for at startup and released on the way out (426), so a pasted block arrives as one event and is not sent until Enter. What is left is not code: one try on his terminal, because whether it honours the request is a fact about the terminal. |
| ~~drag and drop~~ **fixed 27 dec** (review-log 436) | 10.19: "Drag-and-drop paths arrive here as if they had been typed". The client has no drop handling: this holds only on a terminal that types the path when a file is dropped onto it. | nothing on this side can do better without a window of its own; either the spec sentence says "on terminals that type the path", or it goes. **Decided 27 dec:** the sentence says it, in 10.19 and on the surface table. |
| ~~the reaction detail pane is not paged~~ **fixed 27 dec** (review-log 436) | `ui-spec.md`'s surface table says the pane shows "Who reacted with what, paged". The pane draws every reaction and every name in one box, and the `reactions` answer carries no `next_cursor`, so there is nothing to page by. A message with forty reactions and forty people each is one tall box. | either the sidecar pages `reactions.get` and the pane grows a cursor, or the table drops the word. Nothing else in the client assumes the cursor exists. **Decided 27 dec:** the pane stays as it is and the spec's word goes; a tall box is honest, a cursor nobody asked for is not. |
| ~~the person card's presence and local time~~ **fixed 27 dec** (review-log 436) | `ui-spec.md` 10.9 draws `● active` and `local 14:32` on the card. `person{user_id}` carries no presence flag and no UTC offset - `timezone` is Slack's label (`IST`), which no arithmetic turns into a clock time, and presence arrives only on DM rows (`PresenceChanged`), not on a person. | either the sidecar reads the offset from the person payload where Slack exposes it and asks `users.getPresence` for the card, or 10.9 drops the two lines. The label the card draws today (`timezone IST`) is what the wire has. **Decided 27 dec:** 10.9 drops both lines instead. Presence stays on the DM rows, where the wire does carry it, and the card prints the timezone label it has. |
| ~~emoji skin tones~~ **fixed 27 dec** (review-log 428) | `ui-spec.md` 10.6: "`1`-`6` on a highlighted emoji pick a tone; the choice is remembered for the session". Nothing in the tree reads a tone key or holds a tone, and now that the overlay takes typing, `1`-`6` go into the query line like any other character. | a tone field on the overlay, the six digits handled before the query arm, and the tone applied to the families that carry one - which means listing those families by name rather than guessing at a suffix. |

| ~~the 10.12 action menu~~ **built 27 dec** (review-log 437) | `ui-spec.md` 10.12 draws a compact list next to the message, opened by `⋯` or `Ctrl+Enter`, with a row per action. Nothing in `crates/` draws it and neither key is bound: `Ctrl+Enter` falls through to the do-nothing arm and `⋯` is not a key. Every action in the list works as its own 8.4 key (`r`, `t`, `y`, `l`, `p`, `e`, `⌫`), so what is missing is the menu, not the actions. | a decision first: build the menu as 10.12 draws it, or change 10.12 to say the actions are the 8.4 keys and there is no menu. Building it is a pane, a key and a test; amending it is one section of the spec. Left open rather than chosen here, because the brief's own wording is what 10.12 came from. |
| ~~quoting a selection~~ **fixed 27 dec** (review-log 433, 434, 435) | `ui-spec.md` 8.5 says `Alt+Enter` sends to a thread and "quotes the selection". The send half is built (398); nothing quotes anything into the draft, and there was no selection to quote - the draft was a plain string with no cursor. **Step 1 is done** (review-log 433): the draft has a caret (`App::caret`, `None` for the end), `Left`/`Right`/`Home`/`End` move it, every write goes through `draft_insert`/`draft_insert_char`/`draft_backspace`/`draft_set`, and `composer_line` draws the caret where the next character lands. | **Done in three steps, and the row said "what is left" long after it was not:** 433 gave the draft a caret, 434 the anchor with `App::selection` and the three insert helpers deleting the range before anything lands, 435 the quote - `> ` prefixed lines above the words being sent, on `Alt+Enter`. The one thing 8.5 does not get is quoting from the message list: the only selection this client has is in the composer, and 435 says so. |

**app blocks left this list on 27 dec** (review-log 393). The row said nothing in `crates/` read `blocks`; the sidecar now counts the interactive ones and sends the count, and the row draws `app buttons can't be pressed from oblak` under a message that carries one. What it does not do is answer a button, which is the spec's own decision, not a gap.

**Sign out left this list on 27 dec.** It said the sidecar had no `logout` arm; it has had one
since review-log 333, and the client's settings row - `sign out <team>`, press twice - landed in
364. The row was stale for a day, which is the drift this page exists to catch and did not.

**Notification settings left this list on 27 dec** (review-log 374). The row said the names "only a
live session can give"; the sidecar has answered `prefs` from Slack's `users.prefs.get` for a while
and the client was the side that never asked. The pane asks now and draws a switch per boolean
preference whose name says notification, so a login is needed only to curate the labels.

**Activity mentions stay.** The mention search modifier has to be seen against the real team.
Handover item 2.
## the store wiring, in the order it has to happen

`Store` bounds rows per channel (200 default, 2000 hard cap) and channels per process (eight), and
the paint path reads it: the pane draws `store.channel(open_id).rows()`, with no second list beside
it. This entry opened as "the store is a structure nothing reads"; it is closed (review-log 352). The
steps, smallest first:

1. Done (review-log 334): `ChannelWindow::insert_older` evicted the oldest rows, which for a page of
   older history means dropping the page it was just handed. It evicts the newest now, and `place`
   is the shared insert that does not evict, so each caller chooses its own direction.
2. Done (review-log 335): `oblak_store::cap_rows` is the one rule, and `apply_open`, `apply_history`
   and `message_new` all go through it - paging back keeps the top, a live message keeps the bottom,
   and the cursor lands on a row that exists.
3. Done (review-log 349, then 352): `App` holds the `Store`, `apply_open`, `apply_history` and
   `message_new` fill it, and the pane reads it - `messages()` answers
   `store.channel(open_channel_id()).rows()`, and `App.messages` is gone. Rows go in through
   `set_messages` (a page) and `push_message` (one live message into its own channel's window, so the
   window owns the cap); a row changes through `ChannelWindow::edit` keyed by ts, which is how the
   reaction event and the message edits land. The pane's cap is the window's, and `App` opens its
   store at `HARD_CAP`, which is what the pane held before the switch. Counted before the pass
   (review-log 350): 133 lines touched `app.messages`, 62 touched `msg_cursor`, and the cursor did
   not move - it is a position over a window, not a row in it. `the_store_holds_what_the_pane_draws`
   is the test that the store's window and the pane's rows are the same after each of the three
   paths.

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
- **The sidecar's caches are fixed-size.** This used to be a reading of the Go source because
  `test_sidecar_cache_cap` and `test_queue_overflow` were unwritten. They were never unwritten;
  they were called something else. The caps are held by `cache_test.go`, `caps_test.go`,
  `capstable_test.go`, `kindscap_test.go`, `pagelru_test.go`, `peopleorder_test.go`,
  `presence_test.go` and `scale_test.go`, and the queue's behaviour under a stuck writer - it must
  not block and must start dropping - by `emitstall_test.go`. That is now a tested claim, not a
  reading.

Three are not checkable from here: render-only-visible-rows and decode-only-visible-images
are true by construction in the list and image cache but have no test that fails when broken,
and "never fetch to fill a list" is true only because nothing fetches at all - see the first
gap above, which is the other side of the same coin.

## what is not on this list, and why

- **The look.** Every pane, spacing and glyph is the interim drawing and is expected to be
  replaced. A gap that is only visual is not a gap in what the client can do.
- **Unphotographed panes.** There are none left of the ones this page used to name: 10.4's thread
  pane was photographed in 354, 10.12's edit, delete and reactions box in 360 and 361, and 7.3's
  confirmations in 359. What is still unphotographed is listed on `ui-coverage.md` itself, row by
  row, rather than summarised here where it can go stale.
- **Anything needing a live login.** Six items are in `docs/live-session-handover.md` with
  what each needs and what to check the moment a session exists. They are not repeated here
  except where they are also functional gaps, which is why login, notifications, sign-out and
  mentions appear above.
