//! The UI's state. One struct, owned by the event loop, borrowed by the painter.

use oblak_protocol::SessionState;
use oblak_store::Message;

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
    ("esc", "back one level"),
    ("?", "this list"),
    ("/", "search the keymap; filter a channel"),
    ("alt+u", "mark unread from this message"),
    ("left / right", "close or open the section"),
    ("n / N", "next / previous match"),
    ("ctrl+,", "settings"),
    ("ctrl+shift+d", "diagnostics"),
    ("", "sidebar"),
    ("up / down / k / j", "move"),
    ("enter", "open the channel"),
    ("m", "mark this channel read"),
    ("alt+m", "mute or unmute this channel"),
    ("n / N", "next / previous unread row"),
    ("alt+down / alt+up", "the same, on the arrows"),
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
    ("r", "react: enter adds, backspace removes"),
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

/// One row of the activity view: a channel Slack reports as unread.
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
    pub real_name: String,
    pub title: String,
    pub email: String,
    pub timezone: String,
    pub status: String,
    pub is_bot: bool,
    pub deleted: bool,
}

/// One bookmark: what to call it and where it goes. A bookmark with no link still
/// lists, because the title is the only thing the user can act on.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Bookmark {
    pub title: String,
    pub link: String,
    pub kind: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RowKind {
    Channel,
    Private,
    Dm,
    GroupDm,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Presence {
    Active,
    Away,
    Dnd,
    Unknown,
}

#[derive(Debug, Clone)]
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

#[derive(Debug, Clone)]
pub struct Section {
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

/// What an edit was opened on. The row can be out of memory by the time its message is deleted: another
/// channel is open, or the thread is closed (review-log 706).
#[derive(Debug, Clone)]
struct EditOf {
    /// its place, as `edit_key` writes it.
    key: String,
    /// the thread the message is a reply in, or empty.
    root: String,
    /// the message's words when the edit was opened.
    text: String,
    /// the message was deleted since.
    gone: bool,
}

/// Words whose enter asked to join their channel first. They stay in the composer until the join is
/// answered, so nothing that goes wrong on the way can lose them (review-log 716).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Joining {
    /// the join's request id, once it is on its way.
    pub id: Option<u64>,
    /// the workspace and the channel, because he can be somewhere else when the answer comes.
    pub team: String,
    pub channel: String,
    /// where the words were typed, as `words_key` names it, and as the status line does.
    pub place: String,
    pub name: String,
    /// the words as they were when he pressed enter.
    pub text: String,
}

/// A reaction of our own that was told a moment ago. The second telling, by the command or by slack's
/// echo, follows within seconds (review-log 716). a page from before both can land after both, so the
/// second marks it and does not end it (review-log 725).
#[derive(Debug, Clone)]
struct OwnReaction {
    channel: String,
    ts: String,
    emoji: String,
    added: bool,
    /// told the second time too.
    echoed: bool,
    /// when it was told first.
    at: std::time::Instant,
}

pub struct App {
    /// The look this window is wearing: colours, scenery, icons, and whether anything moves.
    pub theme: crate::theme::Theme,
    /// Every value that is on its way somewhere, asked for by name.
    pub motion: crate::motion::Motion,
    /// Whether a theme may turn motion on at all. Off until the loop says so, so a theme picked
    /// by a `--keys` dump or a test leaves the frame as still as it found it.
    pub may_move: bool,
    /// The look's scenery: where the pond, the koi and the rest of it are.
    pub(crate) world: std::cell::RefCell<crate::scenery::World>,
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
    /// The request the older page is the answer to, and the ts it was asked to end before. Between its
    /// first row and that ts nothing is missing from it (review-log 716).
    pub history_before: Option<(u64, String)>,
    /// The request a thread was asked for with, its channel and its root. A refusal names none of them,
    /// and one that says there is no such thread is all that will be heard of it (review-log 717).
    pub thread_request: Option<(u64, String, String)>,
    pub draft: String,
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
    /// The status as the loop's clock last found it, and when it started to count from. `status` is
    /// written in a couple of hundred places, so its age is taken from outside (review-log 713).
    status_seen: Option<(String, std::time::Instant)>,
    /// Where the sends went that nobody answered for, by name, because the connection died under them.
    /// Apart from `status`, because the lines about the restart would take its place within a second
    /// (review-log 713).
    lost: Vec<String>,
    /// Since when `lost` has been readable on a live connection, and whether a key has come since.
    lost_at: Option<std::time::Instant>,
    pub(crate) lost_read: bool,
    pub thread_open: bool,
    /// The thread on screen: its root ts, its replies as the sidecar sent them, and
    /// who is in it. A thread is a page of its own, not a filter over the list.
    pub thread_root: Option<String>,
    /// The channel the open thread lives in, kept so an older page can be asked for from the pane's
    /// own keys (review-log 504). A reply is sent here and not to whatever channel is open, so it is
    /// set with `thread_root` and cleared with it (review-log 693).
    pub thread_channel: Option<String>,
    /// Whether the thread on screen is followed, as the sidecar last said. A followed thread's
    /// replies reach Activity; the header says which it is.
    pub thread_following: bool,
    pub thread_messages: Vec<Message>,
    /// The reply the thread pane's cursor is on, which is a position in `thread_messages` and
    /// nothing to do with `msg_cursor`: walking a thread must not move the message selection
    /// underneath it (review-log 486).
    pub thread_cursor: usize,
    /// the first line drawn of the message under that cursor, when it is taller than the pane, and how
    /// many lines are still below. the draw sets both, because only it knows how the words wrapped.
    pub thread_line: std::cell::Cell<usize>,
    pub thread_below: std::cell::Cell<usize>,
    /// the cursor came up from below, so the next draw starts that message at its last lines. a flag and
    /// not a line number, because only the draw knows how many lines there are (review-log 704).
    pub thread_end: std::cell::Cell<bool>,
    /// Replies that landed in the open thread while the pane was not at its end. 10.4 puts them on
    /// a line above the composer with `Enter` jumping to them, so a reply cannot move the window
    /// under someone reading the top of a long thread (review-log 499).
    pub new_replies: usize,
    /// The cursor for the next page of replies, when the sidecar says there is one, and whether the
    /// page on its way is an older one. 10.4: "replies page upward like the main list", and the
    /// reply's `next_cursor` was being dropped on the floor (review-log 504).
    pub thread_next: Option<String>,
    pub thread_paging: bool,
    /// The request that older page was asked for with. A refusal carries nothing else that says it is
    /// about this one (review-log 718).
    pub thread_older: Option<u64>,
    /// Replies that landed in the open thread while its page was on its way. The page replaces the
    /// rows, and it may have been asked for before one of them existed (review-log 720).
    pub thread_arrived: Vec<oblak_store::Message>,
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
    /// channel is a reply nobody is waiting for any more (review-log 676). While a dm is being asked
    /// for it is the person's id, because the channel is not known until slack answers (699).
    pub opening: Option<String>,
    /// The channel of a dm slack has just named. The loop asks for its page, which is what opens it
    /// (review-log 699).
    pub open_wanted: Option<String>,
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
    /// Ids to display names, as the `people` reply brings them. A row shows the name
    /// when it has one and the id otherwise, because an id is ugly but a wrong name is
    /// worse.
    pub names: Vec<(String, String)>,
    /// Set when a message carries an author nobody has resolved yet; the loop turns it
    /// into one `people` request for the page.
    pub names_wanted: bool,
    /// Half-written messages per channel, so switching away and back does not throw
    /// away what was typed. In memory only: nothing writes these to disk yet. The channel is
    /// under its workspace, as `ws_key` writes it, because two workspaces can share a channel id.
    pub drafts: Vec<(String, String)>,
    /// Words that could not be delivered and whose place has other words now, oldest first, keyed as
    /// `drafts` is. They come back one at a time, each into an empty composer, and are never joined onto
    /// other words, because one enter would send both (review-log 707).
    unsent: Vec<(String, String)>,
    /// The words `give_back` last put in the composer. Until he changes them they are not a draft for
    /// Slack to keep.
    given: Option<String>,
    /// Slack's own cloud drafts: id, channel id and text. Restored into an empty
    /// composer when a channel opens, and left on Slack until something deletes them.
    pub cloud_drafts: Vec<(String, String, String)>,
    /// The ids of the cloud drafts that are replies in a thread. The drafts list shows them, and the
    /// channel's composer must not take one: sent from there it goes to everybody (review-log 698).
    pub cloud_replies: Vec<String>,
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
    /// The channel that message is in, set and cleared with `editing`. The open channel is not always
    /// the one: a reply can be edited from the pane of a thread in another (review-log 698).
    pub editing_channel: Option<String>,
    /// The edits whose words are still somewhere: open, kept in `drafts`, or sent and not answered.
    edits: Vec<EditOf>,
    /// The words that wait for a join, and the ones whose join has worked, for the loop to send.
    pub joining: Vec<Joining>,
    pub join_sends: Vec<Joining>,
    /// Our own reactions that were told within `ECHO_WAIT`.
    reacted: Vec<OwnReaction>,
    /// The workspaces this connection has sent an event of, which every one of them does when it is
    /// connected. What an answer that names none can be about depends on them (review-log 719).
    pub(crate) teams: Vec<String>,
    /// The workspace signed out of while it was the open one. A sidecar that starts again must not be
    /// asked to connect to it before the stored list has said which are left (review-log 707).
    pub signed_out: Option<String>,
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
    /// The sends waiting for an answer, each as its request id and its text. 474: a send the sidecar
    /// accepted and Slack then refused is a reply, and the words were gone with the draft; the id
    /// is what ties the refusal to the message it is about. The last part is the place the words were
    /// for, as `words_key` names it, so a refusal can put them back there (review-log 698). A list,
    /// because an edit sent right after a message must not forget the message (699).
    pub send_wait: Vec<(u64, String, Option<String>)>,
    /// The sign-out row has been pressed once and is waiting for the second press.
    pub sign_out_armed: bool,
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
    /// The channel that message is in, set with `react_ts` (review-log 698).
    pub react_channel: Option<String>,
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
}

/// The entries of one directory, folders first with a trailing separator, then files,
/// each sorted. Reading a directory that will not open gives nothing rather than an
/// error the picker cannot show.
/// The reactions the picker offers: the name Slack takes on the wire, and the glyph
/// drawn for it. Names, not glyphs, because `reactions.add` wants `thumbsup`, and a
/// glyph sent as the name is a rejection the user would never see. This is the picker's first
/// page; the rest are `emoji.rs`'s and come up when something is typed (review-log 689).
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

/// The glyph for an emoji's name. The crate is asked first, and the table answers for what it does
/// not know. None is a workspace's own emoji, or no emoji.
pub fn emoji_by_name(name: &str) -> Option<&'static str> {
    crate::emoji::glyph(name).or_else(|| EMOJI.iter().find(|(n, _)| *n == name).map(|(_, g)| *g))
}

