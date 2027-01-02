# the first run, walked as a person

2 jan. Read from the code, not run. Every step says what the client does, what it asks the sidecar
for, what it expects back, and whether the next step is reachable from it. Verdicts are `reachable`,
`stops here`, or `unknown`, and `unknown` means the code does not settle it and nothing has run.

The question is not whether a field is named right. It is whether a person who has just installed
this can get from a terminal to a message on screen.

| # | step | what the client does | asks the sidecar | expects back | next step reachable? |
| --- | --- | --- | --- | --- | --- |
| 1 | start | `main.rs:16` reads argv, sets palette depth, builds the app from `fixture::app()`, loads `ui_state` (theme, stored window, `workspace` key), sets `app.theme_path` | - | - | **reachable** |
| 2 | token check | there is none on this side. The token lives in the sidecar's sealed session record and the first thing that tests it is `connect`'s `auth.test` (`client.go:230`). A person with a dead token sees the connect fail, not a "your token expired" step | - | - | **unknown** - no separate step exists, so a stale token and an unreachable Slack look the same until `connect` answers |
| 3 | spawn the sidecar | `Sidecar::start` (`sidecar.rs:69`) spawns the binary and sends `boot::BOOT` = `hello`, `session`, both with `{}` (`boot.rs`) | `hello`, `session` | protocol and sidecar version, then `{sessions[], unreadable}` | **reachable** |
| 4 | pick the workspace | `apply_sessions` (`apply.rs:2504`) takes `sessions.first()` and sets `app.team_id`. Zero sessions leaves it empty, sets `Connecting` and the status `no workspace sessions to connect` | - | - | **stops here when there is no session**: see step 5 |
| 5 | login, when there is no session | nothing asks for one automatically. `Do::SignIn` (`cards.rs:744`) opens the card and asks `login {}`; the sidecar runs the browser flow (`login.go:350`) and emits `login` events the card shows (`apply.rs:1533`) | `login` | `login` events, then a saved record | **stops here, likely.** The only `session` ask in the client is the boot one, and nothing re-asks it after a login reply. If that reply does not carry the team id, `app.team_id` stays empty, `connect_requests` (`main.rs:1875`) sends nothing, and the person has to restart to be connected. Not verified against a running login |
| 6 | connect | `connect_requests` sends `connect {team_id}` once `app.team_id` is non-empty | `connect` | `{state: connecting}` then `live` | **reachable** |
| 7 | socket up | the sidecar swaps in a workspace and runs its listen loop (`live.go:26`), emitting `reconnecting` then `live` on `hello` (`live.go:27`, `:198`) | - | `session` events | **reachable** |
| 8 | first sidebar | `connect_requests` sends `sidebar {team_id}` once the state is `live` | `sidebar` | sections, channels, badges | **reachable** |
| 9 | first channel open | a row opens; `app.rs:1555` asks `history {channel_id, limit}` and `main.rs:1391` sends the same with `before` for paging; `history_step` (`main.rs:1949`) asks again at the top | `history` | `{channel, messages[], reached_start}` | **reachable**, with one thing to watch: `app.rs:1555` sends no `team_id`, which the workspace runtime does not need (it holds the open workspace) and the manager did |
| 10 | one message sent | `Action::Send` builds `send_args` (`main.rs:1802`) and sends `send`; the reply is matched at `main.rs:624` and the failure path at `:641` | `send` | `ok`, or an `ok:false` the composer shows | **reachable** |
| 11 | one reaction | `cards.rs:640` picks `react` or `unreact` from whether the person already reacted, and asks it | `react` | `ok` | **reachable** |
| 12 | one file downloaded | two paths, and they disagreed. The file card asks `save_file {file_id}` (`cards.rs:312`, `:1164`), `Do::Ask` pushes it to `app.outbox` (`cards.rs:651-654`), and the loop sends an outbox ask **verbatim** (`main.rs:349`). The key returns `Action::SaveFile` (`keymap.rs:1173`) and `main.rs:687-708` builds `to_path` from `app.save_dir()` | `save_file` | a path, then `last_saved` (`main.rs:337`) | **stops here from the card, reachable from the key.** `saveFile` reads `in.ToPath` (`files.go:142`) and refuses an empty one, so the card's save is refused while the key's succeeds. Fixed at the outbox: a `save_file` ask with no `to_path` gets the same destination the key would have given it (`save_args`) |
| 13 | restart with a stored session | `apply_sessions` fills `team_id` from the record, `connect` and `sidebar` follow, and `main.rs:356` reopens the channel stored in `ui_state` before asking for its history | `session`, `connect`, `sidebar`, `history` | as above | **reachable** |

