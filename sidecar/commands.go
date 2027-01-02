package main

// One function for each thing the UI can ask of Slack. Method names and form
// fields are what Slack's own web client sends; the ones Slack does not
// document are marked "private", and each says what happens when it is refused.

import (
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"net/url"
	"sort"
	"strconv"
	"strings"
	"sync"
	"time"
)

type handler = func(*workspace, context.Context, args) (interface{}, error)

// ordered commands run one after another, in the order they were asked for.
var ordered = map[string]bool{
	"send": true, "edit": true, "delete": true, "react": true, "unreact": true, "pin": true, "unpin": true,
	"save": true, "unsave": true, "mark_read": true, "mark_unread": true, "mark_thread": true,
	"subscribe_thread": true, "slash": true, "schedule": true, "unschedule": true, "forward": true,
	"join": true, "leave": true, "mute": true, "notify": true, "set_keywords": true, "star": true, "set_topic": true, "set_purpose": true, "rename": true,
	"set_status": true, "set_presence": true, "snooze": true, "set_profile": true, "typing": true,
	// everything that changes something belongs here: protocol.md promises that what changes
	// is done one at a time in the order it was asked for, and these thirteen were not
	"create": true, "invite": true, "kick": true, "archive": true, "move": true,
	"create_section": true, "delete_section": true, "open_dm": true, "close_dm": true,
	"add_bookmark": true, "remove_bookmark": true, "remind": true, "finish_reminder": true,
}

// slow commands move a file, and take as long as it takes.
var slow = map[string]bool{"upload": true, "save_file": true}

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

	"dnd": (*workspace).dnd, "presence": (*workspace).presence,
	"prefs": (*workspace).prefs, "set_pref": (*workspace).setPref,
	"mark_all_read": (*workspace).markAllRead, "diagnostics": (*workspace).diagnostics,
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
	Emoji string `json:"emoji"`
	Next  string `json:"next_channel_section_id"`
	Page  struct {
		IDs []string `json:"channel_ids"`
	} `json:"channel_ids_page"`
}

// inOrder follows the list each section holds one link of.
func inOrder(sections []slackSection) []slackSection {
	byID := map[string]slackSection{}
	follows := map[string]bool{}
	for _, s := range sections {
		byID[s.ID] = s
		follows[s.Next] = true
	}
	var out []slackSection
	put := map[string]bool{}
	for _, s := range sections {
		if follows[s.ID] {
			continue
		}
		for at, ok := s, true; ok && !put[at.ID]; at, ok = byID[at.Next] {
			put[at.ID] = true
			out = append(out, at)
		}
	}
	for _, s := range sections { // a broken list still loses nothing
		if !put[s.ID] {
			out = append(out, s)
		}
	}
	return out
}

// habits is what somebody has set about being told things.
type habits struct {
	starred  []string
	muted    map[string]bool
	notify   map[string]string // everything, mentions or nothing, where it was set
	usual    string            // the same, where it was not
	keywords []string
	groups   []string // the user groups one is in
}

// level is Slack's word for how much to say, as one of our three.
func level(word string) string {
	switch {
	case word == "everything" || word == "all":
		return "everything"
	case strings.HasPrefix(word, "mentions"):
		return "mentions"
	case word == "nothing" || word == "none":
		return "nothing"
	}
	return ""
}

func (w *workspace) boot(ctx context.Context) (channels []slackChannel, set habits, err error) {
	set.muted, set.notify = map[string]bool{}, map[string]string{}
	var got struct {
		Channels []slackChannel  `json:"channels"`
		IMs      []slackChannel  `json:"ims"`
		Starred  json.RawMessage `json:"starred"`
		Prefs    struct {
			Muted string `json:"muted_channels"`
			All   string `json:"all_notifications_prefs"`
			Words string `json:"highlight_words"`
		} `json:"prefs"`
		Subteams struct {
			Self []string `json:"self"`
		} `json:"subteams"`
	}
	// private
	err = w.call(ctx, "client.userBoot", form("version_all_channels", "false", "return_all_relevant_mpdms", "true"), &got)
	if err == nil {
		_ = json.Unmarshal(got.Starred, &set.starred)
		for _, id := range strings.Split(got.Prefs.Muted, ",") {
			set.muted[id] = true
		}
		set.keywords, set.groups = listed(got.Prefs.Words), got.Subteams.Self
		var all struct {
			Channels map[string]struct {
				Muted   bool   `json:"muted"`
				Desktop string `json:"desktop"`
			} `json:"channels"`
			Global struct {
				Desktop string `json:"global_desktop"`
			} `json:"global"`
		}
		_ = json.Unmarshal([]byte(got.Prefs.All), &all)
		for id, c := range all.Channels {
			if c.Muted {
				set.muted[id] = true
			}
			if how := level(c.Desktop); how != "" {
				set.notify[id] = how
			}
		}
		set.usual = level(all.Global.Desktop)
		for i := range got.IMs {
			got.IMs[i].IsIM = true
		}
		return append(got.Channels, got.IMs...), set, nil
	}
	if !said(err) {
		return nil, set, err
	}
	// refused: the documented way knows no stars and no mutes, but every channel
	cursor := ""
	for range 10 {
		var page struct {
			Channels []slackChannel `json:"channels"`
			Meta     struct {
				Next string `json:"next_cursor"`
			} `json:"response_metadata"`
		}
		err = w.call(ctx, "users.conversations", form("types", "public_channel,private_channel,mpim,im",
			"exclude_archived", "true", "limit", "200", "cursor", cursor), &page)
		if err != nil {
			return nil, set, err
		}
		channels = append(channels, page.Channels...)
		if cursor = page.Meta.Next; cursor == "" {
			break
		}
	}
	return channels, set, nil
}

// shownDMs is how many conversations the sidebar lists, newest first. Slack's
// own sidebar stops at a number like it.
const shownDMs = 50

