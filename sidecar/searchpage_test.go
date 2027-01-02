//go:build manager

package main

import (
	"net/http"
	"strings"
	"testing"
)

// A page number is not a cursor: past the cap the answer is a sentence the UI can
// show, not Slack's own refusal.
func TestADeepSearchPageIsRefusedHere(t *testing.T) {
	srv := muxServer(t, func(mux *http.ServeMux) {
		mux.HandleFunc("/api/search.messages", func(w http.ResponseWriter, r *http.Request) {
			t.Error("asked Slack for a page past the cap")
			w.Header().Set("Content-Type", "application/json")
			_, _ = w.Write([]byte(`{"ok":true,"messages":{"total":0,"matches":[]}}`))
		})
	})
	m := managerWithURL(t, srv.URL, "U1")

	if _, err := m.search("T1", "hello", 20, maxSearchPage+1, "score"); err == nil {
		t.Fatal("a page past the cap was accepted")
	} else if !strings.Contains(err.Error(), "capped") {
		t.Errorf("err = %v", err)
	}
}
