package main

// The commands the UI can ask for, implemented against one live session, plus
// the mapping from Slack's socket frames to our events. Everything Slack-shaped
// that the UI never sees is in this file or api.go.

import (
	"context"
	"crypto/rand"
	"encoding/hex"
	"encoding/json"
	"errors"
	"fmt"
	"net/url"
	"os"
	"path/filepath"
	"sort"
	"strconv"
	"strings"
	"sync"
	"time"
)

// needsIDs is the check every mutation makes before it reaches Slack. An empty id
// is a caller mistake, and Slack's answer to it is an error code that reads like a
// Slack problem: the reader goes looking at the session, the token, the network.
func needsIDs(ids ...string) error {
	for _, id := range ids {
		if id == "" {
			return errBadArgs
		}
	}
	return nil
}

var (
	errNoSuchWorkspace = errors.New("no such workspace")
	// The record is on disk and will not open: a different thing from a workspace nobody has
	// signed in to, and it needs a different sentence (review-log 329).
	errUnreadableSession = errors.New("the stored session for this workspace could not be read")
	errBadArgs           = errors.New("missing argument")
	errTooManyPeople     = errors.New("too many people for one conversation")
	errUnknownUpload     = errors.New("unknown upload id; begin it again")
)

// The sidebar's presence lookup: how many people, how many at a time, and how
// long the sidebar will wait for it.
const (
	sidebarPresenceMax  = 50
	maxCachedPresence   = 500
	presenceWorkers     = 5
	sidebarPresenceWait = 5 * time.Second

	// Presence changes slowly and users.getPresence is a rate-limited call, so a
	// sidebar that is redrawn often must not ask again for the same people. One
	// minute is short enough to be honest about someone going away.
	presenceTTL = time.Minute
)

// sidebarSection is one heading in the sidebar. ID is Slack's channel_section_id,
// which is what `channels_page` needs to page a section; Kind is Slack's type said
// in the words the UI spec uses. Collapsed used to be here and nothing ever set it,
// so it answered "not collapsed" for every section forever - whether a section is
// folded is the UI's own state, not something Slack's web session reports.
type sidebarSection struct {
	ID         string   `json:"id,omitempty"`
	Name       string   `json:"name"`
	Kind       string   `json:"kind"`
	ChannelIDs []string `json:"channel_ids"`
}

// sectionKind turns Slack's section type into the word the UI draws by. An unknown
// type is "other" rather than a guess, because a heading in the wrong group is worse
// than a heading in the last group.
func sectionKind(t string) string {
	switch t {
	case "standard":
		return "standard"
	case "direct_messages", "dm":
		return "dm"
	case "stars":
		return "stars"
	case "slack_connect", "connect":
		return "connect"
	case "agents":
		return "agents"
	}
	return "other"
}

type sidebarChannel struct {
	ID   string `json:"id"`
	Name string `json:"name"`
	Kind string `json:"kind"`
	// User is the person a DM row stands for, empty on a channel. Without it the client cannot
	// match a `presence_changed` event to the row it belongs to (review-log 515).
	User     string `json:"user"`
	Unread   int    `json:"unread"`
	Mention  int    `json:"mention"`
	Muted    bool   `json:"muted"`
	Presence string `json:"presence"`
}

// sidebarMe is who this workspace is signed in as, from the session record.
type sidebarMe struct {
	UserID   string `json:"user_id"`
	UserName string `json:"user_name"`
	TeamID   string `json:"team_id"`
	TeamName string `json:"team_name"`
	Presence string `json:"presence"`
}

type sidebarPayload struct {
	Me       sidebarMe        `json:"me"`
	Sections []sidebarSection `json:"sections"`
	Channels []sidebarChannel `json:"channels"`
}

// wireMessage is what the UI gets for one message. Everything a message row
// draws is in here: the message list must not need a second request per row to
// know that something was edited, reacted to, or had a file attached.
type wireMessage struct {
	TS          string         `json:"ts"`
	UserID      string         `json:"user_id,omitempty"`
	UserName    string         `json:"user_name,omitempty"`
	Text        string         `json:"text"`
	ThreadTS    string         `json:"thread_ts,omitempty"`
	ReplyCount  int            `json:"reply_count,omitempty"`
	ReplyUsers  []string       `json:"reply_users,omitempty"`
	LatestReply string         `json:"latest_reply,omitempty"`
	Subtype     string         `json:"subtype,omitempty"`
	EditedTS    string         `json:"edited_ts,omitempty"`
	Reactions   []wireReaction `json:"reactions,omitempty"`
	Files       []wireFile     `json:"files,omitempty"`
	// Blocks is how many of the message's blocks are interactive - a button, a select, an actions
	// row. A terminal cannot press one, so the row says so in a line of its own rather than drawing
	// a button that does nothing; the blocks themselves are GUI furniture and are not shipped
	// (review-log 393).
	Blocks int `json:"blocks,omitempty"`
	// Cards: link previews and bot attachments, capped. A message with none
	// carries no field at all.
	Cards []wireCard `json:"cards,omitempty"`
	// Deleted, System, Pinned and Permalink are derived from the message Slack
	// already sent, not asked for: a tombstone carries no text, a system row is
	// not something a person typed, pinned_to is on the message, and a permalink
	// is built from the workspace domain rather than fetched per row.
	Deleted   bool   `json:"deleted,omitempty"`
	System    bool   `json:"is_system,omitempty"`
	Pinned    bool   `json:"pinned,omitempty"`
	Permalink string `json:"permalink,omitempty"`
}

// wireCard is a link preview or a bot card, already flattened. Anything Slack
// only means for a GUI (fields, buttons, colours) is dropped rather than shipped
// to a UI that cannot draw it.
type wireCard struct {
	Title   string `json:"title,omitempty"`
	Link    string `json:"link,omitempty"`
	Text    string `json:"text,omitempty"`
	Service string `json:"service,omitempty"`
	Image   string `json:"image,omitempty"`
}

// wireReaction keeps the names resolved, because a row of raw user ids is not
// what the screen shows.
type wireReaction struct {
	Name  string   `json:"name"`
	Count int      `json:"count"`
	Users []string `json:"users"`
}

// wireDraft is one cloud draft as the composer needs it. The page used to call this
// a `key` plus `files`; the key is the channel and thread, and the files a draft
// carries are Slack's own file ids, which this client does not keep.
type wireDraft struct {
	ID        string `json:"id"`
	ChannelID string `json:"channel_id,omitempty"`
	ThreadTS  string `json:"thread_ts,omitempty"`
	Text      string `json:"text"`
	Created   int64  `json:"created"`
	Updated   string `json:"updated,omitempty"`
}

// wireFile is the file as the message list needs it: no bytes, just enough to
// draw a chip or ask for the thumbnail.
type wireFile struct {
	ID       string `json:"id"`
	Name     string `json:"name"`
	Mimetype string `json:"mimetype"`
	Size     int64  `json:"size"`
	Width    int    `json:"width,omitempty"`
	Height   int    `json:"height,omitempty"`
	Thumb    string `json:"thumb,omitempty"`
	URL      string `json:"url,omitempty"`
}

type historyPayload struct {
	ChannelID    string        `json:"channel_id"`
	Messages     []wireMessage `json:"messages"`
	NextCursor   string        `json:"next_cursor,omitempty"`
	ReachedStart bool          `json:"reached_start"`
}

// sidebar builds the whole sidebar in two calls plus one optional one. Slack's
// own web client does the same: boot for the directory, counts for the badges.
// Presence for the DM rows is a bounded extra on top, see fillPresence.
func (m *manager) sidebar(teamID string) (sidebarPayload, error) {
	l := m.get(teamID)
	if l == nil {
		return sidebarPayload{}, errNoSuchWorkspace
	}
	ctx, cancel := context.WithTimeout(context.Background(), 30*time.Second)
	defer cancel()

	boot, err := l.api.clientUserBoot(ctx)
	if err != nil {
		return sidebarPayload{}, err
	}
	// Counts are normally primed by connect. If they are not (a sidebar drawn
	// before connect, or after a reconnect that cleared them), fetch them here:
	// a sidebar with no badges is worse than one extra request, and the request
	// is the one the screen needs anyway.
	if !l.cache.hasCounts() {
		if cs, err := l.api.clientCounts(ctx); err == nil {
			l.cache.putCounts(cs)
		}
	}
	names := l.userNames(ctx)

	out := sidebarPayload{}
	seen := make(map[string]bool, len(boot.Channels)+len(boot.IMs))
	people := map[string][]string{} // DM or group DM id -> who is in it
	chNames := map[string]string{}  // the names worth keeping, see channelName

	add := func(c bootChannel) {
		if c.IsArchived || seen[c.ID] || c.ID == "" {
			return
		}
		seen[c.ID] = true
		known := c.Name
		if c.IsIM {
			known = names[c.User]
		}
		if known != "" && len(chNames) < maxCachedChannelIDs {
			chNames[c.ID] = known
		}
		name := c.Name
		switch {
		case c.IsIM:
			// Boot already says which conversations are DMs, so the notifier
			// knows them from the first sidebar instead of only after someone
			// opens one. A DM from somebody new used to arrive with no reason and
			// so no notification at all.
			l.setChannelKind(c.ID, "dm")
			people[c.ID] = []string{c.User}
			if n, ok := names[c.User]; ok {
				name = n
			} else if row, ok := l.cache.user(c.User); ok && row != nil {
				// The sidebar's own list is capped at maxUserNames, but `person` and
				// `people` resolve anyone by id and cache the row. A DM with somebody
				// past that cap used to show their id while this session already knew
				// their name.
				if n, ok := row["display_name"].(string); ok && n != "" {
					name = n
				}
			} else {
				name = c.User
			}
		case c.IsMpIM:
			l.setChannelKind(c.ID, "mpdm")
			people[c.ID] = c.Members
			if name == "" {
				name = "group"
			}
		case c.IsPrivate || c.IsGroup:
			// private, or a private group: channelKind says which
		}
		kind := channelKind(c.IsIM, c.IsMpIM, c.IsPrivate, c.IsGroup)
		un := l.cache.unreadFor(c.ID)
		out.Channels = append(out.Channels, sidebarChannel{
			ID:       c.ID,
			Name:     name,
			Kind:     kind,
			User:     c.User,
			Unread:   boolToInt(un.HasUnreads),
			Mention:  un.MentionCount,
			Muted:    un.Muted,
			Presence: "unknown",
		})
	}
	for _, c := range boot.Channels {
		add(c)
	}
	for _, c := range boot.IMs {
		add(c)
	}
	l.nameMu.Lock()
	l.chNames = chNames
	l.nameMu.Unlock()

	// Sections come from Slack when it answers; the fallback keeps the sidebar
	// usable on a workspace where that endpoint is unavailable.
	if secs, err := l.api.channelSections(ctx); err == nil && len(secs.Sections) > 0 {
		for _, s := range secs.Sections {
			ids := make([]string, 0, len(s.Page.ChannelIDs))
			for _, id := range s.Page.ChannelIDs {
				if seen[id] {
					ids = append(ids, id)
				}
			}
			if len(ids) == 0 {
				continue
			}
			out.Sections = append(out.Sections, sidebarSection{ID: s.ID, Name: s.Name, Kind: sectionKind(s.Type), ChannelIDs: ids})
		}
	}
	if len(out.Sections) == 0 {
		var chans, dms []string
		for _, c := range out.Channels {
			if c.Kind == "dm" || c.Kind == "group_dm" {
				dms = append(dms, c.ID)
			} else {
				chans = append(chans, c.ID)
			}
		}
		if len(chans) > 0 {
			out.Sections = append(out.Sections, sidebarSection{Name: "Channels", Kind: "standard", ChannelIDs: chans})
		}
		if len(dms) > 0 {
			out.Sections = append(out.Sections, sidebarSection{Name: "Direct messages", Kind: "dm", ChannelIDs: dms})
		}
	}
	l.fillPresence(out.Channels, people)
	out.Me = sidebarMe{
		UserID: l.rec.UserID, UserName: l.rec.UserName,
		TeamID: l.rec.TeamID, TeamName: l.rec.TeamName,
		Presence: l.ownPresence(),
	}
	// Slack's counts are now in hand, so the local hints have done their job.
	// Keeping them would let a badge survive a refresh that says it is gone.
	m.notifier(l).clearHints("")
	return out, nil
}

// forgetChannelName drops one cached name. A rename arrives as a socket frame that
// carries the new name in a nested field this sidecar does not read, so the honest
// move is to forget the old one: the next sidebar is told the new name by Slack,
// and until then channelName returns empty and the UI shows the id rather than a
// name that is no longer true.
func (l *live) forgetChannelName(id string) {
	l.nameMu.Lock()
	defer l.nameMu.Unlock()
	delete(l.chNames, id)
}

// channelName is what the last boot called a conversation, or empty when no boot
// has been fetched or it did not name this one. It never asks Slack.
func (l *live) channelName(id string) string {
	l.nameMu.Lock()
	defer l.nameMu.Unlock()
	return l.chNames[id]
}

// userName is a person's name from the users cache, or from the sidebar's own
// list, or empty when neither knows them. It never asks Slack.
func (l *live) userName(id string) string {
	if row, _ := l.cache.user(id); row != nil {
		if name, _ := row["display_name"].(string); name != "" {
			return name
		}
	}
	l.nameMu.Lock()
	defer l.nameMu.Unlock()
	return l.names[id]
}

// ownPresence is our presence if this session already holds a fresh answer. It
// never asks Slack: a header line is not worth a rate-limited request.
func (l *live) ownPresence() string {
	l.presMu.Lock()
	defer l.presMu.Unlock()
	if e, ok := l.pres[l.rec.UserID]; ok && e.state != "" && time.Since(e.at) < presenceTTL {
		return e.state
	}
	return "unknown"
}

