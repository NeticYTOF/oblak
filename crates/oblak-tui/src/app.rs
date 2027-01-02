//! The UI's state. One struct, owned by the event loop, borrowed by the painter.

use serde_json::Value;
use std::collections::HashMap;
use std::time::{Duration, Instant};
use crate::cards::Card;
use crate::complete::Complete;
use crate::draft::Draft;
use crate::looks::Look;
use crate::motion::Motion;
use crate::scenery::World;
use crate::theme::Theme;
use oblak_protocol::SessionState;
use oblak_store::Message;
use ratatui::layout::Rect;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Focus {
    Sidebar,
    Main,
    /// The thread pane, while a thread is open and `Tab` has put the keys in it. 5.3 used to say
    /// there were only two, and that a thread longer than the pane needed no cursor of its own;
    /// that was overruled on 28 dec (review-log 485).
    Thread,
}

/// One pinned message: enough to list it and jump to it, and nothing that has to be
/// fetched again to draw the list.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Pin {
    pub ts: String,
    pub text: String,
    pub user_id: String,
}

/// 10.12's action list, in the order the spec draws it: the label a person reads, the key that does
/// it, and whether the row is only there for your own message. Every row is a key the message list
/// already binds and choosing the row presses that key, so the menu cannot drift from the keys it
/// lists (review-log 437).
pub const MENU: &[(&str, char, bool)] = &[
    ("react", 'r', false),
    ("reply in thread", 't', false),
    ("copy text", 'y', false),
    ("copy link", 'l', false),
    ("pin", 'p', false),
    ("edit", 'e', true),
    ("delete", 'd', true),
];

/// How many keymap lines fit on one page. The pane pages by this, so the count and the
/// drawing cannot disagree.
pub const HELP_ROWS: usize = 14;

/// The keymap, in the order a person meets it: what works everywhere, then the sidebar,
/// then the message list, then the composer. Only keys that are wired appear here.
pub const KEYS: &[(&str, &str)] = &[
    ("", "everywhere"),
    ("ctrl+q", "quit"),
    ("ctrl+k", "quick switcher: type a name"),
    ("ctrl+f", "search"),
    ("ctrl+g", "the message the last toast was about"),
    ("ctrl+b", "focus the sidebar or the message pane"),
    ("ctrl+shift+l", "every channel, join from here"),
    ("alt+down / alt+up", "next / previous unread channel"),
    ("esc", "back one level"),
    ("?", "this list"),
    ("/", "search the keymap; filter a channel"),
    ("alt+u", "mark unread from this message"),
    ("left / right", "close or open the section"),
    ("n / N", "next / previous match"),
    ("ctrl+,", "settings"),
    ("f2", "themes: try one on, enter keeps it"),
    ("f3", "the scenery, on or off"),
    ("alt+1 / 2 / 3", "everything, only people, activity"),
    ("ctrl+shift+d", "diagnostics"),
    ("", "sidebar"),
    ("up / down / k / j", "move"),
    ("enter", "open the channel"),
    ("m", "mark this channel read"),
    ("alt+m", "mute or unmute this channel"),
    ("n / N", "next / previous unread row"),
    ("x", "leave this channel, with a confirm"),
    ("T", "set the topic of this channel"),
    ("E", "rename this channel"),
    ("X", "archive this channel"),
    ("ctrl+n", "create a channel"),
    ("M", "mark every channel read (twice)"),
    ("A", "what is unread, across channels"),
    ("I", "topic, purpose, members, pins"),
    ("D", "cloud drafts"),
    ("C", "channel browser"),
    ("L", "channel browser"),
    ("", "message list: tab here from the composer"),
    ("up / down / k / j", "move"),
    ("enter", "open the thread"),
    ("g g", "the first loaded message"),
    ("G", "the last loaded message"),
    ("ctrl+u / ctrl+d", "up or down one screen"),
    ("t", "thread"),
    ("r", "enter adds, backspace removes"),
    ("R", "who reacted with what"),
    ("e", "edit your own message"),
    ("d / backspace", "delete your own message (press twice)"),
    ("i", "person card for the author"),
    ("p", "pin or unpin this message"),
    ("P", "the list of pinned items"),
    ("b", "bookmarks"),
    ("o", "save the message's file and open it"),
    ("y", "copy the message text"),
    ("l", "copy the permalink"),
    ("space", "read the message in full"),
    ("u", "the first unread message"),
    ("v", "the message's ts, author and contents"),
    ("w", "open the link on a preview"),
    ("ctrl+shift+g", "the workspace's user groups"),
    ("m", "mark this channel read, from here"),
    ("ctrl+enter", "the action list for this message"),
    ("a", "attach by typed path"),
    ("", "composer: the keys are here by default"),
    ("any key", "text"),
    ("enter", "send"),
    ("shift+enter", "a new line in the draft"),
    ("ctrl+j", "a new line where shift+enter fails"),
    ("tab", "hand the keys to the message list"),
    ("ctrl+o", "attach a file"),
    ("left / right", "move the caret in the draft"),
    ("up / down", "a line up or down in the draft"),
    ("home / end", "the start or the end of the draft"),
    ("ctrl+e", "edit your last message"),
    (":", "picker, empty draft"),
    ("#", "channel completion"),
    ("@", "mention completion"),
    ("", "settings"),
    ("up / down / k / j", "move"),
    ("h / l", "the previous or next value"),
];

/// One row of the channel browser: what to call the channel and whether the user is
/// already in it, which is what decides whether enter opens it or joins it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BrowseRow {
    pub id: String,
    pub name: String,
    pub member: bool,
    pub archived: bool,
    /// How many people are in it, from `channelRowOf`'s `members`. 10.20 says the browser shows it
    /// and the row dropped it (review-log 413).
    pub members: i64,
    pub topic: String,
}

/// One workspace the sidecar holds a session for: what the picker lists and what a switch
/// needs. The name is what a person recognises; the id is what every command takes.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Workspace {
    pub team_id: String,
    pub name: String,
    pub domain: String,
    pub user: String,
    pub state: String,
}

/// What an Activity row is about: a channel with unreads, or a thread being followed. The two
/// are different things on screen and different things to open, which is why this is a kind
/// and not a flag.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ActivityKind {
    #[default]
    Unread,
    Thread,
}

/// The Activity view's filter. The view opens on `All`, which is everything it has.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ActivityFilter {
    #[default]
    All,
    Threads,
    Unreads,
}

impl ActivityFilter {
    pub fn next(self) -> Self {
        match self {
            ActivityFilter::All => ActivityFilter::Threads,
            ActivityFilter::Threads => ActivityFilter::Unreads,
            ActivityFilter::Unreads => ActivityFilter::All,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            ActivityFilter::All => "all",
            ActivityFilter::Threads => "threads",
            ActivityFilter::Unreads => "unreads",
        }
    }
}

/// One row of the activity view: a channel Slack reports as unread.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ActivityRow {
    pub kind: ActivityKind,
    pub channel_id: String,
    pub channel_name: String,
    pub mentions: u32,
    pub muted: bool,
    /// Where the channel's read cursor is: the unread expansion starts just after it.
    pub last_read: String,
    /// Thread rows: the root of the thread, and the newest reply, which is what dates the row.
    pub root_ts: String,
    pub last_ts: String,
}

/// A person card: what the sidecar's person reply says about one account.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Person {
    pub id: String,
    pub display_name: String,
    /// The handle: Slack's `name` for a person, which is what a mention is typed by.
    pub handle: String,
    pub real_name: String,
    pub title: String,
    pub email: String,
    pub timezone: String,
    pub status: String,
    pub is_bot: bool,
    pub deleted: bool,
    /// Whether the person is gone from the workspace: main calls this `gone`, this branch has
    /// carried it as `deleted` and now has both, filled from the same wire field.
    pub gone: bool,
    /// The emoji of the person's status, when they set one.
    pub emoji: Option<String>,
    /// What Slack says the person is doing: `presence` in the users list (commands.go:764)
    /// and in the person command, which asks `users.getPresence` and lets `dnd.info`
    /// override it. Unknown is what a workspace that has not asked yet should say.
    pub presence: Presence,
    /// What the person chose to be called by, and how to reach them: `profile.pronouns` and
    /// `profile.phone` in the users list (wire.go:415-416), flat on wireUser.
    pub pronouns: String,
    pub phone: String,
    /// Seconds east of UTC, Slack's `tz_offset` (wire.go:409). Zero is a real offset, so this
    /// is only meaningful beside `timezone`.
    pub tz_offset: i32,
}

impl Person {
    /// The name to draw for this person. There is one stored name: the display name when the
    /// workspace gave one, and the handle when it did not, which is what Slack itself shows.
    pub fn shown(&self) -> &str {
        if self.display_name.is_empty() {
            &self.handle
        } else {
            &self.display_name
        }
    }
}
/// What is waiting in a workspace that is not open.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Elsewhere {
    pub unread: bool,
    pub mention: u32,
    /// Slack no longer takes its session.
    pub expired: bool,
}

/// How far a list is scrolled, which only the painter can work out.
#[derive(Debug, Default)]
pub struct Scroll {
    /// Lines between the end of the list and the bottom of the window.
    pub up: std::cell::Cell<usize>,
    /// The most `up` can be, as of the last frame.
    pub most: std::cell::Cell<usize>,
    /// The last message there was when it was last drawn.
    pub last: std::cell::RefCell<String>,
    /// Which message the cursor was on, of how many, when it was last drawn. A cursor that has
    /// moved since is brought into sight, and one that has not leaves the scroll alone.
    pub(crate) seen: std::cell::Cell<Option<(usize, usize)>>,
}

impl Scroll {
    /// Back to the end, as a list that has just been opened.
    pub fn reset(&self) {
        self.up.set(0);
        self.seen.set(None);
    }
}

/// One line of the sidebar that can be gone to: a section's name, or a row under it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stop {
    Section(usize),
    Row(usize),
}

/// What a click on a place does. Everything here also has a key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hit {
    Tab(Tab),
    Stop(Stop),
    Message(usize),
    /// The same in the thread.
    Reply(usize),
    Thread(usize),
    Reaction { message: usize, which: usize, thread: bool },
    /// The button that adds one.
    React { message: usize, thread: bool },
    File { message: usize, which: usize, thread: bool },
    Person { message: usize, thread: bool },
    /// The channel's name, over its messages.
    Channel,
    Newest,
    /// One of the names that would finish a word.
    Choice(usize),
    More,
    Teams,
    Me,
    CloseThread,
    Composer,
    Send,
    Switcher,
    Themes,
    Item(usize),
    /// A card's own ground: a click on it goes no further.
    Nothing,
}

/// The rail's three views of the sidebar, as in Slack.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Home,
    Dms,
    Activity,
}

impl Tab {
    pub const ALL: [Self; 3] = [Self::Home, Self::Dms, Self::Activity];

    pub const fn name(self) -> &'static str {
        match self {
            Self::Home => "Home",
            Self::Dms => "DMs",
            Self::Activity => "Activity",
        }
    }
}

/// One bookmark: what to call it and where it goes. A bookmark with no link still
/// lists, because the title is the only thing the user can act on.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Bookmark {
    pub title: String,
    pub link: String,
    pub kind: String,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum RowKind {
    #[default]
    Channel,
    Private,
    Dm,
    GroupDm,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Presence {
    Active,
    Away,
    Dnd,
    #[default]
    Unknown,
}

impl Presence {
    /// Slack's word for a presence state as the enum. One place, because the sidebar row and
    /// the person card each matched the same three strings (apply.rs had two copies).
    pub fn of(state: &str) -> Presence {
        match state {
            "active" => Presence::Active,
            "away" => Presence::Away,
            "dnd" => Presence::Dnd,
            _ => Presence::Unknown,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct Row {
    pub id: String,
    pub name: String,
    /// The person a DM row stands for, empty on a channel: the key a `presence_changed` event
    /// matches on (review-log 515).
    pub user: String,
    pub kind: RowKind,
    pub unread: u32,
    pub mention: u32,
    pub muted: bool,
    pub presence: Presence,
    /// The channel's read marker as Slack last reported it, empty when unknown.
    pub last_read: String,
    /// The channel's newest ts as the sidebar last reported it, empty when unknown. This is
    /// what `mark_read` marks up to for a row that is not open, since the client only holds
    /// messages for the channel on screen.
    pub latest: String,
    pub member: bool,
    /// Whether Slack reports the channel archived. The sidebar has always sent it - `channelRowOf`
    /// carries `archived` - and the client dropped it, so 10.12's "an archived channel has no pin
    /// row" had nothing to read (review-log 583).
    pub archived: bool,
    /// The channel's topic and purpose as Slack words them: `topic.value` and
    /// `purpose.value` on a conversation (`sidecar/commands.go:707-708`).
    pub topic: String,
    pub purpose: String,
    /// How many people are in it, Slack's `member_count` (`commands.go:706`). Not the same
    /// fact as `member`, which is whether this reader is one of them.
    pub member_count: u32,
}

impl Row {
    /// Whether this row is a channel rather than a person: 10.9 draws the two differently, and
    /// a private channel is still a channel.
    pub fn is_channel(&self) -> bool {
        matches!(self.kind, RowKind::Channel | RowKind::Private)
    }

    /// The row's name as a sentence says it: `#` for a channel, private ones included, and
    /// `@` for a person or a group. That is the same split cards.rs:860 uses for its glyph, so
    /// a sentence and the list agree about what a row is.
    pub fn title(&self) -> String {
        if self.is_channel() {
            format!("#{}", self.name)
        } else {
            format!("@{}", self.name)
        }
    }
}

/// The mark 10.9 gives a presence state, as the settings row draws it: `●` active, `○` away, `◌`
/// do not disturb, `?` unknown. One function so the row and the sidebar cannot drift apart in which
/// glyph means what (review-log 596).
fn presence_mark(state: &str) -> &'static str {
    match state {
        "active" => "\u{25cf}",
        "away" => "\u{25cb}",
        "dnd" => "\u{25cc}",
        _ => "?",
    }
}

/// Whether every letter of `q` appears in `name`, in order but not necessarily together: the fuzzy
/// half of 10.18's "fuzzy-matched", so `gnrl` still finds `general` (review-log 423).
fn subsequence(name: &str, q: &str) -> bool {
    let mut rest = name.chars();
    q.chars().all(|c| rest.any(|n| n == c))
}

/// Whether row `a` moved more recently than row `b`. Slack ts are "seconds.micros", so the numeric
/// compare is the right one, and a row whose ts never arrived sorts last rather than first.
fn newer_first(app: &App, a: usize, b: usize) -> std::cmp::Ordering {
    let ts = |i: usize| -> f64 {
        app.rows
            .get(i)
            .map(|r| r.latest.parse::<f64>().unwrap_or(0.0))
            .unwrap_or(0.0)
    };
    ts(a)
        .partial_cmp(&ts(b))
        .unwrap_or(std::cmp::Ordering::Equal)
}

/// One row of the drafts list: a draft Slack holds, or one only this device has.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DraftRow {
    pub channel: String,
    pub text: String,
    /// Only on this machine. 1.x says the list says `on this device` for those, because a draft
    /// that lives here and not on Slack is a draft that goes when this machine does (review-log 427).
    pub local: bool,
}

#[derive(Debug, Clone, Default)]
pub struct Section {
    /// Slack's id for the section, and what kind of section it is: `id` and `kind` on
    /// wireSection (`sidecar/wire.go`, filled at `commands.go:367`). The client dropped both,
    /// and move_section/delete_section take the id.
    pub id: String,
    pub kind: String,
    pub name: String,
    pub rows: Vec<usize>,
    pub collapsed: bool,
}

/// One row of a search answer: enough to draw the row and to open what it points at.
#[derive(Debug, Clone)]
pub struct SearchHit {
    pub channel_id: String,
    pub channel_name: String,
    pub user_id: Option<String>,
    pub ts: String,
    pub text: String,
}

/// One row of 10.21's channel file list: what `files` answers, which is the file's identity, its
/// name, its size, when it was shared and who shared it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ChannelFile {
    pub id: String,
    pub name: String,
    pub bytes: u64,
    pub user_id: String,
    pub created: i64,
    pub permalink: String,
}

/// One row of a files search answer.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FileHit {
    pub id: String,
    pub name: String,
    pub bytes: u64,
}

