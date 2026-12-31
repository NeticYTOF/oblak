---
id: ui-defects
type: doc
---

# Visible-quality gaps, ranked

The list a screen-by-screen review produced on 30 dec, from reading the code only. It was never
written into the review log, so entry 692 named the six it closed and left the rest as numbers with no
text. This file is that list, recovered on 30 dec from the round's own report, so it cannot be lost
again. Line numbers are in `crates/oblak-tui/src/ui.rs` unless another file is named, and they were
right when the review was made, not now.

Closed: all fifteen. Review-log 701 closed 2, 3, 4 and 8, and 702 closed 5, 7, 11, 12 and 13. The five of
702 were checked by reading only.

## 1. The sidebar never scrolls. closed
Rows past the bottom of the window were never drawn, so dms at the end of a long list could not be
seen, and the cursor walked off the bottom with them. `:429-436`.

## 2. Opening most overlays erases the conversation. closed
Help, switcher, person card, settings, attach and ten others never draw the messages behind them.
With a look on, the scene's shapes stay but are recoloured to `dim`, a text-strength ink, so the box
sits in loud blotches. The react picker does draw the messages but flattens the selected row's
background. The workspace name and the last three sidebar rows stay fully lit. Branches at `:460-576`,
fills at `:697-700` and `:793-796`; spec 7.1 says the outside is dimmed. Fix: call `draw_messages`
before the overlay branches and replace both fills with `paint::veil` toward `ground`.

## 3. The composer has no caret, and a long line hides what you type. closed
With the caret at the end, which is the normal case, none is drawn. A one-line draft is cut at its
end, so past the pane's width the new words do not appear. `:5308`; the comment at `:5266` says it is
tail-fitted but only multi-line drafts are. Fix: `fit_tail(draft, room - 1)` plus a caret while the
composer has focus, and the empty draft at `:5610` needs it too.

## 4. The thread pane shows raw slack ids as names. closed
Authors read `U07ABCDEF` instead of `alice`. `:3514` uses `user_id` directly; the main list uses
`name_of` at `:4229`. Fix: use `app.name_of(id)`, and include thread authors in `App::unnamed`
(`app.rs:2140`) or people who only replied in the thread stay as ids.

## 5. Thread replies are cut to one line. closed
In a 40-column pane that leaves about 25 columns of words and no pane key opens the rest. There is no
time on any row. The window counts messages, not lines, so reaction lines push the newest replies off
the bottom. `:3500`, `:3523-3539`. Fix: wrap the body with the existing `wrap`, then trim lines from
just under the root until the pane fits.

## 6. The composer names the wrong destination. closed
With a thread open it said `Message #general` while enter posted to the thread; a dm read
`Message #alice`. `:5590-5594`, spec 10.4 draws `Reply...`.

## 7. Messages from before today have no time. closed
Every row under a `-- Dec 23 --` rule repeats `Dec 23`, and the hour appears nowhere. `:5211-5216`;
spec 4.5 asks for `Tue 14:32` this week. Fix: a branch for the last seven days that prints weekday and
clock.

## 8. Message text starts in a different column for each sender. closed
The name is cut to 12 columns but never padded, so the left edge of the text is ragged. The thread
pane does the same. `:4232`, `:3515`. Fix: `pad(&fit(&who, 12), 12)`, and the same with 10 in the
thread.

## 9. All the header counts are in the mention colour. closed
`48 members - 0 pins - 12 below` was drawn in the alert red, or the accent in a look, so a real
mention did not stand out. `:3677`.

## 10. The open channel's name is dim. closed
Once read, the channel you are in had the same grey name as the others. `:390-397`, spec 4.2 asks for
`text`.

## 11. Every overlay is 80% of the window wide, in three tones. closed
At 200 columns a five-line person card is 160 wide, and the 20-column emoji grid sits at the left of a
box that size. Inside, the frame is `raised`, the head `ground` and the body `panel`, so in a look it
reads as a tinted ring around a hole. Width at `:715-722`, tone at `:771`, each pane's head row. Fix:
cap the width at about 72 (40 for emoji, per 10.6) and use one background for frame, head and body.

