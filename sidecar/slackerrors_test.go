//go:build manager

package main

import (
	"bufio"
	"encoding/json"
	"net/http"
	"net/http/httptest"
	"strings"
	"sync/atomic"
	"testing"
	"time"

	"github.com/gorilla/websocket"
)

// The fake in runtime_test answers like a healthy workspace. These tests answer
// like a real one on a bad day, and assert what the user sees: the error code on
// the reply, no retry where a retry would post twice, and a session marked dead
// only when it actually is.
func muxServer(t *testing.T, h func(mux *http.ServeMux)) *httptest.Server {
	t.Helper()
	mux := http.NewServeMux()
	h(mux)
	srv := httptest.NewServer(mux)
	t.Cleanup(srv.Close)
	return srv
}

func serverWith(t *testing.T, srv *httptest.Server, userID string) (*server, *safeBuf) {
	t.Helper()
	buf := newSafeBuf()
	s := newServer(newConn(buf))
	s.m.sessions["T1"] = &live{
		rec:   session{TeamID: "T1", Token: "xoxc-t", Cookie: "d=c", UserID: userID},
		api:   newAPI(srv.URL+"/api", "xoxc-t", "d=c"),
		cache: newCache(),
		pages: newPageCache(),
		state: "live",
	}
	return s, buf
}

func runLines(t *testing.T, s *server, buf *safeBuf, lines ...string) map[uint64]map[string]interface{} {
	t.Helper()
	if err := serveWith(strings.NewReader(strings.Join(lines, "\n")), s); err != nil {
		t.Fatalf("serve: %v", err)
	}
	out := map[uint64]map[string]interface{}{}
	sc := bufio.NewScanner(strings.NewReader(buf.String()))
	for sc.Scan() {
		var v map[string]interface{}
		if err := json.Unmarshal(sc.Bytes(), &v); err != nil {
			t.Fatalf("bad line %q", sc.Text())
		}
		if id, ok := v["id"].(float64); ok {
			out[uint64(id)] = v
		}
	}
	return out
}

func codeOf(reply map[string]interface{}) string {
	e, _ := reply["error"].(map[string]interface{})
	c, _ := e["code"].(string)
	return c
}

func sessionStates(buf *safeBuf) []string {
	var out []string
	sc := bufio.NewScanner(strings.NewReader(buf.String()))
	for sc.Scan() {
		var v map[string]interface{}
		if err := json.Unmarshal(sc.Bytes(), &v); err != nil {
			continue
		}
		if v["event"] != "session" {
			continue
		}
		if d, ok := v["data"].(map[string]interface{}); ok {
			if st, ok := d["state"].(string); ok {
				out = append(out, st)
			}
		}
	}
	return out
}

// A rate-limited read waits and comes back with data, not an error: the user
// sees the channel, a second late.
func TestRateLimitedReadWaitsAndSucceeds(t *testing.T) {
	var hits int32
	srv := muxServer(t, func(mux *http.ServeMux) {
		mux.HandleFunc("/api/conversations.history", func(w http.ResponseWriter, r *http.Request) {
			if atomic.AddInt32(&hits, 1) == 1 {
				w.Header().Set("Retry-After", "0")
				w.WriteHeader(http.StatusTooManyRequests)
				return
			}
			w.Header().Set("Content-Type", "application/json")
			_, _ = w.Write([]byte(`{"ok":true,"messages":[{"ts":"1.0","user":"U1","text":"hi"}]}`))
		})
	})
	s, buf := serverWith(t, srv, "U1")
	got := runLines(t, s, buf, `{"kind":"cmd","id":1,"cmd":"history","args":{"team_id":"T1","channel_id":"C1","limit":50}}`)
	if ok, _ := got[1]["ok"].(bool); !ok {
		t.Fatalf("read failed: %+v", got[1])
	}
	if hits < 2 {
		t.Errorf("read was not retried after the 429 (hits %d)", hits)
	}
	if len(sessionStates(buf)) != 0 {
		t.Error("a rate limit marked the session")
	}
}

// A rate-limited write is never retried: a retried write posts twice, and the
// user sees the code and the wait, not a duplicate message.
func TestRateLimitedWriteIsNotRetried(t *testing.T) {
	var posts int32
	srv := muxServer(t, func(mux *http.ServeMux) {
		mux.HandleFunc("/api/chat.postMessage", func(w http.ResponseWriter, r *http.Request) {
			atomic.AddInt32(&posts, 1)
			w.Header().Set("Retry-After", "7")
			w.WriteHeader(http.StatusTooManyRequests)
		})
	})
	s, buf := serverWith(t, srv, "U1")
	got := runLines(t, s, buf, `{"kind":"cmd","id":1,"cmd":"send","args":{"team_id":"T1","channel_id":"C1","text":"hello","client_id":"cid-1"}}`)
	if codeOf(got[1]) != "ratelimited" {
		t.Errorf("code = %q", codeOf(got[1]))
	}
	if n := atomic.LoadInt32(&posts); n != 1 {
		t.Errorf("post attempts = %d, want 1", n)
	}
	if len(sessionStates(buf)) != 0 {
		t.Error("a rate limit marked the session")
	}
}