pub struct App {
    pub team: String,
    /// The id the sidecar's commands take, as opposed to the name on screen.
    pub team_id: String,
    pub state: SessionState,
    pub sections: Vec<Section>,
    pub rows: Vec<Row>,
    /// Flat order the cursor walks: section, then its rows.
    pub order: Vec<usize>,
    pub cursor: usize,
    pub focus: Focus,
    pub open_channel: Option<usize>,
    pub msg_cursor: usize,
    /// A `g` was pressed and is waiting for its second `g`. Anything else drops it.
    pub pending_g: bool,
    /// How many message rows the list had on the last frame, so a page key moves by a screen
    /// rather than by a number nobody can see.
    pub msg_page: std::cell::Cell<usize>,
    /// Older pages. `reached_start` is the channel's beginning, `history_cursor` is where the
    /// next older page starts, and `history_asked` says a page is already in flight so the
    /// loop asks once rather than once per frame.
    pub reached_start: bool,
    pub history_cursor: Option<String>,
    pub history_asked: bool,
    pub draft: Draft,
    /// Where the caret sits in the draft, in bytes, or `None` for the end of it. `None` is what a
    /// draft has before an arrow key touches it and what every whole-draft write leaves behind, so
    /// a composer nobody has moved in behaves exactly as it did while the draft was append-only
    /// (review-log 433).
    pub caret: Option<usize>,
    /// The fixed end of a selection, or `None` when nothing is selected. `caret` is the moving end,
    /// so shift+arrows grow the range and a plain arrow drops it (review-log 434).
    pub anchor: Option<usize>,
    /// 10.12's action list: `Some(row)` while it is open, `None` when it is not (review-log 437).
    pub menu: Option<usize>,
    /// The directory the file picker was in when a file was last attached from it, so the second
    /// `Ctrl+O` of a session opens where the first one ended rather than in the sidecar's own
    /// directory. Remembered for the session and not on disk: a client that writes nothing but a
    /// token should not start writing a picker history (review-log 444).
    pub pick_last: Option<String>,
    /// The message detail overlay: the exact ts, who wrote it, where it sits and what it carries.
    /// Open on `v`, closed by any key (review-log 446).
    pub detail_open: bool,
    /// Set by `u` when the unread messages are older than the loaded page: the cursor goes to the
    /// top, which is what makes the loop ask for a page, and the page that lands puts the cursor on
    /// the divider (review-log 447).
    pub jump_unread: bool,
    /// The message selected inside an expanded activity row, or `None` when the row is not open. A row
    /// that expands into its messages and then cannot point at one of them makes the reader open the
    /// channel and find the message again (review-log 449).
    pub activity_msg: Option<usize>,
    /// The ts to land on when the next channel opens, set by choosing a message in an activity row.
    /// Cleared by the open that uses it, so it cannot outlive the press that set it.
    pub land_ts: Option<String>,
    /// The title the terminal was last given, so the escape is written when it changes and not once
    /// per frame (review-log 450).
    pub title_sent: String,
    /// 453: channels muted on this device. Slack keeps mute as a preference on its own side;
    /// until a live session can be asked to store it, this is the client's own list, it does
    /// not survive a restart, and the spec's "no bell, no title change" holds here because the
    /// unread total and the title both skip these channels.
    pub muted_local: Vec<String>,
    /// How long the last frame took to draw and flush, in milliseconds. The project's own promise is
    /// key to paint under 16 ms at 200x60, and nothing measured it: the diagnostics pane showed the
    /// sidecar's numbers and none of this side's (review-log 451).
    pub frame_ms: f32,
    /// Where the reader was in a channel the last time they left it, keyed by channel id and held as
    /// the ts of the message rather than its index: the window moves under an index, and a ts still
    /// names the same message after a reload (review-log 441).
    pub read_pos: std::collections::HashMap<String, String>,
    pub status: String,
    pub thread_open: bool,
    /// The thread on screen: its root ts, its replies as the sidecar sent them, and
    /// who is in it. A thread is a page of its own, not a filter over the list.
    pub thread_root: Option<String>,
    /// The channel the open thread lives in, kept so an older page can be asked for from the pane's
    /// own keys (review-log 504).
    pub thread_channel: Option<String>,
    /// Whether the thread on screen is followed, as the sidecar last said. A followed thread's
    /// replies reach Activity; the header says which it is.
    pub thread_following: bool,
    pub thread_messages: Vec<Message>,
    /// The reply the thread pane's cursor is on, which is a position in `thread_messages` and
    /// nothing to do with `msg_cursor`: walking a thread must not move the message selection
    /// underneath it (review-log 486).
    pub thread_cursor: usize,
    /// Replies that landed in the open thread while the pane was not at its end. 10.4 puts them on
    /// a line above the composer with `Enter` jumping to them, so a reply cannot move the window
    /// under someone reading the top of a long thread (review-log 499).
    pub new_replies: usize,
    /// The cursor for the next page of replies, when the sidecar says there is one, and whether the
    /// page on its way is an older one. 10.4: "replies page upward like the main list", and the
    /// reply's `next_cursor` was being dropped on the floor (review-log 504).
    pub thread_next: Option<String>,
    pub thread_paging: bool,
    pub thread_participants: Vec<String>,
    /// Who is typing in the open channel, by id and name, in the order they started. The
    /// hint is built from this at draw time: the spec names two people, and a
    /// `typing_stop` has to take one off without taking the others with it.
    pub typing: Vec<(String, String)>,
    /// Who is typing in the open thread, kept apart from the channel's list: 10.13 says typing in a
    /// thread shows only in that thread pane, and a thread's notice used to land in the channel hint
    /// (review-log 587).
    pub thread_typing: Vec<(String, String)>,
    /// Our own user id, from the session line: what says which messages are ours to
    /// edit or delete.
    pub self_id: String,
    /// The open channel's header extras: the counts the sidecar sends with the open
    /// reply, -1 when it did not send one, and the topic line.
    pub head_pins: i64,
    pub head_bookmarks: i64,
    /// How many people are in the open channel, as the open reply said. -1 when it did not say:
    /// "0 members" for an unknown number would be a lie.
    pub head_members: i64,
    pub head_topic: String,
    /// The quick switcher: what has been typed into it and which hit the cursor is on.
    pub switching: bool,
    /// The thread root a page is outstanding for, if any. A page naming another root is one nobody
    /// is waiting for (review-log 677).
    pub thread_asked: Option<String>,
    /// The channel an open request is outstanding for, if any. A reply that names a different
    /// channel is a reply nobody is waiting for any more (review-log 676).
    pub opening: Option<String>,
    pub switch_query: String,
    pub switch_cursor: usize,
    /// The channel's pinned messages, as the sidecar answered them.
    pub pins: Vec<Pin>,
    pub pins_open: bool,
    /// Whether the list on screen has been answered yet. A pane that opens on the press and
    /// stays empty until the reply says `loading`, because "no pins" before the answer is a lie.
    pub pins_loaded: bool,
    /// The channel's bookmarks, as the sidecar answered them.
    pub bookmarks: Vec<Bookmark>,
    pub bookmarks_open: bool,
    pub bookmarks_loaded: bool,
    pub bookmark_cursor: usize,
    /// The person card for whoever wrote the selected message, when one is open.
    pub person: Option<Person>,
    pub person_open: bool,
    /// Whether the card that is open has its answer yet. A card that is open and unanswered says
    /// `loading`: an empty card before the reply is a lie the person cannot tell from the truth.
    pub person_asked: bool,
    /// The activity view: channels Slack says are unread, and whether the counts may
    /// be behind what Slack last knew.
    pub activity: Vec<ActivityRow>,
    pub activity_open: bool,
    pub activity_cursor: usize,
    pub activity_stale: bool,
    pub activity_filter: ActivityFilter,
    /// What Slack counted for the header: the channels it calls unread and the mentions in them.
    /// 10.11 draws all three numbers, and the pane drew the number of rows it happened to hold,
    /// which is neither of them (review-log 481).
    pub activity_unreads: u32,
    pub activity_mentions: u32,
    /// The unread row that has been opened into its messages, and those messages. Loaded on
    /// demand: opening Activity never walks history, which is what keeps it cheap.
    pub activity_expanded: Option<String>,
    pub activity_messages: Vec<Message>,
    pub activity_asked: bool,
    /// Whether the open view has its answer yet. Open and unanswered says `loading`: `nothing
    /// unread` before the reply is a claim the pane has no answer for.
    pub activity_loaded: bool,
    /// Set when `M` has been pressed once, so a second press is what marks everything
    /// read: one key that clears every unread badge should never be a slip.
    pub mark_armed: bool,
    /// The channel a `x` has armed to leave. Leaving is the one thing in the sidebar that a
    /// second keypress cannot undo, so it takes two.
    pub leave_armed: Option<String>,
    /// The channel whose archive is waiting for a second `X`.
    pub archive_armed: Option<String>,
    /// Set when a reply makes the sidebar stale, so the loop asks for it again.
    pub sidebar_wanted: bool,
    /// The channel browser: every channel in the workspace, paged, with whether the
    /// user is in it.
    pub browse: Vec<BrowseRow>,
    pub browse_open: bool,
    /// Whether the open browser has its answer yet. Open and unanswered says `loading`: an empty
    /// browser before the reply reads as "no channels in this workspace", which is a lie.
    pub browse_asked: bool,
    pub browse_cursor: usize,
    pub browse_next: String,
    /// Set when the next channels page should be appended rather than replace the list.
    pub browse_more: bool,
    /// 10.21: the open channel's files, as the sidecar answered them.
    pub files: Vec<ChannelFile>,
    pub files_open: bool,
    /// 10.24: the workspace's user groups as a pane, where the cursor is in it, and whether the
    /// session has already answered `usergroups` - the same answer feeds `@` completion, so the
    /// pane does not ask again for a list it holds.
    pub groups_open: bool,
    pub groups_cursor: usize,
    pub groups_asked: bool,
    /// Whether the pane that is open has its answer yet: open and unanswered says `asking the
    /// sidecar`, because an empty list before the reply reads as a channel with no files.
    pub files_asked: bool,
    pub files_cursor: usize,
    /// The cursor the last page carried, empty when there is no page behind this one.
    pub files_next: String,
    /// Set when the next files page is appended rather than replacing the list.
    pub files_more: bool,
    /// Set while a page is on its way, so the last row says so instead of the pane looking stuck.
    pub files_loading: bool,
    /// The sidecar's own words when the ask failed, so the pane can say them and offer `r`.
    pub files_error: Option<String>,
    /// The drafts list: every cloud draft, so a message started on another machine is
    /// findable without opening each channel to look.
    pub drafts_open: bool,
    pub draft_cursor: usize,
    pub drafts_pane_wanted: bool,
    /// Text the loop should put on the clipboard: a copied message, or the permalink the
    /// sidecar just answered with.
    pub pending_copy: Option<String>,
    /// Who reacted with what on one message: the emoji and the people, as names.
    pub reactions_detail: Vec<(String, Vec<String>)>,
    pub reactions_open: bool,
    /// Whether the open detail has its answer yet. Open and unanswered says `loading`: an empty
    /// pane before the reply reads as a message with no reactions.
    pub reactions_asked: bool,
    /// The ts of the message drawn in full, when one is. A row is one line so a channel
    /// stays scannable; this is how the rest of a long message is read.
    pub expanded: Option<String>,
    /// The keymap, as one paged list. It is the app's own list, not the spec's: a key
    /// that is not wired is not in here.
    pub help_open: bool,
    pub help_page: usize,
    /// What has been typed into the help pane's `/` line, and whether that line has the keys.
    /// 10.16 says the keymap is "paged, searchable with `/`"; the pane only ever paged it
    /// (review-log 419).
    pub help_query: String,
    pub help_searching: bool,
    /// How many key rows the help pane had on the last frame: a page is what fits, so a tall
    /// screen pages less often than a short one.
    pub help_rows: std::cell::Cell<usize>,
    /// A completion open in the composer: the character that started it (`#` for a
    /// channel) and what has been typed after it.
    pub completing: Option<char>,
    pub complete_query: String,
    pub complete_cursor: usize,
    /// The workspace's people, for `@` mentions: the directory reply, kept for the
    /// session because a mention is typed far more often than a directory changes.
    pub directory: Vec<(String, String)>,
    /// The workspace's user groups, from `usergroups`: id, handle, name. A group mention is
    /// a different thing from a person, so it is kept apart and only joined into the
    /// mention list, where the handle is what gets typed and the name is what is drawn.
    pub groups: Vec<(String, String, String)>,
    /// A mention that arrived while the user was looking somewhere else: the channel's
    /// name, for the status line and one bell.
    pub mention_notice: Option<String>,

