# what needs a real session

Five things in oblak cannot be settled from fixtures, because each depends on a name or a shape only
Slack's own answer carries. They are listed here so that the first live session is one job rather than
a hunt. Everything else in the client is driven by fixtures and covered by the suite.

## the one sitting: six commands, in order

Nothing here needs the UI. Each line is one command against the live sidecar, and each prints the
answer. Paste each reply back whole - the JSON, not a summary - because the rows get written from
what Slack actually said.

Set `S` to the absolute path of `oblak-sidecar.exe` once, and `T` to your team id, which the first
command prints.

```
:: 0. the team id, and what is stored
oblak-sidecar.exe status

:: 1. does a channel's file list page, and does page two append or repeat?
oblak.exe --ask files --args "{\"team_id\":\"T\",\"channel_id\":\"C\",\"limit\":20}" --sidecar S

:: 2. the preference names, which is where the notification rows come from
oblak.exe --ask prefs --args "{\"team_id\":\"T\"}" --sidecar S

:: 3. which of the two notification shapes Slack honours
oblak.exe --ask notify_settings_get --args "{\"team_id\":\"T\"}" --sidecar S

:: 4. which query means "mentions of me" - run all three, keep the one whose count matches
::    what the Slack client shows under Mentions
oblak.exe --ask search --args "{\"query\":\"has:mention\",\"kind\":\"messages\"}" --sidecar S
oblak.exe --ask search --args "{\"query\":\"mentions:me\",\"kind\":\"messages\"}" --sidecar S
oblak.exe --ask search --args "{\"query\":\"<@U\",\"kind\":\"messages\"}" --sidecar S

:: 5. the activity pane's own answer, which no fixture can photograph
oblak.exe --ask activity --args "{\"team_id\":\"T\"}" --sidecar S
```

Replace `T` with the team id from step 0 and `C` with a channel id the client shows - the sidebar row
carries it, or `--ask sidebar --args "{\"team_id\":\"T\"}"` prints them. `S` is the path, in quotes
if it has spaces.

What each one settles, and what to paste back:

| # | paste back | what it settles |
| --- | --- | --- |
| 0 | the whole `status` output | the team id for the rest, and that the session is live |
| 1 | the `files` reply | whether `next_cursor` is empty or a string, and whether page two repeats page one - the one failure the check exists for is an empty list for a channel that has files |
| 2 | the `prefs` reply | the names containing `notif`, which become the settings rows |
| 3 | the `notify_settings_get` reply | whether that shape or `notify_settings_set` is the one Slack honours; whichever answers is the one the pane sends |
| 4 | all three `search` replies with their counts | which modifier means "mentions of me"; a superset is not it, and the count against Slack's own Mentions is the check |
| 5 | the `activity` reply | the shape the pane draws rows from, so a frame can be taken of the answered pane |

## 10.21's file list: one answer nobody has seen

`F` draws the open channel's files from `files{team_id, channel_id, cursor?, limit?}` as
`runtime.go:2875` builds it, and the pane, its rows and its paging are held by fixtures and tests
(review-log 641, 642). What no fixture can settle is whether Slack answers a channel this client is
in with a cursor at all, and whether the second page appends rather than repeating the first.

```
:: the first page, then the cursor it carried
oblak.exe --ask files --args "{\"team_id\":\"T01ABCDEF\",\"channel_id\":\"C01ABCDEF\",\"limit\":20}" --sidecar "<absolute path>\oblak-sidecar.exe"
```

what to look for: `files` with rows that carry `id`, `name`, `bytes`, `created` and `permalink`, and a
`next_cursor` that is either empty (one page) or a string (a second page exists). if it comes back
empty for a channel that has files in Slack, the command's argument names are wrong and the pane is
drawing nothing rather than an empty channel - that is the one failure this check exists for.

## the session itself

He runs it, not the client and not an agent:

```
oblak-sidecar.exe login
```

