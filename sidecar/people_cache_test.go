//go:build manager

package main

import (
	"net/http"
	"sync/atomic"
	"testing"
	"time"
)

// users.info is a read, so it waits out one rate limit like history does. A
// profile card that fails because Slack asked for a second is a bug, not a limit.
func TestPersonWaitsOutARateLimit(t *testing.T) {
	var hits int32
	srv := muxServer(t, func(mux *http.ServeMux) {
		mux.HandleFunc("/api/users.info", func(w http.ResponseWriter, r *http.Request) {
			if atomic.AddInt32(&hits, 1) == 1 {
				w.Header().Set("Retry-After", "0")
				w.WriteHeader(http.StatusTooManyRequests)
				return
			}
			w.Header().Set("Content-Type", "application/json")
			_, _ = w.Write([]byte(`{"ok":true,"user":{"id":"U1","name":"aarav","real_name":"Aarav Singh","profile":{"display_name":"aarav"}}}`))
		})
	})
	m := managerWithURL(t, srv.URL, "U9")

	start := time.Now()
	got, err := m.person("T1", "U1")
	if err != nil {
		t.Fatalf("person: %v", err)
	}
	if got["id"] != "U1" || got["display_name"] != "aarav" {
		t.Errorf("got = %+v", got)
	}
	if atomic.LoadInt32(&hits) < 2 {
		t.Errorf("the read was not retried (%d hits)", hits)
	}
	// Retry-After: 0 means Slack is ready now; waiting a guessed five seconds is
	// five seconds the UI spends looking stuck.
	if d := time.Since(start); d > 2*time.Second {
		t.Errorf("a zero retry-after waited %v", d)
	}
}