// fillPresence sets presence on the DM and group DM rows. Slack has no batched
// endpoint, so this is one users.getPresence per person, capped: DMs first, then
// group members with whatever is left. It is best effort. A row whose people are
// past the cap, or whose request failed, stays "unknown".
func (l *live) fillPresence(rows []sidebarChannel, people map[string][]string) {
	var users []string
	picked := map[string]bool{}
	for _, kind := range []string{"dm", "group_dm"} {
		for _, row := range rows {
			if row.Kind != kind {
				continue
			}
			for _, u := range people[row.ID] {
				// Our own presence says nothing about a group.
				if u == "" || picked[u] || (kind == "group_dm" && u == l.rec.UserID) {
					continue
				}
				if len(users) < sidebarPresenceMax {
					picked[u] = true
					users = append(users, u)
				}
			}
		}
	}
	if len(users) == 0 {
		return
	}

	state := l.presenceOf(users)
	for i := range rows {
		switch rows[i].Kind {
		case "dm":
			if p := state[people[rows[i].ID][0]]; p != "" {
				rows[i].Presence = p
			}
		case "group_dm":
			rows[i].Presence = groupPresence(people[rows[i].ID], l.rec.UserID, state)
		}
	}
}

// groupPresence is active when anyone else in the group is, away when everyone
// else is known to be, and unknown otherwise.
func groupPresence(members []string, self string, state map[string]string) string {
	out := "unknown"
	missing := false
	for _, u := range members {
		if u == self {
			continue
		}
		switch state[u] {
		case "active":
			return "active"
		case "":
			missing = true
		default:
			out = "away"
		}
	}
	if missing {
		return "unknown"
	}
	return out
}

// presenceOf asks for each user's presence, a few at a time, because fifty
// requests end to end would hold up the command loop. A rate limit or a dead
// session drops the rest of the batch; any other failure costs one user.
func (l *live) presenceOf(users []string) map[string]string {
	out := make(map[string]string, len(users))
	ask := make([]string, 0, len(users))
	now := time.Now()
	l.presMu.Lock()
	if l.pres == nil {
		l.pres = make(map[string]presenceEntry)
	}
	for _, u := range users {
		if e, ok := l.pres[u]; ok && now.Sub(e.at) < presenceTTL {
			out[u] = e.state
			continue
		}
		ask = append(ask, u)
	}
	l.presMu.Unlock()
	if len(ask) == 0 {
		return out
	}
	users = ask

	ctx, cancel := context.WithTimeout(context.Background(), sidebarPresenceWait)
	defer cancel()

	queue := make(chan string, len(users))
	for _, u := range users {
		queue <- u
	}
	close(queue)

	var mu sync.Mutex
	var wg sync.WaitGroup
	for i := 0; i < presenceWorkers; i++ {
		wg.Add(1)
		go func() {
			defer wg.Done()
			for u := range queue {
				if ctx.Err() != nil {
					return
				}
				info, err := l.api.userPresence(ctx, u)
				if errors.Is(err, errRateLimited) || errors.Is(err, errSessionDead) || errors.Is(err, errNotAJSON) {
					cancel()
					return
				}
				if err != nil {
					continue
				}
				mu.Lock()
				out[u] = info.Presence
				mu.Unlock()
				l.presMu.Lock()
				if len(l.pres) >= maxCachedPresence {
					for k := range l.pres {
						delete(l.pres, k)
						break
					}
				}
				l.pres[u] = presenceEntry{state: info.Presence, at: time.Now()}
				l.presMu.Unlock()
			}
		}()
	}
	wg.Wait()
	return out
}

// setPresence records a presence that arrived on the socket. Without it the
// sidebar answers from the value it cached before the change, so the dot the UI
// just moved goes back the way it was on the next redraw, and the person looks
// like they came back online when they did not.
func (l *live) setPresence(user, state string) {
	if user == "" || state == "" {
		return
	}
	l.presMu.Lock()
	defer l.presMu.Unlock()
	if l.pres == nil {
		l.pres = make(map[string]presenceEntry)
	}
	if _, known := l.pres[user]; !known && len(l.pres) >= maxCachedPresence {
		for k := range l.pres {
			delete(l.pres, k)
			break
		}
	}
	l.pres[user] = presenceEntry{state: state, at: time.Now()}
}

func boolToInt(b bool) int {
	if b {
		return 1
	}
	return 0
}

// maxUserNames is how many members users.list is asked for, once per session, to
// name the DMs in the sidebar. It is a cap, not a page: the call does not walk a
// cursor, so on a workspace bigger than this a DM with somebody past the first
// members shows the id instead of the name. The comment here used to call it "one
// paged call", which it never was.
const maxUserNames = 200

// userNames resolves DM names once per session. One call, capped at maxUserNames,
// and a failure is not fatal: a DM shows its id rather than not showing at all.
func (l *live) userNames(ctx context.Context) map[string]string {
	l.nameMu.Lock()
	known := l.names
	l.nameMu.Unlock()
	if known != nil {
		return known
	}
	// Filled before it is shared: the socket reads this map to name a sender.
	names := map[string]string{}
	defer func() {
		l.nameMu.Lock()
		l.names = names
		l.nameMu.Unlock()
	}()
	var page struct {
		Members []struct {
			ID       string `json:"id"`
			Name     string `json:"name"`
			RealName string `json:"real_name"`
			Profile  struct {
				DisplayName string `json:"display_name"`
			} `json:"profile"`
		} `json:"members"`
	}
	if err := l.api.call(ctx, "users.list", url.Values{"limit": {strconv.Itoa(maxUserNames)}}, &page); err != nil {
		return names
	}
	for _, u := range page.Members {
		n := u.Profile.DisplayName
		if n == "" {
			n = u.RealName
		}
		if n == "" {
			n = u.Name
		}
		names[u.ID] = n
	}
	return names
}

// settledPage asks Slack for a page, and once more when `told` moved while the first was on
// its way. That one may be from before what was told, and the UI has been sent it already: a
// message would be missing from the page, and a reaction of our own would take the count back
// by one, and Slack's echo would not put it right, because the UI knows it as told (review-log
// 718, 719). It answers the count the page goes with, for putSince. If the second is refused
// the first is still a page to read, and the count says that it is not one to keep.
func (l *live) settledPage(told func() int, ask func() (historyPage, error)) (historyPage, int, error) {
	seen := told()
	page, err := ask()
	now := told()
	if err != nil || now == seen {
		return page, seen, err
	}
	if again, err := ask(); err == nil {
		return again, now, nil
	}
	return page, seen, nil
}

// history returns one page, newest first from Slack, oldest first to the UI.
func (m *manager) history(teamID, channelID, cursor string, limit int, oldest, latest string) (historyPayload, error) {
	l := m.get(teamID)
	if l == nil {
		return historyPayload{}, errNoSuchWorkspace
	}
	ctx, cancel := context.WithTimeout(context.Background(), 30*time.Second)
	defer cancel()

	if l.pages == nil {
		l.pages = newPageCache()
	}
	// A page we fetched moments ago is served from memory: switching back to a
	// channel must not cost a request, and Slack counts them.
	plain := cursor == "" && oldest == "" && latest == ""
	if plain {
		if cp, ok := l.pages.get(channelID, pageTTL); ok {
			out := historyPayload{ChannelID: channelID, Messages: cp.messages, NextCursor: cp.cursor, ReachedStart: cp.reachedStart}
			return out, nil
		}
	}

	// The last page of a channel has to have everything that was told about the channel. An
	// older one is not where a new message goes, so it is asked for again only for a reaction
	// of our own.
	var asked *pageAsk
	told := l.pages.reactions
	if plain {
		asked = l.pages.asking(channelID)
		defer l.pages.answered(asked)
		told = func() int { return l.pages.told(asked) }
	}
	page, seen, err := l.settledPage(told, func() (historyPage, error) {
		return l.api.history(ctx, channelID, cursor, limit, oldest, latest)
	})
	if err != nil {
		return historyPayload{}, err
	}
	out := historyPayload{ChannelID: channelID, NextCursor: page.ResponseMetadata.NextCursor}
	link := permalinkBase(l.rec.TeamDomain, channelID)
	out.Messages = make([]wireMessage, 0, len(page.Messages))
	for _, msg := range page.Messages {
		out.Messages = append(out.Messages, toWireMessage(msg, link))
	}
	sort.Slice(out.Messages, func(i, j int) bool { return out.Messages[i].TS < out.Messages[j].TS })
	out.ReachedStart = !page.HasMore && page.ResponseMetadata.NextCursor == ""
	// Only the unbounded last page is cached: a range page answers a different
	// question and must not be handed back as if it were the channel.
	if plain {
		l.pages.putSince(asked, seen, cachedPage{messages: out.Messages, cursor: out.NextCursor, at: time.Now(), reachedStart: out.ReachedStart})
	}
	return out, nil
}

// isSystemSubtype says whether a subtype is a row Slack generated rather than
// something a person typed. The subtypes below carry somebody's content: a bot
// posting, a reply broadcast into the channel, a file share, an /me, a message
// reply. Everything else with a subtype is a join, a topic change, an archive -
// the UI draws those as a notice, not as a message.
func isSystemSubtype(subtype string) bool {
	if subtype == "" {
		return false
	}
	switch subtype {
	case "bot_message", "thread_broadcast", "reply_broadcast", "file_share", "me_message", "message_reply":
		return false
	}
	return true
}

// permalinkBase is the part of a message link that depends only on the
// workspace and the channel: https://<team>.slack.com/archives/<channel>/p
// chat.getPermalink answers the same link, but asking it per row is one request
// per message on the hottest path in the client. An empty base means the stored
// session has no domain, and the row then carries no link rather than a guessed
// one - the `permalink` command is still there for a canonical link.
func permalinkBase(teamDomain, channelID string) string {
	if teamDomain == "" || channelID == "" {
		return ""
	}
	return "https://" + teamDomain + ".slack.com/archives/" + channelID + "/p"
}

// permalinkTS turns a Slack ts into the digits a permalink uses: 1700000000.0001
// becomes 1700000000000100, with the fraction padded to six digits the way Slack
// pads it.
func permalinkTS(ts string) string {
	whole, frac, ok := strings.Cut(ts, ".")
	if !ok {
		return ts
	}
	for len(frac) < 6 {
		frac += "0"
	}
	return whole + frac
}

// channelKind says what a conversation is, from the flags Slack sends. One function
// because two places answered this differently: the sidebar said "channel", "private",
// "dm" and "group_dm", while the channel page sent a `private` boolean and no kind at
// all, so a UI had to combine three flags itself and would get it wrong in one place
// and right in another.
func channelKind(isIM, isMpim, isPrivate, isChannel bool) string {
	switch {
	case isIM:
		return "dm"
	case isMpim:
		return "group_dm"
	case isPrivate:
		return "private"
	}
	return "channel"
}

// channelRowOf is one channel as `channels_page` and the header get it. It is one
// function so the page can be diffed against it: `protocol.md` described a kind, a
// shared flag, a created time, a section id and a nested unread object that were never
// sent, and it never mentioned pins or bookmarks at all - a header written from the
// page would have shown no pin count.
func channelRowOf(c channelRow) map[string]interface{} {
	return map[string]interface{}{
		"id": c.ID, "name": c.Name, "user": c.User,
		"kind":    channelKind(c.IsIm, c.IsMpim, c.IsPrivate, c.IsChannel),
		"private": c.IsPrivate, "member": c.IsMember, "archived": c.IsArchived,
		"members": c.NumMembers, "topic": c.Topic.Value, "purpose": c.Purpose.Value,
	}
}

// liveMessageData is the payload of a message that arrived over the socket: the row
// toWireMessage built, with the channel it belongs to added. Marshalling the struct
// rather than copying its fields by hand is the point - a field added to the row
// appears on the live event the same day, instead of being remembered. The workspace
// is on it because every connected one sends to the same client, which shows only one
// of them (review-log 705).
func liveMessageData(teamID, channel string, w wireMessage) map[string]interface{} {
	data := map[string]interface{}{}
	if raw, err := json.Marshal(w); err == nil {
		_ = json.Unmarshal(raw, &data)
	}
	data["team_id"] = teamID
	data["channel_id"] = channel
	return data
}

// interactiveBlocks counts the blocks a terminal cannot answer: a button, a select, an overflow
// menu, a checkbox set, or an actions row. A message whose blocks are all text needs no line about
// them, and a count is all the row draws with - the blocks themselves are GUI furniture this
// sidecar drops rather than ships, because a client that cannot press a button has no use for the
// button's label (review-log 393). The check is on the raw JSON with its spaces removed rather than
// on a decoded tree, because a block can nest anything and one unexpected shape must cost nothing:
// a block that does not parse as JSON is simply not counted.
func interactiveBlocks(blocks []json.RawMessage) int {
	n := 0
	for _, b := range blocks {
		s := strings.ReplaceAll(string(b), " ", "")
		for _, mark := range []string{`"accessory"`, `"type":"button"`, `"type":"actions"`,
			`"type":"overflow"`, `"type":"static_select"`, `"type":"checkboxes"`, `"type":"radio_buttons"`} {
			if strings.Contains(s, mark) {
				n++
				break
			}
		}
	}
	return n
}

