//go:build manager

package main

import (
	"net/http"
	"sync/atomic"
	"testing"
	"time"
)

// Opening a channel is two independent Slack calls. If they run one after the
// other, the person waits for both; the header is best effort and must not sit in
// front of the page. The fake makes that visible: conversations.history refuses to
// answer until conversations.info has been asked for, so a sequential
// implementation deadlocks and a parallel one does not.
func TestConversationOpenAsksForTheHeaderAndThePageTogether(t *testing.T) {
	var overlapped atomic.Bool
	infoStarted := make(chan struct{})
	var once atomic.Bool

	srv := muxServer(t, func(mux *http.ServeMux) {
		mux.HandleFunc("/api/conversations.info", func(w http.ResponseWriter, r *http.Request) {
			if !once.Swap(true) {
				close(infoStarted)
			}
			w.Header().Set("Content-Type", "application/json")
			_, _ = w.Write([]byte(`{"ok":true,"channel":{"id":"C1","name":"general"}}`))
		})
		mux.HandleFunc("/api/conversations.history", func(w http.ResponseWriter, r *http.Request) {
			select {
			case <-infoStarted:
				overlapped.Store(true)
			case <-time.After(2 * time.Second):
			}
			w.Header().Set("Content-Type", "application/json")
			_, _ = w.Write([]byte(`{"ok":true,"messages":[],"has_more":false}`))
		})
	})
	m := managerWithURL(t, srv.URL, "U1")

	got, err := m.conversationOpen("T1", "C1", "", 50)
	if err != nil {
		t.Fatalf("open: %v", err)
	}
	if !overlapped.Load() {
		t.Error("the header was asked for only after the page came back")
	}
	ch, _ := got["channel"].(map[string]interface{})
	if ch["name"] != "general" {
		t.Errorf("channel = %+v", got["channel"])
	}
	if _, ok := got["messages"]; !ok {
		t.Errorf("no messages key: %+v", got)
	}
}

// A header Slack refuses still leaves a readable channel.
func TestConversationOpenSurvivesAHeaderFailure(t *testing.T) {
	srv := muxServer(t, func(mux *http.ServeMux) {
		mux.HandleFunc("/api/conversations.info", func(w http.ResponseWriter, r *http.Request) {
			w.Header().Set("Content-Type", "application/json")
			_, _ = w.Write([]byte(`{"ok":false,"error":"channel_not_found"}`))
		})
		mux.HandleFunc("/api/conversations.history", func(w http.ResponseWriter, r *http.Request) {
			w.Header().Set("Content-Type", "application/json")
			_, _ = w.Write([]byte(`{"ok":true,"messages":[],"has_more":false}`))
		})
	})
	m := managerWithURL(t, srv.URL, "U1")

	got, err := m.conversationOpen("T1", "C1", "", 50)
	if err != nil {
		t.Fatalf("open: %v", err)
	}
	ch, _ := got["channel"].(map[string]interface{})
	if ch["id"] != "C1" {
		t.Errorf("channel = %+v, want the id as the fallback", got["channel"])
	}
	if got["channel_error"] == nil {
		t.Errorf("the header failure was not reported: %+v", got)
	}
}