## 12. The cursor leaves the visible list in three pickers. closed
Switcher: past the last visible row the selected row is always one below the box. Emoji grids do not
scroll, so workspace emoji past the box are unreachable by eye. `@` and `#` completion draw six rows
but the cursor goes further. `:2796`, `:3115`, `:3214`, `:5660`. Fix: `height - 3` in the switcher and
the existing `window_top` in the other two.

## 13. Selection is ragged or barely visible. closed
The highlight stops where the words stop in the switcher, the files, people and channels results and
completion. The emoji cursor is only a tone change, about 1.1:1 in slack dark. `:2830`, `:3907`,
`:3959`, `:5662`, `:3104`, `:3203`. Fix: `fill_band` on selected rows, and start the picked emoji cell
with a block glyph.

## 14. The first-run screen is stuck in a corner. closed
The text started on the top row at column 31, beside an empty space where the sidebar would be, and
the status message appeared twice. `:74`, `:203-246`.

## 15. The person card is headed by an id. closed
The title was `person - U07ABCDEF` with the name as one row among the facts, and the status emoji was
dropped. `:2705`, `apply.rs:806`.

## Found by round 702. closed
Not in the review's list. All five were closed in review-log 703, checked by reading only.
- The thread drew a deleted message's text. closed
- The groups and files boxes and the member and invite lists in channel info never scrolled. closed
- A long channel browser list was one row too tall and lost its footer. closed
- A reply taller than the thread pane showed only its first pane-full. closed
- A custom emoji's name was cut in a narrow grid instead of falling back to `⌗`. closed

## Left after round 703. closed
All three were closed in review-log 704, checked by reading only.
- `e` on your own deleted message put its text in the composer. closed
- `k` into a long reply from below landed on its first line and not its last. closed
- `Alt+↑` and `Alt+↓` moved the sidebar's cursor from panes where it is not drawn (found by 700). closed

## Found by round 704. closed
- A refused send lost its words when newer ones were kept at the same place (`send_refused`, `app.rs`). closed in
  707, by reading only, and the same for a send that never left and for the words of a deleted message's edit
- `y` on a deleted message copied the words its row withholds (`keymap.rs`). closed in 705, by reading only
- An edit stayed open when its message was deleted. closed in 705, by reading only
- An edit refused because its message was gone said its words were kept with the message, where `e` does not
  reach them. closed in 705, by reading only

## Found by round 705. closed
- Words of an edit that is not open when its message is deleted stayed with it, out of reach (`edit_lost`,
  `app.rs`). closed in 706, by reading only, for every delete the client is told about
- A delete made outside this client left the row and its words on screen (`apply.rs`). closed in 705, by
  reading only
- A mention in a background workspace raised a toast over the open one, and a background send cleared its upload
  line. closed in 705, by reading only
- A reaction, a read mark, typing or presence in a background workspace landed on the open one. closed in 706, by
  reading only

## Found by round 706. closed
- A dm the sidebar does not list showed its id as its name (first noted in 698). closed in 706, by reading only
- An edit put away stays out of reach when its message is deleted while the socket is down or its workspace is not
  connected: nothing tells the client. closed in 714, by reading only: the next page of its channel or thread
  does. What such a page cannot tell is under `Found by round 714`
- Anyone's added reaction is marked as yours, and your own is counted twice when Slack's echo arrives
  (`reactions_changed`, `apply.rs`). closed in 713, by reading only

## Found by round 707. closed
- For a moment after a switch the client took messages by the old workspace's user id (`self_id`, first noted in
  697). closed in 707, by reading only
- A sidecar restart after a sign-out asked for the workspace signed out of (first noted in 697). closed in 707, by
  reading only
- After a sign-out only `r` and `ctrl+q` work, and `r` asks for the workspace that is gone (`keymap.rs`, `main.rs`).
  closed in 713, by reading only: `r` asks what is stored, and the other keys say what works