The UI never drives a sign-in. Its `login` command answers `use_cli` on purpose
(`sidecar/ipc.go`, the `case "login"` arm), so a client that finds itself at a
sign-in says so rather than trying to be one.

## what to run, in one sitting

Each of these is one command against the live sidecar, and each prints the answer
the client needs. The `--ask` path exists for exactly this: it sends one command and
prints the reply, so nothing has to be driven by hand. Replace `T01ABCDEF` with the
team id the sidecar reports for the workspace (`oblak-sidecar.exe` prints it on a
`session` event, and `--ask workspaces --args "{}"` lists it).

```
:: 1. the notification preference names
oblak.exe --ask prefs --args "{\"team_id\":\"T01ABCDEF\"}" --sidecar "<absolute path>\oblak-sidecar.exe"

:: 2. the mention modifier, three candidates
oblak.exe --ask search --args "{\"query\":\"has:mention\",\"kind\":\"messages\"}" --sidecar "<absolute path>\oblak-sidecar.exe"
oblak.exe --ask search --args "{\"query\":\"<@U01234567>\",\"kind\":\"messages\"}" --sidecar "<absolute path>\oblak-sidecar.exe"
oblak.exe --ask search --args "{\"query\":\"mentions:me\",\"kind\":\"messages\"}" --sidecar "<absolute path>\oblak-sidecar.exe"
```

**what to send back**, so the rows can be written from evidence rather than a guess:

- the whole `prefs` answer, which is the list of names; the ones containing `notif`
  are already drawn as switches, and the strings are the ones that may deserve a row
- for each search candidate, the `total` in the answer and the count Slack's own
  Mentions view shows at the same moment - the pair is what decides it, because a
  modifier that returns a superset looks like a working pane
- whether the client still draws its channel after `sign out <team>` (item 3), which
  needs nothing typed but the settings key

Nothing here writes anything except the `set_pref` check in item 1, and that one is
deliberately left out of the list above: it changes a setting on his real account, so
it is his to run, once, on a name he does not mind flipping twice.

## 1. the notification rows in activity

**what is missing**: Slack's own names for its notification preferences. The
sidecar can read and write them - `prefs` (`prefs_get`, `notify_settings_get`) and
`set_pref` (`prefs_set`, `notify_settings_set`, with `team_id`, `name`, `value`) -
but nothing here knows what the names are called, and a row drawn from a guessed
name would show a setting that does not exist.

**what is built** (review-log 374): the settings pane sends `prefs` when it opens
and draws a switch for every boolean preference whose name contains `notif`, so the
rows exist without a login and their labels are Slack's own dotted names. What this
item still owes is the curation: which of those names deserve a friendlier word, and
which non-boolean ones (the strings) are worth a row of their own.

**first thing to check**: `prefs` against the live team. Read the keys it returns
and write them down. A notification row is only drawn for a name that came back.

**then**: `set_pref` one of them to its other value and `prefs` again to see it
changed. A setting that writes without reading back is a setting nobody has
confirmed.

**where it goes**: the names into `docs/protocol.md` beside the two commands, the
row into `docs/ui-spec.md` 10.7, and a review-log entry that says which names were
seen and which were not.

## 2. the mention rows in activity

**what is missing**: the search modifier Slack uses for mentions. `search`
(`sidecar/ipc.go`, the `case "search"` arm) takes a query string and passes it
through; what it does not know is which query means "mentions of me". A guessed
modifier returns either nothing or everything, and both look like a working pane
with no mentions.

**first thing to check**: run the candidates against the live team - `has:mention`,
`<@` with the signed-in user's id, and Slack's own mention search - and see which
one returns the same messages the Slack client shows under Mentions. The count in
the answer is the check: a modifier that returns a superset is not the one.

**where it goes**: the modifier into `docs/protocol.md` and into the Activity
section of `docs/ui-spec.md`, with the count it returned against the count Slack
itself shows.

## 3. sign out - built 27 dec, review-log 364

