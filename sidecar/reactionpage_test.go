package main

import (
	"fmt"
	"net/http"
	"sync/atomic"
	"testing"
	"time"
)

// A page Slack made before a reaction of our own, answered after the UI was told of it, took
// the count back by one, and was kept in memory to do it again. It is asked for once more.

func pageWithCount(count int) string {
	return fmt.Sprintf(`{"ok":true,"has_more":false,"messages":[{"ts":"5.0","user":"U2","text":"green",`+
		`"reactions":[{"name":"tada","count":%d,"users":["U2","U3"]}]}]}`, count)
}

func countOn(t *testing.T, rows []wireMessage) int {
	t.Helper()
	if len(rows) != 1 || len(rows[0].Reactions) != 1 {
		t.Fatalf("rows = %+v, want one message with one reaction", rows)
	}
	return rows[0].Reactions[0].Count
}

func TestAPageFromBeforeOurReactionIsAskedForAgain(t *testing.T) {
	for _, tc := range []struct {
		name string
		rows func(m *manager) ([]wireMessage, error)
	}{
		{"history", func(m *manager) ([]wireMessage, error) {
			got, err := m.history("T1", "C1", "", 50, "", "")
			return got.Messages, err
		}},
		{"open", func(m *manager) ([]wireMessage, error) {
			got, err := m.conversationOpen("T1", "C1", "", 50)
			rows, _ := got["messages"].([]wireMessage)
			return rows, err
		}},
		{"thread", func(m *manager) ([]wireMessage, error) {
			got, err := m.thread("T1", "C1", "5.0", "", 50)
			return got.Replies, err
		}},
	} {
		var m *manager
		var asked atomic.Int32
		page := func(w http.ResponseWriter, r *http.Request) {
			if asked.Add(1) > 1 {
				writeJSON(w, pageWithCount(901))
				return
			}
			// the reaction is made while this page is on its way, and is not on it.
			if err := m.react("T1", "C1", "5.0", "tada", false); err != nil {
				t.Errorf("%s: react: %v", tc.name, err)
			}
			writeJSON(w, pageWithCount(900))
		}
		srv := muxServer(t, func(mux *http.ServeMux) {
			mux.HandleFunc("/api/conversations.history", page)
			mux.HandleFunc("/api/conversations.replies", page)
			mux.HandleFunc("/api/reactions.add", func(w http.ResponseWriter, r *http.Request) {
				writeJSON(w, `{"ok":true}`)
			})
		})
		m = managerWithURL(t, srv.URL, "U1")
		rows, err := tc.rows(m)
		if err != nil {
			t.Fatalf("%s: %v", tc.name, err)
		}
		if n := countOn(t, rows); n != 901 {
			t.Errorf("%s: count = %d, want 901", tc.name, n)
		}
		if n := asked.Load(); n != 2 {
			t.Errorf("%s: slack was asked %d times, want 2", tc.name, n)
		}
		if tc.name == "thread" {
			continue
		}
		// what is kept in memory is the second page.
		if rows, err = tc.rows(m); err != nil {
			t.Fatalf("%s from memory: %v", tc.name, err)
		}
		if n := countOn(t, rows); n != 901 {
			t.Errorf("%s from memory: count = %d, want 901", tc.name, n)
		}
		if n := asked.Load(); n != 2 {
			t.Errorf("%s from memory: slack was asked %d times, want 2", tc.name, n)
		}
	}
}

// The page is in and waits for the header, and the reaction is made then.
func TestAPageThatWaitedForItsHeaderHasOurReaction(t *testing.T) {
	var m *manager
	var asked atomic.Int32
	srv := muxServer(t, func(mux *http.ServeMux) {
		mux.HandleFunc("/api/conversations.history", func(w http.ResponseWriter, r *http.Request) {
			if asked.Add(1) > 1 {
				writeJSON(w, pageWithCount(901))
				return
			}
			writeJSON(w, pageWithCount(900))
		})
		mux.HandleFunc("/api/conversations.info", func(w http.ResponseWriter, r *http.Request) {
			// a page that was kept is a page that has been read.
			until := time.Now().Add(5 * time.Second)
			for m.get("T1").pages.count() == 0 && time.Now().Before(until) {
				time.Sleep(time.Millisecond)
			}
			if err := m.react("T1", "C1", "5.0", "tada", false); err != nil {
				t.Errorf("react: %v", err)
			}
			writeJSON(w, `{"ok":false,"error":"channel_not_found"}`)
		})
		mux.HandleFunc("/api/reactions.add", func(w http.ResponseWriter, r *http.Request) {
			writeJSON(w, `{"ok":true}`)
		})
	})
	m = managerWithURL(t, srv.URL, "U1")
	got, err := m.conversationOpen("T1", "C1", "", 50)
	if err != nil {
		t.Fatalf("open: %v", err)
	}
	rows, _ := got["messages"].([]wireMessage)
	if n := countOn(t, rows); n != 901 {
		t.Errorf("count = %d, want 901", n)
	}
	if n := asked.Load(); n != 2 {
		t.Errorf("slack was asked %d times, want 2", n)
	}
}

// Slack's echo counts when it is ours, because it can be the first or the only word of it.
// Somebody else's does not count, so it does not cost an older page or a thread a request. The
// page kept here has no such message on it, so it is dropped for either (review-log 719).
func TestOnlyOurOwnEchoCounts(t *testing.T) {
	f := newFakeSlack(t)
	m := managerWithUser(f, newSafeBuf(), "U1")
	pages := m.get("T1").pages
	for _, tc := range []struct {
		user string
		want int
	}{{"U2", 0}, {"U1", 1}} {
		pages.put("C1", cachedPage{})
		raw := []byte(`{"type":"reaction_added","user":"` + tc.user + `","reaction":"tada",` +
			`"item":{"type":"message","channel":"C1","ts":"5.0"}}`)
		if !m.dispatchSafe("T1", frame{Type: "reaction_added", raw: raw}) {
			t.Fatal("dispatchSafe failed")
		}
		if n := pages.reactions(); n != tc.want {
			t.Errorf("after %s: %d reactions of our own, want %d", tc.user, n, tc.want)
		}
		if n := pages.count(); n != 0 {
			t.Errorf("after %s: %d pages kept, want 0", tc.user, n)
		}
	}
}