- A message on its way when the sidecar dies is forgotten, and nothing says so (`connection_lost`, `app.rs`).
  closed in 713, by reading only: still forgotten, by his ruling, and the status line says so

## Found by round 713. closed
- `⏎` on the first-run screen asks which workspaces are stored and does not connect to one it finds: after a
  login in a terminal, oblak has to be started again (`apply_workspaces`, `apply.rs`). closed in 714, by reading
  only
- Taking back your own reaction leaves the count one too high when the page's list of who reacted did not name
  you, which can happen on a message with very many (`reactions_changed`, `apply.rs`). closed in 714, by reading
  only
- The same sentence said again while it is still up did not start its eight seconds again (`tend_status`,
  `app.rs`). closed in 714, by reading only

## Found by round 714. closed
- A message deleted before its page was loaded was drawn as one with no words: the client read `is_deleted` and
  the sidecar sends `deleted` (`WireMessage`, `apply.rs`). closed in 714, by reading only
- `⏎` in the composer of a channel you have not joined did not join it, as the pane says it does: with words it
  tried to send them, and without any it did nothing (`keymap.rs`). closed in 714, by reading only
- An edit put away stays with its deleted message when the page cannot show that it is gone: the message was
  older than everything on the page, or nothing else is left on it (`edits_gone_from`, `app.rs`). closed in 716,
  by reading only: a page that starts where the channel or the thread does says it, and so does each older page
  he scrolls back to. What is left of it is under `Found by round 716`
- On a message with very many reactions, a page that lands between your own reaction and Slack's echo of it
  makes the echo count as well (`reactions_changed`, `apply.rs`). closed in 716, by reading only

## Found by round 716. closed
- A channel joined from its own pane stayed out of the sidebar until the list was asked for again
  (`channel_upsert`, `apply.rs`). closed in 716, by reading only
- A page from the sidecar's cache said the channel does not start there, whatever was true (`history`,
  `runtime.go`). closed in 716, by reading only
- An edit put away of a reply stays out of reach when its whole thread is gone, root and all: there is no page of
  such a thread, only a refusal, and a refusal does not say which thread it is about (`apply_thread`,
  `apply.rs`). closed in 717, by reading only: the request is remembered with its thread, and the words go to the
  channel's composer
- A page Slack made before your own reaction and that lands after it, on a message with very many, leaves the
  count one too low until the next page (`settle_reactions`, `app.rs`). The page does not say when it was made.
  closed in 718, by reading only, in the sidecar: a page that was on its way when the reaction was told is asked
  for once more. What is left of it is under `Found by round 718`

## Found by round 717. closed
- The switcher and activity drew their counts, and activity its times and its message cursor, on the old rules.
  closed in 717, by reading only
- When an older page of a thread is refused, `thread_paging` stays set, so the pane does not ask for older replies
  again until it is closed (`apply_one`, `apply.rs`; `keymap.rs`). Older than 705. closed in 718, by reading only:
  the request is remembered, and its refusal or a lost sidecar ends the wait
