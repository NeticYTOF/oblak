//! The UI's state. One struct, owned by the event loop, borrowed by the painter.

use crate::cards::Card;
use crate::complete::Complete;
use crate::draft::Draft;
use crate::looks::Look;
use crate::motion::Motion;
use crate::scenery::World;
use crate::theme::Theme;
use oblak_protocol::SessionState;
use oblak_store::{DEFAULT_CAP, Message, Sending};
use ratatui::layout::Rect;
use serde_json::Value;
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Focus {
    Sidebar,
    /// The message list, where a key acts on the selected message.
    Main,
    /// The same in the thread beside it.
    Replies,
    Composer,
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RowKind {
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
    pub fn of(word: &str) -> Self {
        match word {
            "active" => Self::Active,
            "away" => Self::Away,
            "dnd" => Self::Dnd,
            _ => Self::Unknown,
        }
    }
}

/// Somebody, as far as they have been met.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Person {
    /// What comes after the @ in Slack.
    pub handle: String,
    /// What they are called in a conversation.
    pub shown: String,
    pub real: String,
    pub title: String,
    pub pronouns: String,
    pub email: String,
    pub phone: String,
    pub emoji: String,
    pub status: String,
    pub presence: Presence,
    pub tz: String,
    pub tz_offset: i32,
    pub bot: bool,
    pub gone: bool,
}

#[derive(Debug, Clone)]
pub struct Row {
    pub id: String,
    pub name: String,
    pub kind: RowKind,
    pub unread: u32,
    pub mention: u32,
    pub muted: bool,
    pub presence: Presence,
    pub member: bool,
    pub topic: String,
    pub purpose: String,
    pub member_count: Option<u32>,
    /// Who the other one is, in a conversation of two.
    pub user_id: Option<String>,
    pub last_read: String,
    /// What is to make a noise in it, where that was set: everything, mentions
    /// or nothing.
    pub notify: String,
    /// The last message that was counted, so none is counted twice.
    pub(crate) latest: String,
}

impl Row {
    pub fn is_channel(&self) -> bool {
        matches!(self.kind, RowKind::Channel | RowKind::Private)
    }

    /// Its name the way it is written in a sentence.
    pub fn title(&self) -> String {
        if self.is_channel() { format!("#{}", self.name) } else { self.name.clone() }
    }
}

#[derive(Debug, Clone, Default)]
pub struct Section {
    /// Empty for one Slack did not number.
    pub id: String,
    pub kind: String,
    pub name: String,
    pub rows: Vec<usize>,
    pub collapsed: bool,
}

/// One line of the sidebar the cursor can be on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stop {
    View(View),
    Section(usize),
    Row(usize),
}

/// The lines over the sections, which are lists of their own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum View {
    Threads,
    Later,
    Scheduled,
    Activity,
}

impl View {
    pub const fn name(self) -> &'static str {
        match self {
            Self::Threads => "Threads",
            Self::Later => "Later",
            Self::Scheduled => "Scheduled",
            Self::Activity => "Mentions & reactions",
        }
    }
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
    SignIn,
    CloseThread,
    Composer,
    Send,
    Switcher,
    Themes,
    Item(usize),
    /// A card's own ground: a click on it goes no further.
    Nothing,
}

/// How far a list is scrolled, which only the painter can work out.
#[derive(Debug, Default)]
pub struct Scroll {
    /// Lines between the end of the list and the bottom of the window.
    pub up: Cell<usize>,
    /// The most `up` can be, as of the last frame.
    pub most: Cell<usize>,
    /// The last message there was when it was last drawn.
    pub(crate) last: RefCell<String>,
}

/// One message, wherever it is.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct At {
    pub channel: String,
    pub ts: String,
}

/// Somewhere the switcher can go.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Place {
    Row(usize),
    /// Somebody there is no conversation with yet.
    Person(String),
}

/// Something for the sidecar to do.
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

/// Something for the terminal or the system to do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Effect {
    Open(String),
    Copy(String),
    Bell,
    /// Start the sidecar again.
    Restart,
}

/// Something to do in a while.
#[derive(Debug, Clone)]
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

/// The thread that is open.
#[derive(Debug, Default)]
pub struct Replies {
    pub root: Option<Message>,
    pub messages: Vec<Message>,
    pub loaded: bool,
    pub subscribed: bool,
}

/// A channel that is not open, kept as it was.
#[derive(Debug)]
struct Held {
    channel: String,
    messages: Vec<Message>,
    more: bool,
}

/// A picture as rows of colours, two of them to a line of cells.
#[derive(Debug, Clone, Default)]
pub struct Picture {
    pub width: u16,
    pub height: u16,
    pub rgb: Vec<u8>,
}

