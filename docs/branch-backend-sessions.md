# Branch note: what collided with main, 24 December 2026

This branch is a parallel sidecar, not a replacement. It was cut from `main` at
0e29468 while another session was editing the same folder, so whoever merges has
to reconcile the two sidecars deliberately.

## What happened

At 18:26-18:32 on 24 December, files appeared in `main`'s working tree that this
agent did not write: `sidecar/client.go`, `client_test.go`, `wire.go`,
`commands.go`, `live.go`, `files.go`, `demo.go`, plus a large UI rewrite
(`cards.rs`, `app.rs`, `apply.rs`, `paint.rs`, `theme.rs`, `ui/`, `scenery/`).
This agent had been writing `sidecar/api.go`, `ipc.go`, `cache.go` in the same
tree minutes earlier. The two sets collided.

Concretely, `go build` in `main`'s tree fails with:

- `maxCachedUsers redeclared in this block` - `client.go` (theirs) and
  `cache.go` (ours) both declare the sidecar's cache caps.
- `k.out.failWith undefined (type *conn has no field or method failWith)` -
  `client.go` expects a `conn` with `failWith`; our `ipc.go` has `fail`,
  `reply`, `emit`.
- `slackMessage redeclared` - `wire.go` (theirs) and `api.go` (ours) both define
  it, with different fields (`ReplyUsers`, `PinnedTo`, `Subscribed`, `LastRead`,
  `ClientID` on theirs).
- `serve` signature - their `main.go` calls `serve(io.Reader, *conn, *client)`;
  ours takes two arguments.
- `counts.Threads`, `rateLimit` undefined on their side against our types.

Their edits to `api_test.go`, `login.go`, `main.go`, `socket.go`,
`socket_test.go` were also in flight. This agent restored `main`'s tracked
`api.go` and `ipc.go` to HEAD and deleted its own untracked `sessions.go`,
`runtime.go`, `runtime_test.go` and the re-created `cache.go`, so `main` is back
to "HEAD plus their files". Their own edits to `api.go`/`ipc.go` made before
18:34 were overwritten by this agent's writes and are not recoverable from here.

## What this branch contains

A self-consistent sidecar on the older shape: `api.go` (HTTP + endpoint
structs), `ipc.go` (`conn`, `server`, command routing), `cache.go` (fixed caps),
`sessions.go` (one live session per workspace), `runtime.go` (sidebar, history,
send, socket frame mapping, error codes), `socket.go`, `login.go`,
`session*.go`, with tests. `go build` and `go test` are green here.

## How to reconcile

Pick one sidecar, not a merge of both. If `main`'s `client.go`/`wire.go`/
`commands.go` shape wins, the pieces worth lifting from here are: the sidebar
builder (`client.userBoot` + `client.counts` + `users.channelSections.list` with
a fallback), the socket query-string fingerprint and backoff, the error-code
vocabulary, and the login/CDP/DPAPI path. If this shape wins, lift their extra
endpoints (threads, files, reactions) onto `runtime.go`'s command table.
