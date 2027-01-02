package main

// Slack's shapes in, the protocol's shapes out. The UI never sees a Slack field
// name; every guess about what Slack sends is in this file or in api.go.

import (
	"encoding/json"
	"strings"
)

type wireSession struct {
	TeamID   string `json:"team_id"`
	TeamName string `json:"team_name"`
	UserID   string `json:"user_id"`
	UserName string `json:"user_name"`
	State    string `json:"state,omitempty"`
	// Close is the websocket close code Slack last gave, when it gave one. It rides along on
	// the state change it explains, because it is the only evidence a real run can offer
	// about which codes Slack uses for a session it has revoked. Nothing reads it yet.
	Close     int    `json:"close,omitempty"`
	CloseText string `json:"close_text,omitempty"`
}

// public is the part of a session the UI may have. The token and the cookie
// stay on this side of the pipe.
func (s session) public(state string) wireSession {
	return wireSession{s.TeamID, s.TeamName, s.UserID, s.UserName, state, 0, ""}
}

type wireChannel struct {
	ID          string `json:"id"`
	Name        string `json:"name"`
	Kind        string `json:"kind"`
	UserID      string `json:"user_id,omitempty"`
	Topic       string `json:"topic,omitempty"`
	Purpose     string `json:"purpose,omitempty"`
	MemberCount int    `json:"member_count,omitempty"`
	IsMember    bool   `json:"is_member"`
	IsArchived  bool   `json:"is_archived,omitempty"`
	Unread      int    `json:"unread"`
	Mention     int    `json:"mention"`
	LastRead    string `json:"last_read,omitempty"`
	Muted       bool   `json:"muted,omitempty"`
	Notify      string `json:"notify,omitempty"`
	Presence    string `json:"presence,omitempty"`
}

type wireSection struct {
	ID         string   `json:"id,omitempty"`
	Kind       string   `json:"kind,omitempty"`
	Name       string   `json:"name"`
	ChannelIDs []string `json:"channel_ids"`
}

type wireUser struct {
	ID          string `json:"id"`
	Name        string `json:"name"`
	DisplayName string `json:"display_name,omitempty"`
	RealName    string `json:"real_name,omitempty"`
	Title       string `json:"title,omitempty"`
	Email       string `json:"email,omitempty"`
	Phone       string `json:"phone,omitempty"`
	Pronouns    string `json:"pronouns,omitempty"`
	TZ          string `json:"tz,omitempty"`
	TZOffset    int    `json:"tz_offset,omitempty"`
	Presence    string `json:"presence,omitempty"`
	StatusEmoji string `json:"status_emoji,omitempty"`
	StatusText  string `json:"status_text,omitempty"`
	IsBot       bool   `json:"is_bot,omitempty"`
	IsDeleted   bool   `json:"is_deleted,omitempty"`
}

type wireReaction struct {
	Name  string   `json:"name"`
	Count int      `json:"count"`
	Users []string `json:"users"`
}

type wireFile struct {
	ID       string `json:"id"`
	Name     string `json:"name"`
	Mimetype string `json:"mimetype,omitempty"`
	Bytes    int64  `json:"bytes"`
	Width    int    `json:"width,omitempty"`
	Height   int    `json:"height,omitempty"`
	Thumb    string `json:"thumb,omitempty"`
	URL      string `json:"url,omitempty"`
	// Size is what Slack sends. Bytes is the older name for the same number with its own
	// tag, so a reader of Bytes sees zero rather than a guess.
	Size int64 `json:"size,omitempty"`
}

type wireMessage struct {
	ChannelID   string         `json:"channel_id"`
	TS          string         `json:"ts"`
	ThreadTS    string         `json:"thread_ts,omitempty"`
	UserID      string         `json:"user_id,omitempty"`
	BotName     string         `json:"bot_name,omitempty"`
	Text        string         `json:"text"`
	ReplyCount  int            `json:"reply_count,omitempty"`
	ReplyUsers  []string       `json:"reply_users,omitempty"`
	Reactions   []wireReaction `json:"reactions,omitempty"`
	Files       []wireFile     `json:"files,omitempty"`
	EditedTS    string         `json:"edited_ts,omitempty"`
	IsSystem    bool           `json:"is_system,omitempty"`
	Pinned      bool           `json:"pinned,omitempty"`
	Broadcast   bool           `json:"is_broadcast,omitempty"`
	ClientID    string         `json:"client_id,omitempty"`
	UserName    string         `json:"user_name,omitempty"`
	LatestReply string         `json:"latest_reply,omitempty"`
	Subtype     string         `json:"subtype,omitempty"`
	Blocks      int            `json:"blocks,omitempty"`
	Cards       []wireCard     `json:"cards,omitempty"`
	Deleted     bool           `json:"deleted,omitempty"`
	Permalink   string         `json:"permalink,omitempty"`
}