/// What stands in the window while there is no workspace.
#[derive(Debug, Clone, Default)]
pub struct SignIn {
    /// A browser is open and somebody is signing in to it.
    pub open: bool,
    pub said: Vec<String>,
}

/// What is waiting in a workspace that is not open.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Elsewhere {
    pub unread: bool,
    pub mention: u32,
    /// Slack no longer takes its session.
    pub expired: bool,
}

/// How many channels are kept besides the open one, and how many pictures.
const HELD: usize = 8;
const PICTURES: usize = 48;
/// How many emoji are remembered to have been used.
pub const RECENT: usize = 12;

pub struct App {
    pub team: String,
    pub team_id: String,
    /// The workspaces there is a session for: id and name.
    pub teams: Vec<(String, String)>,
    /// What is waiting in the others, by id.
    pub elsewhere: HashMap<String, Elsewhere>,
    /// The channel that was open in each of them.
    pub last_in: HashMap<String, String>,
    /// On the way to another workspace: what the one before still says is not
    /// about this one.
    pub(crate) moving: bool,
    pub sign_in: Option<SignIn>,
    /// Our own user id.
    pub me: String,
    pub people: HashMap<String, Person>,
    /// The workspace's own emoji, and its other names for some.
    pub own_emoji: Vec<String>,
    pub emoji_alias: HashMap<String, String>,
    /// Groups of people: id and handle.
    pub groups: Vec<(String, String)>,
    /// The groups we are in, and the words that count as a mention of us.
    pub my_groups: Vec<String>,
    pub keywords: Vec<String>,
    /// What makes a noise where nothing else was set.
    pub notify: String,
    /// The emoji last reacted with, the newest first.
    pub recent: Vec<String>,
    /// The slash commands apps have added: name, and what it does.
    pub commands: Vec<(String, String)>,
    /// What is only asked for when it is first wanted, and has been.
    pub(crate) wanted: HashSet<&'static str>,
    pub(crate) looked_up: HashSet<(&'static str, String)>,
    pub state: SessionState,
    pub sections: Vec<Section>,
    /// The sections that are folded here, by name. Slack is not told.
    pub folded: HashSet<String>,
    pub rows: Vec<Row>,
    /// What the cursor walks in this tab: a section, then its rows.
    pub order: Vec<Stop>,
    pub cursor: usize,
    pub tab: Tab,
    pub focus: Focus,
    pub open_channel: Option<usize>,
    pub messages: Vec<Message>,
    /// The open channel's page has come.
    pub loaded: bool,
    /// There is more before what is held, and after it.
    pub more: bool,
    pub newer: bool,
    /// A page is on its way.
    pub paging: bool,
    held: Vec<Held>,
    pub msg_cursor: usize,
    pub reply_cursor: usize,
    /// The first message that had not been read when the channel was opened.
    pub new_from: Option<String>,
    pub draft: Draft,
    pub reply_draft: Draft,
    /// What was being written in other places, by channel or channel and thread.
    pub drafts: HashMap<String, String>,
    /// The account's own drafts, from `drafts`. the local ones above are what is being typed.
    pub cloud_drafts: Vec<crate::cloud::CloudDraft>,
    /// The words last sent to the account for each draft key, so the same ones are not sent twice.
    pub sent_drafts: HashMap<String, String>,
    /// The message that is being changed, while one is.
    pub editing: Option<At>,
    pub complete: Option<Complete>,
    /// A line about something still going on - a rate limit with a retry behind it - which a
    /// keystroke must not wipe.
    pub hold_status: bool,
    /// Asks that were given up on and whose answer may still arrive. The answer is applied when
    /// it does, because a page that comes late is still the page that was asked for.
    pub gave_up: Vec<(u64, Ask)>,
    pub status: String,
    /// The root of the thread that is open.
    pub thread: Option<String>,
    pub replies: Replies,
    /// Who is writing here, and until when that is believed.
    pub typing: Vec<(String, Instant)>,
    pub(crate) typed: Option<Instant>,
    pub threads_unread: bool,
    pub presence: Presence,
    /// Until when nothing is to make a noise, or nought.
    pub snooze: i64,
    /// Where one has been, for going back, and forward again.
    trail: Vec<String>,
    ahead: Vec<String>,

    /// There is a sidecar to ask.
    pub live: bool,
    /// The channel that was open when oblak was last closed.
    pub last_open: Option<String>,
    pub outbox: Vec<Ask>,
    pub(crate) pending: HashMap<u64, Ask>,
    pub effects: Vec<Effect>,
    pub(crate) due: Vec<(Instant, Due)>,
    pub(crate) card_number: u64,

    pub pictures: HashMap<String, Picture>,
    pub show_pictures: bool,
    /// Pictures the painter came across and does not have: id, link, and size.
    pub(crate) missing: RefCell<Vec<(String, String, u16, u16)>>,
    pub(crate) sought: HashSet<String>,

    pub overlay: Option<Overlay>,
    pub quit: bool,

    pub theme: Theme,
    pub theme_path: Option<std::path::PathBuf>,
    pub motion: Motion,
    /// Whether this window is the one being looked at.
    pub focused: bool,
    /// Set by a key that moved the selection, so the painter brings it in sight.
    pub follow: Cell<bool>,
    pub scroll: Scroll,
    pub thread_scroll: Scroll,
    pub side_scroll: Cell<usize>,
    /// The cursor the sidebar was last scrolled to show.
    pub(crate) side_seen: Cell<Option<usize>>,
    pub(crate) world: RefCell<World>,
    pub(crate) hits: RefCell<Vec<(Rect, Hit)>>,
}

impl App {
    pub fn new(team: &str) -> Self {
        Self {
            team: team.to_string(),
            team_id: String::new(),
            teams: Vec::new(),
            elsewhere: HashMap::new(),
            hold_status: false,
            gave_up: Vec::new(),
            last_in: HashMap::new(),
            moving: false,
            sign_in: None,
            me: String::new(),
            people: HashMap::new(),
            own_emoji: Vec::new(),
            emoji_alias: HashMap::new(),
            groups: Vec::new(),
            my_groups: Vec::new(),
            keywords: Vec::new(),
            notify: String::new(),
            recent: Vec::new(),
            commands: Vec::new(),
            wanted: HashSet::new(),
            looked_up: HashSet::new(),
            state: SessionState::Connecting,
            sections: Vec::new(),
            folded: HashSet::new(),
            rows: Vec::new(),
            order: Vec::new(),
            cursor: 0,
            tab: Tab::Home,
            focus: Focus::Composer,
            open_channel: None,
            messages: Vec::new(),
            loaded: false,
            more: false,
            newer: false,
            paging: false,
            held: Vec::new(),
            msg_cursor: 0,
            reply_cursor: 0,
            new_from: None,
            draft: Draft::default(),
            reply_draft: Draft::default(),
            drafts: HashMap::new(),
        cloud_drafts: Vec::new(),
        sent_drafts: HashMap::new(),
            editing: None,
            complete: None,
            status: String::new(),
            thread: None,
            replies: Replies::default(),
            typing: Vec::new(),
            typed: None,
            threads_unread: false,
            presence: Presence::Active,
            snooze: 0,
            trail: Vec::new(),
            ahead: Vec::new(),
            live: false,
            last_open: None,
            outbox: Vec::new(),
            pending: HashMap::new(),
            effects: Vec::new(),
            due: Vec::new(),
            card_number: 0,
            pictures: HashMap::new(),
            show_pictures: true,
            missing: RefCell::default(),
            sought: HashSet::new(),
            overlay: None,
            quit: false,
            theme: Theme::default(),
            theme_path: None,
            motion: Motion::default(),
            focused: true,
            follow: Cell::new(false),
            scroll: Scroll::default(),
            thread_scroll: Scroll::default(),
            side_scroll: Cell::new(0),
            side_seen: Cell::new(None),
            world: RefCell::default(),
            hits: RefCell::default(),
        }
    }

