//go:build manager

package main

import (
	"errors"
	"net/http"
	"testing"
)

// Reading one channel must clear its badge. mark_all_read did; mark_read did not,
// so the sidebar kept the unread dot until something else refreshed the counts.
func TestMarkingOneChannelReadClearsItsBadge(t *testing.T) {
	srv := muxServer(t, func(mux *http.ServeMux) {
		mux.HandleFunc("/api/conversations.mark", func(w http.ResponseWriter, r *http.Request) {
			w.Header().Set("Content-Type", "application/json")
			_, _ = w.Write([]byte(`{"ok":true}`))
		})
	})
	m := managerWithURL(t, srv.URL, "U1")
	l := m.get("T1")
	l.cache.putCounts(counts{Channels: []countItem{
		{ID: "C1", HasUnreads: true, MentionCount: 2},
		{ID: "C2", HasUnreads: true},
	}})
	if !l.cache.unreadFor("C1").HasUnreads {
		t.Fatal("the fixture did not start with an unread channel")
	}

	if err := m.markRead("T1", "C1", "10.5"); err != nil {
		t.Fatalf("mark read: %v", err)
	}
	if l.cache.unreadFor("C1").HasUnreads {
		t.Error("the channel was marked read and its badge stayed on")
	}
	if l.cache.unreadFor("C1").MentionCount != 0 {
		t.Errorf("mention count = %d, want 0", l.cache.unreadFor("C1").MentionCount)
	}
	if !l.cache.unreadFor("C2").HasUnreads {
		t.Error("another channel's badge was cleared too")
	}
}

// A mark with no ts is a caller mistake, not something Slack should be asked
// about: it used to reach conversations.mark, come back refused, and show up in
// the UI as a Slack error.
func TestMarkingReadNeedsAChannelAndATs(t *testing.T) {
	f := newFakeSlack(t)
	buf := newSafeBuf()
	m := managerWithUser(f, buf, "U1")

	if err := m.markRead("T1", "", "10.5"); !errors.Is(err, errBadArgs) {
		t.Errorf("no channel err = %v", err)
	}
	if err := m.markRead("T1", "C1", ""); !errors.Is(err, errBadArgs) {
		t.Errorf("no ts err = %v", err)
	}
	if f.posted["marked"] != "" {
		t.Error("a bad mark still reached Slack")
	}
}
