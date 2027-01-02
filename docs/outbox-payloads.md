# the outbox, payload by payload

2 jan. `app.outbox` is the one path from a pane to the pipe: a card or a key pushes an ask, and the
loop sends it **verbatim** (`main.rs:349-356`, with `save_file` now the one exception). Nothing checks
an ask between the push and the wire, so a payload that is incomplete when it is pushed is incomplete
on the wire. This page compares every ask with what its handler reads.

Method: every `.ask(` / `.ask_and(` / `.asked(` / `.searched(` / `Do::Ask(` in `crates/oblak-tui/src`
was listed (80 sites), and each command's handler in `sidecar/commands.go` was read for the `in.X`
fields it actually uses.

## the class that is harmless, and why

**No handler in the workspace runtime reads `in.TeamID`** - the grep returns nothing. So the fact that
almost every ask goes out without a `team_id` (`history`, `mark_read`, `react`, `pin`, `delete`, `save`,
`invite`, `kick`, `open_dm`, `drafts`, and the rest) costs nothing today: the handler is a method on the
open workspace and already knows which one it is. It is worth knowing that this is luck rather than
contract - the payloads are complete because the handlers happen not to need the field, not because
anything requires it - and it is the reason the manager lineage would have failed on every one of these
asks while the workspace lineage does not.

## the one fault of the same shape as `save_file`

**`open_dm` loses the words.** `complete.rs:593` sends
`{"users": ids, "say": words}` when somebody types a DM and a message in one line. `args` has no `Say`
field (`client.go:33-69`), and `workspace.openDM` (`commands.go:1583-1585`) reads only `in.Users` and
returns the opened conversation. So the DM opens and the message is dropped - silently, because the
command succeeds.

The patch, once the tree is green: `openDM` takes `in.Text` and, after `conversations.open` returns the
channel, posts the message to it:

```go
func (w *workspace) openDM(ctx context.Context, in args) (interface{}, error) {
	out, err := w.changed(ctx, "conversations.open", form("users", strings.Join(in.Users, ","), "return_im", "true"))
	if err != nil || in.Text == "" {
		return out, err
	}
	channel := channelOf(out) // the id the open answered, the same field the client reads
	if channel == "" {
		return out, nil
	}
	return out, w.call(ctx, "chat.postMessage", form("channel", channel, "text", in.Text), nil)
}
```

and the client sends `text` instead of `say` at `complete.rs:593`, because `args.Text` is the field
every other message-shaped command uses. Two names for one intent is how this one hid.

## checked and correct

`history` (`channel_id`, `limit`, `before`), `mark_read` (`channel_id`, `ts`), `react`/`unreact`
(`channel_id`, `ts`, `emoji`, `others`), `pin`/`unpin`, `delete`, `permalink`, `invite` (`users`),
`kick` (`user_id`), `archive`, `leave`, `join`, `star`/`mute` (`on`), `notify` (`name`), `snooze`
(`minutes`), `set_presence` (`state`), `set_topic`/`set_purpose` (`text`), `rename` (`name`),
`create` (`name`, `private`), `remind` (`text`, `at`), `set_profile` (`name`, `text`), `set_status`
(`emoji`, `text`, `at`), `schedule` (`channel_id`, `thread_ts`, `text`, `at`), `save` with `at` (the
handler turns `at` into `date_due`, so `remind_at`'s "saved, and due ..." wording is right),
`mark_unread`, `subscribe_thread`, `add_bookmark`, `remove_bookmark`, `unschedule`,
`finish_reminder`, `delete_section`, `drafts`, `save_draft`, `delete_draft`, `open_dm`'s `users`.

## the five that were built a few lines above the ask

Checked afterwards, and all five are complete: `forward {channel_id, ts, to}` against `in.To`
(`commands.go:904-911`), `move {channel_id, to, id}` and `{channel_id, id}` against `in.To` and `in.ID`
(`:1555-1568`), `upload {channel_id, thread_ts, paths, text}` against `in.Paths`, `in.Text`,
`in.ChannelID`, `in.ThreadTS` (`files.go:196-228`), the card's `kick {channel_id, user_id}` against
`in.UserID`, and `subscribe_thread {channel_id, root_ts, on}` against `in.RootTS` and `in.On`.

One small thing in that last one: the card sends no `ts`, so `last_read` goes to Slack empty
(`commands.go:1242`). Whether Slack minds an empty `last_read` on `subscriptions.thread.add` is not
something reading settles; if it does, following a thread from the message menu fails while the key
works, which would be the `save_file` shape a second time.

## what this page is for

`save_file` was not a typo. It was the one ask in eighty whose payload was incomplete at the push, and
the reason it survived every field sweep is that both call sites spell every field they have correctly.
The check that finds this class is not "is the name right" but "does the payload have everything the
handler reads, at the moment it is pushed", and it has to be run on the queue rather than on the calls.

## the sweep in the other direction, and why it comes back almost empty

Every `in.<Field>` read by a handler in the sidecar's non-test files was collected - 36 of them - and
each was looked up as a `"snake_case"` key in every Rust source in the tree. One is never set:
`in.Under`, which `thumb` uses as the colour behind a transparent image (`files.go:332`). A thumbnail
drawn over the theme's background instead of the caller's is cosmetic.

So the payload surface is complete in the direction "the handler needs it, does the client send it".
Every fault found tonight is in the other direction or per path:

- **sent and ignored:** `open_dm`'s `say`, `history`'s `after`, and `save_file`'s missing `to_path`
  before it was fixed - the handler never read what the client wrote, or the client never wrote what
  the handler read.
- **per path:** `send_file` from a card versus from the key, the thread send versus the channel send,
  `open_dm` versus `history` for a channel, the composer versus the post path for `client_id`.

That is the useful shape of this result: a sweep for missing fields finds nothing, because the fields
are all there. What is missing is that two call sites for one action agree.
