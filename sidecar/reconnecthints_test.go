package main

import (
	"testing"
	"time"
)

// Slack's counts are the truth after a reconnect. The hints counted frames from
// before the drop, and a message that arrived during the outage is in both, so
// the badge showed two for one message.
func TestAReconnectDropsTheCountedHints(t *testing.T) {
	f := newFakeSlack(t)
	wsSrv, restore := deadSocketServer()
	defer restore()
	defer wsSrv.Close()

	buf := newSafeBuf()
	m := managerWith(f, buf)
	m.sessions["T1"].rec.Token = "xoxc-t"
	m.sessions["T1"].rec.Cookie = "d=c"
	m.sessions["T1"].rec.UserID = "U1"

	m.note("T1", "C1", "50.1", "U2", "hello", "")
	if rows, _, _ := m.get("T1").note.hintRows(); len(rows) != 1 {
		t.Fatalf("the fixture did not count a message: %+v", rows)
	}

	if err := m.startSocket("T1"); err != nil {
		t.Fatalf("startSocket: %v", err)
	}
	// A reconnect loop outlives the test unless it is closed: it reads the
	// package's socket base at dial time, so it would go on dialling whatever the
	// next test points that at, which is how TestNoDialAfterDisconnect once saw
	// dials it never asked for.
	t.Cleanup(m.closeAll)
	waitForEvent(t, buf, "reconnecting", 4*time.Second)
	if rows, _, _ := m.get("T1").note.hintRows(); len(rows) != 0 {
		t.Errorf("hints survived a reconnect: %+v", rows)
	}
}
