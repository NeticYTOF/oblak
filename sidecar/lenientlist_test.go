//go:build manager

package main

import (
	"net/http"
	"testing"
)

// The same rule everywhere a list comes back: one bad element costs itself.
func TestOneBadSearchMatchDoesNotLoseTheResults(t *testing.T) {
	srv := muxServer(t, func(mux *http.ServeMux) {
		mux.HandleFunc("/api/search.messages", func(w http.ResponseWriter, r *http.Request) {
			w.Header().Set("Content-Type", "application/json")
			_, _ = w.Write([]byte(`{"ok":true,"messages":{"total":3,"matches":[
				{"text":"good","channel":{"id":"C1"},"ts":"1.0"},
				{"text":"bad","channel":{"id":"C2"},"ts":{"nested":"object"}},
				{"text":"also good","channel":{"id":"C3"},"ts":"3.0"}
			]}}`))
		})
	})
	m := managerWithURL(t, srv.URL, "U1")

	got, err := m.search("T1", "anything", 20, 1, "score")
	if err != nil {
		t.Fatalf("search: %v", err)
	}
	rows, _ := got["results"].([]map[string]interface{})
	if len(rows) != 2 {
		t.Fatalf("results = %d, want the two that parse", len(rows))
	}
	if rows[0]["text"] != "good" || rows[1]["text"] != "also good" {
		t.Errorf("results = %+v", rows)
	}
}