// toWireMessage is the one place a Slack message becomes a UI message. Names are
// left to the UI's user table: the sidecar does not spend a request per row
// resolving them, and the sidebar has already given it the names it shows.
func toWireMessage(msg slackMessage, permalinkBase string) wireMessage {
	w := wireMessage{
		TS:          msg.TS,
		UserID:      msg.User,
		Text:        msg.Text,
		ThreadTS:    msg.ThreadTS,
		ReplyCount:  msg.ReplyCount,
		ReplyUsers:  msg.ReplyUsers,
		LatestReply: msg.LatestReply,
		Subtype:     msg.Subtype,
	}
	w.Deleted = msg.Subtype == "tombstone"
	if w.Deleted {
		// A deleted message must not carry its text, whatever Slack left in it.
		w.Text = ""
	}
	w.System = isSystemSubtype(msg.Subtype)
	w.Pinned = len(msg.PinnedTo) > 0
	w.Blocks = interactiveBlocks(msg.Blocks)
	if permalinkBase != "" && msg.TS != "" {
		w.Permalink = permalinkBase + permalinkTS(msg.TS)
	}
	if msg.Edited != nil {
		w.EditedTS = msg.Edited.TS
	}
	if msg.BotID != "" && w.UserID == "" {
		// An app message with no user: the UI still needs something to show, and
		// the bot id is honest about what it is.
		w.UserID = msg.BotID
	}
	if len(msg.Reactions) > 0 {
		w.Reactions = make([]wireReaction, 0, len(msg.Reactions))
		for _, r := range msg.Reactions {
			w.Reactions = append(w.Reactions, wireReaction{Name: r.Name, Count: r.Count, Users: r.Users})
		}
	}
	if len(msg.Attachments) > 0 {
		// Four is enough for any real message and stops a bot that posts twenty
		// cards from bloating one row in the store.
		n := len(msg.Attachments)
		if n > 4 {
			n = 4
		}
		w.Cards = make([]wireCard, 0, n)
		for _, a := range msg.Attachments[:n] {
			c := wireCard{
				Title: a.Title, Link: a.TitleLink, Text: a.Text,
				Service: a.ServiceName,
			}
			if c.Link == "" {
				c.Link = a.FromURL
			}
			if a.ImageURL != "" {
				c.Image = a.ImageURL
			} else {
				c.Image = a.ThumbURL
			}
			if c.Title == "" && c.Text == "" && c.Image == "" {
				// nothing drawable: fall back to the one field Slack always sends
				c.Text = a.Fallback
			}
			w.Cards = append(w.Cards, c)
		}
	}
	if len(msg.Files) > 0 {
		w.Files = make([]wireFile, 0, len(msg.Files))
		for _, f := range msg.Files {
			thumb := f.Thumb
			if thumb == "" {
				thumb = f.Thumb64
			}
			w.Files = append(w.Files, wireFile{
				ID: f.ID, Name: f.Name, Mimetype: f.Mimetype, Size: f.Size,
				Width: f.Width, Height: f.Height,
				Thumb: thumb, URL: f.URL,
			})
		}
	}
	return w
}

// send posts a message. The client id is the UI's if it sent one, otherwise
// generated here, and it is what makes a retry safe.
func (m *manager) send(teamID, channelID, text, threadTS, clientID string, broadcast bool) (map[string]interface{}, error) {
	l := m.get(teamID)
	if l == nil {
		return nil, errNoSuchWorkspace
	}
	if err := needsIDs(channelID); err != nil {
		return nil, err
	}
	if strings.TrimSpace(text) == "" {
		return nil, errors.New("nothing to send")
	}
	if clientID == "" {
		clientID = newClientID()
	}
	ctx, cancel := context.WithTimeout(context.Background(), 30*time.Second)
	defer cancel()

	rep, err := l.api.postMessage(ctx, channelID, text, threadTS, clientID, broadcast)
	if err != nil {
		m.emit("send_result", map[string]interface{}{
			"team_id":    teamID,
			"client_id":  clientID,
			"channel_id": channelID,
			"error":      err.Error(),
		})
		return nil, err
	}
	// Replying into a thread makes you a participant, so later replies there
	// notify. The follow is kept locally; Slack already treats you as a
	// participant and does not need the subscription call for this.
	if threadTS != "" {
		m.notifier(l).follow(threadKey(rep.Channel, threadTS), true)
	}
	// The cached page for this channel was fetched before this message existed.
	// The socket echo usually drops it a moment later, but the echo is exactly
	// what is missing when the socket is reconnecting, and then reopening the
	// channel showed it without the message just sent.
	if l.pages != nil {
		l.pages.drop(rep.Channel)
	}
	m.emit("send_result", map[string]interface{}{
		"team_id":    teamID,
		"client_id":  clientID,
		"channel_id": rep.Channel,
		"ts":         rep.TS,
	})
	return map[string]interface{}{"client_id": clientID, "ts": rep.TS}, nil
}

func newClientID() string {
	b := make([]byte, 16)
	_, _ = rand.Read(b)
	return hex.EncodeToString(b)
}

// tsField is a Slack timestamp that may arrive as a string or a number. One
// wrong type used to fail the whole parse and take every other field of the frame
// with it, which is the same shape of bug as the object-in-a-string-field one.
type tsField string

func (t *tsField) UnmarshalJSON(b []byte) error {
	if len(b) == 0 {
		return nil
	}
	if b[0] == '"' {
		var s string
		if err := json.Unmarshal(b, &s); err != nil {
			return err
		}
		*t = tsField(s)
		return nil
	}
	var n json.Number
	if err := json.Unmarshal(b, &n); err != nil {
		return err
	}
	*t = tsField(n.String())
	return nil
}

// socketFrame is one frame from Slack's socket: a message plus the few fields only
// events carry - the channel, a presence, the latest reply on a channel. It decodes
// through slackMessage's field-by-field decoder, so an odd field costs that field and
// not the frame, and a frame's message fields are then exactly the fields a fetched
// page row has, which is what lets the live event carry the same row.
type socketFrame struct {
	slackMessage
	Channel   string  `json:"channel"`
	ChannelID string  `json:"channel_id"`
	Latest    tsField `json:"latest"`
	Presence  string  `json:"presence"`
}

func (f *socketFrame) UnmarshalJSON(b []byte) error {
	var fields map[string]json.RawMessage
	if err := json.Unmarshal(b, &fields); err != nil {
		return err
	}
	f.Channel = rawString(fields["channel"])
	f.ChannelID = rawString(fields["channel_id"])
	f.Presence = rawString(fields["presence"])
	_ = json.Unmarshal(fields["latest"], &f.Latest)
	return json.Unmarshal(b, &f.slackMessage)
}

// dispatch turns one socket frame into one UI event. Unknown types are dropped
// quietly: Slack adds them all the time and none of them should stop the socket.
func (m *manager) dispatch(teamID string, f frame) {
	payload := f.Payload
	if len(payload) == 0 {
		payload = f.raw
	}
	var base socketFrame
	if err := json.Unmarshal(payload, &base); err != nil {
		// One field of an unexpected type used to drop the whole frame. Slack's
		// envelope is not a schema: user_change carries `user` as an object and
		// channel_rename carries `channel` as an object, and both failed to parse
		// into this struct, so the frame vanished before the switch that knows
		// what to do with it. Take the two fields that are always strings and
		// carry on; a frame that will not even give those is the only one worth
		// dropping.
		var loose struct {
			Type    string `json:"type"`
			Subtype string `json:"subtype"`
		}
		if err := json.Unmarshal(payload, &loose); err != nil || loose.Type == "" {
			return
		}
		base.Type, base.Subtype = loose.Type, loose.Subtype
	}
	channel := base.Channel
	if channel == "" {
		channel = base.ChannelID
	}

	switch base.Type {
	case "message":
		if base.Subtype == "message_changed" || base.Subtype == "message_deleted" {
			// The ts of the message that changed is nested, and a deleted one is
			// named deleted_ts. The frame's own ts is when Slack told us, which is
			// a different message as far as the UI is concerned: it drew the change
			// against a ts that does not exist and left the old text on screen.
			var sub struct {
				DeletedTS string `json:"deleted_ts"`
				Message   struct {
					TS   string `json:"ts"`
					Text string `json:"text"`
				} `json:"message"`
			}
			_ = json.Unmarshal(payload, &sub)
			ts := sub.Message.TS
			if sub.DeletedTS != "" {
				ts = sub.DeletedTS
			}
			if ts == "" {
				ts = base.TS
			}
			if l := m.get(teamID); l != nil && l.pages != nil && channel != "" {
				l.pages.drop(channel)
			}
			data := map[string]interface{}{
				"team_id": teamID, "channel_id": channel, "ts": ts, "subtype": base.Subtype,
			}
			// An edit carries the new text, the same field the edit command emits,
			// so the row can be redrawn without fetching the page again. A delete
			// carries the old text in previous_message, which the UI does not want.
			if base.Subtype == "message_changed" && sub.Message.Text != "" {
				data["text"] = sub.Message.Text
			}
			m.emit("message_changed", data)
			return
		}
		// A bot_message is an app's post, and it is most of what some channels
		// carry. It used to be dropped here while conversations.history showed it,
		// so an app's message appeared only after the user refreshed the channel.
		if base.Subtype != "" && base.Subtype != "thread_broadcast" && base.Subtype != "file_share" && base.Subtype != "bot_message" {
			return
		}
		// An app's message has a bot_id and sometimes no user, the same rule
		// toWireMessage applies to history.
		user := base.User
		if user == "" && base.BotID != "" {
			user = base.BotID
		}
		// The live row is the row history draws, plus the channel it belongs to.
		// It was built by hand here with five fields, so a file, a card, a pin or a
		// link was on the fetched row and missing from the row that arrived while
		// the user was looking at the channel. One constructor now, not two.
		link := ""
		if l := m.get(teamID); l != nil {
			link = permalinkBase(l.rec.TeamDomain, channel)
		}
		// The cached page for this channel is now stale by exactly one message. Before the
		// event, as everywhere: after it, a page could be served from memory without a message
		// the UI had already drawn (review-log 719).
		if l := m.get(teamID); l != nil && l.pages != nil && channel != "" {
			l.pages.drop(channel)
		}
		m.emit("message_new", liveMessageData(teamID, channel, toWireMessage(base.slackMessage, link)))
		m.note(teamID, channel, base.TS, user, base.Text, base.ThreadTS)
	case "message_changed":
		if l := m.get(teamID); l != nil && l.pages != nil && channel != "" {
			l.pages.drop(channel)
		}
		m.emit("message_changed", map[string]interface{}{"team_id": teamID, "channel_id": channel, "ts": base.TS})
	case "message_deleted":
		if l := m.get(teamID); l != nil && l.pages != nil && channel != "" {
			l.pages.drop(channel)
		}
		m.emit("message_deleted", map[string]interface{}{"team_id": teamID, "channel_id": channel, "ts": base.TS})
	case "reaction_added", "reaction_removed":
		// A reaction frame carries the message it is about one level down, in
		// item: {type, channel, ts}. Reading the flat fields gave every reaction an
		// empty channel and an empty ts, so the UI had nothing to put it against.
		var nested struct {
			Reaction string `json:"reaction"`
			Item     struct {
				Channel string `json:"channel"`
				TS      string `json:"ts"`
			} `json:"item"`
		}
		_ = json.Unmarshal(payload, &nested)
		ch, ts := nested.Item.Channel, nested.Item.TS
		if ch == "" {
			ch = channel
		}
		if ts == "" {
			ts = base.TS
		}
		// emoji, the same key the react command emits: without it the UI knows a
		// reaction changed but not which one, so somebody else's thumbsup could
		// only be drawn as a reload. user_id, because the client marks its own and has
		// to know the echo of one it already drew (review-log 713).
		// The cached page can have the counts from before, so it is given this one. One of our
		// own is counted as well, and before the event as in react: the echo can be the first
		// the UI hears of it, and for one made on another device it is the only one
		// (review-log 718, 719).
		added := base.Type == "reaction_added"
		k := reactionKey{channel: ch, ts: ts, name: canonEmoji(nested.Reaction)}
		l, settle := m.get(teamID), false
		if l != nil && ch != "" {
			ours := base.User != "" && base.User == l.rec.UserID
			if l.pages != nil {
				l.pages.echoed(ch, ts, nested.Reaction, base.User, added, ours)
			}
			settle = l.reacts.told(k, added, ours)
		}
		m.emit("reactions_changed", map[string]interface{}{
			"team_id": teamID, "channel_id": ch, "ts": ts, "emoji": nested.Reaction,
			"action": strings.TrimPrefix(base.Type, "reaction_"), "user_id": base.User,
		})
		if settle {
			go m.settleReactions(teamID, l, k)
		}
	case "user_change", "team_join", "channel_rename", "channel_archive", "channel_unarchive":
		// These carry their subject one level down, so the flat parse above
		// cannot read it. The cache is what goes stale: a renamed channel keeps
		// its old name in a cached page, and a changed profile is served from
		// memory for the rest of the session.
		var nested struct {
			User struct {
				ID string `json:"id"`
			} `json:"user"`
			Channel struct {
				ID string `json:"id"`
			} `json:"channel"`
		}
		if err := json.Unmarshal(payload, &nested); err != nil {
			return
		}
		l := m.get(teamID)
		if l == nil {
			return
		}
		if id := nested.User.ID; id != "" && l.cache != nil {
			// team_join is here for the same reason: people caches an id Slack
			// said it did not know, so somebody who joined after the session
			// started would have stayed "unknown" for the whole session.
			l.cache.forgetUser(id)
		}
		if id := nested.Channel.ID; id != "" {
			// The page holds the messages; the name is cached separately, and a
			// rename that dropped only the page left the old name in place for the
			// rest of the session, which is the exact staleness this case exists to
			// prevent.
			if l.pages != nil {
				l.pages.drop(id)
			}
			l.forgetChannelName(id)
		}
	case "emoji_changed":
		// Someone added, renamed or removed a custom emoji. The picker keeps one
		// table for ten minutes, which is a long time to be missing the emoji
		// somebody just made and said so in the channel.
		if l := m.get(teamID); l != nil {
			l.emojiMu.Lock()
			l.emojis, l.emojiAt = nil, time.Time{}
			l.emojiMu.Unlock()
		}
	case "read_state_changed", "channel_marked":
		// The read cursor moved somewhere else - the phone, another client. The
		// badge this session cached is now wrong, and nothing else would tell it
		// until the next client.counts, which the UI has no reason to ask for.
		// The payload is read defensively: whichever of latest/ts Slack fills,
		// the badge clears, and a frame with no channel is ignored.
		l := m.get(teamID)
		if l == nil || channel == "" {
			return
		}
		latest := string(base.Latest)
		if latest == "" {
			latest = base.TS
		}
		l.cache.clearUnread(channel)
		m.notifier(l).clearHints(channel)
		m.emit("read_state_changed", map[string]interface{}{"team_id": teamID, "channel_id": channel, "latest": latest})
	case "presence_change":
		if l := m.get(teamID); l != nil {
			l.setPresence(base.User, base.Presence)
		}
		m.emit("presence_changed", map[string]interface{}{"team_id": teamID, "user_id": base.User, "presence": base.Presence})
	case "user_typing":
		m.emit("typing_start", map[string]interface{}{
			"team_id":    teamID,
			"channel_id": channel,
			"thread_ts":  base.ThreadTS,
			"user_id":    base.User,
			"expires_at": time.Now().Add(6 * time.Second).Unix(),
		})
	}
}

