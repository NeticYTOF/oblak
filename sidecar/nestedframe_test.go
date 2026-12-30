package main

import "testing"

// A reaction frame carries the message it is about one level down, in item. The
// code read the flat channel and ts, so every reaction reached the UI with both
// empty and there was nothing to put the reaction against.
func TestAReactionFrameUsesTheNestedItem(t *testing.T) {
	f := newFakeSlack(t)
	buf := newSafeBuf()
	m := managerWithUser(f, buf, "U1")

	pages := m.get("T1").pages
	pages.put("C1", cachedPage{})

	raw := []byte(`{"type":"reaction_added","user":"U2","reaction":"thumbsup",` +
		`"item_user":"U1","item":{"type":"message","channel":"C1","ts":"1360782400.498405"},` +
		`"event_ts":"1360782804.083113"}`)
	if !m.dispatchSafe("T1", frame{Type: "reaction_added", raw: raw}) {
		t.Fatal("dispatchSafe failed")
	}
	var got map[string]interface{}
	for _, ev := range events(t, buf) {
		if ev["event"] == "reactions_changed" {
			got, _ = ev["data"].(map[string]interface{})
		}
	}
	if got == nil {
		t.Fatalf("no reactions_changed event: %+v", events(t, buf))
	}
	if got["channel_id"] != "C1" {
		t.Errorf("channel_id = %v, want C1", got["channel_id"])
	}
	if got["ts"] != "1360782400.498405" {
		t.Errorf("ts = %v, want the message's ts", got["ts"])
	}
	if got["action"] != "added" {
		t.Errorf("action = %v", got["action"])
	}
	if got["emoji"] != "thumbsup" {
		t.Errorf("emoji = %v, want the reaction name the frame carried", got["emoji"])
	}
	if got["user_id"] != "U2" {
		t.Errorf("user_id = %v, want U2, who reacted", got["user_id"])
	}
	if pages.count() != 0 {
		t.Error("the cached page kept the counts from before the reaction")
	}
}

// A deleted message names the message in deleted_ts; the frame's own ts is when
// Slack said so. Using the frame ts drew the deletion against a message that does
// not exist, and the deleted text stayed on screen.
func TestADeletedMessageReportsTheDeletedTs(t *testing.T) {
	f := newFakeSlack(t)
	buf := newSafeBuf()
	m := managerWithUser(f, buf, "U1")

	raw := []byte(`{"type":"message","subtype":"message_deleted","hidden":true,` +
		`"channel":"C1","ts":"1358878754.000002","deleted_ts":"1358878749.000002"}`)
	if !m.dispatchSafe("T1", frame{Type: "message", raw: raw}) {
		t.Fatal("dispatchSafe failed")
	}
	var got map[string]interface{}
	for _, ev := range events(t, buf) {
		if ev["event"] == "message_changed" {
			got, _ = ev["data"].(map[string]interface{})
		}
	}
	if got == nil {
		t.Fatalf("no message_changed event: %+v", events(t, buf))
	}
	if got["ts"] != "1358878749.000002" {
		t.Errorf("ts = %v, want deleted_ts", got["ts"])
	}
	if got["subtype"] != "message_deleted" {
		t.Errorf("subtype = %v", got["subtype"])
	}
}

// The changed message's own ts is nested too, for the same reason.
func TestAChangedMessageReportsTheMessageTs(t *testing.T) {
	f := newFakeSlack(t)
	buf := newSafeBuf()
	m := managerWithUser(f, buf, "U1")

	raw := []byte(`{"type":"message","subtype":"message_changed","hidden":true,"channel":"C1",` +
		`"ts":"1358878754.000002","message":{"type":"message","user":"U2","text":"edited",` +
		`"ts":"1358878749.000002"}}`)
	if !m.dispatchSafe("T1", frame{Type: "message", raw: raw}) {
		t.Fatal("dispatchSafe failed")
	}
	var got map[string]interface{}
	for _, ev := range events(t, buf) {
		if ev["event"] == "message_changed" {
			got, _ = ev["data"].(map[string]interface{})
		}
	}
	if got == nil {
		t.Fatalf("no message_changed event: %+v", events(t, buf))
	}
	if got["ts"] != "1358878749.000002" {
		t.Errorf("ts = %v, want the message's ts", got["ts"])
	}
	if got["text"] != "edited" {
		t.Errorf("text = %v, want the new text the frame carried", got["text"])
	}
}