    /// Begin the scenery somewhere of its own, so no two starts look the same.
    pub fn arrange(&mut self, lot: usize) {
        self.world.replace(World::begin(lot));
    }

    /// Recompute the cursor's walk after sections, rows or the tab change. The
    /// cursor stays on the line it was on when that line is still there.
    pub fn rebuild_order(&mut self) {
        let was = self.order.get(self.cursor).copied();
        self.order.clear();
        if !self.sections.is_empty() {
            let views: &[View] = match self.tab {
                Tab::Home => &[View::Threads, View::Later, View::Scheduled],
                Tab::Dms => &[],
                Tab::Activity => &[View::Activity],
            };
            self.order.extend(views.iter().copied().map(Stop::View));
        }
        let wanted = |row: &Row| match self.tab {
            Tab::Home => true,
            Tab::Dms => matches!(row.kind, RowKind::Dm | RowKind::GroupDm),
            Tab::Activity => row.unread > 0 || row.mention > 0,
        };
        for (at, section) in self.sections.iter().enumerate() {
            let rows = section
                .rows
                .iter()
                .copied()
                .filter(|i| self.rows.get(*i).is_some_and(wanted))
                .map(Stop::Row);
            if self.tab == Tab::Home {
                self.order.push(Stop::Section(at));
                if !section.collapsed {
                    self.order.extend(rows);
                }
            } else {
                self.order.extend(rows);
            }
        }
        self.cursor = was
            .and_then(|was| self.order.iter().position(|stop| *stop == was))
            .or_else(|| self.order.iter().position(|stop| matches!(stop, Stop::Row(_))))
            .unwrap_or(0);
    }