// recoverFrame runs one frame handler and turns a panic into an error event. The
// socket goroutine is the other place a panic ends the process, and it runs on
// every frame that arrives, so one odd frame is the whole client. The event says
// which frame and what happened, because a silent gap in the events is the worst
// thing this sidecar can hand a UI that draws from them.
func (m *manager) recoverFrame(teamID string, f frame, run func()) (ok bool) {
	defer func() {
		if r := recover(); r != nil {
			ok = false
			logf("frame %s panicked: %v", f.Type, r)
			// Reporting must not panic too.
			func() {
				defer func() { _ = recover() }()
				m.emit("error", map[string]string{
					"team_id": teamID,
					"code":    "failed",
					"message": fmt.Sprintf("internal error on a %s frame: %v", f.Type, r),
				})
			}()
		}
	}()
	run()
	return true
}

// dispatchSafe is dispatch behind recoverFrame.
func (m *manager) dispatchSafe(teamID string, f frame) bool {
	return m.recoverFrame(teamID, f, func() { m.dispatch(teamID, f) })
}

// maxParticipants bounds the participant list in a thread reply.
const maxParticipants = 50

type threadPayload struct {
	ChannelID    string        `json:"channel_id"`
	RootTS       string        `json:"root_ts"`
	Replies      []wireMessage `json:"replies"`
	Participants []string      `json:"participants"`
	NextCursor   string        `json:"next_cursor,omitempty"`
}

// thread returns one thread page, root first. Slack returns the root as the
// first element of conversations.replies; the UI draws it at the top always.
func (m *manager) thread(teamID, channelID, rootTS, cursor string, limit int) (threadPayload, error) {
	l := m.get(teamID)
	if l == nil {
		return threadPayload{}, errNoSuchWorkspace
	}
	ctx, cancel := context.WithTimeout(context.Background(), 30*time.Second)
	defer cancel()

	page, _, err := l.settledPage(l.pages.reactions, func() (historyPage, error) {
		return l.api.replies(ctx, channelID, rootTS, cursor, limit)
	})
	if err != nil {
		return threadPayload{}, err
	}
	out := threadPayload{ChannelID: channelID, RootTS: rootTS, NextCursor: page.ResponseMetadata.NextCursor}
	link := permalinkBase(l.rec.TeamDomain, channelID)
	out.Replies = make([]wireMessage, 0, len(page.Messages))
	for _, msg := range page.Messages {
		out.Replies = append(out.Replies, toWireMessage(msg, link))
	}
	sort.Slice(out.Replies, func(i, j int) bool { return out.Replies[i].TS < out.Replies[j].TS })
	out.Participants = threadParticipantIDs(out.Replies, rootTS)
	return out, nil
}

// threadParticipantIDs lists who is in a thread, once each: the senders on this
// page in the order they spoke, the root's author included, then whoever the
// root's reply_users names that this page did not show.
func threadParticipantIDs(page []wireMessage, rootTS string) []string {
	out := []string{}
	seen := map[string]bool{}
	add := func(id string) {
		if id == "" || seen[id] || len(out) >= maxParticipants {
			return
		}
		seen[id] = true
		out = append(out, id)
	}
	for _, msg := range page {
		add(msg.UserID)
	}
	for _, msg := range page {
		if msg.TS == rootTS {
			for _, id := range msg.ReplyUsers {
				add(id)
			}
		}
	}
	return out
}

// react adds or removes one reaction and tells the UI, so the row updates even
// before the socket echo arrives.
func (m *manager) react(teamID, channelID, ts, name string, remove bool) error {
	l := m.get(teamID)
	if l == nil {
		return errNoSuchWorkspace
	}
	if name == "" || ts == "" {
		return errors.New("reaction needs a message and a name")
	}
	ctx, cancel := context.WithTimeout(context.Background(), 20*time.Second)
	defer cancel()

	if remove {
		if err := l.api.removeReaction(ctx, channelID, ts, name); err != nil {
			return err
		}
	} else if err := l.api.addReaction(ctx, channelID, ts, name); err != nil {
		// Adding a reaction you already have is not a failure worth showing.
		if ae := new(apiError); errors.As(err, &ae) && ae.Code == "already_reacted" {
			return nil
		}
		return err
	}
	action := "added"
	if remove {
		action = "removed"
	}
	// Same as send: a channel opened again within the page's time would come back without
	// the reaction (review-log 713). Before the event, so a page that is on its way is
	// asked for again and not believed after it.
	if l.pages != nil {
		l.pages.reacted(channelID)
	}
	k := reactionKey{channel: channelID, ts: ts, name: canonEmoji(name)}
	settle := l.reacts.told(k, !remove, true)
	m.emit("reactions_changed", map[string]interface{}{
		"team_id": teamID, "channel_id": channelID, "ts": ts,
		"action": action, "emoji": name, "user_id": l.rec.UserID,
	})
	if settle {
		go m.settleReactions(teamID, l, k)
	}
	return nil
}

func (m *manager) editMessage(teamID, channelID, ts, text string) error {
	l := m.get(teamID)
	if l == nil {
		return errNoSuchWorkspace
	}
	if err := needsIDs(channelID, ts); err != nil {
		return err
	}
	ctx, cancel := context.WithTimeout(context.Background(), 20*time.Second)
	defer cancel()
	if _, err := l.api.updateMessage(ctx, channelID, ts, text); err != nil {
		return err
	}
	// Same as send: the page cache holds the old text until the socket echo
	// drops it, and there is no echo while the socket is down.
	if l.pages != nil {
		l.pages.drop(channelID)
	}
	m.emit("message_changed", map[string]interface{}{
		"team_id": teamID, "channel_id": channelID, "ts": ts, "text": text,
	})
	return nil
}

func (m *manager) deleteMessage(teamID, channelID, ts string) error {
	l := m.get(teamID)
	if l == nil {
		return errNoSuchWorkspace
	}
	if err := needsIDs(channelID, ts); err != nil {
		return err
	}
	ctx, cancel := context.WithTimeout(context.Background(), 20*time.Second)
	defer cancel()
	if err := l.api.deleteMessage(ctx, channelID, ts); err != nil {
		return err
	}
	if l.pages != nil {
		l.pages.drop(channelID)
	}
	m.emit("message_deleted", map[string]interface{}{"team_id": teamID, "channel_id": channelID, "ts": ts})
	return nil
}

func (m *manager) markRead(teamID, channelID, ts string) error {
	l := m.get(teamID)
	if l == nil {
		return errNoSuchWorkspace
	}
	// Slack needs both. An empty ts used to go to conversations.mark, which
	// refused it, so the UI showed a Slack error for what is a caller mistake.
	if channelID == "" || ts == "" {
		return errBadArgs
	}
	ctx, cancel := context.WithTimeout(context.Background(), 20*time.Second)
	defer cancel()
	if err := l.api.markRead(ctx, channelID, ts); err != nil {
		return err
	}
	m.notifier(l).clearHints(channelID)
	// The badge lives in the counts cache. mark_all_read cleared it per channel
	// and this did not, so reading one channel left its badge on the sidebar
	// until the next client.counts, which the UI has no reason to ask for.
	l.cache.clearUnread(channelID)
	m.emit("read_state_changed", map[string]interface{}{"team_id": teamID, "channel_id": channelID, "latest": ts})
	return nil
}

// diagnostics is what the UI's diagnostics screen shows: what state this
// workspace is in, whether the socket is up, and what is actually in memory
// against the caps. It answers from memory only, so it is safe to call when
// something is already broken.
func (m *manager) diagnostics(teamID string) (map[string]interface{}, error) {
	// Both of these are facts about the process rather than about one workspace: the error
	// ring is keyed by workspace, the frame queue is the one queue the socket has. 10.16 asks
	// the screen for the last 20 errors with codes and for the event queue depth, and the
	// sidecar sent neither (review-log 480).
	errs := m.errorsFor(teamID)
	depth := m.queueDepth()
	// The sidecar's own working set, in KB, when the OS answers. Left out rather than sent as zero
	// when it does not: a diagnostics screen saying `rss 0 KB` is making a claim it cannot keep.
	rss, haveRSS := rssKB()
	l := m.get(teamID)
	if l == nil {
		// Not an error: a workspace that is not connected is exactly the state a
		// diagnostics screen needs to be able to draw.
		out := map[string]interface{}{
			"sidecar": version, "protocol": protocolVersion,
			"team_id": teamID, "state": "idle", "socket": false,
			"connected": false, "errors": errs, "queue_depth": depth,
		}
		if haveRSS {
			out["rss_sidecar"] = rss
		}
		if e, ok := m.lastErrorFor(teamID); ok {
			out["last_error"] = e
		}
		// Why a workspace is idle is the question this screen exists to answer, so the record on
		// disk is named: a record that will not open is a different problem from never having
		// signed in, and the two need different actions (review-log 330).
		switch {
		case sessionRecordUnreadable(teamID):
			out["session_record"] = "unreadable"
		case sessionRecordExists(teamID):
			out["session_record"] = "ok"
		default:
			out["session_record"] = "missing"
		}
		return out, nil
	}
	occ := map[string]interface{}{}
	if l.cache != nil {
		occ = l.cache.occupancy()
	}
	pages := 0
	pageMessages := 0
	if l.pages != nil {
		pages = l.pages.count()
		pageMessages = l.pages.messages()
	}
	threads := len(m.notifier(l).followedThreads())
	out := map[string]interface{}{
		"sidecar":          version,
		"protocol":         protocolVersion,
		"team_id":          teamID,
		"state":            l.stateNow(),
		"socket":           l.sockNow() != nil,
		"connected":        l.stateNow() == "live",
		"user_id":          l.rec.UserID,
		"user_name":        l.rec.UserName,
		"cache":            occ,
		"page_cache":       pages,
		"page_messages":    pageMessages,
		"followed_threads": threads,
		"errors":           errs,
		"queue_depth":      depth,
		"caps": map[string]interface{}{
			"channels": maxCachedChannels, "messages_per_channel": maxMessagesPerCache,
			"users": maxCachedUsers, "channel_ids": maxCachedChannelIDs,
			"dm_names":           maxUserNames,
			"page_cache_seconds": int(pageTTL.Seconds()), "upload_bytes": maxUploadBytes,
			"download_bytes": maxDownloadBytes, "thumb_bytes": maxThumbBytes,
			"mark_all_read": markAllReadCap,
		},
	}
	if e, ok := m.lastErrorFor(teamID); ok {
		out["last_error"] = e
	}
	if haveRSS {
		out["rss_sidecar"] = rss
	}
	return out, nil
}

// conversationOpen is the one call the conversation screen makes when a channel
// is opened: the header, the first page and the member count in a single reply.
// It saves the UI a round trip on the hottest path in the client.
//
// The header is best effort and the page is not: if conversations.info refuses
// (a DM the session cannot inspect, an archived channel), the messages still
// arrive and the header falls back to the id, because a channel you can read is
// more useful than an error page.
func (m *manager) conversationOpen(teamID, channelID, cursor string, limit int) (map[string]interface{}, error) {
	if channelID == "" {
		return nil, errBadArgs
	}
	// The header and the page are two independent Slack calls, and this is the
	// hottest path in the client: opening a channel used to cost the sum of two
	// round trips when it only has to cost the slower one. The header is best
	// effort, so a failure there never delays or fails the page.
	type header struct {
		info map[string]interface{}
		err  error
	}
	headerCh := make(chan header, 1)
	go func() {
		info, err := m.channelInfo(teamID, channelID)
		headerCh <- header{info: info, err: err}
	}()

	var pages *pageCache
	if l := m.get(teamID); l != nil {
		pages = l.pages
	}
	asked := pages.asking(channelID)
	defer pages.answered(asked)
	page, err := m.history(teamID, channelID, cursor, limit, "", "")
	if err != nil {
		// The goroutine sends into a buffered channel, so it finishes and is
		// collected whether or not anyone reads it.
		return nil, err
	}
	channel := map[string]interface{}{"id": channelID, "pins": -1, "bookmarks": -1}
	headerErr := ""
	if h := <-headerCh; h.err == nil {
		channel = h.info
	} else {
		headerErr = h.err.Error()
	}
	// The page can have waited here for the header while something was told about the channel.
	// It comes from memory when history has asked for it again already, or when what was told
	// is a reaction that could be put on the kept page.
	if pages.told(asked) != 0 {
		if again, err := m.history(teamID, channelID, cursor, limit, "", ""); err == nil {
			page = again
		}
	}
	out := map[string]interface{}{
		"channel":       channel,
		"messages":      page.Messages,
		"next_cursor":   page.NextCursor,
		"reached_start": page.ReachedStart,
	}
	if headerErr != "" {
		out["channel_error"] = headerErr
	}
	return out, nil
}

