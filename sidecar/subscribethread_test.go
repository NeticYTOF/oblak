//go:build manager

package main

import (
	"net/http"
	"testing"
)

// protocol.md calls this subscribe_thread and ui-spec.md uses that name, so a UI
// written from the spec must not get unknown_cmd. The coverage page says the
// sidecar answers to both names; this is one of the pairs it meant.
func TestSubscribeThreadAnswersToBothNames(t *testing.T) {
	srv := muxServer(t, func(mux *http.ServeMux) {
		mux.HandleFunc("/api/subscriptions.thread.add", func(w http.ResponseWriter, r *http.Request) {
			w.Header().Set("Content-Type", "application/json")
			_, _ = w.Write([]byte(`{"ok":true}`))
		})
		mux.HandleFunc("/api/subscriptions.thread.remove", func(w http.ResponseWriter, r *http.Request) {
			w.Header().Set("Content-Type", "application/json")
			_, _ = w.Write([]byte(`{"ok":true}`))
		})
	})
	s, buf := serverWith(t, srv, "U1")

	replies := runLines(t, s, buf,
		`{"kind":"cmd","id":1,"cmd":"subscribe_thread","args":{"team_id":"T1","channel_id":"C1","root_ts":"5.0"}}`,
		`{"kind":"cmd","id":2,"cmd":"follow_thread","args":{"team_id":"T1","channel_id":"C1","root_ts":"5.0","on":false}}`,
	)
	for id, want := range map[uint64]bool{1: true, 2: true} {
		got, ok := replies[id]
		if !ok {
			t.Fatalf("no reply for %d", id)
		}
		if ok, _ := got["ok"].(bool); ok != want {
			t.Errorf("reply %d = %+v", id, got)
		}
	}
}