    /// Set when a message carries an author nobody has resolved yet; the loop turns it
    /// into one `people` request for the page.
    pub names_wanted: bool,
    /// Half-written messages per channel, so switching away and back does not throw
    /// away what was typed. In memory only: nothing writes these to disk yet.
    /// Emoji used most recently, newest first. Nothing here reads it yet: this branch has no
    /// picker that orders by it, so it records and stops.
    /// Which channel was last open in each workspace, by team id, so a start opens where the
    /// person left off.
    pub last_in: HashMap<String, String>,
    /// The channel the last session ended in.
    pub last_open: Option<String>,
    /// The sections that are closed, by name. This branch closes a section through one list in
    /// the settings; this is that list, in memory.
    pub folded: std::collections::HashSet<String>,
    /// Whether pictures are drawn or only named.
    pub show_pictures: bool,
    /// The workspaces the session knows, by id and name.
    pub teams: Vec<(String, String)>,
    /// Until when notifications are held, in seconds since the epoch, nought when they are not.
    pub snooze: i64,
    /// The oldest message the open channel has shown a divider for.
    pub new_from: Option<String>,
    /// Whether there is something newer than what is on screen.
    pub newer: bool,
    /// Whether the sidebar counts unread replies in threads.
    pub threads_unread: bool,
    /// The workspace's own emoji, by name.
    pub own_emoji: Vec<String>,
    /// What a shortcode is an alias of, as the workspace names them.
    pub emoji_alias: HashMap<String, String>,
    /// Whether the list is on its way somewhere, which stops a second jump being taken.
    pub moving: bool,
    /// The lookups already made, so the same one is not asked for twice.
    pub looked_up: std::collections::HashSet<(&'static str, String)>,
    /// Things for the terminal or the system to do, taken by the loop each frame.
    pub effects: Vec<Effect>,
    /// What is waiting in each workspace that is not the open one.
    pub elsewhere: HashMap<String, Elsewhere>,
    /// How far the message list is scrolled.
    pub scroll: Scroll,
    /// How far the thread pane is scrolled.
    pub thread_scroll: Scroll,
    /// The words last written to the account for each place, so the same draft is not written
    /// twice. This one is this branch's own: main has no cloud drafts at all.
    pub sent_drafts: HashMap<String, String>,
    /// Which of the rail's three views the sidebar is showing.
    pub tab: Tab,
    pub recent: Vec<String>,
    pub drafts: std::collections::HashMap<String, String>,
    /// Slack's own cloud drafts. A struct rather than the (id, channel id, text) tuple it was: the Restored into an empty
    /// composer when a channel opens, and left on Slack until something deletes them.
    pub cloud_drafts: Vec<crate::cloud::CloudDraft>,
    /// Set when the open reply wants the cloud drafts asked for.
    pub drafts_wanted: bool,
    /// Set when the composer changed, so the loop knows there is something to write
    /// back to Slack as a cloud draft.
    pub draft_dirty: bool,
    /// Where the keys go in the main pane. The composer has focus by default, the way
    /// Slack behaves: a printable key is text and enter sends. Tab moves focus to the
    /// message list, where the command letters work and enter opens the thread; esc
    /// comes back here. One focus, two sets of keys, no letter doing two jobs.
    pub composer_focus: bool,
    pub pin_cursor: usize,
    /// The ts of the message the composer is editing, when it is editing one.
    pub editing: Option<String>,
    /// The ts of the message waiting for a second `d` to delete it.
    pub deleting: Option<String>,
    /// When the last typing notice arrived, so the loop can drop it after silence.
    /// Who this workspace is signed in as, from the sidebar's `me`. The sidebar says it
    /// beside the team name, because a person checking the wrong account is looking at
    /// the top of the screen.
    pub me: Option<String>,
    pub typing_at: Option<std::time::Instant>,
    /// This workspace's own emoji from `emoji.list`: name and url, loaded once a session and
    /// kept, because Slack's list does not change under a running client (ui-spec 10.6).
    pub custom_emoji: Vec<(String, String)>,
    /// Asked for and answered, so the picker asks once and not on every open.
    pub emoji_asked: bool,
    /// The ask is due and the loop has not sent it yet.
    pub emoji_wanted: bool,
    /// The one line the client says in a toast, and when it was raised. 7.4: bottom right, over
    /// the status line, three seconds, never more than one. A result with no other home goes here
    /// - `copied link`, `saved to <path>` - and an error stays in the status line.
    pub toast: Option<String>,
    pub toast_at: Option<std::time::Instant>,
    /// What the toast was about: the channel and the message, so `ctrl+g` can go there
    /// (ui-spec 7.4, review-log 461).
    pub toast_jump: Option<(String, String)>,
    /// The send waiting for an answer, as its request id and its text. 474: a send the sidecar
    /// accepted and Slack then refused is a reply, and the words were gone with the draft; the id
    /// is what ties the refusal to the message it is about.
    pub send_wait: Option<(u64, String)>,
    /// The sign-out row has been pressed once and is waiting for the second press.
    pub sign_out_armed: bool,
    /// The sign-in card, open while the sidecar is walking somebody through a login. It is
    /// fed by the sidecar's `login` lines, and nothing opens it from an event.
    pub sign_in: Option<SignIn>,
    /// The query being typed, and whether the search line has the keyboard.
    /// The file id of the upload that is moving, as the progress line named it: it is what a
    /// cancel is sent with, and it is empty when nothing is going out (review-log 377).
    pub upload_id: String,
    /// The path prompt for ctrl+o, and the upload it started: name and percent, so
    /// the composer can say what is happening while it happens.
    pub path_prompt: bool,
    pub path_input: String,
    /// Set when the path prompt is being used to choose where files are saved rather than
    /// to pick one to attach: one prompt, two questions, and the answer goes somewhere
    /// different.
    pub save_to_prompt: bool,
    /// The keyword prompt, sharing the one-line path prompt the attach key and `save to` use.
    pub keywords_prompt: bool,
    /// The quiet-hours prompt, on the same line.
    pub quiet_prompt: bool,
    /// The file picker ctrl+o opens when no path is typed: the directory it is
    /// showing, its entries, and where the cursor is in them.
    pub picking: bool,
    pub pick_dir: String,
    pub pick_entries: Vec<String>,
    /// What has been typed into the picker. 10.19: "typing a path narrows the list" - the picker
    /// listed the whole directory and typing did nothing at all (review-log 415).
    pub pick_query: String,
    pub pick_cursor: usize,
    pub reacting: bool,
    /// The message the reaction picker was opened for. The picker outlives the pane it was opened
    /// from - it is an overlay over the composer - so the target is remembered when it opens rather
    /// than read from whichever list happens to have the cursor when the emoji is chosen
    /// (review-log 490).
    pub react_ts: Option<String>,
    /// The composer's emoji picker: the same grid the reaction picker uses, with enter putting
    /// the shortcode into the draft instead of sending a reaction.
    pub emoji_picking: bool,
    pub react_cursor: usize,
    /// The skin tone picked with `1`-`6`, remembered for the session. `1` is the default, which is
    /// what Slack calls the absence of a `skin-tone` shortcode (ui-spec 10.6, review-log 428).
    pub emoji_tone: u8,
    /// What has been typed into the emoji overlay's query line. 10.6 filters the table by
    /// substring as a name is typed, and the overlay had no line to type into (review-log 418).
    pub emoji_query: String,
    /// Where the last file was saved, waiting for the loop to hand it to the opener.
    pub last_saved: Option<String>,
    /// When the last typing notification went out, so a keystroke every 200ms does not ask
    /// Slack every time. Client state, not anything Slack sends: complete.rs:389 sets it.
    pub typed: Option<Instant>,
    /// This person's own presence, which only the UI holds: cards.rs:1017 asks whether it is
    /// Away to sort the menu. Not from Slack, so it is App state rather than a store field.
    pub presence: Presence,
    pub upload_name: Option<String>,
    pub upload_percent: u32,
    /// A file being saved: its name, and how far the bytes have got. `None` for the percent means
    /// the file host did not say how big the file is, and the line says so instead of `0%`
    /// (review-log 378).
    pub save_name: Option<String>,
    pub save_percent: Option<u32>,
    /// The file a `save_file` was sent for, while the answer is outstanding: the reply carries a
    /// path and not an id, so the id has to be remembered on this side (review-log 379).
    pub save_asked: Option<(String, String)>,
    /// Where a file was saved, by file id, so its card can say `✓ path` rather than leaving the
    /// answer in the status line at the bottom of the window (review-log 379).
    pub saved: Option<(String, String)>,
    /// A save that failed, by file id, with what the sidecar said and whether asking again could
    /// help. `too big` cannot: the answer will be the same, so the card offers no key
    /// (review-log 379, 380).
    pub save_error: Option<(String, String, bool)>,
    pub searching: bool,
    pub search_query: String,
    /// The last answer: `search_open` says the pane is showing it, `search_total` is
    /// what Slack said the whole result set holds, which is not the page on screen.
    pub search_open: bool,
    pub search_total: u64,
    /// 10.8's `searching` state: an ask is out and nothing has come back. The pane said
    /// `no results` while the ask was in flight, which is a claim about an answer that had not
    /// arrived (review-log 578).
    pub search_pending: bool,
    pub search_hits: Vec<SearchHit>,
    pub search_cursor: usize,
    /// Which page of results is on screen, and which kind of thing was asked for.
    pub search_page: u64,
    /// A files search answer: `{id, name, bytes}` per row, which is what the pane draws and
    /// what `save_file` saves by. A file hit is not a message hit - it has no channel, no
    /// author and no ts - so it has its own list rather than a `SearchHit` full of blanks.
    pub file_hits: Vec<FileHit>,
    pub search_kind: String,
    /// 452: `/` in the message list filters the messages already loaded in the open channel.
    /// `filtering` means the filter line has the keys; `filter` is the query, and an empty one
    /// is no filter at all.
    pub filtering: bool,
    pub filter: String,
    /// The settings pane: whether it is open, which row the cursor is on, and the two
    /// account facts it shows. Presence and do-not-disturb are Slack's, so the pane shows
    /// what Slack last answered and never a guess.
    pub settings_open: bool,
    pub settings_cursor: usize,
    /// `active`, `away`, or empty until Slack has answered.
    pub own_presence: String,
    pub dnd_on: bool,
    /// The workspace's own notification preferences, as `prefs` answered them: Slack's dotted name
    /// and whether it is on. Empty until the settings pane asks (review-log 374).
    pub prefs: Vec<(String, bool)>,
    /// Our own status line, as the client last set it. Empty means none, which is also what
    /// Slack means by an empty status.
    pub own_status: String,
    /// The status prompt is the path prompt with a different thing to do at Enter: a status is
    /// free text on one line, which is the same shape as a path.
    pub status_prompt: bool,
    /// The one-line prompt is a topic, not a path: `T` opens it seeded with the channel's topic.
    pub topic_prompt: bool,
    /// Whole minutes left on a snooze, 0 when none. Slack counts in seconds; a row that
    /// says "42m left" is read, a row that says "2519" is arithmetic.
    pub dnd_minutes_left: i64,
    /// The diagnostics pane: whether it is open, and the label/value rows the sidecar
    /// answered with. Empty before the first answer, and drawn as "asking" then.
    pub diag_open: bool,
    /// The protocol number and the sidecar's version, from the `hello` line. 10.15's about row names
    /// all three and the row showed only the client's, so the two numbers the client is told at
    /// start-up were nowhere on screen but behind `ctrl+shift+d` (review-log 595).
    pub protocol: i64,
    pub sidecar_version: String,
    pub diag: Vec<(String, String)>,
    /// The channel info pane: whether it is open, and the label/value rows
    /// `channel_info` answered with. Empty before the first answer, drawn as "asking".
    pub info_open: bool,
    pub info: Vec<(String, String)>,
    /// The one-line prompt is a channel name, not a path: `E` opens it seeded with the
    /// name the channel has now.
    pub name_prompt: bool,
    /// The member list inside the channel info pane: `m` asks for it, and the ids the
    /// `members` reply brings are drawn with the names the people reply gave them.
    /// The store the rows live in. Step 3 of the store wiring makes it what the pane reads; until
    /// then the three write paths fill it and `the_store_holds_what_the_pane_draws` checks that the
    /// two agree, so a divergence fails a test instead of hiding (review-log 349).
    pub store: oblak_store::Store,
    pub members_open: bool,
    pub members: Vec<String>,
    /// The cursor for the next page of members when the sidecar said there is one, and whether the
    /// reply on its way is that next page. A list that stops at the first page and says nothing is
    /// worse than a short one (review-log 340).
    pub members_next: Option<String>,
    pub members_paging: bool,
    /// The row under the cursor in the member list, and the member whose removal is waiting
    /// for a second `x`.
    pub members_cursor: usize,
    pub kick_armed: Option<String>,
    /// The invite picker inside the member list: a query over the workspace's people,
    /// with everyone already in the channel left out.
    pub invite_open: bool,
    pub invite_query: String,
    pub invite_cursor: usize,
    /// The one-line prompt is a new channel's name, not a path: ctrl+n opens it empty.
    pub create_prompt: bool,
    /// The settings that outlive the process, and where they are written. The path is
    /// empty in tests and in `--fake`, where there is nothing to keep.
    pub ui: oblak_store::UiState,
    pub ui_path: Option<std::path::PathBuf>,
    /// Decoded previews, under the settings' budget, and the thumbnails on disk they came
    /// from. `thumb_asks` is the requests that have not answered yet, so a redraw does not
    /// ask twice for the same file.
    pub previews: crate::imgcache::ImageCache,
    /// The workspaces the sidecar holds, which one is on screen, and whether the picker is
    /// open. Switching is a whole-client thing: the sidebar, the messages and the open
    /// channel all belong to one workspace at a time.
    pub workspaces: Vec<Workspace>,
    /// Whether the `workspaces` ask has been answered at least once: an empty list before the
    /// answer is "still asking", and after it is "there are none" (review-log 613).
    pub workspaces_answered: bool,
    pub ws_open: bool,
    pub ws_cursor: usize,
    pub thumbs: Vec<(String, String)>,
    pub thumb_asks: Vec<(u64, String)>,
    pub quit: bool,
    // ---- the ten fields the merge lost ----
    pub commands: Vec<(String, String)>,
    pub complete: Option<Complete>,
    pub live: bool,
    pub motion: Motion,
    pub outbox: Vec<Ask>,
    pub overlay: Option<Overlay>,
    pub people: HashMap<String, Person>,
    pub reply_draft: Draft,
    pub theme: Theme,
    /// where the theme file lives. nothing sets it yet, so a look chosen in settings
    /// says it is for this run only.
    pub theme_path: Option<std::path::PathBuf>,
    /// Waits that are running, and what is done when each is over: the loop asks for the
    /// nearest so it can sleep exactly that long.
    pub due: Vec<(Instant, Due)>,
    /// The asks that were given up on, newest last, bounded to 32. An answer that arrives after
    /// its deadline is still read: `apply_line` looks here when `pending` has nothing, so a page
    /// that was slow is applied to the channel it was asked for instead of being dropped.
    pub gave_up: Vec<(u64, Ask)>,
    /// Commands already asked for once and kept. A second ask for the same one is a second
    /// request for something that has not changed.
    pub wanted: std::collections::HashSet<&'static str>,
    /// Asks that have gone out, under the id the sidecar will answer them by.
    pub pending: std::collections::HashMap<u64, Ask>,
    /// Whether a page of history is already in flight, so a key asks once rather than once a
    /// frame.
    pub paging: bool,
    /// The last number given to an overlay, so a late answer to another does not land in it.
    pub card_number: u64,
    /// What a click on each part of the last frame is for, the topmost last.
    pub(crate) hits: std::cell::RefCell<Vec<(Rect, Hit)>>,
    /// The first line of the sidebar that is in sight, and the cursor it was last scrolled to show.
    pub side_scroll: std::cell::Cell<usize>,
    pub(crate) side_seen: std::cell::Cell<Option<usize>>,
    /// The theme's scenery, which lives from one frame to the next.
    pub(crate) world: std::cell::RefCell<World>,
    /// Whether this window is the one being looked at. Nothing moves in one that is not.
    pub focused: bool,
}

/// The reactions the picker offers: the name Slack takes on the wire, and the glyph
/// drawn for it. Names, not glyphs, because `reactions.add` wants `thumbsup`, and a
/// glyph sent as the name is a rejection the user would never see.
pub const EMOJI: &[(&str, &str)] = &[
    ("thumbsup", "👍"),
    ("heart", "❤"),
    ("joy", "😂"),
    ("tada", "🎉"),
    ("eyes", "👀"),
    ("fire", "🔥"),
    ("pray", "🙏"),
    ("100", "💯"),
    ("rocket", "🚀"),
    ("white_check_mark", "✅"),
    ("x", "❌"),
    ("wave", "👋"),
    ("thinking_face", "🤔"),
    ("clap", "👏"),
    ("sob", "😭"),
    ("muscle", "💪"),
];

/// The emoji a skin tone applies to: the ones in the table that Unicode gives a tone to. Named one
/// by one rather than guessed at from the glyph, because a modifier after an emoji that takes none
/// draws as a box (ui-spec 10.6, review-log 428).
pub const TONEABLE: &[&str] = &["thumbsup", "pray", "wave", "clap", "muscle"];

/// How many emoji sit on one row of the picker.
pub const EMOJI_COLS: usize = 4;
/// The glyph a workspace's own emoji carry in the picker, beside their `:name:` (ui-spec 10.6).
pub const CUSTOM_EMOJI_GLYPH: &str = "⌗";

/// How many recently used emoji are remembered. The settings file keeps twelve too.
pub const RECENT: usize = 12;

/// What a settings row does when it is changed. A read-only row still takes the cursor,
/// so the list reads as one list rather than a list with holes in it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingKind {
    Presence,
    Dnd,
    Status,
    /// A value the UI keeps in `ui_state`: the thread pane's share of the window.
    ThreadWidth,
    /// How many messages a history page asks for, kept in `ui_state`.
    HistoryPage,
    HistoryWindow,
    /// Whether the sidebar marks who is online, kept in `ui_state`.
    ShowPresence,
    /// How many lines an expanded message may take before it says there is more.
    CollapseLines,
    /// How a message time is written, kept in `ui_state`.
    Timestamps,
    /// How tightly the message list packs: `comfortable` or `compact`, in `ui_state`.
    Density,
    /// Where a saved file goes: a path typed once, kept in `ui_state`.
    SaveTo,
    /// Which workspace the window is showing.
    Workspaces,
    /// Signing out of the workspace on screen: a press-twice confirm, because it throws a stored
    /// session away and nothing in the client can undo that (10.15).
    SignOut,
    /// Whether a message being read shows its picture.
    Previews,
    /// How much memory decoded pictures may take, in MiB.
    CacheBudget,
    /// The screen's colours, which live in the palette rather than in `ui_state` alone:
    /// the row changes the theme in force as well as remembering it.
    Theme,
    /// The keyword list: words that count as a mention, typed once as a comma-separated line
    /// and kept in `ui_state` (10.13, review-log 458).
    Keywords,
    /// What is worth interrupting for: `mentions`, `dms`, `all` or `nothing` (10.15, review-log
    /// 459). A value that changes in place, so it takes `< >` like the other enums.
    Notify,
    /// The hours the client stays quiet, typed once as `22:00-08:00` (10.15, review-log 460).
    QuietHours,
    /// A row that opens another pane instead of changing a value.
    Diagnostics,
    /// A preference of the workspace's own: the name and the value come off the wire, not from a
    /// list in the client (review-log 374).
    Pref,
    ReadOnly,
}

/// One row of the settings list: the group it sits under, what it is called, what it says
/// now, and what changing it does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Setting {
    pub group: &'static str,
    pub label: String,
    pub value: String,
    pub kind: SettingKind,
    /// The workspace's own preference name this row sets, for the rows that came off the wire
    /// rather than from a list in the client (review-log 374).
    pub pref: Option<String>,
}

impl App {
    /// Whether a message is the user's own. Before the session line arrives there is
    /// no own id, so nothing counts as ours: the keys say so instead of editing or
    /// deleting someone else's message.
    pub fn mine(&self, m: &Message) -> bool {
        !self.self_id.is_empty() && m.user_id.as_deref() == Some(self.self_id.as_str())
    }

    /// The sidebar's width in columns when nothing has been stored, and the range 5.4's resize
    /// keys may step it through. `ui.rs` draws from the same numbers so the first press steps
    /// from what is on screen rather than from a different default (review-log 505).
    pub const SIDEBAR_DEFAULT_W: u16 = 28;
    pub const SIDEBAR_MIN_W: u16 = 18;
    pub const SIDEBAR_MAX_W: u16 = 40;

    /// How much of the window the thread pane takes, as a percentage. Clamped: a value
    /// typed into the file by hand must not leave the channel a sliver.
    pub fn thread_pct(&self) -> u16 {
        // 219 gives the default: 45% of the main width. It read 62% because the default was the
        // middle of the settings cycle rather than the spec's number (review-log 592).
        let pct = self.ui.get_i64("thread pane width").unwrap_or(45);
        pct.clamp(30, 80) as u16
    }

    /// The sidebar's width in columns, as 5.4's `Ctrl+Shift+←`/`→` left it, or `None` when
    /// nothing has been stored and the frame still picks the width from the window.
    pub fn sidebar_set(&self) -> Option<u16> {
        let n = self.ui.get_i64("sidebar width").unwrap_or(0);
        if n <= 0 {
            None
        } else {
            Some((n as u16).clamp(Self::SIDEBAR_MIN_W, Self::SIDEBAR_MAX_W))
        }
    }

    /// What a resize key steps the sidebar from: what is on screen, stored or defaulted.
    pub fn sidebar_cols(&self) -> u16 {
        self.sidebar_set().unwrap_or(Self::SIDEBAR_DEFAULT_W)
    }

    /// Whether the sidebar marks who is online. On unless it has been turned off: that is what
    /// Slack shows, and the spec's 10.15 screen lists it as on.
    pub fn show_presence(&self) -> bool {
        self.ui.get_i64("show presence in sidebar").unwrap_or(1) != 0
    }

    /// How many lines an expanded message may take. The spec's 10.15 calls this "collapse long
    /// messages": past it the row says how much is left rather than filling the list.
    pub fn collapse_lines(&self) -> usize {
        let n = self.ui.get_i64("collapse long messages").unwrap_or(12);
        n.clamp(3, 60) as usize
    }

    /// How many messages a history page asks for. Clamped the same way as the thread width:
    /// a value typed into the file by hand must not ask for nothing or for the whole channel.
    ///
    /// The row is called `history page` because that is what it sets - the budget table in the
    /// spec says `History page | 50 default, 200 max` - and it was called `history per channel`,
    /// which is the store's window and a different number (review-log 590). The old key is still
    /// read when the new one is absent, so a value already in someone's `ui_state` is not lost.
    pub fn history_page(&self) -> usize {
        let n = self
            .ui
            .get_i64("history page")
            .or_else(|| self.ui.get_i64("history per channel"))
            .unwrap_or(HISTORY_PAGE as i64);
        n.clamp(20, 500) as usize
    }

    /// How many messages a channel keeps: the store's window, 200 by default and 2000 at the cap
    /// the budget table names. Its own row, apart from the page size, because the two numbers are
    /// different things and one row was doing the other's job (review-log 591).
    pub fn history_window(&self) -> usize {
        let n = self
            .ui
            .get_i64("history window")
            .unwrap_or(oblak_store::DEFAULT_CAP as i64);
        n.clamp(20, oblak_store::HARD_CAP as i64) as usize
    }

