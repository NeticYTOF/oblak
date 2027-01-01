package main

import (
	"net/http"
	"testing"
)

// An unread channel with no messages must be reported, not silently left out.
func TestMarkAllReadReportsAnEmptyChannel(t *testing.T) {
	srv := muxServer(t, func(mux *http.ServeMux) {
		mux.HandleFunc("/api/client.counts", func(w http.ResponseWriter, r *http.Request) {
			w.Header().Set("Content-Type", "application/json")
			_, _ = w.Write([]byte(`{"ok":true,"channels":[{"id":"C1","has_unreads":true,"mention_count":0}],"ims":[],"mpims":[]}`))
		})
		mux.HandleFunc("/api/conversations.history", func(w http.ResponseWriter, r *http.Request) {
			w.Header().Set("Content-Type", "application/json")
			_, _ = w.Write([]byte(`{"ok":true,"messages":[],"has_more":false}`))
		})
		mux.HandleFunc("/api/conversations.mark", func(w http.ResponseWriter, r *http.Request) {
			t.Error("marked a channel with no messages in it")
			w.Header().Set("Content-Type", "application/json")
			_, _ = w.Write([]byte(`{"ok":true}`))
		})
	})
	m := managerWithURL(t, srv.URL, "U1")

	got, err := m.markAllRead("T1")
	if err != nil {
		t.Fatalf("mark all read: %v", err)
	}
	failed, _ := got["failed"].([]map[string]interface{})
	if len(failed) != 1 {
		t.Fatalf("failed = %+v, want the empty channel reported", got)
	}
	if failed[0]["channel_id"] != "C1" {
		t.Errorf("failed = %+v", failed)
	}
	if failed[0]["error"] != "no messages to mark" {
		t.Errorf("error = %v", failed[0]["error"])
	}
}