- The line being typed on was marked four ways, `accent` was on heads and on what is open, workspace and settings
  rows were `dim`, and the switcher had no name in its border (717's list for the owner). closed in 718, by
  reading only

## Found by round 718. open
- The emoji boxes take letters from the start and did not show the line they go to until the first one
  (`draw_emoji`, `draw_react`, `ui.rs`). closed in 718, by reading only
- The file picker shows what is typed in its border, as `pick a file [lo]`, and has no line and no caret
  (`pick_head`, `ui.rs`). It is the one box left that does not mark where typing lands. closed in 719, by reading
  only
- A message that arrives or is sent while its channel's page is on its way drops the kept page, and the page then
  lands and is kept without it for up to `pageTTL` (`history`, `runtime.go`). 718 closed this for your own
  reactions only. closed in 719, by reading only: a page that crossed anything told about its channel is asked for
  once more, and kept only if nothing crossed that ask
- When Slack refuses the second ask for a page, the first is shown, and the reaction count on it can still be one
  too low until the next page (`settledPage`, `runtime.go`). still open after 719, on purpose: the page cannot say
  which side of the reaction it is from. It is not kept, so the next open asks again. read again in 723 and left
  open: that is true only where Slack cut the list of who reacted. A whole list says whether you are on it, so
  there the count could be put right from the page, as `withReaction` (`cache.go`) does for a kept one. That is
  half of the case, so it was not done alone. The other half is the one under `Found by round 719`. half closed
  in 724, by reading only: where the list is cut, the message is asked about by itself after the page
  (`settlePage`, `reactionsettle.go`). still open where the list is whole: 724 asks nothing for a whole list, and
  such a page made before the reaction is one too low until the next page. It needs no request, only the page's
  own list and what we were just told. closed in 725 where the list is whole, by reading only: the client puts the
  count right by one, for a minute after the reaction (`settle_reactions`, `app.rs`). What is left: where the list
  is cut it still rests on `reactions.get` giving everybody (724), and a page without the emoji at all is under
  `Found by round 725`

## Found by round 719. open
- A page, a thread or a list asked for before a switch of workspace landed in the one after it: only events named
  their workspace, and replies did not (`reply`, `ipc.go`; `apply_one`, `apply.rs`). closed in 719, by reading only
- The answer to an upload is `{files: 1, file_ids}`, and the client takes any answer with `files` in it for the
  channel's file list, so an upload that worked opens an empty files pane (`apply_one`, `apply.rs`; `upload`,
  `runtime.go`). closed in 720, by reading only: the listing is the answer whose `files` is an array
- A reply that arrives while its thread's page is on its way can be missing from the pane until the thread is opened
  again: a thread's page is asked for again only for your own reactions (`thread`, `runtime.go`). closed in 720, by reading only: the reply is kept and put back on the page when it lands
- An event sent in the moment between the last look at a page and the page's line being written is before it on the
  wire and not on it, so the pane can miss it. The kept copy is dropped, so the next open has it (`history`,
  `conversationOpen`, `runtime.go`). left open on purpose in 720: the event and the page are written on different
  goroutines, and the page's line is written after its own last look, so nothing the sidecar holds closes it
- On a message with so many reactions that Slack cuts the list, a page Slack made without your reaction, though it
  was asked for after it, still shows one too few until the next page (`settle_reactions`, `app.rs`). read again in
  723 and left open: nothing on such a page tells it from one that has your reaction. `reactions.get` might: the
  sidecar asks it with `full=true` (`reactionsGet`, `api.go`), and a list that is really whole would settle both
  this and the refused second ask above. Whether Slack sends a whole one is not known here. To find out, press `R`
  on a message with very many reactions: the box counts the people Slack named, the row has Slack's own count, and
  if the two are the same the list is whole. It would cost one more request for such a message, after your own
  reaction only. closed in 724, by reading only, and only if that list is whole, which is still a guess: the
  message is asked about after such a page, and an answer that does not name you changes nothing

## Found by round 724. open
- On a message with very many reactions, somebody else's reaction can be in the answer `reactions.get` gives and
  come over the socket after it, and is counted twice until the next page (`apply_settled`, `apply.rs`;
  `settle`, `reactionsettle.go`). A page has the same gap. The answer does not say when it was made

## Found by round 725. open
- When yours is the first of an emoji on a message, a page made before it has no such emoji and no list to put
  right, so it lands without your reaction until the next page (`settle_reactions`, `app.rs`). The client could add
  the emoji with a count of one, from what it was just told. 725 was for the lists that are there. closed in 726,
  by reading only: it does that, for a minute after the reaction

## Found by round 726. closed
- The picker sends `thumbsup`, and Slack can call the same emoji `+1`. If its echo does, your one reaction is on the
  row under both names until the next page (`reactions_changed`, `apply.rs`), and `own_reaction` (`app.rs`) keeps two
  notes of it. 726 compares the emoji and not the name, but only where it puts one on a page: the rest of
  `settle_reactions` still goes by name. That Slack answers with `+1` was not checked here. closed in 727, by
  reading only, for the pairs this repository records: `same_emoji` (`emoji.rs`) says whether two names are one
  emoji, and every match of a reaction by name in the client asks it. Grounded: `thumbsup` and `+1`, and the four
  glyphs with two names in `OTHER`, are each one emoji. A guess: that Slack answers with the other name at all, and
  that it never sends both on one message, where the row adds the two counts