// wireCard is a link preview or a bot card, already flattened. Anything Slack only means
// for a GUI (fields, buttons, colours) is dropped rather than shipped to a UI that cannot
// draw it. It lived in runtime.go until 2 Jan 2027, where the client build could not see
// it once the manager runtime was tagged out.
type wireCard struct {
	Title   string `json:"title,omitempty"`
	Link    string `json:"link,omitempty"`
	Text    string `json:"text,omitempty"`
	Service string `json:"service,omitempty"`
	Image   string `json:"image,omitempty"`
}

type slackFile struct {
	ID       string `json:"id"`
	Name     string `json:"name"`
	Title    string `json:"title"`
	Mimetype string `json:"mimetype"`
	Size     int64  `json:"size"`
	W        int    `json:"original_w"`
	H        int    `json:"original_h"`
	Thumb    string `json:"thumb_360"`
	Thumb480 string `json:"thumb_480"`
	Thumb800 string `json:"thumb_800"`
	URL      string `json:"url_private_download"`
	URLPlain string `json:"url_private"`
	User     string `json:"user"`
	Created  int64  `json:"created"`
	Mode     string `json:"mode"`
}

type slackAttachment struct {
	Fallback string `json:"fallback"`
	Pretext  string `json:"pretext"`
	Title    string `json:"title"`
	Text     string `json:"text"`
	Service  string `json:"service_name"`
	FromURL  string `json:"from_url"`
}

type slackMessage struct {
	Type       string   `json:"type"`
	Subtype    string   `json:"subtype"`
	Channel    string   `json:"-"`
	TS         string   `json:"ts"`
	ThreadTS   string   `json:"thread_ts"`
	User       string   `json:"user"`
	BotID      string   `json:"bot_id"`
	Username   string   `json:"username"`
	Text       string   `json:"text"`
	ReplyCount int      `json:"reply_count"`
	ReplyUsers []string `json:"reply_users"`
	ClientID   string   `json:"client_msg_id"`
	BotProfile *struct {
		Name string `json:"name"`
	} `json:"bot_profile"`
	Edited *struct {
		TS string `json:"ts"`
	} `json:"edited"`
	Reactions []struct {
		Name  string   `json:"name"`
		Count int      `json:"count"`
		Users []string `json:"users"`
	} `json:"reactions"`
	Files       []slackFile       `json:"files"`
	Attachments []slackAttachment `json:"attachments"`
	Blocks      json.RawMessage   `json:"blocks"`
	PinnedTo    []string          `json:"pinned_to"`
	Subscribed  bool              `json:"subscribed"`
	LastRead    string            `json:"last_read"`
}

func (f slackFile) wire() wireFile {
	name := f.Name
	if name == "" {
		name = f.Title
	}
	link := f.URL
	if link == "" {
		link = f.URLPlain
	}
	// whichever of these a workspace fills in: a file with a picture should not draw a
	// grey block because it happened to carry 480 and not 360
	thumb := f.Thumb480
	if thumb == "" {
		thumb = f.Thumb
	}
	if thumb == "" {
		thumb = f.Thumb800
	}
	return wireFile{f.ID, name, f.Mimetype, f.Size, f.W, f.H, thumb, link, f.Size}
}

// system reports whether a subtype is Slack talking and not a person.
func system(subtype string) bool {
	switch subtype {
	case "", "bot_message", "file_share", "me_message", "thread_broadcast", "file_comment", "tombstone":
		return false
	}
	return true
}

