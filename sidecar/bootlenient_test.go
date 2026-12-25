package main

import (
	"net/http"
	"testing"
)

// One odd conversation must not blank the sidebar.
func TestOneOddChannelDoesNotLoseTheSidebar(t *testing.T) {
	srv := muxServer(t, func(mux *http.ServeMux) {
		mux.HandleFunc("/api/client.userBoot", func(w http.ResponseWriter, r *http.Request) {
			w.Header().Set("Content-Type", "application/json")
			_, _ = w.Write([]byte(`{"ok":true,"channels":[
				{"id":"C1","name":"general","is_channel":true},
				{"id":"C2","name":"odd","is_channel":"yes"},
				{"id":"C3","name":"random","is_channel":true}
			],"ims":[{"id":"D1","is_im":true,"user":"U9"}]}`))
		})
		mux.HandleFunc("/api/client.counts", func(w http.ResponseWriter, r *http.Request) {
			w.Header().Set("Content-Type", "application/json")
			_, _ = w.Write([]byte(`{"ok":true,"channels":[],"ims":[],"mpims":[]}`))
		})
		mux.HandleFunc("/api/users.channelSections.list", func(w http.ResponseWriter, r *http.Request) {
			w.Header().Set("Content-Type", "application/json")
			_, _ = w.Write([]byte(`{"ok":false,"error":"unknown_method"}`))
		})
	})
	m := managerWithURL(t, srv.URL, "U1")

	got, err := m.sidebar("T1")
	if err != nil {
		t.Fatalf("sidebar: %v", err)
	}
	names := map[string]bool{}
	for _, r := range got.Channels {
		names[r.ID] = true
	}
	if !names["C1"] || !names["C3"] || !names["D1"] {
		t.Errorf("sidebar lost good conversations: %+v", names)
	}
	if names["C2"] {
		t.Errorf("the odd channel was kept: %+v", names)
	}
}
