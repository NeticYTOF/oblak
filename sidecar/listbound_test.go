//go:build manager

package main

import (
	"net/http"
	"testing"
)

// A list response that ignores the limit must not decide how much one reply
// carries. history, search and files keep that bound; these two now do as well.
func TestPeopleAndMembersKeepTheirOwnBound(t *testing.T) {
	srv := muxServer(t, func(mux *http.ServeMux) {
		mux.HandleFunc("/api/users.list", func(w http.ResponseWriter, r *http.Request) {
			w.Header().Set("Content-Type", "application/json")
			_, _ = w.Write([]byte(`{"ok":true,"members":[
				{"id":"U1","name":"a"},{"id":"U2","name":"b"},{"id":"U3","name":"c"}]}`))
		})
		mux.HandleFunc("/api/conversations.members", func(w http.ResponseWriter, r *http.Request) {
			w.Header().Set("Content-Type", "application/json")
			_, _ = w.Write([]byte(`{"ok":true,"members":["U1","U2","U3"]}`))
		})
	})
	m := managerWithURL(t, srv.URL, "U1")

	people, err := m.directory("T1", "", 2, "")
	if err != nil {
		t.Fatalf("directory: %v", err)
	}
	if rows, _ := people["people"].([]map[string]interface{}); len(rows) != 2 {
		t.Errorf("people = %d, want 2", len(rows))
	}

	mem, err := m.members("T1", "C1", "", 1)
	if err != nil {
		t.Fatalf("members: %v", err)
	}
	if ids, _ := mem["members"].([]string); len(ids) != 1 {
		t.Errorf("members = %d, want 1", len(ids))
	}
}
