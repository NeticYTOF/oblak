package main

// The workspaces there is a session for and that are not open. They have a
// socket each and keep a count, so the UI can say that something is waiting in
// one of them. Nothing of what is said there is kept or passed on.

import (
	"context"
	"encoding/json"
	"strings"
)

// maxQuiet is how many are listened to. Each is a connection and a small map.
const maxQuiet = 8

// tally is what is waiting, by channel: how many of it are meant for us.
type tally struct {
	waiting map[string]int
	muted   map[string]bool
	direct  map[string]bool // conversations, where all of it is meant for us
	// touched is what was heard of, for a count that was under way
	touched map[string]bool
}

// overhear listens to every saved workspace but the one that is open.
func (k *client) overhear(open string) {
	for _, s := range k.load() {
		k.mu.Lock()
		_, had := k.quiet[s.TeamID]
		if had || s.TeamID == open || len(k.quiet) >= maxQuiet {
			k.mu.Unlock()
			continue
		}
		w := newWorkspace(s, k.out)
		k.quiet[s.TeamID] = w
		k.mu.Unlock()
		go w.eavesdrop()
	}
}

// hush stops listening to one.
func (k *client) hush(team string) {
	k.mu.Lock()
	defer k.mu.Unlock()
	if w := k.quiet[team]; w != nil {
		w.cancel()
		delete(k.quiet, team)
	}
}

func (w *workspace) eavesdrop() {
	if !w.count() {
		return
	}
	w.keep(w.glance, func() {})
}

// count asks Slack what is waiting. False when there is nobody signed in there.
func (w *workspace) count() bool {
	ctx, cancel := context.WithTimeout(w.ctx, patience)
	defer cancel()
	w.mu.Lock()
	w.tally.touched = map[string]bool{}
	w.mu.Unlock()
	got, err := w.api.clientCounts(ctx)
	if ended(err) {
		w.emit("elsewhere", obj{"team_id": w.who.TeamID, "state": "expired"})
		w.cancel()
		return false
	}
	if err != nil {
		return true // the next hello asks again
	}
	_, set, _ := w.boot(ctx) // refused or not, what it knows is used
	fresh := tally{waiting: map[string]int{}, muted: set.muted, direct: map[string]bool{}}
	if fresh.muted == nil {
		fresh.muted = map[string]bool{}
	}
	for at, list := range [][]countItem{got.Channels, got.IMs, got.MPIMs} {
		for _, c := range list {
			fresh.direct[c.ID] = at > 0
			if c.Muted {
				fresh.muted[c.ID] = true
			}
			if c.HasUnreads || c.MentionCount > 0 {
				fresh.waiting[c.ID] = c.MentionCount
			}
		}
	}
	w.mu.Lock()
	for id := range w.tally.touched { // what was heard since is newer
		delete(fresh.waiting, id)
		if n, ok := w.tally.waiting[id]; ok {
			fresh.waiting[id] = n
		}
	}
	w.tally = fresh
	w.mu.Unlock()
	w.report()
	return true
}

func (w *workspace) report() {
	unread, mention := false, 0
	w.mu.Lock()
	for id, n := range w.tally.waiting {
		if !w.tally.muted[id] {
			unread, mention = true, mention+n
		}
	}
	w.mu.Unlock()
	w.emit("elsewhere", obj{"team_id": w.who.TeamID, "unread": unread, "mention": mention})
}

// glance is all that is read of a frame of a workspace nobody is looking at.
func (w *workspace) glance(f frame) {
	body := f.raw
	if len(f.Payload) > 0 {
		body = f.Payload
	}
	var e slackEvent
	if json.Unmarshal(body, &e) != nil {
		return
	}
	channel := idOf(e.Channel)
	switch f.Type {
	case "hello":
		go w.count()
	case "message":
		var m slackMessage
		if json.Unmarshal(body, &m) != nil || channel == "" || m.User == w.who.UserID || !w.isNews(m) {
			return
		}
		w.mu.Lock()
		meant := w.tally.direct[channel] || strings.HasPrefix(channel, "D") || strings.Contains(m.Text, "<@"+w.who.UserID)
		for _, all := range []string{"<!here", "<!channel", "<!everyone"} {
			meant = meant || strings.Contains(m.Text, all)
		}
		reply := m.ThreadTS != "" && m.ThreadTS != m.TS && m.Subtype != "thread_broadcast"
		if reply && !meant {
			w.mu.Unlock()
			return
		}
		w.touch(channel)
		n := w.tally.waiting[channel]
		if meant {
			n++
		}
		w.tally.waiting[channel] = n
		w.mu.Unlock()
		w.report()
	case "channel_marked", "im_marked", "group_marked", "mpim_marked":
		w.mu.Lock()
		w.touch(channel)
		if e.Unread > 0 || e.Mentions > 0 {
			w.tally.waiting[channel] = e.Mentions
		} else {
			delete(w.tally.waiting, channel)
		}
		w.mu.Unlock()
		w.report()
	case "pref_change":
		if strings.Contains(e.Name, "muted") || e.Name == "all_notifications_prefs" {
			go w.count()
		}
	}
}

// touch notes that more is known of a channel than a count that is under way.
// The lock is held by whoever calls it.
func (w *workspace) touch(channel string) {
	if w.tally.waiting == nil {
		w.tally.waiting = map[string]int{}
	}
	if w.tally.touched == nil {
		w.tally.touched = map[string]bool{}
	}
	w.tally.touched[channel] = true
}

// isNews reports whether a message is something somebody said just now.
func (w *workspace) isNews(m slackMessage) bool {
	switch m.Subtype {
	case "", "bot_message", "file_share", "thread_broadcast", "me_message":
		return true
	}
	return false
}
