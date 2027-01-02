# The protocol between the UI and the sidecar

Newline-delimited JSON over the sidecar's stdin and stdout. One JSON object per
line, UTF-8, no pretty printing, no length prefix. A line over 8 MiB is a fatal
protocol error on both sides.

Three kinds of line:

```
{"kind":"cmd","id":12,"cmd":"history","args":{...}}      UI -> sidecar
{"kind":"reply","id":12,"ok":true,"data":{...}}          sidecar -> UI
{"kind":"event","seq":4411,"event":"message_new","data":{...}}   sidecar -> UI
{"kind":"reply","id":12,"ok":false,"error":{"code":"ratelimited","message":"…","retry_after":30}}
```

- `id` is a UI-side integer, monotonically increasing, never reused.
- `seq` is a sidecar-side integer, monotonically increasing per process.
- Several commands may be in flight. Things that change something are done one at
  a time in the order they were asked for; reads run beside them, eight at once,
  and their replies can come back in any order.
- Every command returns exactly one reply, when the work is done. A slow command
  does not hold up the next.

## 1. Entities

The UI's own model. The sidecar normalises Slack's fields into these
(`sidecar/wire.go`) and never passes a raw Slack object through. A field that is
empty is left out.

```
Session     team_id, team_name, user_id, user_name,
            state  connecting | live | reconnecting | expired
            The token and the cookie are never in it.

Channel     id, name, kind (channel | private | dm | group_dm), user_id (of a dm),
            topic, purpose, member_count, is_member, is_archived,
            unread int, mention int, last_read ts, muted, presence (of a dm),
            notify  everything | mentions | nothing, left out where it was not set

Section     id, kind, name, channel_ids[]        in the order they are drawn

User        id, name, display_name, real_name, title, email, phone, pronouns,
            tz, tz_offset, presence, status_emoji, status_text, is_bot, is_deleted

Message     channel_id, ts, thread_ts, user_id, bot_name, text (raw mrkdwn),
            reply_count, reply_users[], reactions[], files[], edited_ts,
            is_system, pinned, is_broadcast, client_id
            Blocks and attachments arrive already turned into text.

Reaction    name, count, users[]      Slack can leave people out of a long list
File        id, name, mimetype, bytes, width, height, thumb, url
```

A message is `(channel_id, ts)`. A reply has a `thread_ts` that is not its own `ts`.

## 2. Commands

`→` is what the reply's `data` holds. Where nothing is named, `ok` is the answer.

```
hello{}                                 → protocol, sidecar
session{}                               → sessions[], open
connect{team_id}                        → Session. Opens the socket
login{}  login_cancel{}                 sign in through a browser window; its progress is `login` events
logout{team_id}

sidebar{}                               → sections[], channels[], threads{unread, mention},
                                          keywords[], groups[] (the ones we are in),
                                          notify (where a channel sets none)
history{channel_id, before?|around?, limit?}   → messages[], has_more, has_newer
thread{channel_id, root_ts}             → root, replies[], subscribed
channel_info{channel_id}                → channel
directory{kind: users|channels|members, query?, channel_id?, cursor?}
                                        → users[] or channels[], next_cursor
person{user_id}                         → user
statuses{}                              statuses[{user_id, name, display_name, status_emoji, status_text}], count  (everyone who has one set, from the users this session has met; no expiry, because the record carries none)
usergroups{}                            → usergroups[{id, handle, name}]

send{channel_id, text, thread_ts?, broadcast?, client_id}   → message, client_id
edit{channel_id, ts, text}              delete{channel_id, ts}
forward{channel_id, ts, to, text?}      permalink{channel_id, ts}   → url
schedule{channel_id, text, at, thread_ts?}   scheduled{}   unschedule{channel_id, id}
slash{channel_id, name, text}           → text      commands{}   → commands[]
typing{channel_id, thread_ts?}

react{channel_id, ts, emoji, others[]}  unreact{…}
emoji{}                                 → names[], aliases{}
pin{channel_id, ts}  unpin{…}           pins{channel_id}   → found[]
reactions{channel_id, ts}                → reactions[]  who reacted, all of them
save{channel_id, ts, at?}  unsave{…}    saved{}            → found[], due
remind{text, at}  reminders{}  finish_reminder{id}

mark_read{channel_id, ts}  mark_unread{channel_id, ts}
mark_thread{channel_id, root_ts, ts}  subscribe_thread{channel_id, root_ts, on}
threads{}                               → found[], unread
activity{}                              → found[], why
drafts{}  draft{draft_id}  save_draft{channel_id, text, thread_ts?}  edit_draft{draft_id, channel_id, text, ts?}  delete_draft{draft_id, ts?}  -> drafts[], draft{}  (each draft carries id, channel_id, thread_ts, text and ts - the stamp the delete
that follows an edit is guarded with, empty when the answer carried no time. a workspace without cloud drafts says
no_cloud_drafts; the shapes are inferred, see audits 37.4)
search{query, kind, page?}              → found[] or files[], total, page
files{channel_id?}                      → files[{file, user_id, at}]

join leave archive close_dm {channel_id}    create{name, private}
rename{channel_id, name}                set_topic{channel_id, text}  set_purpose{…}
invite{channel_id, users[]}             kick{channel_id, user_id}
open_dm{users[]}                        → channel
mute{channel_id, on}  star{channel_id, on}
notify{channel_id, name}                name is everything, mentions, nothing or default
set_keywords{text}                      → keywords[]. Written with commas between them
move{channel_id, to?, id?}              out of section id, into section to
create_section{name}  delete_section{id}
bookmarks{channel_id}  add_bookmark{channel_id, name, url}  remove_bookmark{channel_id, id}

set_status{emoji, text, at}  set_presence{state: auto|away}
set_profile{name, text}                 name is display_name, title, pronouns or phone
prefs{}                                 → prefs{name: value}, under the names slack gives them
set_pref{name, value}
snooze{minutes}                         0 turns notifications back on
dnd{minutes?}                            no minutes reads {enabled, snooze, snooze_remaining, next_end};
                                        minutes above zero snoozes for that long, below zero ends it

upload{channel_id, paths[], text?, thread_ts?}
save_file{file_id, to_path?}            → path
thumb{id, url, width, height, under?}         → width, height, rgb (base64, three bytes a pixel)
```