// invalid_auth arriving mid-session means the session really is gone: the reply
// says session_expired and the workspace is marked expired once.
func TestInvalidAuthMidSessionMarksTheSessionExpired(t *testing.T) {
	srv := muxServer(t, func(mux *http.ServeMux) {
		mux.HandleFunc("/api/conversations.history", func(w http.ResponseWriter, r *http.Request) {
			w.Header().Set("Content-Type", "application/json")
			_, _ = w.Write([]byte(`{"ok":false,"error":"invalid_auth"}`))
		})
	})
	s, buf := serverWith(t, srv, "U1")
	got := runLines(t, s, buf,
		`{"kind":"cmd","id":1,"cmd":"history","args":{"team_id":"T1","channel_id":"C1"}}`,
		`{"kind":"cmd","id":2,"cmd":"history","args":{"team_id":"T1","channel_id":"C1"}}`,
	)
	if codeOf(got[1]) != "session_expired" || codeOf(got[2]) != "session_expired" {
		t.Errorf("codes = %q %q", codeOf(got[1]), codeOf(got[2]))
	}
	states := sessionStates(buf)
	if len(states) != 1 || states[0] != "expired" {
		t.Errorf("session events = %v, want exactly one expired", states)
	}
}

// A channel that disappeared is that channel's problem, not the session's.
func TestChannelNotFoundDoesNotTouchTheSession(t *testing.T) {
	srv := muxServer(t, func(mux *http.ServeMux) {
		mux.HandleFunc("/api/conversations.history", func(w http.ResponseWriter, r *http.Request) {
			w.Header().Set("Content-Type", "application/json")
			_, _ = w.Write([]byte(`{"ok":false,"error":"channel_not_found"}`))
		})
	})
	s, buf := serverWith(t, srv, "U1")
	got := runLines(t, s, buf, `{"kind":"cmd","id":1,"cmd":"history","args":{"team_id":"T1","channel_id":"CGONE"}}`)
	if codeOf(got[1]) != "channel_not_found" {
		t.Errorf("code = %q", codeOf(got[1]))
	}
	if len(sessionStates(buf)) != 0 {
		t.Error("a missing channel marked the session")
	}
}

// Not being in a channel is also not the session's problem, and the write is not
// retried.
func TestNotInChannelIsReportedAsItself(t *testing.T) {
	var posts int32
	srv := muxServer(t, func(mux *http.ServeMux) {
		mux.HandleFunc("/api/chat.postMessage", func(w http.ResponseWriter, r *http.Request) {
			atomic.AddInt32(&posts, 1)
			w.Header().Set("Content-Type", "application/json")
			_, _ = w.Write([]byte(`{"ok":false,"error":"not_in_channel"}`))
		})
	})
	s, buf := serverWith(t, srv, "U1")
	got := runLines(t, s, buf, `{"kind":"cmd","id":1,"cmd":"send","args":{"team_id":"T1","channel_id":"C9","text":"hi"}}`)
	if codeOf(got[1]) != "not_in_channel" {
		t.Errorf("code = %q", codeOf(got[1]))
	}
	if n := atomic.LoadInt32(&posts); n != 1 {
		t.Errorf("post attempts = %d", n)
	}
	if len(sessionStates(buf)) != 0 {
		t.Error("not_in_channel marked the session")
	}
}

// A socket that closes cleanly with a close code is not the same as a dropped
// link and not the same as a dead session: Slack is telling us something, so the
// sidecar asks auth.test before it decides. A live session reconnects; the user
// sees "reconnecting", not a sign-in screen.
func TestCleanSocketCloseReconnectsWithoutExpiring(t *testing.T) {
	f := newFakeSlack(t)
	up := websocket.Upgrader{CheckOrigin: func(*http.Request) bool { return true }}
	srv := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		conn, err := up.Upgrade(w, r, nil)
		if err != nil {
			return
		}
		// a clean close with a code, which is what Slack sends when it is
		// shutting a socket down on purpose
		_ = conn.WriteControl(websocket.CloseMessage,
			websocket.FormatCloseMessage(websocket.CloseNormalClosure, "bye"),
			time.Now().Add(time.Second))
		_ = conn.Close()
	}))
	defer srv.Close()

	oldBase, oldBackoff := wsBaseNow(), backoffBaseNow()
	setWSBase("ws" + strings.TrimPrefix(srv.URL, "http"))
	setBackoffBase(50 * time.Millisecond)
	defer func() { setWSBase(oldBase); setBackoffBase(oldBackoff) }()

	buf := newSafeBuf()
	m := managerWith(f, buf)
	m.sessions["T1"].rec.Token = "xoxc-t"
	m.sessions["T1"].rec.Cookie = "d=c"

	if err := m.startSocket("T1"); err != nil {
		t.Fatalf("startSocket: %v", err)
	}
	// A reconnect loop outlives the test unless it is closed: it reads the
	// package's socket base at dial time, so it would go on dialling whatever the
	// next test points that at, which is how TestNoDialAfterDisconnect once saw
	// dials it never asked for.
	t.Cleanup(m.closeAll)
	waitForEvent(t, buf, "reconnecting", 6*time.Second)
	for _, st := range sessionStates(buf) {
		if st == "expired" {
			t.Fatal("a clean close was treated as an expired session")
		}
	}
	if l := m.get("T1"); l.state == "expired" {
		t.Fatalf("state = %q", l.state)
	}
}

// managerWithURL is managerWith pointed at any server, for tests that build their
// own fake instead of using the shared one.
func managerWithURL(t *testing.T, base, userID string) *manager {
	t.Helper()
	m := newManager(newConn(newSafeBuf()))
	m.sessions["T1"] = &live{
		rec:   session{TeamID: "T1", Token: "xoxc-t", Cookie: "d=c", UserID: userID},
		api:   newAPI(base+"/api", "xoxc-t", "d=c"),
		cache: newCache(),
		pages: newPageCache(),
		state: "live",
	}
	return m
}
