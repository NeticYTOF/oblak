//go:build manager

package main

import (
	"context"
	"io"
	"net/http"
	"net/http/httptest"
	"net/url"
	"os"
	"path/filepath"
	"strings"
	"testing"
)

// The fallback has three properties worth pinning, and each of them is a way it could go
// wrong: the first call must not carry the token in the body, the retry must, and there
// must be exactly one retry. A loop here would hammer Slack with a dead token; a retry
// that also sent the header would leave nobody able to say which one was accepted.
func TestAHeaderRefusalRetriesOnceWithTheBodyToken(t *testing.T) {
	calls := 0
	sawHeader := false
	sawBodyToken := false
	srv := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		calls++
		body, _ := io.ReadAll(r.Body)
		form, _ := url.ParseQuery(string(body))
		switch calls {
		case 1:
			if got := r.Header.Get("Authorization"); got != "Bearer xoxc-t" {
				t.Errorf("the first call carried %q, wanted the bearer header", got)
			}
			if form.Get("token") != "" {
				t.Errorf("the first call put the token in the body, which is the thing the header was for")
			}
			sawHeader = true
			_, _ = w.Write([]byte(`{"ok":false,"error":"not_authed"}`))
		case 2:
			if form.Get("token") != "xoxc-t" {
				t.Errorf("the retry carried %q in the body, wanted the token", form.Get("token"))
			}
			if got := r.Header.Get("Authorization"); got != "" {
				t.Errorf("the retry also sent %q, so which one Slack accepted cannot be known", got)
			}
			sawBodyToken = true
			_, _ = w.Write([]byte(`{"ok":true,"channel":{"id":"C1"}}`))
		default:
			t.Errorf("call %d went out: the retry is once, not a loop", calls)
			_, _ = w.Write([]byte(`{"ok":true}`))
		}
	}))
	defer srv.Close()

	logRoot := t.TempDir()
	t.Setenv("OBLAK_LOG", "1")
	t.Setenv("LOCALAPPDATA", logRoot)

	a := newAPI(srv.URL+"/api/", "xoxc-t", "d=c")
	var out struct {
		Channel struct {
			ID string `json:"id"`
		} `json:"channel"`
	}
	if err := a.call(context.Background(), "conversations.info", url.Values{"channel": {"C1"}}, &out); err != nil {
		t.Fatalf("the call failed after the retry: %v", err)
	}
	if !sawHeader || !sawBodyToken {
		t.Fatalf("header seen %v, body token seen %v", sawHeader, sawBodyToken)
	}
	if calls != 2 {
		t.Fatalf("calls = %d, wanted exactly two", calls)
	}
	if out.Channel.ID != "C1" {
		t.Errorf("the retry's answer did not reach the caller: %+v", out)
	}
	logPath := filepath.Join(logRoot, "oblak", "log", "sidecar.log")
	raw, err := os.ReadFile(logPath)
	if err != nil {
		t.Logf("no log file to read (%v): the log is opened once per process and another test may have opened it first", err)
		return
	}
	if n := strings.Count(string(raw), "bearer header was refused"); n != 1 {
		t.Errorf("the log carries the refusal %d time(s), wanted once", n)
	}
}
