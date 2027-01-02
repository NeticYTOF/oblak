//go:build manager

package main

// conversations.replies takes a thread's root ts. Given a reply's own ts Slack answers with
// the root, and the old one() dropped the message and called it gone - which is how a saved
// reply or an activity row could vanish. See docs/audits.md 22.

import (
	"context"
	"net/http"
	"net/http/httptest"
	"strings"
	"sync"
	"testing"
)

// aSlackThatAnswersRepliesWithTheRoot answers conversations.replies with the thread root no
// matter which ts is asked for, and answers history with the message that was asked for.
func aSlackThatAnswersRepliesWithTheRoot(t *testing.T, inHistory bool) (*httptest.Server, func() []posted) {
	t.Helper()
	var mu sync.Mutex
	var all []posted
	srv := httptest.NewServer(http.HandlerFunc(func(rw http.ResponseWriter, r *http.Request) {
		_ = r.ParseForm()
		method := strings.TrimPrefix(r.URL.Path, "/api/")
		mu.Lock()
		all = append(all, posted{method: method, form: r.PostForm})
		mu.Unlock()
		rw.Header().Set("Content-Type", "application/json")
		switch method {
		case "conversations.replies":
			_, _ = rw.Write([]byte(`{"ok":true,"messages":[{"ts":"1.000000","text":"the root","user":"U1"}]}`))
		case "conversations.history":
			if inHistory {
				_, _ = rw.Write([]byte(`{"ok":true,"messages":[{"ts":"1.000200","text":"the reply","user":"U2"}]}`))
				return
			}
			_, _ = rw.Write([]byte(`{"ok":true,"messages":[]}`))
		default:
			_, _ = rw.Write([]byte(`{"ok":true}`))
		}
	}))
	t.Cleanup(srv.Close)
	return srv, func() []posted {
		mu.Lock()
		defer mu.Unlock()
		return append([]posted(nil), all...)
	}
}

func TestAReplyIsFoundInHistoryWhenTheThreadAnswerIsTheRoot(t *testing.T) {
	srv, seen := aSlackThatAnswersRepliesWithTheRoot(t, true)
	w := aWorkspaceFor(srv.URL)

	got, err := w.one(context.Background(), "C1", "1.000200")
	if err != nil {
		t.Fatalf("one: %v", err)
	}
	if got.TS != "1.000200" || got.Text != "the reply" {
		t.Fatalf("one answered %+v, wanted the reply that was asked for", got)
	}
	calls := seen()
	if len(calls) != 2 || calls[0].method != "conversations.replies" || calls[1].method != "conversations.history" {
		t.Fatalf("the calls were %+v, wanted replies then history", calls)
	}
	if calls[1].form.Get("oldest") != "1.000200" || calls[1].form.Get("latest") != "1.000200" || calls[1].form.Get("inclusive") != "true" {
		t.Errorf("history was asked %+v, wanted that one second inclusive", calls[1].form)
	}
}

func TestAMessageInNeitherPlaceIsStillSaidToBeGone(t *testing.T) {
	srv, _ := aSlackThatAnswersRepliesWithTheRoot(t, false)
	w := aWorkspaceFor(srv.URL)

	if _, err := w.one(context.Background(), "C1", "1.000200"); err == nil || !said(err, "message_not_found") {
		t.Fatalf("a message in neither place came back as %v", err)
	}
}
