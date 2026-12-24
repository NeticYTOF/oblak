package main

import (
	"fmt"
	"net/http"
	"net/http/httptest"
	"runtime"
	"strings"
	"sync/atomic"
	"testing"
)

// The pitch is that oblak stays small. These tests hold the bounds that make it
// small, against a fake workspace built to be big: 500 channels in the sidebar, a
// 1,000 message page, 50 members, a long thread.
//
// They assert what is measurable without a profiler: what the cache holds, how
// many requests a screen costs, allocations per row, and heap after a GC. A
// number that cannot be measured honestly is not asserted.

// bigWorkspace answers like a workspace with 500 channels and a 1,000 message page.
func bigWorkspace(t *testing.T, historyHits, countsHits *int32) *http.ServeMux {
	t.Helper()
	mux := http.NewServeMux()

	mux.HandleFunc("/api/client.userBoot", func(w http.ResponseWriter, r *http.Request) {
		var b strings.Builder
		b.WriteString(`{"ok":true,"channels":[`)
		for i := 0; i < 500; i++ {
			if i > 0 {
				b.WriteString(",")
			}
			fmt.Fprintf(&b, `{"id":"C%03d","name":"channel-%03d","is_channel":true,"is_member":true}`, i, i)
		}
		b.WriteString(`],"ims":[]}`)
		w.Header().Set("Content-Type", "application/json")
		_, _ = w.Write([]byte(b.String()))
	})

	mux.HandleFunc("/api/client.counts", func(w http.ResponseWriter, r *http.Request) {
		atomic.AddInt32(countsHits, 1)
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

	mux.HandleFunc("/api/conversations.history", func(w http.ResponseWriter, r *http.Request) {
		atomic.AddInt32(historyHits, 1)
		var b strings.Builder
		b.WriteString(`{"ok":true,"has_more":true,"messages":[`)
		for i := 1000; i > 0; i-- {
			if i < 1000 {
				b.WriteString(",")
			}
			fmt.Fprintf(&b, `{"ts":"%d.000001","user":"U%d","text":"message number %d with some words in it"}`, i, i%50, i)
		}
		b.WriteString(`]}`)
		w.Header().Set("Content-Type", "application/json")
		_, _ = w.Write([]byte(b.String()))
	})

	mux.HandleFunc("/api/conversations.replies", func(w http.ResponseWriter, r *http.Request) {
		var b strings.Builder
		b.WriteString(`{"ok":true,"messages":[`)
		for i := 0; i < 50; i++ {
			if i > 0 {
				b.WriteString(",")
			}
			fmt.Fprintf(&b, `{"ts":"%d.000001","user":"U%d","text":"reply %d"}`, i+1, i%50, i)
		}
		b.WriteString(`]}`)
		w.Header().Set("Content-Type", "application/json")
		_, _ = w.Write([]byte(b.String()))
	})

	mux.HandleFunc("/api/conversations.members", func(w http.ResponseWriter, r *http.Request) {
		var b strings.Builder
		b.WriteString(`{"ok":true,"members":[`)
		for i := 0; i < 50; i++ {
			if i > 0 {
				b.WriteString(",")
			}
			fmt.Fprintf(&b, `"U%d"`, i)
		}
		b.WriteString(`],"response_metadata":{"next_cursor":""}}`)
		w.Header().Set("Content-Type", "application/json")
		_, _ = w.Write([]byte(b.String()))
	})

	return mux
}

// A 500 channel sidebar is one request pair, and it does not walk history.
func TestSidebarIsOneRoundTripAndNeverWalksHistory(t *testing.T) {
	var historyHits, countsHits int32
	srv := muxServer(t, func(mux *http.ServeMux) {
		inner := bigWorkspace(t, &historyHits, &countsHits)
		mux.Handle("/", inner)
	})
	m := managerWithURL(t, srv.URL, "U1")

	got, err := m.sidebar("T1")
	if err != nil {
		t.Fatalf("sidebar: %v", err)
	}
	if len(got.Channels) != 500 {
		t.Fatalf("channels = %d", len(got.Channels))
	}
	if n := atomic.LoadInt32(&historyHits); n != 0 {
		t.Errorf("the sidebar walked history %d times", n)
	}
	if n := atomic.LoadInt32(&countsHits); n != 1 {
		t.Errorf("counts requests = %d, want 1", n)
	}
}

// A 1,000 message page is clamped to the bound, not held whole.
func TestHistoryPageIsClampedAndCachedBounded(t *testing.T) {
	var historyHits, countsHits int32
	srv := muxServer(t, func(mux *http.ServeMux) {
		mux.Handle("/", bigWorkspace(t, &historyHits, &countsHits))
	})
	m := managerWithURL(t, srv.URL, "U1")

	page, err := m.history("T1", "C000", "", 1000, "", "")
	if err != nil {
		t.Fatalf("history: %v", err)
	}
	if len(page.Messages) > historyMax {
		t.Fatalf("kept %d messages, cap is %d", len(page.Messages), historyMax)
	}

	l := m.get("T1")
	if n := l.pages.count(); n != 1 {
		t.Errorf("page cache entries = %d, want 1", n)
	}

	// switching through twenty channels must not grow the page cache past its cap
	for i := 0; i < 20; i++ {
		if _, err := m.history("T1", fmt.Sprintf("C%03d", i), "", 200, "", ""); err != nil {
			t.Fatalf("history %d: %v", i, err)
		}
	}
	if n := l.pages.count(); n > maxCachedChannels {
		t.Errorf("page cache grew to %d, cap is %d", n, maxCachedChannels)
	}
	occ := l.cache.occupancy()
	if chans := occ["channels"].(int); chans > maxCachedChannels {
		t.Errorf("message cache holds %d channels, cap is %d", chans, maxCachedChannels)
	}
	if msgs := occ["messages"].(int); msgs > maxCachedChannels*maxMessagesPerCache {
		t.Errorf("message cache holds %d messages, cap is %d", msgs, maxCachedChannels*maxMessagesPerCache)
	}
}

// A long thread comes back whole and in order, and converting a row does not
// allocate a copy per field per row.
func TestThreadOfFiftyAndRowAllocationBudget(t *testing.T) {
	var historyHits, countsHits int32
	srv := muxServer(t, func(mux *http.ServeMux) {
		mux.Handle("/", bigWorkspace(t, &historyHits, &countsHits))
	})
	m := managerWithURL(t, srv.URL, "U1")

	thr, err := m.thread("T1", "C1", "1.0", "", 50)
	if err != nil {
		t.Fatalf("thread: %v", err)
	}
	if len(thr.Replies) != 50 {
		t.Fatalf("replies = %d", len(thr.Replies))
	}
	for i := 1; i < len(thr.Replies); i++ {
		if thr.Replies[i-1].TS > thr.Replies[i].TS {
			t.Fatalf("replies out of order at %d", i)
		}
	}

	// one message in, one wireMessage out: the budget is a handful of small
	// allocations, not a copy of the message per field
	msg := slackMessage{TS: "1.0", User: "U1", Text: "hello there", ThreadTS: "1.0", ReplyCount: 2}
	allocs := testing.AllocsPerRun(200, func() { _ = toWireMessage(msg) })
	if allocs > 4 {
		t.Errorf("toWireMessage allocates %.1f times per row, budget is 4", allocs)
	}
}

// Heap after a GC stays near the caps: loading twenty channels and dropping them
// must not leave the sidecar holding the workspace.
func TestHeapStaysNearTheCaps(t *testing.T) {
	var historyHits, countsHits int32
	srv := muxServer(t, func(mux *http.ServeMux) {
		mux.Handle("/", bigWorkspace(t, &historyHits, &countsHits))
	})
	m := managerWithURL(t, srv.URL, "U1")

	baseline := heapAfterGC()
	for i := 0; i < 20; i++ {
		if _, err := m.history("T1", fmt.Sprintf("C%03d", i), "", 200, "", ""); err != nil {
			t.Fatalf("history %d: %v", i, err)
		}
	}
	after := heapAfterGC()
	// four channels of 200 messages, plus the parsing garbage that a GC should
	// have taken: 16 MiB is a generous ceiling that still catches a cache which
	// never shrinks.
	if grew := int64(after) - int64(baseline); grew > 16<<20 {
		t.Errorf("heap grew %d MiB over twenty channels, ceiling is 16 MiB", grew>>20)
	}
}

func heapAfterGC() uint64 {
	runtime.GC()
	runtime.GC()
	var st runtime.MemStats
	runtime.ReadMemStats(&st)
	return st.HeapAlloc
}

// dmWorkspace is a workspace of n DMs (D000 with U000, and so on), one channel
// and one group DM. presence answers users.getPresence.
func dmWorkspace(t *testing.T, n int, presence http.HandlerFunc) *httptest.Server {
	t.Helper()
	return muxServer(t, func(mux *http.ServeMux) {
		mux.HandleFunc("/api/client.userBoot", func(w http.ResponseWriter, r *http.Request) {
			ims := make([]string, n)
			for i := range ims {
				ims[i] = fmt.Sprintf(`{"id":"D%03d","is_im":true,"user":"U%03d"}`, i, i)
			}
			writeJSON(w, `{"ok":true,"channels":[
				{"id":"C1","name":"general","is_channel":true},
				{"id":"G1","name":"mpdm-me--a--b-1","is_mpim":true,"members":["U1","UA","UB"]},
				{"id":"G2","name":"mpdm-me--c--d-1","is_mpim":true}
			],"ims":[`+strings.Join(ims, ",")+`]}`)
		})
		mux.HandleFunc("/api/client.counts", func(w http.ResponseWriter, r *http.Request) {
			writeJSON(w, `{"ok":true}`)
		})
		mux.HandleFunc("/api/users.list", func(w http.ResponseWriter, r *http.Request) {
			writeJSON(w, `{"ok":true,"members":[]}`)
		})
		mux.HandleFunc("/api/users.channelSections.list", func(w http.ResponseWriter, r *http.Request) {
			writeJSON(w, `{"ok":false,"error":"unknown_method"}`)
		})
		mux.HandleFunc("/api/users.getPresence", presence)
	})
}

// sidebarPresence runs the sidebar command and returns presence by channel id.
func sidebarPresence(t *testing.T, srv *httptest.Server) map[string]string {
	t.Helper()
	s, buf := serverWith(t, srv, "U1")
	got := runLines(t, s, buf, `{"kind":"cmd","id":1,"cmd":"sidebar","args":{"team_id":"T1"}}`)
	data, ok := got[1]["data"].(map[string]interface{})
	if !ok {
		t.Fatalf("sidebar reply = %+v", got[1])
	}
	out := map[string]string{}
	for _, row := range data["channels"].([]interface{}) {
		c := row.(map[string]interface{})
		out[c["id"].(string)] = c["presence"].(string)
	}
	return out
}

// DM rows carry the person's presence. A group is active when anyone else in it
// is; a group Slack sent no members for, and a channel, stay unknown.
func TestSidebarFillsDMPresence(t *testing.T) {
	srv := dmWorkspace(t, 2, func(w http.ResponseWriter, r *http.Request) {
		_ = r.ParseForm()
		switch r.Form.Get("user") {
		case "U000", "UB":
			writeJSON(w, `{"ok":true,"presence":"active"}`)
		case "U1":
			t.Error("asked for our own presence to fill a group row")
			writeJSON(w, `{"ok":true,"presence":"active"}`)
		default:
			writeJSON(w, `{"ok":true,"presence":"away"}`)
		}
	})
	got := sidebarPresence(t, srv)
	want := map[string]string{"D000": "active", "D001": "away", "G1": "active", "G2": "unknown", "C1": "unknown"}
	for id, p := range want {
		if got[id] != p {
			t.Errorf("%s presence = %q, want %q", id, got[id], p)
		}
	}
}

// Sixty DMs cost fifty requests, and the rows past the cap say unknown.
func TestSidebarPresenceIsCappedAtFifty(t *testing.T) {
	var hits int32
	srv := dmWorkspace(t, 60, func(w http.ResponseWriter, r *http.Request) {
		atomic.AddInt32(&hits, 1)
		writeJSON(w, `{"ok":true,"presence":"active"}`)
	})
	got := sidebarPresence(t, srv)
	if n := atomic.LoadInt32(&hits); n != 50 {
		t.Errorf("presence requests = %d, want 50", n)
	}
	for i := 0; i < 60; i++ {
		want := "active"
		if i >= 50 {
			want = "unknown"
		}
		if id := fmt.Sprintf("D%03d", i); got[id] != want {
			t.Errorf("%s presence = %q, want %q", id, got[id], want)
		}
	}
}

// Presence is decoration: with the endpoint refusing, every row is still there.
func TestSidebarSurvivesAPresenceFailure(t *testing.T) {
	var hits int32
	srv := dmWorkspace(t, 3, func(w http.ResponseWriter, r *http.Request) {
		atomic.AddInt32(&hits, 1)
		writeJSON(w, `{"ok":false,"error":"missing_scope"}`)
	})
	got := sidebarPresence(t, srv)
	if atomic.LoadInt32(&hits) == 0 {
		t.Error("presence was never asked for")
	}
	if len(got) != 6 {
		t.Fatalf("rows = %+v", got)
	}
	for id, p := range got {
		if p != "unknown" {
			t.Errorf("%s presence = %q, want unknown", id, p)
		}
	}
}

// Once Slack says slow down, the rest of the batch is dropped, not sent.
func TestSidebarPresenceStopsOnARateLimit(t *testing.T) {
	var hits int32
	srv := dmWorkspace(t, 50, func(w http.ResponseWriter, r *http.Request) {
		atomic.AddInt32(&hits, 1)
		w.Header().Set("Retry-After", "30")
		w.WriteHeader(http.StatusTooManyRequests)
	})
	got := sidebarPresence(t, srv)
	if n := atomic.LoadInt32(&hits); n < 1 || n > presenceWorkers {
		t.Errorf("presence requests after a 429 = %d, want 1 to %d", n, presenceWorkers)
	}
	if got["D000"] != "unknown" {
		t.Errorf("D000 presence = %q", got["D000"])
	}
}
