//go:build manager

package main

import (
	"net/http"
	"testing"
)

// One odd message must not blank the channel.
func TestOneOddMessageDoesNotLoseThePage(t *testing.T) {
	srv := muxServer(t, func(mux *http.ServeMux) {
		mux.HandleFunc("/api/conversations.history", func(w http.ResponseWriter, r *http.Request) {
			w.Header().Set("Content-Type", "application/json")
			_, _ = w.Write([]byte(`{"ok":true,"has_more":false,"messages":[
				{"type":"message","ts":"2.0","user":"U1","text":"good one"},
				{"type":"message","ts":"1.0","user":"U2","text":"odd one","reply_count":"three"},
				{"type":"message","ts":"0.5","user":"U3","text":"good two"}
			]}`))
		})
	})
	m := managerWithURL(t, srv.URL, "U1")

	page, err := m.history("T1", "C1", "", 50, "", "")
	if err != nil {
		t.Fatalf("history: %v", err)
	}
	// All three, not two. The odd message used to be dropped for its one bad field,
	// which is a message missing from the channel; now it keeps the fields it has.
	if len(page.Messages) != 3 {
		t.Fatalf("messages = %d, want all three", len(page.Messages))
	}
	// history answers oldest first, so the order is the channel's
	if page.Messages[0].Text != "good two" || page.Messages[1].Text != "odd one" ||
		page.Messages[2].Text != "good one" {
		t.Errorf("messages = %+v", page.Messages)
	}
	if page.Messages[1].TS != "1.0" || page.Messages[1].ReplyCount != 0 {
		t.Errorf("the odd message lost the fields it had: %+v", page.Messages[1])
	}
}

// A body that is not a list of messages at all is still an error, not an empty page.
func TestABrokenMessageListIsStillAnError(t *testing.T) {
	srv := muxServer(t, func(mux *http.ServeMux) {
		mux.HandleFunc("/api/conversations.history", func(w http.ResponseWriter, r *http.Request) {
			w.Header().Set("Content-Type", "application/json")
			_, _ = w.Write([]byte(`{"ok":true,"has_more":false,"messages":"nope"}`))
		})
	})
	m := managerWithURL(t, srv.URL, "U1")

	if _, err := m.history("T1", "C1", "", 50, "", ""); err == nil {
		t.Fatal("a body that is not a message list was accepted")
	}
}