func (w *workspace) sidebar(ctx context.Context, _ args) (interface{}, error) {
	var (
		both     sync.WaitGroup
		channels []slackChannel
		set      habits
		bootErr  error
		count    counts
		countErr error
		sortErr  error
		sections struct {
			List []slackSection `json:"channel_sections"`
		}
	)
	both.Add(3)
	go func() { defer both.Done(); channels, set, bootErr = w.boot(ctx) }()
	go func() { defer both.Done(); count, countErr = w.api.clientCounts(ctx) }()
	go func() {
		defer both.Done()
		sortErr = w.call(ctx, "users.channelSections.list", nil, &sections) // private
	}()
	both.Wait()
	// what Slack will not say is done without. What did not get here is asked for
	// again, or everything would look read and out of order until the next time.
	for _, err := range []error{bootErr, passing(countErr), passing(sortErr)} {
		if err != nil {
			return nil, err
		}
	}

	counted := map[string]countItem{}
	for _, list := range [][]countItem{count.Channels, count.IMs, count.MPIMs} {
		for _, c := range list {
			counted[c.ID] = c
		}
	}
	byID := map[string]wireChannel{}
	latest := map[string]string{}
	var ids []string
	for _, raw := range channels {
		ch := raw.wire()
		c, has := counted[ch.ID]
		if raw.IsArchived || !ch.IsMember {
			continue
		}
		if (ch.Kind == "dm" || ch.Kind == "group_dm") && raw.IsOpen != nil && !*raw.IsOpen && !c.HasUnreads {
			continue
		}
		if has {
			ch.Mention = c.MentionCount
			if c.LastRead != "" {
				ch.LastRead = c.LastRead
			}
			if c.HasUnreads {
				ch.Unread = 1
			}
		}
		ch.Muted = set.muted[ch.ID] || c.Muted
		ch.Notify = set.notify[ch.ID]
		latest[ch.ID] = c.Latest
		byID[ch.ID] = ch
		ids = append(ids, ch.ID)
	}

	// whoever is written to most recently comes first; channels go by name
	sort.SliceStable(ids, func(a, b int) bool {
		x, y := byID[ids[a]], byID[ids[b]]
		if x.Kind == "dm" || x.Kind == "group_dm" {
			if y.Kind == "dm" || y.Kind == "group_dm" {
				return latest[x.ID] > latest[y.ID]
			}
			return false
		}
		if y.Kind == "dm" || y.Kind == "group_dm" {
			return true
		}
		return x.Name < y.Name
	})

	w.names(byID, ids)

	put := map[string]bool{}
	take := func(from []string) []string {
		out := []string{}
		for _, id := range from {
			if _, ok := byID[id]; ok && !put[id] {
				put[id] = true
				out = append(out, id)
			}
		}
		return out
	}
	out := []wireSection{}
	order := inOrder(sections.List)
	// what somebody has sorted themselves is spoken for before the rest is dealt
	sorted := map[string][]string{}
	hasStars := false
	for _, s := range order {
		if s.Type == "stars" {
			hasStars = true
			sorted[s.ID] = take(append(s.Page.IDs, set.starred...))
		}
	}
	for _, s := range order {
		if s.Type == "standard" {
			sorted[s.ID] = take(s.Page.IDs)
		}
	}
	if !hasStars {
		if stars := take(set.starred); len(stars) > 0 {
			out = append(out, wireSection{Name: "Starred", Kind: "stars", ChannelIDs: stars})
		}
	}
	rest := func(want func(wireChannel) bool, most int) []string {
		var from []string
		for _, id := range ids {
			if !put[id] && want(byID[id]) && (most == 0 || len(from) < most || byID[id].Unread > 0) {
				from = append(from, id)
			}
		}
		return take(from)
	}
	isApp := func(c wireChannel) bool {
		u, ok := w.user(c.UserID)
		return c.Kind == "dm" && ok && u.IsBot
	}
	had := map[string]bool{}
	for _, s := range append(order, slackSection{Type: "channels"}, slackSection{Type: "direct_messages"}, slackSection{Type: "recent_apps"}) {
		section := wireSection{ID: s.ID, Name: s.Name, Kind: s.Type}
		switch s.Type {
		case "stars", "standard":
			section.ChannelIDs = sorted[s.ID]
			if s.Type == "stars" {
				section.Name = "Starred"
			}
			if s.Emoji != "" {
				section.Name = ":" + s.Emoji + ": " + s.Name
			}
		case "channels":
			section.Name = "Channels"
			section.ChannelIDs = rest(func(c wireChannel) bool { return c.Kind == "channel" || c.Kind == "private" }, 0)
		case "direct_messages":
			section.Name = "Direct messages"
			section.ChannelIDs = rest(func(c wireChannel) bool { return c.Kind != "channel" && c.Kind != "private" && !isApp(c) }, shownDMs)
		case "recent_apps":
			section.Name = "Apps"
			section.ChannelIDs = rest(isApp, shownDMs)
		default:
			section.ChannelIDs = take(s.Page.IDs)
			if section.Name == "" {
				section.Name = "External connections"
			}
		}
		// the three Slack always has are here once, and an empty one of its own is not
		if s.Type != "standard" && len(section.ChannelIDs) == 0 || had[s.Type] && s.Type != "standard" {
			continue
		}
		had[s.Type] = true
		out = append(out, section)
	}

	list := []wireChannel{}
	var watch []string
	for _, id := range ids {
		if put[id] {
			list = append(list, byID[id])
			if u := byID[id].UserID; u != "" {
				watch = append(watch, u)
			}
		}
	}
	w.watch(watch)
	go w.know(w.who.UserID)
	return obj{
		"sections": out, "channels": list,
		"threads":  obj{"unread": count.Threads.HasUnreads, "mention": count.Threads.MentionCount},
		"keywords": set.keywords, "groups": set.groups, "notify": set.usual,
	}, nil
}

// passing is an error that will not be there the next time, or nil.
func passing(err error) error {
	var limited *rateLimit
	var lost *url.Error
	if errors.As(err, &limited) || errors.As(err, &lost) || ended(err) {
		return err
	}
	return nil
}

// listed are the parts of a list written with commas, with nothing empty in it.
func listed(list string) []string {
	out := []string{}
	for _, word := range strings.Split(list, ",") {
		if word = strings.TrimSpace(word); word != "" {
			out = append(out, word)
		}
	}
	return out
}

// names gives every conversation the name of who is in it.
func (w *workspace) names(byID map[string]wireChannel, ids []string) {
	var who []string
	for _, id := range ids {
		if u := byID[id].UserID; u != "" && len(who) < 2*shownDMs {
			who = append(who, u)
		}
	}
	w.know(who...)
	for _, id := range ids {
		byID[id] = w.named(byID[id])
	}
}

func (w *workspace) named(ch wireChannel) wireChannel {
	if ch.Kind == "dm" {
		if u, ok := w.user(ch.UserID); ok {
			ch.Name = u.DisplayName
			if ch.Name == "" {
				ch.Name = u.Name
			}
			if u.IsDeleted {
				ch.Name += " (gone)"
			}
		} else if ch.Name == "" {
			ch.Name = ch.UserID
		}
	}
	return ch
}

// ---- reading ----

func (w *workspace) wires(channel string, from []slackMessage) []wireMessage {
	out := make([]wireMessage, 0, len(from))
	for _, m := range from {
		out = append(out, m.wire(channel))
	}
	// the words do not wait for the names of who said them: the page is what is being
	// drawn, and the names arrive as user_upsert. waiting here cost up to nameWait on a
	// cold channel, which is four times the cold-switch budget in ui-spec 9.1
	// what is being drawn is what eviction must not take, and this is the sidecar's only
	// sight of it: the people in the answer it is about to send
	w.screenOn(people(out)...)
	go w.know(people(out)...)
	return out
}

func (w *workspace) history(ctx context.Context, in args) (interface{}, error) {
	if in.Around != "" {
		return w.around(ctx, in)
	}
	page, err := w.api.history(ctx, in.ChannelID, in.Before, in.Limit)
	if err != nil {
		return nil, err
	}
	return obj{
		"channel_id": in.ChannelID, "before": in.Before, "has_more": page.HasMore,
		"messages": w.wires(in.ChannelID, page.Messages),
	}, nil
}

// around is the page with one message in the middle of it.
func (w *workspace) around(ctx context.Context, in args) (interface{}, error) {
	var older, newer historyPage
	err := w.call(ctx, "conversations.history", form("channel", in.ChannelID, "latest", in.Around,
		"inclusive", "true", "limit", "30"), &older)
	if err != nil {
		return nil, err
	}
	err = w.call(ctx, "conversations.history", form("channel", in.ChannelID, "oldest", in.Around, "limit", "30"), &newer)
	if err != nil {
		return nil, err
	}
	all := append(older.Messages, newer.Messages...)
	return obj{
		"channel_id": in.ChannelID, "around": in.Around, "has_more": older.HasMore, "has_newer": newer.HasMore,
		"messages": w.wires(in.ChannelID, all),
	}, nil
}

func (w *workspace) thread(ctx context.Context, in args) (interface{}, error) {
	var all []slackMessage
	cursor := ""
	for range 5 { // a thread longer than a thousand is read in Slack
		var page historyPage
		err := w.call(ctx, "conversations.replies", form("channel", in.ChannelID, "ts", in.RootTS,
			"limit", "200", "cursor", cursor), &page)
		if err != nil {
			return nil, err
		}
		for _, m := range page.Messages {
			// every page begins with the root again
			if len(all) == 0 || m.TS != all[0].TS {
				all = append(all, m)
			}
		}
		if cursor = page.ResponseMetadata.NextCursor; cursor == "" || !page.HasMore {
			break
		}
	}
	out := obj{"channel_id": in.ChannelID, "root_ts": in.RootTS, "replies": []wireMessage{}}
	if len(all) > 0 {
		wires := w.wires(in.ChannelID, all)
		if all[0].TS == in.RootTS {
			out["root"], out["subscribed"], out["last_read"] = wires[0], all[0].Subscribed, all[0].LastRead
			wires = wires[1:]
		}
		out["replies"] = wires
	}
	return out, nil
}

// one reads a single message, a reply or not.
//
// conversations.replies takes a thread's root ts. Given a reply's own ts, Slack answers with
// the root, which is why the ts is checked rather than trusted. When it comes back without the
// message that was asked for, the message is still in the channel's history, and asking for
// exactly that second is one call - much better than dropping a saved reply and calling it gone.
func (w *workspace) one(ctx context.Context, channel, ts string) (wireMessage, error) {
	var page historyPage
	err := w.call(ctx, "conversations.replies", form("channel", channel, "ts", ts, "limit", "1", "inclusive", "true"), &page)
	if err != nil {
		return wireMessage{}, err
	}
	for _, m := range page.Messages {
		if m.TS == ts {
			return m.wire(channel), nil
		}
	}
	var here historyPage
	err = w.call(ctx, "conversations.history", form("channel", channel, "oldest", ts, "latest", ts,
		"inclusive", "true", "limit", "1"), &here)
	if err != nil {
		return wireMessage{}, err
	}
	for _, m := range here.Messages {
		if m.TS == ts {
			return m.wire(channel), nil
		}
	}
	return wireMessage{}, &apiError{Code: "message_not_found"}
}