    /// How a message time is written: `auto` (the time today, the date before that),
    /// `clock` (always the time) or `date` (always the date). Anything else reads as auto,
    /// because a settings file edited by hand must not leave rows without a timestamp.
    pub fn timestamp_mode(&self) -> &'static str {
        match self.ui.get_or("timestamps", "auto") {
            "clock" => "clock",
            "date" => "date",
            _ => "auto",
        }
    }

    /// How tightly the message list packs. `compact` names a run of messages from one
    /// person once instead of on every row; anything else reads as comfortable, because a
    /// settings file edited by hand must not leave the list unreadable.
    pub fn density(&self) -> &'static str {
        match self.ui.get_or("density", "comfortable") {
            "compact" => "compact",
            _ => "comfortable",
        }
    }

    /// Whether previews are on, and how much memory they may take. Both are settings; the
    /// budget is clamped, because a hand-edited file must not ask for a gigabyte.
    pub fn previews_on(&self) -> bool {
        self.ui.get_bool("image previews").unwrap_or(true)
    }

    pub fn preview_budget(&self) -> usize {
        let mib = self
            .ui
            .get_i64("image cache budget")
            .unwrap_or(32)
            .clamp(4, 256);
        mib as usize * 1024 * 1024
    }

    /// The typing hint, or nothing when nobody is: `alice is typing…`,
    /// `alice and bob are typing…`, `alice, bob and 2 others are typing…`, which is what
    /// `ui-spec.md` 10.13 draws. A person whose name the client does not have reads as
    /// `someone`, and two of them still read as two people.
    pub fn typing_hint(&self) -> Option<String> {
        Self::typing_names(&self.typing)
    }

    /// The same sentence for the thread pane.
    pub fn thread_typing_hint(&self) -> Option<String> {
        Self::typing_names(&self.thread_typing)
    }

    /// The one sentence both hints are made of.
    fn typing_names(list: &[(String, String)]) -> Option<String> {
        if list.is_empty() {
            return None;
        }
        let names: Vec<String> = list
            .iter()
            .map(|(id, name)| {
                if name.is_empty() || name == id {
                    "someone".to_string()
                } else {
                    name.clone()
                }
            })
            .collect();
        let verb = if names.len() == 1 { "is" } else { "are" };
        let who = match names.len() {
            1 => names[0].clone(),
            2 => format!("{} and {}", names[0], names[1]),
            // Three people are "alice, bob and 1 other", not "1 others": the count is read
            // at a glance and a wrong plural reads as a bug in the count itself.
            n => format!(
                "{}, {} and {} {}",
                names[0],
                names[1],
                n - 2,
                if n - 2 == 1 { "other" } else { "others" }
            ),
        };
        Some(format!("{} {} typing\u{2026}", who, verb))
    }

    /// Ask for something, and let the loop hand it to the sidecar: the outbox is the one path
    /// from a pane to the pipe.
    pub fn ask(&mut self, cmd: &'static str, args: Value) {
        self.outbox.push(Ask {
            cmd,
            args,
            ..Ask::default()
        });
    }

    /// Ask, and say this when it has been done.
    pub fn ask_and(&mut self, cmd: &'static str, args: Value, said: impl Into<String>) {
        self.outbox.push(Ask {
            cmd,
            args,
            said: said.into(),
            ..Ask::default()
        });
    }

    /// The first image on a message, as id and name: what a preview would draw.
    pub fn image_file(&self, m: &Message) -> Option<(String, String)> {
        m.files
            .iter()
            .find(|f| is_image_name(&f.name))
            .map(|f| (f.id.clone(), f.name.clone()))
    }

    /// Where the sidecar wrote a file's thumbnail, empty when it has none.
    pub fn thumb_path(&self, file_id: &str) -> Option<&str> {
        self.thumbs
            .iter()
            .find(|(id, _)| id == file_id)
            .map(|(_, path)| path.as_str())
    }

    /// Record what a thumbnail request answered: a path, or empty for a file with no
    /// thumbnail, which is not an error and must not be asked for again.
    pub fn note_thumb(&mut self, file_id: &str, path: &str) {
        self.thumbs.retain(|(id, _)| id != file_id);
        self.thumbs.push((file_id.to_string(), path.to_string()));
    }

    /// Forget everything that belongs to the workspace that was open: the sidebar, the
    /// messages, the thread, the drafts in memory and the cursor. The store of settings and
    /// the people directory stay, because they are the person's, not the workspace's.
    pub fn leave_workspace(&mut self) {
        self.sections.clear();
        self.rows.clear();
        self.order.clear();
        self.cursor = 0;
        self.open_channel = None;
        self.set_messages(Vec::new());
        self.msg_cursor = 0;
        self.thread_open = false;
        self.thread_root = None;
        self.thread_messages.clear();
        self.thread_participants.clear();
        self.drafts.clear();
        self.cloud_drafts.clear();
        self.pins.clear();
        self.bookmarks.clear();
        self.activity.clear();
        self.browse.clear();
        self.expanded = None;
        // The workspace's own identity lists and the answers that came from it. A person who
        // switches workspaces must not see the other one's names, groups or read positions, and a
        // pane that thinks it has already asked never asks the new workspace at all - which is what
        // `groups_asked` did the day 10.24 landed (review-log 652).
        // The workspace's own emoji and its notification switches, for the same reason: a switch
        // that left them behind would list another workspace's emoji and show its preferences as if
        // they were this one's (review-log 653).
        self.custom_emoji.clear();
        self.emoji_asked = false;
        self.prefs.clear();
        // The mute list is the device's, but it is keyed by channel id and channel ids are per
        // workspace: a mute left behind would silence a channel of the same id in the workspace
        // that just opened (review-log 654).
        self.muted_local.clear();
        // The people are the workspace's: a mention resolved against the one that just closed
        // would name somebody in another workspace (review-log 652).
        self.people.clear();
        self.directory.clear();
        self.groups.clear();
        self.groups_asked = false;
        self.groups_open = false;
        self.groups_cursor = 0;
        self.read_pos.clear();
        self.info.clear();
        self.files.clear();
        self.files_open = false;
        self.files_asked = false;
        self.files_next.clear();
        self.files_more = false;
        self.files_error = None;
        self.pins_loaded = false;
        self.bookmarks_loaded = false;
        self.activity_loaded = false;
        self.activity_expanded = None;
        self.activity_messages.clear();
        self.drafts_wanted = true;
        self.sidebar_wanted = true;
        self.names_wanted = true;
    }

    /// The workspace on screen, as the picker should mark it.
    pub fn current_workspace(&self) -> Option<&Workspace> {
        self.workspaces.iter().find(|w| w.team_id == self.team_id)
    }

    /// 10.15's about row: the client, the protocol and the sidecar, each part only when it is
    /// known, because a zero and a blank are worse than a shorter line.
    pub fn about_line(&self) -> String {
        let mut line = env!("CARGO_PKG_VERSION").to_string();
        if self.protocol > 0 {
            line.push_str(&format!(" \u{00b7} protocol {}", self.protocol));
        }
        if !self.sidecar_version.is_empty() {
            line.push_str(&format!(" \u{00b7} sidecar {}", self.sidecar_version));
        }
        line
    }

    /// Where a file someone sent is saved. The default is a folder of oblak's own inside
    /// Downloads, so a saved file is findable without being mixed into everything else
    /// already there. A path the person chose wins.
    pub fn save_dir(&self) -> String {
        if let Some(dir) = self.ui.get("save to") {
            if !dir.trim().is_empty() {
                return dir.trim().to_string();
            }
        }
        let base = std::env::var("USERPROFILE")
            .ok()
            .filter(|p| !p.trim().is_empty())
            .map(std::path::PathBuf::from)
            .unwrap_or_else(std::env::temp_dir);
        base.join("Downloads")
            .join("oblak")
            .to_string_lossy()
            .to_string()
    }

    /// Write the settings file, if there is one. A failed write is said in the status line
    /// rather than swallowed: a setting that looks changed and is forgotten on restart is
    /// the kind of small lie a person only notices days later.
    pub fn save_ui(&mut self) {
        let Some(path) = self.ui_path.clone() else {
            return;
        };
        if let Err(e) = self.ui.save(&path) {
            self.status = format!("could not save settings: {}", e);
        }
    }

    /// A key the store keeps for one workspace rather than for this device. A channel id or a
    /// section name means something only inside the workspace that gave it out, and a flat key lets
    /// one workspace's `last channel` open a channel in another. The value is written under
    /// `<team>/<key>`; a value still sitting under the bare key was written before this existed, so
    /// it is read once and then written where it belongs (review-log 655).
    fn ws_key(&self, key: &str) -> String {
        if self.team_id.is_empty() {
            key.to_string()
        } else {
            format!("{}/{}", self.team_id, key)
        }
    }

    /// A workspace's value. No fallback to the bare key: a fallback would let a value written before
    /// the partition show up in every workspace at once, which is the bug this exists to stop.
    /// `adopt_workspace_keys` moves those old values where they belong.
    fn ws_get(&self, key: &str) -> String {
        self.ui
            .get(&self.ws_key(key))
            .unwrap_or_default()
            .to_string()
    }

    /// Move the values written before the partition under the workspace that is open now, once. A
    /// bare `last channel` belongs to whichever workspace the client was in when it wrote it, and the
    /// session line naming that workspace is the first moment the client can say which one that was
    /// (review-log 655).
    pub fn adopt_workspace_keys(&mut self) {
        let mut moved = false;
        for key in ["last channel", "last section", "collapsed sections"] {
            if let Some(value) = self.ui.remove(key) {
                let scoped = self.ws_key(key);
                self.ui.set(&scoped, &value);
                moved = true;
            }
        }
        if moved {
            self.save_ui();
        }
    }

    /// Write a workspace's value and drop the bare key, so a value from the workspace that was open
    /// before cannot come back through the fallback.
    fn ws_set(&mut self, key: &str, value: &str) {
        let scoped = self.ws_key(key);
        self.ui.set(&scoped, value);
        if scoped != key {
            self.ui.remove(key);
        }
    }

    /// The settings list, built from what the app can actually change. A row that would
    /// write somewhere nothing reads yet is not here: the list shows what works, the same
    /// rule the keymap follows. The spec's other groups wait on the store's `ui_state`.
    /// What an empty message list says. A DM with nothing in it is not an empty channel: it is
    /// the beginning of a conversation, and 10.10 gives it Slack's own words.
    /// The rows the filter lets through, in the order the view lists them: channels with
    /// unreads first, then the threads being followed.
    pub fn activity_visible(&self) -> Vec<&ActivityRow> {
        self.activity
            .iter()
            .filter(|row| match self.activity_filter {
                ActivityFilter::All => true,
                ActivityFilter::Threads => row.kind == ActivityKind::Thread,
                ActivityFilter::Unreads => row.kind == ActivityKind::Unread,
            })
            .collect()
    }

    /// 452: whether a filter is narrowing the message list right now. An empty query is no
    /// filter: `/` then enter on nothing is the same as never having pressed it.
    pub fn filter_on(&self) -> bool {
        !self.filter.trim().is_empty()
    }

    /// Whether message `i` survives the filter. It matches the message text, lowercased on both
    /// sides, so `deploy` finds `Deploy`.
    pub fn filter_keeps(&self, i: usize) -> bool {
        if !self.filter_on() {
            return true;
        }
        let q = self.filter.to_lowercase();
        self.messages()
            .get(i)
            .map(|m| m.text.to_lowercase().contains(&q))
            .unwrap_or(false)
    }

    /// How many of the loaded messages match.
    pub fn filter_hits(&self) -> usize {
        (0..self.messages().len())
            .filter(|i| self.filter_keeps(*i))
            .count()
    }

    /// Keep the cursor on a message that is still on the screen: the nearest match above it, and
    /// the nearest below when there is none above.
    pub fn filter_settle(&mut self) {
        if !self.filter_on() {
            return;
        }
        let len = self.messages().len();
        if len == 0 || self.filter_keeps(self.msg_cursor) {
            return;
        }
        let above = (0..self.msg_cursor.min(len))
            .rev()
            .find(|i| self.filter_keeps(*i));
        let below = (self.msg_cursor + 1..len).find(|i| self.filter_keeps(*i));
        if let Some(i) = above.or(below) {
            self.msg_cursor = i;
        }
    }

    /// The row on screen, when there is one.
    pub fn open_row(&self) -> Option<&Row> {
        self.open_channel.and_then(|i| self.rows.get(i))
    }

    /// The open channel's id, or nothing when no row is open.
    pub fn open_id(&self) -> Option<&str> {
        self.open_row().map(|row| row.id.as_str())
    }

    /// Where a channel's row sits, by id.
    pub fn row_of(&self, channel: &str) -> Option<usize> {
        self.rows.iter().position(|row| row.id == channel)
    }

    /// The key a draft is kept under: the channel, and the thread's root when it is a reply's.
    pub(crate) fn draft_key(&self, thread: Option<&str>) -> Option<String> {
        let channel = self.open_id()?;
        Some(match thread {
            Some(root) => format!("{channel}:{root}"),
            None => channel.to_owned(),
        })
    }

    /// The draft the composer is writing into: the reply draft while a thread is open.
    pub fn draft_mut(&mut self) -> &mut Draft {
        if self.thread_root.is_some() { &mut self.reply_draft } else { &mut self.draft }
    }

    /// The draft being written, for reading: the reply draft while a thread is open.
    pub fn writing(&self) -> &Draft {
        if self.thread_root.is_some() { &self.reply_draft } else { &self.draft }
    }

    /// What has been typed into the open overlay, trimmed and lowered, or nothing when no
    /// overlay is open.
    pub(crate) fn query(&self) -> String {
        self.overlay.as_ref().map(|open| open.query.text().trim().to_lowercase()).unwrap_or_default()
    }

    /// Keep a draft under its key, or drop it when there is nothing in it. This branch keeps
    /// its drafts as a list of pairs rather than a map, so the two cases are a retain and a
    /// push, which is the same thing the map does.
    fn put_away(&mut self, key: Option<String>, text: String) {
        let Some(key) = key else { return };
        self.drafts.remove(&key);
        if !text.trim().is_empty() {
            self.drafts.insert(key, text);
        }
    }

    /// Something to do when a wait is over.
    pub(crate) fn later(&mut self, wait: Duration, due: Due) {
        self.due.push((Instant::now() + wait, due));
    }

    /// Fire everything whose wait is over. The loop calls this once a frame, and it is the only
    /// thing that takes an entry out of `due` for its own sake: three places cancel entries and
    /// nothing else ever looked at the queue, so every deferred ask was pushed and never fired.
    /// A card's typed query never reached the sidecar and a name lookup never went out.
    /// How long an ask is given before its answer is called lost. A screen is worth less patience
    /// than a send: giving up on a message that was in fact on its way would bring the words back
    /// as a draft and then again as its own echo.
    fn patience(cmd: &str) -> Duration {
        match cmd {
            "send" | "forward" | "upload" | "save_file" => Duration::from_secs(90),
            _ => Duration::from_secs(20),
        }
    }

    /// The ask behind an id that was given up on, if it is still remembered.
    pub fn take_gave_up(&mut self, id: u64) -> Option<Ask> {
        let at = self.gave_up.iter().position(|(kept, _)| *kept == id)?;
        Some(self.gave_up.remove(at).1)
    }

    /// Give up on the asks nobody answered, and let go of what each was holding. Without this an
    /// ask whose reply was lost stays in `pending` for the life of the session, and what it was
    /// blocking stays blocked: a channel that never pages again, a card that spins for ever.
    fn give_up_on_silence(&mut self, now: Instant) {
        let stale: Vec<u64> = self
            .pending
            .iter()
            .filter(|(_, ask)| {
                ask.sent
                    .is_some_and(|at| now.duration_since(at) >= Self::patience(ask.cmd))
            })
            .map(|(id, _)| *id)
            .collect();
        for id in stale {
            let Some(ask) = self.pending.remove(&id) else {
                continue;
            };
            let mut said = false;
            match ask.cmd {
                "history" => {
                    self.paging = false;
                    self.history_asked = false;
                }
                "search" => self.search_pending = false,
                "send" | "forward" => {
                    let text = ask
                        .args
                        .get("text")
                        .and_then(|v| v.as_str())
                        .unwrap_or_default()
                        .to_string();
                    if !text.is_empty() {
                        self.send_unconfirmed(&text);
                        said = true;
                    }
                }
                _ => {}
            }
            if ask.card > 0
                && let Some(open) = self.overlay.as_mut().filter(|open| open.number == ask.card)
            {
                open.card.waiting = false;
            }
            // Kept so a late answer is still read, bounded so a session that loses every answer
            // does not grow for ever.
            if self.gave_up.len() >= 32 {
                self.gave_up.remove(0);
            }
            self.gave_up.push((id, ask));
            if !said {
                self.status = "the answer to that never came; it can be asked again".into();
            }
        }
    }

    pub fn fire_due(&mut self) {
        let now = Instant::now();
        self.give_up_on_silence(now);
        let mut ready = Vec::new();
        let mut kept = Vec::with_capacity(self.due.len());
        for (at, due) in std::mem::take(&mut self.due) {
            if at <= now {
                ready.push(due);
            } else {
                kept.push((at, due));
            }
        }
        self.due = kept;
        for due in ready {
            match due {
                Due::Query(number) => self.ask_query(number),
                Due::Names(kind, query) => self.ask_names(kind, query),
                Due::Again(ask) => self.outbox.push(ask),
                // Nothing constructs either of these: `Due::Read` is only ever cancelled
                // (cards.rs:693) and `Due::Look` has no producer at all. They are here because
                // the match must be exhaustive, not because they are wired to anything.
                Due::Read | Due::Look => {}
            }
        }
    }

    /// Ask for something that is wanted once and kept.
    pub fn want(&mut self, cmd: &'static str) {
        if self.wanted.insert(cmd) {
            self.ask(cmd, serde_json::json!({}));
        }
    }

    /// It went out under this number.
    pub fn sent(&mut self, id: u64, mut ask: Ask) {
        // When it went out, which is the only moment anything could know: this is the one
        // place an ask leaves the app. The give-up pass reads it (audits 31.1, step two).
        ask.sent = Some(Instant::now());
        self.pending.insert(id, ask);
    }

    /// Ask for something, and keep the ask under the id it went out with. For the asks the
    /// loop sends itself rather than through the outbox: `hello` and `connect`, which had no
    /// way to be answered by command because nothing recorded them.
    pub fn ask_sent(&mut self, id: u64, cmd: &'static str, args: Value) {
        self.sent(id, Ask { cmd, args, ..Ask::default() });
    }

    /// Ask for the open channel again: the same page the first open asked for.
    pub fn reload(&mut self) {
        if let Some(channel) = self.open_id().map(str::to_owned) {
            self.paging = true;
            self.ask("history", serde_json::json!({"channel_id": channel, "limit": 50}));
        }
    }

    /// Open an overlay on the thing that was asked for. Whatever was open is closed first, and
    /// the look a themes overlay was opened from is remembered so leaving can put it back.
    pub fn open_overlay(&mut self, kind: OverlayKind) {
        self.close_overlay();
        let before = self.theme.look();
        let selected = match kind {
            OverlayKind::Themes => Look::ALL.iter().position(|look| *look == before).unwrap_or(0),
            _ => 0,
        };
        self.card_number += 1;
        self.overlay = Some(Overlay {
            kind,
            query: Draft::default(),
            selected,
            card: Card::default(),
            number: self.card_number,
            before,
        });
    }

    /// Close without choosing. A look that was only being tried on comes off.
    pub fn close_overlay(&mut self) {
        if let Some(open) = self.overlay.take() {
            if open.kind == OverlayKind::Themes {
                self.theme.wear(open.before);
            }
        }
    }

    /// Move the cursor of the card that is open, and wear the look it comes to.
    pub fn move_overlay(&mut self, delta: isize) {
        let count = match self.overlay.as_ref().map(|open| open.kind) {
            Some(OverlayKind::Themes) => self.themes().len(),
            Some(OverlayKind::Switcher) => self.places().len(),
            Some(OverlayKind::List) => self.shown_items().len(),
            _ => 0,
        };
        if let Some(open) = &mut self.overlay {
            open.selected = open.selected.saturating_add_signed(delta).min(count.saturating_sub(1));
        }
        self.preview();
    }

    /// Put what is in the composer away under its channel, and the reply draft under its
    /// thread. A message being changed is not a draft of anything, so editing stops first.
    pub fn keep_drafts(&mut self) {
        self.stop_editing();
        let (words, reply) = (self.draft.text().to_owned(), self.reply_draft.text().to_owned());
        let key = self.draft_key(None);
        self.put_away(key, words);
        if let Some(root) = self.thread_root.clone() {
            let key = self.draft_key(Some(&root));
            self.put_away(key, reply);
        }
        // And the account's copy, which is the half that survives this machine. It asks only
        // when the words changed and only when the session is live, so a keep on every focus
        // loss is quiet. Without this the cloud half was written and never driven: a draft
        // reached `state.json` and never the account.
        self.sync_cloud_draft();
    }

    /// Whether the channel on screen is one this user is in. A row that never said is treated as
    /// a member, so an older payload cannot put a join prompt over a channel it just opened.
    pub fn open_member(&self) -> bool {
        self.open_row().map(|r| r.member).unwrap_or(true)
    }

    pub fn empty_note(&self) -> String {
        let dm = self
            .open_channel
            .and_then(|i| self.rows.get(i))
            .filter(|row| row.kind == RowKind::Dm);
        match dm {
            Some(row) => format!("  this is the start of your conversation with {}", row.name),
            None => "  nothing here yet. say something.".to_string(),
        }
    }

    pub fn settings(&self) -> Vec<Setting> {
        // 10.15 draws `● active`, with the same mark the sidebar puts on a DM row; the row read
        // `active` alone, which is a word where every other place in the client draws a dot and a
        // word (review-log 596).
        let presence = if self.own_presence.is_empty() {
            "? unknown".to_string()
        } else {
            format!(
                "{} {}",
                presence_mark(&self.own_presence),
                self.own_presence
            )
        };
        let dnd = if !self.dnd_on {
            "off".to_string()
        } else if self.dnd_minutes_left > 0 {
            format!("on, {}m left", self.dnd_minutes_left)
        } else {
            "on".to_string()
        };
        let mut rows: Vec<Setting> = vec![
            Setting {
                pref: None,
                group: "account",
                label: "presence".to_string(),
                value: presence,
                kind: SettingKind::Presence,
            },
            Setting {
                pref: None,
                group: "account",
                label: "do not disturb".to_string(),
                value: dnd,
                kind: SettingKind::Dnd,
            },
            Setting {
                pref: None,
                group: "account",
                label: "status".to_string(),
                value: if self.own_status.is_empty() {
                    "not set".to_string()
                } else {
                    self.own_status.clone()
                },
                kind: SettingKind::Status,
            },
            Setting {
                pref: None,
                group: "appearance",
                label: "theme".to_string(),
                value: self.theme.look().name().to_string(),
                kind: SettingKind::Theme,
            },
            Setting {
                pref: None,
                group: "appearance",
                label: "show presence in sidebar".to_string(),
                value: if self.show_presence() { "on" } else { "off" }.to_string(),
                kind: SettingKind::ShowPresence,
            },
            Setting {
                pref: None,
                group: "appearance",
                label: "density".to_string(),
                value: self.density().to_string(),
                kind: SettingKind::Density,
            },
            Setting {
                pref: None,
                group: "reading",
                label: "timestamps".to_string(),
                value: self.timestamp_mode().to_string(),
                kind: SettingKind::Timestamps,
            },
            Setting {
                pref: None,
                group: "reading",
                label: "history page".to_string(),
                value: format!("{}", self.history_page()),
                kind: SettingKind::HistoryPage,
            },
            Setting {
                pref: None,
                group: "reading",
                label: "history per channel".to_string(),
                value: format!("{}", self.history_window()),
                kind: SettingKind::HistoryWindow,
            },
            Setting {
                pref: None,
                group: "reading",
                label: "collapse long messages".to_string(),
                value: format!("after {} lines", self.collapse_lines()),
                kind: SettingKind::CollapseLines,
            },
            Setting {
                pref: None,
                group: "reading",
                label: "thread pane width".to_string(),
                value: format!("{}%", self.thread_pct()),
                kind: SettingKind::ThreadWidth,
            },
            Setting {
                pref: None,
                group: "notifications",
                label: "keywords".to_string(),
                value: if self.keywords().is_empty() {
                    "none".to_string()
                } else {
                    self.keywords().join(", ")
                },
                kind: SettingKind::Keywords,
            },
            Setting {
                pref: None,
                group: "notifications",
                label: "notify me".to_string(),
                value: self.notify_mode(),
                kind: SettingKind::Notify,
            },
            Setting {
                pref: None,
                group: "notifications",
                label: "quiet hours".to_string(),
                value: self
                    .ui
                    .get("quiet hours")
                    .filter(|v| !v.trim().is_empty())
                    .unwrap_or("off")
                    .to_string(),
                kind: SettingKind::QuietHours,
            },
            // `files` is one run, the way 10.15 lists it: the row that says where files are saved
            // heads it, then the two image rows. It used to sit above the notifications rows, so the
            // heading was drawn twice with a gap between them (review-log 531).
            Setting {
                pref: None,
                group: "files",
                label: "save to".to_string(),
                value: self.save_dir(),
                kind: SettingKind::SaveTo,
            },
            Setting {
                pref: None,
                group: "files",
                label: "image previews".to_string(),
                value: (if self.previews_on() { "on" } else { "off" }).to_string(),
                kind: SettingKind::Previews,
            },
            Setting {
                pref: None,
                group: "files",
                label: "image cache budget".to_string(),
                value: format!("{} MiB", self.preview_budget() / (1024 * 1024)),
                kind: SettingKind::CacheBudget,
            },
            Setting {
                pref: None,
                group: "session",
                label: "workspaces".to_string(),
                value: match self.workspaces.len() {
                    0 => "none stored".to_string(),
                    1 => "1".to_string(),
                    n => format!("{} · {}", n, self.team),
                },
                kind: SettingKind::Workspaces,
            },
            Setting {
                pref: None,
                group: "session",
                label: "sign out".to_string(),
                value: if self.team.is_empty() {
                    "no workspace".to_string()
                } else if self.sign_out_armed {
                    format!("{} · enter again", self.team)
                } else {
                    self.team.clone()
                },
                kind: SettingKind::SignOut,
            },
            Setting {
                pref: None,
                group: "session",
                label: "diagnostics".to_string(),
                value: "sidecar, cache, last error".to_string(),
                kind: SettingKind::Diagnostics,
            },
            Setting {
                pref: None,
                group: "about",
                label: "oblak".to_string(),
                value: self.about_line(),
                kind: SettingKind::ReadOnly,
            },
        ];
        // The workspace's notification preferences sit with the account rows, under a heading of
        // their own: they are the account's, and they are only there once `prefs` has answered
        // (review-log 374).
        let prefs: Vec<Setting> = self
            .prefs
            .iter()
            .map(|(name, on)| Setting {
                pref: Some(name.clone()),
                // Their own heading, not `notifications`: the client has its own notification
                // rows and the two blocks drew two headings with the same name, one of them full
                // of raw dotted names (review-log 588).
                group: "slack notifications",
                label: name.clone(),
                value: (if *on { "on" } else { "off" }).to_string(),
                kind: SettingKind::Pref,
            })
            .collect();
        let at = rows
            .iter()
            .position(|r| r.group != "account")
            .unwrap_or(rows.len());
        rows.splice(at..at, prefs);
        rows
    }
}

