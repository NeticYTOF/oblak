# the adapter: every name the UI asks for, and where the datum comes from

The rule, from 2 Jan 04:21: **data the wire carries grows tonight's types**, with the payload key and
the builder named in a comment; **shape and vocabulary the UI invented conforms to the backend**. A
field is never added to a store type to satisfy a call site that expects a different kind of thing,
and a datum Slack sends is never dropped because the UI happens not to read it.

Measured against `cargo check -p oblak-tui` at 97 errors, after the syntax faults, the imports and
`App::mark_deleted` were fixed. Names are grouped by verdict, not by file.

## 1. the wire carries it, so the backend grows

| name | asked by | wire key | builder |
| --- | --- | --- | --- |
| `Row.topic` | cards.rs:807, 1073 | `topic` (`commands.go:707`, `json.RawMessage`) | sidebar row; `demo.go:590` sends `"topic": {"value": …}`, so read `.value` |
| `Row.purpose` | cards.rs:808, 1074 | `purpose` (`commands.go:708`) | same row, same `{"value": …}` shape |
| `Row.member_count` | cards.rs:1077 | `member_count` (`commands.go:706`, `Members int`) | sidebar row; `Row.member` is `is_member` and is a different fact |
| `Person.presence` | cards.rs:400, 1189, 1190; complete.rs:291 | `presence` (`commands.go:764`, and `users.getPresence` at `commands.go:1866`) | `users.list` / `users.info` decode; `keepPresence` already writes it onto `Row` |
| `Person.pronouns` | cards.rs:1203 | `profile.pronouns` (`wire.go:416`) | `users.info`/`users.list` profile decode |
| `Person.phone` | cards.rs:1205 | `profile.phone` (`wire.go:415`) | same |
| `Person.tz` | cards.rs:1211, 1213 | `tz` (`wire.go:408`, next to `TZOffset`) | same |
| `Person.tz_offset` | cards.rs:1212 | `tz_offset` (`wire.go:409`, `TZOffset int`) | same |
| `Reaction.users` | cards.rs:631, 843, 846 | `users` (`client.go:51`, `[]string`) | `reactions_of` (`apply.rs:2344`) already reads `r.users` to work out `mine` and then throws the list away |
| `Section.id` / `Section.kind` | cards.rs:894, 898, 900, 901, 1083; complete.rs:629 | `id` and `kind` on `wireSection` (`sidecar/wire.go`), filled at `commands.go:367` | `SidebarSection` decoded three of the four fields; `move_section` and `delete_section` are keyed by the id, so this was a port and not a rename. Corrected on 2 Jan after an earlier version of this table said the wire did not carry it |

The last one is the cheapest: the list is already decoded and discarded.

## 2. derived from what the backend already has

| name | asked by | from | verdict |
| --- | --- | --- | --- |
| `Row::title()` | cards.rs:350, 367, 580, 860, 950, 1067, 1109, 1226, 1227; complete.rs:564, 607 | `Row.name` plus `Row.kind` (`Channel`, `Private`, `Dm`, `GroupDm`) | a method on `Row`, so the row and the sidebar cannot drift. No wire key: the prefix a channel row draws is a decision, not a datum |

## 3. the UI adapts: vocabulary, not data

| what the UI asks for | what the backend has | why the UI moves |
| --- | --- | --- |
| `Row.user_id` (cards.rs:930, 1069; complete.rs:292, 582) | `Row.user` | same field, two names. `Row.user` is documented as the key `presence_changed` matches on, so the backend name stays |
| `FileRef.bytes` (cards.rs:1165) | `FileRef.size` | same number, two names; `wireFile` carries both tags and `apply.rs:2313` fills `size` |
| `App.keywords` as a field (cards.rs:820, 1047) | `App::keywords()` (`app.rs:3589`) | a method here, a field there; nothing new is learned by storing it twice |
| `App.messages` as a field (complete.rs:421, 491, 492) | `App::messages()` (`app.rs:3080`) | same |
| `OverlayKind::Composer` (cards.rs:732, 1249; complete.rs:222) | the existing `OverlayKind` variants | the variant does not exist and Slack says nothing about it; the UI picks the overlay it already has |
| `String` where a `Draft` is (keymap.rs:828, 846, 3364) and a `Draft` where a `String` is (keymap.rs:738) | `Draft` is a struct with `From<&str>` and `From<String>` and `Deref<Target = str>` | the composer's text is a `Draft` here; the call sites convert |

## 4. no wire source at all

| name | asked by | why there is no source |
| --- | --- | --- |
| `Row.notify` | cards.rs:943, 1094 | a channel's notification level comes from `notify_settings`, which was the manager's command and went with the tag. Nothing in the client asks Slack for it yet, so the column has nothing true to print. On the port list in `docs/manager-deletion.md`: the port is a command, not an event |
| `App.typed`, `App.presence` as fields | complete.rs:389, 392, 479; cards.rs:1017 | both are client state, not data Slack sends. Whatever holds them is the client's own choice |

## what this does not settle

`Do::Forget` now marks a message deleted rather than removing it (`App::mark_deleted`), which is the
store's own rule. Whether `Forget` should also send anything to Slack is a separate question and it
has not been asked.

## what changed after this table was written (2 Jan, after 04:25)

- `Section.id`/`kind` moved from "the UI adapts" to "the wire carries it". `wireSection` sends both
  and the Rust decode dropped them. The command `channel_sections` is still worth having - the
  client never asks for a workspace's own sections, only the three Slack always has - but it is not
  what blocks the field.
- `OverlayKind::Composer` was never an `OverlayKind`: it was `Focus::Composer`, and tonight's
  `App::composer_focus` already means exactly that in fifteen places, including `ui.rs:5674`. The
  variant was not added; the three sites set `composer_focus` instead. One word, not two.
- `Row.notify` is not drawn and the field is not added. `Show::Notify` marks nothing as current
  rather than claiming "default" for a channel nobody asked about. `docs/manager-deletion.md` names
  the command that would make it real.
- `App::push_message` already existed and already does `store.channel_mut(&m.channel_id).insert(m)`,
  and `ChannelWindow::insert` places in ts order, replaces a same-ts row and evicts the oldest at
  the cap. The store needed no append; the call site was wrong.
- Still to do: `App.typed: Option<Instant>` and `App.presence: Presence` as client state, and the
  `Option<String>`/`&str`, tuple-arity, `Message::seconds` and `At`-versus-`String` families.