func (w *workspace) channel(ctx context.Context, id string) (wireChannel, error) {
	var got struct {
		Channel slackChannel `json:"channel"`
	}
	err := w.call(ctx, "conversations.info", form("channel", id, "include_num_members", "true"), &got)
	if err != nil {
		return wireChannel{}, err
	}
	ch := got.Channel.wire()
	w.know(ch.UserID)
	return w.named(ch), nil
}

func (w *workspace) channelInfo(ctx context.Context, in args) (interface{}, error) {
	ch, err := w.channel(ctx, in.ChannelID)
	return obj{"channel": ch}, err
}

type nextPage struct {
	Next string `json:"next_cursor"`
}

func (w *workspace) directory(ctx context.Context, in args) (interface{}, error) {
	switch in.Kind {
	case "members":
		return w.members(ctx, in)
	case "users":
		return w.findUsers(ctx, in)
	}
	return w.findChannels(ctx, in)
}

func (w *workspace) members(ctx context.Context, in args) (interface{}, error) {
	var got struct {
		Members []string `json:"members"`
		Meta    nextPage `json:"response_metadata"`
	}
	if err := w.call(ctx, "conversations.members", form("channel", in.ChannelID, "limit", "100", "cursor", in.Cursor), &got); err != nil {
		return nil, err
	}
	w.know(got.Members...)
	list := []wireUser{}
	for _, id := range got.Members {
		u, ok := w.user(id)
		if !ok {
			u = wireUser{ID: id, Name: id}
		}
		list = append(list, u)
	}
	return obj{"users": list, "next_cursor": got.Meta.Next}, nil
}

// withPresence fills in a presence the answer did not carry, from what the socket has already told
// us. users.list and Slack's own people search have no presence in them, so without this a directory
// read says nothing about who is around even when the session knows - which is the same gap as
// dropping the event, one step further on.
func (w *workspace) withPresence(u wireUser) wireUser {
	if u.Presence != "" {
		return u
	}
	if was, ok := w.user(u.ID); ok {
		u.Presence = was.Presence
	}
	return u
}

// find asks Slack's own search box for channels or people.
func (w *workspace) find(ctx context.Context, module, query string, items interface{}) error {
	var got struct {
		Items json.RawMessage `json:"items"`
	}
	// private
	err := w.call(ctx, "search.modules", form("module", module, "query", query, "count", "50", "page", "1"), &got)
	if err != nil {
		return err
	}
	return json.Unmarshal(got.Items, items)
}

func (w *workspace) findUsers(ctx context.Context, in args) (interface{}, error) {
	list := []wireUser{}
	if in.Query != "" {
		var found []slackUser
		if w.find(ctx, "people", in.Query, &found) == nil && len(found) > 0 {
			for _, u := range found {
				if u.Deleted { // the paged path below hides them, so this one must too
					continue
				}
				w.meet(u.wire())
				list = append(list, w.withPresence(u.wire()))
			}
			return obj{"users": list, "next_cursor": ""}, nil
		}
	}
	cursor, query := in.Cursor, strings.ToLower(in.Query)
	for range 5 {
		var got struct {
			Members []slackUser `json:"members"`
			Meta    nextPage    `json:"response_metadata"`
		}
		if err := w.call(ctx, "users.list", form("limit", "200", "cursor", cursor), &got); err != nil {
			return nil, err
		}
		for _, u := range got.Members {
			has := strings.Contains(strings.ToLower(u.Name+" "+u.Profile.DisplayName+" "+u.Profile.RealName), query)
			if has && !u.Deleted {
				w.meet(u.wire())
				list = append(list, w.withPresence(u.wire()))
			}
		}
		if cursor = got.Meta.Next; cursor == "" || query == "" || len(list) >= 50 {
			break
		}
	}
	return obj{"users": list, "next_cursor": cursor}, nil
}

func (w *workspace) findChannels(ctx context.Context, in args) (interface{}, error) {
	list := []wireChannel{}
	if in.Query != "" {
		var found []struct {
			slackChannel
			Members int             `json:"member_count"`
			Topic   json.RawMessage `json:"topic"`
			Purpose json.RawMessage `json:"purpose"`
		}
		if w.find(ctx, "channels", in.Query, &found) == nil && len(found) > 0 {
			for _, f := range found {
				ch := f.slackChannel.wire()
				// the browser offers join only on an explicit false, which wire() already
				// gives: a search result that does not say is_member is unknown, not absent
				ch.MemberCount = max(ch.MemberCount, f.Members)
				ch.Topic, ch.Purpose = words(f.Topic), words(f.Purpose)
				list = append(list, ch)
			}
			return obj{"channels": list, "next_cursor": ""}, nil
		}
	}
	cursor, query := in.Cursor, strings.ToLower(in.Query)
	for range 5 {
		var got struct {
			Channels []slackChannel `json:"channels"`
			Meta     nextPage       `json:"response_metadata"`
		}
		err := w.call(ctx, "conversations.list", form("limit", "200", "cursor", cursor,
			"exclude_archived", "true", "types", "public_channel"), &got)
		if err != nil {
			return nil, err
		}
		for _, c := range got.Channels {
			if strings.Contains(strings.ToLower(c.Name+" "+c.Purpose.Value), query) {
				list = append(list, c.wire())
			}
		}
		if cursor = got.Meta.Next; cursor == "" || query == "" || len(list) >= 50 {
			break
		}
	}
	return obj{"channels": list, "next_cursor": cursor}, nil
}

// words is a topic, which is a string in one place and {value} in another.
func words(raw json.RawMessage) string {
	var s string
	if json.Unmarshal(raw, &s) == nil {
		return s
	}
	var v struct {
		Value string `json:"value"`
	}
	_ = json.Unmarshal(raw, &v)
	return v.Value
}

func (w *workspace) person(ctx context.Context, in args) (interface{}, error) {
	u, err := w.fetchUser(ctx, in.UserID)
	if err != nil {
		return nil, err
	}
	var here struct {
		Presence string `json:"presence"`
	}
	var dnd struct {
		On     bool  `json:"dnd_enabled"`
		Start  int64 `json:"next_dnd_start_ts"`
		End    int64 `json:"next_dnd_end_ts"`
		Snooze bool  `json:"snooze_enabled"`
	}
	if w.call(ctx, "users.getPresence", form("user", in.UserID), &here) == nil {
		u.Presence = here.Presence
	}
	if w.call(ctx, "dnd.info", form("user", in.UserID), &dnd) == nil {
		now := time.Now().Unix()
		if dnd.Snooze || dnd.On && dnd.Start <= now && now < dnd.End {
			u.Presence = "dnd"
		}
	}
	w.meet(u)
	return obj{"user": u}, nil
}

// ---- writing ----

func (w *workspace) send(ctx context.Context, in args) (interface{}, error) {
	f := form("channel", in.ChannelID, "text", in.Text, "thread_ts", in.ThreadTS, "client_msg_id", in.ClientID,
		"unfurl_links", "true", "unfurl_media", "true")
	if in.Broadcast && in.ThreadTS != "" {
		f.Set("reply_broadcast", "true")
	}
	var got struct {
		Channel string       `json:"channel"`
		TS      string       `json:"ts"`
		Message slackMessage `json:"message"`
	}
	if err := w.call(ctx, "chat.postMessage", f, &got); err != nil {
		return nil, err
	}
	m := got.Message
	m.TS = got.TS
	if m.ThreadTS == "" {
		m.ThreadTS = in.ThreadTS
	}
	if m.Text == "" {
		m.Text = in.Text
	}
	m.User, m.ClientID, m.Subtype = w.who.UserID, in.ClientID, ""
	return obj{"message": m.wire(in.ChannelID), "client_id": in.ClientID}, nil
}

