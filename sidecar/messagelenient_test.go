package main

import (
	"encoding/json"
	"testing"
)

// One field of the wrong type in a message costs that field, not the message. The
// struct tags alone meant the opposite: a message that failed to decode was dropped
// out of the page, which on screen is a channel missing a message.
func TestAMessageKeepsItsGoodFields(t *testing.T) {
	raw := []byte(`{
		"type":"message",
		"ts":1750000000.123456,
		"user":"U2",
		"text":42,
		"reply_count":"3",
		"thread_ts":"1750000000.123456",
		"reply_users":["U2",7,"U3"],
		"edited":{"ts":1750000001.000001},
		"reactions":[{"name":"thumbsup","count":2,"users":["U2"]},"not a reaction"],
		"files":[{"id":"F1","name":"shot.png","size":1024},[]]
	}`)
	var m slackMessage
	if err := json.Unmarshal(raw, &m); err != nil {
		t.Fatalf("a message with odd fields failed to decode: %v", err)
	}
	if m.TS != "1750000000.123456" {
		t.Errorf("ts = %q, want the number read as a timestamp", m.TS)
	}
	if m.User != "U2" {
		t.Errorf("user = %q", m.User)
	}
	if m.Text != "" {
		t.Errorf("text = %q, want empty for a number", m.Text)
	}
	if m.ReplyCount != 3 {
		t.Errorf("reply_count = %d, want 3 from a string", m.ReplyCount)
	}
	if m.ThreadTS != "1750000000.123456" {
		t.Errorf("thread_ts = %q", m.ThreadTS)
	}
	if len(m.ReplyUsers) != 2 || m.ReplyUsers[0] != "U2" || m.ReplyUsers[1] != "U3" {
		t.Errorf("reply_users = %+v, want the two strings", m.ReplyUsers)
	}
	if m.Edited == nil || m.Edited.TS != "1750000001.000001" {
		t.Errorf("edited = %+v", m.Edited)
	}
	if len(m.Reactions) != 1 || m.Reactions[0].Name != "thumbsup" || m.Reactions[0].Count != 2 {
		t.Errorf("reactions = %+v", m.Reactions)
	}
	if len(m.Files) != 1 || m.Files[0].ID != "F1" || m.Files[0].Size != 1024 {
		t.Errorf("files = %+v", m.Files)
	}
}

// The ordinary shape still decodes exactly as before, which is what the rest of the
// suite depends on.
func TestAnOrdinaryMessageDecodesAsBefore(t *testing.T) {
	raw := []byte(`{"type":"message","subtype":"bot_message","ts":"1.5","thread_ts":"1.0",` +
		`"user":"U2","bot_id":"B1","text":"hi","reply_count":2,"latest_reply":"1.6",` +
		`"reply_users":["U2"],"username":"deploybot","bot_profile":{"name":"deploy"},` +
		`"reactions":[{"name":"eyes","count":1,"users":["U3"]}],` +
		`"attachments":[{"title":"deploy","title_link":"https://example.invalid","text":"ok"}],` +
		`"files":[{"id":"F1","name":"a.txt","size":5}]}`)
	var m slackMessage
	if err := json.Unmarshal(raw, &m); err != nil {
		t.Fatalf("decode: %v", err)
	}
	if m.Type != "message" || m.Subtype != "bot_message" || m.TS != "1.5" || m.ThreadTS != "1.0" ||
		m.User != "U2" || m.BotID != "B1" || m.Text != "hi" || m.ReplyCount != 2 ||
		m.LatestReply != "1.6" || m.Username != "deploybot" {
		t.Fatalf("decoded = %+v", m)
	}
	if m.BotProfile == nil || m.BotProfile.Name != "deploy" {
		t.Errorf("bot_profile = %+v", m.BotProfile)
	}
	if len(m.ReplyUsers) != 1 || len(m.Reactions) != 1 || len(m.Attachments) != 1 || len(m.Files) != 1 {
		t.Errorf("lists = %+v %+v %+v %+v", m.ReplyUsers, m.Reactions, m.Attachments, m.Files)
	}
	if m.Attachments[0].TitleLink != "https://example.invalid" {
		t.Errorf("attachment = %+v", m.Attachments[0])
	}
}
