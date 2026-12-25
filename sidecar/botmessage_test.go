package main

import (
	"testing"
)

// An app's post is a message. The socket dropped every bot_message while
// conversations.history showed them, so a deploy notice or a pager alert arrived
// only when the user refreshed the channel.
func TestABotMessageArrivesLive(t *testing.T) {
	f := newFakeSlack(t)
	buf := newSafeBuf()
	m := managerWithUser(f, buf, "U1")

	m.dispatch("T1", frame{Type: "message", raw: []byte(`{"type":"message","subtype":"bot_message","channel":"C1","ts":"80.1","bot_id":"B1","text":"deploy finished"}`)})

	evs := events(t, buf)
	var found map[string]interface{}
	for _, ev := range evs {
		if ev["event"] == "message_new" {
			found = ev["data"].(map[string]interface{})
		}
	}
	if found == nil {
		t.Fatalf("no message_new in %+v", evs)
	}
	if found["user_id"] != "B1" {
		t.Errorf("user_id = %v, want the bot id", found["user_id"])
	}
	if found["text"] != "deploy finished" {
		t.Errorf("text = %v", found["text"])
	}
}

// The subtypes that really are noise stay dropped.
func TestMemberEventsAreStillDropped(t *testing.T) {
	f := newFakeSlack(t)
	buf := newSafeBuf()
	m := managerWithUser(f, buf, "U1")

	for _, st := range []string{"channel_join", "channel_leave", "channel_topic"} {
		m.dispatch("T1", frame{Type: "message", raw: []byte(`{"type":"message","subtype":"` + st + `","channel":"C1","ts":"81.1","user":"U2","text":"x"}`)})
	}
	for _, ev := range events(t, buf) {
		if ev["event"] == "message_new" {
			t.Errorf("a %s arrived as a message", ev)
		}
	}
}
