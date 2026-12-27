package main

import (
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"net"
	"net/http"
	"net/http/httptest"
	"strings"
	"syscall"
	"testing"
)

func TestCallSendsTokenAndCookie(t *testing.T) {
	var gotToken, gotCookie, gotMethod string
	srv := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		_ = r.ParseForm()
		gotToken = r.Form.Get("token")
		gotCookie = r.Header.Get("Cookie")
		gotMethod = r.URL.Path
		w.Header().Set("Content-Type", "application/json")
		_, _ = w.Write([]byte(`{"ok":true}`))
	}))
	defer srv.Close()

	a := newAPI(srv.URL+"/api", "xoxc-test", "d=xoxd-test")
	if err := a.call(context.Background(), "auth.test", nil, nil); err != nil {
		t.Fatalf("call failed: %v", err)
	}
	if gotToken != "xoxc-test" {
		t.Errorf("token = %q", gotToken)
	}
	if gotCookie != "d=xoxd-test" {
		t.Errorf("cookie = %q", gotCookie)
	}
	if gotMethod != "/api/auth.test" {
		t.Errorf("path = %q", gotMethod)
	}
}

func TestCallMapsDeadSession(t *testing.T) {
	srv := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		w.Header().Set("Content-Type", "application/json")
		_, _ = w.Write([]byte(`{"ok":false,"error":"invalid_auth"}`))
	}))
	defer srv.Close()

	a := newAPI(srv.URL+"/api", "t", "d=c")
	err := a.call(context.Background(), "auth.test", nil, nil)
	if err == nil || !strings.Contains(err.Error(), "session dead") {
		t.Fatalf("want session dead, got %v", err)
	}
}

func TestCallMapsRateLimit(t *testing.T) {
	srv := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		w.Header().Set("Retry-After", "12")
		w.WriteHeader(http.StatusTooManyRequests)
	}))
	defer srv.Close()

	a := newAPI(srv.URL+"/api", "t", "d=c")
	err := a.call(context.Background(), "conversations.history", nil, nil)
	if err == nil || !strings.Contains(err.Error(), "retry_after=12") {
		t.Fatalf("want rate limit with wait, got %v", err)
	}
}

// A rate limit the sidecar waits out is told to the client before the wait, with the number, so
// the status line can say what 6's state table asks for (review-log 516).
func TestCallRetryingTellsTheClientAboutARateLimit(t *testing.T) {
	hits := 0
	srv := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		if hits == 0 {
			hits++
			w.Header().Set("Retry-After", "1")
			w.WriteHeader(http.StatusTooManyRequests)
			return
		}
		w.Header().Set("Content-Type", "application/json")
		_, _ = w.Write([]byte(`{"ok":true}`))
	}))
	defer srv.Close()

	a := newAPI(srv.URL+"/api", "t", "d=c")
	got := -1
	a.notify = func(wait int) { got = wait }
	if err := a.callRetrying(context.Background(), "conversations.history", nil, nil); err != nil {
		t.Fatalf("callRetrying: %v", err)
	}
	if got != 1 {
		t.Fatalf("notify saw %d, want 1", got)
	}
}

// A failure is the network's only when it is one of the network's: the client says "no network"
// for these and "reconnecting" for everything else (review-log 519).
func TestNetworkFailuresAreToldApartFromSlacks(t *testing.T) {
	cases := []struct {
		name string
		err  error
		want string
	}{
		{"dns", &net.DNSError{Err: "no such host", Name: "slack.com"}, "offline"},
		{"dial refused", &net.OpError{Op: "dial", Err: syscall.ECONNREFUSED}, "offline"},
		{"deadline", context.DeadlineExceeded, "offline"},
		{"slack 503", errors.New("slack said 503"), "reconnecting"},
		{"rate limit", fmt.Errorf("%w retry_after=12", errRateLimited), "reconnecting"},
	}
	for _, c := range cases {
		if got := offlineState(c.err); got != c.want {
			t.Errorf("%s: offlineState = %q, want %q", c.name, got, c.want)
		}
	}
	if offlineState(nil) != "reconnecting" {
		t.Error("no error is not an offline state")
	}
}

func TestCallRejectsHTML(t *testing.T) {
	srv := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		w.Header().Set("Content-Type", "text/html")
		_, _ = w.Write([]byte(`<html>sign in</html>`))
	}))
	defer srv.Close()

	a := newAPI(srv.URL+"/api", "t", "d=c")
	err := a.call(context.Background(), "conversations.history", nil, nil)
	if err != errNotAJSON {
		t.Fatalf("want errNotAJSON, got %v", err)
	}
}

func TestHistoryPagesAndClampsLimit(t *testing.T) {
	var gotLimit, gotCursor string
	srv := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		_ = r.ParseForm()
		gotLimit = r.Form.Get("limit")
		gotCursor = r.Form.Get("cursor")
		w.Header().Set("Content-Type", "application/json")
		page := struct {
			historyPage
			OK bool `json:"ok"`
		}{OK: true}
		page.Messages = []slackMessage{{TS: "1.1", User: "U1", Text: "hi"}}
		page.HasMore = true
		page.ResponseMetadata.NextCursor = "next"
		_ = json.NewEncoder(w).Encode(page)
	}))
	defer srv.Close()

	a := newAPI(srv.URL+"/api", "t", "d=c")
	got, err := a.history(context.Background(), "C1", "", 9999, "", "")
	if err != nil {
		t.Fatalf("history: %v", err)
	}
	if gotLimit != "200" {
		t.Errorf("limit = %q, want clamped to 200", gotLimit)
	}
	if len(got.Messages) != 1 || got.ResponseMetadata.NextCursor != "next" {
		t.Errorf("unexpected page: %+v", got)
	}

	if _, err := a.history(context.Background(), "C1", "cur", 0, "", ""); err != nil {
		t.Fatalf("history: %v", err)
	}
	if gotLimit != "50" || gotCursor != "cur" {
		t.Errorf("limit=%q cursor=%q", gotLimit, gotCursor)
	}
}

func TestAPIBaseFrom(t *testing.T) {
	cases := map[string]string{
		"https://hackclub.slack.com/":            "https://hackclub.slack.com/api/",
		"https://hackclub.enterprise.slack.com/": "https://hackclub.enterprise.slack.com/api/",
		"":                                       "https://slack.com/api/",
	}
	for in, want := range cases {
		if got := apiBaseFrom(in); got != want {
			t.Errorf("apiBaseFrom(%q) = %q, want %q", in, got, want)
		}
	}
}
