//go:build manager

package main

// The order a person clicked in is the order Slack sees, for everything that changes
// something. See docs/audits.md 24.

import (
	"bytes"
	"encoding/json"
	"fmt"
	"io"
	"net/http"
	"net/http/httptest"
	"strings"
	"testing"
	"time"
)

func waitForCall(t *testing.T, arrived <-chan string, want string) {
	t.Helper()
	deadline := time.After(2 * time.Second)
	for {
		select {
		case got := <-arrived:
			if got == want {
				return
			}
		case <-deadline:
			t.Fatalf("%s never reached slack", want)
		}
	}
}

// Arrival order at the fake cannot prove ordering - two concurrent requests can still
// arrive in the order they were sent. The proof is that the archive does not arrive at
// all while the rename is unanswered.
func TestAnArchiveCannotOvertakeARenameOfTheSameChannel(t *testing.T) {
	arrived := make(chan string, 8)
	release := make(chan struct{})
	srv := httptest.NewServer(http.HandlerFunc(func(rw http.ResponseWriter, r *http.Request) {
		_ = r.ParseForm()
		method := strings.TrimPrefix(r.URL.Path, "/api/")
		select {
		case arrived <- method:
		default:
		}
		if method == "conversations.rename" {
			<-release // the rename is in Slack's hands and has not answered
		}
		rw.Header().Set("Content-Type", "application/json")
		_, _ = rw.Write([]byte(`{"ok":true,"channel":{"id":"C1","name":"renamed"}}`))
	}))
	t.Cleanup(srv.Close)

	var buf bytes.Buffer
	out := newConn(&buf)
	k := newClient(out)
	w := newWorkspace(session{TeamID: "T1", UserID: "U1", APIBase: srv.URL + "/", Token: "xoxc-a", Cookie: "d=a"}, out)
	k.open = w
	t.Cleanup(k.stop)

	in, feed := io.Pipe()
	t.Cleanup(func() { _ = in.Close() })
	go func() { _ = serve(in, out, k) }()

	rename, err := json.Marshal(map[string]string{"channel_id": "C1", "name": "renamed"})
	if err != nil {
		t.Fatalf("rename args: %v", err)
	}
	archive, err := json.Marshal(map[string]string{"channel_id": "C1"})
	if err != nil {
		t.Fatalf("archive args: %v", err)
	}
	if _, err := fmt.Fprintf(feed, `{"kind":"cmd","id":1,"cmd":"rename","args":%s}`+"\n", rename); err != nil {
		t.Fatalf("write: %v", err)
	}
	waitForCall(t, arrived, "conversations.rename")

	if _, err := fmt.Fprintf(feed, `{"kind":"cmd","id":2,"cmd":"archive","args":%s}`+"\n", archive); err != nil {
		t.Fatalf("write: %v", err)
	}
	select {
	case got := <-arrived:
		t.Fatalf("%q arrived while the rename was still unanswered: the two are not ordered", got)
	case <-time.After(200 * time.Millisecond):
	}

	close(release)
	waitForCall(t, arrived, "conversations.archive")
}