// edit changes a message and, unless Slack is delivering events to say so, says so
// itself. Slack sends message_changed for an edit while the socket is live, and that
// stays Slack's job: emitting as well would draw the edit twice. While the socket is
// down, or dialled and still waiting for hello, an edit used to be accepted and show
// nothing, which is what this covers.
func (w *workspace) edit(ctx context.Context, in args) (interface{}, error) {
	var got struct {
		Channel string       `json:"channel"`
		TS      string       `json:"ts"`
		Text    string       `json:"text"`
		Message slackMessage `json:"message"`
	}
	if err := w.call(ctx, "chat.update", form("channel", in.ChannelID, "ts", in.TS, "text", in.Text), &got); err != nil {
		return done(err)
	}
	if w.listening() {
		return done(nil)
	}
	m := got.Message
	if m.TS == "" {
		m.TS = in.TS
	}
	if m.Text == "" {
		m.Text = in.Text
	}
	if m.User == "" {
		m.User = w.who.UserID
	}
	channel := got.Channel
	if channel == "" {
		channel = in.ChannelID
	}
	said := m.wire(channel)
	if said.EditedTS == "" {
		said.EditedTS = strconv.FormatFloat(float64(time.Now().UnixNano())/1e9, 'f', 6, 64)
	}
	w.emit("message_changed", said)
	return done(nil)
}

func (w *workspace) remove(ctx context.Context, in args) (interface{}, error) {
	return done(w.call(ctx, "chat.delete", form("channel", in.ChannelID, "ts", in.TS), nil), "message_not_found")
}

func (w *workspace) schedule(ctx context.Context, in args) (interface{}, error) {
	var got struct {
		ID string `json:"scheduled_message_id"`
		At int64  `json:"post_at"`
	}
	err := w.call(ctx, "chat.scheduleMessage", form("channel", in.ChannelID, "text", in.Text,
		"thread_ts", in.ThreadTS, "post_at", strconv.FormatInt(in.At, 10)), &got)
	return obj{"id": got.ID, "at": got.At}, err
}

func (w *workspace) scheduled(ctx context.Context, _ args) (interface{}, error) {
	var got struct {
		List []struct {
			ID      string `json:"id"`
			Channel string `json:"channel_id"`
			At      int64  `json:"post_at"`
			Text    string `json:"text"`
		} `json:"scheduled_messages"`
	}
	if err := w.call(ctx, "chat.scheduledMessages.list", form("limit", "100"), &got); err != nil {
		return nil, err
	}
	list := []obj{}
	for _, s := range got.List {
		list = append(list, obj{"id": s.ID, "channel_id": s.Channel, "at": s.At, "text": s.Text})
	}
	return obj{"scheduled": list}, nil
}

func (w *workspace) unschedule(ctx context.Context, in args) (interface{}, error) {
	return done(w.call(ctx, "chat.deleteScheduledMessage", form("channel", in.ChannelID, "scheduled_message_id", in.ID), nil))
}

func (w *workspace) link(ctx context.Context, channel, ts string) (string, error) {
	var got struct {
		Link string `json:"permalink"`
	}
	err := w.call(ctx, "chat.getPermalink", form("channel", channel, "message_ts", ts), &got)
	return got.Link, err
}

func (w *workspace) permalink(ctx context.Context, in args) (interface{}, error) {
	link, err := w.link(ctx, in.ChannelID, in.TS)
	return obj{"url": link}, err
}

// forward sends a message's link on; Slack shows the message under it.
func (w *workspace) forward(ctx context.Context, in args) (interface{}, error) {
	link, err := w.link(ctx, in.ChannelID, in.TS)
	if err != nil {
		return nil, err
	}
	in.ChannelID, in.TS, in.Text = in.To, "", strings.TrimSpace(in.Text+"\n<"+link+">")
	return w.send(ctx, in)
}

// slash runs a command of Slack's or of an app's.
func (w *workspace) slash(ctx context.Context, in args) (interface{}, error) {
	var got struct {
		Response string `json:"response"`
	}
	name := "/" + strings.TrimPrefix(in.Name, "/")
	// private
	err := w.call(ctx, "chat.command", form("channel", in.ChannelID, "command", name, "disp", name,
		"text", in.Text, "thread_ts", in.ThreadTS, "client_token", "web-"+strconv.FormatInt(time.Now().UnixMilli(), 10)), &got)
	return obj{"text": got.Response}, err
}

func (w *workspace) slashList(ctx context.Context, _ args) (interface{}, error) {
	type one struct {
		Name  string `json:"name"`
		Desc  string `json:"desc"`
		Usage string `json:"usage"`
	}
	var got struct {
		Commands json.RawMessage `json:"commands"`
	}
	// private; it is a list on some workspaces and a map on others
	if err := w.call(ctx, "commands.list", nil, &got); err != nil {
		return nil, err
	}
	var list []one
	if json.Unmarshal(got.Commands, &list) != nil {
		var byName map[string]one
		_ = json.Unmarshal(got.Commands, &byName)
		for name, c := range byName {
			c.Name = name
			list = append(list, c)
		}
	}
	out := []one{}
	for _, c := range list {
		c.Name = strings.TrimPrefix(c.Name, "/")
		if c.Name != "" {
			out = append(out, c)
		}
	}
	sort.Slice(out, func(a, b int) bool { return out[a].Name < out[b].Name })
	return obj{"commands": out}, nil
}

func (w *workspace) typing(_ context.Context, in args) (interface{}, error) {
	v := obj{"type": "user_typing", "channel": in.ChannelID}
	if in.ThreadTS != "" {
		v["thread_ts"] = in.ThreadTS
	}
	return done(w.say(v), "offline")
}

// ---- reactions, pins, what is kept for later ----

func (w *workspace) react(ctx context.Context, in args) (interface{}, error) {
	// one emoji goes by several names, and Slack takes only its own
	var err error
	for _, name := range append([]string{in.Emoji}, in.Others...) {
		err = w.call(ctx, "reactions.add", form("channel", in.ChannelID, "timestamp", in.TS, "name", name), nil)
		if !said(err, "invalid_name") {
			break
		}
	}
	return done(err, "already_reacted")
}

func (w *workspace) unreact(ctx context.Context, in args) (interface{}, error) {
	return done(w.call(ctx, "reactions.remove", form("channel", in.ChannelID, "timestamp", in.TS, "name", in.Emoji), nil), "no_reaction")
}

func (w *workspace) emojiList(ctx context.Context, _ args) (interface{}, error) {
	var got struct {
		Emoji map[string]string `json:"emoji"`
	}
	if err := w.call(ctx, "emoji.list", nil, &got); err != nil {
		return nil, err
	}
	names, aliases := []string{}, map[string]string{}
	for name, where := range got.Emoji {
		if of, ok := strings.CutPrefix(where, "alias:"); ok {
			aliases[name] = of
		} else {
			names = append(names, name)
		}
	}
	sort.Strings(names)
	total := len(names)
	if total > maxEmojiNames {
		names = names[:maxEmojiNames]
	}
	return obj{"names": names, "aliases": aliases, "total": total}, nil
}

func (w *workspace) pin(ctx context.Context, in args) (interface{}, error) {
	return done(w.call(ctx, "pins.add", form("channel", in.ChannelID, "timestamp", in.TS), nil), "already_pinned")
}

func (w *workspace) unpin(ctx context.Context, in args) (interface{}, error) {
	return done(w.call(ctx, "pins.remove", form("channel", in.ChannelID, "timestamp", in.TS), nil), "no_pin", "not_pinned")
}

func (w *workspace) pins(ctx context.Context, in args) (interface{}, error) {
	var got struct {
		Items []struct {
			Message *slackMessage `json:"message"`
		} `json:"items"`
	}
	if err := w.call(ctx, "pins.list", form("channel", in.ChannelID), &got); err != nil {
		return nil, err
	}
	var from []slackMessage
	for _, item := range got.Items {
		if item.Message != nil {
			from = append(from, *item.Message)
		}
	}
	return obj{"found": w.wires(in.ChannelID, from)}, nil
}

// reactions is who reacted with what, all of them. A message carries a truncated
// list once it has more than a few reactors - protocol.md says so of the Reaction
// type - and this is the only way to open the number the UI is drawing.
func (w *workspace) reactions(ctx context.Context, in args) (interface{}, error) {
	var got struct {
		Message struct {
			Reactions []wireReaction `json:"reactions"`
		} `json:"message"`
	}
	err := w.call(ctx, "reactions.get", form("channel", in.ChannelID, "timestamp", in.TS, "full", "true"), &got)
	if err != nil {
		return nil, err
	}
	list := got.Message.Reactions
	if list == nil {
		list = []wireReaction{}
	}
	var who []string
	for _, r := range list {
		who = append(who, r.Users...)
	}
	w.know(who...)
	return obj{"channel_id": in.ChannelID, "ts": in.TS, "reactions": list}, nil
}

