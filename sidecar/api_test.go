//go:build manager

package main

import (
	"context"
	"encoding/json"
	"net/http"
	"net/http/httptest"
	"strings"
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
	var gotLimit, gotBefore string
	srv := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		_ = r.ParseForm()
		gotLimit = r.Form.Get("limit")
		gotBefore = r.Form.Get("latest")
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
	got, err := a.history(context.Background(), "C1", "", 9999)
	if err != nil {
		t.Fatalf("history: %v", err)
	}
	if gotLimit != "200" {
		t.Errorf("limit = %q, want clamped to 200", gotLimit)
	}
	if len(got.Messages) != 1 || got.ResponseMetadata.NextCursor != "next" {
		t.Errorf("unexpected page: %+v", got)
	}

	if _, err := a.history(context.Background(), "C1", "9.9", 0); err != nil {
		t.Fatalf("history: %v", err)
	}
	if gotLimit != "50" || gotBefore != "9.9" {
		t.Errorf("limit=%q latest=%q", gotLimit, gotBefore)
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

// test_page_cap (docs/memory.md rule 2): one page of history is fifty by default and two
// hundred at the most, and the sidecar clamps what it is asked for rather than trusting it.
// a caller that asks for nothing gets fifty; a caller that asks for ten thousand gets two
// hundred, not ten thousand.
func TestPageCap(t *testing.T) {
	for _, c := range []struct{ asked, want int }{
		{0, 50},
		{-5, 50},
		{1, 1},
		{49, 49},
		{50, 50},
		{199, 199},
		{200, 200},
		{201, 200},
		{9999, 200},
	} {
		if got := clampPage(c.asked); got != c.want {
			t.Errorf("a limit of %d was clamped to %d, wanted %d", c.asked, got, c.want)
		}
	}
}
