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
	"net/url"
	"sort"
	"strings"
	"time"
)

var errNoSuchWorkspace = errors.New("no such workspace")

type sidebarSection struct {
	Name       string   `json:"name"`
	ChannelIDs []string `json:"channel_ids"`
	Collapsed  bool     `json:"collapsed"`
}

type sidebarChannel struct {
	ID       string `json:"id"`
	Name     string `json:"name"`
	Kind     string `json:"kind"`
	Unread   int    `json:"unread"`
	Mention  int    `json:"mention"`
	Muted    bool   `json:"muted"`
	Presence string `json:"presence"`
}

type sidebarPayload struct {
	Sections []sidebarSection `json:"sections"`
	Channels []sidebarChannel `json:"channels"`
}

type wireMessage struct {
	TS         string `json:"ts"`
	UserID     string `json:"user_id,omitempty"`
	Text       string `json:"text"`
	ThreadTS   string `json:"thread_ts,omitempty"`
	ReplyCount int    `json:"reply_count,omitempty"`
	Subtype    string `json:"subtype,omitempty"`
}

type historyPayload struct {
	ChannelID    string        `json:"channel_id"`
	Messages     []wireMessage `json:"messages"`
	NextCursor   string        `json:"next_cursor,omitempty"`
	ReachedStart bool          `json:"reached_start"`
}

// sidebar builds the whole sidebar in two calls plus one optional one. Slack's
// own web client does the same: boot for the directory, counts for the badges.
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
	names := l.userNames(ctx)

	out := sidebarPayload{}
	seen := make(map[string]bool, len(boot.Channels)+len(boot.IMs))

	add := func(c bootChannel) {
		if c.IsArchived || seen[c.ID] || c.ID == "" {
			return
		}
		seen[c.ID] = true
		kind := "channel"
		name := c.Name
		switch {
		case c.IsIM:
			kind = "dm"
			if n, ok := names[c.User]; ok {
				name = n
			} else {
				name = c.User
			}
		case c.IsMpIM:
			kind = "group_dm"
			if name == "" {
				name = "group"
			}
		case c.IsPrivate || c.IsGroup:
			kind = "private"
		}
		un := l.cache.unreadFor(c.ID)
		out.Channels = append(out.Channels, sidebarChannel{
			ID:       c.ID,
			Name:     name,
			Kind:     kind,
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
			out.Sections = append(out.Sections, sidebarSection{Name: s.Name, ChannelIDs: ids})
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
			out.Sections = append(out.Sections, sidebarSection{Name: "Channels", ChannelIDs: chans})
		}
		if len(dms) > 0 {
			out.Sections = append(out.Sections, sidebarSection{Name: "Direct messages", ChannelIDs: dms})
		}
	}
	return out, nil
}

func boolToInt(b bool) int {
	if b {
		return 1
	}
	return 0
}

// userNames resolves DM names once per session. One paged call, capped, and a
// failure is not fatal: a DM shows its id rather than not showing at all.
func (l *live) userNames(ctx context.Context) map[string]string {
	if l.names != nil {
		return l.names
	}
	l.names = map[string]string{}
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
	if err := l.api.call(ctx, "users.list", url.Values{"limit": {"200"}}, &page); err != nil {
		return l.names
	}
	for _, u := range page.Members {
		n := u.Profile.DisplayName
		if n == "" {
			n = u.RealName
		}
		if n == "" {
			n = u.Name
		}
		l.names[u.ID] = n
	}
	return l.names
}