func (w *workspace) save(ctx context.Context, in args) (interface{}, error) {
	w.forgetScreens()
	f := form("item_type", "message", "item_id", in.ChannelID, "ts", in.TS)
	if in.At > 0 {
		f.Set("date_due", strconv.FormatInt(in.At, 10))
	}
	err := w.call(ctx, "saved.add", f, nil) // private
	if in.At > 0 && said(err, "already_saved") {
		err = w.call(ctx, "saved.update", f, nil) // private
	}
	return done(err, "already_saved")
}

func (w *workspace) unsave(ctx context.Context, in args) (interface{}, error) {
	w.forgetScreens()
	return done(w.call(ctx, "saved.delete", form("item_type", "message", "item_id", in.ChannelID, "ts", in.TS), nil), "not_saved", "item_not_found") // private
}

// each reads many messages at once, and leaves out the ones that are gone.
func (w *workspace) each(ctx context.Context, at [][2]string) []wireMessage {
	out := make([]wireMessage, len(at))
	errs := make([]error, len(at))
	var all sync.WaitGroup
	few := make(chan struct{}, 6)
	for i, where := range at {
		all.Add(1)
		few <- struct{}{}
		go func() {
			defer all.Done()
			defer func() { <-few }()
			out[i], errs[i] = w.one(ctx, where[0], where[1])
		}()
	}
	all.Wait()
	kept := []wireMessage{}
	for _, m := range out {
		if m.TS != "" {
			kept = append(kept, m)
		}
	}
	w.sayWhatCouldNotBeRead(errs)
	w.know(people(kept)...)
	return kept
}

// sayWhatCouldNotBeRead says so when a screen could not be built in full. A message that is
// gone is not a fault - the list is allowed to be shorter than the ids it was asked for - but
// a rate limit is, and without this a rate limit and a deleted message look exactly the same:
// a screen with holes in it and no word about why.
func (w *workspace) sayWhatCouldNotBeRead(errs []error) {
	limited, other := 0, 0
	for _, err := range errs {
		var rl *rateLimit
		switch {
		case err == nil:
		case said(err, "message_not_found"):
		case errors.As(err, &rl):
			limited++
		default:
			other++
		}
	}
	if limited+other == 0 {
		return
	}
	what := fmt.Sprintf("%d of the %d messages here could not be read", limited+other, len(errs))
	if limited > 0 {
		what += ": slack is rate limiting us"
	}
	w.emit("error", obj{"code": "partial", "message": what})
}

func (w *workspace) saved(ctx context.Context, _ args) (interface{}, error) {
	w.mu.Lock()
	held, fresh := w.savedOut, w.savedOut != nil && time.Since(w.savedFor) < screenCache
	w.mu.Unlock()
	if fresh {
		return held, nil
	}
	var got struct {
		Items []struct {
			Type    string `json:"item_type"`
			Channel string `json:"item_id"`
			TS      string `json:"ts"`
			Due     int64  `json:"date_due"`
		} `json:"saved_items"`
	}
	if err := w.call(ctx, "saved.list", form("filter", "saved", "limit", "40"), &got); err != nil { // private
		return nil, err
	}
	var at [][2]string
	due := map[string]int64{}
	for _, item := range got.Items {
		if item.Type == "message" {
			at = append(at, [2]string{item.Channel, item.TS})
			if item.Due > 0 {
				due[item.TS] = item.Due
			}
		}
	}
	kept := w.each(ctx, at)
	out := obj{"found": kept, "due": due}
	// a screen that could not read everything is not kept: the second open would show the same
	// holes and say nothing about them, and the one thing that screen exists to say is that
	// something could not be read
	if len(kept) == len(at) {
		w.mu.Lock()
		w.savedOut, w.savedFor = out, time.Now()
		w.mu.Unlock()
	}
	return out, nil
}

// forgetScreens drops what a screen was answered, because something just changed it.
func (w *workspace) forgetScreens() {
	w.mu.Lock()
	w.savedOut, w.activityOut = nil, nil
	w.mu.Unlock()
}

// forgetActivity drops the held Activity answer and nothing else. Activity is the one screen whose
// whole job is to be current, so a mention arriving while it is open must not wait out the minute
// that Later keeps: a saved message does not become urgent, and a mention does.
func (w *workspace) forgetActivity() {
	w.mu.Lock()
	w.activityOut = nil
	w.mu.Unlock()
}

// ---- read and unread ----

func (w *workspace) markRead(ctx context.Context, in args) (interface{}, error) {
	w.forgetScreens()
	return done(w.call(ctx, "conversations.mark", form("channel", in.ChannelID, "ts", in.TS), nil))
}

// justBefore is the ts one step under this one.
func justBefore(ts string) string {
	whole, part, ok := strings.Cut(ts, ".")
	seconds, err := strconv.ParseInt(whole, 10, 64)
	micros, err2 := strconv.ParseInt(part, 10, 64)
	if !ok || err != nil || err2 != nil || len(part) != 6 {
		return ts
	}
	if micros--; micros < 0 {
		seconds, micros = seconds-1, 999999
	}
	return fmt.Sprintf("%d.%06d", seconds, micros)
}

// readsTS reports whether a ts is the shape Slack uses, seconds.microseconds, so a command
// that has to step under one can refuse rather than pass through something it cannot read.
func readsTS(ts string) bool {
	whole, part, ok := strings.Cut(ts, ".")
	if !ok || len(part) != 6 {
		return false
	}
	_, err := strconv.ParseInt(whole, 10, 64)
	_, err2 := strconv.ParseInt(part, 10, 64)
	return err == nil && err2 == nil
}

func (w *workspace) markUnread(ctx context.Context, in args) (interface{}, error) {
	// a ts it cannot read used to be passed through unchanged, which marked the message read -
	// the opposite of what was asked. Refusing is the honest answer.
	if !readsTS(in.TS) {
		return nil, &apiError{Code: "bad_args", Message: "that is not a message timestamp"}
	}
	in.TS = justBefore(in.TS)
	_, err := w.markRead(ctx, in)
	return obj{"last_read": in.TS}, err
}

func (w *workspace) markThread(ctx context.Context, in args) (interface{}, error) {
	// private
	return done(w.call(ctx, "subscriptions.thread.mark", form("channel", in.ChannelID, "thread_ts", in.RootTS,
		"ts", in.TS, "read", "1"), nil), "not_subscribed")
}

func (w *workspace) subscribe(ctx context.Context, in args) (interface{}, error) {
	method := "subscriptions.thread.remove"
	if in.On {
		method = "subscriptions.thread.add"
	}
	return done(w.call(ctx, method, form("channel", in.ChannelID, "thread_ts", in.RootTS, "last_read", in.TS), nil),
		"already_subscribed", "not_subscribed")
}

func (w *workspace) threads(ctx context.Context, _ args) (interface{}, error) {
	type message struct {
		slackMessage
		In string `json:"channel"`
	}
	var got struct {
		Threads []struct {
			Root   message   `json:"root_msg"`
			Unread []message `json:"unread_replies"`
			Latest []message `json:"latest_replies"`
		} `json:"threads"`
	}
	if err := w.call(ctx, "subscriptions.thread.getView", form("limit", "20"), &got); err != nil { // private
		return nil, err
	}
	list := []wireMessage{}
	unread := map[string]int{}
	for _, t := range got.Threads {
		root := t.Root.wire(t.Root.In)
		root.ThreadTS = root.TS
		list = append(list, root)
		if n := len(t.Unread); n > 0 {
			unread[root.TS] = n
		}
	}
	w.know(people(list)...)
	return obj{"found": list, "unread": unread}, nil
}

