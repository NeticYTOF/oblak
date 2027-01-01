# the raw lists behind the coverage table

captured on 1 jan with a grep, kept here so that `docs/audits.md` section 37 can be checked against
the tree it was written from. nothing here is analysis; it is the command map, the gateway switch,
the card shapes, and the two greps that turned out to matter.

This file is the source for 37.2, 37.3 and 37.6. If the code moves, this goes stale the moment it
does - which is the point of `docs/README.md`'s first rule: a plan that lands takes its document
with it, and a captured list is only as good as the commit it was taken from.
# raw lists for the coverage table, captured 1 jan 18:33

```
Process started with PID 25960 (shell: powershell.exe)
Initial output:
### COMMAND MAP
var commands = map[string]handler{
	"sidebar": (*workspace).sidebar, "history": (*workspace).history, "thread": (*workspace).thread,
	"channel_info": (*workspace).channelInfo, "directory": (*workspace).directory, "person": (*workspace).person,

	"send": (*workspace).send, "edit": (*workspace).edit, "delete": (*workspace).remove,
	"schedule": (*workspace).schedule, "scheduled": (*workspace).scheduled, "unschedule": (*workspace).unschedule,
	"forward": (*workspace).forward, "permalink": (*workspace).permalink,
	"slash": (*workspace).slash, "commands": (*workspace).slashList,

	"react": (*workspace).react, "unreact": (*workspace).unreact, "emoji": (*workspace).emojiList,
	"pin": (*workspace).pin, "unpin": (*workspace).unpin, "pins": (*workspace).pins,
	"reactions": (*workspace).reactions,
	"save":      (*workspace).save, "unsave": (*workspace).unsave, "saved": (*workspace).saved,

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

// said reports whether an error is Slack's own, with one of these codes.
func said(err error, codes ...string) bool {
	var e *apiError
	if !errors.As(err, &e) {
		return false
	}
	for _, code := range codes {
		if e.Code == code {
			return true
		}
	}
	return len(codes) == 0
}

// done is the answer of a command that has nothing to give back. A thing that
// was already so is not a failure.
func done(err error, already ...string) (interface{}, error) {
	if len(already) > 0 && said(err, already...) {
		err = nil
	}
	return nil, err
}

// ---- the sidebar ----

type slackSection struct {
	ID    string `json:"channel_section_id"`
	Name  string `json:"name"`
	Type  string `json:"type"`
### GATEWAY EVENTS
case "hello":
case "message":
case "reaction_added", "reaction_removed":
case "user_typing":
case "presence_change":
case "manual_presence_change":
case "dnd_updated":
case "channel_marked", "im_marked", "group_marked", "mpim_marked":
case "channel_joined", "group_joined", "mpim_joined", "im_open", "mpim_open", "im_created",
case "channel_left", "group_left", "im_close", "mpim_close", "group_close", "channel_archive",
case "user_change", "user_profile_changed", "user_status_changed":
case "pin_added", "pin_removed":
case "emoji_changed":
case "pref_change":
case "star_added", "star_removed":
case "message_deleted":
case "message_changed", "message_replied":
case "channel_topic", "channel_purpose", "group_topic", "group_purpose", "channel_name", "group_name":
### CARDS: Show and Then and Do variants
Held,
Emoji(At),
Asked(&'static str, Value),
Item { glyph: glyph.into(), name: name.into(), does, ..Item::default() }
Nothing,
Go(String),
Dm(Vec<String>),
Jump { at: At, thread: Option<String> },
React(At, String),
Ask(&'static str, Value, String),
Sure(String, Box<Do>),
Confirm(String, Box<Do>),
Without(Box<Do>),
Show(Show),
Write(Then),
Open(String),
Copy(String, &'static str),
CopyLink(At),
Reply(At),
Edit(At),
Pin(At),
MarkUnread(At),
Again(At),
Forget(At),
ReadAll,
Team(String),
Draft(String),
DropDraft(String),
SignIn,
Pictures,
Scenery,
Themes,
Help,
Restart,
Quit,
Everything,
Channel(String),
Message(At),
Emoji(At),
Who(At),
Forward(At),
Remind(At),
Links(At),
Person(String),
Members(String),
Invite(String),
Sections(String),
Pins(String),
Bookmarks(String),
Files(Option<String>),
FilesOf(String),
Threads,
Activity,
Later,
Scheduled,
Reminders,
Search,
SearchIn(String),
SearchFiles,
Drafts,
Notify(String),
Channels,
People,
Teams,
Status,
Snooze,
Topic(String),
Purpose(String),
Rename(String),
Create { private: bool },
Section(String),
Bookmark(String),
Upload,
Schedule,
Remind,
RemindAt(At),
Status,
Date,
Keywords,
Profile(&'static str),
pub(crate) fn show(self) -> Show {
pub(crate) fn query_changed(&mut self) {
pub(crate) fn ask_query(&mut self, number: u64) {
pub(crate) fn fill_card(&mut self, ask: &Ask, data: &Value) {
pub(crate) fn write_status(&mut self, written: &str) {
pub(crate) fn set_status(&mut self, emoji: &str, words: &str, until: i64) {
pub(crate) fn set_keywords(&mut self, words: &str) {
pub(crate) fn upload(&mut self, paths: &[String]) -> Result<(), String> {
pub(crate) fn schedule(&mut self, at: i64) -> Result<(), String> {
pub(crate) fn delete(&self, at: &At) -> Do {

✅ Process 25960 has finished execution

Note: the blocklist could not check the program this command runs (powershell.exe), because it is only known when the command runs.
```

## emits inside commands.go (1 jan 18:35)

```
Process started with PID 33096 (shell: powershell.exe)
Initial output:
### every w.emit / emit( inside commands.go, with the function it is in
  821 edit                   w.emit("message_changed", said)
 1093 sayWhatCouldNotBeRead  w.emit("error", obj{"code": "partial", "message": what})

✅ Process 33096 has finished execution

Note: the blocklist could not check the program this command runs (powershell.exe), because it is only known when the command runs.
```
