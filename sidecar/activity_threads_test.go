//go:build manager

package main

import (
	"fmt"
	"net/http"
	"sync"
	"testing"
)

// slackLog wraps the fake so a test can say exactly which methods were asked.
type slackLog struct {
	mu    sync.Mutex
	paths []string
}

func logRequests(f *fakeSlack) *slackLog {
	l := &slackLog{}
	next := f.srv.Config.Handler
	f.srv.Config.Handler = http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		l.mu.Lock()
		l.paths = append(l.paths, r.URL.Path)
		l.mu.Unlock()
		next.ServeHTTP(w, r)
	})
	return l
}

// take returns what was asked since the last take.
func (l *slackLog) take() []string {
	l.mu.Lock()
	defer l.mu.Unlock()
	out := l.paths
	l.paths = nil
	return out
}

// threadRow is the activity row for one followed thread.
func threadRow(t *testing.T, m *manager, channel, root string) map[string]interface{} {
	t.Helper()
	got, err := m.activity("T1")
	if err != nil {
		t.Fatalf("activity: %v", err)
	}
	for _, r := range got["threads"].([]map[string]interface{}) {
		if r["channel_id"] == channel && r["root_ts"] == root {
			return r
		}
	}
	t.Fatalf("no row for %s %s in %+v", channel, root, got["threads"])
	return nil
}

func followed(t *testing.T, m *manager, channel, root string) {
	t.Helper()
	if err := m.followThread("T1", channel, root, true); err != nil {
		t.Fatalf("follow: %v", err)
	}
}

// The row's last_ts is the newest reply dispatched, whoever wrote it, and
// survives the activity call clearing the unread hints.
func TestActivityThreadCarriesTheNewestReply(t *testing.T) {
	m := managerWithUser(newFakeSlack(t), newSafeBuf(), "U1")
	followed(t, m, "C1", "20.0")
	if got := threadRow(t, m, "C1", "20.0")["last_ts"]; got != "" {
		t.Errorf("last_ts before any reply = %v, want empty", got)
	}

	steps := []struct{ ts, user, root, want string }{
		{"20.2", "U2", "20.0", "20.2"},
		{"20.1", "U2", "20.0", "20.2"}, // late frame, does not go backwards
		{"20.3", "U1", "20.0", "20.3"}, // your own reply is still the last one
		{"20.8", "U2", "", "20.3"},     // the channel, not the thread
		{"20.9", "U2", "19.0", "20.3"}, // another thread
	}
	for _, s := range steps {
		dispatchMsg(m, "C1", s.ts, s.user, "hi", s.root)
		if got := threadRow(t, m, "C1", "20.0")["last_ts"]; got != s.want {
			t.Errorf("after %+v last_ts = %v", s, got)
		}
	}
}

// A reply that arrived before you followed the thread was still seen.
func TestActivityThreadKnowsRepliesFromBeforeTheFollow(t *testing.T) {
	m := managerWithUser(newFakeSlack(t), newSafeBuf(), "U1")
	dispatchMsg(m, "C1", "20.2", "U2", "hi", "20.0")
	followed(t, m, "C1", "20.0")
	if got := threadRow(t, m, "C1", "20.0")["last_ts"]; got != "20.2" {
		t.Errorf("last_ts = %v, want 20.2", got)
	}
}

// channel_name comes from the boot data the sidebar fetched. Activity itself
// asks for the counts and nothing else, names or no names.
func TestActivityThreadNamesTheChannelOnceBootIsLoaded(t *testing.T) {
	f := newFakeSlack(t)
	log := logRequests(f)
	m := managerWithUser(f, newSafeBuf(), "U1")
	for _, ch := range []string{"C1", "D1", "C404"} {
		followed(t, m, ch, "20.0")
	}

	check := func(want map[string]string) {
		t.Helper()
		for ch, name := range want {
			log.take()
			if got := threadRow(t, m, ch, "20.0")["channel_name"]; got != name {
				t.Errorf("channel_name of %s = %v, want %q", ch, got, name)
			}
			if p := log.take(); len(p) != 1 || p[0] != "/api/client.counts" {
				t.Errorf("activity asked for %v", p)
			}
		}
	}
	check(map[string]string{"C1": "", "D1": "", "C404": ""})
	if _, err := m.sidebar("T1"); err != nil {
		t.Fatalf("sidebar: %v", err)
	}
	check(map[string]string{"C1": "general", "D1": "alice", "C404": ""})
}

// The thread table is bounded, and what makes room is a thread nobody follows.
func TestThreadTimesAreBoundedAndKeepFollowedThreads(t *testing.T) {
	n := newNotifier()
	n.follow(threadKey("C1", "1.0"), true)
	n.sawReply("C1", "1.0", "1.1")
	for i := 0; i < maxThreadTimes*2; i++ {
		n.sawReply("C2", fmt.Sprintf("%06d.0", i), fmt.Sprintf("%06d.1", i))
	}
	if len(n.lastReply) > maxThreadTimes {
		t.Errorf("thread table grew to %d", len(n.lastReply))
	}
	if got := n.lastReply[threadKey("C1", "1.0")]; got != "1.1" {
		t.Errorf("the followed thread was evicted (last_ts %q)", got)
	}
	newest := fmt.Sprintf("%06d", maxThreadTimes*2-1)
	if got := n.lastReply[threadKey("C2", newest+".0")]; got != newest+".1" {
		t.Errorf("the newest thread was evicted (last_ts %q)", got)
	}
}