// history returns one page, newest first from Slack, oldest first to the UI.
func (m *manager) history(teamID, channelID, cursor string, limit int) (historyPayload, error) {
	l := m.get(teamID)
	if l == nil {
		return historyPayload{}, errNoSuchWorkspace
	}
	ctx, cancel := context.WithTimeout(context.Background(), 30*time.Second)
	defer cancel()

	page, err := l.api.history(ctx, channelID, cursor, limit)
	if err != nil {
		return historyPayload{}, err
	}
	out := historyPayload{ChannelID: channelID, NextCursor: page.ResponseMetadata.NextCursor}
	out.Messages = make([]wireMessage, 0, len(page.Messages))
	for _, msg := range page.Messages {
		w := wireMessage{TS: msg.TS, UserID: msg.User, Text: msg.Text, ThreadTS: msg.ThreadTS, ReplyCount: msg.ReplyCount, Subtype: msg.Subtype}
		out.Messages = append(out.Messages, w)
	}
	sort.Slice(out.Messages, func(i, j int) bool { return out.Messages[i].TS < out.Messages[j].TS })
	out.ReachedStart = !page.HasMore && page.ResponseMetadata.NextCursor == ""
	return out, nil
}

// send posts a message. The client id is the UI's if it sent one, otherwise
// generated here, and it is what makes a retry safe.
func (m *manager) send(teamID, channelID, text, threadTS, clientID string) (map[string]interface{}, error) {
	l := m.get(teamID)
	if l == nil {
		return nil, errNoSuchWorkspace
	}
	if strings.TrimSpace(text) == "" {
		return nil, errors.New("nothing to send")
	}
	if clientID == "" {
		clientID = newClientID()
	}
	ctx, cancel := context.WithTimeout(context.Background(), 30*time.Second)
	defer cancel()

	rep, err := l.api.postMessage(ctx, channelID, text, threadTS, clientID)
	if err != nil {
		m.emit("send_result", map[string]interface{}{
			"client_id":  clientID,
			"channel_id": channelID,
			"error":      err.Error(),
		})
		return nil, err
	}
	m.emit("send_result", map[string]interface{}{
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

// dispatch turns one socket frame into one UI event. Unknown types are dropped
// quietly: Slack adds them all the time and none of them should stop the socket.
func (m *manager) dispatch(teamID string, f frame) {
	payload := f.Payload
	if len(payload) == 0 {
		payload = f.raw
	}
	var base struct {
		Type      string `json:"type"`
		Subtype   string `json:"subtype"`
		Channel   string `json:"channel"`
		ChannelID string `json:"channel_id"`
		TS        string `json:"ts"`
		ThreadTS  string `json:"thread_ts"`
		User      string `json:"user"`
		Text      string `json:"text"`
		Presence  string `json:"presence"`
	}
	if err := json.Unmarshal(payload, &base); err != nil {
		return
	}
	channel := base.Channel
	if channel == "" {
		channel = base.ChannelID
	}

	switch base.Type {
	case "message":
		if base.Subtype == "message_changed" || base.Subtype == "message_deleted" {
			m.emit("message_changed", map[string]interface{}{
				"channel_id": channel, "ts": base.TS, "subtype": base.Subtype,
			})
			return
		}
		if base.Subtype != "" && base.Subtype != "thread_broadcast" && base.Subtype != "file_share" {
			return
		}
		m.emit("message_new", map[string]interface{}{
			"channel_id": channel,
			"ts":         base.TS,
			"user_id":    base.User,
			"text":       base.Text,
			"thread_ts":  base.ThreadTS,
		})
	case "message_changed":
		m.emit("message_changed", map[string]interface{}{"channel_id": channel, "ts": base.TS})
	case "message_deleted":
		m.emit("message_deleted", map[string]interface{}{"channel_id": channel, "ts": base.TS})
	case "reaction_added", "reaction_removed":
		m.emit("reactions_changed", map[string]interface{}{
			"channel_id": channel, "ts": base.TS,
			"action": strings.TrimPrefix(base.Type, "reaction_"),
		})
	case "presence_change":
		m.emit("presence_changed", map[string]interface{}{"user_id": base.User, "presence": base.Presence})
	case "user_typing":
		m.emit("typing_start", map[string]interface{}{
			"channel_id": channel,
			"thread_ts":  base.ThreadTS,
			"user_id":    base.User,
			"expires_at": time.Now().Add(6 * time.Second).Unix(),
		})
	}
}
