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
	// C2 is kept now. Its `is_channel` was the string "yes", which used to cost the
	// whole conversation; the sidebar is the first screen the client draws, and a
	// channel missing from it reads as a workspace that does not have that channel.
	// It keeps its id and name and reads as not-a-channel, which is all "yes" can
	// honestly mean for a flag this code cannot parse.
	if !names["C2"] {
		t.Errorf("the odd channel was dropped: %+v", names)
	}
}
