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
| 12 | one file downloaded | the file card asks `save_file {file_id}` (`cards.rs:312`, `:1164`). The sidecar's `saveFile` takes `to_path`. The loop is what turns a saved path into a toast and a desktop open (`main.rs:337`) | `save_file` | a path, then `last_saved` | **unknown, and this is the step to check first.** The card sends no `to_path`; whether `main.rs` adds one before the ask leaves, and whether `saveFile` refuses without it, is not settled by anything I read |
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
- **Step 12 is the one I would run first.** A file card that asks to save with only a file id is
  either a path the loop fills in or a request the sidecar refuses, and both are one line apart.

Nothing here has run. This is a reading of the code at `bf3ba63`, and the three `unknown`s are the
places where reading stops being able to tell.