// activity is the Activity view's data: one request for the counts, then
// whatever this session already knows about threads it follows. It never walks
// history, so opening Activity costs the same whether the workspace is a day or
// a year old. The rows the spec calls "unreads expanded" are a history call the
// UI makes only when a row is opened.
func (m *manager) activity(teamID string) (map[string]interface{}, error) {
	l := m.get(teamID)
	if l == nil {
		return nil, errNoSuchWorkspace
	}
	ctx, cancel := context.WithTimeout(context.Background(), 20*time.Second)
	defer cancel()
	stale := false
	note := m.notifier(l)
	note.beginCounts()
	if cs, err := l.api.clientCounts(ctx); err == nil {
		l.cache.putCounts(cs)
		// Not clearHints: a message that arrived while this request was in
		// flight is newer than the answer, and clearing it would put a badge at
		// zero for a channel with an unread message in it.
		note.endCounts()
	} else {
		note.abortCounts()
		// The cached counts are still the last thing Slack said, so the view can
		// open; the flag says they may be behind.
		stale = true
	}
	unread := l.cache.unreadChannels()
	rows := make([]map[string]interface{}, 0, len(unread))
	mentions := 0
	for _, it := range unread {
		rows = append(rows, map[string]interface{}{
			"channel_id": it.ID, "mentions": it.MentionCount,
			"muted": it.Muted, "last_read": it.LastRead,
		})
		mentions += it.MentionCount
	}
	threads := note.followedThreads()
	for _, row := range threads {
		id, ok := row["channel_id"].(string)
		if !ok {
			continue
		}
		row["channel_name"] = l.channelName(id)
	}
	return map[string]interface{}{
		"channels":        rows,
		"unread_channels": len(rows),
		"mentions":        mentions,
		"threads":         threads,
		"stale":           stale,
	}, nil
}

// markAllRead clears every channel Slack reports as unread.
//
// This is the most expensive thing in the sidecar and it is capped because of
// it: one history call per channel to find the newest message, then one mark.
// There is no single Slack endpoint for it, and marking at the old read cursor
// would do nothing. Anything past the cap is reported as skipped, never
// silently dropped.
// markAllReadCap is how many channels one mark_all_read walks. It is a named
// constant because diagnostics reports it: the two were the same number written
// twice, and the screen would have gone on saying 25 after someone changed one.
const markAllReadCap = 25

func (m *manager) markAllRead(teamID string) (map[string]interface{}, error) {
	const cap = markAllReadCap
	l := m.get(teamID)
	if l == nil {
		return nil, errNoSuchWorkspace
	}
	ctx, cancel := context.WithTimeout(context.Background(), 120*time.Second)
	defer cancel()
	cs, err := l.api.clientCounts(ctx)
	if err != nil {
		return nil, err
	}
	l.cache.putCounts(cs)
	unread := l.cache.unreadChannels()

	marked := make([]string, 0, len(unread))
	skipped := make([]string, 0)
	failed := make([]map[string]interface{}, 0)
	for i, it := range unread {
		if i >= cap {
			skipped = append(skipped, it.ID)
			continue
		}
		page, err := l.api.history(ctx, it.ID, "", 1, "", "")
		if err != nil {
			failed = append(failed, map[string]interface{}{"channel_id": it.ID, "error": err.Error()})
			continue
		}
		if len(page.Messages) == 0 {
			// An unread channel with nothing in it: every message was deleted, or
			// Slack's count is ahead of its history. It used to land in none of the
			// three lists - not marked, not skipped, not failed - so it stayed
			// unread with nothing said about why.
			failed = append(failed, map[string]interface{}{"channel_id": it.ID, "error": "no messages to mark"})
			continue
		}
		ts := page.Messages[0].TS
		for _, msg := range page.Messages[1:] {
			if msg.TS > ts {
				ts = msg.TS
			}
		}
		if err := l.api.markRead(ctx, it.ID, ts); err != nil {
			failed = append(failed, map[string]interface{}{"channel_id": it.ID, "error": err.Error()})
			continue
		}
		marked = append(marked, it.ID)
		l.cache.clearUnread(it.ID)
	}
	// mark_all_read clears everything on purpose: every channel it touched is
	// read now, so a hint for one of them is wrong whatever its age.
	m.notifier(l).clearHints("")
	m.emit("read_state_changed", map[string]interface{}{
		"team_id": teamID, "all": true, "channels": marked, "skipped": skipped,
	})
	return map[string]interface{}{
		"marked": marked, "skipped": skipped, "failed": failed,
		"cap": cap, "candidates": len(unread),
	}, nil
}

// unsnooze ends a do-not-disturb window without touching the status text.
func (m *manager) unsnooze(teamID string) error {
	l := m.get(teamID)
	if l == nil {
		return errNoSuchWorkspace
	}
	ctx, cancel := context.WithTimeout(context.Background(), 20*time.Second)
	defer cancel()
	if err := l.api.endSnooze(ctx); err != nil {
		return err
	}
	m.emit("session", map[string]interface{}{"team_id": teamID, "state": l.stateNow(), "snooze_minutes": 0, "user_id": l.rec.UserID})
	return nil
}

func (m *manager) person(teamID, userID string) (map[string]interface{}, error) {
	l := m.get(teamID)
	if l == nil {
		return nil, errNoSuchWorkspace
	}
	ctx, cancel := context.WithTimeout(context.Background(), 20*time.Second)
	defer cancel()
	u, err := l.api.userInfo(ctx, userID)
	if err != nil {
		return nil, err
	}
	row := personRow(u)
	l.cache.putUser(userID, row)
	return row, nil
}

// personRow is the profile card, the same for person and people.
func personRow(u userInfo) map[string]interface{} {
	name := u.Profile.DisplayName
	if name == "" {
		name = u.RealName
	}
	if name == "" {
		name = u.Name
	}
	return map[string]interface{}{
		"id":           u.ID,
		"name":         u.Name,
		"display_name": name,
		"real_name":    u.RealName,
		"title":        u.Profile.Title,
		"email":        u.Profile.Email,
		"is_bot":       u.IsBot,
		"deleted":      u.Deleted,
		"timezone":     u.TZLabel,
		"status_emoji": u.Profile.StatusEmoji,
		"status_text":  u.Profile.StatusText,
		"avatar":       u.Profile.Image72,
	}
}

// maxPeople is how many ids one people command takes, peopleWorkers how many are
// looked up at once.
const (
	maxPeople     = 50
	peopleWorkers = 5
)

// people resolves a page's worth of senders. Whoever the session already knows
// costs nothing; the rest are one users.info each, a few at a time. An id Slack
// does not know is left out and remembered. Any other failure is the reply, so
// it cannot pass for an unknown id; who was resolved before it stays cached.
func (m *manager) people(teamID string, userIDs []string) (map[string]interface{}, error) {
	l := m.get(teamID)
	if l == nil {
		return nil, errNoSuchWorkspace
	}
	ctx, cancel := context.WithTimeout(context.Background(), 30*time.Second)
	defer cancel()

	found := make(map[string]map[string]interface{}, len(userIDs))
	order := make([]string, 0, len(userIDs))
	queue := make(chan string, len(userIDs))
	seen := make(map[string]bool, len(userIDs))
	for _, id := range userIDs {
		if id == "" || seen[id] {
			continue
		}
		seen[id] = true
		order = append(order, id)
		if row, ok := l.cache.user(id); ok {
			found[id] = row
		} else {
			queue <- id
		}
	}
	close(queue)

	var mu sync.Mutex
	var wg sync.WaitGroup
	var failed error
	for i := 0; i < peopleWorkers; i++ {
		wg.Add(1)
		go func() {
			defer wg.Done()
			for id := range queue {
				u, err := l.api.userInfo(ctx, id)
				var row map[string]interface{}
				var ae *apiError
				switch {
				case err == nil:
					row = personRow(u)
				case errors.As(err, &ae) && (ae.Code == "user_not_found" || ae.Code == "user_not_visible"):
				default:
					mu.Lock()
					if failed == nil {
						failed = err
					}
					mu.Unlock()
					cancel()
					return
				}
				// A user Slack will not show is remembered too, so a page of messages
				// from deleted accounts does not ask about them again every redraw.
				l.cache.putUser(id, row)
				mu.Lock()
				found[id] = row
				mu.Unlock()
			}
		}()
	}
	wg.Wait()
	if failed != nil {
		return nil, failed
	}

	rows := make([]map[string]interface{}, 0, len(order))
	for _, id := range order {
		if row := found[id]; row != nil {
			rows = append(rows, row)
		}
	}
	return map[string]interface{}{"people": rows}, nil
}

func (m *manager) search(teamID, query string, count, page int, sortBy string) (map[string]interface{}, error) {
	l := m.get(teamID)
	if l == nil {
		return nil, errNoSuchWorkspace
	}
	ctx, cancel := context.WithTimeout(context.Background(), 30*time.Second)
	defer cancel()
	matches, total, err := l.api.searchMessages(ctx, query, count, page, sortBy)
	if err != nil {
		return nil, err
	}
	rows := make([]map[string]interface{}, 0, len(matches))
	for _, mm := range matches {
		rows = append(rows, map[string]interface{}{
			"channel_id":   mm.ChannelID,
			"channel_name": mm.ChannelName,
			"ts":           mm.TS,
			"user_id":      mm.User,
			"text":         mm.Text,
			"permalink":    mm.Permalink,
			"thread_ts":    mm.thread(),
		})
	}
	return map[string]interface{}{"query": query, "total": total, "results": rows, "page": page}, nil
}

// typing sends the web client's own typing frame. It is sent over the socket,
// not the API, and only while the socket is up.
func (m *manager) typing(teamID, channelID, threadTS string, start bool) error {
	l := m.get(teamID)
	if l == nil || l.sockNow() == nil {
		return nil // not an error: typing is best effort
	}
	frame := map[string]interface{}{"type": "typing", "channel": channelID}
	if threadTS != "" {
		frame["thread_ts"] = threadTS
	}
	if !start {
		frame["type"] = "typing"
		frame["stop"] = true
	}
	return l.sockNow().sendJSON(frame)
}

// maxUploadBytes bounds one upload. Slack allows more; a terminal client should
// not hold a gigabyte in memory to send it.
const maxUploadBytes = 40 * 1024 * 1024

// maxThumbBytes bounds one thumbnail, which is read into memory because the caller
// draws it. It used to borrow the upload cap, which is the wrong number: raising
// that cap for uploads would have started holding a whole image here.
const maxThumbBytes = 16 * 1024 * 1024

// maxDownloadBytes bounds one saved file. It is much larger than the upload cap
// because a download is streamed to disk rather than held in memory: what it
// protects is the disk, not the process.
const maxDownloadBytes = 1024 * 1024 * 1024

// upload sends files and one message in a single Slack action: ticket, bytes,
// complete. A failure at any step names the file that failed.
//
// It is now a thin wrapper over begin and commit, so there is one implementation
// of an upload and the old shape keeps working for a UI written against it.
func (m *manager) upload(teamID, channelID, text, threadTS string, paths []string) (map[string]interface{}, error) {
	if len(paths) == 0 {
		return nil, errors.New("nothing to upload")
	}
	l := m.get(teamID)
	if l == nil {
		return nil, errNoSuchWorkspace
	}
	ids := make([]string, 0, len(paths))
	for _, path := range paths {
		up, err := m.uploadBegin(teamID, path, "")
		if err != nil {
			return nil, err
		}
		// Comma-ok, not an assertion: a panic here is the sidecar process dying
		// and the UI losing every workspace with it.
		uploadID, ok := up["upload_id"].(string)
		if !ok || uploadID == "" {
			return nil, errors.New("upload has no id")
		}
		// The bytes go up one file at a time, then one call completes them all.
		// Completing each file on its own posted the text once per file, so two
		// screenshots with a caption sent the caption twice and made two messages.
		pending, ok := m.takeUpload(l, uploadID)
		if !ok {
			return nil, errUnknownUpload
		}
		// Not quiet: this is the path the client sends, and its composer draws a bar for it.
		// Suppressing the events left that bar empty for the whole upload, which is the one
		// thing a person watching a big file needs (review-log 376).
		if err := m.putUploadBytes(l, pending, false); err != nil {
			return nil, err
		}
		ids = append(ids, pending.fileID)
	}
	ctx, cancel := context.WithTimeout(context.Background(), 2*time.Minute)
	defer cancel()
	if err := l.api.completeUpload(ctx, ids, channelID, text, threadTS); err != nil {
		return nil, err
	}
	if l.pages != nil {
		l.pages.drop(channelID)
	}
	m.emit("send_result", map[string]interface{}{
		"team_id": teamID, "channel_id": channelID, "files": len(ids), "client_id": "",
	})
	return map[string]interface{}{"files": len(ids), "file_ids": ids}, nil
}

// takeUpload removes one ticket from the workspace and hands it back. A ticket is
// single-use: whoever takes it owns those bytes.
func (m *manager) takeUpload(l *live, uploadID string) (*pendingUpload, bool) {
	l.upMu.Lock()
	defer l.upMu.Unlock()
	up, ok := l.uploads[uploadID]
	if ok {
		delete(l.uploads, uploadID)
	}
	return up, ok
}

