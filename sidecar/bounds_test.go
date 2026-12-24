package main

import (
	"fmt"
	"net/http"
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
