# the session record

The one thing on this machine worth stealing is the Slack session: an `xoxc-` token and a `d-` cookie that together are the account. This page is what the sidecar does with them, read out of the source rather than assumed.

## the file

`%APPDATA%\oblak\session\<team_id>.json`, written by `session.go`.

- The directory is created `0o700` and the file `0o600`, and the write goes to a temporary file which is then renamed, so a crash mid-write cannot leave a half record where a whole one used to be.
- What is written is **sealed**, not encoded: `protect` on Windows is DPAPI (`session_crypto_windows.go`), and on any other platform `protect` returns `errNoDPAPI` and the record is refused. There is no plaintext fallback and no weaker path.
- What that means in practice: the ciphertext is tied to the Windows account that sealed it. A copy of the file on another machine, or under another account, does not open. That is the real protection, and it is stronger than a permission bit.

## permissions on Windows

There is no ACL code anywhere in the sidecar - no `Chmod` beyond the modes above, no `SetNamedSecurityInfo`, no explicit DACL. The record therefore inherits `%APPDATA%`'s defaults, which are user-scoped on a normal Windows profile, plus DPAPI on the contents.

Said plainly, because it is the kind of thing that should not be discovered later: on a machine where `%APPDATA%` has been given wider permissions by a policy or by hand, the *file* would be readable by whoever those permissions allow, and the *contents* would still not open for them. The gap is a policy one, not a code one.

## what can reach a log

The log is opt-in: `OBLAK_LOG=1`, `%LOCALAPPDATA%\oblak\log\sidecar.log`, capped at 1 MB with one generation. Off, the sidecar writes nothing.

Three call sites write to it - a frame that panicked, a workspace that expired, and a reconnect loop that panicked - and none of them is given a token or a message. The expired line passes its error through `safeErrorText`, which replaces every URL and every `xox*`/`xapp-` token with `[removed]` before anything else sees it, and caps the length.

The token travels in an **`Authorization: Bearer` header** on every Web API call, and the cookie in a header beside it. It used to be a form field, which meant every request body carried it; a proxy that logs bodies is common, and a header is not in that log.

The websocket handshake is the exception, and it is not ours to change: `socketURL` puts the token in the query string because that is what Slack's own web client does and the gateway reads it there - the comment calls it the protocol fingerprint, and it is. So a local proxy or a network log that records URLs would see the token on that one request. What keeps it out of our own surfaces is `safeErrorText`, which scrubs every URL and every `xox*` token before anything reaches a log or a diagnostics answer.

## what a test or the demo can write

The demo (`oblak-sidecar demo`) answers from a fake Slack and never writes a session record: nothing in `demo.go` calls the session writer, and its token is the literal `xoxc-t`.

The test rig goes further: the reader that drains the sidecar's output in `client_test.go` fails the test if the demo token or the cookie ever appears on the pipe. A test that leaks a secret into its own transcript is a test that will one day leak a real one.

## the day the token is revoked

`invalid_auth`, `not_authed`, `token_revoked`, `token_expired` and `account_inactive` all become `errSessionDead` (`api.go:170`). From there:

- the socket loop stops rather than dialling again, because Slack has already refused this session once;
- the UI is told once, with `session` and state `expired`, and the reply carries code `session_expired` with `fatal: true`;
- the record is **kept**. It is not deleted, because the person needs to know which workspace went dead in order to sign in to it again. Explicit logout is what deletes it (`deleteSession`).

## the residuals

Named rather than left out:

- **A panic is not scrubbed.** A Go panic prints to stderr, which the TUI inherits, so it lands on the terminal and nowhere else. If a panic value ever carried a URL or a token it would be on the screen. Nothing in the sidecar panics with one today; the recovery sites log the type and the value through `logf`, which does not scrub the value itself.
- **The websocket URL carries the token**, because the handshake is the web client's own query string. Not fixable here; named so nobody reads "the token is a header now" as "the token is never in a URL".
- **`%APPDATA%` permissions are the platform's**, not ours, as above.

- **The bearer header may not be enough for an xoxc token.** Slack documents it for the Web API, and this is the one kind of token that clients usually send as a body field. So when a call comes back session-dead, the same call is made once more with the token in the body, and one line goes to the log: `the bearer header was refused (<err>); retrying once with the token in the body`. Loud, not silent - a client that cannot sign in is worse than a token in a body, and the log line is what makes it a decision somebody can find. If the body is refused too, the session is dead for a real reason and the person sees `session_expired`.