func (w *workspace) activity(ctx context.Context, in args) (interface{}, error) {
	w.mu.Lock()
	held, fresh := w.activityOut, w.activityOut != nil && time.Since(w.activityFor) < screenCache
	w.mu.Unlock()
	if fresh {
		// The same screen inside the minute it was answered. The rows are real; that they were
		// not asked for again is worth saying, so the copy carries stale while the stored
		// answer keeps saying what it said when it was made.
		if o, ok := held.(obj); ok {
			copied := obj{}
			for k, v := range o {
				copied[k] = v
			}
			copied["stale"] = true
			return copied, nil
		}
		return held, nil
	}
	var got struct {
		Items []struct {
			Item struct {
				Type    string `json:"type"`
				Message struct {
					Channel string `json:"channel"`
					TS      string `json:"ts"`
				} `json:"message"`
				Reaction struct {
					User string `json:"user"`
					Name string `json:"name"`
				} `json:"reaction"`
			} `json:"item"`
		} `json:"items"`
	}
	err := w.call(ctx, "activity.feed", form("limit", "25", "mode", "chrono_reads_and_unreads",
		"types", "thread_reply,message_reaction,at_user,at_user_group,at_channel,at_everyone,keyword"), &got) // private
	if err != nil {
		if !said(err) {
			return nil, err
		}
		// refused: the mentions, which is most of it
		in.Query, in.Kind = "<@"+w.who.UserID+">", "messages"
		return w.search(ctx, in)
	}
	var at [][2]string
	why := map[string]string{}
	var who []string
	for _, i := range got.Items {
		m := i.Item.Message
		if m.TS == "" {
			continue
		}
		if i.Item.Reaction.Name != "" {
			who = append(who, i.Item.Reaction.User)
			why[m.TS] = "<@" + i.Item.Reaction.User + "> reacted :" + i.Item.Reaction.Name + ":"
		} else if i.Item.Type == "thread_reply" {
			why[m.TS] = "replied"
		} else {
			why[m.TS] = "mentioned you"
		}
		at = append(at, [2]string{m.Channel, m.TS})
	}
	w.know(who...)
	kept := w.each(ctx, at)
	where := make(map[string]string, len(at))
	for _, pair := range at {
		where[pair[1]] = pair[0]
	}
	channels, threads, mentions := foldActivity(kept, why, where)
	// Three of the columns come from the channel itself, one request each and only for the
	// channels the feed actually named. A failure leaves the column empty rather than failing
	// the screen: a name is not worth losing the list over.
	for i := range channels {
		if ch, err := w.channel(ctx, channels[i].ChannelID); err == nil {
			channels[i].ChannelName, channels[i].Muted, channels[i].LastRead = ch.Name, ch.Muted, ch.LastRead
		}
	}
	for i := range threads {
		if ch, err := w.channel(ctx, threads[i].ChannelID); err == nil {
			threads[i].ChannelName = ch.Name
		}
	}
	// unread_channels and mentions count what this page of the feed named, not what the
	// workspace holds: the feed asks for 25 items and Slack counts everything.
	out := obj{
		"channels":        channels,
		"threads":         threads,
		"mentions":        mentions,
		"unread_channels": len(channels),
		"stale":           false,
		"found":           kept,
		"why":             why,
	}
	if len(kept) == len(at) {
		w.mu.Lock()
		w.activityOut, w.activityFor = out, time.Now()
		w.mu.Unlock()
	}
	return out, nil
}

// ---- search ----

func (w *workspace) search(ctx context.Context, in args) (interface{}, error) {
	page := strconv.Itoa(max(in.Page, 1))
	if in.Kind == "files" {
		var got struct {
			Files struct {
				Matches []slackFile `json:"matches"`
				Total   int         `json:"total"`
			} `json:"files"`
		}
		err := w.call(ctx, "search.files", form("query", in.Query, "count", "40", "page", page, "sort", "timestamp"), &got)
		return obj{"files": w.fileList(got.Files.Matches), "total": got.Files.Total}, err
	}
	var got struct {
		Messages struct {
			Total   int `json:"total"`
			Matches []struct {
				slackMessage
				In struct {
					ID string `json:"id"`
				} `json:"channel"`
				Link string `json:"permalink"`
			} `json:"matches"`
		} `json:"messages"`
	}
	err := w.call(ctx, "search.messages", form("query", in.Query, "count", "40", "page", page, "sort", "timestamp"), &got)
	if err != nil {
		return nil, err
	}
	list := []wireMessage{}
	for _, m := range got.Messages.Matches {
		out := m.slackMessage.wire(m.In.ID)
		if out.ThreadTS == "" { // only the link says which thread a found reply is in
			if u, err := url.Parse(m.Link); err == nil {
				out.ThreadTS = u.Query().Get("thread_ts")
			}
		}
		list = append(list, out)
	}
	w.know(people(list)...)
	return obj{"found": list, "total": got.Messages.Total, "page": max(in.Page, 1)}, nil
}

func (w *workspace) fileList(from []slackFile) []obj {
	list := []obj{}
	var who []string
	for _, f := range from {
		who = append(who, f.User)
		list = append(list, obj{"file": f.wire(), "user_id": f.User, "at": f.Created})
	}
	w.know(who...)
	return list
}

func (w *workspace) files(ctx context.Context, in args) (interface{}, error) {
	var got struct {
		Files  []slackFile `json:"files"`
		Paging struct {
			Page  int `json:"page"`
			Pages int `json:"pages"`
			Total int `json:"total"`
		} `json:"paging"`
	}
	// files.list pages with `paging`, not with a cursor: Slack's own example answer carries
	// count, total, page and pages, and nothing that looks like next_cursor. a client that
	// reads a cursor here would show the first fifty files of a channel forever.
	page := max(in.Page, 1)
	err := w.call(ctx, "files.list", form("channel", in.ChannelID, "user", in.UserID,
		"count", "50", "page", strconv.Itoa(page)), &got)
	if err != nil {
		return nil, err
	}
	// an answer with no paging still says which page was asked for, and leaves pages at 0,
	// which is unknown rather than one: a client that read 0 as "the only page" would stop
	// asking for more of a list it has never seen the end of.
	answered := got.Paging.Page
	if answered == 0 {
		answered = page
	}
	return obj{"files": w.fileList(got.Files), "page": answered, "pages": got.Paging.Pages, "total": got.Paging.Total}, nil
}

// ---- channels ----

// changed runs a method on a channel and gives back the channel as it is now.
func (w *workspace) changed(ctx context.Context, method string, f url.Values) (interface{}, error) {
	var got struct {
		Channel slackChannel `json:"channel"`
	}
	if err := w.call(ctx, method, f, &got); err != nil {
		return nil, err
	}
	id := got.Channel.ID
	if id == "" {
		id = f.Get("channel")
	}
	ch, err := w.channel(ctx, id)
	return obj{"channel": ch}, err
}

func (w *workspace) join(ctx context.Context, in args) (interface{}, error) {
	return w.changed(ctx, "conversations.join", form("channel", in.ChannelID))
}

func (w *workspace) leave(ctx context.Context, in args) (interface{}, error) {
	return done(w.call(ctx, "conversations.leave", form("channel", in.ChannelID), nil))
}

func (w *workspace) create(ctx context.Context, in args) (interface{}, error) {
	return w.changed(ctx, "conversations.create", form("name", in.Name, "is_private", strconv.FormatBool(in.Private)))
}

func (w *workspace) rename(ctx context.Context, in args) (interface{}, error) {
	return w.changed(ctx, "conversations.rename", form("channel", in.ChannelID, "name", in.Name))
}

func (w *workspace) setTopic(ctx context.Context, in args) (interface{}, error) {
	f := form("channel", in.ChannelID)
	f.Set("topic", in.Text) // an empty one takes the topic away
	// the answer carries the channel, and a card that has just set a topic should not have to
	// ask for the channel again to draw it. rename beside this does the same.
	return w.changed(ctx, "conversations.setTopic", f)
}

func (w *workspace) setPurpose(ctx context.Context, in args) (interface{}, error) {
	f := form("channel", in.ChannelID)
	f.Set("purpose", in.Text)
	// as setTopic: the answer is the channel, and it is worth keeping.
	return w.changed(ctx, "conversations.setPurpose", f)
}

func (w *workspace) invite(ctx context.Context, in args) (interface{}, error) {
	return done(w.call(ctx, "conversations.invite", form("channel", in.ChannelID, "users", strings.Join(in.Users, ",")), nil), "already_in_channel")
}

func (w *workspace) kick(ctx context.Context, in args) (interface{}, error) {
	return done(w.call(ctx, "conversations.kick", form("channel", in.ChannelID, "user", in.UserID), nil), "not_in_channel")
}

func (w *workspace) archive(ctx context.Context, in args) (interface{}, error) {
	return done(w.call(ctx, "conversations.archive", form("channel", in.ChannelID), nil), "already_archived")
}

func (w *workspace) mute(ctx context.Context, in args) (interface{}, error) {
	return w.told(ctx, in.ChannelID, "muted", strconv.FormatBool(in.On))
}

// notify sets how much of a channel makes a noise: everything, mentions,
// nothing, or default for whatever goes for the rest.
func (w *workspace) notify(ctx context.Context, in args) (interface{}, error) {
	if in.Name != "default" && level(in.Name) != in.Name {
		return nil, &apiError{Code: "bad_args"}
	}
	return w.told(ctx, in.ChannelID, "desktop", in.Name)
}