## Found by round 727. open
- A pair of names that is not in the table (`SAME`, `emoji.rs`) is still two reactions on the row. Which others the
  picker and Slack disagree about is not known here. `thumbsdown` and `-1` are the likeliest: only `-1` is written
  down. To find out, react from the picker's search and read the name in Slack's echo. closed in 728, by reading
  only, for every pair the `emojis` crate or `OTHER` draws as one glyph: `same_emoji` asks for the glyph as well. A
  name Slack has that neither knows is still its own reaction
- The sidecar still goes by the exact name (`withReaction`, `cache.go`; `reactionKey`, `reactionsettle.go`). If
  Slack's echo has the other name, a kept page that has our reaction already can get it a second time, and the row
  adds the two up. A cut list noted under one name is not asked about after a reaction of ours under the other. closed in 730, by test: `canonEmoji` and `sameEmoji` in `emojiname.go` mirror the client's five
  pairs, every reaction key and every match in `withReaction` and `showsOwn` asks them, and an echo under the other
  name now lands on the reaction the page already has, keeping the page's own name for it

## Found by round 728. open
- A workspace's own emoji with a name the crate also knows, `party-popper` for one, is drawn as the crate's glyph and
  not as its name (`find`, `emoji.rs`). That was there before. Since 728 it is also counted as one reaction with
  `tada`, where a message has both (`same_emoji`, `emoji.rs`)
- A name with a tone on an emoji that takes none, `tada::skin-tone-2`, draws the same glyph as `tada` and is a second
  reaction, because a tone has to be the same (`same_emoji`, `emoji.rs`). Whether Slack ever sends one is not known
- The comment that describes reading a directory sits on `EMOJI` (`app.rs`), above the picker's own. closed in 730: it is `pick_entries`'s doc and sits on `pick_entries` again

## Just below the cut
- The composer still invites typing in a channel you have not joined (`:5593`). closed in 715 and 716, by reading
  only: it says `Join #general`, and `⏎` joins and then sends the words
- Emoji, attach and workspaces each show two titles (`:3234`, `:3300`, `:670`). closed in 712, by reading only

## Found by the visual pass, 708 to 712. closed
All by reading only.
- Below 80 columns `ctrl+b` moved a sidebar cursor that was not drawn. closed in 709
- A stored sidebar width left nine columns of words in a 30-column window. closed in 709
- A long message cut off its own files and reply count. closed in 708
- A thread did not say that a message was edited. closed in 711
- The attach picker lit another row than enter took once its list was narrowed. closed in 712

## Suspect, not sure
Settled by the visual pass, by reading only, and the last by 713.
- Scene against words: in a look, unselected reaction and card rows are not filled to the edge
  (`:4362`, `:4372`). May be deliberate. settled in 708: a row with words is paper to the edge
- The composer rule changes from `line` to the brighter `faint` in filter, search, attach and upload
  (`:5352`, `:5398`, `:5416`, `:5450`, `:5531`). settled in 710: `line` in every state
- `faint` is a readable text ink in every look, so the full-height sidebar and thread edges may be too
  strong. Spec 5.3 asked for that colour. settled in 709: `line`, and 5.3 says so
- Each look has its own line style, but overlays use plain square borders (`:769`). Spec 4.3 asked for
  square, and it predates the looks. settled in 712: the look's line, and square in the built-in palettes
- The help text for `r` says `enter adds, backspace removes` and never mentions reacting
  (`app.rs:86`). settled in 712
- Nothing appears to clear `app.status` after a while, but not every path was traced. settled in 713, by
  reading only: nothing did by time, and a sentence goes after eight seconds now
