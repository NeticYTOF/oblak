# Roadmap

Four tiers. Each one is usable when it is finished; none of them is a demo.

Where it stands (24 December 2026): the surfaces of all four are built and run
against `--demo`. No tier is done by its own test yet, because nothing has been run
against real Slack. Cloud drafts and a statuses projection were built on 1 jan - the sidecar
half of each; the interface half is opus's - so what is still open is a diagnostics screen,
custom emoji as pictures, and the memory numbers.

## Tier 0 - it runs and he can use it

- sidecar: session, `auth.test`, unread counts, channel list, history, websocket,
  `message` events
- store: channels, users, messages, window, drafts, `ui_state`
- UI: frame, rail, sidebar, message list, text composer, status line, reconnect
- login: browser window, DPAPI session record (no workspace picker in this tree: every workspace
  found is validated and kept)

**Done when**: he opens it on his laptop, reads three channels, sends a message,
watches a reply arrive live, and killing the sidecar does not lose his place.

## Tier 1 - it stops being a viewer

- threads, reactions, edits, deletes, message actions
- search, quick switcher, channel browser
- files: save, upload, image previews with the budget
- read state, unread divider, activity view

**Done when**: he can do a day's work in it without opening Slack.

## Tier 2 - the social surfaces

- person cards, profiles, DMs, group DMs
- presence, typing, notifications, do not disturb
- settings, diagnostics, help
- drafts including cloud drafts where available

**Done when**: nothing in the sidebar is a dead end.

## Tier 3 - the long tail

- pins, bookmarks, channel join/leave/create, user groups
- mrkdwn completeness, custom emoji, unfurls as text
- multi-workspace polish, per-workspace store partitioning, memory tuning

**Done when**: the numbers in docs/memory.md hold with three workspaces open.

## Not on the roadmap

Huddles, calls, Slack AI, workflows, app modals, admin screens. See ui-spec 3.2.
