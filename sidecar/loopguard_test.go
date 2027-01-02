package main

import (
	"testing"
	"time"
)

// The reconnect goroutine is the last place a panic ended the process, and it runs
// while the network is already misbehaving.
func TestAPanickingReconnectLoopDoesNotKillTheSidecar(t *testing.T) {
	f := newFakeSlack(t)
	buf := newSafeBuf()
	m := managerWithUser(f, buf, "U1")
	l := m.get("T1")
	l.setState("live")

	if ok := m.guardLoop("T1", l, func() { panic("boom") }); ok {
		t.Fatal("a panicking loop reported success")
	}
	if state := l.stateNow(); state != "reconnecting" {
		t.Errorf("state = %q, want reconnecting rather than a live workspace with no socket", state)
	}
	found := false
	for _, ev := range events(t, buf) {
		if ev["event"] == "session" {
			data := ev["data"].(map[string]interface{})
			if data["state"] == "reconnecting" && data["error"] != nil {
				found = true
			}
		}
	}
	if !found {
		t.Errorf("no session event said what happened: %+v", events(t, buf))
	}
	_ = time.Second
}
