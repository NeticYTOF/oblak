# The protocol between the UI and the sidecar

Newline-delimited JSON over the sidecar's stdin and stdout. One JSON object per
line, UTF-8, no pretty printing, no length prefix. A line over 8 MiB is refused:
the sidecar swallows it to its end, writes an `error` event with code
`line_too_long`, and reads the next line. It used to stop reading, which ended the
process and every workspace on it because of one oversized frame. A line that is
not JSON is `bad_json` and is skipped the same way.

Three kinds of line:

```
{"kind":"cmd","id":12,"cmd":"history","args":{...}}      UI -> sidecar
{"kind":"reply","id":12,"ok":true,"data":{...},"team_id":"T1"}          sidecar -> UI
{"kind":"event","seq":4411,"event":"message_new","data":{...}}   sidecar -> UI
{"kind":"reply","id":12,"ok":false,"error":{"code":"ratelimited","message":"…","retry_after":30},"team_id":"T1"}
```

- `team_id` on a reply is the workspace its command named, on a refusal too. A command that
  named none has none on its reply. The UI can have switched since it asked, and its rule is
  (review-log 719): a reply that names another workspace fills nothing. One that names none,
  which is every reply of a sidecar from before 719 but `sidebar` and `diagnostics`, is taken
  as the open workspace's while this connection has sent events of no other, and is dropped,
  with a line that says why, when it has. What is about the process or the stored sessions, a
  saved file, a permalink and a plain `accepted` are good in any workspace.
- `id` is a UI-side integer, monotonically increasing, never reused.
- `seq` is a sidecar-side integer, monotonically increasing per process. A gap
  means events were dropped: the UI stopped reading its pipe long enough that the
  socket's queue filled, and each dropped event burns its number. Treat a gap as
  "reload, you missed something" - the same thing a reconnect means. A gap cannot
  mean the sidecar died, because a dead sidecar writes nothing.
- The UI sends one command at a time in order, and reads continuously. It may
  have several commands in flight; replies can come back out of order.
- Every command returns exactly one reply. Slow work does not hold the reply: the
  command returns `{"ok":true,"data":{"accepted":true}}` and the result arrives
  as an event. Commands that return data immediately (a page of history) return
  it in the reply.

## 1. Entities

The UI's own model. The sidecar normalises Slack's fields into these and never
passes a raw Slack object through.