## what this walk says

- **The path from a stored session to a message on screen is complete.** Steps 1, 3, 4, 6, 7, 8, 9,
  10, 11 and 13 each hand the next something it needs, and the ordering is enforced rather than
  hoped for: `connect_requests` will not ask for the sidebar before the state is `live`, because
  asking earlier answers `no_such_workspace`.
- **The path from a fresh install to a stored session is the weak one.** Step 5 is the only step with
  no automatic trigger, and it is the one a first run depends on. Two things need answering by
  running it: whether anything on screen tells a person to sign in, and whether a login reply is
  enough to connect without a restart.
- **Step 2 is not a step.** A dead token surfaces as a connect failure. That is acceptable if the
  wording of that failure names the token; it is not if it says the workspace does not exist, which
  is the same shape as the `connect` fault in `docs/manager-deletion.md` 5a.
- **Step 12 was the one worth running, and it was broken.** Two ways to save one file and only one of
  them sent a destination. The card went straight out of the outbox with a file id and the sidecar
  refused it for want of `to_path`; the key went through the action arm and had a path built for it.
  That is the shape a field sweep cannot see: every field is spelled right on both paths, and only one
  path fills the one that decides.

- **Step 4's wording is better than I first read it.** A zero-session boot lands in `apply_sessions`
  (`apply.rs:2521-2524`), which says `no workspace stored: run oblak-sidecar.exe login` and leaves the
  state at `Connecting`. The `no workspace sessions to connect` string is `apply_connect_all`'s
  (`apply.rs:374`), a different reply that a fresh boot never asks for. So the sentence is an
  instruction, not a client that looks stuck; what stays odd is the state, which draws a connecting
  screen over a pane that needs a sign-in.

- **The login question is settled, and the answer is the bad one.** `client.go:270` emits
  `login {text: line}` - a line of prose, nothing else. `login.go:397` puts the team id inside that
  prose (`saved %s (%s) as @%s`), so the client is told it in a sentence it cannot parse, and
  `app.team_id` stays empty after a successful sign-in. The fix is a structured field on that event or
  a `session` re-ask after it, and it waits for after the gate as decided.

## the login fix, in the order it should land

**First, the field.** `client.login()`'s say callback emits `login {text: line}` (`client.go:270`) and
nothing else, so the team id only exists inside a sentence (`login.go:397`). After `runLogin` returns,
`client.login()` should emit one more event carrying what was saved: `team_id`, `team_name`,
`user_name`, read back from `k.load()` rather than threaded out of the browser flow. That is the real
fix, because it makes the event say what the client needs in a form the client can use.

**Second, the belt.** The client re-asks `session` once a login has finished - `connect_requests` gains
a `done.relogin` flag, set by the `login` handler in `apply.rs` when it sees a saved workspace. This is
worth having even after the field exists, for one reason: the client that can recover from a missing
field is the client that survives the next field somebody forgets. The field fixes this bug; the re-ask
fixes the class of it, at the cost of one command and one flag.

Nothing here has run. This is a reading of the code at `bf3ba63`, and the three `unknown`s are the
places where reading stops being able to tell.