/// How many messages a page of history holds. A first page shorter than this is the whole
/// channel, which is the answer `reached_start` gives without spending a request on it.
pub const HISTORY_PAGE: usize = 50;

/// How big a preview is, in cells. Fixed rather than following the pane: a picture that
/// resizes with the window is a decode per resize, and the cache exists to avoid exactly
/// that.
pub const PREVIEW_COLS: u16 = 40;
pub const PREVIEW_ROWS: u16 = 8;

/// Whether a file name looks like a picture this can draw. By extension, because the name
/// is what a message carries: the decoder decides for real, by the bytes.
pub fn is_image_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.ends_with(".png") || lower.ends_with(".jpg") || lower.ends_with(".jpeg")
}

impl App {
    /// The entries the picker is showing: the directory's own listing, narrowed by what has been
    /// typed. Indices into `pick_entries`, so the cursor can stay a plain position.
    pub fn pick_visible(&self) -> Vec<usize> {
        let q = self.pick_query.to_lowercase();
        self.pick_entries
            .iter()
            .enumerate()
            .filter(|(_, name)| q.is_empty() || name.to_lowercase().contains(&q))
            .map(|(i, _)| i)
            .collect()
    }
}

/// The entries of one directory, folders first with a trailing separator, then files,
/// each sorted. Reading a directory that will not open gives nothing rather than an
/// error the picker cannot show.
pub fn pick_entries(dir: &str) -> Vec<String> {
    let mut dirs: Vec<String> = Vec::new();
    let mut files: Vec<String> = Vec::new();
    if let Ok(rd) = std::fs::read_dir(dir) {
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            match e.file_type() {
                Ok(ft) if ft.is_dir() => dirs.push(format!("{}/", name)),
                Ok(_) => files.push(name),
                Err(_) => {}
            }
        }
    }
    dirs.sort();
    files.sort();
    dirs.extend(files);
    dirs
}

impl App {
    pub fn new(team: &str) -> Self {
        Self {
            presence: Presence::Unknown,
            typed: None,
            // the ten fields the merge lost
            commands: Vec::new(),
            complete: None,
            live: false,
            motion: Motion::default(),
            outbox: Vec::new(),
            due: Vec::new(),
            gave_up: Vec::new(),
            wanted: std::collections::HashSet::new(),
            pending: std::collections::HashMap::new(),
            paging: false,
            card_number: 0,
            hits: Default::default(),
            side_scroll: std::cell::Cell::new(0),
            side_seen: std::cell::Cell::new(None),
            world: Default::default(),
            focused: true,
            overlay: None,
            people: HashMap::new(),
            reply_draft: Draft::default(),
            theme: Theme::default(),
            theme_path: None,
            team: team.to_string(),
            team_id: String::new(),
            prefs: Vec::new(),
            upload_id: String::new(),
            save_name: None,
            save_percent: None,
            save_asked: None,
            saved: None,
            save_error: None,
            state: SessionState::Connecting,
            sections: Vec::new(),
            rows: Vec::new(),
            order: Vec::new(),
            cursor: 0,
            focus: Focus::Main,
            open_channel: None,
            msg_cursor: 0,
            pending_g: false,
            msg_page: std::cell::Cell::new(10),
            reached_start: false,
            history_cursor: None,
            history_asked: false,
            draft: Draft::default(),
            caret: None,
            anchor: None,
            menu: None,
            pick_last: None,
            detail_open: false,
            jump_unread: false,
            activity_msg: None,
            land_ts: None,
            title_sent: String::new(),
            muted_local: Vec::new(),
            frame_ms: 0.0,
            read_pos: std::collections::HashMap::new(),
            status: String::new(),
            thread_open: false,
            thread_root: None,
            thread_channel: None,
            thread_following: false,
            thread_messages: Vec::new(),
            thread_cursor: 0,
            new_replies: 0,
            thread_next: None,
            thread_paging: false,
            thread_participants: Vec::new(),
            typing: Vec::new(),
            thread_typing: Vec::new(),
            self_id: String::new(),
            settings_open: false,
            settings_cursor: 0,
            own_presence: String::new(),
            dnd_on: false,
            own_status: String::new(),
            status_prompt: false,
            topic_prompt: false,
            dnd_minutes_left: 0,
            diag_open: false,
            protocol: 0,
            sidecar_version: String::new(),
            diag: Vec::new(),
            info_open: false,
            info: Vec::new(),
            name_prompt: false,
            // The pane holds its channel to the same hard cap the store does: someone who
            // pages back sixty times must not hold sixty pages (docs/memory.md rule 1).
            store: oblak_store::Store::new(oblak_store::HARD_CAP),
            members_open: false,
            members: Vec::new(),
            members_next: None,
            members_paging: false,
            members_cursor: 0,
            kick_armed: None,
            invite_open: false,
            invite_query: String::new(),
            invite_cursor: 0,
            create_prompt: false,
            ui: oblak_store::UiState::new(),
            ui_path: None,
            previews: crate::imgcache::ImageCache::default(),
            workspaces: Vec::new(),
            workspaces_answered: false,
            ws_open: false,
            ws_cursor: 0,
            thumbs: Vec::new(),
            thumb_asks: Vec::new(),
            head_pins: -1,
            head_bookmarks: -1,
            head_members: -1,
            head_topic: String::new(),
            switching: false,
            opening: None,
            thread_asked: None,
            switch_query: String::new(),
            switch_cursor: 0,
            pins: Vec::new(),
            pins_open: false,
            pins_loaded: false,
            bookmarks: Vec::new(),
            bookmarks_open: false,
            bookmarks_loaded: false,
            bookmark_cursor: 0,
            person: None,
            person_open: false,
            person_asked: false,
            activity: Vec::new(),
            activity_open: false,
            activity_cursor: 0,
            activity_stale: false,
            activity_filter: ActivityFilter::All,
            activity_unreads: 0,
            activity_mentions: 0,
            activity_expanded: None,
            activity_messages: Vec::new(),
            activity_asked: false,
            activity_loaded: false,
            mark_armed: false,
            leave_armed: None,
            archive_armed: None,
            sidebar_wanted: false,
            browse: Vec::new(),
            browse_open: false,
            browse_asked: false,
            browse_cursor: 0,
            browse_next: String::new(),
            browse_more: false,
            files: Vec::new(),
            files_open: false,
            files_asked: false,
            files_cursor: 0,
            files_next: String::new(),
            files_more: false,
            files_loading: false,
            files_error: None,
            groups_open: false,
            groups_cursor: 0,
            groups_asked: false,
            drafts_open: false,
            draft_cursor: 0,
            drafts_pane_wanted: false,
            pending_copy: None,
            reactions_detail: Vec::new(),
            reactions_open: false,
            reactions_asked: false,
            expanded: None,
            help_open: false,
            help_page: 0,
            help_query: String::new(),
            help_searching: false,
            help_rows: std::cell::Cell::new(HELP_ROWS),
            completing: None,
            complete_query: String::new(),
            complete_cursor: 0,
            directory: Vec::new(),
            groups: Vec::new(),
            mention_notice: None,

            names_wanted: false,
            last_in: HashMap::new(),
            last_open: None,
            folded: std::collections::HashSet::new(),
            show_pictures: true,
            teams: Vec::new(),
            snooze: 0,
            new_from: None,
            newer: false,
            threads_unread: false,
            own_emoji: Vec::new(),
            emoji_alias: HashMap::new(),
            moving: false,
            looked_up: std::collections::HashSet::new(),
            effects: Vec::new(),
            elsewhere: HashMap::new(),
            scroll: Scroll::default(),
            thread_scroll: Scroll::default(),
            sent_drafts: HashMap::new(),
            tab: Tab::Home,
            recent: Vec::new(),
            drafts: std::collections::HashMap::new(),
            cloud_drafts: Vec::new(),
            drafts_wanted: false,
            draft_dirty: false,
            composer_focus: true,
            pin_cursor: 0,
            editing: None,
            deleting: None,
            me: None,
            typing_at: None,
            toast: None,
            toast_at: None,
            toast_jump: None,
            sign_out_armed: false,
            sign_in: None,
            custom_emoji: Vec::new(),
            emoji_asked: false,
            emoji_wanted: false,
            path_prompt: false,
            save_to_prompt: false,
            keywords_prompt: false,
            quiet_prompt: false,
            path_input: String::new(),
            picking: false,
            pick_dir: String::new(),
            pick_entries: Vec::new(),
            pick_query: String::new(),
            pick_cursor: 0,
            reacting: false,
            react_ts: None,
            emoji_picking: false,
            react_cursor: 0,
            emoji_query: String::new(),
            emoji_tone: 1,
            last_saved: None,
            upload_name: None,
            upload_percent: 0,
            searching: false,
            search_query: String::new(),
            search_open: false,
            search_total: 0,
            search_pending: false,
            search_hits: Vec::new(),
            search_cursor: 0,
            search_page: 1,
            file_hits: Vec::new(),
            search_kind: "messages".to_string(),
            filtering: false,
            filter: String::new(),
            quit: false,
            send_wait: None,
        }
    }

    /// Sections collapsed on this device, by name. 469: the collapse that comes off the wire is
    /// the workspace's, and the next sidebar reply brought a section a person had closed back
    /// open, because the client had no collapse of its own to remember.
    pub fn collapsed_sections(&self) -> Vec<String> {
        self.ws_get("collapsed sections")
            .split(',')
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect()
    }

    /// The section the cursor is in, by name, or empty when the sidebar has none.
    pub fn section_at_cursor(&self) -> String {
        let Some(row) = self.order.get(self.cursor).copied() else {
            return String::new();
        };
        self.sections
            .iter()
            .find(|s| s.rows.contains(&row))
            .map(|s| s.name.clone())
            .unwrap_or_default()
    }

    pub fn is_section_collapsed(&self, name: &str) -> bool {
        self.collapsed_sections().iter().any(|s| s == name)
    }

    /// The section last closed or opened here, for the case where the cursor has no row to sit
    /// on because the only section on the screen is closed.
    pub fn last_section(&self) -> String {
        self.ws_get("last section")
    }

    /// Collapse or expand the section the cursor is in, and remember it.
    pub fn toggle_section_at_cursor(&mut self) {
        let name = self.section_at_cursor();
        if name.is_empty() {
            return;
        }
        self.toggle_section(&name);
    }

    /// Close every section, or open every one, through the same list `toggle_section` writes.
    /// There is one way to close a section on this branch, and this is that way applied to every
    /// name at once. main has a `fold_all` that walks a per-section flag; there is no such flag to
    /// walk here, so the `/collapse` and `/expand` call site points at this instead of at a
    /// second mechanism.
    pub fn collapse_all(&mut self, shut: bool) {
        let names: Vec<String> = self.sections.iter().map(|section| section.name.clone()).collect();
        let list = if shut { names } else { Vec::new() };
        self.ws_set("collapsed sections", &list.join(", "));
        self.save_ui();
        self.rebuild_order();
    }

    /// Collapse or expand a section by name, and remember which ones are closed.
    pub fn toggle_section(&mut self, name: &str) {
        let name = name.to_string();
        self.ws_set("last section", &name);
        let mut list = self.collapsed_sections();
        if let Some(i) = list.iter().position(|s| *s == name) {
            list.remove(i);
            self.status = format!("{} open", name);
        } else {
            list.push(name.clone());
            self.status = format!("{} closed", name);
        }
        self.ws_set("collapsed sections", &list.join(", "));
        self.save_ui();
        self.rebuild_order();
        // The cursor goes back to the section's own row when it collapses under it, which is
        // where a person expects it to be rather than at whatever row took that index.
        if self.is_section_collapsed(&name) {
            if let Some(first) = self
                .sections
                .iter()
                .find(|s| s.name == name)
                .and_then(|s| s.rows.first())
                .copied()
            {
                if let Some(at) = self.order.iter().position(|r| *r == first) {
                    self.cursor = at;
                }
            }
        }
    }

    /// Recompute the flat cursor order after sections or rows change.
    pub fn rebuild_order(&mut self) {
        let wanted = |i: &usize| self.rows.get(*i).is_none_or(|row| self.in_tab(row));
        let open = self.sections.iter().filter(|s| !s.collapsed && !self.is_section_collapsed(&s.name));
        self.order = open.flat_map(|s| s.rows.iter().copied().filter(wanted)).collect();
        if self.cursor >= self.order.len() {
            self.cursor = self.order.len().saturating_sub(1);
        }
    }

    /// Whether this tab of the rail has the row in its sidebar.
    fn in_tab(&self, row: &Row) -> bool {
        match self.tab {
            Tab::Home => true,
            Tab::Dms => matches!(row.kind, RowKind::Dm | RowKind::GroupDm),
            Tab::Activity => row.unread > 0 || row.mention > 0,
        }
    }

    /// The sidebar's lines as this tab has them, each row with its place in `order`. It walks the
    /// sections the way `rebuild_order` does, so the line that is lit is the one the cursor is on.
    pub fn stops(&self) -> Vec<(Stop, Option<usize>)> {
        let mut out = Vec::with_capacity(self.order.len() + self.sections.len());
        let mut at = 0;
        for (which, section) in self.sections.iter().enumerate() {
            if self.tab == Tab::Home {
                out.push((Stop::Section(which), None));
            }
            if section.collapsed || self.is_section_collapsed(&section.name) {
                continue;
            }
            for row in &section.rows {
                match self.rows.get(*row) {
                    Some(kept) if !self.in_tab(kept) => continue,
                    Some(_) => out.push((Stop::Row(*row), Some(at))),
                    None => {}
                }
                at += 1;
            }
        }
        out
    }

    /// Show another of the rail's views, with the keys in it.
    pub fn show_tab(&mut self, tab: Tab) {
        self.tab = tab;
        self.cursor = 0;
        self.side_scroll.set(0);
        self.side_seen.set(None);
        self.rebuild_order();
        self.focus = Focus::Sidebar;
    }

    /// What is waiting in the workspaces that are not open.
    pub fn waiting_elsewhere(&self) -> Elsewhere {
        let others = self.elsewhere.iter().filter(|(id, _)| **id != self.team_id).map(|(_, one)| one);
        others.fold(Elsewhere::default(), |all, one| Elsewhere {
            unread: all.unread || one.unread,
            mention: all.mention + one.mention,
            expired: false,
        })
    }

    /// Begin the scenery somewhere of its own, so no two starts look the same.
    pub fn arrange(&mut self, lot: usize) {
        self.world.replace(World::begin(lot));
    }