func (m slackMessage) wire(channel string) wireMessage {
	out := wireMessage{
		ChannelID: channel, TS: m.TS, ThreadTS: m.ThreadTS, UserID: m.User, Text: m.Text,
		ReplyCount: m.ReplyCount, ReplyUsers: m.ReplyUsers, IsSystem: system(m.Subtype),
		Pinned: len(m.PinnedTo) > 0, Broadcast: m.Subtype == "thread_broadcast", ClientID: m.ClientID,
	}
	if m.Subtype == "me_message" {
		out.Text = "_" + m.Text + "_"
	}
	if m.Edited != nil {
		out.EditedTS = m.Edited.TS
	}
	if m.User == "" || m.Subtype == "bot_message" {
		out.BotName = m.Username
		if out.BotName == "" && m.BotProfile != nil {
			out.BotName = m.BotProfile.Name
		}
		if out.BotName == "" {
			out.BotName = "app"
		}
		out.UserID = ""
	}
	for _, r := range m.Reactions {
		out.Reactions = append(out.Reactions, wireReaction{r.Name, r.Count, r.Users})
	}
	for _, f := range m.Files {
		if f.Mode != "tombstone" {
			out.Files = append(out.Files, f.wire())
		}
	}
	// an app often says everything in blocks and leaves the text empty
	if strings.TrimSpace(out.Text) == "" {
		out.Text = blocksText(m.Blocks)
	}
	for _, a := range m.Attachments {
		if t := a.text(); t != "" {
			out.Text = strings.TrimLeft(out.Text+"\n"+t, "\n")
		}
	}
	return out
}

// text is an attachment or a link's preview as a quote under the message.
func (a slackAttachment) text() string {
	var lines []string
	if a.Service != "" {
		lines = append(lines, "*"+a.Service+"*")
	}
	if a.Pretext != "" {
		lines = append(lines, a.Pretext)
	}
	if a.Title != "" {
		lines = append(lines, "*"+a.Title+"*")
	}
	body := a.Text
	if body == "" && a.Title == "" {
		body = a.Fallback
	}
	if r := []rune(body); len(r) > 500 {
		body = string(r[:500]) + "…"
	}
	if body != "" {
		lines = append(lines, strings.Split(body, "\n")...)
	}
	for i := range lines {
		lines[i] = "&gt; " + lines[i]
	}
	return strings.Join(lines, "\n")
}

// blocksText is the words in a message's blocks: no layout, no buttons.
func blocksText(raw json.RawMessage) string {
	if len(raw) == 0 {
		return ""
	}
	var blocks []map[string]interface{}
	if json.Unmarshal(raw, &blocks) != nil {
		return ""
	}
	var lines []string
	buttons := false
	str := func(v interface{}) string { s, _ := v.(string); return s }
	inner := func(v interface{}) string {
		if m, ok := v.(map[string]interface{}); ok {
			return str(m["text"])
		}
		return ""
	}
	for _, b := range blocks {
		switch str(b["type"]) {
		case "section", "header":
			if t := inner(b["text"]); t != "" {
				if b["type"] == "header" {
					t = "*" + t + "*"
				}
				lines = append(lines, t)
			}
			if fields, ok := b["fields"].([]interface{}); ok {
				for _, f := range fields {
					lines = append(lines, inner(f))
				}
			}
		case "context":
			var parts []string
			if els, ok := b["elements"].([]interface{}); ok {
				for _, e := range els {
					if m, ok := e.(map[string]interface{}); ok && str(m["text"]) != "" {
						parts = append(parts, str(m["text"]))
					}
				}
			}
			lines = append(lines, strings.Join(parts, "  "))
		case "divider":
			lines = append(lines, "———")
		case "image":
			lines = append(lines, str(b["alt_text"]))
		case "actions":
			buttons = true
		case "rich_text":
			var sb strings.Builder
			richText(b["elements"], &sb)
			lines = append(lines, strings.TrimRight(sb.String(), "\n"))
		}
	}
	if buttons {
		lines = append(lines, "_app buttons can't be pressed from oblak_")
	}
	return strings.Join(lines, "\n")
}

func richText(v interface{}, sb *strings.Builder) {
	els, _ := v.([]interface{})
	for _, e := range els {
		m, ok := e.(map[string]interface{})
		if !ok {
			continue
		}
		s := func(k string) string { x, _ := m[k].(string); return x }
		switch s("type") {
		case "text":
			t := s("text")
			if style, ok := m["style"].(map[string]interface{}); ok && strings.TrimSpace(t) == t && t != "" {
				for k, mark := range map[string]string{"bold": "*", "italic": "_", "strike": "~", "code": "`"} {
					if on, _ := style[k].(bool); on {
						t = mark + t + mark
					}
				}
			}
			sb.WriteString(t)
		case "emoji":
			sb.WriteString(":" + s("name") + ":")
		case "link":
			if s("text") != "" {
				sb.WriteString("<" + s("url") + "|" + s("text") + ">")
			} else {
				sb.WriteString("<" + s("url") + ">")
			}
		case "user":
			sb.WriteString("<@" + s("user_id") + ">")
		case "channel":
			sb.WriteString("<#" + s("channel_id") + ">")
		case "broadcast":
			sb.WriteString("<!" + s("range") + ">")
		case "rich_text_preformatted":
			sb.WriteString("```")
			richText(m["elements"], sb)
			sb.WriteString("```\n")
		case "rich_text_quote":
			sb.WriteString("&gt; ")
			richText(m["elements"], sb)
			sb.WriteString("\n")
		case "rich_text_list":
			items, _ := m["elements"].([]interface{})
			for _, item := range items {
				sb.WriteString("• ")
				richText([]interface{}{item}, sb)
			}
		case "rich_text_section":
			richText(m["elements"], sb)
			sb.WriteString("\n")
		}
	}
}

