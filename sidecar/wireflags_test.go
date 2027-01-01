package main

import (
	"encoding/json"
	"testing"
)

// The shapes here are Slack's message object as slack-go/slack declares it
// (messages.go: Subtype, PinnedTo []string `json:"pinned_to"`), plus the tombstone
// subtype Slack uses for a deleted message in history. The permalink is the one
// chat.getPermalink answers: https://<team>.slack.com/archives/<channel>/p<ts digits>.

// A deleted message keeps its place in the list and loses its text.
func TestADeletedMessageCarriesNoText(t *testing.T) {
	w := toWireMessage(slackMessage{TS: "1700000000.000100", Subtype: "tombstone", Text: "the secret"}, "")
	if !w.Deleted {
		t.Errorf("a tombstone was not marked deleted: %+v", w)
	}
	if w.Text != "" {
		t.Errorf("a deleted message still carried its text: %q", w.Text)
	}
	if w.TS != "1700000000.000100" {
		t.Errorf("the row lost its identity: %q", w.TS)
	}
}

// A row Slack generated is marked, and a row a person typed is not.
func TestASystemRowIsMarkedAndAPersonsRowIsNot(t *testing.T) {
	system := []string{"channel_join", "channel_leave", "channel_topic", "channel_purpose", "channel_archive", "pinned_item"}
	for _, s := range system {
		if w := toWireMessage(slackMessage{TS: "1.1", Subtype: s}, ""); !w.IsSystem {
			t.Errorf("subtype %q was drawn as something a person typed", s)
		}
	}
	human := []string{"", "bot_message", "thread_broadcast", "reply_broadcast", "file_share", "me_message", "message_reply"}
	for _, s := range human {
		if w := toWireMessage(slackMessage{TS: "1.1", Subtype: s}, ""); w.IsSystem {
			t.Errorf("subtype %q was drawn as a system notice", s)
		}
	}
}

// A pin mark comes from the message itself, so it costs no request.
func TestAPinComesFromTheMessageItself(t *testing.T) {
	var msg slackMessage
	if err := json.Unmarshal([]byte(`{"ts":"1.1","text":"x","pinned_to":["C1",{"bad":1},"C2"]}`), &msg); err != nil {
		t.Fatalf("decode: %v", err)
	}
	if len(msg.PinnedTo) != 2 {
		t.Fatalf("pinned_to read as %v, want the two channel ids", msg.PinnedTo)
	}
	if w := toWireMessage(msg, ""); !w.Pinned {
		t.Errorf("a message pinned to two channels was not marked pinned")
	}
	var loose slackMessage
	if err := json.Unmarshal([]byte(`{"ts":"1.2","text":"y"}`), &loose); err != nil {
		t.Fatalf("decode: %v", err)
	}
	if w := toWireMessage(loose, ""); w.Pinned {
		t.Errorf("a message with no pinned_to was marked pinned")
	}
}

// The link is built, not fetched: one shape, no request per row.
func TestAPermalinkIsBuiltNotFetched(t *testing.T) {
	base := permalinkBase("hackclub", "C1")
	if base != "https://hackclub.slack.com/archives/C1/p" {
		t.Fatalf("base built as %q", base)
	}
	w := toWireMessage(slackMessage{TS: "1700000000.0001", Text: "x"}, base)
	if w.Permalink != "https://hackclub.slack.com/archives/C1/p1700000000000100" {
		t.Errorf("permalink built as %q", w.Permalink)
	}
	// No domain in the stored session: no link rather than a guessed one.
	if w := toWireMessage(slackMessage{TS: "1700000000.000100"}, permalinkBase("", "C1")); w.Permalink != "" {
		t.Errorf("a session with no domain produced %q", w.Permalink)
	}
	// A ts with no dot is passed through as it came.
	if got := permalinkTS("1700000000"); got != "1700000000" {
		t.Errorf("a ts with no fraction became %q", got)
	}
}