    /// Say what a click on a part of the frame is for.
    pub(crate) fn mark(&self, area: Rect, hit: Hit) {
        self.hits.borrow_mut().push((area, hit));
    }

    /// What was drawn at a place, the topmost first.
    pub fn hit(&self, x: u16, y: u16) -> Option<Hit> {
        self.hits.borrow().iter().rev().find(|(area, _)| area.contains((x, y).into())).map(|(_, hit)| *hit)
    }

    pub fn current_row(&self) -> Option<&Row> {
        self.order.get(self.cursor).and_then(|i| self.rows.get(*i))
    }

    pub fn open(&mut self, row_index: usize) {
        self.open_channel = Some(row_index);
        self.focus = Focus::Main;
        self.msg_cursor = self.messages().len().saturating_sub(1);
        self.scroll.reset();
        // 477: remember where the reader was. The client kept no memory of the open channel, so
        // every launch started on `pick a channel` and the first thing a person did was find the
        // channel they were in an hour ago.
        if let Some(id) = self.rows.get(row_index).map(|r| r.id.clone()) {
            self.ws_set("last channel", &id);
            self.save_ui();
        }
    }

    /// The channel that was open when the client last closed, if the sidebar still has it.
    pub fn last_channel(&self) -> Option<String> {
        let id = self.ws_get("last channel");
        if id.is_empty() {
            None
        } else {
            Some(id)
        }
    }

    pub fn move_cursor(&mut self, delta: isize) {
        if self.order.is_empty() {
            return;
        }
        let len = self.order.len() as isize;
        let mut c = self.cursor as isize + delta;
        if c < 0 {
            c = 0;
        }
        if c >= len {
            c = len - 1;
        }
        self.cursor = c as usize;
    }

    pub fn move_message(&mut self, delta: isize) {
        if self.messages().is_empty() {
            return;
        }
        let len = self.messages().len() as isize;
        let mut c = self.msg_cursor as isize + delta;
        if c < 0 {
            c = 0;
        }
        if c >= len {
            c = len - 1;
        }
        self.msg_cursor = c as usize;
    }

    /// Keep the composer's text for a channel, or forget it when the composer is
    /// empty: an empty draft is the absence of a draft, not a draft of nothing.
    pub fn stash_draft(&mut self, channel_id: &str) {
        if channel_id.is_empty() {
            return;
        }
        let text = self.draft.text().to_owned();
        match self.drafts.get_mut(channel_id) {
            Some(slot) => *slot = text.clone(),
            None => { self.drafts.insert(channel_id.to_string(), text.clone()); }
        }
        if text.is_empty() {
            self.drafts.remove(channel_id);
        }
    }

    /// The text kept for a channel, or nothing.
    pub fn kept_draft(&self, channel_id: &str) -> String {
        self.drafts.get(channel_id).cloned().unwrap_or_default()
    }

    /// What to write back as a cloud draft: the open channel and the composer's text,
    /// when the composer has changed and has something in it.
    pub fn draft_to_save(&self) -> Option<(String, String)> {
        if !self.draft_dirty || self.draft.trim().is_empty() {
            return None;
        }
        let channel = self
            .open_channel
            .and_then(|i| self.rows.get(i).map(|r| r.id.clone()))?;
        Some((channel, self.draft.text().to_owned()))
    }

    /// The cloud draft to delete: the open channel's own, once the composer is empty
    /// again, because a draft that became a message should not outlive it.
    pub fn draft_to_delete(&self) -> Option<String> {
        if !self.draft_dirty || !self.draft.trim().is_empty() {
            return None;
        }
        let channel = self
            .open_channel
            .and_then(|i| self.rows.get(i).map(|r| r.id.clone()))?;
        self.cloud_draft(&channel).map(|(id, _)| id)
    }

    /// The cloud draft for a channel, if Slack has one: its id and its text.
    pub fn cloud_draft(&self, channel_id: &str) -> Option<(String, String)> {
        self.cloud_drafts
            .iter()
            .find(|draft| draft.channel_id == channel_id && !draft.text.is_empty())
            .map(|draft| (draft.id.clone(), draft.text.clone()))
    }

    /// Who can be invited to the channel on screen: the workspace's people, minus the ones
    /// already in it, minus anyone the query does not match. Matching is a substring of the
    /// name, case-insensitive, because a picker that only matches prefixes makes a person
    /// type a name they can already see.
    pub fn invite_list(&self) -> Vec<(String, String)> {
        let q = self.invite_query.trim().to_lowercase();
        self.directory
            .iter()
            .filter(|(id, _)| !self.members.iter().any(|m| m == id))
            .filter(|(id, name)| {
                if q.is_empty() {
                    return true;
                }
                name.to_lowercase().contains(&q) || id.to_lowercase().contains(&q)
            })
            .cloned()
            .collect()
    }

    /// The name to draw for an author: the display name when the people reply brought
    /// one, and the id when it did not.
    /// This account's own id as the wire spells it, empty when the client has not signed
    /// in yet. `me` is an Option because a workspace can be signed out, and the UI names it in
    /// seven places where an empty string is the honest answer rather than a panic.
    pub fn my_id(&self) -> &str {
        self.me.as_deref().unwrap_or_default()
    }

    /// Set a person's name, keeping the rest of the person: what the people reply does, and what
    /// a test that only needs a name should say instead of building the whole struct.
    pub fn name_person(&mut self, id: &str, name: &str) {
        let person = self.people.entry(id.to_string()).or_insert_with(|| Person {
            id: id.to_string(),
            ..Default::default()
        });
        person.display_name = name.to_string();
    }

    pub fn name_of(&self, user_id: &str) -> String {
        // The person is the answer. `people` is what the directory and the person card fill, and
        // a person keeps one stored name, so a second list of the same fact is the duplication
        // that decision was against. `names` stays for now as the fallback and goes once nothing
        // reads it. Until this, a mention of anyone who arrived through `people` was drawn as the
        // id it came in as.
        if let Some(person) = self.people.get(user_id) {
            let shown = person.shown();
            if !shown.is_empty() {
                return shown.to_owned();
            }
        }
        // An id is ugly but a wrong name is worse, so the id is what is left when nobody named
        // this person.
        user_id.to_string()
    }

    /// The people this client can name, filtered by the search query: the directory the `people`
    /// reply already brought. Slack has no `search.people`, so this is the whole of what a people
    /// answer can be, and the pane says so rather than implying a server search (10.8, review-log
    /// 569).
    pub fn people_hits(&self) -> Vec<(String, String)> {
        let q = self.search_query.trim().to_lowercase();
        let mut out: Vec<(String, String)> = Vec::new();
        for (id, person) in &self.people {
            let name = person.shown();
            if name.is_empty() || id.is_empty() {
                continue;
            }
            let lower = name.to_lowercase();
            if q.is_empty() || lower.contains(&q) || subsequence(&lower, &q) {
                out.push((id.clone(), name.to_owned()));
            }
        }
        out.sort_by(|a, b| a.1.to_lowercase().cmp(&b.1.to_lowercase()));
        out
    }

    /// The channels in the sidebar, filtered the same way.
    pub fn channel_hits(&self) -> Vec<(String, String)> {
        let q = self.search_query.trim().to_lowercase();
        let mut out: Vec<(String, String)> = Vec::new();
        for row in &self.rows {
            if row.name.is_empty() || row.kind != RowKind::Channel {
                continue;
            }
            let lower = row.name.to_lowercase();
            if q.is_empty() || lower.contains(&q) || subsequence(&lower, &q) {
                out.push((row.id.clone(), row.name.clone()));
            }
        }
        out
    }

    /// How many rows the answer has, for the head: the two server kinds come from the reply, the
    /// two local ones from the directory the client holds.
    pub fn search_count(&self) -> u64 {
        match self.search_kind.as_str() {
            "files" => self.file_hits.len() as u64,
            "people" => self.people_hits().len() as u64,
            "channels" => self.channel_hits().len() as u64,
            _ => self.search_hits.len() as u64,
        }
    }

    /// The author ids in the open page that no people reply has named yet, in page
    /// order and without repeats.
    pub fn unnamed(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for m in self.messages() {
            let id = match m.user_id.as_deref() {
                Some(id) if !id.is_empty() => id,
                _ => continue,
            };
            if self.people.contains_key(id) {
                continue;
            }
            if !out.iter().any(|seen| seen == id) {
                out.push(id.to_string());
            }
        }
        out
    }

    /// The picker's rows: the built-in table first, then this workspace's own emoji marked
    /// `⌗ :name:` (ui-spec 10.6). A workspace whose list did not come back simply has none, with
    /// no error, which is the state the spec asks for.
    pub fn emoji_rows(&self) -> Vec<(String, String)> {
        let mut rows: Vec<(String, String)> = EMOJI
            .iter()
            .map(|(name, glyph)| ((*name).to_string(), (*glyph).to_string()))
            .collect();
        for (name, _url) in &self.custom_emoji {
            rows.push((format!(":{}:", name), CUSTOM_EMOJI_GLYPH.to_string()));
        }
        // 10.6: typing a name filters by substring. The colons come off both sides before the
        // compare, so `:ship` and `ship` find the same row (review-log 418).
        let q = self.emoji_query.trim().trim_matches(':').to_lowercase();
        if q.is_empty() {
            return rows;
        }
        rows.retain(|(name, _)| name.trim_matches(':').to_lowercase().contains(&q));
        rows
    }

    /// The glyph to draw for an emoji, with the session's skin tone on the ones that take one. A
    /// tone is a modifier character after the base glyph, which is what Unicode and Slack both do
    /// (ui-spec 10.6, review-log 428).
    pub fn emoji_glyph(&self, name: &str, glyph: &str) -> String {
        let bare = name.trim_matches(':');
        if self.emoji_tone <= 1 || !TONEABLE.contains(&bare) {
            return glyph.to_string();
        }
        // U+1F3FB is the lightest tone, and Slack's `skin-tone-2` is the first one it names.
        // Skin-tone-2 is U+1F3FB, so the base is one below that: 0x1F3F9 + the tone number. The
        // first version of this line used 0x1F3FA, which is a tone light every time.
        let modifier = char::from_u32(0x1F3F9 + self.emoji_tone as u32).unwrap_or('\u{1F3FB}');
        format!("{}{}", glyph, modifier)
    }

    /// The shortcode a pick writes into the draft: Slack spells a tone as a second shortcode,
    /// `:thumbsup::skin-tone-3:`, rather than as one name with the tone in it.
    pub fn emoji_shortcode(&self, name: &str) -> String {
        let bare = name.trim_matches(':');
        if self.emoji_tone <= 1 || !TONEABLE.contains(&bare) {
            return format!(":{}:", bare);
        }
        format!(":{}::skin-tone-{}:", bare, self.emoji_tone)
    }

    /// The reaction name the sidecar takes for an emoji: the same two-shortcode shape without the
    /// colons, which is how Slack names a toned reaction.
    pub fn emoji_reaction(&self, name: &str) -> String {
        let bare = name.trim_matches(':');
        if self.emoji_tone <= 1 || !TONEABLE.contains(&bare) {
            return bare.to_string();
        }
        format!("{}::skin-tone-{}", bare, self.emoji_tone)
    }

    /// The drafts list: Slack's cloud drafts first, then the half-written messages this client is
    /// holding for channels Slack has no draft for. A channel with a cloud draft is listed once -
    /// the cloud copy is the one Slack keeps - and an empty local draft is not a draft
    /// (review-log 427).
    /// What `v` shows about the message under the cursor: its exact ts, who wrote it, whether it was
    /// edited, where it sits in a thread and what it carries. The list draws the clock and the
    /// author's name; quoting a message anywhere else needs the ts, which nothing showed
    /// (review-log 446).
    pub fn detail_lines(&self) -> Vec<String> {
        let m = match self.messages().get(self.msg_cursor) {
            Some(m) => m,
            None => return Vec::new(),
        };
        let channel = self
            .open_channel
            .and_then(|i| self.rows.get(i))
            .map(|r| r.name.clone())
            .unwrap_or_default();
        let mut out = vec![
            format!("#{} · ts {}", channel, m.ts),
            format!("author {}", m.user_id.clone().unwrap_or_default()),
        ];
        if m.edited_ts.is_some() {
            out.push("edited".to_string());
        }
        match &m.thread_ts {
            Some(root) => out.push(format!("in the thread under {}", root)),
            None if m.reply_count > 0 => out.push(format!("{} replies", m.reply_count)),
            None => {}
        }
        // 10.22: a link preview is something the message carries, so the detail box counts it, and
        // only when there is one - `0 cards` on every message would be noise on the row a person
        // opened to see what is actually there (review-log 645).
        let mut carries = vec![
            format!("{} reactions", m.reactions.len()),
            format!("{} files", m.files.len()),
        ];
        if !m.cards.is_empty() {
            carries.push(format!("{} cards", m.cards.len()));
        }
        out.push(carries.join(" · "));
        out
    }

    /// What the terminal's own title says: where the reader is and what is unread, so a tab bar in
    /// another window answers "did anything happen" without switching back. Parts the client does
    /// not have are left out rather than shown empty (review-log 450).
    pub fn title(&self) -> String {
        let mut parts = vec!["oblak".to_string()];
        // 456: 10.13 asks for `(3) oblak · #general`, the mention count in front, which is the
        // part a tab bar has room for and the part worth interrupting a glance for. The unread
        // count stays at the end: 450's promise was that the tab answers "did anything happen",
        // and mentions alone would go quiet on a busy channel.
        let mentions = self.mention_total();
        if mentions > 0 {
            parts[0] = format!("({}) oblak", mentions);
        }
        if !self.team.is_empty() {
            parts.push(self.team.clone());
        }
        if let Some(name) = self
            .open_channel
            .and_then(|i| self.rows.get(i))
            .map(|r| r.name.clone())
        {
            parts.push(format!("#{}", name));
        }
        let unread = self.unread_total();
        if unread > 0 {
            parts.push(format!("{} unread", unread));
        }
        parts.join(" · ")
    }

    /// Whether this channel has a half-written message on this device. The sidebar draws a mark
    /// for it: a draft was invisible from the one place a person switches channels, and the `D`
    /// pane is not where you look while deciding where to go (review-log 440).
    pub fn has_draft(&self, channel_id: &str) -> bool {
        self.drafts.contains_key(channel_id)
    }

    pub fn draft_rows(&self) -> Vec<DraftRow> {
        let mut rows: Vec<DraftRow> = self
            .cloud_drafts
            .iter()
            .map(|draft| DraftRow {
                channel: draft.channel_id.clone(),
                text: draft.text.clone(),
                local: false,
            })
            .collect();
        for (channel, text) in &self.drafts {
            if text.trim().is_empty() || rows.iter().any(|r| &r.channel == channel) {
                continue;
            }
            rows.push(DraftRow {
                channel: channel.clone(),
                text: text.clone(),
                local: true,
            });
        }
        rows
    }

    /// The keymap with the query applied: a key or its words matching, case folded. A section
    /// heading is kept only when something under it matched, so a filtered page never opens with
    /// a heading and nothing beneath it (ui-spec 10.16, review-log 419).
    pub fn help_lines(&self) -> Vec<(String, String)> {
        let q = self.help_query.trim().to_lowercase();
        if q.is_empty() {
            return KEYS
                .iter()
                .map(|(k, d)| ((*k).to_string(), (*d).to_string()))
                .collect();
        }
        let mut out: Vec<(String, String)> = Vec::new();
        let mut heading: Option<String> = None;
        for (k, d) in KEYS {
            if k.is_empty() {
                heading = Some((*d).to_string());
                continue;
            }
            if k.to_lowercase().contains(&q) || d.to_lowercase().contains(&q) {
                if let Some(h) = heading.take() {
                    out.push((String::new(), h));
                }
                out.push(((*k).to_string(), (*d).to_string()));
            }
        }
        out
    }

    /// The diagnostics report: what the sidecar sent, then the one row only this side can answer.
    /// 10.16 asks for the image cache's bytes and the sidecar cannot know them - the cache belongs
    /// to this process, with its own budget and its own count - so the row is built here and says
    /// whose it is (review-log 420). The screen and `y` both read this, so a paste says what the
    /// pane showed.
    pub fn diag_lines(&self) -> Vec<(String, String)> {
        let mut rows = self.diag.clone();
        if rows.is_empty() {
            return rows;
        }
        // The client's own number, which 10.16 asks for and only this side can measure.
        rows.push((
            "frame".to_string(),
            format!("{:.1} ms to draw (the promise is under 16)", self.frame_ms),
        ));
        // 10.16 asks for the RSS of both processes. The sidecar reports its own (review-log 482);
        // this is this process's, and only this side can read it (review-log 483).
        if let Some(kb) = crate::rss::kb() {
            rows.push(("rss".to_string(), format!("{} KB", kb)));
        }
        let held = self.previews.bytes();
        let budget = self.previews.budget();
        rows.push((
            "image cache".to_string(),
            format!(
                "{} KB of {} KB, {} pictures",
                held.div_ceil(1024),
                budget.div_ceil(1024),
                self.previews.len()
            ),
        ));
        rows
    }

    /// How long a toast stays up (ui-spec 7.4).
    pub const TOAST_SECONDS: u64 = 3;

    /// Raise the toast. A second one replaces the first, because 7.4 says never more than one at
    /// a time and the newest is the one the person just caused.
    pub fn raise_toast(&mut self, text: impl Into<String>) {
        self.toast = Some(text.into());
        self.toast_at = Some(std::time::Instant::now());
    }

    /// The toast while it is inside its three seconds, and None once it is not. The clock is read
    /// here because nothing else in the client threads a `now`.
    pub fn toast_live(&self) -> Option<&str> {
        let text = self.toast.as_deref()?;
        let at = self.toast_at?;
        if at.elapsed().as_secs() < Self::TOAST_SECONDS {
            Some(text)
        } else {
            None
        }
    }

    /// The channel on screen's id, or empty when nothing is open. An empty id is a real key in the
    /// store, which is what lets a test fill rows before a channel is open (review-log 352).
    pub fn open_channel_id(&self) -> String {
        self.open_channel
            .and_then(|i| self.rows.get(i).map(|r| r.id.clone()))
            .unwrap_or_default()
    }

    /// The rows the pane draws: the store's window for the channel on screen. This is the store
    /// being the source, not a copy of it - there is no `Vec` beside it any more (review-log 352).
    /// Apply `change` to every copy of one message this client holds: the copy in the open
    /// channel and the copy in the thread pane. A reaction, a pin or an edit has to land in both,
    /// or the pane and the list behind it disagree about the same message.
    pub fn change(&mut self, at: &At, change: impl Fn(&mut Message)) {
        for message in self.messages_mut() {
            if message.ts == at.ts && message.channel_id == at.channel {
                change(message);
            }
        }
        for message in &mut self.thread_messages {
            if message.ts == at.ts && message.channel_id == at.channel {
                change(message);
            }
        }
    }

