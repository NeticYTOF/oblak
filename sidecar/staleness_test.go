//go:build manager

package main

import (
	"fmt"
	"net/http"
	"sync/atomic"
	"testing"
	"time"
)

// A message arriving must drop that channel's cached page. Serving a page that is
// wrong for 45 seconds is a message the user does not see until they switch away
// and back.
func TestAnArrivingMessageDropsTheCachedPage(t *testing.T) {
	var hits int32
	srv := muxServer(t, func(mux *http.ServeMux) {
		mux.HandleFunc("/api/conversations.history", func(w http.ResponseWriter, r *http.Request) {
			atomic.AddInt32(&hits, 1)
			w.Header().Set("Content-Type", "application/json")
			_, _ = w.Write([]byte(`{"ok":true,"messages":[{"ts":"1.0","user":"U2","text":"hello"}]}`))
		})
	})
	m := managerWithURL(t, srv.URL, "U1")

	if _, err := m.history("T1", "C1", "", 50, "", ""); err != nil {
		t.Fatalf("history: %v", err)
	}
	if _, err := m.history("T1", "C1", "", 50, "", ""); err != nil {
		t.Fatalf("history again: %v", err)
	}
	if n := atomic.LoadInt32(&hits); n != 1 {
		t.Fatalf("the cached page was not served (%d requests)", n)
	}

	// a message arrives on the socket
	m.dispatch("T1", frame{Type: "message", raw: []byte(`{"type":"message","channel":"C1","ts":"2.0","user":"U2","text":"newer"}`)})

	if _, err := m.history("T1", "C1", "", 50, "", ""); err != nil {
		t.Fatalf("history after the frame: %v", err)
	}
	if n := atomic.LoadInt32(&hits); n != 2 {
		t.Fatalf("the stale page was served after a message arrived (%d requests)", n)
	}

	// and an edit does the same
	m.dispatch("T1", frame{Type: "message", raw: []byte(`{"type":"message","subtype":"message_changed","channel":"C1","ts":"2.0"}`)})
	if _, err := m.history("T1", "C1", "", 50, "", ""); err != nil {
		t.Fatalf("history after an edit: %v", err)
	}
	if n := atomic.LoadInt32(&hits); n != 3 {
		t.Fatalf("the page survived an edit (%d requests)", n)
	}
}

// A channel nobody is looking at should not be dropped for nothing: the cache is
// still there for a channel with no traffic.
func TestUntouchedChannelKeepsItsPage(t *testing.T) {
	var hits int32
	srv := muxServer(t, func(mux *http.ServeMux) {
		mux.HandleFunc("/api/conversations.history", func(w http.ResponseWriter, r *http.Request) {
			atomic.AddInt32(&hits, 1)
			w.Header().Set("Content-Type", "application/json")
			_, _ = w.Write([]byte(`{"ok":true,"messages":[{"ts":"1.0","user":"U2","text":"hello"}]}`))
		})
	})
	m := managerWithURL(t, srv.URL, "U1")

	if _, err := m.history("T1", "C9", "", 50, "", ""); err != nil {
		t.Fatalf("history: %v", err)
	}
	m.dispatch("T1", frame{Type: "message", raw: []byte(fmt.Sprintf(`{"type":"message","channel":"C1","ts":"2.0","user":"U2","text":"%d"}`, time.Now().UnixNano()))})
	if _, err := m.history("T1", "C9", "", 50, "", ""); err != nil {
		t.Fatalf("history: %v", err)
	}
	if n := atomic.LoadInt32(&hits); n != 1 {
		t.Fatalf("an unrelated channel's page was dropped (%d requests)", n)
	}
}