    pub fn show(&mut self, tab: Tab) {
        self.tab = tab;
        self.side_scroll.set(0);
        self.side_seen.set(None);
        self.rebuild_order();
        self.focus = Focus::Sidebar;
    }

    pub fn fold(&mut self, section: usize) {
        if let Some(section) = self.sections.get_mut(section) {
            section.collapsed = !section.collapsed;
            if section.collapsed { self.folded.insert(section.name.clone()) } else { self.folded.remove(&section.name) };
            self.rebuild_order();
        }
    }

    pub fn fold_all(&mut self, shut: bool) {
        for at in 0..self.sections.len() {
            if self.sections[at].collapsed != shut {
                self.fold(at);
            }
        }
    }

    pub fn current_stop(&self) -> Option<Stop> {
        self.order.get(self.cursor).copied()
    }

    pub fn current_row(&self) -> Option<&Row> {
        match self.current_stop()? {
            Stop::Row(i) => self.rows.get(i),
            Stop::Section(_) | Stop::View(_) => None,
        }
    }

    pub fn open_row(&self) -> Option<&Row> {
        self.open_channel.and_then(|i| self.rows.get(i))
    }

    pub fn open_id(&self) -> Option<&str> {
        self.open_row().map(|row| row.id.as_str())
    }

    pub fn row_of(&self, channel: &str) -> Option<usize> {
        self.rows.iter().position(|row| row.id == channel)
    }

    /// What a draft is kept under: where it would go.
    pub(crate) fn draft_key(&self, thread: Option<&str>) -> Option<String> {
        let channel = self.open_id()?;
        Some(match thread {
            Some(root) => format!("{channel}:{root}"),
            None => channel.to_owned(),
        })
    }

    fn put_away(&mut self, key: Option<String>, text: String) {
        let Some(key) = key else { return };
        if text.trim().is_empty() {
            self.drafts.remove(&key);
        } else {
            self.drafts.insert(key, text);
        }
    }

    /// Put what is being written where it is found again.
    pub fn keep_drafts(&mut self) {
        // a message that is being changed is not a draft of anything
        self.stop_editing();
        let (words, reply) = (self.draft.text().to_owned(), self.reply_draft.text().to_owned());
        let key = self.draft_key(None);
        self.put_away(key, words);
        if let Some(root) = self.thread.clone() {
            let key = self.draft_key(Some(&root));
            self.put_away(key, reply);
        }
        self.sync_cloud_draft();
    }

    /// What did not get there is something to be sent again, and not to be lost.
    pub(crate) fn unsent(&mut self, channel: &str, root: Option<&str>, text: &str) {
        let words = self.editable(text);
        let before = |had: &str| if had.trim().is_empty() { words.clone() } else { format!("{words}\n{had}") };
        let here = self.open_id() == Some(channel) && self.editing.is_none();
        if here && root.is_none() {
            self.draft = Draft::from(before(self.draft.text()).as_str());
        } else if here && self.thread.as_deref() == root {
            self.reply_draft = Draft::from(before(self.reply_draft.text()).as_str());
        } else {
            let key = root.map_or_else(|| channel.to_owned(), |root| format!("{channel}:{root}"));
            let had = self.drafts.get(&key).map_or("", String::as_str);
            let now = before(had);
            self.drafts.insert(key, now);
        }
    }

    fn gather(&mut self, root: Option<&str>) {
        let Some(channel) = self.open_id().map(str::to_owned) else { return };
        let list = if root.is_some() { &mut self.replies.messages } else { &mut self.messages };
        let failed: Vec<Message> = list.extract_if(.., |message| matches!(message.sending, Sending::Failed(_))).collect();
        for message in failed.iter().rev() {
            self.unsent(&channel, root, &message.text);
        }
    }

    /// Before the open channel is left: nothing that was written in it goes missing.
    pub fn leave(&mut self) {
        self.stop_editing();
        if let Some(root) = self.thread.clone() {
            self.gather(Some(&root));
        }
        self.gather(None);
        self.keep_drafts();
    }