// putUploadBytes moves one file's bytes to its ticket url, reporting progress as
// events. The one-shot upload and the begin/commit pair share it, so there is one
// implementation of moving bytes and one place that reports a failure.
func (m *manager) putUploadBytes(l *live, up *pendingUpload, quiet bool) error {
	f, err := os.Open(up.path)
	if err != nil {
		return fmt.Errorf("%s: %w", up.path, err)
	}
	defer f.Close()

	ctx, cancel := context.WithTimeout(context.Background(), 10*time.Minute)
	defer cancel()
	// The transfer can be stopped by file id while it is moving. A ticket alone is not enough to
	// cancel once the bytes have started, and a big upload a person changed their mind about must
	// not run to the end (review-log 377).
	l.upMu.Lock()
	if l.inflight == nil {
		l.inflight = make(map[string]context.CancelFunc)
	}
	l.inflight[up.fileID] = cancel
	l.upMu.Unlock()
	defer func() {
		l.upMu.Lock()
		delete(l.inflight, up.fileID)
		l.upMu.Unlock()
	}()

	// Progress is throttled to whole percents: a 40 MiB file would otherwise
	// emit thousands of events the UI cannot draw anyway.
	last := int64(-1)
	err = l.api.putStream(ctx, up.uploadURL, f, up.size, func(sent, total int64) {
		if quiet || total <= 0 {
			return
		}
		pct := sent * 100 / total
		if pct == last {
			return
		}
		last = pct
		m.emit("upload_progress", map[string]interface{}{
			"team_id": l.rec.TeamID, "upload_id": up.fileID, "name": up.name,
			"sent": sent, "total": total, "percent": pct,
		})
	})
	if err != nil {
		m.emit("upload_failed", map[string]interface{}{
			"team_id": l.rec.TeamID, "upload_id": up.fileID, "name": up.name, "error": err.Error(),
		})
		return fmt.Errorf("%s: %w", up.path, err)
	}
	return nil
}

// maxPendingUploads bounds the tickets held between begin and commit. A UI that
// begins an upload and never commits it must not leak a slot forever, so the
// oldest is dropped and a TTL expires the rest.
const (
	maxPendingUploads   = 4
	pendingUploadExpiry = 30 * time.Minute
)

type pendingUpload struct {
	fileID    string
	uploadURL string
	path      string
	name      string
	size      int64
	at        time.Time
}

// uploadBegin takes the ticket and stops. The bytes have not moved yet, which is
// what lets the UI draw a real progress bar during commit instead of a spinner
// over one opaque call.
func (m *manager) uploadBegin(teamID, path, name string) (map[string]interface{}, error) {
	l := m.get(teamID)
	if l == nil {
		return nil, errNoSuchWorkspace
	}
	if path == "" {
		return nil, errBadArgs
	}
	st, err := os.Stat(path)
	if err != nil {
		return nil, fmt.Errorf("%s: %w", path, err)
	}
	if st.IsDir() {
		return nil, fmt.Errorf("%s is a directory", path)
	}
	if st.Size() == 0 {
		// Slack's `files.getUploadURLExternal` takes a length of at least one byte, so an empty
		// file is refused here, with a sentence, rather than being asked for and rejected there
		// with `invalid_arguments` (review-log 376).
		return nil, fmt.Errorf("%s is empty", path)
	}
	if st.Size() > maxUploadBytes {
		return nil, tooLarge{
			fmt.Sprintf("%s is over the %d MiB upload limit", path, maxUploadBytes/(1024*1024)),
		}
	}
	if name == "" {
		name = st.Name()
	}
	ctx, cancel := context.WithTimeout(context.Background(), 30*time.Second)
	defer cancel()
	ticket, err := l.api.uploadTicket(ctx, name, st.Size())
	if err != nil {
		return nil, fmt.Errorf("%s: %w", path, err)
	}

	l.upMu.Lock()
	if l.uploads == nil {
		l.uploads = make(map[string]*pendingUpload)
	}
	// drop expired tickets, then the oldest if we are still over the cap
	now := time.Now()
	ids := make([]string, 0, len(l.uploads))
	for id, up := range l.uploads {
		if now.Sub(up.at) > pendingUploadExpiry {
			delete(l.uploads, id)
			continue
		}
		ids = append(ids, id)
	}
	for len(l.uploads) >= maxPendingUploads && len(ids) > 0 {
		oldest, oldestAt := ids[0], l.uploads[ids[0]].at
		for _, id := range ids[1:] {
			if l.uploads[id].at.Before(oldestAt) {
				oldest, oldestAt = id, l.uploads[id].at
			}
		}
		delete(l.uploads, oldest)
		break
	}
	l.uploads[ticket.FileID] = &pendingUpload{
		fileID: ticket.FileID, uploadURL: ticket.UploadURL,
		path: path, name: name, size: st.Size(), at: now,
	}
	l.upMu.Unlock()

	return map[string]interface{}{
		"upload_id": ticket.FileID,
		"name":      name,
		"bytes":     st.Size(),
	}, nil
}

// uploadCommit moves the bytes, reports progress as events, then completes the
// upload and posts the message. The ticket is single-use: a second commit for the
// same id is refused rather than sending the file twice.
func (m *manager) uploadCommit(teamID, uploadID, channelID, text, threadTS string, quiet bool) (map[string]interface{}, error) {
	l := m.get(teamID)
	if l == nil {
		return nil, errNoSuchWorkspace
	}
	if uploadID == "" {
		return nil, errBadArgs
	}
	up, ok := m.takeUpload(l, uploadID)
	if !ok {
		return nil, errUnknownUpload
	}

	if err := m.putUploadBytes(l, up, quiet); err != nil {
		return nil, err
	}

	ctx, cancel := context.WithTimeout(context.Background(), 2*time.Minute)
	defer cancel()
	if err := l.api.completeUpload(ctx, []string{up.fileID}, channelID, text, threadTS); err != nil {
		return nil, err
	}
	// A completed upload posts a message like any other, so the cached page for
	// the channel is wrong from here.
	if l.pages != nil {
		l.pages.drop(channelID)
	}
	m.emit("send_result", map[string]interface{}{
		"team_id": teamID, "channel_id": channelID, "files": 1, "client_id": "",
	})
	return map[string]interface{}{
		"file_id": up.fileID, "name": up.name, "bytes": up.size,
		"channel_id": channelID,
	}, nil
}

// uploadCancel gives back a ticket the user decided not to use, and stops a transfer that has
// already started. No request goes to Slack: a ticket that is never completed posts nothing.
func (m *manager) uploadCancel(teamID, uploadID string) error {
	l := m.get(teamID)
	if l == nil {
		return errNoSuchWorkspace
	}
	l.upMu.Lock()
	stop, moving := l.inflight[uploadID]
	_, waiting := l.uploads[uploadID]
	delete(l.uploads, uploadID)
	l.upMu.Unlock()
	if moving {
		// The bytes are already going out, so the ticket is not the thing to drop: the context
		// behind the POST is, and cancelling it is what makes the transfer stop now rather than
		// after the whole file has gone (review-log 377).
		stop()
		return nil
	}
	if !waiting {
		return errUnknownUpload
	}
	return nil
}

// writeWholeFile writes body to dest so a reader never sees a half-written file.
// A download that dies mid-write used to leave a truncated image that the UI then
// failed to decode, which looks like a broken client rather than a broken network.
func writeWholeFile(dest string, body []byte) error {
	if err := os.MkdirAll(filepath.Dir(dest), 0o755); err != nil {
		return err
	}
	tmp, err := os.CreateTemp(filepath.Dir(dest), ".oblak-*")
	if err != nil {
		return err
	}
	name := tmp.Name()
	defer func() { _ = os.Remove(name) }()
	if _, err := tmp.Write(body); err != nil {
		_ = tmp.Close()
		return err
	}
	if err := tmp.Close(); err != nil {
		return err
	}
	return os.Rename(name, dest)
}

// saveThumb fetches a file's thumbnail instead of the file.
//
// The message list already carries thumbnail urls, but those urls need the
// session cookie, and the UI has no session: the sidecar is the only thing that
// can turn one into bytes on disk. Asking for the thumbnail rather than the file
// is the whole point of the performance contract, since a 1920px screenshot
// decoded in a terminal is memory nobody gets back.
func (m *manager) saveThumb(teamID, fileID, dest string) (map[string]interface{}, error) {
	l := m.get(teamID)
	if l == nil {
		return nil, errNoSuchWorkspace
	}
	if fileID == "" || dest == "" {
		return nil, errBadArgs
	}
	ctx, cancel := context.WithTimeout(context.Background(), 2*time.Minute)
	defer cancel()

	info, err := l.api.filesInfo(ctx, fileID)
	if err != nil {
		return nil, err
	}
	url := info.Thumb480
	if url == "" {
		url = info.Thumb360
	}
	if url == "" {
		url = info.Thumb160
	}
	if url == "" {
		// Slack has no thumbnail for this file (a zip, a csv, anything that is
		// not an image). That is not an error to shout about: the UI draws a chip.
		return map[string]interface{}{"path": "", "bytes": 0, "available": false, "name": info.Name}, nil
	}
	body, err := l.api.downloadFile(ctx, url, maxThumbBytes)
	if err != nil {
		return nil, err
	}
	if err := writeWholeFile(dest, body); err != nil {
		return nil, err
	}
	return map[string]interface{}{"path": dest, "bytes": len(body), "available": true, "name": info.Name}, nil
}

// saveFile writes one Slack file to disk at the path the caller named. The path
// is the caller's choice and is used as given: the sidecar never invents one, and
// the only process that can ask is the UI it is spawned by.
func (m *manager) saveFile(teamID, fileID, dest string) (map[string]interface{}, error) {
	l := m.get(teamID)
	if l == nil {
		return nil, errNoSuchWorkspace
	}
	if fileID == "" || dest == "" {
		return nil, errors.New("save needs a file and a destination")
	}
	ctx, cancel := context.WithTimeout(context.Background(), 5*time.Minute)
	defer cancel()

	info, err := l.api.filesInfo(ctx, fileID)
	if err != nil {
		return nil, err
	}
	if info.URLPrivate == "" {
		return nil, errors.New("slack returned no download url for this file")
	}
	// Streamed through a temp file, so saving a 200 MiB zip costs a buffer and not
	// 200 MiB of the sidecar's memory. The rename is what makes the file appear
	// whole: a reader never sees half of it.
	if err := os.MkdirAll(filepath.Dir(dest), 0o755); err != nil {
		return nil, err
	}
	tmp, err := os.CreateTemp(filepath.Dir(dest), ".oblak-*")
	if err != nil {
		return nil, err
	}
	tmpName := tmp.Name()
	defer func() { _ = os.Remove(tmpName) }()
	// Progress is throttled to whole percents for the same reason an upload's is: a 200 MiB file
	// would otherwise emit thousands of events the composer cannot draw (review-log 378).
	last := int64(-1)
	n, err := l.api.downloadTo(ctx, info.URLPrivate, tmp, maxDownloadBytes, func(sent, total int64) {
		if total <= 0 {
			return
		}
		pct := sent * 100 / total
		if pct == last {
			return
		}
		last = pct
		m.emit("save_progress", map[string]interface{}{
			"team_id": teamID, "file_id": fileID, "name": info.Name,
			"sent": sent, "total": total, "percent": pct,
		})
	})
	if cerr := tmp.Close(); cerr != nil && err == nil {
		err = cerr
	}
	if err != nil {
		return nil, err
	}
	if err := os.Rename(tmpName, dest); err != nil {
		return nil, err
	}
	return map[string]interface{}{"path": dest, "bytes": int(n), "name": info.Name}, nil
}

func (m *manager) pins(teamID, channelID string) (map[string]interface{}, error) {
	l := m.get(teamID)
	if l == nil {
		return nil, errNoSuchWorkspace
	}
	ctx, cancel := context.WithTimeout(context.Background(), 30*time.Second)
	defer cancel()
	items, err := l.api.pinsList(ctx, channelID)
	if err != nil {
		return nil, err
	}
	rows := make([]map[string]interface{}, 0, len(items))
	for _, it := range items {
		row := map[string]interface{}{"created": it.Created, "created_by": it.CreatedBy}
		if it.Message != nil {
			row["ts"] = it.Message.TS
			row["text"] = it.Message.Text
			row["user_id"] = it.Message.User
		}
		rows = append(rows, row)
	}
	return map[string]interface{}{"channel_id": channelID, "pins": rows}, nil
}

func (m *manager) pin(teamID, channelID, ts string, on bool) error {
	l := m.get(teamID)
	if l == nil {
		return errNoSuchWorkspace
	}
	if err := needsIDs(channelID, ts); err != nil {
		return err
	}
	ctx, cancel := context.WithTimeout(context.Background(), 20*time.Second)
	defer cancel()
	if on {
		return l.api.pinsAdd(ctx, channelID, ts)
	}
	return l.api.pinsRemove(ctx, channelID, ts)
}

func (m *manager) bookmarks(teamID, channelID string) (map[string]interface{}, error) {
	l := m.get(teamID)
	if l == nil {
		return nil, errNoSuchWorkspace
	}
	ctx, cancel := context.WithTimeout(context.Background(), 30*time.Second)
	defer cancel()
	items, err := l.api.bookmarksList(ctx, channelID)
	if err != nil {
		return nil, err
	}
	rows := make([]map[string]interface{}, 0, len(items))
	for _, b := range items {
		rows = append(rows, map[string]interface{}{
			"id": b.ID, "title": b.Title, "link": b.Link, "type": b.Type, "emoji": b.Emoji,
		})
	}
	return map[string]interface{}{"channel_id": channelID, "bookmarks": rows}, nil
}

