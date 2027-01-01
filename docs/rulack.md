# rulack, and what oblak is doing the same way

rulack is the Slack client this one replaced. It was given up on 12 November 2026, four days after
it was started, and nobody ever wrote down why. This page is that, written against the code as it
was left, and against oblak as it stands on 1 January.

The short version: rulack was not given up because Slack is hard. It was given up because the work
went into a fake Slack instead of a real one, and the fake was very good.

## what it was, in numbers

Taken from a clone of `NeticYTOF/rulack` at its last commit, 12 November 22:26.

| | rulack |
|---|---|
| Rust | 40,291 lines in 216 files |
| Slint UI | 6,309 lines |
| Crates | twelve: `cloud-ui`, `read-ui`, `workspace-ui`, `settings-ui`, `watch-ui`, `canvas-ui`, `draft-ui`, `media-host`, `editor-host`, `browser-host`, `harness`, `module-proof` |
| Tests | 662 `#[test]`s, "761 distinct units and 210 complete integration checks" per its own kanban |
| Docs | 43 markdown files |
| Against a real workspace | nothing, ever |
| On Windows | never accepted |

Its README said it plainly and nobody read it: "mock-tested development candidate. Forty-five
bounded whole flows... These are not full Slack parity, live browser-session compatibility or
Windows runtime acceptance."

Forty-five bounded flows. That is the shape of the failure: each one a screen, each one a mock, each
one a checkpoint on the kanban, and none of them a client somebody could use.

## six things oblak does right that rulack did not

1. **Two processes with one narrow seam.** rulack was one binary with `reqwest`, `tokio-tungstenite`,
   `rusqlite`, `keyring`, `notify-rust` and twelve UI crates in the same tree, so every Slack-shaped
   detail was reachable from every screen. oblak is a Go sidecar that owns Slack and a Rust UI that
   owns the screen, with `oblak-protocol` as the only thing both know. A break in Slack's web session
   is one file and a rebuild.
2. **A terminal instead of a replica.** 6,309 lines of Slint, a native GTK composer, a media host, an
   editor host and a notification daemon is most of what rulack spent its four days on, and none of
   it is Slack. oblak draws text and has no toolkit to fight.
3. **The session is real and it is the only thing that talks to Slack.** `login.go` opens a throwaway
   browser, reads the `d` cookie and the workspace token over CDP, validates each with `auth.test`,
   stores it under DPAPI and deletes the profile. `connect` asks `auth.test` before it puts anything
   on screen. rulack had `auth.test` too - and a control plane to hold it open in a test.
4. **It runs where he runs it.** rulack was built on a homelab VM and wiped afterwards, and its
   Windows build was "maintained separately", which means never. oblak is built and tested on his own
   laptop over the relay, and the only thing not proven is the one thing that needs his account.
5. **Documents that are read.** Ten files in `docs/`, each answering a question. rulack had 43, mostly
   checkpoint records of what had been mock-tested, and a kanban that read like a changelog of the
   fake.
6. **Tests that are supposed to fail first.** His rule from 25 December: every important test seen
   failing once, and a test whose expectation is read from the constant it checks is worthless. Every
   audit section since says which of its tests fails against the old code and why. rulack counted 761
   units.

## five things oblak is doing the same way

This is the part worth reading twice.

1. **The fake Slack is still what we test against.** `sidecar/demo.go` is 1,082 lines of stand-in
   workspace, and every test in the tree answers from a fake that the test itself wrote. No real
   workspace has ever been touched by oblak. That is rulack's disease, at a fifth of the size. The
   difference so far is only that ours is one file we know is a fake.
2. **Test counts are still being reported as progress.** 210 Go tests and 148 Rust tests, none
   against Slack. That is the same currency that let rulack say "34 of 39 feature areas partly built"
   and feel finished.
3. **Breadth is creeping back.** The command map covers bookmarks, user groups, sections, reminders,
   saved items, activity, threads, drafts, files, thumbnails, search, canvases read-only. rulack's
   forty-five flows became one function each instead of one screen each - cheaper, and still breadth.
4. **The docs still outrun the code.** `docs/audits.md` is 1,818 lines and 30 sections; 38 commits sit
   between the last green run and today, and none of them has been compiled. rulack's 43 docs were
   written against code that ran, at least on mocks.
5. **The questions that need him are still open.** `drafts.list`, `search.messages` on a free plan,
   the `start_args` keys for typing and presence, `message_changed` for other people's edits, and now
   whether `conversations.replies` answers for a reply's own ts. Every one of them is settled by one
   sign-in and ten minutes. rulack never got that sign-in either.

## the one thing that would prove oblak is not rulack

Not a test count and not a feature list: **one real workspace, signed in, with a channel read, a
message sent, an edit seen coming back over the socket, and a file both ways.** After that, every
claim in these docs has a floor under it. Before it, oblak is a better-organised rulack, and the
honest thing to say about it is exactly what rulack's README said about itself.