    /// Open a channel, with what is held of it until its page comes.
    pub fn open(&mut self, row_index: usize) {
        if self.open_channel != Some(row_index) {
            self.leave();
            self.close_thread();
            if let Some(channel) = self.open_id().map(str::to_owned) {
                self.held.retain(|held| held.channel != channel);
                let mut messages = std::mem::take(&mut self.messages);
                messages.retain(|message| message.sending == Sending::Done);
                let over = messages.len().saturating_sub(DEFAULT_CAP);
                messages.drain(..over);
                if self.loaded && !self.newer {
                    self.held.push(Held { channel, messages, more: self.more || over > 0 });
                    if self.held.len() > HELD {
                        self.held.remove(0);
                    }
                }
            }
            let id = self.rows[row_index].id.clone();
            let held = self.held.iter().position(|held| held.channel == id).map(|at| self.held.remove(at));
            self.loaded = held.is_some();
            (self.messages, self.more) = held.map_or_else(Default::default, |held| (held.messages, held.more));
            self.newer = false;
            self.paging = false;
            self.new_from = None;
            self.typing.clear();
            self.complete = None;
            self.scroll = Scroll::default();
            self.draft = Draft::from(self.drafts.get(&id).map_or("", String::as_str));
        }
        self.open_channel = Some(row_index);
        if let Some(at) = self.order.iter().position(|stop| *stop == Stop::Row(row_index)) {
            self.cursor = at;
        }
        self.focus = Focus::Composer;
        self.msg_cursor = self.messages.len().saturating_sub(1);
    }

    /// Open a channel because somebody wants to be there, and ask for its page.
    pub fn go(&mut self, channel: &str) {
        let Some(row) = self.row_of(channel) else {
            // one the sidebar does not have is asked about first
            self.ask("channel_info", serde_json::json!({"channel_id": channel, "go": true}));
            return;
        };
        if let Some(here) = self.open_id()
            && here != channel
        {
            let here = here.to_owned();
            self.trail.push(here);
            self.trail.drain(..self.trail.len().saturating_sub(50));
            self.ahead.clear();
        }
        self.open(row);
        self.reload();
    }

    /// Ask for the open channel's newest page.
    pub fn reload(&mut self) {
        if let Some(channel) = self.open_id().map(str::to_owned) {
            self.paging = true;
            self.ask("history", serde_json::json!({"channel_id": channel, "limit": 50}));
        }
    }

    /// Back to where one was, or forward again.
    pub fn retrace(&mut self, back: bool) {
        let here = self.open_id().map(str::to_owned);
        while let Some(to) = if back { self.trail.pop() } else { self.ahead.pop() } {
            if let Some(row) = self.row_of(&to) {
                if let Some(here) = here {
                    if back { self.ahead.push(here) } else { self.trail.push(here) }
                }
                self.open(row);
                self.reload();
                return;
            }
        }
        self.status = if back { "nowhere to go back to" } else { "nowhere to go forward to" }.into();
    }

    /// Leave the workspace: all that is known is about it.
    pub fn forget(&mut self) {
        self.leave();
        let here = self.open_id().map(str::to_owned);
        let team = std::mem::take(&mut self.team);
        let was = std::mem::replace(self, Self::new(&team));
        self.last_open = here.or(was.last_open);
        self.team_id = was.team_id;
        self.last_in = was.last_in;
        if let Some(here) = self.last_open.clone().filter(|_| !self.team_id.is_empty()) {
            self.last_in.insert(self.team_id.clone(), here);
        }
        self.elsewhere = was.elsewhere;
        self.recent = was.recent;
        self.teams = was.teams;
        self.drafts = was.drafts;
        self.folded = was.folded;
        self.theme = was.theme;
        self.theme_path = was.theme_path;
        self.motion = was.motion;
        self.world = was.world;
        self.focused = was.focused;
        self.show_pictures = was.show_pictures;
        self.card_number = was.card_number;
        self.live = was.live;
    }

    pub fn move_cursor(&mut self, delta: isize) {
        self.cursor = step(self.cursor, delta, self.order.len());
    }

    pub fn move_message(&mut self, delta: isize) {
        self.msg_cursor = step(self.msg_cursor, delta, self.messages.len());
        self.follow.set(true);
    }

    pub fn move_reply(&mut self, delta: isize) {
        let len = self.replies.messages.len() + usize::from(self.replies.root.is_some());
        self.reply_cursor = step(self.reply_cursor, delta, len);
        self.follow.set(true);
    }

    /// Open the selected message's thread. A reply has none of its own.
    pub fn open_thread(&mut self, message: usize) {
        let Some(message) = self.messages.get(message).filter(|message| message.sending == Sending::Done) else {
            return;
        };
        let root = message.thread_ts.clone().unwrap_or_else(|| message.ts.clone());
        self.open_root(&root);
    }

    /// Open a thread of this channel by its root, and ask for it.
    pub fn open_root(&mut self, root: &str) {
        self.stop_editing();
        if self.thread.as_deref() != Some(root) {
            // the replies can be here before anybody has opened them
            let early = std::mem::take(&mut self.replies);
            let here = self.thread.is_none() && early.root.as_ref().is_some_and(|had| had.ts == root);
            self.close_thread();
            self.replies = if here {
                early
            } else {
                Replies { root: self.messages.iter().find(|message| message.ts == root).cloned(), ..Replies::default() }
            };
            self.thread = Some(root.to_owned());
            self.thread_scroll = Scroll::default();
            self.reply_cursor = 0;
            let key = self.draft_key(Some(root)).unwrap_or_default();
            self.reply_draft = Draft::from(self.drafts.get(&key).map_or("", String::as_str));
        }
        self.focus = Focus::Composer;
        self.complete = None;
        if let Some(channel) = self.open_id().map(str::to_owned) {
            self.ask("thread", serde_json::json!({"channel_id": channel, "root_ts": root}));
        }
    }

