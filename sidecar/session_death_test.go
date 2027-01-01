package main

// The tests for the dead-session fix, written before the fix and not run.
//
// These are the test half of docs/design-queue-and-session.md 4.1. They do not
// compile against this tree yet: they name `refused`, `dialError` and
// `stopListening`, which the patch adds. That is on purpose - the test says what
// the code must do before the code exists, so the patch cannot quietly decide
// something else.
//
// Each one is named after the invariant it holds, because the person who breaks
// it will read the name in a failure and nothing else.

import (
	"bytes"
	"context"
	"net/http"
	"net/http/httptest"
	"strings"
	"sync"
	"testing"
	"time"

	"github.com/gorilla/websocket"
)

// aSlackSocket is a stand-in for Slack's event socket. status is asked what to
// answer the dialth handshake with, from 1; 0 means upgrade. onConn runs on the
// upgraded connection.
func aSlackSocket(t *testing.T, status func(dial int) int, onConn func(*websocket.Conn, int)) (*httptest.Server, func() int) {
	t.Helper()
	up := websocket.Upgrader{}
	var mu sync.Mutex
	dials := 0
	srv := httptest.NewServer(http.HandlerFunc(func(rw http.ResponseWriter, r *http.Request) {
		mu.Lock()
		dials++
		n := dials
		mu.Unlock()
		if code := status(n); code != 0 {
			rw.WriteHeader(code)
			return
		}
		conn, err := up.Upgrade(rw, r, nil)
		if err != nil {
			return
		}
		if onConn != nil {
			onConn(conn, n)
		}
	}))
	t.Cleanup(srv.Close)
	return srv, func() int {
		mu.Lock()
		defer mu.Unlock()
		return dials
	}
}

func wsURL(srv *httptest.Server) string {
	return "ws" + strings.TrimPrefix(srv.URL, "http")
}

// aLoopOn is a workspace whose socket is the stand-in, with the loop running.
func aLoopOn(srv *httptest.Server, buf *bytes.Buffer) *workspace {
	w := &workspace{out: newConn(buf), who: session{UserID: "U01", sockets: wsURL(srv)}}
	w.ctx, w.cancel = context.WithCancel(context.Background())
	go w.keep(w.frame, func() { w.emit("session", w.who.public("reconnecting")) })
	return w
}

// countSession counts the session events whose state is want.
func countSession(t *testing.T, buf *bytes.Buffer, want string) int {
	t.Helper()
	n := 0
	for _, e := range eventsOf(t, buf) {
		if e.Event != "session" {
			continue
		}
		if state, _ := e.Data["state"].(string); state == want {
			n++
		}
	}
	return n
}

func waitFor(t *testing.T, why string, ready func() bool) {
	t.Helper()
	deadline := time.Now().Add(5 * time.Second)
	for time.Now().Before(deadline) {
		if ready() {
			return
		}
		time.Sleep(20 * time.Millisecond)
	}
	t.Fatalf("waited five seconds for %s", why)
}

func TestTwoRefusedHandshakesInARowEndTheSession(t *testing.T) {
	srv, dials := aSlackSocket(t, func(int) int { return http.StatusUnauthorized }, nil)
	var buf bytes.Buffer
	w := aLoopOn(srv, &buf)
	defer w.cancel()

	waitFor(t, "the session to be called expired", func() bool {
		return countSession(t, &buf, "expired") == 1
	})
	if got := dials(); got != 2 {
		t.Errorf("dialled %d times, wanted 2: a refusal twice is a sign-in, not a retry", got)
	}
	if n := countSession(t, &buf, "reconnecting"); n != 1 {
		t.Errorf("said reconnecting %d times, wanted once: the wait after the first refusal", n)
	}
}

func TestABadNetworkIsNeverASignIn(t *testing.T) {
	srv, dials := aSlackSocket(t, func(int) int { return http.StatusInternalServerError }, nil)
	var buf bytes.Buffer
	w := aLoopOn(srv, &buf)
	defer w.cancel()

	waitFor(t, "three dials against a broken network", func() bool { return dials() >= 3 })
	if n := countSession(t, &buf, "expired"); n != 0 {
		t.Errorf("a 500 was called a dead session %d times", n)
	}
}

func TestAGoodConnectionBetweenRefusalsResetsTheCount(t *testing.T) {
	srv, dials := aSlackSocket(t, func(n int) int {
		if n == 2 {
			return 0 // upgrades, then the connection is closed at once
		}
		return http.StatusUnauthorized
	}, func(conn *websocket.Conn, _ int) {
		_ = conn.Close()
	})
	var buf bytes.Buffer
	w := aLoopOn(srv, &buf)
	defer w.cancel()

	waitFor(t, "a third dial", func() bool { return dials() >= 3 })
	if n := countSession(t, &buf, "expired"); n != 0 {
		t.Errorf("two refusals with a good connection between them expired the session %d times", n)
	}
}

func TestAnApiThatSaysTheSessionIsDeadStopsTheLoop(t *testing.T) {
	srv, _ := aSlackThatAnswers(t, map[string]string{
		"chat.update": `{"ok":false,"error":"invalid_auth"}`,
	})
	var buf bytes.Buffer
	out := newConn(&buf)
	k := newClient(out)
	w := aWorkspaceFor(srv.URL)
	w.out = out
	w.ctx, w.cancel = context.WithCancel(context.Background())
	defer w.cancel()
	k.open = w

	if _, err := k.run("edit", args{ChannelID: "C1", TS: "1.1", Text: "no"}); err == nil {
		t.Fatal("a dead session came back as done")
	}
	if n := countSession(t, &buf, "expired"); n != 1 {
		t.Fatalf("said expired %d times, wanted once", n)
	}
	if !w.stopped() {
		t.Error("the loop is still dialling a session Slack has already refused")
	}
}
