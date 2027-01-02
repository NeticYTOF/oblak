//go:build manager

package main

import (
	"net/http"
	"sync/atomic"
	"testing"
)

// The dot must not move back on the next redraw. A presence that arrived on the
// socket is the newest thing this session knows, and the sidebar answers from the
// presence cache.
func TestAPresenceFrameUpdatesTheCache(t *testing.T) {
	var hits int32
	srv := muxServer(t, func(mux *http.ServeMux) {
		mux.HandleFunc("/api/users.getPresence", func(w http.ResponseWriter, r *http.Request) {
			atomic.AddInt32(&hits, 1)
			w.Header().Set("Content-Type", "application/json")
			_, _ = w.Write([]byte(`{"ok":true,"presence":"away"}`))
		})
	})
	m := managerWithURL(t, srv.URL, "U1")
	l := m.get("T1")
	l.setPresence("U2", "away")

	m.dispatch("T1", frame{Type: "presence_change", raw: []byte(`{"type":"presence_change","user":"U2","presence":"active"}`)})

	got := l.presenceOf([]string{"U2"})
	if got["U2"] != "active" {
		t.Errorf("presence = %q, want the value from the frame", got["U2"])
	}
	if n := atomic.LoadInt32(&hits); n != 0 {
		t.Errorf("asked Slack %d times for a presence the socket already gave", n)
	}
}
