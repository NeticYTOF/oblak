//go:build manager

package main

// A workspace at the size one actually reaches: two hundred channels, fifty messages each,
// and one channel with five hundred messages behind ten pages. The fixture-sized tests cannot
// show work that grows with the workspace, because there n is one page. This one does not
// assert on the machine's speed - the bounds are generous and they are there to catch a change
// of shape (a full scan per call, a cache that stopped caching), not a slow afternoon.

import (
	"fmt"
	"net/http"
	"net/http/httptest"
	"strings"
	"testing"
	"time"
)

func scaleSlack(t *testing.T, channels, per, deep int) (*httptest.Server, *int) {
	t.Helper()
	requests := 0
	mux := http.NewServeMux()
	mux.HandleFunc("/api/conversations.history", func(w http.ResponseWriter, r *http.Request) {
		requests++
		_ = r.ParseForm()
		limit := per
		if v := r.Form.Get("limit"); v != "" {
			fmt.Sscanf(v, "%d", &limit)
		}
		if limit <= 0 || limit > per {
			limit = per
		}
		// The deep channel is served page by page, oldest last, cursor "p<offset>".
		depth := per
		if r.Form.Get("channel") == "CDEEP" {
			depth = deep
		}
		offset := 0
		if c := r.Form.Get("cursor"); strings.HasPrefix(c, "p") {
			fmt.Sscanf(c, "p%d", &offset)
		}
		if offset < 0 {
			offset = 0
		}
		if offset > depth {
			offset = depth
		}
		end := offset + limit
		if end > depth {
			end = depth
		}
		msgs := make([]string, 0, end-offset)
		for i := offset; i < end; i++ {
			msgs = append(msgs, fmt.Sprintf(`{"ts":"%d.000100","user":"U1","text":"message %d of %s"}`, depth-i, i, r.Form.Get("channel")))
		}
		more := end < depth
		next := ""
		if more {
			next = fmt.Sprintf("p%d", end)
		}
		w.Header().Set("Content-Type", "application/json")
		fmt.Fprintf(w, `{"ok":true,"has_more":%v,"response_metadata":{"next_cursor":%q},"messages":[%s]}`, more, next, strings.Join(msgs, ","))
	})
	srv := httptest.NewServer(mux)
	t.Cleanup(srv.Close)
	return srv, &requests
}

func TestScaleTwoHundredChannelsAndTenThousandMessages(t *testing.T) {
	const channels, per = 200, 50
	srv, requests := scaleSlack(t, channels, per, 500)
	m := managerWithURL(t, srv.URL, "U1")

	start := time.Now()
	total := 0
	for i := 0; i < channels; i++ {
		out, err := m.history("T1", fmt.Sprintf("C%d", i), "", historyDefault, "", "")
		if err != nil {
			t.Fatalf("channel C%d: %v", i, err)
		}
		total += len(out.Messages)
	}
	cold := time.Since(start)
	if want := channels * per; total != want {
		t.Fatalf("messages = %d, want %d", total, want)
	}
	if cold > 5*time.Second {
		t.Fatalf("two hundred cold pages took %v", cold)
	}
	if *requests != channels {
		t.Fatalf("cold pass made %d requests, want %d - one per channel", *requests, channels)
	}

	// Switching back to the channel just read is a cache hit: no request, and the same
	// messages. (C7 would not be - two hundred channels is more than the cache holds, which
	// is the next assertion, and the first run of this test asserted on C7 and failed for
	// exactly that reason.)
	start = time.Now()
	before := *requests
	out, err := m.history("T1", "C199", "", historyDefault, "", "")
	if err != nil {
		t.Fatal(err)
	}
	if *requests != before {
		t.Fatalf("a repeat call made %d more requests", *requests-before)
	}
	if len(out.Messages) != per {
		t.Fatalf("cached page has %d messages, want %d", len(out.Messages), per)
	}
	if d := time.Since(start); d > 50*time.Millisecond {
		t.Fatalf("a cached page took %v", d)
	}

	// Two hundred channels touched, and the cache is still the size it is allowed to be.
	l := m.get("T1")
	if l == nil || l.pages == nil {
		t.Fatal("no page cache")
	}
	if n := l.pages.len(); n > maxCachedChannels {
		t.Fatalf("page cache holds %d pages, cap is %d", n, maxCachedChannels)
	}
}

func TestScalePagingThroughADeepChannel(t *testing.T) {
	const deep = 500
	srv, requests := scaleSlack(t, 1, 50, deep)
	m := managerWithURL(t, srv.URL, "U1")

	seen := map[string]bool{}
	cursor := ""
	pages := 0
	for {
		out, err := m.history("T1", "CDEEP", cursor, historyDefault, "", "")
		if err != nil {
			t.Fatalf("page %d: %v", pages, err)
		}
		pages++
		for _, msg := range out.Messages {
			if seen[msg.TS] {
				t.Fatalf("ts %s arrived twice", msg.TS)
			}
			seen[msg.TS] = true
		}
		if out.ReachedStart {
			break
		}
		cursor = out.NextCursor
		if cursor == "" {
			t.Fatal("no cursor and not the start: the walk would stop early")
		}
		if pages > 20 {
			t.Fatal("walk did not end")
		}
	}
	if len(seen) != deep {
		t.Fatalf("walked %d messages, want %d", len(seen), deep)
	}
	if pages != 10 {
		t.Fatalf("pages = %d, want 10", pages)
	}
	if *requests != 10 {
		t.Fatalf("requests = %d, want 10 - a page walk must not refetch", *requests)
	}
}
