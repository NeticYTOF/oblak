package main

import (
	"errors"
	"sync"
	"testing"
	"time"
)

// A session that a command has seen die must stay dead, even while the reconnect
// loop is still cycling. Before this, the loop could set the state back to
// "reconnecting" after a command had marked it expired, so the UI would drop the
// sign-in screen and go back to waiting on a session that was already gone.
func TestExpiredIsTerminalWhileTheLoopRuns(t *testing.T) {
	f := newFakeSlack(t)
	var conns int32
	_, restore := closeCodeSocket(t, &conns)
	defer restore()

	buf := newSafeBuf()
	m := managerWith(f, buf)
	m.sessions["T1"].rec.Token = "xoxc-t"
	m.sessions["T1"].rec.Cookie = "d=c"

	if err := m.startSocket("T1"); err != nil {
		t.Fatalf("startSocket: %v", err)
	}
	waitForEvent(t, buf, "reconnecting", 5*time.Second)

	// a command finds the session dead
	m.markExpired("T1", errors.New("invalid_auth"))

	// and the loop keeps running underneath for a while
	deadline := time.Now().Add(400 * time.Millisecond)
	for time.Now().Before(deadline) {
		if got := m.get("T1").stateNow(); got != "expired" {
			t.Fatalf("state went back to %q after it was expired", got)
		}
		time.Sleep(10 * time.Millisecond)
	}
	m.closeAll()
}

// The same fields are read by commands while the socket goroutine writes them.
// This does not prove the absence of a race without the race detector, but it
// does prove the readers and the writer can run at the same time without the
// state being nonsense, and it fails loudly if a lock is held where it must not be.
func TestStateReadableWhileTheSocketChurns(t *testing.T) {
	f := newFakeSlack(t)
	var conns int32
	_, restore := closeCodeSocket(t, &conns)
	defer restore()

	buf := newSafeBuf()
	m := managerWith(f, buf)
	m.sessions["T1"].rec.Token = "xoxc-t"
	m.sessions["T1"].rec.Cookie = "d=c"

	if err := m.startSocket("T1"); err != nil {
		t.Fatalf("startSocket: %v", err)
	}
	waitForEvent(t, buf, "reconnecting", 5*time.Second)

	var wg sync.WaitGroup
	stop := time.Now().Add(300 * time.Millisecond)
	for i := 0; i < 4; i++ {
		wg.Add(1)
		go func() {
			defer wg.Done()
			for time.Now().Before(stop) {
				if _, err := m.diagnostics("T1"); err != nil {
					t.Errorf("diagnostics: %v", err)
					return
				}
				_ = m.workspaces()
			}
		}()
	}
	wg.Wait()

	if st := m.get("T1").stateNow(); st == "" {
		t.Fatal("state went empty")
	}
	m.closeAll()
}
