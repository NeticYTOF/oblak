# what the client never sends

Every command the sidecar answers is on `docs/sidecar-coverage.md`. This page is the
other direction: the commands the UI never names, and why. It exists because "26
never sent" is a number, and a number is not a work list.

Two rules keep it honest, and `the_parity_page_lists_what_the_client_never_sends`
holds both: every command on this page is a real `case` in `sidecar/ipc.go`, and
none of them is named in `crates/oblak/src/main.rs`, which is where every command
the client sends is written. The day one of these is wired, the test fails and this
page has to change with it.

## aliases: nothing to wire

The sidecar answers several names from one arm. The client sends one of them, so the
rest are not gaps.

| command | why it is not sent |
| --- | --- |
| `channels_page` | same arm as `channels`, which the client sends |
| `subscribe_thread` | same arm as `follow_thread`, which the client sends |
| `prefs_get` / `notify_settings_get` | same arm as `prefs` |
| `prefs_set` / `notify_settings_set` | same arm as `set_pref` |

## not wired, and what it would take

Ordered by what a person would miss first.

| command | what wiring it would take |
| --- | --- |
| `set_topic` | a prompt in the composer, like the path prompt: a key on a channel, type the topic, enter sends it, then `sidebar` again so the header shows it. The header already draws the topic. |
| `channel_info` | a pane or a line: topic, purpose, member count for the channel on screen. `members` is already sent, so the count half is there. |
| `rename_channel` | the same prompt as `set_topic`, on the name, with the same `sidebar` refresh. |
| `create_channel` | a prompt for the name, then the browser refreshes with the new channel in it. |
| `search_files` | the search pane already has a kind (`messages`, `files`); this is the second kind, and `search` already takes `sort`. |
| `invite` / `kick` | a person picker on the member list, with a confirm for `kick`, which is destructive. |
| `archive_channel` | a confirm, like `leave`, and the sidebar again after it. |
| `own_profile` | one line somewhere - who this session is signed in as. Cheap, and it is what a person checks when the wrong account is open. |
| `usergroups` | nothing draws them yet: a mention of a group is a different thing from a person, and the composer's `@` completion would need them to be right. |
| `connect_all` | the client connects one workspace at a time. This is what a picker with more than one workspace would use, and the picker exists but switches rather than connecting all. |
| `upload_begin` / `upload_commit` / `upload_finish` / `upload_cancel` | two protocols, not one. `upload` is a one-shot call that takes `paths` and runs `s.m.upload` (`sidecar/ipc.go:363`); these four are the step-by-step one - begin, then commit or finish with an `upload_id`, or cancel. the client only sends `upload`, so nothing here can drive a half-finished upload. which of the two carries the percent the upload line draws is not established by this page. |

## the two that need a session, not code

`prefs` and `set_pref` have no row above because the client does not send them and
the reason is not code: what Slack calls each notification preference is unknown
until a live session answers it. That is the first item on
`docs/live-session-handover.md`.
