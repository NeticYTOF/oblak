//go:build manager

package main

import (
	"context"
	"net/http"
	"net/http/httptest"
	"strings"
	"testing"
	"time"

	"github.com/gorilla/websocket"
)

func TestSocketURLCarriesTheClientFingerprint(t *testing.T) {
	u := socketURL(wsBase, "T123", "xoxc-abc")
	for _, want := range []string{
		"token=xoxc-abc", "flannel=3", "lazy_channels=1", "gateway_server=T123-1",
		"batch_presence_aware=1", "slack_client=desktop", "no_query_on_subscribe=1",
	} {
		if !strings.Contains(u, want) {
			t.Errorf("socket url missing %q: %s", want, u)
		}
	}
	if !strings.HasPrefix(u, "wss://wss-primary.slack.com/?") {
		t.Errorf("wrong host: %s", u)
	}
}

func TestParseFrameUnwrapsEnvelope(t *testing.T) {
	f, err := parseFrame([]byte(`{"_x_version_ts":"1750000000","payload":{"type":"message","text":"hi"}}`))
	if err != nil {
		t.Fatalf("parse: %v", err)
	}
	if f.Type != "message" || f.VersionTS != "1750000000" {
		t.Fatalf("got %+v", f)
	}
	if _, err := parseFrame([]byte(`{"no":"type"}`)); err == nil {
		t.Fatal("want an error for a frame with no type")
	}
}

func TestRunDeliversFramesInOrderAndSendsCookie(t *testing.T) {
	var gotCookie string
	up := websocket.Upgrader{CheckOrigin: func(*http.Request) bool { return true }}
	srv := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		gotCookie = r.Header.Get("Cookie")
		conn, err := up.Upgrade(w, r, nil)
		if err != nil {
			return
		}
		defer conn.Close()
		_ = conn.WriteMessage(websocket.TextMessage, []byte(`{"type":"hello"}`))
		_ = conn.WriteMessage(websocket.TextMessage, []byte(`{"type":"message","text":"one"}`))
		time.Sleep(50 * time.Millisecond)
	}))
	defer srv.Close()

	// through dial(), not a dialer of this test's own: the cookie is set on the upgrade by
	// dial, so a hand-built connection would leave the thing the test is named after unproven
	s, err := dial(context.Background(), "ws"+strings.TrimPrefix(srv.URL, "http"), "T1", "xoxc-a-token", "d=xoxd-test")
	if err != nil {
		t.Fatalf("dial: %v", err)
	}
	s.deadline = 2 * time.Second

	var types []string
	s.onFrame = func(f frame) { types = append(types, f.Type) }

	ctx, cancel := context.WithTimeout(context.Background(), 3*time.Second)
	defer cancel()
	_ = s.run(ctx)

	if len(types) != 2 || types[0] != "hello" || types[1] != "message" {
		t.Fatalf("frames = %v", types)
	}
	if gotCookie != "d=xoxd-test" {
		t.Fatalf("the upgrade carried cookie %q, wanted the session's own", gotCookie)
	}
}

func TestBackoffIsCapped(t *testing.T) {
	if backoff(0) != time.Second {
		t.Errorf("first backoff = %v", backoff(0))
	}
	if backoff(10) != 30*time.Second {
		t.Errorf("capped backoff = %v", backoff(10))
	}
}
