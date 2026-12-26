# what needs a real session

Three things in oblak cannot be settled from fixtures, because each depends on a
name or a shape only Slack's own answer carries. They are listed here so that the
first live session is one job rather than a hunt. Everything else in the client is
driven by fixtures and covered by the suite.

## the session itself

He runs it, not the client and not an agent:

```
oblak-sidecar.exe login
```

The UI never drives a sign-in. Its `login` command answers `use_cli` on purpose
(`sidecar/ipc.go`, the `case "login"` arm), so a client that finds itself at a
sign-in says so rather than trying to be one.

## 1. the notification rows in activity

**what is missing**: Slack's own names for its notification preferences. The
sidecar can read and write them - `prefs` (`prefs_get`, `notify_settings_get`) and
`set_pref` (`prefs_set`, `notify_settings_set`, with `team_id`, `name`, `value`) -
but nothing here knows what the names are called, and a row drawn from a guessed
name would show a setting that does not exist.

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

## 3. sign out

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

## the order

1, 2, 3. The first two are reads and can be done in one sitting; the third needs a
decision first and is the only one that writes to the session.

## what is not on this list

Anything that can be built against a fake sidecar. That is the rest of the parity
work: rows, panes, keys, the protocol, and the whole session walked from sign-in to
search on fixtures. If something on this list turns out to be answerable from a
fixture, it does not belong here.
