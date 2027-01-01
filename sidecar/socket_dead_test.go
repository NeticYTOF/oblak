package main

import (
	"context"
	"errors"
	"testing"

	"github.com/gorilla/websocket"
)

// A send into a socket that has died without anything noticing used to be lost and
// reported as sent. It now answers offline and closes the socket, so the loop reconnects
// at once instead of waiting for the read deadline.

func TestASendIntoADeadSocketIsOfflineAndClosesIt(t *testing.T) {
	srv, _ := aSlackSocket(t, func(int) int { return 0 }, nil)
	sock, err := dial(context.Background(), wsURL(srv), "T1", "xoxc-a-token", "d=xoxd-a-cookie")
	if err != nil {
		t.Fatalf("dial: %v", err)
	}
	// the connection died and nothing has noticed: no FIN, no read error yet
	_ = sock.conn.Close()

	w := &workspace{sock: sock, stop: make(chan struct{}), ctx: context.Background()}
	err = w.say(obj{"type": "user_typing", "channel": "C1"})

	if err == nil {
		t.Fatal("a send into a dead socket came back as sent")
	}
	var e *apiError
	if !errors.As(err, &e) || e.Code != "offline" {
		t.Errorf("a dead socket answered %v, wanted offline", err)
	}
	if _, again := sock.conn.WriteMessage(websocket.TextMessage, []byte("{}")); again == nil {
		t.Error("the dead socket was left open, so the next send goes into nothing again")
	}
}
