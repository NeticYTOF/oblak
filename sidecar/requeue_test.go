package main

import (
	"testing"
	"time"
)

// closeAll is the `disconnect` command, not the end of the process. A workspace
// connected again afterwards must get its frames again: the queue used to be shut
// for good, so every event after a reconnect-and-reconnect was dropped in silence.
func TestFramesFlowAgainAfterADisconnect(t *testing.T) {
	f := newFakeSlack(t)
	buf := newSafeBuf()
	m := managerWithUser(f, buf, "U1")

	msg := []byte(`{"type":"message","channel":"C1","ts":"5.0","user":"U2","text":"hello"}`)
	m.queueFrame("T1", frame{Type: "message", raw: msg})
	deadline := time.Now().Add(2 * time.Second)
	for time.Now().Before(deadline) && !hasEvent(events(t, buf), "message_new") {
		time.Sleep(10 * time.Millisecond)
	}
	if !hasEvent(events(t, buf), "message_new") {
		t.Fatal("the first frame was never dispatched")
	}

	m.closeAll()

	// The workspace is back, as `connect` would make it.
	m.sessions["T1"] = &live{
		rec:   session{TeamID: "T1", Token: "xoxc-t", Cookie: "d=c", UserID: "U1"},
		api:   newAPI("http://127.0.0.1:1/api", "xoxc-t", "d=c"),
		cache: newCache(),
		pages: newPageCache(),
		state: "live",
	}
	buf2 := newSafeBuf()
	m.conn = newConn(buf2)
	m.queueFrame("T1", frame{Type: "message", raw: []byte(`{"type":"message","channel":"C1","ts":"6.0","user":"U2","text":"again"}`)})

	deadline = time.Now().Add(2 * time.Second)
	for time.Now().Before(deadline) && !hasEvent(events(t, buf2), "message_new") {
		time.Sleep(10 * time.Millisecond)
	}
	if !hasEvent(events(t, buf2), "message_new") {
		t.Fatal("frames stopped arriving after a disconnect and reconnect")
	}
	m.closeAll()
}

func hasEvent(evs []map[string]interface{}, name string) bool {
	for _, e := range evs {
		if e["event"] == name {
			return true
		}
	}
	return false
}