/// The other way: the name Slack takes for a glyph, the crate first and then the table.
pub fn emoji_by_glyph(glyph: &str) -> Option<String> {
    crate::emoji::name(glyph).or_else(|| {
        EMOJI
            .iter()
            .find(|(_, g)| *g == glyph)
            .map(|(n, _)| (*n).to_string())
    })
}

/// How many emoji a search adds to the grid: three rows of it. The grid does not scroll, and one
/// letter fits hundreds of names, so the cursor would walk off the box (review-log 689).
const EMOJI_FOUND: usize = 12;

/// How many emoji sit on one row of the picker.
pub const EMOJI_COLS: usize = 4;
/// The glyph a workspace's own emoji carry in the picker, beside their `:name:` (ui-spec 10.6).
pub const CUSTOM_EMOJI_GLYPH: &str = "⌗";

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
    /// messages, the thread and the cursor. The store of settings and the people directory
    /// stay, because they are the person's, not the workspace's. The kept drafts stay too, each
    /// under its own workspace.
    pub fn leave_workspace(&mut self) {
        // first, while the channel and the team the words were typed in are still the open ones.
        // no channel is open after this, so there is no draft to put in their place (review-log 695).
        self.change_channel(None);
        self.sections.clear();
        self.rows.clear();
        self.order.clear();
        self.cursor = 0;
        self.set_messages(Vec::new());
        self.msg_cursor = 0;
        // an open asked for in the workspace being left is nobody's now. no reply has an empty id, so
        // until something is opened here a late one cannot put the other workspace's channel on
        // screen, where a send would carry this one's team (review-log 698).
        self.opening = Some(String::new());
        // two workspaces can share a channel id, so what is known about a page or a reaction in this one
        // must not be read in the next (review-log 716).
        self.history_before = None;
        self.thread_request = None;
        self.reacted.clear();
        // the user's own id is the old workspace's until the new one's connect answers. with none,
        // nothing counts as ours, which is the safe way to be wrong, and no row is left on screen to
        // be drawn as somebody else's meanwhile (review-log 707).
        self.self_id.clear();
        // an upload still moving ends with an event from the workspace being left, and those are
        // dropped from here on: its line would stay, and esc would cancel it (review-log 705).
        self.upload_name = None;
        self.upload_percent = 0;
        self.upload_id.clear();
        // the same for a save: its percent would stand still until the file is whole (review-log 706).
        self.save_name = None;
        self.save_percent = None;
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
        self.names.clear();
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
                value: crate::palette::theme_name().to_string(),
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

/// How big a preview is, in cells. Fixed rather than following the pane: a picture that
/// resizes with the window is a decode per resize, and the cache exists to avoid exactly
/// that.
/// How many messages a page of history holds. A first page shorter than this is the whole
/// channel, which is the answer `reached_start` gives without spending a request on it.
pub const HISTORY_PAGE: usize = 50;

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
            history_before: None,
            thread_request: None,
            draft: String::new(),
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
            status_seen: None,
            lost: Vec::new(),
            lost_at: None,
            lost_read: false,
            thread_open: false,
            thread_root: None,
            thread_channel: None,
            thread_following: false,
            thread_messages: Vec::new(),
            thread_cursor: 0,
            thread_line: std::cell::Cell::new(0),
            thread_below: std::cell::Cell::new(0),
            thread_end: std::cell::Cell::new(false),
            new_replies: 0,
            thread_next: None,
            thread_paging: false,
            thread_older: None,
            thread_arrived: Vec::new(),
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
            theme: crate::theme::Theme::default(),
            motion: crate::motion::Motion::default(),
            may_move: false,
            world: std::cell::RefCell::default(),
            ws_cursor: 0,
            thumbs: Vec::new(),
            thumb_asks: Vec::new(),
            head_pins: -1,
            head_bookmarks: -1,
            head_members: -1,
            head_topic: String::new(),
            switching: false,
            opening: None,
            open_wanted: None,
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
            names: Vec::new(),
            names_wanted: false,
            drafts: Vec::new(),
            unsent: Vec::new(),
            given: None,
            cloud_drafts: Vec::new(),
            cloud_replies: Vec::new(),
            drafts_wanted: false,
            draft_dirty: false,
            composer_focus: true,
            pin_cursor: 0,
            editing: None,
            editing_channel: None,
            edits: Vec::new(),
            joining: Vec::new(),
            join_sends: Vec::new(),
            reacted: Vec::new(),
            teams: Vec::new(),
            signed_out: None,
            deleting: None,
            me: None,
            typing_at: None,
            toast: None,
            toast_at: None,
            toast_jump: None,
            sign_out_armed: false,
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
            react_channel: None,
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
            send_wait: Vec::new(),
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
        self.order.clear();
        for s in &self.sections {
            if s.collapsed || self.is_section_collapsed(&s.name) {
                continue;
            }
            self.order.extend(s.rows.iter().copied());
        }
        if self.cursor >= self.order.len() {
            self.cursor = self.order.len().saturating_sub(1);
        }
    }

    pub fn current_row(&self) -> Option<&Row> {
        self.order.get(self.cursor).and_then(|i| self.rows.get(*i))
    }

    /// Close the thread pane and forget which thread it was. One body for `t`, a change of channel
    /// and a change of workspace, so none of them can leave a root behind for the next send to pick
    /// up (review-log 693).
    pub fn close_thread(&mut self) {
        // a half-written reply stays with its thread: left in the composer it would be a message to the
        // whole channel (review-log 698).
        self.move_words(|app| {
            app.thread_root = None;
            app.thread_channel = None;
        });
        self.thread_open = false;
        // a page still on its way was asked for by the pane that just closed: landing now would open
        // it again, over a channel it does not belong to.
        self.thread_asked = None;
        self.thread_next = None;
        self.thread_paging = false;
        self.thread_older = None;
        self.thread_arrived.clear();
        self.thread_messages.clear();
        self.thread_participants.clear();
        self.thread_to(0);
        // The count belonged to that opening of the pane: a new thread starts with nothing waiting
        // (review-log 500).
        self.new_replies = 0;
        // Closing the pane cannot leave the keys in it: a pane that is not on screen must not be
        // the thing the next keystroke goes to.
        if self.focus == Focus::Thread {
            self.focus = Focus::Main;
        }
    }

    /// put the thread's cursor on a message, at its first line.
    pub fn thread_to(&mut self, idx: usize) {
        self.thread_cursor = idx;
        self.thread_line.set(0);
        self.thread_below.set(0);
        self.thread_end.set(false);
    }

    pub fn open(&mut self, row_index: usize) {
        // opening the channel already on screen is not a change, and keeps its thread.
        if self.open_channel != Some(row_index) {
            self.change_channel(Some(row_index));
        }
        self.focus = Focus::Main;
        self.msg_cursor = self.messages().len().saturating_sub(1);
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

    /// Leave the open channel for another, or for none. One body for a change of channel and a change
    /// of workspace: an unfinished edit and a half-written reply are put away first, each with its own
    /// words, and then the channel's own draft.
    pub(crate) fn change_channel(&mut self, to: Option<usize>) {
        self.end_edit();
        self.close_thread();
        self.move_words(|app| app.open_channel = to);
    }

    /// Where the composer's words are going, as `drafts` is keyed: the channel, `<channel>/<root>` for
    /// a reply, or `<channel>/edit/<ts>` for an edit. The order is the one enter decides in. `None`
    /// when there is nowhere they would go (review-log 698).
    pub fn words_key(&self) -> Option<String> {
        match (self.editing.as_deref(), self.thread_root.as_deref()) {
            (Some(ts), _) => Some(self.edit_key(self.editing_channel.as_deref()?, ts)),
            (None, Some(root)) => Some(self.reply_key(self.thread_channel.as_deref()?, root)),
            (None, None) => Some(self.open_channel_id())
                .filter(|id| !id.is_empty())
                .map(|id| self.ws_key(&id)),
        }
    }

    /// The place of a reply's words. Named on its own because `Alt+Enter` sends one with the thread
    /// closed, when the composer points at the channel (review-log 699).
    pub fn reply_key(&self, channel: &str, root: &str) -> String {
        self.ws_key(&format!("{}/{}", channel, root))
    }

    /// The place of an edit's words. An edit has ended by the time it is sent, so the composer no
    /// longer points there either (review-log 699).
    pub fn edit_key(&self, channel: &str, ts: &str) -> String {
        self.ws_key(&format!("{}/edit/{}", channel, ts))
    }

    /// Change where the composer points. The words in it stay with the place they were typed for, and
    /// the new place's own come back: a channel's (review-log 694), a thread's or an edit's (698).
    pub(crate) fn move_words(&mut self, change: impl FnOnce(&mut App)) {
        let from = self.words_key();
        self.stash_words();
        change(self);
        if self.words_key() == from {
            return;
        }
        // words typed with nothing open belong to no channel yet, and stay where they are.
        if from.is_some() || self.draft.is_empty() {
            let kept = self.kept_words();
            self.draft_set(kept);
            // the change was to the other place's draft. left set, the loop would delete this
            // channel's cloud draft because the composer is empty.
            self.draft_dirty = false;
        }
    }

    /// Put a message of ours in the composer to be edited. The channel is the message's own, because a
    /// thread in the pane can be in another one, and words left from an unfinished edit of the same
    /// message come back instead of its text (review-log 698).
    pub(crate) fn begin_edit(&mut self, m: &Message) {
        self.move_words(|app| {
            app.editing = Some(m.ts.clone());
            app.editing_channel = Some(m.channel_id.clone());
        });
        let key = self.edit_key(&m.channel_id, &m.ts);
        // words of an earlier edit of it that Slack refused come before the message's own: the composer
        // is left empty for `give_back` (review-log 707).
        let waits = self.waiting_at(&key) > 0;
        let (kept, sent, unsent) = (&self.drafts, &self.send_wait, &self.unsent);
        // one that was saved or emptied has no words left to find a place for.
        self.edits.retain(|e| {
            e.key != key
                && (kept.iter().chain(unsent).any(|(k, _)| *k == e.key)
                    || sent.iter().any(|(_, _, p)| p.as_ref() == Some(&e.key)))
        });
        self.edits.push(EditOf {
            key,
            root: m.thread_ts.clone().unwrap_or_default(),
            text: m.text.clone(),
            gone: false,
        });
        if self.draft.is_empty() && !waits {
            self.draft_set(m.text.clone());
        }
        self.composer_focus = true;
    }

    /// Stop editing and put back what the composer held before. The words of the edit are kept with
    /// the message; a caller that is done with them empties the composer first.
    pub(crate) fn end_edit(&mut self) {
        self.move_words(|app| {
            app.editing = None;
            app.editing_channel = None;
        });
    }

    /// A message by its channel and ts, from that channel's rows or the thread pane's.
    fn row_at(&self, channel: &str, ts: &str) -> Option<&Message> {
        let rows = self.store.channel(channel).map(|w| w.rows());
        rows.unwrap_or(&[])
            .iter()
            .chain(self.thread_messages.iter())
            .find(|m| m.channel_id == channel && m.ts == ts)
    }

    /// The message of the edit at this place was deleted. One open on it closes, because enter would send
    /// an edit of nothing, and one put away gives up the words it had kept. Words he had not changed are
    /// the message's own and go with it (review-log 705, 706).
    pub(crate) fn edit_lost(&mut self, edit: &str) {
        let mut text = None;
        if let Some(e) = self.edits.iter_mut().find(|e| e.key == edit) {
            // one that was sent has no words here, and a refusal still on its way asks this.
            e.gone = true;
            text = Some(e.text.clone());
        }
        let open = self.words_key().as_deref() == Some(edit);
        let mut words = if open {
            self.draft.clone()
        } else {
            self.words_at(edit)
        };
        if text.as_ref() == Some(&words) {
            words.clear();
        }
        // refused ones waiting for the same edit are as much out of reach as its kept ones.
        let mut lost = vec![words];
        self.unsent.retain(|(key, text)| {
            if key == edit {
                lost.push(text.clone());
            }
            key != edit
        });
        if open {
            self.draft_set("");
            self.end_edit();
            for words in &lost {
                self.rehome_edit(edit, words, "the message was deleted");
            }
            return;
        }
        self.keep_words(edit.to_string(), String::new());
        // most deletes are of messages he was not editing, and say nothing.
        if lost.iter().all(|words| words.trim().is_empty()) {
            return;
        }
        let why = if edit.starts_with(&self.ws_key("")) {
            "a message you were editing was deleted"
        } else {
            "a message you were editing in another workspace was deleted"
        };
        for words in &lost {
            self.rehome_edit(edit, words, why);
        }
    }

    /// How old a message has to be, in seconds, before a page that ends before it says it is gone. One
    /// sent while the page was on its way is not on it either, and a request is given up after thirty.
    const SETTLED: f64 = 60.0;

    /// Where a page that nothing comes after ends: the time before which a message has to be on it.
    pub(crate) fn settled() -> f64 {
        chrono::Local::now().timestamp() as f64 - Self::SETTLED
    }

    /// A page has come, and an edit of a message it should hold and does not has lost its message: Slack
    /// does not send a delete again that was made while nothing was listening. `root` is the thread the
    /// page is of, or empty for a channel's own, which has no replies on it (review-log 714).
    ///
    /// `start` says that nothing is older than the page, and `until` is the time before which nothing
    /// newer is missing from it. Without them it speaks only for what lies between its own first and last
    /// rows, so a message older than all of them, or alone, was never found to be gone (review-log 716).
    pub(crate) fn edits_gone_from(
        &mut self,
        channel: &str,
        root: &str,
        page: &[Message],
        start: bool,
        until: Option<f64>,
    ) {
        // the root heads every page of its thread, however far down the replies on it start.
        let rows: Vec<&Message> = page.iter().filter(|m| m.ts != root).collect();
        // a page with no rows has its first after everything and its last before everything.
        let first = if start {
            f64::NEG_INFINITY
        } else {
            rows.iter()
                .map(|m| m.order_key())
                .fold(f64::INFINITY, f64::min)
        };
        let last = rows
            .iter()
            .map(|m| m.order_key())
            .fold(f64::NEG_INFINITY, f64::max);
        let place = self.edit_key(channel, "");
        let lost: Vec<String> = self
            .edits
            .iter()
            .filter(|e| {
                let Some(ts) = e.key.strip_prefix(place.as_str()) else {
                    return false;
                };
                let Ok(at) = ts.parse::<f64>() else {
                    return false;
                };
                // a thread's root names itself, and it is on the channel's page.
                let home = if e.root == ts { "" } else { e.root.as_str() };
                !e.gone
                    && home == root
                    && at >= first
                    && (at <= last || until.is_some_and(|until| at < until))
                    && !rows.iter().any(|m| m.ts == ts && !m.is_deleted)
            })
            .map(|e| e.key.clone())
            .collect();
        for edit in lost {
            self.edit_lost(&edit);
        }
    }

    /// Slack has no such thread, so every edit of a message in it has lost its message. The words go to
    /// the channel: the thread's own composer went with it, and nothing opens it again (review-log 717).
    pub(crate) fn thread_gone(&mut self, channel: &str, root: &str) {
        let place = self.edit_key(channel, "");
        let mut lost = Vec::new();
        for e in self.edits.iter_mut() {
            if !e.gone && !root.is_empty() && e.root == root && e.key.starts_with(&place) {
                e.root.clear();
                lost.push(e.key.clone());
            }
        }
        for edit in lost {
            self.edit_lost(&edit);
        }
    }

    /// Whether the message of the edit at this place is known to be deleted.
    fn edit_is_gone(&self, edit: &str) -> bool {
        if self.edits.iter().any(|e| e.key == edit && e.gone) {
            return true;
        }
        edit.strip_prefix(&self.ws_key(""))
            .and_then(|key| key.split_once("/edit/"))
            .and_then(|(channel, ts)| self.row_at(channel, ts))
            .is_some_and(|m| m.is_deleted)
    }

    /// Give the words of an edit a place once its message is gone. `e` does not open a deleted message,
    /// so kept with it they could not be reached: they go to the composer the message came from, its
    /// thread's or its channel's, and the line says which (review-log 705), or that they wait there
    /// because it has other words (707). The place is read off the edit's own, because it can be another
    /// workspace's (706).
    fn rehome_edit(&mut self, edit: &str, words: &str, why: &str) {
        self.status = why.to_string();
        if words.trim().is_empty() {
            return;
        }
        let Some((home, ts)) = edit.split_once("/edit/") else {
            return;
        };
        let channel = home.rsplit('/').next().unwrap_or(home);
        let root = self
            .edits
            .iter()
            .find(|e| e.key == edit)
            .map(|e| e.root.clone())
            .or_else(|| self.row_at(channel, ts).and_then(|m| m.thread_ts.clone()))
            .filter(|root| !root.is_empty() && root != ts);
        let (key, whose) = match root {
            Some(root) => (format!("{}/{}", home, root), "thread"),
            None => (home.to_string(), "channel"),
        };
        let here = self.words_key().as_ref() == Some(&key);
        let held = if here {
            self.draft.clone()
        } else {
            self.words_at(&key)
        };
        // words already there are newer, the same rule as a refused send's.
        if !held.trim().is_empty() {
            return self.wait_words(key, words, why);
        }
        if here {
            self.draft_set(words);
            self.draft_dirty = false;
        } else {
            self.keep_words(key, words.to_string());
        }
        self.status = format!("{} · the words are in its {}'s composer", why, whose);
    }

    /// `⏎` with words in a channel he has not joined: they go once the join works. True when the join has
    /// to be asked for; a second enter while one is on its way only says which words are meant now
    /// (review-log 716).
    pub(crate) fn join_then_send(&mut self, channel: &str) -> bool {
        let Some(place) = self.words_key() else {
            return false;
        };
        let name = self.place_name(&place);
        let text = self.draft.clone();
        self.status = format!("joining {}, then sending", name);
        if let Some(j) = self.joining.iter_mut().find(|j| j.place == place) {
            j.text = text;
            return false;
        }
        self.joining.push(Joining {
            id: None,
            team: self.team_id.clone(),
            channel: channel.to_string(),
            place,
            name,
            text,
        });
        true
    }

    /// The join for a channel is on its way under this id, or never left and why. A join with no words
    /// behind it has nobody waiting here.
    pub fn join_asked(&mut self, channel: &str, sent: Result<u64, String>) {
        let team = self.team_id.clone();
        let at = self
            .joining
            .iter()
            .position(|j| j.id.is_none() && j.channel == channel && j.team == team);
        match (at, sent) {
            (Some(at), Ok(id)) => self.joining[at].id = Some(id),
            (Some(at), Err(why)) => {
                let j = self.joining.remove(at);
                self.join_refused(&j, &why);
            }
            (None, Ok(_)) => {}
            (None, Err(why)) => self.status = why,
        }
    }

    /// The words that waited for this answer, if any did.
    pub(crate) fn take_join(&mut self, id: u64) -> Option<Joining> {
        let at = self.joining.iter().position(|j| j.id == Some(id))?;
        Some(self.joining.remove(at))
    }

    /// Whether a place is the composer on screen, and the words that are there now.
    fn words_now(&self, place: &str) -> (bool, String) {
        if self.words_key().as_deref() == Some(place) {
            (true, self.draft.clone())
        } else {
            (false, self.words_at(place))
        }
    }

    /// The join did not work. The words never left their composer, so all there is to do is say so.
    pub(crate) fn join_refused(&mut self, j: &Joining, why: &str) {
        let (here, words) = self.words_now(&j.place);
        self.status = format!("could not join {}: {}", j.name, why);
        if !words.trim().is_empty() {
            self.status.push_str(if here {
                " · the words are still in the composer"
            } else {
                " · the words are kept where they were typed"
            });
        }
    }

    /// The join worked, so the words go, also when he has gone to another channel since. Words he has
    /// changed since are not the ones he pressed enter on, and may be half a sentence: they stay for
    /// another enter (review-log 716).
    pub(crate) fn join_landed(&mut self, j: Joining) {
        // the event says it first. the ui can fall behind and lose an event, and he is in all the same.
        if j.team == self.team_id {
            let row = self.rows.iter_mut().find(|r| r.id == j.channel);
            if let Some(row) = row.filter(|r| !r.member) {
                row.member = true;
                self.sidebar_wanted = true;
            }
        }
        let (here, words) = self.words_now(&j.place);
        self.status = format!("joined {}", j.name);
        if words != j.text {
            if !words.trim().is_empty() {
                self.status
                    .push_str(" · the words have changed, enter sends them");
            }
            return;
        }
        if here {
            self.draft_set("");
            // the loop's cue to delete the cloud draft they came from, as after any send.
            self.draft_dirty = true;
        }
        // a copy can be kept there while the composer still shows them, and would come back as a draft.
        self.keep_words(j.place.clone(), String::new());
        self.join_sends.push(j);
    }

    /// How long a reaction of ours waits to be told again, and how long a page is doubted for it. The
    /// echo takes a second or two; one made on another device is told only once, and must not be
    /// believed for the rest of the session.
    const ECHO_WAIT: std::time::Duration = std::time::Duration::from_secs(60);

    /// One of our own reactions was told, for the first time or the second.
    pub(crate) fn own_reaction(&mut self, channel: &str, ts: &str, emoji: &str, added: bool) {
        self.reacted.retain(|r| r.at.elapsed() < Self::ECHO_WAIT);
        let at = self
            .reacted
            .iter()
            .position(|r| r.channel == channel && r.ts == ts && r.emoji == emoji);
        let first = at
            .map(|at| self.reacted.remove(at))
            .filter(|r| r.added == added && !r.echoed);
        self.reacted.push(OwnReaction {
            channel: channel.to_string(),
            ts: ts.to_string(),
            emoji: emoji.to_string(),
            added,
            echoed: first.is_some(),
            at: first.map_or_else(std::time::Instant::now, |r| r.at),
        });
    }

    /// Slack cuts the list of who reacted, so a page can leave open whether one of them is us. When we
    /// have just been told, the page does not take that away: its count has ours in it already, and the
    /// echo still to come must not add it again (review-log 716).
    ///
    /// A list Slack did not cut says whether we are in its count. Where that is not what we were just
    /// told, the page is from before our reaction, and its count is put right by one (review-log 725).
    /// This cannot be done for a cut list: one that leaves us out may still have us in its count.
    ///
    /// An emoji that is not on the message at all is a stronger sign than a count that disagrees. A
    /// count can be off for somebody else's reaction, and a cut list can have ours without naming us,
    /// but a page from after ours has the emoji with at least one on it. So one we were just told we
    /// added, and that is not there, was the first of its emoji, and is put there (review-log 726).
    pub(crate) fn settle_reactions(&self, page: &mut [Message]) {
        for m in page.iter_mut() {
            let mut emptied = false;
            for r in m.reactions.iter_mut().filter(|r| r.maybe_mine || !r.cut) {
                let told = self.reacted.iter().find(|t| {
                    t.channel == m.channel_id
                        && t.ts == m.ts
                        && t.emoji == r.name
                        && t.at.elapsed() < Self::ECHO_WAIT
                });
                let Some(told) = told else { continue };
                if r.maybe_mine {
                    // once the echo has come nothing is left that could count twice, so whether it is
                    // ours stays open, as the page has it.
                    if !told.echoed {
                        r.mine = told.added;
                        r.maybe_mine = false;
                    }
                } else if r.mine != told.added {
                    // the mark goes with the count, so a second look at the same rows changes nothing.
                    r.mine = told.added;
                    r.count = if told.added {
                        r.count.saturating_add(1)
                    } else {
                        r.count.saturating_sub(1)
                    };
                    emptied |= r.count == 0;
                }
            }
            // the row never shows a reaction nobody has, as when the event takes the last one off.
            if emptied {
                m.reactions.retain(|r| r.count > 0);
            }
            for (i, told) in self.reacted.iter().enumerate() {
                if !told.added
                    || told.channel != m.channel_id
                    || told.ts != m.ts
                    || told.at.elapsed() >= Self::ECHO_WAIT
                {
                    continue;
                }
                // one emoji can have two names: the picker sends `thumbsup`, and slack can answer with
                // `+1`. by name alone ours would be put beside itself on a page that has it.
                let glyph = emoji_by_name(&told.emoji);
                let same = |name: &str| {
                    name == told.emoji || (glyph.is_some() && emoji_by_name(name) == glyph)
                };
                // what was told last about an emoji is what counts, under either name.
                let told_later = self.reacted[i + 1..]
                    .iter()
                    .any(|t| t.channel == told.channel && t.ts == told.ts && same(&t.emoji));
                // once it is there it is found here, so a second look adds nothing.
                if told_later || m.reactions.iter().any(|r| same(&r.name)) {
                    continue;
                }
                m.reactions.push(oblak_store::Reaction {
                    name: told.emoji.clone(),
                    count: 1,
                    mine: true,
                    maybe_mine: false,
                    cut: false,
                });
            }
        }
    }

    /// Keep the composer's text for a channel, or forget it when the composer is
    /// empty: an empty draft is the absence of a draft, not a draft of nothing.
    pub fn stash_draft(&mut self, channel_id: &str) {
        if channel_id.is_empty() {
            return;
        }
        let key = self.ws_key(channel_id);
        let text = self.draft.clone();
        self.keep_words(key, text);
    }

    /// The same for the place the words are going, which is not always the channel.
    pub fn stash_words(&mut self) {
        if let Some(key) = self.words_key() {
            let text = self.draft.clone();
            self.keep_words(key, text);
        }
    }

    fn keep_words(&mut self, key: String, text: String) {
        self.drafts.retain(|(id, _)| *id != key);
        if !text.is_empty() {
            self.drafts.push((key, text));
        }
    }

    /// The text kept for a channel, or nothing.
    pub fn kept_draft(&self, channel_id: &str) -> String {
        self.words_at(&self.ws_key(channel_id))
    }

    /// The text kept for the place the composer points at, or nothing.
    pub fn kept_words(&self) -> String {
        self.words_key()
            .map(|key| self.words_at(&key))
            .unwrap_or_default()
    }

    fn words_at(&self, key: &str) -> String {
        self.drafts
            .iter()
            .find(|(id, _)| id == key)
            .map(|(_, text)| text.clone())
            .unwrap_or_default()
    }

    /// Keep words that could not be delivered apart from the ones their place has now, and say where they
    /// wait and how many do (review-log 707).
    fn wait_words(&mut self, key: String, text: &str, why: &str) {
        // the send that failed may be the one that made room for the words in the composer. it is not
        // sent, so its cloud draft is not deleted.
        if self.handed_back() && self.words_key().as_ref() == Some(&key) {
            self.draft_dirty = false;
        }
        let place = self.place_name(&key);
        self.unsent.push((key.clone(), text.to_string()));
        self.status = format!(
            "{} · {} unsent waiting in {}",
            why,
            self.waiting_at(&key),
            place
        );
    }

    /// How many undelivered messages wait for this place.
    fn waiting_at(&self, key: &str) -> usize {
        self.unsent.iter().filter(|(k, _)| k == key).count()
    }

    /// A place as the status line says it.
    fn place_name(&self, key: &str) -> String {
        // words typed with nothing open.
        if key.is_empty() {
            return "the composer".to_string();
        }
        // the names of another workspace's channels are not in memory.
        let here = self.ws_key("");
        let Some(place) = key.strip_prefix(here.as_str()) else {
            return "another workspace".to_string();
        };
        let (channel, part) = place.split_once('/').unwrap_or((place, ""));
        let name = match self.rows.iter().find(|r| r.id == channel) {
            Some(r) if matches!(r.kind, RowKind::Channel | RowKind::Private) => {
                format!("#{}", r.name)
            }
            Some(r) => r.name.clone(),
            None => channel.to_string(),
        };
        if part.is_empty() {
            name
        } else if part.starts_with("edit/") {
            format!("an edit in {}", name)
        } else {
            format!("a thread in {}", name)
        }
    }

    /// Whether the composer holds words `give_back` put there and he has not changed.
    fn handed_back(&self) -> bool {
        self.given.as_ref() == Some(&self.draft)
    }

    /// Put the oldest undelivered words of the place the composer points at back in it, when it is empty,
    /// and say so. Asked after every key and every line, so no way of emptying it has to remember to
    /// (review-log 707). `draft_dirty` is left alone: it can be the sent message's, whose cloud draft is
    /// still to be deleted. True when words came back.
    pub(crate) fn give_back(&mut self) -> bool {
        if !self.handed_back() {
            self.given = None;
        }
        if !self.draft.trim().is_empty() {
            return false;
        }
        let key = self.words_key().unwrap_or_default();
        let Some(at) = self.unsent.iter().position(|(k, _)| *k == key) else {
            return false;
        };
        let (_, text) = self.unsent.remove(at);
        self.draft_set(text.clone());
        self.given = Some(text);
        self.status = "words that were not sent are back in the composer".to_string();
        let left = self.waiting_at(&key);
        if left > 0 {
            let more = format!(" · {} more waiting in {}", left, self.place_name(&key));
            self.status.push_str(&more);
        }
        true
    }

    /// Whether the composer holds a message to the channel, and not a reply or an edit. Only that is
    /// the channel's draft on Slack.
    pub fn words_are_the_channels(&self) -> bool {
        self.editing.is_none() && self.thread_root.is_none()
    }

    /// What to write back as a cloud draft: the open channel and the composer's text,
    /// when the composer has changed and has something in it.
    pub fn draft_to_save(&self) -> Option<(String, String)> {
        if !self.words_are_the_channels() {
            return None;
        }
        // words that came back by themselves are not something he typed here (review-log 707).
        if !self.draft_dirty || self.draft.trim().is_empty() || self.handed_back() {
            return None;
        }
        let channel = self
            .open_channel
            .and_then(|i| self.rows.get(i).map(|r| r.id.clone()))?;
        Some((channel, self.draft.clone()))
    }

    /// The cloud draft to delete: the open channel's own, once the composer is empty
    /// again, because a draft that became a message should not outlive it.
    pub fn draft_to_delete(&self) -> Option<String> {
        if !self.words_are_the_channels() {
            return None;
        }
        // the composer was emptied even when unsent words have taken the place since: the draft that
        // was sent is deleted all the same (review-log 707).
        if !self.draft_dirty || !(self.draft.trim().is_empty() || self.handed_back()) {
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
            .find(|(id, ch, text)| {
                ch == channel_id && !text.is_empty() && !self.cloud_replies.contains(id)
            })
            .map(|(id, _, text)| (id.clone(), text.clone()))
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
    pub fn name_of(&self, user_id: &str) -> String {
        self.names
            .iter()
            .find(|(id, _)| id == user_id)
            .map(|(_, name)| name.clone())
            .filter(|n| !n.is_empty())
            .unwrap_or_else(|| user_id.to_string())
    }

    /// Give a dm drawn by its id the name of its person, once one is known (review-log 706).
    pub(crate) fn name_dms(&mut self) {
        for row in self.rows.iter_mut().filter(|r| r.name == r.id) {
            let known = self
                .names
                .iter()
                .chain(&self.directory)
                // somebody the directory cannot name is in it under their id.
                .find(|(id, name)| *id == row.user && !name.is_empty() && name != id);
            if let Some((_, name)) = known {
                row.name = name.clone();
            }
        }
    }

    /// The people this client can name, filtered by the search query: the directory the `people`
    /// reply already brought. Slack has no `search.people`, so this is the whole of what a people
    /// answer can be, and the pane says so rather than implying a server search (10.8, review-log
    /// 569).
    pub fn people_hits(&self) -> Vec<(String, String)> {
        let q = self.search_query.trim().to_lowercase();
        let mut out: Vec<(String, String)> = Vec::new();
        for (id, name) in &self.names {
            if name.is_empty() || id.is_empty() {
                continue;
            }
            let lower = name.to_lowercase();
            if q.is_empty() || lower.contains(&q) || subsequence(&lower, &q) {
                out.push((id.clone(), name.clone()));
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

    /// The author ids in the open page and the open thread that no people reply has named yet, in
    /// page order and without repeats. The thread's are here because somebody who only replied in it
    /// can be on no row of the page, and the person of an open dm that is drawn by its id because they
    /// may have written nothing (review-log 706).
    pub fn unnamed(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        let rows = self.messages().iter().chain(&self.thread_messages);
        let dm = self.open_row().filter(|r| r.name == r.id);
        for id in rows
            .filter_map(|m| m.user_id.as_deref())
            .chain(dm.map(|r| r.user.as_str()))
        {
            if id.is_empty() {
                continue;
            }
            if self.names.iter().any(|(known, _)| known == id) {
                continue;
            }
            if !out.iter().any(|seen| seen == id) {
                out.push(id.to_string());
            }
        }
        out
    }

    /// Put on a theme by name: a look with its colours, its scenery and its motion, or one of the
    /// two built-in palettes. Start-up, `--theme` and the settings row all come through here, so a
    /// look chosen in the app is the same look it is at start-up. A name nobody knows is dark,
    /// which is `set_theme`'s own rule for a settings file edited by hand.
    pub fn wear(&mut self, name: &str) {
        // these two are about the terminal and not the look, so a new look must not lose them.
        let (fill, coarse) = (self.theme.fill, self.theme.coarse);
        match crate::looks::Look::named(name) {
            Some(look) => {
                self.theme = crate::theme::Theme::of(look);
                crate::palette::wear(&self.theme);
            }
            None => {
                self.theme = crate::theme::Theme::default();
                crate::palette::set_theme(name);
            }
        }
        self.theme.fill = fill;
        self.theme.coarse = coarse;
        self.motion.set(self.may_move && self.theme.motion);
        self.place_scene(0);
    }

    /// Put the scenery's first inhabitants where a number says, so the same number is the
    /// same picture twice and a frame can be taken of it.
    pub fn place_scene(&mut self, lot: usize) {
        self.world.replace(crate::scenery::World::begin(lot));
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
        // The first page keeps its own names, so what the search finds again is left out.
        let shown: Vec<&'static str> = rows
            .iter()
            .filter_map(|(name, _)| emoji_by_name(name))
            .collect();
        for (name, glyph) in crate::emoji::search(&q, EMOJI_FOUND) {
            if !shown.contains(&glyph) {
                rows.push((name, glyph.to_string()));
            }
        }
        // Enter takes the first row, so the closest name goes there.
        rows.sort_by_key(|(name, _)| {
            crate::emoji::rank(&q, &name.trim_matches(':').to_lowercase())
        });
        rows
    }

    /// The glyph in the session's tone, or nothing when it takes none. The grid spells a
    /// workspace's own emoji `:name:`, and those take no tone even when a built-in has the name.
    fn emoji_toned(&self, name: &str) -> Option<&'static str> {
        if name.starts_with(':') {
            return None;
        }
        crate::emoji::toned(name, self.emoji_tone)
    }

    /// The glyph to draw for an emoji, with the session's skin tone on the ones that take one. The
    /// crate has each toned glyph whole, because the modifier does not always go at the end
    /// (ui-spec 10.6, review-log 428, 689).
    pub fn emoji_glyph(&self, name: &str, glyph: &str) -> String {
        self.emoji_toned(name).unwrap_or(glyph).to_string()
    }

    /// The shortcode a pick writes into the draft: Slack spells a tone as a second shortcode,
    /// `:thumbsup::skin-tone-3:`, rather than as one name with the tone in it.
    pub fn emoji_shortcode(&self, name: &str) -> String {
        format!(":{}:", self.emoji_reaction(name))
    }

    /// The reaction name the sidecar takes for an emoji: the same two-shortcode shape without the
    /// colons, which is how Slack names a toned reaction. A glyph is turned into its name first,
    /// because Slack refuses a glyph.
    pub fn emoji_reaction(&self, name: &str) -> String {
        let named = emoji_by_glyph(name);
        let name = named.as_deref().unwrap_or(name);
        let bare = name.trim_matches(':');
        if self.emoji_toned(name).is_none() {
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
        let key = self.ws_key(channel_id);
        self.drafts.iter().any(|(id, _)| *id == key)
    }

    pub fn draft_rows(&self) -> Vec<DraftRow> {
        let mut rows: Vec<DraftRow> = self
            .cloud_drafts
            .iter()
            .map(|(_, channel, text)| DraftRow {
                channel: channel.clone(),
                text: text.clone(),
                local: false,
            })
            .collect();
        let here = self.ws_key("");
        for (key, text) in &self.drafts {
            // another workspace's drafts are kept too, and enter on one here could not open it.
            let Some(channel) = key.strip_prefix(&here) else {
                continue;
            };
            // a reply's or an edit's words: enter opens a channel, and they are not that channel's draft.
            if channel.contains('/') {
                continue;
            }
            if text.trim().is_empty() || rows.iter().any(|r| r.channel == channel) {
                continue;
            }
            rows.push(DraftRow {
                channel: channel.to_string(),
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
        self.store.channel_mut(&m.channel_id).insert(m);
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
        if self.caret.is_some() {
            self.caret = Some(p + text.len());
        }
    }

    /// One character, the common case, without a `&str` for every keypress.
    pub fn draft_insert_char(&mut self, c: char) {
        self.draft_delete_selection();
        let p = self.caret_pos();
        self.draft.insert(p, c);
        if self.caret.is_some() {
            self.caret = Some(p + c.len_utf8());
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
        self.draft = text.into();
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
        if self.rows.is_empty() {
            return;
        }
        // 464: a muted channel is not where `n` takes you. 453 gave the client a mute of
        // its own and this walk was written before it, so `n` kept landing on the one
        // channel a person had said not to interrupt them about.
        let calls =
            |r: &Row| (r.unread > 0 || r.mention > 0) && !r.muted && !self.is_muted(&r.id);
        // the cursor is a place in `order`, so the walk is over `order` too: a place in `rows` is
        // another channel as soon as a section lists them differently or is closed (review-log 700).
        let n = self.order.len();
        let next = (1..=n)
            .map(|step| {
                if forward {
                    (self.cursor + step) % n
                } else {
                    (self.cursor + n - step) % n
                }
            })
            .find(|at| self.rows.get(self.order[*at]).is_some_and(calls));
        // a closed section has no row for the cursor to land on, and saying nothing is unread while
        // one of its channels is would be untrue (review-log 700).
        let hidden = next.is_none() && self.rows.iter().any(calls);
        match next {
            Some(at) => self.cursor = at,
            None if hidden => self.status = "nothing unread in the open sections".into(),
            None => self.status = "nothing unread".into(),
        }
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
    ///
    /// The words are not given back: a send may have gone before the connection did, and the same
    /// message twice in a public channel is the worse mistake. It is not forgotten in silence, so the
    /// places are kept for the status line (review-log 713).
    pub fn connection_lost(&mut self) {
        for (_, _, place) in std::mem::take(&mut self.send_wait) {
            let name = place.map(|key| self.place_name(&key)).unwrap_or_default();
            self.lost.push(name);
        }
        // words that waited for a join were never sent and are still in their composer. the ids start
        // again, so nothing may go on waiting for one (review-log 716).
        self.joining.clear();
        self.history_before = None;
        self.thread_request = None;
        // an older page that was on its way is not coming, and the pane asks for one at a time.
        self.thread_paging = false;
        self.thread_older = None;
        self.thread_arrived.clear();
        // a new sidecar carries no workspace until it is asked to connect one.
        self.teams.clear();
        self.lost_at = None;
        self.lost_read = false;
    }

    /// The connection carries this workspace: it has just sent an event of it.
    pub(crate) fn heard_from(&mut self, team: &str) {
        if !team.is_empty() && !self.teams.iter().any(|t| t == team) {
            self.teams.push(team.to_string());
        }
    }

    /// Whether the connection carries a workspace besides the one the client is in.
    pub(crate) fn carries_others(&self) -> bool {
        !self.team_id.is_empty() && self.teams.iter().any(|t| *t != self.team_id)
    }

    /// What is said about the sends that died with the connection, or nothing.
    fn lost_line(&self) -> String {
        let mut places: Vec<&str> = Vec::new();
        for name in &self.lost {
            if !name.is_empty() && !places.contains(&name.as_str()) {
                places.push(name);
            }
        }
        match (self.lost.len(), places.first()) {
            (0, _) => String::new(),
            (1, None) => "a send may not have gone".to_string(),
            // `place_name` calls it an edit already, and an edit is not sent to anywhere.
            (1, Some(edit)) if edit.starts_with("an edit in ") => {
                format!("{} may not have gone", edit)
            }
            (1, Some(place)) => format!("a send to {} may not have gone", place),
            (n, None) => format!("{} sends may not have gone", n),
            (n, Some(_)) => format!("{} sends may not have gone: {}", n, places.join(", ")),
        }
    }

    /// The status line's words: a lost send first, because a narrow window cuts the end.
    pub fn status_line(&self) -> String {
        let lost = self.lost_line();
        if lost.is_empty() {
            self.status.clone()
        } else if self.status.is_empty() {
            lost
        } else {
            format!("{} · {}", lost, self.status)
        }
    }

    /// How long a sentence stays on the status line: longer than a toast, because it can be a refusal
    /// with a reason in it.
    pub const STATUS_STAYS: std::time::Duration = std::time::Duration::from_secs(8);

    /// Whether the status is still about now. A confirm that waits for its second press must not lose
    /// the line that says what the press does, and without a connection the line is the reason why.
    fn status_holds(&self) -> bool {
        matches!(
            self.state,
            SessionState::Connecting | SessionState::Dead | SessionState::Expired
        ) || self.mark_armed
            || self.sign_out_armed
            || self.leave_armed.is_some()
            || self.archive_armed.is_some()
            || self.deleting.is_some()
    }

    /// The spare room a sentence is given once the loop has seen it. No sentence is made with as much.
    const SEEN_ROOM: usize = 4096;

    /// Whether the status was written since the loop last looked. The same words written again are equal
    /// to the ones before them, and `status` is written in too many places to count each time, but every
    /// one of them puts a new string there, without the room (review-log 714).
    fn status_said(&self) -> bool {
        self.status.capacity() < self.status.len() + Self::SEEN_ROOM
    }

    /// Take the status line down when it has been up long enough. The loop asks once a turn, before it
    /// draws (review-log 713).
    pub fn tend_status(&mut self, now: std::time::Instant) {
        let since = match &self.status_seen {
            Some((was, at)) if *was == self.status && !self.status_said() => Some(*at),
            _ => None,
        };
        match since {
            Some(at) if !self.status_holds() => {
                if now.saturating_duration_since(at) >= Self::STATUS_STAYS {
                    self.status.clear();
                    // the same sentence said again right after this one is a new one.
                    self.status_seen = None;
                }
            }
            _ => {
                self.status_seen = Some((self.status.clone(), now));
                if self.status_said() {
                    let mut seen = String::with_capacity(self.status.len() + Self::SEEN_ROOM);
                    seen.push_str(&self.status);
                    self.status = seen;
                }
            }
        }
        if self.lost.is_empty() {
            return;
        }
        // it can happen while he is away from the keys, and nothing else will ever say it, so it waits
        // for a key as well as for the time.
        if self.state != SessionState::Live {
            self.lost_at = None;
            self.lost_read = false;
            return;
        }
        let at = *self.lost_at.get_or_insert(now);
        if self.lost_read && now.saturating_duration_since(at) >= Self::STATUS_STAYS {
            self.lost.clear();
            self.lost_at = None;
        }
    }

    /// Whether the client is still in the workspace it has just signed out of.
    pub fn is_signed_out(&self) -> bool {
        self.signed_out.as_deref() == Some(self.team_id.as_str())
    }

    /// A send that never left the client puts the words back. 473: the composer was emptied
    /// before the send, so `no sidecar` or a bad argument took the message with it - the same
    /// loss 471 fixed for the length limit, on the path that fails when the socket is down.
    /// A draft already in the composer is left alone: it is newer than the words that failed, and they
    /// wait for it to be empty (review-log 707).
    pub fn send_failed(&mut self, text: &str, why: &str) {
        self.status = why.to_string();
        if text.trim().is_empty() {
            return;
        }
        if self.draft.trim().is_empty() {
            self.draft_set(text);
            self.draft_dirty = false;
            return;
        }
        let key = self.words_key().unwrap_or_default();
        self.wait_words(key, text, why);
    }

    /// A send Slack refused. The answer can come after the person has gone somewhere else, and the
    /// words in whatever composer is open then would be one enter away from the wrong channel, so they
    /// are kept for the place they were typed for (review-log 698).
    pub fn send_refused(&mut self, place: Option<String>, text: &str, why: &str) {
        // an edit whose message is gone by now cannot wait with it (review-log 705).
        if let Some(edit) = place.as_deref().filter(|key| self.edit_is_gone(key)) {
            return self.rehome_edit(edit, text, why);
        }
        let key = match place {
            Some(key) if self.words_key().as_ref() != Some(&key) => key,
            _ => return self.send_failed(text, why),
        };
        self.status = why.to_string();
        if text.trim().is_empty() {
            return;
        }
        // a draft already kept there is newer, the same rule as the composer's.
        if !self.words_at(&key).trim().is_empty() {
            self.wait_words(key, text, why);
        } else {
            // an `Alt+Enter` reply and an edit are not in any composer he can see, so the line says
            // which of the two has them. a key that ends in a ts is one of them (review-log 699).
            let ts = key.rsplit('/').next().unwrap_or_default();
            let home = if key.contains("/edit/") {
                "with their message"
            } else if ts.starts_with(|c: char| c.is_ascii_digit()) {
                "with their thread"
            } else {
                "where they were typed"
            };
            self.status = format!("{} · the words are kept {}", why, home);
            self.keep_words(key, text.to_string());
        }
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
