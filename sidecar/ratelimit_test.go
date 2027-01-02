//go:build manager

package main

import (
	"context"
	"net/http"
	"net/http/httptest"
	"testing"
	"time"
)

// TestHistoryWaitsOutOneRateLimit proves a read survives a 429 instead of
// surfacing it to the UI as an error the user cannot act on.
func TestHistoryWaitsOutOneRateLimit(t *testing.T) {
	calls := 0
	srv := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		calls++
		if calls == 1 {
			w.Header().Set("Retry-After", "1")
			w.WriteHeader(http.StatusTooManyRequests)
			return
		}
		w.Header().Set("Content-Type", "application/json")
		_, _ = w.Write([]byte(`{"ok":true,"has_more":false,"messages":[{"ts":"1.0","user":"U1","text":"after the wait"}]}`))
	}))
	defer srv.Close()

	a := newAPI(srv.URL+"/api", "t", "d=c")
	start := time.Now()
	page, err := a.history(context.Background(), "C1", "", 0, "", "")
	if err != nil {
		t.Fatalf("history: %v", err)
	}
	if calls != 2 {
		t.Fatalf("calls = %d, want 2", calls)
	}
	if time.Since(start) < 900*time.Millisecond {
		t.Errorf("it did not actually wait: %v", time.Since(start))
	}
	if len(page.Messages) != 1 || page.Messages[0].Text != "after the wait" {
		t.Fatalf("page = %+v", page)
	}
}

func TestRetryAfterParsing(t *testing.T) {
	err := error(nil)
	if got := retryAfterSeconds(context.DeadlineExceeded); got != 5 {
		t.Errorf("default = %d", got)
	}
	_ = err
}