The client offers it now: the settings `session` group carries `sign out <team>`, a press-twice
confirm, and `logout{team_id}` on the second press. The reply says `signed out of <team>; the
history stays` and the session state goes to `dead`. What is still worth one live look: whether the
running client behaves after its own workspace is forgotten - the store is untouched, so the pane
should keep drawing what it has while every new request answers `no_such_workspace`.

## 3a. what was missing before that

**what is missing**: a command the client can send. Signing out exists as a CLI:
`oblak-sidecar.exe logout <team id>` forgets one workspace and refuses without an id
(`exit 2`, telling you to run `status` first), and `oblak-sidecar.exe status` lists
the stored workspaces with their team ids and never a secret. What does not exist is
the IPC command: the client's `login` answers `use_cli`, and there is no `logout`
arm beside it, so the client has nothing to send and no key to offer.

**first thing to check**: `status`, to see what is stored and under which team id,
then whether logging out the running client's own workspace leaves it with a dead
session and a sentence for it rather than a blank pane.

**where it goes**: a `logout` arm in `sidecar/ipc.go` calling `deleteSession`, a line
in `docs/protocol.md`, the key in `docs/ui-spec.md` 8.2 next to `ctrl+q`, and a
confirm - it throws a session away and nothing in the client can undo that. Until
then the client says there is no sign-out rather than offering one that does nothing.

## 4. the activity pane with rows in it

**what is missing**: nothing but a session. The pane draws `loading` until its answer
lands, and `--fake` applies its lines at startup while the `A` key clears them again
(`keymap.rs`, `activity_loaded = false`), so no fixture can photograph the answered
pane. Entry 258 fixed the flag behind the header; nothing on screen has shown it.

**first thing to check**: open `A` on a session with unread channels and confirm three
things in one look - the rows list the unread channels, the header counts them, and the
header no longer says it has no answer.

**where it goes**: a review-log entry with the three observations, and a coverage row
that says photographed rather than loading-only.

## 5. the files pane

**what is missing**: the same thing. `ctrl+f` clears the answer a fixture applied at
startup and nothing answers the search that follows, so the files kind has never been
seen with rows in it (267).

**first thing to check**: search, `tab` to `files`, then enter: the pane should list file
names and sizes, the header should agree with the count, and enter on a row should save
the file and say where it went.

**where it goes**: the coverage row for 10.8, and a review-log entry naming the count it
returned against the count Slack itself shows for the same query.

## 6. the drafts pane

**what is missing**: an answer. No fixture in the tree answers `drafts`, so only the
loading state has been seen (`drafts · ?`, 276).

**first thing to check**: `D` against a session with a stored draft: the pane should list
the drafts with the channel each belongs to, and opening one should put its words in the
composer.

**where it goes**: the coverage row for the pane, and - if the answer's shape differs from
what `apply_cloud_drafts` expects - the fields into `docs/protocol.md`.

## the order

1, 2, 3. The first two are reads and can be done in one sitting; the third needs a
decision first and is the only one that writes to the session. 4, 5 and 6 are one look
each at a screen no fixture can reach, and they need nothing decided.

## one more that a fixture cannot settle

**the retry against a session that is really dead** (review-log 611). the client now draws 10.1's
dead pane and sends `connect` on `r`, which is the command the boot sends. a fixture can prove the
key, the state and the sentence; it cannot prove that `connect` re-arms a socket the sidecar has
already given up on, or whether the sidecar needs a restart instead. check it the same way as the
others: kill the network for a workspace, watch the status bar go to `disconnected`, press `r`, and
see whether the `session` event comes back as `live`.

**what to send back**: whether `connect` alone re-armed it, and if it did not, what the sidecar's
`error` event said. if it needs a different command, that is a one-line change in the `Action::Retry`
arm of `crates/oblak/src/main.rs`.

## what is not on this list

Anything that can be built against a fake sidecar. That is the rest of the parity
work: rows, panes, keys, the protocol, and the whole session walked from sign-in to
search on fixtures. If something on this list turns out to be answerable from a
fixture, it does not belong here.
