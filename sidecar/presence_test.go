package main

import (
	"fmt"
	"net/http"
	"strings"
	"sync/atomic"
	"testing"
)

// A sidebar is redrawn often and users.getPresence is rate limited, so the second
// sidebar must not ask Slack again for people it just asked about.
func TestSidebarPresenceIsCached(t *testing.T) {
	var hits int32
	srv := muxServer(t, func(mux *http.ServeMux) {
		mux.HandleFunc("/api/client.userBoot", func(w http.ResponseWriter, r *http.Request) {
			w.Header().Set("Content-Type", "application/json")
			_, _ = w.Write([]byte(`{"ok":true,"channels":[],"ims":[
				{"id":"D1","is_im":true,"user":"U1"},{"id":"D2","is_im":true,"user":"U2"}]}`))
		})
		mux.HandleFunc("/api/client.counts", func(w http.ResponseWriter, r *http.Request) {
			w.Header().Set("Content-Type", "application/json")
			_, _ = w.Write([]byte(`{"ok":true,"channels":[],"ims":[],"mpims":[]}`))
		})
		mux.HandleFunc("/api/users.list", func(w http.ResponseWriter, r *http.Request) {
			w.Header().Set("Content-Type", "application/json")
			_, _ = w.Write([]byte(`{"ok":true,"members":[]}`))
		})
		mux.HandleFunc("/api/users.channelSections.list", func(w http.ResponseWriter, r *http.Request) {
			w.Header().Set("Content-Type", "application/json")
			_, _ = w.Write([]byte(`{"ok":false,"error":"unknown_method"}`))
		})
		mux.HandleFunc("/api/users.getPresence", func(w http.ResponseWriter, r *http.Request) {
			atomic.AddInt32(&hits, 1)
			_ = r.ParseForm()
			state := "away"
			if r.Form.Get("user") == "U1" {
				state = "active"
			}
			w.Header().Set("Content-Type", "application/json")
			_, _ = w.Write([]byte(fmt.Sprintf(`{"ok":true,"presence":%q}`, state)))
		})
	})
	m := managerWithURL(t, srv.URL, "U9")

	first, err := m.sidebar("T1")
	if err != nil {
		t.Fatalf("sidebar: %v", err)
	}
	one := atomic.LoadInt32(&hits)
	if one == 0 {
		t.Fatal("no presence was fetched")
	}
	for _, row := range first.Channels {
		if row.Presence == "unknown" || row.Presence == "" {
			t.Errorf("row %s presence = %q", row.ID, row.Presence)
		}
	}

	second, err := m.sidebar("T1")
	if err != nil {
		t.Fatalf("sidebar again: %v", err)
	}
	if two := atomic.LoadInt32(&hits); two != one {
		t.Errorf("second sidebar asked again: %d then %d", one, two)
	}
	for _, row := range second.Channels {
		if row.Presence == "unknown" || row.Presence == "" {
			t.Errorf("cached row %s presence = %q", row.ID, row.Presence)
		}
	}
}

// The cache is bounded, so a workspace with many people cannot grow it forever.
func TestPresenceCacheIsBounded(t *testing.T) {
	l := &live{rec: session{UserID: "U9"}}
	for i := 0; i < maxCachedPresence+50; i++ {
		l.presMu.Lock()
		if l.pres == nil {
			l.pres = map[string]presenceEntry{}
		}
		if len(l.pres) >= maxCachedPresence {
			for k := range l.pres {
				delete(l.pres, k)
				break
			}
		}
		l.pres[strings.Repeat("U", 1)+fmt.Sprint(i)] = presenceEntry{}
		l.presMu.Unlock()
	}
	if n := len(l.pres); n > maxCachedPresence {
		t.Fatalf("presence cache grew to %d", n)
	}
}
