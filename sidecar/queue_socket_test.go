package main

// The test that proves the queue, written before the queue and not run.
//
// It is the one that matters: it reproduces the actual failure - a client that
// stops reading blocks the goroutine that answers Slack's pings, and the socket
// dies of it - rather than a symptom of it.
//
// It does not compile against this tree yet: it needs `workspace.q`, built and
// started by `newWorkspace`, which the patch adds.
//
// Two details make it fail today for the right reason and not for a setup one.
// The client's stdout is an `io.Pipe`, which has no buffer, so the very first
// event written blocks the frame handler instead of a hundred events later. And
// the pings start only after the first frame has been written, so a pong that
// arrives cannot be one from before the reader was stuck.

import (
	"io"
	"strings"
	"sync/atomic"
	"testing"
	"time"

	"github.com/gorilla/websocket"
)

func TestASlowClientDoesNotKillTheSocket(t *testing.T) {
	var pongs atomic.Int64
	srv, _ := aSlackSocket(t, func(int) int { return 0 }, func(conn *websocket.Conn, _ int) {
		conn.SetPongHandler(func(string) error {
			pongs.Add(1)
			return nil
		})
		// the server has to read for its own pong handler to run
		go func() {
			for {
				if _, _, err := conn.ReadMessage(); err != nil {
					return
				}
			}
		}()
		go func() {
			// one frame is enough: the client's pipe has no buffer, so the write
			// blocks on the first event and the reader never comes back today.
			_ = conn.WriteJSON(map[string]interface{}{
				"type": "message", "channel": "C1", "ts": "1.000001", "user": "U01",
				"text": strings.Repeat("x", 2048),
			})
			for {
				if err := conn.WriteControl(websocket.PingMessage, []byte("there"), time.Now().Add(2*time.Second)); err != nil {
					return
				}
				time.Sleep(100 * time.Millisecond)
			}
		}()
	})

	pr, pw := io.Pipe()
	w := newWorkspace(session{UserID: "U01", APIBase: srv.URL + "/api", sockets: wsURL(srv)}, newConn(pw))
	defer w.cancel()
	go w.keep(w.frame, func() {})
	defer func() { _, _ = io.Copy(io.Discard, pr) }()

	deadline := time.Now().Add(5 * time.Second)
	for time.Now().Before(deadline) {
		if pongs.Load() > 0 {
			return
		}
		time.Sleep(20 * time.Millisecond)
	}
	t.Fatal("the reader never answered a ping: it is blocked writing to a client that is not reading, " +
		"so the socket dies of a client that is merely slow")
}