func (m *manager) followThread(teamID, channelID, rootTS string, on bool) error {
	l := m.get(teamID)
	if l == nil {
		return errNoSuchWorkspace
	}
	ctx, cancel := context.WithTimeout(context.Background(), 20*time.Second)
	defer cancel()
	if err := l.api.threadFollow(ctx, channelID, rootTS, on); err != nil {
		return err
	}
	m.notifier(l).follow(threadKey(channelID, rootTS), on)
	m.emit("thread_upsert", map[string]interface{}{
		"team_id": teamID, "channel_id": channelID, "root_ts": rootTS, "subscribed": on,
	})
	return nil
}

// workspaces lists the stored sessions and whether each is live. This is the
// workspace picker's data, and it never touches the network.
func (m *manager) workspaces() map[string]interface{} {
	// The list is what a person reads, so a record that will not open is counted beside it rather
	// than leaving a shorter list with no reason (review-log 331).
	records, unreadable := loadSessionsReport()
	out := make([]map[string]interface{}, 0, len(records))
	for _, r := range records {
		state := "idle"
		if l := m.get(r.TeamID); l != nil {
			state = l.stateNow()
		}
		out = append(out, map[string]interface{}{
			"team_id":     r.TeamID,
			"team_name":   r.TeamName,
			"team_domain": r.TeamDomain,
			"user_name":   r.UserName,
			"state":       state,
		})
	}
	return map[string]interface{}{"workspaces": out, "unreadable": unreadable}
}

// directory pages people, and filters locally when a query is given: Slack has
// no cheap server-side people search on a web session.
func (m *manager) directory(teamID, cursor string, limit int, query string) (map[string]interface{}, error) {
	l := m.get(teamID)
	if l == nil {
		return nil, errNoSuchWorkspace
	}
	ctx, cancel := context.WithTimeout(context.Background(), 30*time.Second)
	defer cancel()

	people, next, err := l.api.usersPage(ctx, cursor, limit)
	if err != nil {
		return nil, err
	}
	q := strings.ToLower(strings.TrimSpace(query))
	rows := make([]map[string]interface{}, 0, len(people))
	for _, p := range people {
		name := p.Profile.DisplayName
		if name == "" {
			name = p.RealName
		}
		if name == "" {
			name = p.Name
		}
		if q != "" && !strings.Contains(strings.ToLower(name), q) && !strings.Contains(strings.ToLower(p.Name), q) {
			continue
		}
		rows = append(rows, map[string]interface{}{
			"id": p.ID, "name": p.Name, "display_name": name,
			"title": p.Profile.Title, "is_bot": p.IsBot, "deleted": p.Deleted,
		})
	}
	return map[string]interface{}{"people": rows, "next_cursor": next}, nil
}

func (m *manager) members(teamID, channelID, cursor string, limit int) (map[string]interface{}, error) {
	l := m.get(teamID)
	if l == nil {
		return nil, errNoSuchWorkspace
	}
	ctx, cancel := context.WithTimeout(context.Background(), 30*time.Second)
	defer cancel()
	ids, next, err := l.api.conversationMembers(ctx, channelID, cursor, limit)
	if err != nil {
		return nil, err
	}
	return map[string]interface{}{"channel_id": channelID, "members": ids, "next_cursor": next}, nil
}

// joinChannel joins and tells the UI, which then needs a sidebar refresh.
func (m *manager) joinChannel(teamID, channelID string) error {
	l := m.get(teamID)
	if l == nil {
		return errNoSuchWorkspace
	}
	if err := needsIDs(channelID); err != nil {
		return err
	}
	ctx, cancel := context.WithTimeout(context.Background(), 20*time.Second)
	defer cancel()
	if err := l.api.joinChannel(ctx, channelID); err != nil {
		return err
	}
	m.emit("channel_upsert", map[string]interface{}{"team_id": teamID, "id": channelID, "is_member": true})
	return nil
}

func (m *manager) leaveChannel(teamID, channelID string) error {
	l := m.get(teamID)
	if l == nil {
		return errNoSuchWorkspace
	}
	if err := needsIDs(channelID); err != nil {
		return err
	}
	ctx, cancel := context.WithTimeout(context.Background(), 20*time.Second)
	defer cancel()
	if err := l.api.leaveChannel(ctx, channelID); err != nil {
		return err
	}
	m.emit("channel_upsert", map[string]interface{}{"team_id": teamID, "id": channelID, "is_member": false})
	return nil
}

func (m *manager) setPresence(teamID, state string) error {
	l := m.get(teamID)
	if l == nil {
		return errNoSuchWorkspace
	}
	if state != "active" && state != "away" {
		return errors.New("presence is active or away")
	}
	ctx, cancel := context.WithTimeout(context.Background(), 20*time.Second)
	defer cancel()
	if err := l.api.setPresence(ctx, state); err != nil {
		return err
	}
	m.emit("presence_changed", map[string]interface{}{"team_id": teamID, "user_id": l.rec.UserID, "presence": state})
	return nil
}

func (m *manager) setStatus(teamID, text, emoji string, expiresAt int64) error {
	l := m.get(teamID)
	if l == nil {
		return errNoSuchWorkspace
	}
	ctx, cancel := context.WithTimeout(context.Background(), 20*time.Second)
	defer cancel()
	if err := l.api.setStatus(ctx, text, emoji, expiresAt); err != nil {
		return err
	}
	m.emit("user_upsert", map[string]interface{}{
		"team_id": teamID, "id": l.rec.UserID, "status_text": text, "status_emoji": emoji, "status_expires": expiresAt,
	})
	return nil
}

func (m *manager) snooze(teamID string, minutes int) error {
	l := m.get(teamID)
	if l == nil {
		return errNoSuchWorkspace
	}
	ctx, cancel := context.WithTimeout(context.Background(), 20*time.Second)
	defer cancel()
	if minutes > 0 {
		if err := l.api.snooze(ctx, minutes); err != nil {
			return err
		}
	} else if err := l.api.endSnooze(ctx); err != nil {
		return err
	}
	m.emit("session", map[string]interface{}{"team_id": teamID, "state": l.stateNow(), "snooze_minutes": minutes})
	return nil
}

// drafts returns Slack's cloud drafts. A workspace without them answers with an
// error and the UI keeps its own drafts; that is not a failure to report loudly.
func (m *manager) drafts(teamID string) (map[string]interface{}, error) {
	l := m.get(teamID)
	if l == nil {
		return nil, errNoSuchWorkspace
	}
	ctx, cancel := context.WithTimeout(context.Background(), 30*time.Second)
	defer cancel()
	items, err := l.api.draftsList(ctx)
	if err != nil {
		// A workspace with no cloud drafts and a request Slack refused look the same
		// from here, and this used to report both as "not available" with nothing to
		// go on. The code is passed up so a wrong request shape cannot hide behind a
		// plausible-looking empty list.
		return map[string]interface{}{
			"drafts": []interface{}{}, "available": false, "error": errorCode(err),
		}, nil
	}
	rows := make([]wireDraft, 0, len(items))
	for _, d := range items {
		channel, thread := d.ChannelID, d.ThreadTS
		if channel == "" && len(d.Destinations) > 0 {
			channel = d.Destinations[0].ChannelID
			thread = d.Destinations[0].ThreadTS
		}
		text := d.Text
		if text == "" {
			text = draftText(d.Blocks)
		}
		rows = append(rows, wireDraft{
			ID: d.ID, ChannelID: channel, ThreadTS: thread,
			Text: text, Created: int64(d.Created), Updated: string(d.LastUpdatedTS),
		})
	}
	return map[string]interface{}{"drafts": rows, "available": true}, nil
}

func (m *manager) saveDraft(teamID, channelID, text, threadTS string) (map[string]interface{}, error) {
	l := m.get(teamID)
	if l == nil {
		return nil, errNoSuchWorkspace
	}
	ctx, cancel := context.WithTimeout(context.Background(), 20*time.Second)
	defer cancel()
	d, err := l.api.draftCreate(ctx, channelID, text, threadTS)
	if err != nil {
		return nil, err
	}
	return map[string]interface{}{"id": d.ID, "channel_id": d.ChannelID, "thread_ts": d.ThreadTS}, nil
}

// deleteDraft removes one cloud draft, so a composer cleared to empty text can
// actually clear it instead of writing an empty one that comes back.
func (m *manager) deleteDraft(teamID, draftID, ts string) (map[string]interface{}, error) {
	l := m.get(teamID)
	if l == nil {
		return nil, errNoSuchWorkspace
	}
	ctx, cancel := context.WithTimeout(context.Background(), 20*time.Second)
	defer cancel()
	if err := l.api.draftDelete(ctx, draftID, ts); err != nil {
		return nil, err
	}
	return map[string]interface{}{"accepted": true}, nil
}

func (m *manager) createChannel(teamID, name string, private bool) (map[string]interface{}, error) {
	l := m.get(teamID)
	if l == nil {
		return nil, errNoSuchWorkspace
	}
	name = strings.TrimSpace(strings.ToLower(name))
	if name == "" || strings.ContainsAny(name, " \t#") {
		return nil, errors.New("channel names are lowercase, with no spaces or #")
	}
	ctx, cancel := context.WithTimeout(context.Background(), 20*time.Second)
	defer cancel()
	id, err := l.api.createChannel(ctx, name, private)
	if err != nil {
		return nil, err
	}
	m.emit("channel_upsert", map[string]interface{}{"team_id": teamID, "id": id, "name": name, "is_member": true})
	return map[string]interface{}{"id": id, "name": name}, nil
}

func (m *manager) renameChannel(teamID, channelID, name string) error {
	l := m.get(teamID)
	if l == nil {
		return errNoSuchWorkspace
	}
	if err := needsIDs(channelID); err != nil {
		return err
	}
	name = strings.ToLower(strings.TrimSpace(name))
	if name == "" {
		return errBadArgs
	}
	ctx, cancel := context.WithTimeout(context.Background(), 20*time.Second)
	defer cancel()
	if err := l.api.renameChannel(ctx, channelID, name); err != nil {
		return err
	}
	m.emit("channel_upsert", map[string]interface{}{"team_id": teamID, "id": channelID, "name": name})
	return nil
}

func (m *manager) setTopic(teamID, channelID, topic string) error {
	l := m.get(teamID)
	if l == nil {
		return errNoSuchWorkspace
	}
	if err := needsIDs(channelID); err != nil {
		return err
	}
	ctx, cancel := context.WithTimeout(context.Background(), 20*time.Second)
	defer cancel()
	if err := l.api.setTopic(ctx, channelID, topic); err != nil {
		return err
	}
	m.emit("channel_upsert", map[string]interface{}{"team_id": teamID, "id": channelID, "topic": topic})
	return nil
}

// maxLiveSockets bounds how many workspaces hold a socket at once. Each one is a
// goroutine, a TLS connection and a cache; five is plenty for one person.
const maxLiveSockets = 5

// connectAll connects every stored workspace, up to the socket cap, and starts
// each one's socket. This is what the client calls at startup.
func (m *manager) connectAll() map[string]interface{} {
	// The count of records that would not open comes back with the answer: `connect_all` that
	// connects nothing and says nothing reads like a machine with no workspaces, which is a
	// different thing from a machine whose records will not open (review-log 328).
	records, unreadable := loadSessionsReport()
	connected := make([]string, 0, len(records))
	failed := map[string]string{}
	for _, rec := range records {
		if len(connected) >= maxLiveSockets {
			failed[rec.TeamID] = "over the socket cap"
			continue
		}
		if err := m.connect(rec.TeamID); err != nil {
			m.noteError(rec.TeamID, err)
			failed[rec.TeamID] = err.Error()
			continue
		}
		if err := m.startSocket(rec.TeamID); err != nil {
			failed[rec.TeamID] = err.Error()
			continue
		}
		connected = append(connected, rec.TeamID)
	}
	return map[string]interface{}{
		"connected":  connected,
		"failed":     failed,
		"unreadable": unreadable,
	}
}

// emojiTTL is how long a session serves its emoji table before asking again.
const emojiTTL = 10 * time.Minute

// emoji returns the workspace emoji table, custom ones included. The picker opens
// constantly, so the session keeps one table for emojiTTL; refresh asks Slack
// anyway. A failed fetch never replaces the table already held.
func (m *manager) emoji(teamID string, refresh bool) (map[string]interface{}, error) {
	l := m.get(teamID)
	if l == nil {
		return nil, errNoSuchWorkspace
	}
	ctx, cancel := context.WithTimeout(context.Background(), 30*time.Second)
	defer cancel()
	// The lock covers the cache, not the request. Holding it across a network call
	// means a second caller waits for the first one's round trip, and a slow
	// emoji.list makes the picker look frozen for reasons it cannot see.
	l.emojiMu.Lock()
	if !refresh && l.emojis != nil && time.Since(l.emojiAt) < emojiTTL {
		cached := l.emojis
		l.emojiMu.Unlock()
		return map[string]interface{}{"emoji": cached}, nil
	}
	stale := l.emojis
	l.emojiMu.Unlock()

	table, err := l.api.emojiList(ctx)
	if err != nil {
		// An old table beats an empty picker. A caller that asked for a refresh is
		// told it failed, and a dead session is never papered over.
		if refresh || stale == nil || errors.Is(err, errSessionDead) || errors.Is(err, errNotAJSON) {
			return nil, err
		}
		return map[string]interface{}{"emoji": stale}, nil
	}
	l.emojiMu.Lock()
	l.emojis, l.emojiAt = table, time.Now()
	l.emojiMu.Unlock()
	return map[string]interface{}{"emoji": table}, nil
}