    pub fn close_thread(&mut self) {
        if let Some(root) = self.thread.clone() {
            self.stop_editing();
            self.gather(Some(&root));
            let text = self.reply_draft.take();
            let key = self.draft_key(Some(&root));
            self.put_away(key, text);
        }
        self.thread = None;
        self.replies = Replies::default();
        self.complete = None;
        if self.focus != Focus::Sidebar {
            self.focus = Focus::Main;
        }
        self.follow.set(true);
    }

    /// The thread as it is drawn: the root, and then what was said to it.
    pub fn thread_page(&self) -> Vec<&Message> {
        self.replies.root.iter().chain(&self.replies.messages).collect()
    }

    /// The message the keys are on.
    pub fn picked(&self) -> Option<&Message> {
        if self.focus == Focus::Replies {
            self.thread_page().get(self.reply_cursor).copied()
        } else {
            self.messages.get(self.msg_cursor)
        }
    }

    pub fn message(&self, at: &At) -> Option<&Message> {
        let here = self.messages.iter().chain(&self.replies.root).chain(&self.replies.messages);
        here.into_iter().find(|message| message.ts == at.ts && message.channel_id == at.channel)
    }

    /// Change a message wherever it is held: a thread's root is in two places.
    pub fn change(&mut self, at: &At, change: impl Fn(&mut Message)) {
        let held = self.held.iter_mut().filter(|held| held.channel == at.channel).flat_map(|held| &mut held.messages);
        for message in self.messages.iter_mut().chain(&mut self.replies.root).chain(&mut self.replies.messages).chain(held) {
            if message.ts == at.ts && message.channel_id == at.channel {
                change(message);
            }
        }
    }

    /// Take a message away wherever it is held.
    pub fn remove(&mut self, at: &At) {
        let is = |message: &Message| message.ts == at.ts && message.channel_id == at.channel;
        self.messages.retain(|message| !is(message));
        self.replies.messages.retain(|message| !is(message));
        for held in &mut self.held {
            held.messages.retain(|message| !is(message));
        }
        self.msg_cursor = self.msg_cursor.min(self.messages.len().saturating_sub(1));
        if self.thread.as_ref() == Some(&at.ts) && self.open_id() == Some(&at.channel) {
            self.close_thread();
        }
        self.move_reply(0);
    }

    /// The text the composer is writing: a reply while a thread is open.
    pub fn draft_mut(&mut self) -> &mut Draft {
        if self.thread.is_some() { &mut self.reply_draft } else { &mut self.draft }
    }

    pub fn writing(&self) -> &Draft {
        if self.thread.is_some() { &self.reply_draft } else { &self.draft }
    }

    /// How many places have something new. Slack does not say how much of it.
    pub fn unread_total(&self) -> usize {
        self.rows.iter().filter(|r| !r.muted && (r.unread > 0 || r.mention > 0)).count()
    }

    pub fn mention_total(&self) -> u32 {
        self.rows.iter().map(|r| r.mention).sum()
    }

    /// What is waiting in all of the other workspaces.
    pub fn waiting_elsewhere(&self) -> Elsewhere {
        let others = self.elsewhere.iter().filter(|(id, _)| **id != self.team_id).map(|(_, one)| one);
        others.fold(Elsewhere::default(), |all, one| Elsewhere {
            unread: all.unread || one.unread,
            mention: all.mention + one.mention,
            expired: false,
        })
    }

    /// Whether something is half written in a channel, or in a thread of it.
    pub fn has_draft(&self, channel: &str) -> bool {
        self.drafts.keys().any(|key| key.split(':').next() == Some(channel))
    }

    /// An emoji that was just used is the first one offered the next time.
    pub(crate) fn used(&mut self, name: &str) {
        self.recent.retain(|had| had != name);
        self.recent.insert(0, name.to_owned());
        self.recent.truncate(RECENT);
    }

    /// What a user id is called. An id nobody has told us about is itself.
    pub fn name_of<'a>(&'a self, id: &'a str) -> &'a str {
        self.people.get(id).map_or(id, |person| person.shown.as_str())
    }

    /// A shortcode's glyph, by whatever name the workspace has for it.
    pub fn glyph(&self, name: &str) -> Option<&'static str> {
        crate::emoji::glyph(name).or_else(|| crate::emoji::glyph(self.emoji_alias.get(name)?))
    }

