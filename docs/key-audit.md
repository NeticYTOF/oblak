# the key audit

Every character key bound in `crates/oblak-tui/src/keymap.rs`, against section 8 of
`docs/ui-spec.md`. His bar for the polish pass: nothing looks unfinished and no key is a
mystery, so a key that is bound and not named in the spec is either named or removed.

`bound at` is the first production occurrence in the keymap, which is where the key is
read; a key that opens and closes a pane has both sites. `spec` names the section that
documents it, or `8.7` if this audit is what added it. `every_bound_key_has_an_audit_row`
walks the keymap's own source and fails when a bound key has no row here, so a new key
cannot arrive unlisted. It reads every single-character `KeyCode::Char('x')` literal in
the keymap's production half and looks for a row starting `| `x` |`; the space key is
written `Space`, because a table row cannot hold a blank one.

| key | bound at | what it does | spec | decision |
| --- | --- | --- | --- | --- |
| `Space` | 1499 | expand the collapsed attachment or long message under the cursor | 8.4 | keep |
| `#` | 427 | channel completion in the composer | 8.5 | keep |
| `,` | 178 | `Ctrl+,` only: settings | 8.2 | keep |
| `ctrl+q` | 206 | quit, from anywhere in the main window | 8.2 | keep: the one key that stops the client |
| `ctrl+b` | 210 | move the keys between the sidebar and the message list; from the thread pane it goes to the sidebar, not one step back | 8.2 | keep |
| `f2` | everywhere | the themes: moving tries one on, `enter` keeps it, `esc` puts the old one back | - | came with the merged frame, 2 jan |
| `f3` | everywhere | the scenery behind the glass, on or off | - | came with the merged frame, 2 jan |
| `alt+1` `alt+2` `alt+3` | main window | the rail: everything, only people, activity | - | came with the merged frame, 2 jan; the same three places a click on the rail reaches |
| `ctrl+k` | 308 | the quick switcher: type a name, `enter` opens it | 8.2 | keep |
| `?` | 189 | help, the keymap paged | 8.2 | keep |
| `@` | 414 | mention completion in the composer | 8.5 | keep |
| `A` | 1428 open, 783 close | activity: threads, mentions, unreads | 8.7 | named in 8.7 |
| `I` | 733 open, 733 close | channel info: topic, purpose, members, pins, bookmarks | 10.17 | a surface the spec did not have; added 26 dec |
| `E` | 1560 open, 1266 enter | rename the channel on screen, seeded with its name | 10.2 | one press, not two: a rename loses nobody's messages |
| `X` | 1410 arm, 1410 confirm | archive the channel under the cursor | 10.2 | two presses, like `x` leaving: archiving takes it from everyone in it |
| `ctrl+n` | 96 open, 1266 enter | create a channel: one line for the name | 10.2 | Slack's own binding for it |
| `m` | 548 open, 548 close | the member list inside the channel info pane | 10.17 | pane-local: it only means anything while `I` is open |
| `x` (info pane) | 548 arm, 548 confirm | remove the person under the member-list cursor | 10.17 | two presses; j/k move the cursor and disarm it |
| `a` (info pane) | 548 open, 1620 enter | invite someone: a picker over the workspace's people | 10.17 | everyone already in the channel is left out; the picker takes the keys while it is open |
| `a` (workspace picker) | 517 connect | connect every workspace the sidecar holds | 10.1 | one key: switching is one at a time, connecting everything is not |
| `/` | help | the keymap: searches it, esc takes the query back before it closes | 10.16 | keep |
| `ctrl+g` | everywhere | jump to the channel and message the last toast announced | 7.4 | keep |
| `alt+u` | channel | mark the open channel unread from the selected message; local until the next sidebar reply | 8.4 | keep |
| `left` | sidebar | close the section the cursor is in, remembered on this device | 8.4 | keep |
| `right` | sidebar | open the section the cursor is in, or the one closed last when it took the last row | 8.4 | keep |
| `right` | activity | expand the unread row under the cursor, the arrow 10.11 draws on the row (added 28 dec, review-log 484) | 10.11 | keep: a thread row is opened with Enter, not expanded |
| `tab` | thread pane | move the keys into the open thread pane, with the cursor on its newest reply (added 28 dec, review-log 486) | 5.3, 10.4 | keep: 5.3 gives the pane a cursor of its own |
| `esc` | thread pane | move the keys back to the main list and leave the thread open (added 28 dec, review-log 486) | 5.3, 10.4 | keep: `t` is the key that closes it |
| `j` / `k` | thread pane | move the pane's own cursor over the replies, which never moves the message selection behind it (added 28 dec, review-log 486) | 5.3, 10.4 | keep |
| `ctrl+d` / `ctrl+u` | thread pane | move the pane's cursor one page at a time (added 28 dec, review-log 486) | 5.3, 10.4 | keep |
| `g g` / `G` | thread pane | the first or last message in the thread (added 28 dec, review-log 486) | 5.3, 10.4 | keep |
| `/` | channel | the message list: filters the messages already loaded, offline; enter keeps the filter, esc clears it | 8.4 | keep |
| `alt+m` | sidebar, channel | mute or unmute the open channel on this device; a muted channel stops counting in the unread total and the title | 10.13 | keep |
| `:` | composer | the emoji picker, on an empty draft only: enter writes the shortcode into the draft. On a draft with words in it the key is a colon and nothing else, because a composer key that always opened a picker would steal a character (review-log 534) | 8.5 | keep |
| `a` | 1567 | attach a file by typed path, for one the picker cannot reach | 8.7 | named in 8.7 |
| `b` | 72 | `Ctrl+B` only: focus/toggle the sidebar | 8.2 | keep |
| `b` | 1371 | bookmarks pane (plain `b`) | 8.7 | named in 8.7 |
| `C` | 122 | channel browser, the one-key alias of `Ctrl+Shift+L` | 8.7 | named in 8.7 |
| `D` | 84 | `Ctrl+D` only: diagnostics, the same as `Ctrl+Shift+D` | 8.2 | keep |
| `D` | 92 | drafts pane (plain `D`) | 8.7 | named in 8.7 |
| `d` | 1533 | delete your own message, twice, which is the confirm; Backspace is the same key; `Ctrl+D` pages down one screen | 8.4, 8.7 | named in 8.7 |
| `e` | 1470 | edit your own message | 8.4 | keep |
| `f` | 373 | `Ctrl+F` only: search, from the composer | 8.2 | keep |
| `g` | message list | `g g` is the first loaded message | 8.4 | keep |
| `G` | message list | the last loaded message | 8.4 | keep |
| `T` | message list | set the topic of the channel on screen, from the prompt | 8.4 | named in 8.4 |
| `h` | 531 | on a settings row: the previous value | 8.7 | named in 8.7 |
| `i` | 1470 | person card for the message under the cursor | 8.7 | named in 8.7 |
| `j` | 313 | move down, in every list; `Ctrl+J` is a newline in the composer | 8.3, 8.4, 8.5 | keep |
| `k` | 149 | `Ctrl+K` only: quick switcher | 8.2 | keep |
| `k` | 1218 | move up, in every list | 8.3, 8.4 | keep |
| `L` | 106 | channel browser, the alias of `Ctrl+Shift+L` | 8.7 | named in 8.7 |
| `l` | 1521 | copy the message's permalink; on a settings row, the next value | 8.4 | keep |
| `M` | 138 | mark every unread channel read, pressed twice, which is the confirm | 8.7 | named in 8.7 |
| `m` | 1238 | mark the channel under the cursor read in the sidebar, or the channel being read in the message list (added 27 dec, review-log 442) | 8.3, 8.7 | keep |
| `r` | dead session | retry the connection after `couldn't reach slack`, sending `connect` and moving the state to connecting; while the session is dead every other key is nothing, and `ctrl+q` still quits (added 28 dec, review-log 611) | 10.1 | keep: a pane with no way to act on it is the mystery key 8.6 forbids |
| `n` | 1218 | next row with something unread | 8.7 | named in 8.7 |
| `N` | 1218 | previous row with something unread | 8.7 | named in 8.7 |
| `o` | 364 | attach a file in the composer, open the first attachment elsewhere | 8.2, 8.4 | keep |
| `ctrl+shift+g` | anywhere | the workspace's user groups, and `enter` puts `@handle ` in the draft | 10.24 | added 29 dec: a group is a handle to type, and the client only used `usergroups` to complete `@` (review-log 651) |
| `w` | message list | opens the first link preview's link in the browser, through the files pane's own opener | 10.22 | added 29 dec: the card draws a link and the row had no way to open it (review-log 646) |
| `F` | 641 | the open channel's files, paged, with the cursor the answer carried | 10.21 | new 28 dec |
| `p` | 961 | pin or unpin the message, `P` lists the pins | 8.4 | keep |
| `P` | 1406 | list the pinned items | 8.7 | named in 8.7 |
| `q` | 68 | `Ctrl+Q` only: quit, confirming if a draft has text | 8.2 | keep |
| `R` | 699 | reaction detail | 8.4 | keep |
| `r` | 1557 | react: the picker for the message under the cursor | 8.4 | keep |
| `u` | message list | the first unread message, where the `new` divider is; `Ctrl+U` is still up one screen | 8.4, 8.7 | added 27 dec: the divider was drawn and nothing reached it (review-log 439) |
| `t` | 1342 | open or close the thread | 8.4 | keep |
| `x` | 1245 | leave the channel under the cursor, with a confirm | 8.3 | keep |
| `v` | message list | the message's exact ts, author, thread and contents, in an overlay any key closes | 8.7 | added 27 dec: the list draws the clock and the name, and quoting elsewhere needs the ts (review-log 446) |
| `y` | 1485 | copy the message text | 8.4 | keep |