// private
func (w *workspace) told(ctx context.Context, channel, name, value string) (interface{}, error) {
	return done(w.call(ctx, "users.prefs.setNotifications", form("name", name, "value", value,
		"channel_id", channel, "global", "false", "sync", "false"), nil))
}

// setKeywords is the words that count as a mention. private
func (w *workspace) setKeywords(ctx context.Context, in args) (interface{}, error) {
	list := listed(in.Text)
	fields := url.Values{"name": {"highlight_words"}, "value": {strings.Join(list, ",")}}
	return obj{"keywords": list}, w.call(ctx, "users.prefs.set", fields, nil)
}

// prefs is the workspace's own notification preferences, under the names Slack uses, which is what
// the settings card draws a switch for. docs/ui-parity-gaps.md said this command did not exist and
// the card wrote to a socket with no handler behind it (2 jan).
func (w *workspace) prefs(ctx context.Context, in args) (interface{}, error) {
	var got struct {
		Prefs map[string]interface{} 
`
json:"prefs"
`
	}
	if err := w.call(ctx, "users.prefs.get", nil, &got); err != nil {
		return nil, err
	}
	return obj{"prefs": got.Prefs}, nil
}

// setPref writes one of them. Slack takes the value as a JSON string in a form field, which is why
// this marshals rather than passing the value through as it came.
func (w *workspace) setPref(ctx context.Context, in args) (interface{}, error) {
	if in.Name == "" {
		return nil, errors.New("a preference needs a name")
	}
	value, err := json.Marshal(in.Value)
	if err != nil {
		return nil, err
	}
	return done(w.call(ctx, "users.prefs.set", form("name", in.Name, "value", string(value)), nil), "pref_not_set")
}
func (w *workspace) star(ctx context.Context, in args) (interface{}, error) {
	method := "stars.remove"
	if in.On {
		method = "stars.add"
	}
	return done(w.call(ctx, method, form("channel", in.ChannelID), nil), "already_starred", "not_starred")
}

// move puts a channel in one of the sections somebody made. No section at all
// puts it back where Slack would.
func (w *workspace) move(ctx context.Context, in args) (interface{}, error) {
	type entry struct {
		ID       string   `json:"channel_section_id"`
		Channels []string `json:"channel_ids"`
	}
	list := func(id string) string {
		if id == "" {
			return ""
		}
		b, _ := json.Marshal([]entry{{id, []string{in.ChannelID}}})
		return string(b)
	}
	// private
	return done(w.call(ctx, "users.channelSections.channels.bulkUpdate", form("insert", list(in.To), "remove", list(in.ID)), nil))
}

func (w *workspace) createSection(ctx context.Context, in args) (interface{}, error) {
	var got struct {
		ID string `json:"channel_section_id"`
	}
	err := w.call(ctx, "users.channelSections.create", form("name", in.Name, "emoji", in.Emoji), &got) // private
	return obj{"id": got.ID}, err
}

func (w *workspace) deleteSection(ctx context.Context, in args) (interface{}, error) {
	return done(w.call(ctx, "users.channelSections.delete", form("channel_section_id", in.ID), nil)) // private
}

func (w *workspace) openDM(ctx context.Context, in args) (interface{}, error) {
	return w.changed(ctx, "conversations.open", form("users", strings.Join(in.Users, ","), "return_im", "true"))
}

func (w *workspace) closeDM(ctx context.Context, in args) (interface{}, error) {
	return done(w.call(ctx, "conversations.close", form("channel", in.ChannelID), nil))
}

func (w *workspace) bookmarks(ctx context.Context, in args) (interface{}, error) {
	var got struct {
		List []struct {
			ID    string `json:"id"`
			Title string `json:"title"`
			Link  string `json:"link"`
			Emoji string `json:"emoji"`
		} `json:"bookmarks"`
	}
	if err := w.call(ctx, "bookmarks.list", form("channel_id", in.ChannelID), &got); err != nil {
		return nil, err
	}
	list := []obj{}
	for _, b := range got.List {
		list = append(list, obj{"id": b.ID, "title": b.Title, "url": b.Link, "emoji": b.Emoji})
	}
	return obj{"bookmarks": list}, nil
}

func (w *workspace) addBookmark(ctx context.Context, in args) (interface{}, error) {
	return done(w.call(ctx, "bookmarks.add", form("channel_id", in.ChannelID, "title", in.Name, "link", in.URL, "type", "link"), nil))
}

func (w *workspace) removeBookmark(ctx context.Context, in args) (interface{}, error) {
	return done(w.call(ctx, "bookmarks.remove", form("channel_id", in.ChannelID, "bookmark_id", in.ID), nil))
}

func (w *workspace) usergroups(ctx context.Context, _ args) (interface{}, error) {
	var got struct {
		List []struct {
			ID     string `json:"id"`
			Handle string `json:"handle"`
			Name   string `json:"name"`
		} `json:"usergroups"`
	}
	if err := w.call(ctx, "usergroups.list", nil, &got); err != nil {
		return nil, err
	}
	list := []obj{}
	for _, g := range got.List {
		list = append(list, obj{"id": g.ID, "handle": g.Handle, "name": g.Name})
	}
	return obj{"usergroups": list}, nil
}

// ---- oneself ----

func (w *workspace) profile(ctx context.Context, fields obj) error {
	b, err := json.Marshal(fields)
	if err != nil {
		return err
	}
	return w.call(ctx, "users.profile.set", form("profile", string(b)), nil)
}

func (w *workspace) setStatus(ctx context.Context, in args) (interface{}, error) {
	emoji := ""
	if in.Emoji != "" {
		emoji = ":" + strings.Trim(in.Emoji, ":") + ":"
	}
	return done(w.profile(ctx, obj{"status_text": in.Text, "status_emoji": emoji, "status_expiration": in.At}))
}

func (w *workspace) setProfile(ctx context.Context, in args) (interface{}, error) {
	switch in.Name {
	case "display_name", "title", "pronouns", "phone":
		if err := w.profile(ctx, obj{in.Name: in.Text}); err != nil {
			return nil, err
		}
		w.tellOurProfile(in.Name, in.Text)
		return nil, nil
	}
	return nil, &apiError{Code: "unknown_field"}
}

// tellOurProfile says our own record changed without waiting for Slack to say so. Whether
// Slack sends user_change for your own display name is one of the six unknowns in
// docs/audits.md 37.4, and the client should not depend on the answer: a name that stays the
// old one until the next start looks like the change was refused.
func (w *workspace) tellOurProfile(field, value string) {
	u, had := w.user(w.who.UserID)
	if !had {
		u = wireUser{ID: w.who.UserID}
	}
	switch field {
	case "display_name":
		u.DisplayName = value
	case "title":
		u.Title = value
	case "pronouns":
		u.Pronouns = value
	case "phone":
		u.Phone = value
	}
	w.meet(u)
}

func (w *workspace) setPresence(ctx context.Context, in args) (interface{}, error) {
	to := "auto"
	if in.State == "away" {
		to = "away"
	}
	return done(w.call(ctx, "users.setPresence", form("presence", to), nil))
}

// snooze holds notifications back for some minutes; none ends it.
func (w *workspace) snooze(ctx context.Context, in args) (interface{}, error) {
	if in.Minutes <= 0 {
		return done(w.call(ctx, "dnd.endSnooze", nil, nil), "snooze_not_active")
	}
	return done(w.call(ctx, "dnd.setSnooze", form("num_minutes", strconv.Itoa(in.Minutes)), nil))
}

func (w *workspace) remind(ctx context.Context, in args) (interface{}, error) {
	return done(w.call(ctx, "reminders.add", form("text", in.Text, "time", strconv.FormatInt(in.At, 10)), nil))
}

func (w *workspace) reminders(ctx context.Context, _ args) (interface{}, error) {
	var got struct {
		List []struct {
			ID   string `json:"id"`
			Text string `json:"text"`
			Time int64  `json:"time"`
			Done int64  `json:"complete_ts"`
		} `json:"reminders"`
	}
	if err := w.call(ctx, "reminders.list", nil, &got); err != nil {
		return nil, err
	}
	list := []obj{}
	for _, r := range got.List {
		if r.Done == 0 {
			list = append(list, obj{"id": r.ID, "text": r.Text, "at": r.Time})
		}
	}
	return obj{"reminders": list}, nil
}