type slackUser struct {
	ID       string `json:"id"`
	Name     string `json:"name"`
	Deleted  bool   `json:"deleted"`
	IsBot    bool   `json:"is_bot"`
	TZ       string `json:"tz"`
	TZOffset int    `json:"tz_offset"`
	Profile  struct {
		RealName    string `json:"real_name"`
		DisplayName string `json:"display_name"`
		Title       string `json:"title"`
		Email       string `json:"email"`
		Phone       string `json:"phone"`
		Pronouns    string `json:"pronouns"`
		StatusEmoji string `json:"status_emoji"`
		StatusText  string `json:"status_text"`
	} `json:"profile"`
}

func (u slackUser) wire() wireUser {
	p := u.Profile
	shown := p.DisplayName
	if shown == "" {
		shown = p.RealName
	}
	if shown == "" {
		shown = u.Name
	}
	return wireUser{
		ID: u.ID, Name: u.Name, DisplayName: shown, RealName: p.RealName, Title: p.Title, Email: p.Email,
		Phone: p.Phone, Pronouns: p.Pronouns, TZ: u.TZ, TZOffset: u.TZOffset, StatusEmoji: p.StatusEmoji,
		StatusText: p.StatusText, IsBot: u.IsBot, IsDeleted: u.Deleted,
	}
}

type slackChannel struct {
	ID         string `json:"id"`
	Name       string `json:"name"`
	User       string `json:"user"`
	IsIM       bool   `json:"is_im"`
	IsMPIM     bool   `json:"is_mpim"`
	IsPrivate  bool   `json:"is_private"`
	IsGroup    bool   `json:"is_group"`
	IsMember   *bool  `json:"is_member"`
	IsArchived bool   `json:"is_archived"`
	IsOpen     *bool  `json:"is_open"`
	NumMembers int    `json:"num_members"`
	LastRead   string `json:"last_read"`
	Topic      struct {
		Value string `json:"value"`
	} `json:"topic"`
	Purpose struct {
		Value string `json:"value"`
	} `json:"purpose"`
}

func (ch slackChannel) wire() wireChannel {
	out := wireChannel{
		ID: ch.ID, Name: ch.Name, Kind: "channel", Topic: ch.Topic.Value, Purpose: ch.Purpose.Value,
		MemberCount: ch.NumMembers, IsArchived: ch.IsArchived, LastRead: ch.LastRead,
		// absent is unknown, and unknown draws as a member. client.userBoot and
		// users.conversations only return channels you are in, and search.modules says
		// is_member when it means it, so only an explicit false takes a channel out of the
		// sidebar or offers a join. an empty sidebar is the worst thing this can draw.
		IsMember: ch.IsMember == nil || *ch.IsMember,
	}
	switch {
	case ch.IsIM || (ch.User != "" && strings.HasPrefix(ch.ID, "D")):
		out.Kind, out.UserID, out.IsMember = "dm", ch.User, true
	case ch.IsMPIM:
		out.Kind, out.IsMember = "group_dm", true
		// mpdm-alice--bob--carol-1
		name := strings.TrimPrefix(ch.Name, "mpdm-")
		if at := strings.LastIndex(name, "-"); at > 0 {
			name = name[:at]
		}
		out.Name = strings.ReplaceAll(name, "--", ", ")
	case ch.IsPrivate || ch.IsGroup:
		out.Kind = "private"
	}
	return out
}

// wireDraft is one cloud draft as the interface draws it.
type wireDraft struct {
	ID        string `json:"id"`
	ChannelID string `json:"channel_id,omitempty"`
	ThreadTS  string `json:"thread_ts,omitempty"`
	Text      string `json:"text"`
	Created   int64  `json:"created,omitempty"`
	// TS is the stamp this draft was last seen at, and the delete that follows an edit is
	// guarded with it. empty means the answer carried no time at all.
	TS string `json:"ts,omitempty"`
	// Updated is the stamp the older layer read, kept because drafts.go reads it.
	Updated string `json:"updated,omitempty"`
}