```
Session
  team_id      string
  team_name    string
  team_domain  string        "hackclub" for hackclub.slack.com
  api_base     string        from auth.test url, ends in /api/
  user_id      string        our own
  user_name    string
  state        enum          connecting | live | reconnecting | expired | dead

Channel           one channel, as `channels_page` and the header get it
  id            string        C… / D… / G…
  name          string        "" for a DM, but its header has the name a sidebar answer gave
  user          string        who a DM is with; "" on anything else
  kind          enum          channel | private | dm | group_dm
  private       bool          Slack's own flag; `kind` is what it means
  member        bool
  archived      bool
  members       int?          Slack's num_members
  topic         string?
  purpose       string?
  pins          int?          header only; -1 when the count did not arrive
  bookmarks     int?          header only; -1 when the count did not arrive

A channel's unread state is not on this row: it comes from the counts reply, which is
the `Unread` row below, and a channel's section is the `Section` it is listed under.

Unread            one row of the counts reply, which is where unread state lives
  id             string      the channel or conversation it counts
  has_unreads    bool
  mention_count  int
  last_read      string?     Slack ts
  latest         string?     Slack ts
  is_muted       bool

User              a person, as a profile card and as a row in `people`
  id            string
  name          string        handle without @
  display_name  string        the profile name, else the real name, else the handle
  real_name     string?
  title         string?
  email         string?       only if the workspace exposes it
  is_bot        bool
  deleted       bool
  timezone      string?       Slack's label, e.g. IST
  status_emoji  string?
  status_text   string?
  avatar        string?       the 72px image, fetched only when drawn

Message           one row of a channel or of a thread
  ts            string        Slack ts, the identity of a message
  user_id       string?       null for bots/system
  user_name     string?       the name the sidebar already gave us
  text          string        raw Slack mrkdwn, stored as received; empty when deleted
  thread_ts     string?       root ts when this is a reply
  reply_count   int?
  reply_users   string[]?
  latest_reply  string?
  subtype       string?
  edited_ts     string?
  reactions     WireReaction[]
  files         WireFile[]
  blocks        int?          how many blocks are interactive; the blocks are not sent (review-log 393)
  cards         WireCard[]
  deleted       bool?         a tombstone: its text is not sent at all
  is_system     bool?         a join/leave/topic row, not something a person typed
  permalink     string?       built from the workspace domain, not fetched per row
  pinned        bool?         the message carried pinned_to, so no request was made

WireReaction      a reaction row, names already resolved
  name     string
  count    int
  users    string[]

WireFile          a chip, not the bytes: what a message's files list carries
  id       string
  name     string
  mimetype string
  size     int       bytes, as Slack reports them
  width?      the picture's pixel width, when the sidecar knows it
  height?     the picture's pixel height, when the sidecar knows it
  thumb    string?   URL, fetched only when the row is visible
  url      string?   the private URL, which `save_file` turns into a path

WireCard          a link preview or a bot card, flattened: no fields, no buttons
  title    string?
  link     string?
  text     string?
  service  string?
  image    string?

ThreadPage        what `thread` answers: one thread, paged
  channel_id    string
  root_ts       string
  replies       Message[]
  participants  string[]
  next_cursor   string?

There is no Thread row on the wire. A thread's reply count and unread state are the
UI's own, kept from the page it fetched; the only other thing said about a thread is
`ThreadUpsert{team_id, channel_id, root_ts, subscribed}`, when following one changes.

Section           one sidebar heading; whether it is folded is the UI's own state
  id            string?       Slack's channel_section_id, what `channels_page` takes
  name          string
  kind          enum          standard | dm | stars | connect | agents | other
  channel_ids   string[]      in Slack's own order

Draft             one cloud draft, as `drafts` returns it
  id        string
  channel_id string?   the conversation it belongs to
  thread_ts string?    the thread, when it is a reply
  text      string     the words, pulled out of Slack's blocks
  created   int        seconds, from date_created
  updated   string?    last_updated_ts, which is what delete takes

Event (pushed to the UI)
  On the wire every one of these is its snake_case name: `MessageNew` arrives as
  `"event":"message_new"`, `ReadStateChanged` as `read_state_changed`. This is the
  set the sidecar emits; the frame each one comes from, and every field it carries,
  is the table in `sidecar-coverage.md`. Every connected workspace writes to the same
  pipe, so an event about one carries its `team_id`, and a UI showing another drops it.
  `Hello` is about the process, and so is an `Error` with no `team_id`.
  Session{team_id, state, error?, snooze_minutes?, team_name?, team_domain?, user_id?, user_name?}
  the last four when the session is being described, which is what the picker draws from
  ChannelUpsert{team_id, id, name?, topic?, kind?, is_member?, archived?, users?}   one field
  or several: opening a DM sends id, name, kind, is_member and users, a rename sends
  id and name, an archive sends id and archived
  MessageNew{team_id, channel_id, then every field of Message}
  MessageChanged{team_id, channel_id, ts, subtype, text?}   subtype message_deleted is
  a delete that came over the socket
  MessageDeleted{team_id, channel_id, ts}
  ReactionsChanged{team_id, channel_id, ts, emoji, action, user_id}   user_id is who reacted. one
  made here is sent twice, by the command and by Slack's echo, and is one reaction
  ReactionsSettled{team_id, channel_id, ts, reactions[]}   the message's WireReactions, users as
  ids, in place of what its row has. sent only after our own reaction on a list Slack cut
  ReadStateChanged{team_id, channel_id?, latest?, all?, channels[]?, skipped[]?}   one shape or
  the other: one channel marked read, or a whole mark-all-read with what it skipped
  TypingStart{team_id, channel_id, thread_ts?, user_id, expires_at}
  PresenceChanged{team_id, user_id, presence}
  UserUpsert{team_id, id, status_text?, status_emoji?, status_expires?}
  ThreadUpsert{team_id, channel_id, root_ts, subscribed}
  MembersChanged{team_id, channel_id, added[]?, removed[]?}
  Notify{team_id, channel_id, ts, reasons[], unread_hint, channel_name, user_name, user_id, text, thread_ts?, at}
  SendResult{team_id, channel_id, client_id, files, ts?, error?}   ts is when Slack took it,
  error is why it did not
  UploadProgress{team_id, upload_id, name, sent, total, percent}
  UploadFailed{team_id, upload_id, name, error}
  SaveProgress{team_id, file_id, name, sent, total, percent}
  UploadProgress is emitted by `upload` and by `upload_commit`, and its percent counts the bytes
  POSTed to the URL `files.getUploadURLExternal` handed back. Neither Slack method carries a
  percent: the byte POST does, which is why the sidecar counts it as the body is read
  (review-log 376).
  Hello{protocol, sidecar}
  Error{team_id?, code, message}   team_id when it is about one workspace: its socket
  would not start, or one of its frames failed
  RateLimited{team_id, wait}   a read Slack rate limited is waiting this many seconds

  Three names an earlier version of this page listed as events are reply payloads:
  `channels_page` answers with `ChannelListPage`, `history` with `HistoryPage` and
  `thread` with `ThreadPage`. `search` answers `{query, page, total, results[]}`, where
  each result is `{channel_id, channel_name, ts, text, user_id, permalink, thread_ts}`;
  `conversation_open` answers `{channel, messages[], next_cursor, reached_start}` and a
  `channel_error` when the header failed but the page did not. `FileShared` is not emitted at all - a shared file
  arrives inside `MessageNew`'s message. A rate limit that was not waited out
  is a reply and not an event: `"ok":false`, `code:"ratelimited"` and `retry_after` in the
  error object.
```

