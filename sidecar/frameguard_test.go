package main

import "testing"

// A panic while handling a frame must not close the client, and it must not be
// silent either: the UI draws from these events.
func TestAPanickingFrameDoesNotKillTheSidecar(t *testing.T) {
	f := newFakeSlack(t)
	buf := newSafeBuf()
	m := managerWithUser(f, buf, "U1")

	ok := m.recoverFrame("T1", frame{Type: "message"}, func() { panic("boom") })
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

// The envelope's version timestamp is a number in some frames. It used to be
// decoded into a string, so the whole frame failed to unmarshal and was dropped
// without a word: every event of that type, for as long as Slack sent it that way.
func TestANumericEnvelopeVersionStillParses(t *testing.T) {
	f, err := parseFrame([]byte(`{"type":"message","_x_version_ts":1750000000,"channel":"C1"}`))
	if err != nil {
		t.Fatalf("parseFrame: %v", err)
	}
	if f.Type != "message" {
		t.Errorf("type = %q", f.Type)
	}
	if string(f.VersionTS) != "1750000000" {
		t.Errorf("version = %q", f.VersionTS)
	}
	if describe(f) != "message@1750000000" {
		t.Errorf("describe = %q", describe(f))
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
