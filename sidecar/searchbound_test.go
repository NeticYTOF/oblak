//go:build manager

package main

import (
	"net/http"
	"testing"
)

// A response that ignores count must not decide how much this process holds.
func TestSearchKeepsItsOwnBound(t *testing.T) {
	body := `{"ok":true,"messages":{"total":9,"matches":[`
	for i := 0; i < 5; i++ {
		if i > 0 {
			body += ","
		}
		body += `{"text":"m` + string(rune('0'+i)) + `","channel":{"id":"C1","name":"general"},"ts":"1.` + string(rune('0'+i)) + `"}`
	}
	body += `]}}`

	srv := muxServer(t, func(mux *http.ServeMux) {
		mux.HandleFunc("/api/search.messages", func(w http.ResponseWriter, r *http.Request) {
			w.Header().Set("Content-Type", "application/json")
			_, _ = w.Write([]byte(body))
		})
	})
	m := managerWithURL(t, srv.URL, "U1")

	got, err := m.search("T1", "hello", 2, 1, "score")
	if err != nil {
		t.Fatalf("search: %v", err)
	}
	rows, _ := got["results"].([]map[string]interface{})
	if len(rows) != 2 {
		t.Errorf("matches = %d, want 2", len(rows))
	}
	if got["total"] != 9 {
		t.Errorf("total = %v, want 9", got["total"])
	}
}