## 2. Commands

```
connect{team_id}                       resume a stored session
logout{team_id}                         forget one stored workspace (close, then delete the record)
login{start|pick{team_ids[]}|cancel}   run the browser login flow
logout{team_id}
workspaces{}                           reply: {workspaces[]} of {team_id, team_name,
                                       team_domain, user_name, state}; every workspace
                                       the sidecar holds a session for, which is what a
                                       picker lists and what `connect` takes

sidebar{}                              me + sections + counts, from cache, instant
channels_page{section_id, cursor?, limit?}
conversation_open{channel_id}          the page and the header in one round trip
history{channel_id, before?, limit}    older page
thread{channel_id, root_ts, limit?}
directory{kind, query?, cursor?}       channels | users | members{channel_id}

send{channel_id, text, thread_ts?, files[], client_id}
edit{channel_id, ts, text}
delete{channel_id, ts}
react{channel_id, ts, emoji}           unreact{channel_id, ts, emoji}
mark_read{channel_id, ts}
subscribe_thread{channel_id, root_ts, on}   also follow_thread

search{query, kind, cursor?, limit}
person{user_id}                        profile card fields
people{user_ids[]}                     the same fields for up to 50 people
channel_info{channel_id}

upload_begin{files[]} -> {upload_id}
upload_cancel{upload_id}               drop a ticket that was begun, not sent
upload_finish{upload_id, channel_id, text?, thread_ts?, client_id}   also upload_commit

delete_draft{draft_id, ts?}             remove one cloud draft
set_presence{state}                    set_status{emoji?, text?, expires_at?}
prefs{} -> {prefs{}}                  set_pref{name, value}   also prefs_get/prefs_set
snooze{minutes}                        unsnooze{}
notify_settings_get{}                  notify_settings_set{...}

typing{channel_id, thread_ts?, state}
pins          reply: Pins{channel_id, pins[]} where a pin is {ts?, text?, user_id?,
              created, created_by}, and a pin with no message carries no ts
bookmarks     reply: Bookmarks{channel_id, bookmarks[]} where a bookmark is {id,
              title, link, type, emoji}
person        reply: Person{id, name, display_name, real_name, title, email,
              is_bot, deleted, timezone, status_emoji, status_text, avatar}; the
              card's own shape, and display_name is the name to draw
people        reply: People{people[]} of the same rows, for a page's senders
save_file{file_id, to_path}       reply: {path}
save_thumb{file_id, path}         reply: {path}; the file's thumbnail (480, then
                                  360, then 160 wide) instead of the file, because a
                                  preview needs a small picture and a 1920px screenshot
                                  decoded into a terminal is memory nobody gets back
diagnostics{}
```

