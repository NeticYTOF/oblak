//go:build manager

package main

import (
	"bufio"
	"encoding/json"
	"net/http"
	"net/http/httptest"
	"strings"
	"testing"
	"time"

	"github.com/gorilla/websocket"
)

// TestSocketDropReconnects proves a dropped socket reconnects with backoff and
// says so, instead of going quiet.
func TestSocketDropReconnects(t *testing.T) {
	f := newFakeSlack(t)
	wsSrv, restore := deadSocketServer()
	defer restore()
	defer wsSrv.Close()

	buf := newSafeBuf()
	m := managerWith(f, buf)
	m.sessions["T1"].rec.Token = "xoxc-t"
	m.sessions["T1"].rec.Cookie = "d=c"

	if err := m.startSocket("T1"); err != nil {
		t.Fatalf("startSocket: %v", err)
	}
	// A reconnect loop outlives the test unless it is closed, and it reads the
	// package's socket base at dial time.
	t.Cleanup(m.closeAll)
	waitForEvent(t, buf, "reconnecting", 4*time.Second)
}

// TestSocketStopsWhenSessionIsDead proves the other half: when Slack says the
// session is gone, the client stops instead of retrying forever.
func TestSocketStopsWhenSessionIsDead(t *testing.T) {
	f := newFakeSlack(t)
	f.expired = true
	wsSrv, restore := deadSocketServer()
	defer restore()
	defer wsSrv.Close()

	buf := newSafeBuf()
	m := managerWith(f, buf)
	m.sessions["T1"].rec.Token = "xoxc-t"
	m.sessions["T1"].rec.Cookie = "d=c"

	if err := m.startSocket("T1"); err != nil {
		t.Fatalf("startSocket: %v", err)
	}
	t.Cleanup(m.closeAll)
	waitForEvent(t, buf, "expired", 6*time.Second)
	if l := m.get("T1"); l.state != "expired" {
		t.Fatalf("state = %q, want expired", l.state)
	}
}

// deadSocketServer accepts a websocket and closes it at once, like a dropped
// link. It also points the package's socket base at itself for the test's life.
func deadSocketServer() (*httptest.Server, func()) {
	up := websocket.Upgrader{CheckOrigin: func(*http.Request) bool { return true }}
	srv := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		conn, err := up.Upgrade(w, r, nil)
		if err != nil {
			return
		}
		_ = conn.Close()
	}))
	oldBase, oldBackoff := wsBaseNow(), backoffBaseNow()
	setWSBase("ws" + strings.TrimPrefix(srv.URL, "http"))
	setBackoffBase(50 * time.Millisecond)
	return srv, func() { setWSBase(oldBase); setBackoffBase(oldBackoff) }
}

// waitForEvent polls the buffer for an event of the given name.
func waitForEvent(t *testing.T, buf *safeBuf, name string, timeout time.Duration) map[string]interface{} {
	t.Helper()
	deadline := time.Now().Add(timeout)
	for time.Now().Before(deadline) {
		sc := bufio.NewScanner(strings.NewReader(buf.String()))
		for sc.Scan() {
			var v map[string]interface{}
			if err := json.Unmarshal(sc.Bytes(), &v); err != nil {
				continue
			}
			data, _ := v["data"].(map[string]interface{})
			if v["event"] == name {
				return data
			}
			// Session state changes arrive as event "session" with the state in
			// the payload, so match that too.
			if v["event"] == "session" && data != nil && data["state"] == name {
				return data
			}
		}
		time.Sleep(50 * time.Millisecond)
	}
	t.Fatalf("no %q event within %v; buffer:\n%s", name, timeout, buf.String())
	return nil
}