// presence reports presence for a bounded set of users. The UI asks only about
// people it is drawing, never the whole workspace.
func (m *manager) presence(teamID string, users []string) (map[string]interface{}, error) {
	l := m.get(teamID)
	if l == nil {
		return nil, errNoSuchWorkspace
	}
	if len(users) > 50 {
		users = users[:50]
	}
	// Through the same cache the sidebar uses: presence changes slowly, and a UI
	// that redraws a DM list must not spend the workspace's rate limit on it.
	// presenceOf carries its own deadline.
	out := l.presenceOf(users)
	return map[string]interface{}{"presence": out}, nil
}

// dnd reports the account's do-not-disturb state, which the status line shows.
func (m *manager) dnd(teamID string) (map[string]interface{}, error) {
	l := m.get(teamID)
	if l == nil {
		return nil, errNoSuchWorkspace
	}
	ctx, cancel := context.WithTimeout(context.Background(), 20*time.Second)
	defer cancel()
	info, err := l.api.dndInfo(ctx)
	if err != nil {
		return nil, err
	}
	return map[string]interface{}{
		"enabled": info.DndEnabled, "snooze": info.SnoozeEnabled,
		"snooze_remaining": info.SnoozeRemaining, "next_end": info.NextEndTs,
	}, nil
}

// channels pages the channel directory. It is what the channel browser and the
// quick switcher read when a name is not in the sidebar.
func (m *manager) channels(teamID, cursor string, limit int) (map[string]interface{}, error) {
	l := m.get(teamID)
	if l == nil {
		return nil, errNoSuchWorkspace
	}
	ctx, cancel := context.WithTimeout(context.Background(), 30*time.Second)
	defer cancel()
	rows, next, err := l.api.conversationsPage(ctx, cursor, limit)
	if err != nil {
		return nil, err
	}
	out := make([]map[string]interface{}, 0, len(rows))
	for _, c := range rows {
		out = append(out, channelRowOf(c))
	}
	return map[string]interface{}{"channels": out, "next_cursor": next}, nil
}

// openDM opens, or creates, the conversation with one person (a DM) or with
// several (a group DM). Slack answers with the channel, which the UI then opens
// like any other channel; the id is stable, so opening the same set twice
// returns the same conversation.
func (m *manager) openDM(teamID string, userIDs []string) (map[string]interface{}, error) {
	l := m.get(teamID)
	if l == nil {
		return nil, errNoSuchWorkspace
	}
	seen := make(map[string]bool, len(userIDs))
	clean := userIDs[:0:0]
	for _, u := range userIDs {
		u = strings.TrimSpace(u)
		if u == "" || seen[u] {
			continue
		}
		seen[u] = true
		clean = append(clean, u)
	}
	switch {
	case len(clean) == 0:
		return nil, errBadArgs
	case len(clean) > 8:
		// Slack's own limit for a new group DM; refusing here keeps the error
		// ours and readable instead of a bare invalid_arguments.
		return nil, errTooManyPeople
	}
	ctx, cancel := context.WithTimeout(context.Background(), 20*time.Second)
	defer cancel()
	ch, err := l.api.openConversation(ctx, clean)
	if err != nil {
		return nil, err
	}
	kind := "dm"
	if len(clean) > 1 {
		kind = "mpdm"
	}
	l.setChannelKind(ch.ID, kind)
	m.emit("channel_upsert", map[string]interface{}{
		"team_id": teamID, "id": ch.ID, "name": ch.Name, "kind": kind, "is_member": true, "users": clean,
	})
	return map[string]interface{}{
		"channel_id": ch.ID, "name": ch.Name, "kind": kind, "users": clean,
	}, nil
}

func (m *manager) channelInfo(teamID, channelID string) (map[string]interface{}, error) {
	l := m.get(teamID)
	if l == nil {
		return nil, errNoSuchWorkspace
	}
	ctx, cancel := context.WithTimeout(context.Background(), 20*time.Second)
	defer cancel()
	c, err := l.api.conversationInfo(ctx, channelID)
	if err != nil {
		return nil, err
	}
	switch {
	case c.IsIm:
		l.setChannelKind(channelID, "dm")
	case c.IsMpim:
		l.setChannelKind(channelID, "mpdm")
	}
	pins, bookmarks := l.headerCounts(channelID)
	row := channelRowOf(c)
	// Slack names no DM, so the header had none and the client drew the id. The name is the
	// sidebar's own, already in memory; without one it stays empty and the client asks
	// (review-log 706).
	if c.IsIm {
		if name := l.userName(c.User); name != "" {
			row["name"] = name
		}
	}
	row["pins"], row["bookmarks"] = pins, bookmarks
	return row, nil
}

// headerCounts is the pin and bookmark count for a channel header. Both are
// decoration on a reply that already has its data, so they run side by side
// under one short deadline, and a count that did not arrive is -1, not zero.
func (l *live) headerCounts(channelID string) (pins, bookmarks int) {
	ctx, cancel := context.WithTimeout(context.Background(), 5*time.Second)
	defer cancel()
	pins, bookmarks = -1, -1
	done := make(chan struct{})
	go func() {
		defer close(done)
		if items, err := l.api.pinsList(ctx, channelID); err == nil {
			pins = len(items)
		}
	}()
	if items, err := l.api.bookmarksList(ctx, channelID); err == nil {
		bookmarks = len(items)
	}
	<-done
	return pins, bookmarks
}

func (m *manager) usergroups(teamID string) (map[string]interface{}, error) {
	l := m.get(teamID)
	if l == nil {
		return nil, errNoSuchWorkspace
	}
	ctx, cancel := context.WithTimeout(context.Background(), 30*time.Second)
	defer cancel()
	groups, err := l.api.userGroups(ctx)
	if err != nil {
		return nil, err
	}
	rows := make([]map[string]interface{}, 0, len(groups))
	for _, g := range groups {
		rows = append(rows, map[string]interface{}{
			"id": g.ID, "name": g.Name, "handle": g.Handle,
			"description": g.Description, "users": g.Users, "count": g.UserCount,
		})
	}
	return map[string]interface{}{"usergroups": rows}, nil
}

func (m *manager) prefs(teamID string) (map[string]interface{}, error) {
	l := m.get(teamID)
	if l == nil {
		return nil, errNoSuchWorkspace
	}
	ctx, cancel := context.WithTimeout(context.Background(), 30*time.Second)
	defer cancel()
	prefs, err := l.api.prefsGet(ctx)
	if err != nil {
		return nil, err
	}
	return map[string]interface{}{"prefs": prefs}, nil
}

func (m *manager) setPref(teamID, name string, value interface{}) error {
	l := m.get(teamID)
	if l == nil {
		return errNoSuchWorkspace
	}
	if name == "" {
		return errors.New("a preference needs a name")
	}
	ctx, cancel := context.WithTimeout(context.Background(), 20*time.Second)
	defer cancel()
	return l.api.prefsSet(ctx, name, value)
}

func (m *manager) ownProfile(teamID string) (map[string]interface{}, error) {
	l := m.get(teamID)
	if l == nil {
		return nil, errNoSuchWorkspace
	}
	ctx, cancel := context.WithTimeout(context.Background(), 20*time.Second)
	defer cancel()
	u, err := l.api.profileGet(ctx)
	if err != nil {
		return nil, err
	}
	return map[string]interface{}{
		"user_id":      l.rec.UserID,
		"user_name":    l.rec.UserName,
		"display_name": u.Profile.DisplayName,
		"real_name":    u.RealName,
		"title":        u.Profile.Title,
		"email":        u.Profile.Email,
		"avatar":       u.Profile.Image72,
		"status_emoji": u.Profile.StatusEmoji,
		"status_text":  u.Profile.StatusText,
	}, nil
}

// permalink asks Slack for the canonical link rather than building one from the
// team domain, which is wrong for enterprise grids and shared channels.
func (m *manager) permalink(teamID, channelID, ts string) (map[string]interface{}, error) {
	l := m.get(teamID)
	if l == nil {
		return nil, errNoSuchWorkspace
	}
	ctx, cancel := context.WithTimeout(context.Background(), 20*time.Second)
	defer cancel()
	link, err := l.api.getPermalink(ctx, channelID, ts)
	if err != nil {
		return nil, err
	}
	return map[string]interface{}{"permalink": link}, nil
}

func (m *manager) files(teamID, channelID, cursor string, limit int) (map[string]interface{}, error) {
	l := m.get(teamID)
	if l == nil {
		return nil, errNoSuchWorkspace
	}
	ctx, cancel := context.WithTimeout(context.Background(), 30*time.Second)
	defer cancel()
	rows, next, err := l.api.filesList(ctx, channelID, cursor, limit)
	if err != nil {
		return nil, err
	}
	out := make([]map[string]interface{}, 0, len(rows))
	for _, f := range rows {
		name := f.Name
		if name == "" {
			name = f.Title
		}
		out = append(out, map[string]interface{}{
			"id": f.ID, "name": name, "mimetype": f.Mimetype, "bytes": f.Size,
			"user_id": f.User, "created": f.Created, "permalink": f.Permalink,
		})
	}
	return map[string]interface{}{"files": out, "next_cursor": next}, nil
}

func (m *manager) searchFiles(teamID, query string, count, page int, sortBy string) (map[string]interface{}, error) {
	l := m.get(teamID)
	if l == nil {
		return nil, errNoSuchWorkspace
	}
	ctx, cancel := context.WithTimeout(context.Background(), 30*time.Second)
	defer cancel()
	rows, total, err := l.api.searchFiles(ctx, query, count, page, sortBy)
	if err != nil {
		return nil, err
	}
	out := make([]map[string]interface{}, 0, len(rows))
	for _, f := range rows {
		name := f.Name
		if name == "" {
			name = f.Title
		}
		out = append(out, map[string]interface{}{
			"id": f.ID, "name": name, "mimetype": f.Mimetype, "bytes": f.Size, "permalink": f.Permalink,
			"thread_ts": f.thread(),
		})
	}
	return map[string]interface{}{"query": query, "total": total, "files": out}, nil
}

// reactionsFor answers "who reacted with what", with names resolved from the
// session's user cache so the overlay does not need a second round trip per user.
func (m *manager) reactionsFor(teamID, channelID, ts string) (map[string]interface{}, error) {
	l := m.get(teamID)
	if l == nil {
		return nil, errNoSuchWorkspace
	}
	ctx, cancel := context.WithTimeout(context.Background(), 20*time.Second)
	defer cancel()
	rows, err := l.api.reactionsGet(ctx, channelID, ts)
	if err != nil {
		return nil, err
	}
	names := l.userNames(ctx)
	out := make([]map[string]interface{}, 0, len(rows))
	for _, r := range rows {
		people := make([]string, 0, len(r.Users))
		for _, u := range r.Users {
			if n, ok := names[u]; ok {
				people = append(people, n)
			} else {
				people = append(people, u)
			}
		}
		out = append(out, map[string]interface{}{"name": r.Name, "count": r.Count, "users": people})
	}
	return map[string]interface{}{"channel_id": channelID, "ts": ts, "reactions": out}, nil
}

func (m *manager) archiveChannel(teamID, channelID string) error {
	l := m.get(teamID)
	if l == nil {
		return errNoSuchWorkspace
	}
	// Archiving is not undoable from here, and an empty channel id is a caller
	// mistake that Slack would answer with an error of its own.
	if channelID == "" {
		return errBadArgs
	}
	ctx, cancel := context.WithTimeout(context.Background(), 20*time.Second)
	defer cancel()
	if err := l.api.archiveChannel(ctx, channelID); err != nil {
		return err
	}
	m.emit("channel_upsert", map[string]interface{}{"team_id": teamID, "id": channelID, "archived": true})
	return nil
}

// invite adds people to a channel. The list is bounded: an invite of hundreds is
// a mistake or an attack, not a feature.
func (m *manager) invite(teamID, channelID string, users []string) (map[string]interface{}, error) {
	l := m.get(teamID)
	if l == nil {
		return nil, errNoSuchWorkspace
	}
	if channelID == "" {
		return nil, errBadArgs
	}
	// An empty id in the list used to go to Slack with the rest, and Slack refuses
	// the whole invite for it. Drop them, and drop repeats, so one blank row in a
	// UI selection is not an error the person cannot explain.
	clean := make([]string, 0, len(users))
	seen := make(map[string]bool, len(users))
	for _, u := range users {
		if u == "" || seen[u] {
			continue
		}
		seen[u] = true
		clean = append(clean, u)
	}
	users = clean
	if len(users) == 0 {
		return nil, errors.New("nobody to invite")
	}
	if len(users) > 50 {
		return nil, errors.New("invite at most 50 people at a time")
	}
	ctx, cancel := context.WithTimeout(context.Background(), 30*time.Second)
	defer cancel()
	if err := l.api.inviteToChannel(ctx, channelID, users); err != nil {
		return nil, err
	}
	m.emit("members_changed", map[string]interface{}{"team_id": teamID, "channel_id": channelID, "added": users})
	return map[string]interface{}{"invited": len(users)}, nil
}

func (m *manager) kick(teamID, channelID, userID string) error {
	l := m.get(teamID)
	if l == nil {
		return errNoSuchWorkspace
	}
	// Removing somebody from a channel is the most damaging thing this sidecar can
	// do on a wrong id, and an empty one used to be sent to Slack.
	if channelID == "" || userID == "" {
		return errBadArgs
	}
	ctx, cancel := context.WithTimeout(context.Background(), 20*time.Second)
	defer cancel()
	if err := l.api.kickFromChannel(ctx, channelID, userID); err != nil {
		return err
	}
	m.emit("members_changed", map[string]interface{}{"team_id": teamID, "channel_id": channelID, "removed": []string{userID}})
	return nil
}
