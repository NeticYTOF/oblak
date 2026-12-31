# The Slack side: what we are actually talking to

Checked 24 December 2026, before any design decision. Everything here is either
from Slack's own documentation, from a running client's source, or from a
capture of the web client's own traffic. Where it is none of those, it says so.

## 1. There is no public API for a user client

Slack's documented API is for apps. You register an app, get a bot or user token
for that app, request scopes, and the workspace admin installs it. Nothing in
that path produces a normal user session, and a workspace can ban apps outright.
Slack's own RTM documentation says the API is "ancient", that granular-permission
apps cannot use it, and points at the Events API and Socket Mode instead.

So a client that behaves like the real one has one option: act like the web
client. That means the session the web client uses, the endpoints it calls, and
the socket it opens. None of that is a contract. Slack can change it, and Slack
can decide a client looks unusual and stop it. This is the same road the previous
attempt (rulack) took, and it is the road every third-party Slack client takes.

Design consequence: **every Slack-shaped assumption is isolated in the sidecar
behind one interface**, so a change is one file and a rebuild, not a UI change.

## 2. What a web session is

Two secrets, both required on every request:

| Secret | Where it lives | Shape |
|---|---|---|
| workspace token | `localStorage.localConfig_v2` -> `teams[<TEAM>].token` | `xoxc-…` |
| session cookie `d` | cookie for `.slack.com` | `xoxd-…` |

- The token is per workspace (team). A user signed into four workspaces has four
  tokens and one cookie.
- Every API call needs both. A token without the cookie returns
  `invalid_auth`; a cookie without the token returns `not_authed`.
- API calls are `POST https://slack.com/api/<method>` with
  `Content-Type: application/x-www-form-urlencoded`, the token in the body, and
  `Cookie: d=<value>`.
- Enterprise Grid workspaces answer on their own host:
  `https://<workspace>.enterprise.slack.com/api/`. The correct base comes from
  `auth.test`'s `url` field; do not hardcode `slack.com`.
- `auth.test` is the validity check: it returns `team_id`, `user_id`, `team`,
  `url`. If it fails, the session is dead and the UI must say so rather than
  retrying forever.

Sources: slackdump's authentication docs (token from a `channels.prefs.get`
request body, cookie `d` from the cookie store), slk's client (`xoxc` + `d`
cookie auth, API base discovered from `auth.test`), and a May 2026 capture of the
web client's own traffic (private `/api/` calls on `<workspace>.slack.com`).

## 3. The endpoints that matter

Grouped by what the UI needs. Names are Slack's; response fields are read
defensively because Slack adds and removes fields without notice.

**Session and bootstrap**

- `auth.test` - identity, team, API base.
- `client.userBoot` - broad workspace state: `channels`, `ims`, `prefs`. In a
  real capture: 200 channels, 38 IMs, 676 prefs. Treat as a starting picture, not
  a complete directory.
- `client.counts` - per-channel `latest`, `last_read`, `mention_count`,
  `has_unreads`, `history_invalid`. This is the unread badge source.
- `users.channelSections.list` - the sidebar model: sections with `name`, `type`,
  `channel_ids_page`. This is what makes the sidebar look like *his* sidebar
  rather than an alphabetical list.
- `conversations.list`, `users.conversations`, `users.list` - paged directories,
  on demand only.

**Conversation**

- `conversations.history` (`channel`, `limit`, `oldest`/`latest`, `cursor`) -
  paged history, newest first.
- `conversations.replies` (`channel`, `ts`) - one thread. Not fetched until the
  thread pane opens.
- `conversations.view` - the open channel plus its first visible page; the web
  client uses it for route hydration.
- `conversations.info`, `conversations.members`, `conversations.listPrefs`,
  `bookmarks.list`, `pins.list`.
- `conversations.mark` - read cursor.

**Writing**

- `chat.postMessage` (`channel`, `text`, `thread_ts`, `blocks`, `client_msg_id`)
  - `client_msg_id` is ours to generate and is the idempotency key.
- `chat.update`, `chat.delete`, `chat.scheduleMessage` (the `schedule` command uses it, `commands.go:773`).
- `reactions.add`, `reactions.remove`, `reactions.get`, `reactions.list`.
- `conversations.open` (DM by user id), `conversations.join`, `conversations.leave`.
- `files.getUploadURLExternal` -> upload bytes -> `files.completeUploadExternal`.
- `drafts.create` / `drafts.list` - Slack's cloud drafts, if the workspace has
  them; otherwise drafts stay local.
- `users.profile.set`, `users.prefs.set`, `users.setPresence`, `dnd.setSnooze`.

**Search**

- `search.messages` (`query`, `count`, `page`), `search.files`, `search.modules`.
  Search is server-side; there is no local index of the whole workspace and we
  will not build one.

## 4. The socket

The web client opens `wss://wss-primary.slack.com/` with the token in the query
string, the `d` cookie on the upgrade, and a long list of parameters that are
part of the client fingerprint. A current working shape, from slk (which
documents that it matches a 2026-08-02 cold-boot capture key for key):

```
wss://wss-primary.slack.com/?token=<xoxc>&sync_desync=1&slack_client=desktop
  &start_args=<urlencoded ?agent=client&org_wide_aware=true&agent_version=…&eac_cache_ts=true&cache_ts=0&name_tagging=true&only_self_subteams=true&connect_only=true&ms_latest=true>
  &no_query_on_subscribe=1&flannel=3&lazy_channels=1
  &gateway_server=<TEAM>-1&batch_presence_aware=1
```

Facts that cost someone else time and are worth writing down:

- Which keys gate which event types is undocumented. slk found that sending only
  a subset silently stopped `user_typing` frames while everything else kept
  working. The parameter list is the contract.