    // asking, and what comes of it

    pub fn ask(&mut self, cmd: &'static str, args: Value) {
        self.outbox.push(Ask { cmd, args, ..Ask::default() });
    }

    /// Ask, and say this when it has been done.
    pub fn ask_and(&mut self, cmd: &'static str, args: Value, said: impl Into<String>) {
        self.outbox.push(Ask { cmd, args, said: said.into(), ..Ask::default() });
    }

    /// Ask for something that is wanted once and kept.
    pub fn want(&mut self, cmd: &'static str) {
        if self.wanted.insert(cmd) {
            self.ask(cmd, serde_json::json!({}));
        }
    }

    /// The ask an id belonged to, if it was given up on, so that a late answer is still applied
    /// to what asked for it rather than guessed at from the shape of its data.
    pub fn take_given_up(&mut self, id: u64) -> Option<Ask> {
        let at = self.gave_up.iter().position(|(had, _)| *had == id)?;
        Some(self.gave_up.remove(at).1)
    }

    /// It went out under this number, and from this moment.
    pub fn sent(&mut self, id: u64, mut ask: Ask) {
        ask.sent = Some(Instant::now());
        self.pending.insert(id, ask);
    }

    pub(crate) fn later(&mut self, wait: Duration, due: Due) {
        self.due.push((Instant::now() + wait, due));
    }

    /// How long until something has to be done without a key being pressed.
    pub fn wait(&self) -> Option<Duration> {
        self.due.iter().map(|(at, _)| at.saturating_duration_since(Instant::now())).min()
    }

    pub(crate) fn keep_picture(&mut self, id: String, picture: Picture) {
        if self.pictures.len() >= PICTURES {
            // any that is on screen is asked for again at the next frame
            self.pictures.clear();
            self.sought.clear();
        }
        self.pictures.insert(id, picture);
    }

    // the overlays

    pub fn open_overlay(&mut self, kind: OverlayKind) {
        self.close_overlay();
        let before = self.theme.look();
        let selected = match kind {
            OverlayKind::Themes => Look::ALL.iter().position(|look| *look == before).unwrap_or(0),
            _ => 0,
        };
        self.card_number += 1;
        self.overlay =
            Some(Overlay { kind, query: Draft::default(), selected, card: Card::default(), number: self.card_number, before });
    }

    /// Close without choosing. A look that was only being tried on comes off.
    pub fn close_overlay(&mut self) {
        if let Some(open) = self.overlay.take()
            && open.kind == OverlayKind::Themes
        {
            self.theme.wear(open.before);
        }
    }

    pub fn themes(&self) -> Vec<Look> {
        let query = self.query();
        let has = |look: &Look| look.name().contains(&query) || look.recipe().about.contains(&query);
        Look::ALL.into_iter().filter(has).collect()
    }

    /// Where the switcher can go: names that start with what was typed, then names
    /// that have it, the ones with something new first within each, and after them
    /// the people there is no conversation with.
    pub fn places(&self) -> Vec<Place> {
        let query = self.query();
        let query = query.trim_start_matches(['#', '@']);
        let known = |person: &Person| {
            [&person.shown, &person.real, &person.handle].iter().any(|name| name.to_lowercase().contains(query))
        };
        let has = |row: &Row| {
            let person = row.user_id.as_ref().and_then(|id| self.people.get(id));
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
            let talked = |id: &String| self.rows.iter().any(|row| match &row.user_id {
                Some(user) => user == id,
                None => row.kind == RowKind::Dm && self.people.get(id).is_some_and(|person| person.shown == row.name),
            });
            let mut people: Vec<_> =
                self.people.iter().filter(|(id, person)| !person.gone && known(person) && !talked(id)).collect();
            people.sort_by_key(|(_, person)| person.shown.to_lowercase());
            out.extend(people.into_iter().take(30).map(|(id, _)| Place::Person(id.clone())));
        }
        out
    }

    pub(crate) fn query(&self) -> String {
        self.overlay.as_ref().map(|open| open.query.text().trim().to_lowercase()).unwrap_or_default()
    }

    pub(crate) fn overlay_len(&self) -> usize {
        match self.overlay.as_ref().map(|open| open.kind) {
            Some(OverlayKind::Themes) => self.themes().len(),
            Some(OverlayKind::Switcher) => self.places().len(),
            Some(OverlayKind::List) => self.shown_items().len(),
            _ => 0,
        }
    }

    pub fn move_overlay(&mut self, delta: isize) {
        let len = self.overlay_len();
        if let Some(open) = &mut self.overlay {
            open.selected = step(open.selected, delta, len);
        }
        self.preview();
    }

