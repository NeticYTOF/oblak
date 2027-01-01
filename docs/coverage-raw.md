# the raw lists behind the coverage table

Captured from the tree at `40b3e75` on 1 jan, with the commands written next to each list, so
that `docs/audits.md` section 37 can be checked against the tree it was written from. Nothing here is
analysis. A captured list is only as good as the commit it came from, so each section says how it was
taken and the whole file is regenerated rather than edited.

The previous capture carried the shell wrapper's own noise - process ids, "initial output", the note
about the blocklist - inside the fences. That is why this one is rebuilt from a script instead of
pasted from a terminal.

## the command map

`sidecar/commands.go`, from `var commands = map[string]handler{` to its closing brace: **73 commands**.

```go
var commands = map[string]handler{
	"sidebar": (*workspace).sidebar, "history": (*workspace).history, "thread": (*workspace).thread,
	"channel_info": (*workspace).channelInfo, "directory": (*workspace).directory, "person": (*workspace).person,
	"statuses": (*workspace).statuses,

	"send": (*workspace).send, "edit": (*workspace).edit, "delete": (*workspace).remove,
	"schedule": (*workspace).schedule, "scheduled": (*workspace).scheduled, "unschedule": (*workspace).unschedule,
	"forward": (*workspace).forward, "permalink": (*workspace).permalink,
	"slash": (*workspace).slash, "commands": (*workspace).slashList,

	"react": (*workspace).react, "unreact": (*workspace).unreact, "emoji": (*workspace).emojiList,
	"pin": (*workspace).pin, "unpin": (*workspace).unpin, "pins": (*workspace).pins,
	"reactions": (*workspace).reactions,
	"save":      (*workspace).save, "unsave": (*workspace).unsave, "saved": (*workspace).saved,
	"drafts": (*workspace).drafts, "draft": (*workspace).draft, "save_draft": (*workspace).saveDraft,
	"edit_draft": (*workspace).editDraft, "delete_draft": (*workspace).deleteDraft,

	"mark_read": (*workspace).markRead, "mark_unread": (*workspace).markUnread, "mark_thread": (*workspace).markThread,
	"subscribe_thread": (*workspace).subscribe, "threads": (*workspace).threads, "activity": (*workspace).activity,
	"search": (*workspace).search, "files": (*workspace).files,

	"join": (*workspace).join, "leave": (*workspace).leave, "create": (*workspace).create,
	"rename": (*workspace).rename, "set_topic": (*workspace).setTopic, "set_purpose": (*workspace).setPurpose,
	"invite": (*workspace).invite, "kick": (*workspace).kick, "archive": (*workspace).archive,
	"mute": (*workspace).mute, "notify": (*workspace).notify, "set_keywords": (*workspace).setKeywords, "star": (*workspace).star, "move": (*workspace).move,
	"create_section": (*workspace).createSection, "delete_section": (*workspace).deleteSection,
	"open_dm": (*workspace).openDM, "close_dm": (*workspace).closeDM,
	"bookmarks": (*workspace).bookmarks, "add_bookmark": (*workspace).addBookmark, "remove_bookmark": (*workspace).removeBookmark,
	"usergroups": (*workspace).usergroups,

	"set_status": (*workspace).setStatus, "set_presence": (*workspace).setPresence, "set_profile": (*workspace).setProfile,
	"snooze": (*workspace).snooze, "typing": (*workspace).typing,
	"remind": (*workspace).remind, "reminders": (*workspace).reminders, "finish_reminder": (*workspace).finishReminder,

	"upload": (*workspace).upload, "save_file": (*workspace).saveFile, "thumb": (*workspace).thumb,
}
```

## the gateway switch

Every case label in `sidecar/live.go`'s frame switch, in the order they appear: **18 cases**.
`default` is included because a frame nothing handles is worth seeing.

```
case "hello":
case "message":
case "reaction_added", "reaction_removed":
case "user_typing":
case "presence_change":
case "manual_presence_change":
case "dnd_updated":
case "channel_marked", "im_marked", "group_marked", "mpim_marked":
case "channel_joined", "group_joined", "mpim_joined", "im_open", "mpim_open", "im_created",
		"channel_unarchive", "group_unarchive", "channel_rename", "group_rename":
case "channel_left", "group_left", "im_close", "mpim_close", "group_close", "channel_archive",
		"group_archive", "channel_deleted", "group_deleted":
case "user_change", "user_profile_changed", "user_status_changed":
case "pin_added", "pin_removed":
case "emoji_changed":
case "pref_change":
case "star_added", "star_removed":
case "message_deleted":
case "message_changed", "message_replied":
case "channel_topic", "channel_purpose", "group_topic", "group_purpose", "channel_name", "group_name":
```

## the card shapes

Every `Do::`, `Show::` and `Then::` variant the Rust half names, unique: **76 variants**.
This is the variants *used*, not the enum definitions, which is what a coverage table wants - a variant
defined and never named is a card nobody opens.

```
Do::Again
Do::Ask
Do::Confirm
Do::Copy
Do::CopyLink
Do::Dm
Do::Draft
Do::DropDraft
Do::Edit
Do::Forget
Do::Go
Do::Help
Do::Jump
Do::MarkUnread
Do::Nothing
Do::Open
Do::Pictures
Do::Pin
Do::Quit
Do::React
Do::ReadAll
Do::Reply
Do::Restart
Do::Scenery
Do::Show
Do::SignIn
Do::Sure
Do::Team
Do::Themes
Do::Without
Do::Write
Show::Activity
Show::Bookmarks
Show::Channel
Show::Channels
Show::Drafts
Show::Emoji
Show::Everything
Show::Files
Show::FilesOf
Show::Forward
Show::Invite
Show::Later
Show::Links
Show::Members
Show::Message
Show::Notify
Show::People
Show::Person
Show::Pins
Show::Remind
Show::Reminders
Show::Scheduled
Show::Search
Show::SearchFiles
Show::SearchIn
Show::Sections
Show::Snooze
Show::Status
Show::Teams
Show::Threads
Show::Who
Then::Bookmark
Then::Create
Then::Date
Then::Keywords
Then::Profile
Then::Purpose
Then::Remind
Then::RemindAt
Then::Rename
Then::Schedule
Then::Section
Then::Status
Then::Topic
Then::Upload
```

## emits inside commands.go

Every `w.emit("` in `sidecar/commands.go`, in order, with its line number: **2 emits**.

```
  847  w.emit("message_changed", said)
 1125  w.emit("error", obj{"code": "partial", "message": what})
```