- Frames carry an envelope with `_x_version_ts`; the client uses it for ordering
  and to resume (`cache_ts`). Treat sequence as authoritative, not arrival order.
- Slack pings about every 30 seconds. A read deadline of 60 seconds with a pong
  handler that resets it is what keeps a silently dropped TCP connection from
  hanging forever.
- `lazy_channels=1` means the socket will not push every channel's state; the
  client is expected to hydrate what it opens.
- Reconnect: refetch unread counts and the open channel's last page. Do not
  pretend the gap did not happen.

## 5. Login, and why it looks like this

He does not want his browser's cookie files read behind his back; that was
settled on the previous attempt. So login is a window he can see:

1. The sidecar starts Edge (or Chrome) with `--user-data-dir` pointing at a
   throwaway profile under `%TEMP%`, and `--remote-debugging-port=0`.
2. It opens `https://app.slack.com/client` (`login.go:27`). He signs in normally. SSO, 2FA and
   workspace choice all happen on Slack's own page, in a real browser.
3. The sidecar reads `Network.getAllCookies` over CDP for the `d` cookie and
   evaluates `localStorage.localConfig_v2` for the workspace tokens. It lists the
   workspaces it found, and every one of them is validated and kept - there is no picker in this
tree (`login.go:351`).
4. Each chosen token is validated with `auth.test`. Only validated records are
   saved.
5. The browser is closed, the temporary profile directory is deleted, and the
   session is written to `%APPDATA%\oblak\session\<team>.json` (`os.UserConfigDir`, which is `AppData\Roaming` on windows) encrypted
   with DPAPI (the current user's key, so another user on the machine cannot read
   it).

This is the same shape as slackdump's EZ-Login, which drives a Chromium window
and captures the token and cookie the same way. It is not a Slack-supported
login. Nothing about it is a Slack app, an app manifest, or an OAuth client ID.

### Running the login

One command, from the sidecar's folder:

```
oblak-sidecar.exe login
```

What happens, in order:

1. It finds Edge (or Chrome), makes a throwaway profile under `%TEMP%`, and opens
   `https://app.slack.com/client` in it. A normal browser window appears. Your own
   browser profile is not touched and nothing is imported from it.
2. It prints that it is waiting. You sign in yourself. SSO, 2FA and the workspace
   choice all happen on Slack's page, exactly as in a normal browser. Nothing is
   typed for you.
3. It polls the window every two seconds for a `d` cookie and a workspace token.
   Ten minutes and it gives up, says nothing was saved, closes the browser and
   deletes the profile.
4. When it finds a session it validates each workspace with `auth.test`, prints
   the ones that answered, and saves them.
5. The browser is closed and the throwaway profile is deleted. On every path,
   including failure: a login profile left on disk is a session left on disk.

What it stores afterwards: one file per workspace at
`%APPDATA%\oblak\session\<TEAM_ID>.json`, encrypted with DPAPI under your
Windows user, holding the team id, name and domain, the API base, your user id
and name, the `xoxc-` token, the `d` cookie and when it was created. Nothing else
is written, and `oblak-sidecar.exe selftest` proves the encryption round-trips on
this machine without touching any account.

To forget a workspace, delete its file, or sign out from oblak's settings once
the UI has that screen.

Session lifetime: Slack rotates the cookie on its own schedule and can revoke it.
When `auth.test` starts returning `invalid_auth`, the UI says `session expired`
and offers to run login again. It does not silently fall back to an old record.

## 6. Rate limits and failure modes

- The Web API is rate-limited per method and per workspace; `429` comes with
  `Retry-After` in seconds. The sidecar honours it and coalesces duplicate
  requests for the same page while a request is in flight.
- Web-session endpoints are stricter than the documented ones in practice.
  `conversations.history` is the one to be careful with: page on demand, never
  prefetch, never fan out across channels.
- Errors we must handle explicitly: `invalid_auth`, `not_authed`, `token_revoked`,
  `ratelimited`, `channel_not_found`, `not_in_channel`, `is_archived`,
  `msg_too_long`, `no_text`, `cant_update_message`, `edit_window_closed`,
  `restricted_action`, `missing_scope`.
- Slack returning HTML instead of JSON means a login redirect: treat as session
  expired, not as a parse bug.

## 7. What this means for the rest of the design

- No public API means no stability. The sidecar owns every Slack-shaped detail
  and the UI never sees a Slack field name.
- No user API means no rate-limit contract. Laziness is not just a memory
  strategy, it is how we stay under the limits.
- The socket is not a queue. Events can arrive out of order, twice, or not at
  all after a drop. The store reconciles; the UI redraws from the store.
- Anything Slack hosts and does not expose to a web session (huddles, Slack AI,
  workflow runs, app modals) is out of scope and says so in the UI.

## Sources

- Slack, legacy RTM API status: https://docs.slack.dev/legacy/legacy-rtm-api/
- Slack, Socket Mode (app-only path): https://docs.slack.dev/apis/events-api/using-socket-mode.md
- Slack engineering, real-time messaging architecture: https://slack.engineering/real-time-messaging/
- slackdump authentication (xoxc token + `d` cookie): https://pkg.go.dev/github.com/rusq/slackdump
- slackdump EZ-Login (browser-driven capture): https://github.com/rusq/slackdump/wiki/EZ-Login-3000
- slk client (xoxc + cookie, socket query string, API base from `auth.test`): https://github.com/gammons/slk
- Web client traffic capture, May 2026 (`client.userBoot`, `client.counts`,
  `users.channelSections.list`, `conversations.view`): https://github.com/ethanyc216/personal-slack-agent/blob/main/docs/slack-client-findings.md
- A second TUI using the same socket shape: https://github.com/espcaa/slack-tui
