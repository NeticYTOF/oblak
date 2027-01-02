//go:build manager

package main

import (
	"net/http"
	"sync/atomic"
	"testing"
)

// The presence command and the sidebar share one cache, so a UI that draws a DM
// list and then asks for presence does not pay for the same people twice.
func TestPresenceCommandSharesTheCache(t *testing.T) {
	var hits int32
	srv := muxServer(t, func(mux *http.ServeMux) {
		mux.HandleFunc("/api/users.getPresence", func(w http.ResponseWriter, r *http.Request) {
			atomic.AddInt32(&hits, 1)
			w.Header().Set("Content-Type", "application/json")
			_, _ = w.Write([]byte(`{"ok":true,"presence":"active"}`))
		})
	})
	m := managerWithURL(t, srv.URL, "U9")

	first, err := m.presence("T1", []string{"U1", "U2"})
	if err != nil {
		t.Fatalf("presence: %v", err)
	}
	one := atomic.LoadInt32(&hits)
	if one != 2 {
		t.Fatalf("first call asked %d times, want 2", one)
	}
	if got := first["presence"].(map[string]string); got["U1"] != "active" {
		t.Errorf("presence = %+v", got)
	}

	if _, err := m.presence("T1", []string{"U1", "U2"}); err != nil {
		t.Fatalf("presence again: %v", err)
	}
	if two := atomic.LoadInt32(&hits); two != one {
		t.Errorf("the second call asked again: %d then %d", one, two)
	}
}

// An emoji table that is being refreshed must not block a second reader: the
// lock covers the cache, not the request.
func TestEmojiCachedAndRefreshable(t *testing.T) {
	var hits int32
	srv := muxServer(t, func(mux *http.ServeMux) {
		mux.HandleFunc("/api/emoji.list", func(w http.ResponseWriter, r *http.Request) {
			atomic.AddInt32(&hits, 1)
			w.Header().Set("Content-Type", "application/json")
			_, _ = w.Write([]byte(`{"ok":true,"emoji":{"shipit":"https://x/shipit.png"}}`))
		})
	})
	m := managerWithURL(t, srv.URL, "U9")

	first, err := m.emoji("T1", false)
	if err != nil {
		t.Fatalf("emoji: %v", err)
	}
	if atomic.LoadInt32(&hits) != 1 {
		t.Fatalf("hits = %d", hits)
	}
	if _, ok := first["emoji"].(map[string]string)["shipit"]; !ok {
		t.Errorf("table = %+v", first["emoji"])
	}
	if _, err := m.emoji("T1", false); err != nil {
		t.Fatalf("emoji again: %v", err)
	}
	if n := atomic.LoadInt32(&hits); n != 1 {
		t.Errorf("the cached table was not used (%d requests)", n)
	}
	if _, err := m.emoji("T1", true); err != nil {
		t.Fatalf("emoji refresh: %v", err)
	}
	if n := atomic.LoadInt32(&hits); n != 2 {
		t.Errorf("refresh did not refetch (%d requests)", n)
	}
}