## what this found

Thirteen keys were bound and not in the spec's tables: `a`, `A`, `C`, `d`, `D`, `L`, `M`, `n`,
`N`, `P`, `f`, `h`, `i`. Every one of them does something real - a pane, an alias, a settings value, a
search prompt - so none was removed; they are named in 8.7 instead. Nothing bound does
nothing.

Named keys are outside this table on purpose: it walks `KeyCode::Char`, so `Shift+Enter` and
`Ctrl+Enter` - both bound, both listed in 8.5 and in `?` - have no row here and cannot be made to
have one without changing what the audit reads (review-log 438).

Four keys are bound only with `Ctrl` and each has its own row above, written `ctrl+q` and so
on, because the audit walks character keys and a modified one would otherwise have no row:
`Ctrl+Q` quits, `Ctrl+B` moves the keys between the sidebar and the list, `Ctrl+K` opens the
switcher, `Ctrl+,` opens settings. Only the `,` row was there; the other three were missing
while this paragraph said they were rows, which is what the count was covering for (review-log
576). `Ctrl+Enter` is bound only while the list has the keys - in the composer the same
keystroke is not the action list.

`g g`, `G`, `Ctrl+U`, `Ctrl+D` and `:` are bound, and each has a row above; `Ctrl+E` is bound too, to
`edit your last message` in the composer (review log 222). An earlier version of this paragraph called
all six unbound, which the table a few lines above it already contradicted - the rows are the record,
and this paragraph was left behind when 202 wired them.