    pub fn point_overlay(&mut self, at: usize) {
        if let Some(open) = &mut self.overlay {
            open.selected = at;
        }
        self.preview();
    }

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

    /// Wear the look under the cursor, to see it before choosing it.
    fn preview(&mut self) {
        let Some(open) = self.overlay.as_ref().filter(|open| open.kind == OverlayKind::Themes) else {
            return;
        };
        let look = self.themes().get(open.selected).copied().unwrap_or(open.before);
        self.theme.wear(look);
    }

    /// Choose a look for good, and write it down.
    pub fn keep_look(&mut self, look: Look) {
        self.theme.wear(look);
        let kept = self.write_down("look", &format!("\"{}\"", look.name()));
        self.status = format!("theme: {}{kept}", look.name());
    }

    /// The look after this one, for flipping through them in place.
    pub fn next_look(&mut self) {
        let at = Look::ALL.iter().position(|look| *look == self.theme.look()).unwrap_or(0);
        self.keep_look(Look::ALL[(at + 1) % Look::ALL.len()]);
    }

    pub fn toggle_scenery(&mut self) {
        self.theme.scenery = !self.theme.scenery;
        let on = self.theme.scenery;
        let kept = self.write_down("scenery", if on { "true" } else { "false" });
        self.status = format!("scenery is {}{kept}", if on { "on" } else { "off" });
    }

    fn write_down(&self, key: &str, value: &str) -> &'static str {
        let kept = self.theme_path.as_ref().is_some_and(|path| crate::theme::keep(path, key, value).is_ok());
        if kept { "" } else { ", for this run only" }
    }

    // where things were drawn, for the mouse

    pub(crate) fn mark(&self, area: Rect, hit: Hit) {
        self.hits.borrow_mut().push((area, hit));
    }

    pub fn hit(&self, x: u16, y: u16) -> Option<Hit> {
        self.hits.borrow().iter().rev().find(|(area, _)| area.contains((x, y).into())).map(|(_, hit)| *hit)
    }
}

fn step(at: usize, delta: isize, len: usize) -> usize {
    at.saturating_add_signed(delta).min(len.saturating_sub(1))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture;

    #[test]
    fn a_look_that_was_only_tried_on_comes_off() {
        let mut app = fixture::app();
        app.theme.wear(Look::Koi);
        app.open_overlay(OverlayKind::Themes);
        app.move_overlay(1);
        assert_eq!(app.theme.look(), Look::Tide);
        app.edit_query(|query| query.push_str("sunset"));
        assert_eq!(app.theme.look(), Look::Dusk);
        app.close_overlay();
        assert_eq!(app.theme.look(), Look::Koi);
    }

    #[test]
    fn the_switcher_puts_what_starts_with_the_words_first() {
        let mut app = fixture::app();
        app.open_overlay(OverlayKind::Switcher);
        app.edit_query(|query| query.push('a'));
        let places = app.places();
        let name = |place: &Place| match place {
            Place::Row(i) => app.rows[*i].name.clone(),
            Place::Person(id) => app.name_of(id).to_owned(),
        };
        let names: Vec<String> = places.iter().map(name).collect();
        assert!(names[0].starts_with('a'), "{names:?}");
        assert!(names.contains(&"general".to_owned()));
        assert_eq!(names.iter().filter(|name| *name == "alice").count(), 1, "{names:?}");
    }

    #[test]
    fn a_tab_shows_only_what_it_is_for_and_a_folded_section_only_its_name() {
        let mut app = fixture::app();
        app.show(Tab::Dms);
        assert!(app.order.iter().all(|stop| match stop {
            Stop::Row(i) => matches!(app.rows[*i].kind, RowKind::Dm | RowKind::GroupDm),
            Stop::Section(_) | Stop::View(_) => false,
        }));
        app.show(Tab::Home);
        let before = app.order.len();
        app.fold(0);
        assert_eq!(app.order.len(), before - app.sections[0].rows.len());
        assert!(app.order.contains(&Stop::Section(0)));
    }

    #[test]
    fn what_was_being_written_is_there_when_one_comes_back() {
        let mut app = fixture::app();
        app.draft.push_str("half a thought");
        let (here, other) = (app.open_id().unwrap().to_owned(), app.row_of("C1").unwrap());
        app.open(other);
        assert!(app.draft.is_empty() && !app.loaded);
        app.draft.push_str("another");
        app.go(&here);
        assert_eq!(app.draft.text(), "half a thought");
        assert!(app.loaded && !app.messages.is_empty(), "what was held is shown until the page comes");
        assert_eq!(app.outbox.last().unwrap().cmd, "history");
        app.retrace(true);
        assert_eq!((app.open_id(), app.draft.text()), (Some("C1"), "another"));
    }
}
