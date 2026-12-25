package main

import (
	"testing"
	"time"
)

// After a reconnect the UI refetches the open channel, and a cached page served
// to that refetch is exactly the messages missed during the outage.
func TestAReconnectForgetsCachedPages(t *testing.T) {
	f := newFakeSlack(t)
	wsSrv, restore := deadSocketServer()
	defer restore()
	defer wsSrv.Close()

	buf := newSafeBuf()
	m := managerWith(f, buf)
	m.sessions["T1"].rec.Token = "xoxc-t"
	m.sessions["T1"].rec.Cookie = "d=c"
	l := m.get("T1")
	l.pages.put("C1", cachedPage{})

	if err := m.startSocket("T1"); err != nil {
		t.Fatalf("startSocket: %v", err)
	}
	// A reconnect loop outlives the test unless it is closed: it reads the
	// package's socket base at dial time, so it would go on dialling whatever the
	// next test points that at, which is how TestNoDialAfterDisconnect once saw
	// dials it never asked for.
	t.Cleanup(m.closeAll)
	waitForEvent(t, buf, "reconnecting", 4*time.Second)
	if n := l.pages.count(); n != 0 {
		t.Errorf("page cache still holds %d pages after the socket came back", n)
	}
}
