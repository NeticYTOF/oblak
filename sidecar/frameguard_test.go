package main

import "testing"

// A panic while handling a frame must not close the client, and it must not be
// silent either: the UI draws from these events.
func TestAPanickingFrameDoesNotKillTheSidecar(t *testing.T) {
	f := newFakeSlack(t)
	buf := newSafeBuf()
	m := managerWithUser(f, buf, "U1")

	ok := m.recoverFrame(frame{Type: "message"}, func() { panic("boom") })
	if ok {
		t.Fatal("a panicking frame reported success")
	}
	found := false
	for _, ev := range events(t, buf) {
		if ev["event"] != "error" {
			continue
		}
		found = true
		data := ev["data"].(map[string]interface{})
		if data["code"] != "failed" {
			t.Errorf("code = %v", data["code"])
		}
		if msg, _ := data["message"].(string); msg == "" {
			t.Error("the error event said nothing")
		}
	}
	if !found {
		t.Errorf("a panic produced no error event: %+v", events(t, buf))
	}
}

// A normal frame still goes through.
func TestAFrameStillDispatches(t *testing.T) {
	f := newFakeSlack(t)
	buf := newSafeBuf()
	m := managerWithUser(f, buf, "U1")

	if ok := m.dispatchSafe("T1", frame{Type: "reaction_added", raw: []byte(`{"type":"reaction_added","channel":"C1","ts":"9.1"}`)}); !ok {
		t.Fatal("dispatchSafe reported a failure for a good frame")
	}
	found := false
	for _, ev := range events(t, buf) {
		if ev["event"] == "reactions_changed" {
			found = true
		}
	}
	if !found {
		t.Error("the frame did not reach the switch")
	}
}
