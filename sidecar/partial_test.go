//go:build manager

package main

// A screen built from many single-message reads must say when it could not read them
// all. A rate limit and a deleted message used to look the same: a shorter list with no
// word about why. See docs/audits.md 30.

import (
	"bytes"
	"context"
	"net/http"
	"net/http/httptest"
	"strings"
	"testing"
)

// aSlackThatFailsOneReply answers saved.list with two items, refuses the second reply with
// the status and body it is given, and answers the first with a message.
func aSlackThatFailsOneReply(t *testing.T, status int, retryAfter, body string) *httptest.Server {
	t.Helper()
	srv := httptest.NewServer(http.HandlerFunc(func(rw http.ResponseWriter, r *http.Request) {
		_ = r.ParseForm()
		method := strings.TrimPrefix(r.URL.Path, "/api/")
		rw.Header().Set("Content-Type", "application/json")
		switch {
		case method == "saved.list":
			_, _ = rw.Write([]byte(`{"ok":true,"saved_items":[
				{"item_type":"message","item_id":"C1","ts":"1.1"},
				{"item_type":"message","item_id":"C1","ts":"2.2"}]}`))
		case method == "conversations.replies" && r.PostForm.Get("ts") == "2.2":
			if retryAfter != "" {
				rw.Header().Set("Retry-After", retryAfter)
			}
			rw.WriteHeader(status)
			_, _ = rw.Write([]byte(body))
		case method == "conversations.replies":
			_, _ = rw.Write([]byte(`{"ok":true,"messages":[{"ts":"1.1","text":"one","user":"U1"}]}`))
		default:
			_, _ = rw.Write([]byte(`{"ok":true}`))
		}
	}))
	t.Cleanup(srv.Close)
	return srv
}

func TestASavedListSaysWhenItCouldNotReadOne(t *testing.T) {
	srv := aSlackThatFailsOneReply(t, http.StatusTooManyRequests, "1", `{"ok":false,"error":"ratelimited"}`)
	var buf bytes.Buffer
	w := aWorkspaceFor(srv.URL)
	w.out = newConn(&buf) // no queue: what is said is in the buffer when the command returns

	got, err := w.saved(context.Background(), args{})
	if err != nil {
		t.Fatalf("saved: %v", err)
	}
	m, ok := got.(obj)
	if !ok {
		t.Fatalf("saved answered with %T", got)
	}
	found, _ := m["found"].([]wireMessage)
	if len(found) != 1 || found[0].TS != "1.1" {
		t.Fatalf("the list came back as %+v, wanted the one message that could be read", m["found"])
	}
	said := buf.String()
	if !strings.Contains(said, "could not be read") || !strings.Contains(said, "rate limiting") {
		t.Fatalf("nothing was said about the message that could not be read:\n%s", said)
	}
	if !strings.Contains(said, "1 of the 2") {
		t.Fatalf("the count is not in what was said:\n%s", said)
	}
}

func TestASavedListSaysNothingWhenAMessageIsSimplyGone(t *testing.T) {
	srv := aSlackThatFailsOneReply(t, http.StatusOK, "", `{"ok":false,"error":"message_not_found"}`)
	var buf bytes.Buffer
	w := aWorkspaceFor(srv.URL)
	w.out = newConn(&buf)

	if _, err := w.saved(context.Background(), args{}); err != nil {
		t.Fatalf("saved: %v", err)
	}
	if said := buf.String(); strings.Contains(said, "could not be read") {
		t.Fatalf("a gone message was reported as a fault:\n%s", said)
	}
}