    /// The messages the thread pane is showing, oldest first, as the page the sidecar sent them.
    pub fn thread_page(&self) -> Vec<&Message> {
        self.thread_messages.iter().collect()
    }
    /// Open the thread pane on `root`, empty, rather than when the page lands: the key that opened
    /// it closes it again, and until the replies arrive the pane says there are none yet
    /// (review-log 500). The channel is the one the root's own message is in.
    pub fn open_root(&mut self, root: &str) {
        self.thread_root = Some(root.to_string());
        self.thread_channel = self
            .messages()
            .get(self.msg_cursor)
            .map(|message| message.channel_id.clone())
            .or_else(|| self.open_id().map(str::to_owned));
        self.thread_messages.clear();
        self.thread_participants.clear();
        self.thread_cursor = 0;
        self.new_replies = 0;
        self.thread_scroll.reset();
        self.thread_open = true;
    }

    /// Close the thread pane and forget what was in it. The waiting count belonged to that opening
    /// of the pane, so the next thread starts with nothing waiting (review-log 500), and closing
    /// cannot leave the keys in a pane that is no longer on screen.
    pub fn close_thread(&mut self) {
        self.keep_drafts();
        self.thread_open = false;
        self.thread_root = None;
        self.thread_messages.clear();
        self.thread_participants.clear();
        self.thread_cursor = 0;
        self.new_replies = 0;
        if self.focus == Focus::Thread {
            self.focus = Focus::Main;
        }
    }
    /// Choose a look for good, and write it down.
    pub fn keep_look(&mut self, look: Look) {
        self.theme.wear(look);
        // The settings row keeps the look by name, and start-up reads it back from there. The
        // command that names a look has to keep it the same way, or the two ways of choosing one
        // disagree about whether it survives the process.
        self.ui.set("theme", look.name());
        let kept = self.write_down("look", &format!("\"{}\"", look.name()));
        self.status = format!("theme: {}{kept}", look.name());
    }

    /// Turn the scenery on or off, and write it down.
    pub fn toggle_scenery(&mut self) {
        self.theme.scenery = !self.theme.scenery;
        let on = self.theme.scenery;
        let kept = self.write_down("scenery", if on { "true" } else { "false" });
        self.status = format!("scenery is {}{kept}", if on { "on" } else { "off" });
    }

