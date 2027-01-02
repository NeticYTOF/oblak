//go:build manager

package main

import (
	"net/http"
	"net/http/httptest"
	"runtime"
	"strings"
	"sync/atomic"
	"testing"
	"time"

	"github.com/gorilla/websocket"
)

// A sidecar runs for days. What kills it is not a wrong answer, it is a goroutine
// or a timer left behind by every reconnect. This test runs a hard cycle and
// asserts the count comes back to where it started.

// closeCodeSocket accepts a websocket and closes it cleanly with a close code,
// the way Slack does when it shuts a socket down on purpose.
func closeCodeSocket(t *testing.T, conns *int32) (*httptest.Server, func()) {
	t.Helper()
	up := websocket.Upgrader{CheckOrigin: func(*http.Request) bool { return true }}
	srv := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		conn, err := up.Upgrade(w, r, nil)
		if err != nil {
			return
		}
		atomic.AddInt32(conns, 1)
		_ = conn.WriteControl(websocket.CloseMessage,
			websocket.FormatCloseMessage(websocket.CloseNormalClosure, "bye"),
			time.Now().Add(500*time.Millisecond))
		_ = conn.Close()
	}))
	oldBase, oldBackoff := wsBaseNow(), backoffBaseNow()
	setWSBase("ws" + strings.TrimPrefix(srv.URL, "http"))
	setBackoffBase(20 * time.Millisecond)
	return srv, func() {
		setWSBase(oldBase)
		setBackoffBase(oldBackoff)
		srv.Close()
	}
}

// settle waits for the goroutine count to stop falling, then returns it.
func settle(t *testing.T, limit time.Duration) int {
	t.Helper()
	deadline := time.Now().Add(limit)
	last := runtime.NumGoroutine()
	stable := 0
	for time.Now().Before(deadline) {
		time.Sleep(100 * time.Millisecond)
		n := runtime.NumGoroutine()
		if n == last {
			stable++
			if stable >= 2 {
				return n
			}
			continue
		}
		last, stable = n, 0
	}
	return runtime.NumGoroutine()
}

func TestGoroutinesComeBackAfterAHardCycle(t *testing.T) {
	f := newFakeSlack(t)
	var conns int32
	_, restore := closeCodeSocket(t, &conns)
	defer restore()

	buf := newSafeBuf()
	m := managerWith(f, buf)
	m.sessions["T1"].rec.Token = "xoxc-t"
	m.sessions["T1"].rec.Cookie = "d=c"

	baseline := settle(t, 2*time.Second)

	// five reconnects with close codes
	for i := 0; i < 5; i++ {
		if err := m.startSocket("T1"); err != nil {
			t.Fatalf("startSocket %d: %v", i, err)
		}
		waitForEvent(t, buf, "reconnecting", 5*time.Second)
	}
	if got := atomic.LoadInt32(&conns); got < 1 {
		t.Fatalf("the socket was never dialled (%d)", got)
	}

	// one mid-session expiry
	f.expired = true
	if err := m.startSocket("T1"); err != nil {
		t.Fatalf("startSocket after expiry: %v", err)
	}
	waitForEvent(t, buf, "expired", 5*time.Second)
	f.expired = false

	// ten page loads
	for i := 0; i < 10; i++ {
		if _, err := m.history("T1", "C1", "", 50, "", ""); err != nil {
			t.Fatalf("history %d: %v", i, err)
		}
	}

	// and disconnect
	m.closeAll()
	after := settle(t, 5*time.Second)
	// The tolerance is 4, not 0, and the reason is specific: what remains is the
	// HTTP transport's per-connection read and write loops, which close on the
	// client's idle timeout rather than on our disconnect. Our own goroutines are
	// the reconnect loops, and before the fix in sessions.go this number was 14.
	if after > baseline+4 {
		t.Fatalf("goroutines: %d before, %d after; a cycle leaked %d", baseline, after, after-baseline)
	}
}

// The reconnect loop must not keep a timer running after a disconnect: the
// goroutine count above would catch the goroutine, this catches the timer by
// proving nothing dials again once the workspace is closed.
func TestNoDialAfterDisconnect(t *testing.T) {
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
	m.closeAll()

	at := atomic.LoadInt32(&conns)
	time.Sleep(400 * time.Millisecond)
	if now := atomic.LoadInt32(&conns); now != at {
		t.Fatalf("dialled again after disconnect: %d then %d", at, now)
	}
}
