package main

// The socket's frames as protocol events, and the loop that keeps it open.

import (
	"context"
	"encoding/json"
	"math/rand/v2"
	"strings"
	"time"
)

// emit tells the UI something about this workspace, for as long as it is open.
func (w *workspace) emit(name string, data interface{}) {
	if w.q == nil {
		// a workspace made by hand has no queue, and says things straight out
		_ = w.out.emitWhile(w.ctx, name, data)
		return
	}
	w.q.push(name, data)
}

// listen keeps a socket open until the workspace is closed. A gap is not
// pretended away: the UI hears "reconnecting" and then "live", and asks again
// for what it has on screen.
func (w *workspace) listen() {
	w.keep(w.frame, func() { w.emit("session", w.public("reconnecting")) })
}

func (w *workspace) keep(onFrame func(frame), lost func()) {
	refusals := 0
	for attempt := 0; w.ctx.Err() == nil && !w.stopped(); attempt++ {
		began := time.Now()
		sock, err := dial(w.ctx, w.who.socketBase(), w.who.TeamID, w.who.Token, w.who.Cookie)
		if err == nil {
			refusals = 0
			sock.onFrame = onFrame
			w.mu.Lock()
			w.sock = sock
			w.mu.Unlock()
			ctx, cancel := context.WithCancel(w.ctx)
			err = sock.run(ctx)
			cancel()
			w.mu.Lock()
			w.sock, w.live = nil, false
			w.mu.Unlock()
		}
		if code, text, ok := closeCode(err); ok {
			w.mu.Lock()
			w.close, w.closeText = code, text
			w.mu.Unlock()
		}
		if w.ctx.Err() != nil {
			return
		}
		if refused(err) {
			refusals++
			if refusals >= 2 {
				// Slack refused the handshake twice. No number of retries fixes a dead
				// session; only a new sign-in does.
				w.emit("session", w.public("expired"))
				return
			}
		}
		if time.Since(began) > time.Minute {
			attempt = 0
		}
		lost()
		wait := backoff(min(attempt, 5)) + time.Duration(rand.IntN(500))*time.Millisecond
		select {
		case <-time.After(wait):
		case <-w.stop:
			return
		case <-w.ctx.Done():
		}
	}
}

// stopListening ends the socket loop for good: Slack has refused this session, so
// dialling again cannot help. Nothing else is cancelled - the workspace stays usable, so
// a later command is told invalid_auth rather than a context error.
func (w *workspace) stopListening() {
	if w.stop == nil {
		return
	}
	w.stopOnce.Do(func() { close(w.stop) })
}

// stopped says whether the loop has been told to stop dialling.
func (w *workspace) stopped() bool {
	select {
	case <-w.stop:
		return true
	default:
		return false
	}
}

// listening says whether Slack is delivering: a socket that has answered hello. A
// socket that is dialled but has not said hello yet is not listening - nothing is
// coming through it - and that is what decides whether an edit has to say
// message_changed itself. With Slack delivering, it says it, and two of them is one
// too many.
func (w *workspace) listening() bool {
	w.mu.Lock()
	up := w.sock != nil && w.live
	w.mu.Unlock()
	return up
}

func (w *workspace) say(v obj) error {
	w.mu.Lock()
	sock := w.sock
	w.mu.Unlock()
	if sock == nil {
		return &apiError{Code: "offline"}
	}
	if err := sock.send(v); err != nil {
		// the connection is gone and nothing has noticed yet. Close it so the loop
		// reconnects now, and answer offline: a websocket error is not something the
		// person sending it can do anything with.
		sock.close()
		return &apiError{Code: "offline"}
	}
	return nil
}

// watch asks for the presence of these people from now on.
func (w *workspace) watch(ids []string) {
	w.mu.Lock()
	w.watched = ids
	w.mu.Unlock()
	if len(ids) > 0 {
		_ = w.say(obj{"type": "presence_sub", "ids": ids})
	}
}

// slackEvent is every field of every frame that is read.
type slackEvent struct {
	Channel   json.RawMessage `json:"channel"` // an id, or a whole channel
	ChannelID string          `json:"channel_id"`
	TS        string          `json:"ts"`
	ThreadTS  string          `json:"thread_ts"`
	DeletedTS string          `json:"deleted_ts"`
	User      json.RawMessage `json:"user"` // an id, or a whole user
	Users     []string        `json:"users"`
	Presence  string          `json:"presence"`
	Reaction  string          `json:"reaction"`
	Item      struct {
		Type    string `json:"type"`
		Channel string `json:"channel"`
		TS      string `json:"ts"`
		Message *struct {
			TS string `json:"ts"`
		} `json:"message"`
	} `json:"item"`
	Message  json.RawMessage `json:"message"`
	Mentions int             `json:"mention_count_display"`
	Unread   int             `json:"unread_count_display"`
	Name     string          `json:"name"`
	Status   struct {
		SnoozeOn bool  `json:"snooze_enabled"`
		SnoozeTo int64 `json:"snooze_endtime"`
	} `json:"dnd_status"`
}

func idOf(raw json.RawMessage) string {
	var id string
	if json.Unmarshal(raw, &id) == nil {
		return id
	}
	var whole struct {
		ID string `json:"id"`
	}
	_ = json.Unmarshal(raw, &whole)
	return whole.ID
}