func (w *workspace) finishReminder(ctx context.Context, in args) (interface{}, error) {
	return done(w.call(ctx, "reminders.complete", form("reminder", in.ID), nil))
}

// ---- statuses ----

// statuses lists the people who have one set, from the users this session has already met. the
// bridge gives us the emoji and the words and nothing about when a status ends, so this answers
// those two and says nothing about time: an expiry invented here would be a screen that lies about
// when somebody goes back to being available.
func (w *workspace) statuses(_ context.Context, _ args) (interface{}, error) {
	w.mu.Lock()
	met := make([]wireUser, 0, len(w.users))
	for _, u := range w.users {
		met = append(met, u)
	}
	w.mu.Unlock()

	out := make([]obj, 0, len(met))
	for _, u := range met {
		if u.IsDeleted || (u.StatusEmoji == "" && u.StatusText == "") {
			continue
		}
		out = append(out, obj{
			"user_id":      u.ID,
			"name":         u.Name,
			"display_name": u.DisplayName,
			"status_emoji": u.StatusEmoji,
			"status_text":  u.StatusText,
		})
	}
	sort.Slice(out, func(i, j int) bool {
		return out[i]["name"].(string) < out[j]["name"].(string)
	})
	return obj{"statuses": out, "count": len(out)}, nil
}

// activityChannel is one channel the Activity feed named, folded from the messages it
// returned: the newest message, how many of the reasons were mentions, and the three columns
// that come from the channel itself rather than from the feed.
type activityChannel struct {
	ChannelID   string `json:"channel_id"`
	ChannelName string `json:"channel_name,omitempty"`
	Mentions    int    `json:"mentions"`
	Muted       bool   `json:"muted,omitempty"`
	LastRead    string `json:"last_read,omitempty"`
	LastTS      string `json:"last_ts"`
}

// activityThread is one replied thread, with the root the message itself carried.
type activityThread struct {
	ChannelID   string `json:"channel_id"`
	ChannelName string `json:"channel_name,omitempty"`
	RootTS      string `json:"root_ts"`
	LastTS      string `json:"last_ts"`
}

// foldActivity turns the feed's messages into the two lists a card draws: channels with their
// newest message and their mentions, and threads with their root. A message the feed named
// without a channel is dropped, because a row with no channel cannot be opened. The reason
// strings are the feed's own words: "mentioned you" is a mention, "replied" with a thread_ts
// is a thread, and a reaction is neither.
func foldActivity(kept []wireMessage, why, where map[string]string) ([]activityChannel, []activityThread, int) {
	rows := map[string]*activityChannel{}
	var order []string
	threads := []activityThread{}
	mentions := 0
	for _, m := range kept {
		channel := where[m.TS]
		if channel == "" {
			continue
		}
		if m.ThreadTS != "" && why[m.TS] == "replied" {
			threads = append(threads, activityThread{ChannelID: channel, RootTS: m.ThreadTS, LastTS: m.TS})
			continue
		}
		r, has := rows[channel]
		if !has {
			r = &activityChannel{ChannelID: channel}
			rows[channel] = r
			order = append(order, channel)
		}
		if why[m.TS] == "mentioned you" {
			r.Mentions++
			mentions++
		}
		if m.TS > r.LastTS {
			r.LastTS = m.TS
		}
	}
	channels := make([]activityChannel, 0, len(order))
	for _, id := range order {
		channels = append(channels, *rows[id])
	}
	return channels, threads, mentions
}

// dnd is the workspace's own do-not-disturb: the read the settings card draws, and the snooze
// it sets. Slack's dnd.info takes a user, and the only user whose do-not-disturb this sidecar
// has any business reading is the one who is signed in.
func (w *workspace) dnd(ctx context.Context, in args) (interface{}, error) {
	if in.Minutes != 0 {
		if in.Minutes < 0 {
			return done(w.call(ctx, "dnd.endSnooze", nil, nil), "snooze_not_active")
		}
		return done(w.call(ctx, "dnd.setSnooze", form("num_minutes", strconv.Itoa(in.Minutes)), nil))
	}
	var got struct {
		Enabled bool  `json:"dnd_enabled"`
		Snooze  bool  `json:"snooze_enabled"`
		Remain  int64 `json:"snooze_remaining"`
		NextEnd int64 `json:"next_dnd_end_ts"`
	}
	if err := w.call(ctx, "dnd.info", form("user", w.who.UserID), &got); err != nil {
		return nil, err
	}
	return obj{"enabled": got.Enabled, "snooze": got.Snooze, "snooze_remaining": got.Remain, "next_end": got.NextEnd}, nil
}

// presence reads who is around for up to fifty people, one users.getPresence each and in order.
// Fifty is the cap because a card asking for more than a handful is asking the wrong question.
// A person Slack will not answer for comes back unknown rather than missing, so the row can say
// so. set_presence is the write; this is not it.
func (w *workspace) presence(ctx context.Context, in args) (interface{}, error) {
	users := in.Users
	if len(users) == 0 && in.UserID != "" {
		users = []string{in.UserID}
	}
	if len(users) > 50 {
		users = users[:50]
	}
	out := make(map[string]string, len(users))
	for _, id := range users {
		if id == "" {
			continue
		}
		var got struct {
			Presence string `json:"presence"`
		}
		if err := w.call(ctx, "users.getPresence", form("user", id), &got); err != nil || got.Presence == "" {
			out[id] = "unknown"
			continue
		}
		out[id] = got.Presence
		w.keepPresence(id, got.Presence)
	}
	return obj{"presence": out}, nil
}

// markAllRead marks every unread channel at its newest message. Slack has no single call for it,
// so it is one counts read and then one conversations.mark per channel, capped, with what was
// skipped and what failed said out loud rather than swallowed.
func (w *workspace) markAllRead(ctx context.Context, in args) (interface{}, error) {
	var counts struct {
		Channels []struct {
			ID         string `json:"id"`
			HasUnreads bool   `json:"has_unreads"`
			Latest     string `json:"latest"`
		} `json:"channels"`
	}
	if err := w.call(ctx, "client.counts", form("include_all_channels", "true"), &counts); err != nil {
		return nil, err
	}
	marked := []string{}
	skipped := []string{}
	failed := []obj{}
	candidates := 0
	for _, c := range counts.Channels {
		if !c.HasUnreads {
			continue
		}
		candidates++
		if candidates > markAllReadCap {
			skipped = append(skipped, c.ID)
			continue
		}
		ts := c.Latest
		if ts == "" {
			var page struct {
				Messages []wireMessage `json:"messages"`
			}
			if err := w.call(ctx, "conversations.history", form("channel", c.ID, "limit", "1"), &page); err != nil {
				failed = append(failed, obj{"channel_id": c.ID, "error": err.Error()})
				continue
			}
			for _, m := range page.Messages {
				if m.TS > ts {
					ts = m.TS
				}
			}
		}
		if ts == "" {
			failed = append(failed, obj{"channel_id": c.ID, "error": "no messages to mark"})
			continue
		}
		if err := w.call(ctx, "conversations.mark", form("channel", c.ID, "ts", ts), nil); err != nil {
			failed = append(failed, obj{"channel_id": c.ID, "error": err.Error()})
			continue
		}
		marked = append(marked, c.ID)
	}
	// Every channel touched is read now, so a hint about one of them is wrong whatever its age.
	w.emit("read_state_changed", obj{"all": true, "channels": marked, "skipped": skipped})
	return obj{"marked": marked, "skipped": skipped, "failed": failed, "cap": markAllReadCap, "candidates": candidates}, nil
}

// diagnostics answers from this process's own state: the version, the session, how much of the
// caches is in use and the caps that bound them. It asks Slack nothing, because a diagnostics
// screen that needs the network cannot tell you why the network is the problem.
func (w *workspace) diagnostics(ctx context.Context, in args) (interface{}, error) {
	out := obj{
		"sidecar": version, "protocol": protocolVersion,
		"team_id": w.who.TeamID, "user_id": w.who.UserID, "user_name": w.who.UserName,
		"socket": w.sock != nil, "connected": w.live,
		"errors": []obj{}, "queue_depth": 0,
		"caps": obj{
			"users":        maxCachedUsers,
			"upload_bytes": maxUpload,
			"thumb_bytes":  maxThumbBytes, "mark_all_read": markAllReadCap,
		},
	}
	if rss, ok := rssKB(); ok {
		out["rss_sidecar"] = rss
	}
	w.mu.Lock()
	out["users_cached"] = len(w.users)
	w.mu.Unlock()
	return out, nil
}
