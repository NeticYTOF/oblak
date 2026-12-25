# Roadmap

Four tiers. Each one is usable when it is finished; none of them is a demo.

## Tier 0 - it runs and he can use it

- sidecar: session, `auth.test`, unread counts, channel list, history, websocket,
  `message` events
- store: channels, users, messages, window, drafts, `ui_state`
- UI: frame, rail, sidebar, message list, text composer, status line, reconnect
- login: browser window, workspace picker, DPAPI session record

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

## Where tier 0 stands

Written from the tree, not from memory (review-log 161).

- sidecar: session, `auth.test`, sidebar, history, websocket, message events, and the
  commands every screen needs. Green in Go tests, never run against a real workspace.
- store: `window` (bounded message window) and `ui_state` (the settings file) exist. The
  store does not hold channels, users or messages yet: the UI keeps them in `App`, so
  nothing survives a restart except settings. That is the gap between this tier and its
  done-when - "killing the sidecar does not lose his place" needs read cursors and the open
  channel on disk, and today they are memory.
- UI: frame, rail, sidebar, message list, composer, status line, thread pane, the overlays
  (keymap, settings, diagnostics, activity, drafts, browse, pins, bookmarks, person,
  reactions, workspace picker) and the keymap in 8.2 except `1..9`, `Ctrl+Tab` and the
  confirmations in 7.3.
- login: the sidecar answers `login`, and no workspace has been stored, so every screen has
  only ever drawn fixtures. This is the one thing that cannot be finished from here.

## Not on the roadmap

Huddles, calls, Slack AI, workflows, app modals, admin screens. See ui-spec 3.2.