func (w *workspace) frame(f frame) {
	body := f.raw
	if len(f.Payload) > 0 {
		body = f.Payload
	}
	var e slackEvent
	if json.Unmarshal(body, &e) != nil {
		return
	}
	channel := idOf(e.Channel)
	emit := w.emit
	switch f.Type {
	case "hello":
		w.mu.Lock()
		w.live = true
		ids := w.watched
		w.hellos++
		again := w.hellos > 1
		w.mu.Unlock()
		emit("session", w.public("live"))
		if again {
			// a reconnect missed whatever was marked read while the socket was down, so the
			// counts on screen are stale: docs/backend.md says do not pretend the gap did not
			// happen, and the UI answers this event by asking for the sidebar again
			emit("stale", obj{"what": "sidebar"})
		}
		// not from here: a frame's handler must not wait on a write
		go w.watch(ids)
	case "message":
		w.message(channel, body, e)
	case "reaction_added", "reaction_removed":
		if e.Item.Type != "message" {
			return
		}
		user := idOf(e.User)
		go w.know(user)
		emit("reaction", obj{
			"channel_id": e.Item.Channel, "ts": e.Item.TS, "name": e.Reaction, "user_id": user,
			"on": f.Type == "reaction_added",
		})
	case "user_typing":
		user := idOf(e.User)
		go func() {
			w.know(user)
			emit("typing_start", obj{"channel_id": channel, "thread_ts": e.ThreadTS, "user_id": user})
		}()
	case "presence_change":
		ids := e.Users
		if id := idOf(e.User); id != "" {
			ids = append(ids, id)
		}
		for _, id := range ids {
			w.keepPresence(id, e.Presence)
			emit("presence", obj{"user_id": id, "presence": e.Presence})
		}
	case "manual_presence_change":
		w.keepPresence(w.who.UserID, e.Presence)
		emit("presence", obj{"user_id": w.who.UserID, "presence": e.Presence})
	case "dnd_updated":
		until := int64(0)
		if e.Status.SnoozeOn {
			until = e.Status.SnoozeTo
		}
		emit("snooze", obj{"until": until})
	case "channel_marked", "im_marked", "group_marked", "mpim_marked":
		emit("read", obj{"channel_id": channel, "last_read": e.TS, "unread": e.Unread, "mention": e.Mentions})
	case "channel_joined", "group_joined", "mpim_joined", "im_open", "mpim_open", "im_created",
		"channel_unarchive", "group_unarchive", "channel_rename", "group_rename":
		go w.refresh(channel)
	case "channel_left", "group_left", "im_close", "mpim_close", "group_close", "channel_archive",
		"group_archive", "channel_deleted", "group_deleted":
		emit("channel_gone", obj{"channel_id": channel})
	case "user_change", "user_profile_changed", "user_status_changed":
		var u slackUser
		if json.Unmarshal(e.User, &u) == nil {
			w.meet(u.wire())
		}
	case "pin_added", "pin_removed":
		ts := e.Item.TS
		if e.Item.Message != nil {
			ts = e.Item.Message.TS
		}
		if e.ChannelID == "" {
			e.ChannelID = channel
		}
		emit("pinned", obj{"channel_id": e.ChannelID, "ts": ts, "on": f.Type == "pin_added"})
	case "emoji_changed":
		emit("stale", obj{"what": "emoji"})
	case "pref_change":
		if strings.Contains(e.Name, "muted") || e.Name == "all_notifications_prefs" || e.Name == "highlight_words" {
			emit("stale", obj{"what": "sidebar"})
		}
	case "star_added", "star_removed":
		emit("stale", obj{"what": "sidebar"})
	default:
		if strings.HasPrefix(f.Type, "channel_section") {
			emit("stale", obj{"what": "sidebar"})
		}
	}
}

// mentionsMe says whether a message's text calls this person: by their id, or by one of the
// three broadcasts. @channel and @here are exactly what somebody has Activity open for, so a
// minute of staleness on those is the one minute that matters.
func mentionsMe(text, userID string) bool {
	return strings.Contains(text, "<@"+userID+">") ||
		strings.Contains(text, "<!channel>") || strings.Contains(text, "<!here>") ||
		strings.Contains(text, "<!everyone>")
}

func (w *workspace) message(channel string, body json.RawMessage, e slackEvent) {
	var m slackMessage
	if json.Unmarshal(body, &m) != nil || channel == "" {
		return
	}
	// a mention makes Activity wrong the moment it lands, so the held answer goes and the screen
	// asks again. edits and deletions are not worth dropping it for.
	if mentionsMe(m.Text, w.who.UserID) {
		w.forgetActivity()
	}
	name := "message_new"
	switch m.Subtype {
	case "message_deleted":
		w.emit("message_deleted", obj{"channel_id": channel, "ts": e.DeletedTS})
		return
	case "message_changed", "message_replied":
		name = "message_changed"
		m = slackMessage{}
		if json.Unmarshal(e.Message, &m) != nil {
			return
		}
	case "channel_topic", "channel_purpose", "group_topic", "group_purpose", "channel_name", "group_name":
		go w.refresh(channel)
	}
	if m.TS == "" {
		return
	}
	out := m.wire(channel)
	// the words do not wait for the name of who said them, and the order holds
	go w.know(people([]wireMessage{out})...)
	w.emit(name, out)
}

// refresh reads one channel again and hands it to the UI.
func (w *workspace) refresh(channel string) {
	ctx, cancel := context.WithTimeout(w.ctx, patience)
	defer cancel()
	if ch, err := w.channel(ctx, channel); err == nil {
		w.emit("channel_upsert", ch)
	}
}