    /// Write one key into the theme file, and say in the status line whether it stayed.
    fn write_down(&self, key: &str, value: &str) -> &'static str {
        let kept = self
            .theme_path
            .as_ref()
            .is_some_and(|path| crate::theme::keep(path, key, value).is_ok());
        if kept { "" } else { ", for this run only" }
    }

    /// Where the switcher can go: names that start with what was typed, then names that have
    /// it, the ones with something new first within each, and after them the people there is no
    /// conversation with yet.
    pub fn places(&self) -> Vec<Place> {
        let query = self.query();
        let query = query.trim_start_matches(['#', '@']);
        let known = |person: &Person| {
            [&person.display_name, &person.real_name]
                .iter()
                .any(|name| name.to_lowercase().contains(query))
        };
        let has = |row: &Row| {
            let person = self.people.get(&row.user);
            row.name.to_lowercase().contains(query) || person.is_some_and(known)
        };
        let mut found: Vec<usize> = (0..self.rows.len()).filter(|i| has(&self.rows[*i])).collect();
        found.sort_by_key(|i| {
            let row = &self.rows[*i];
            let begins = row.name.to_lowercase().starts_with(query);
            (!begins, row.mention == 0, row.unread == 0)
        });
        let mut out: Vec<Place> = found.into_iter().map(Place::Row).collect();
        if !query.is_empty() {
            let talked = |id: &String| {
                self.rows.iter().any(|row| {
                    if row.user.is_empty() {
                        row.kind == RowKind::Dm
                            && self.people.get(id).is_some_and(|person| person.display_name == row.name)
                    } else {
                        &row.user == id
                    }
                })
            };
            let mut people: Vec<_> = self
                .people
                .iter()
                .filter(|(id, person)| !person.deleted && known(person) && !talked(id))
                .collect();
            people.sort_by_key(|(_, person)| person.display_name.to_lowercase());
            out.extend(people.into_iter().take(30).map(|(id, _)| Place::Person(id.clone())));
        }
        out
    }

    /// The looks the theme picker can show: the ones whose name or whose own description has
    /// what has been typed.
    pub fn themes(&self) -> Vec<Look> {
        let query = self.query();
        let has = |look: &Look| look.name().contains(&query) || look.recipe().about.contains(&query);
        Look::ALL.into_iter().filter(has).collect()
    }

    /// Wear the look under the cursor, to see it before choosing it.
    fn preview(&mut self) {
        let Some(open) = self.overlay.as_ref().filter(|open| open.kind == OverlayKind::Themes) else {
            return;
        };
        let look = self.themes().get(open.selected).copied().unwrap_or(open.before);
        self.theme.wear(look);
    }

    /// Type into the open overlay, and let the card and the preview catch up with it.
    pub fn edit_query(&mut self, edit: impl FnOnce(&mut Draft)) {
        if let Some(open) = &mut self.overlay {
            let was = open.query.text().to_owned();
            edit(&mut open.query);
            if open.query.text() == was {
                return;
            }
            open.selected = 0;
        }
        self.query_changed();
        self.preview();
    }

    /// The message at one place, wherever this client is holding it: the open channel, or the
    /// thread pane when the same message is in both.
    pub fn message(&self, at: &At) -> Option<&Message> {
        self.messages()
            .iter()
            .chain(&self.thread_messages)
            .find(|message| message.ts == at.ts && message.channel_id == at.channel)
    }

    /// Mark a message deleted wherever it is held, and close the pane if the pane was its thread.
    pub fn mark_deleted(&mut self, at: &At) {
        let is = |message: &Message| message.ts == at.ts && message.channel_id == at.channel;
        for message in self.messages_mut() {
            if is(message) {
                message.is_deleted = true;
            }
        }
        for message in self.thread_messages.iter_mut() {
            if is(message) {
                message.is_deleted = true;
            }
        }
        self.msg_cursor = self.msg_cursor.min(self.messages().len().saturating_sub(1));
        self.thread_cursor = self.thread_cursor.min(self.thread_messages.len().saturating_sub(1));
        if self.thread_root.as_deref() == Some(at.ts.as_str()) && self.open_id() == Some(at.channel.as_str()) {
            self.close_thread();
        }
    }

    /// An emoji that was just used is offered first the next time, and only the last RECENT of
    /// them are kept.
    pub(crate) fn used(&mut self, name: &str) {
        self.recent.retain(|had| had != name);
        self.recent.insert(0, name.to_owned());
        self.recent.truncate(RECENT);
    }

    /// Leave the workspace: everything that was known about it goes, everything that belongs to
    /// the person stays.
    ///
    /// main carries ten more fields through here than this branch has: last_open, last_in,
    /// elsewhere, recent, teams, folded, world, focused and show_pictures. This branch keeps no
    /// such state - there is no team switcher list on App, no folded-section set, no picture
    /// switch - so there is nothing to carry across, and they are not invented here to make the
    /// body look like main's. `recent` is the one exception: it exists for `used`, and it is
    /// deliberately not carried, because it is a list of emoji and not of workspaces.
    pub fn forget(&mut self) {
        self.leave_workspace();
        let team = std::mem::take(&mut self.team);
        let was = std::mem::replace(self, Self::new(&team));
        self.team_id = was.team_id;
        self.last_in = was.last_in;
        self.last_open = was.last_open;
        self.folded = was.folded;
        self.show_pictures = was.show_pictures;
        self.recent = was.recent;
        self.drafts = was.drafts;
        self.theme = was.theme;
        self.theme_path = was.theme_path;
        self.motion = was.motion;
        self.card_number = was.card_number;
        self.live = was.live;
    }

    /// A shortcode's glyph, by the name the workspace uses for it.
    ///
    /// main also looks the name up in a map of the workspace's aliases before giving up. This
    /// branch keeps no such map - what it has is `custom_emoji`, a list of the workspace's own
    /// pictures, which draw as a placeholder glyph rather than as a character - so there is
    /// nothing to look up and an alias resolves to nothing here instead of to its real name.
    pub fn glyph(&self, name: &str) -> Option<&'static str> {
        crate::emoji::glyph(name)
    }

    /// Before the open channel is left: nothing that was written in it goes missing.
    ///
    /// main also gathers each channel it is holding into its drafts here. This branch holds one
    /// channel at a time, so there is nothing to gather and the box is the only place words could
    /// be lost from.
    pub fn leave(&mut self) {
        self.stop_editing();
        self.keep_drafts();
    }

    /// Close or open one section by its place in the sidebar, through the same list
    /// `toggle_section` writes, and keep `folded` telling the truth about it. main toggles a flag
    /// on the section itself; this branch has the list, so the flag would be a second copy.
    pub fn fold(&mut self, section: usize) {
        let Some(name) = self.sections.get(section).map(|section| section.name.clone()) else {
            return;
        };
        if self.is_section_collapsed(&name) {
            self.folded.remove(&name);
        } else {
            self.folded.insert(name.clone());
        }
        self.toggle_section(&name);
    }

    /// Say no to everything that was still on its way.
    ///
    /// This branch keeps no queue of asks to drain. A message that was going lives in the list as
    /// one being sent, so refusing means finding those and handing each one to send_failed, which
    /// puts its words back in the box and says why. main's refuse drains its pending and outbox
    /// through refused(); there is no such queue here, and importing one would be a behaviour
    /// change dressed as a port. What this cannot do is mark the message failed on screen: the
    /// words come back to the box, which is the part that matters at quit.
    pub fn refuse(&mut self) {
        let going: Vec<String> = self
            .messages()
            .iter()
            .chain(&self.thread_messages)
            .filter(|message| message.sending == oblak_store::Sending::Going)
            .map(|message| message.text.clone())
            .collect();
        for text in going {
            self.send_failed(&text, "offline");
        }
    }

    /// Put words on the clipboard. They go in `pending_copy`, which the loop takes once a frame,
    /// so no key ever waits on the clipboard.
    ///
    /// main pushes an Effect::Copy and drains it in its own loop. This branch already had
    /// `pending_copy` for a permalink, and one way to the clipboard is enough, so this uses it
    /// rather than adding the second.
    pub fn copy(&mut self, text: String, said: &str) {
        self.pending_copy = Some(text);
        self.status = said.into();
    }

    /// Go to what was said on a day in the open channel.
    pub fn jump_to_day(&mut self, midnight: i64) -> Result<(), String> {
        let Some(channel) = self.open_id().map(str::to_owned) else {
            return Err("no channel is open".into());
        };
        self.paging = true;
        self.ask(
            "history",
            serde_json::json!({"channel_id": channel, "around": format!("{midnight}.000000"), "show": "yes"}),
        );
        Ok(())
    }

    /// Mark a channel read up to a message.
    pub(crate) fn mark_row(&mut self, row: usize, ts: &str) {
        let row = &mut self.rows[row];
        let new = ts.parse::<f64>().unwrap_or(0.0) > row.last_read.parse().unwrap_or(0.0);
        if !row.member || !new && row.unread == 0 && row.mention == 0 {
            return;
        }
        (row.unread, row.mention) = (0, 0);
        ts.clone_into(&mut row.last_read);
        let channel = row.id.clone();
        self.ask("mark_read", serde_json::json!({"channel_id": channel, "ts": ts}));
        if self.tab == Tab::Activity {
            self.rebuild_order();
        }
    }

    /// Go to a channel by id. One the sidebar does not have is asked about first, because a
    /// permalink can point at a channel this session has never seen.
    ///
    /// main also pushes where it came from onto a `trail` and clears an `ahead` list, which is
    /// the back and forward history. This branch has neither, so going somewhere leaves no trail:
    /// that is state this branch does not keep, not state this method forgot.
    pub fn go(&mut self, channel: &str) {
        let Some(row) = self.row_of(channel) else {
            self.ask(
                "channel_info",
                serde_json::json!({"channel_id": channel, "go": true}),
            );
            return;
        };
        self.open(row);
        self.reload();
    }

    /// Go to one message, in its channel and in its thread.
    pub fn jump(&mut self, channel: &str, ts: &str, thread: Option<&str>) {
        let Some(row) = self.row_of(channel) else {
            self.ask(
                "channel_info",
                serde_json::json!({"channel_id": channel, "go": true, "around": ts}),
            );
            return;
        };
        if self.open_channel != Some(row) {
            self.go(channel);
        }
        let root = thread.filter(|root| *root != ts);
        let show = root.unwrap_or(ts).to_owned();
        if let Some(at) = self.messages().iter().position(|message| message.ts == show) {
            self.msg_cursor = at;
            self.focus = Focus::Main;
            // main sets a follow flag here; this branch keeps the same thing as a plain bool on
            // the thread pane, so the jump lands with the pane following the newest reply.
            self.thread_following = true;
        } else {
            self.paging = true;
            self.ask(
                "history",
                serde_json::json!({"channel_id": channel, "around": show, "show": "yes"}),
            );
        }
        if let Some(root) = thread {
            self.open_root(root);
        }
    }

    pub fn messages(&self) -> &[Message] {
        self.store
            .channel(&self.open_channel_id())
            .map(|w| w.rows())
            .unwrap_or(&[])
    }

    /// The rows for the channel on screen, mutably, for a test that sets a row up. Production never
    /// takes this: it changes a row through `ChannelWindow::edit`, keyed by ts (review-log 352).
    pub fn messages_mut(&mut self) -> &mut [Message] {
        let id = self.open_channel_id();
        self.store.channel_mut(&id).rows_mut()
    }


    /// The row under the cursor, mutably, for a test's setup. Production reads it through
    /// `messages()` and changes it through `ChannelWindow::edit` (review-log 352).
    pub fn row_under_cursor(&mut self) -> Option<&mut Message> {
        let at = self.msg_cursor;
        self.messages_mut().get_mut(at)
    }

    /// Replace the rows for the channel on screen, which is what a page of history does.
    pub fn set_messages(&mut self, rows: Vec<Message>) {
        let id = self.open_channel_id();
        self.store.forget(&id);
        let window = self.store.channel_mut(&id);
        for m in rows {
            window.insert(m);
        }
    }

    /// One live message into its own channel's window, which owns the cap.
    pub fn push_message(&mut self, m: Message) {
        let window = self.store.channel_mut(&m.channel_id);
        // A message this client sent comes back with the server's ts and the client_id it went
        // out with, so it takes the place of the row already on screen instead of joining it.
        // Without this the person reads their own message twice: once as the optimistic row and
        // once as the answer.
        let sent_by_us = m.client_id.as_deref().filter(|id| !id.is_empty());
        let twin = sent_by_us.and_then(|id| {
            window
                .rows()
                .iter()
                .position(|row| row.client_id.as_deref() == Some(id) && row.ts != m.ts)
        });
        match twin {
            Some(at) => window.rows_mut()[at] = m,
            None => window.insert(m),
        }
    }

    /// Take the rows out and leave the window empty: the cap helpers work on a `Vec` and hand one
    /// back, so the caller takes, caps, and sets.
    pub fn take_messages(&mut self) -> Vec<Message> {
        let rows = self.messages().to_vec();
        self.set_messages(Vec::new());
        rows
    }

    /// Where the unread divider goes in the open channel's page: the index of the first message
    /// newer than the read marker, or `None` when there is nothing new or no marker to compare
    /// against. Slack ts are "seconds.micros", so the numeric compare is the one that is right.
    /// The comment sat above `emoji_rows` for a while after the function moved, which is why it
    /// looked like a function with no documentation and a function with two (review-log 439).
    pub fn divider_at(&self) -> Option<usize> {
        let row = self.open_channel.and_then(|i| self.rows.get(i))?;
        let marker: f64 = row.last_read.trim().parse().ok()?;
        self.messages()
            .iter()
            .position(|m| m.order_key() > marker)
            .filter(|_| marker > 0.0)
    }

    /// What the open completion is offering: the channels whose name holds what has been
    /// typed after the `#`, in sidebar order.
    pub fn complete_hits(&self) -> Vec<usize> {
        if self.completing.is_none() {
            return Vec::new();
        }
        let q = self.complete_query.to_lowercase();
        self.rows
            .iter()
            .enumerate()
            .filter(|(_, r)| matches!(r.kind, RowKind::Channel | RowKind::Private))
            .filter(|(_, r)| q.is_empty() || r.name.to_lowercase().contains(&q))
            .map(|(i, _)| i)
            .collect()
    }

    /// What a mention can put in the draft, and what it is drawn as: people first, by name,
    /// then the user groups by handle. The handle is what gets typed - `@design` is how
    /// Slack writes a group mention - and the label says which is which, so two rows that
    /// read `design` are not the same offer.
    pub fn mention_list(&self) -> Vec<(String, String)> {
        let mut out: Vec<(String, String)> = self
            .directory
            .iter()
            .map(|(_, name)| (name.clone(), name.clone()))
            .collect();
        for (_, handle, name) in &self.groups {
            if handle.is_empty() {
                continue;
            }
            out.push((handle.clone(), format!("{} (group · {})", handle, name)));
        }
        out
    }

    /// What a mention completion is offering: positions in `mention_list`, filtered by what
    /// has been typed after the `@`.
    pub fn mention_hits(&self) -> Vec<usize> {
        let q = self.complete_query.to_lowercase();
        self.mention_list()
            .iter()
            .enumerate()
            .filter(|(_, (typed, drawn))| {
                q.is_empty()
                    || typed.to_lowercase().contains(&q)
                    || drawn.to_lowercase().contains(&q)
            })
            .map(|(i, _)| i)
            .collect()
    }

    /// The name a completion at `cursor` would put in the draft.
    pub fn completion_name(&self, cursor: usize) -> Option<String> {
        match self.completing {
            Some('#') => self
                .complete_hits()
                .get(cursor)
                .and_then(|i| self.rows.get(*i).map(|r| r.name.clone())),
            Some('@') => self
                .mention_hits()
                .get(cursor)
                .and_then(|i| self.mention_list().get(*i).map(|(typed, _)| typed.clone())),
            _ => None,
        }
    }

    /// The caret's byte offset, on a character boundary and never past the end. `None` is the end.
    pub fn caret_pos(&self) -> usize {
        let mut p = self.caret.unwrap_or(self.draft.len()).min(self.draft.len());
        while p > 0 && !self.draft.is_char_boundary(p) {
            p -= 1;
        }
        p
    }

    /// Put text in at the caret and leave the caret after it. A draft whose caret has never been
    /// moved stays "at the end", so appending still reads as appending.
    pub fn draft_insert(&mut self, text: &str) {
        self.draft_delete_selection();
        let p = self.caret_pos();
        self.draft.insert_str(p, text);
        let after = p + text.len();
        self.draft.move_to(after);
        if self.caret.is_some() {
            self.caret = Some(after);
        }
    }

    /// One character, the common case, without a `&str` for every keypress.
    pub fn draft_insert_char(&mut self, c: char) {
        self.draft_delete_selection();
        let p = self.caret_pos();
        self.draft.insert(p, c);
        let after = p + c.len_utf8();
        self.draft.move_to(after);
        if self.caret.is_some() {
            self.caret = Some(after);
        }
    }

    /// Take the character before the caret off. At the end of the draft this is the plain `pop`
    /// the composer did before there was a caret.
    pub fn draft_backspace(&mut self) {
        if self.selection().is_some() {
            self.draft_delete_selection();
            return;
        }
        let p = self.caret_pos();
        if p == 0 {
            return;
        }
        let start = self.draft[..p]
            .char_indices()
            .next_back()
            .map(|(i, _)| i)
            .unwrap_or(0);
        self.draft.replace_range(start..p, "");
        self.caret = if start >= self.draft.len() {
            None
        } else {
            Some(start)
        };
    }

    /// One character left. From the end of the draft that is the character before the last one.
    pub fn caret_left(&mut self) {
        let p = self.caret_pos();
        let start = self.draft[..p]
            .char_indices()
            .next_back()
            .map(|(i, _)| i)
            .unwrap_or(0);
        self.caret = Some(start);
    }

    /// One character right, and the end of the draft is `None` again rather than an offset that
    /// says the same thing in a second way.
    pub fn caret_right(&mut self) {
        let p = self.caret_pos();
        let next = self.draft[p..]
            .chars()
            .next()
            .map(|c| p + c.len_utf8())
            .unwrap_or(p);
        self.caret = if next >= self.draft.len() {
            None
        } else {
            Some(next)
        };
    }

    /// Up a line in a draft with more than one, keeping the column: the caret could move sideways and
    /// to either end but not between lines, so a paragraph could only be edited by retyping it
    /// (review-log 443).
    pub fn caret_up(&mut self) {
        let p = self.caret_pos();
        let start = self.draft[..p].rfind('\n').map(|i| i + 1).unwrap_or(0);
        if start == 0 {
            self.caret = Some(0);
            return;
        }
        let column = self.draft[start..p].chars().count();
        let above_start = self.draft[..start - 1]
            .rfind('\n')
            .map(|i| i + 1)
            .unwrap_or(0);
        let above = &self.draft[above_start..start - 1];
        let at = above_start
            + above
                .char_indices()
                .nth(column)
                .map(|(i, _)| i)
                .unwrap_or(above.len());
        self.caret = Some(at);
    }

    /// Down a line, the same way: the column is kept and a shorter line takes the caret to its end.
    pub fn caret_down(&mut self) {
        let p = self.caret_pos();
        let start = self.draft[..p].rfind('\n').map(|i| i + 1).unwrap_or(0);
        let column = self.draft[start..p].chars().count();
        let below_start = match self.draft[p..].find('\n') {
            Some(i) => p + i + 1,
            None => return,
        };
        let below_end = self.draft[below_start..]
            .find('\n')
            .map(|i| below_start + i)
            .unwrap_or(self.draft.len());
        let below = &self.draft[below_start..below_end];
        let at = below_start
            + below
                .char_indices()
                .nth(column)
                .map(|(i, _)| i)
                .unwrap_or(below.len());
        self.caret = if at >= self.draft.len() {
            None
        } else {
            Some(at)
        };
    }

    /// Replace the draft whole, with the caret at the end of it, so no site can leave a caret
    /// pointing into text that is gone.
    pub fn draft_set(&mut self, text: impl Into<String>) {
        let text: String = text.into();
        self.draft = Draft::from(text);
        self.caret = None;
        self.anchor = None;
    }

    /// The rows 10.12 draws for the message under the cursor. "Only actions the session can
    /// actually perform are listed", so `edit` and `delete` are there on your own message and not on
    /// anyone else's (review-log 437).
    /// Whether the action list keeps a row. 10.12: only what the session can actually do - a
    /// message from another user has no edit or delete row, and an archived channel has no pin row,
    /// because pinning into a channel nobody can post in is an offer the session cannot keep
    /// (review-log 583).
    pub(crate) fn menu_keeps(own_only: bool, mine: bool, pin: bool, archived: bool) -> bool {
        if own_only && !mine {
            return false;
        }
        !(pin && archived)
    }

    pub fn menu_rows(&self) -> Vec<(String, char)> {
        let mine = self
            .messages()
            .get(self.msg_cursor)
            .map(|m| self.mine(m))
            .unwrap_or(false);
        let archived = self.open_row().map(|r| r.archived).unwrap_or(false);
        MENU.iter()
            .filter(|(label, _, own)| Self::menu_keeps(*own, mine, *label == "pin", archived))
            .map(|(label, key, _)| (label.to_string(), *key))
            .collect()
    }

    /// The selected byte range, when one is live. An empty range is no selection: shift+left and
    /// then shift+right comes back to nothing rather than to a zero-width highlight.
    pub fn selection(&self) -> Option<(usize, usize)> {
        let a = self.anchor?;
        let c = self.caret_pos();
        if a == c {
            None
        } else {
            Some((a.min(c), a.max(c)))
        }
    }

    /// Take the selected range out and put the caret where it started.
    pub fn draft_delete_selection(&mut self) {
        if let Some((from, to)) = self.selection() {
            self.draft.replace_range(from..to, "");
            self.caret = if from >= self.draft.len() {
                None
            } else {
                Some(from)
            };
        }
        self.anchor = None;
    }

    /// Shift+left: the first press fixes the anchor where the caret is and every press after grows
    /// the range. Coming back to the anchor drops the selection, so it is never empty and live.
    pub fn caret_shift_left(&mut self) {
        if self.anchor.is_none() {
            self.anchor = Some(self.caret_pos());
        }
        self.caret_left();
        if self.anchor == Some(self.caret_pos()) {
            self.anchor = None;
        }
    }

    /// The other direction, the same way round.
    pub fn caret_shift_right(&mut self) {
        if self.anchor.is_none() {
            self.anchor = Some(self.caret_pos());
        }
        self.caret_right();
        if self.anchor == Some(self.caret_pos()) {
            self.anchor = None;
        }
    }

    /// Put the accepted name in the draft in place of the `#` and what was typed after
    /// it, so the words read the way a person would have typed them.
    pub fn accept_completion(&mut self, name: &str) {
        if let Some(mark) = self.completing {
            let tail = format!("{}{}", mark, self.complete_query);
            // The `#` and its letters sit at the caret, so what is replaced ends there and the
            // words typed after the caret stay after the name (review-log 433). At the end of the
            // draft this is exactly what it did before there was a caret.
            let at = self.caret_pos();
            let keep = if self.draft[..at].ends_with(&tail) {
                at - tail.len()
            } else {
                at
            };
            let insert = format!("{}{} ", mark, name);
            self.draft.replace_range(keep..at, &insert);
            let after = keep + insert.len();
            self.caret = if after >= self.draft.len() {
                None
            } else {
                Some(after)
            };
        }
        self.completing = None;
        self.complete_query.clear();
        self.complete_cursor = 0;
        self.draft_dirty = true;
    }

    /// The rows the quick switcher is offering. 10.18: "channels and DMs fuzzy-matched, most recent
    /// first". The first version matched by substring in sidebar order, so the list read
    /// alphabetically rather than by what moved last, and a name typed with letters missing found
    /// nothing at all (review-log 423). A hit scores by how well the name answers the query - a
    /// prefix beats a substring beats a subsequence - and equal scores sort by the row's newest ts,
    /// then by sidebar order so the list never wobbles between keystrokes.
    pub fn switch_hits(&self) -> Vec<usize> {
        let q = self.switch_query.trim().to_lowercase();
        // Nothing typed is the whole list, most recent first: that is the "where was that
        // channel" case the switcher exists for.
        if q.is_empty() {
            let mut all: Vec<usize> = (0..self.rows.len()).collect();
            all.sort_by(|a, b| newer_first(self, *b, *a).then_with(|| a.cmp(b)));
            return all;
        }
        let mut hits: Vec<(u8, usize)> = Vec::new();
        for (i, r) in self.rows.iter().enumerate() {
            let name = r.name.to_lowercase();
            let score = if name.starts_with(&q) {
                0
            } else if name.contains(&q) {
                1
            } else if subsequence(&name, &q) {
                2
            } else {
                continue;
            };
            hits.push((score, i));
        }
        hits.sort_by(|a, b| {
            a.0.cmp(&b.0)
                .then_with(|| newer_first(self, b.1, a.1))
                .then_with(|| a.1.cmp(&b.1))
        });
        hits.into_iter().map(|(_, i)| i).collect()
    }

    /// Move the cursor to the next row with something unread, wrapping at the end.
    /// A mention counts as unread: that is the row most likely to need a person.
    pub fn move_unread(&mut self, forward: bool) {
        let n = self.rows.len();
        if n == 0 {
            return;
        }
        for step in 1..=n {
            let i = if forward {
                (self.cursor + step) % n
            } else {
                (self.cursor + n - step) % n
            };
            // 464: a muted channel is not where `n` takes you. 453 gave the client a mute of
            // its own and this walk was written before it, so `n` kept landing on the one
            // channel a person had said not to interrupt them about.
            if self.is_muted(&self.rows[i].id) || self.rows[i].muted {
                continue;
            }
            if self.rows[i].unread > 0 || self.rows[i].mention > 0 {
                self.cursor = i;
                return;
            }
        }
        self.status = "nothing unread".into();
    }

    /// The quiet hours as minutes since midnight, `(from, to)`. A malformed line is no quiet
    /// hours at all rather than a guess: a wrong window would silence the wrong hours.
    pub fn quiet_hours(&self) -> Option<(u32, u32)> {
        let raw = self.ui.get("quiet hours").unwrap_or_default().to_string();
        let (from, to) = raw.trim().split_once('-')?;
        let at = |s: &str| -> Option<u32> {
            let (h, m) = s.trim().split_once(':')?;
            let h: u32 = h.trim().parse().ok()?;
            let m: u32 = m.trim().parse().ok()?;
            if h > 23 || m > 59 {
                return None;
            }
            Some(h * 60 + m)
        };
        Some((at(from)?, at(to)?))
    }

    /// Whether `minutes` since midnight falls inside the quiet window. A window that ends
    /// before it starts runs over midnight, which is the case a person actually types.
    pub fn quiet_at(&self, minutes: u32) -> bool {
        match self.quiet_hours() {
            None => false,
            Some((from, to)) if from == to => false,
            Some((from, to)) if from < to => minutes >= from && minutes < to,
            Some((from, to)) => minutes >= from || minutes < to,
        }
    }

    /// Whether an interruption should be held back: quiet hours in the config, or Slack's own
    /// snooze. 10.14 says to honour both, and the snooze was the one nobody checked - the status
    /// line said `dnd` while the bell still rang (review-log 586).
    pub fn quiet_for_notifications(&self) -> bool {
        self.quiet_now() || self.dnd_on
    }

    /// Whether the clock is inside the quiet window now, in the machine's own timezone.
    pub fn quiet_now(&self) -> bool {
        use chrono::Timelike;
        let now = chrono::Local::now();
        self.quiet_at(now.hour() * 60 + now.minute())
    }

    /// 479: the connection died. Anything waiting on an answer from that connection is
    /// forgotten, because request ids restart at zero on the next one: a stale `send_wait` would
    /// put an old message back over a newer draft the first time a new reply happened to carry
    /// the same id.
    pub fn connection_lost(&mut self) {
        self.send_wait = None;
    }

    /// A send that never left the client puts the words back. 473: the composer was emptied
    /// before the send, so `no sidecar` or a bad argument took the message with it - the same
    /// loss 471 fixed for the length limit, on the path that fails when the socket is down.
    /// A draft already in the composer is left alone: it is newer than the words that failed.
    pub fn send_failed(&mut self, text: &str, why: &str) {
        if self.draft.trim().is_empty() && !text.trim().is_empty() {
            self.draft = Draft::from(text);
            self.draft_dirty = false;
        }
        self.status = why.to_string();
    }

    /// A send whose answer never came. Not the same as a refusal: a refusal is certain, and this
    /// is not - the message may well have arrived. So the words go back for the person to decide,
    /// and the sentence says what is known rather than calling it a failure. A person told "it
    /// failed" sends it again, and the channel gets the message twice.
    ///
    /// The row keeps its ellipsis on purpose: `Sending` has Going, Done and Failed, and none of
    /// them means "unknown". Marking it failed would be the same lie in the list instead of the
    /// status line.
    pub fn send_unconfirmed(&mut self, text: &str) {
        if self.draft.trim().is_empty() && !text.trim().is_empty() {
            self.draft = Draft::from(text);
            self.draft_dirty = false;
        }
        self.status =
            "no answer came back, so this may have arrived. the words are in the box".into();
    }

    /// What is worth interrupting for. `mentions` is the default, which is what the client did
    /// before the setting existed; an unknown value falls back to it rather than to silence.
    pub fn notify_mode(&self) -> String {
        match self.ui.get("notify").unwrap_or_default() {
            "dms" => "dms".to_string(),
            "all" => "all".to_string(),
            "nothing" => "nothing".to_string(),
            _ => "mentions".to_string(),
        }
    }

    /// The keywords that count as a mention, from the comma-separated line the settings row
    /// stores. Empty entries are dropped, so `a,,b` is two words and not three.
    pub fn keywords(&self) -> Vec<String> {
        self.ui
            .get("keywords")
            .unwrap_or_default()
            .split(',')
            .map(|k| k.trim().to_lowercase())
            .filter(|k| !k.is_empty())
            .collect()
    }

    /// Whether a message text counts as a mention: the user's own id, or one of the keywords on
    /// word boundaries, case-insensitively (10.13). Boundaries are found by flattening every
    /// run of non-alphanumerics to one space, so `deploy` does not match `deployment` and a
    /// two-word keyword still matches across a line break.
    pub fn mentions_me(&self, text: &str) -> bool {
        if !self.self_id.is_empty() && text.contains(&format!("<@{}>", self.self_id)) {
            return true;
        }
        let words = self.keywords();
        if words.is_empty() {
            return false;
        }
        let mut flat = String::with_capacity(text.len() + 2);
        flat.push(' ');
        let mut last_space = true;
        for c in text.chars().flat_map(|c| c.to_lowercase()) {
            if c.is_alphanumeric() {
                flat.push(c);
                last_space = false;
            } else if !last_space {
                flat.push(' ');
                last_space = true;
            }
        }
        flat.push(' ');
        words.iter().any(|k| {
            let k = k
                .chars()
                .map(|c| if c.is_alphanumeric() { c } else { ' ' })
                .collect::<String>();
            flat.contains(&format!(" {} ", k.trim()))
        })
    }

    /// Mentions across the channels that are not muted, for the title's `(3)` prefix.
    pub fn mention_total(&self) -> u32 {
        self.rows
            .iter()
            .filter(|r| !self.is_muted(&r.id))
            .map(|r| r.mention)
            .sum()
    }

    /// Mark the open channel unread from the selected message: the row's read cursor moves to
    /// the message before it, the divider lands on it, and the count is what is on the screen,
    /// because the client cannot count what it never loaded (review-log 463). Local until the
    /// next sidebar reply: Slack has no channel-level unread command to send.
    pub fn mark_unread_from_cursor(&mut self) {
        let Some(i) = self.open_channel else {
            return;
        };
        let Some(ts) = self.messages().get(self.msg_cursor).map(|m| m.ts.clone()) else {
            return;
        };
        let before = self
            .messages()
            .get(self.msg_cursor.saturating_sub(1))
            .map(|m| m.ts.clone())
            .unwrap_or_default();
        let count = self.messages().len().saturating_sub(self.msg_cursor) as u32;
        if let Some(row) = self.rows.get_mut(i) {
            row.last_read = before;
            row.unread = count;
            row.mention = 0;
        }
        self.status = format!("unread from here: {} on this screen", count);
        let _ = ts;
    }

    /// A muted channel stops counting towards the total, which is what the title reads.
    pub fn unread_total(&self) -> u32 {
        self.rows
            .iter()
            .filter(|r| !self.is_muted(&r.id))
            .map(|r| r.unread + r.mention)
            .sum()
    }

    /// Whether this channel is muted on this device (review-log 453).
    pub fn is_muted(&self, channel_id: &str) -> bool {
        !channel_id.is_empty() && self.muted_local.iter().any(|c| c == channel_id)
    }

    /// Mute or unmute a channel, and say which way it went: a key that changes the count
    /// without a word leaves a person wondering where their unread went.
    pub fn toggle_mute(&mut self, channel_id: &str) {
        if channel_id.is_empty() {
            return;
        }
        if let Some(i) = self.muted_local.iter().position(|c| c == channel_id) {
            self.muted_local.remove(i);
            self.status = "unmuted: it counts again".into();
        } else {
            self.muted_local.push(channel_id.to_string());
            self.status = "muted: no count, no title change".into();
        }
    }

    /// The open channel, for the keys that act on what is on the screen.
    pub fn toggle_mute_open(&mut self) {
        if let Some(id) = self
            .open_channel
            .and_then(|i| self.rows.get(i))
            .map(|r| r.id.clone())
        {
            self.toggle_mute(&id);
        }
    }
}

// ---- the seven types the merge lost ----
// Resolved away when crates/ took one side's app.rs while two files from the other side came
// with it. Taken from 9df865d's app.rs rather than written again, so the shape is the one that
// was written and reviewed.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum View {
    Threads,
    Later,
    Scheduled,
    Activity,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Ask {
    pub cmd: &'static str,
    pub args: Value,
    /// The card that waits for the answer, or nought.
    pub card: u64,
    /// What to say when it has been done.
    pub said: String,
    pub tries: u8,
    /// When it went out, so that one which is never answered can be given up on.
    pub sent: Option<Instant>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct At {
    pub channel: String,
    pub ts: String,
}

pub(crate) enum Due {
    /// Say that what is on screen has been read.
    Read,
    Again(Ask),
    /// Ask for what has been typed into this card.
    Query(u64),
    /// Ask who or what else goes by this name.
    Names(&'static str, String),
    /// Nothing but to look again: something ran out.
    Look,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Effect {
    Open(String),
    Copy(String),
    Bell,
    /// Start the sidecar again.
    Restart,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OverlayKind {
    Themes,
    Switcher,
    Help,
    /// A list of things to pick from, whatever they are.
    List,
    /// One line to write, and what is done with it.
    Prompt,
}

#[derive(Default)]
pub struct SignIn {
    /// A browser is open and somebody is signing in to it.
    pub open: bool,
    pub said: Vec<String>,
}

/// Somewhere the switcher can go.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Place {
    Row(usize),
    /// Somebody there is no conversation with yet.
    Person(String),
}

#[derive(Debug, Clone)]
pub struct Overlay {
    pub kind: OverlayKind,
    pub query: Draft,
    pub selected: usize,
    pub card: Card,
    /// Which card this is, so a late answer to another does not land in it.
    pub number: u64,
    /// The look to go back to when a preview is not kept.
    before: Look,
}