That block is the shape of a command, not the whole list: the commands this
sidecar answers, with what each one does and what Slack endpoint it calls, are the
table in `sidecar-coverage.md`, and several commands there are not shown above.

Three names in that list are not answered by the sidecar, and it is better to say so
here than to let a UI find out at run time:

- `mark_unread` is not built. Slack has no way to move a read cursor backwards
  that this sidecar can rely on, and inventing one would put a wrong unread count
  in front of the person. `mark_read` is built.
- `login` over the line protocol answers `use_cli`. Signing in opens a browser and
  waits for a human; a UI that can start that can start it by accident. Spawn
  `oblak-sidecar.exe login` and watch `workspaces` and the `session` events.
- `logout` is a command-line one too: `oblak-sidecar.exe logout <team id>` forgets
  a stored workspace. The line protocol answers `unknown_cmd`, so a UI that offers
  a sign-out has to run that, and it should ask before doing so.

## 3. Rules the sidecar owes the UI

- **Answer, or say you are working.** Most commands reply immediately. A read that
  meets a rate limit waits it out once (capped at 30s) and then answers, which is
  why the UI needs a slow state rather than a failure; `mark_all_read` walks up to
  25 channels and may take longer, and says what it skipped.
- **One page, never more.** Any list reply is at most the requested page size.
  `history` default 50, max 200. `channels_page` default 100, max 500.
- **Cache the cheap things in the sidecar.** Sidebar counts, the open channel's
  last page and the user table are kept in the sidecar's memory so a UI restart
  draws instantly. Every one of those caches is bounded, and `diagnostics` reports
  what each is holding against its cap rather than asking you to trust a number
  written in a document.
- **Ordering is ours.** The UI may receive `MessageChanged` before `MessageNew`
  for a message it has never seen; the sidecar guarantees `MessageNew` precedes
  any change for the same `ts`, or synthesises one.
- **Duplicates are dropped by identity.** A message is `(channel_id, ts)`. A
  reaction event is idempotent. A `ReadStateChanged` is applied if its `latest`
  is newer than what the UI has.
- **Own sends are optimistic.** `send` returns a `client_id` immediately; the UI
  inserts a pending row; `SendResult` either fills in the real `ts` or marks the
  row failed with the error and the text preserved for retry.
- **Errors are named.** A failure carries `code` from Slack's own error string
  where there is one, and `fatal:true` only when the session is dead.
- **Rate limits are visible.** On `429` the sidecar replies `ratelimited` with
  `retry_after` and the UI shows a quiet `slack is rate limiting us, retrying in
  Ns` line instead of pretending to work.

## 4. Versioning

The first line the sidecar writes on start is
`{"kind":"event","event":"hello","data":{"protocol":1,"sidecar":"0.1.0"}}`.
The UI refuses a major version it does not know, and says so in one line rather
than half-working. Field additions are not version bumps; both sides ignore
unknown fields.