`others` in `react` are the other names the same emoji goes by. Slack keeps a
reaction under the name it was first given.

`mark_read` and `mark_unread` are the only commands the client sends about what has
been seen, and it sends them on its own terms. `mark_read` goes out only when the
window is focused, the channel is scrolled to the bottom, nothing newer is waiting,
the page is loaded, the person is a member, and the message it names is newer than
what Slack already has. So reading by scrolling up never marks a channel read on
Slack, and neither does a channel that arrives while the terminal is in the
background: the badge stays on the phone until the bottom of that channel has been
seen in a focused window. `mark_unread` is only ever sent when a person asks for it
from a message's menu. That is the client's behaviour and not a promise of the
sidecar; the two commands do exactly what they say.

The structs that say this exactly are `args` in `sidecar/client.go` and the types
at the top of `sidecar/wire.go`.

## 3. Events

```
hello{protocol, sidecar}       the first line
session{Session}               the state changed
login{text}                    a line for the sign-in card
message_new{Message}  message_changed{Message}  message_deleted{channel_id, ts}
reaction{channel_id, ts, name, user_id, on}
pinned{channel_id, ts, on}
read{channel_id, last_read, unread, mention}
typing_start{channel_id, thread_ts, user_id}
presence{user_id, presence}  snooze{until}  user_upsert{user}
channel_upsert{Channel}  channel_gone{channel_id}
elsewhere{team_id, unread, mention}    what waits in a workspace that is not open;
                               state is expired when Slack no longer takes its session
stale{what}                    `sidebar` or `emoji` has to be asked for again
error{code, message}
```

After `connect` for another workspace, nothing is said about the one before. The UI
still drops what was on its way: it takes no event until a `session` of the
workspace it asked for.

## 4. Rules the sidecar owes the UI

- **Secrets stay.** No reply, event or error carries the token or the cookie. The
  test for that is in `sidecar/client_test.go`.
- **One page, never more.** `history` is 50 by default and at most 200.
- **Ordering is not promised.** The UI has to stand an event for a message it has
  never seen, and one that arrives twice.
- **Own sends are optimistic.** The UI draws the message at once under a
  `client_id`. The reply and the socket's echo both carry it, in either order.
- **Errors are named.** `code` is Slack's own where there is one. `fatal` means the
  session is over, and only signing in again helps: that is `invalid_auth`, `not_authed`,
  `token_revoked`, `token_expired` and `account_inactive`, and nothing else. A code Slack
  lists as its own failure rather than the request's (`fatal_error`, `internal_error`,
  `service_unavailable`, `request_timeout`) is marked transient on the way out, so a caller
  can tell a server failure from a refusal by asking the error instead of matching the string.
  Nothing retries automatically, and nothing should: Slack says part of the operation may have
  succeeded before the error was raised, so a retried write can write twice. The marking is
  there for the screen - say what happened and let the person ask again - and for a read that
  somebody chooses to repeat.
- **One reply is one thing.** A reply carries an answer or an error, never both. A command
  that did part of its work says so in the error's words and the screen shows the rest from the
  next read: an edit that wrote the new draft and failed to delete the old one is an error whose
  words say drafts holds two, not a reply carrying an error and a draft at once. Every consumer
  would have to learn a shape that exists for one case.
- **Rate limits are visible.** `ratelimited` carries `retry_after`. Slack sends that code
  two ways, behind a 429 and inside an `ok:false` body, and both become the same thing here:
  the wait is read from the same header, and 30 seconds is used when it is missing. The UI
  waits that long, says so, and asks again.
- **A reply that is too big is named.** `too_large` means the reply itself would have
  been over the 8 MiB line, so the id is answered with a small error instead of with
  nothing. Nothing is truncated on the way out: a half line is worse than a refusal.
- **Only Slack's own addresses** are fetched with the session's cookie.

## 5. Versioning

The first line the sidecar writes on start is
`{"kind":"event","seq":1,"event":"hello","data":{"protocol":1,"sidecar":"0.1.0"}}`.
The UI refuses a major version it does not know, and says so in one line rather
than half-working. Field additions are not version bumps; both sides ignore
unknown fields.
