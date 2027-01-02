---
id: proposed-10.21-channel-files
type: proposal
---

# 10.21 channel files: a proposal, not the spec

the spec does not draw a channel-wide file list. `docs/ui-parity-gaps.md` names that as the reason
`files` is unsent, and says the page is a spec decision before it is wiring. this is the section i
would add, written in the spec's own voice so it can be accepted, changed or thrown away as one piece.
nothing is built behind it until he says which.

## why it is worth a screen

a channel's files are the one thing slack shows that this client cannot: `files` answers a channel
with a cursor (`ipc.go:716`, `runtime.go:2875`), the client already renders a file as a card on a
message (10.7), and the pane would let a person find the deck that was posted last week without
scrolling. it is also the last command on the parity page that is unsent for a reason other than a
missing session.

## the shape of the answer

`files{team_id, channel_id, cursor?, limit?}` answers `{files: [{id, name, mimetype, bytes, user_id,
created, permalink}], next_cursor?}`. `limit` defaults to 20 and the sidecar clamps it. there is no
total and no count: a pane that says `12 files` would be inventing a number.

## the pane

an overlay in 7.1's box, opened by `F` from the message list, titled `files · #channel`, closed by
`esc`. the box is centred, never wider than 80% of the window, and sized to its rows up to that cap.

one row per file: the name on the left, then the size, then the age, then who posted it, in that
order of giving way. the name is what a person reads first and what they search for, so it is the
last thing cut; the author is the first to go.

```
┌ files · #general ─────────────────┐
│  deck-final.pdf   2.4 MB  3d  alice│
│  budget.xlsx      88 KB   1w  bob  │
│  and 14 more                       │
│  ⏎ opens · j/k move · esc closes   │
└────────────────────────────────────┘
```

`j`/`k` move, `⏎` opens the file in the browser through its `permalink` (the same route 10.7 uses to
save a file, which the client already has), `y` copies the link, `esc` closes. there is no delete and
no upload here: upload belongs to the composer (10.19) and delete is a confirmation the spec does not
ask for.

## paging

20 rows is one page. `↓` on the last row asks `files` again with the cursor the last answer carried,
and the rows append under the ones already drawn, the way 10.8's search pages. `↑` at the top does
not page back: the cursor is forward-only, so the pane says `start of the list` there instead of
pretending.

while a page is on its way the last row says `loading more…`, and a page that comes back empty sets
`reached the end` so the ask is not repeated.

## states

- before the first answer: `asking the sidecar`, no count anywhere.
- empty: `no files in this channel`, and the footer keeps `esc closes`.
- an error: the sidecar's own words on one row, `esc closes` under it, and `r` asks again.
- a file whose name is empty: the title, and if that is empty too, its id. a row with no name at all
  reads as a broken pane.

## narrow windows

the row is one line and the fields give way in this order: author, then age, then size, then the name
is cut with a marked ellipsis. at 24x14 the pane shows the name and the size only, and the footer
drops `j/k move` whole before it touches `esc closes` (5.2, review-log 635). the head is a ladder:
`files · #general`, then `files`, and the box's own title carries the channel.

## what it does not do

- no previews, no thumbnails, no image decoding. 10.7's card draws the preview on a message; a list of
  forty files is not the place to fetch forty images.
- no channel picker: it lists the channel that is open, and `esc` then `o` changes that.
- no sort control. slack's order is slack's answer.

## the tests it would need

- the pane draws one row per file from a fixture, and the row's fields give way in the order above at
  40, 30, 24 and 20 columns.
- `↓` past the last row sends exactly one `files` with the cursor the answer carried, and a second
  `↓` with no cursor left sends nothing.
- an empty answer and an error answer each say their own words and keep the way out.
- a `ui-coverage.md` row for the pane, a `key-audit.md` row for `F`, `⏎`, `j/k` and `y`, and a
  `sidecar-coverage.md` row for `files`, since the client would send it at last.
- one live check, handover item: that slack's `files.list` answers a channel this client is in with a
  cursor, because everything above is written from the sidecar's own code and not from a real answer.

## what it needs from him

1. the key: `F` is free (the audit has no row for it) and `I` is channel info. `F` for files, or
   another key he prefers.
2. whether a channel file list is worth a pane at all, given slack's own is a search away.
3. if yes to both, this becomes section 10.21 of `ui-spec.md` and the build starts behind it.
