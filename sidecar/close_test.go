package main

// The websocket close code is the only evidence a real run can offer about which codes Slack
// uses for a session it has revoked, so it is kept and said rather than dropped.
// See docs/audits.md 27.

import (
	"errors"
	"testing"

	"github.com/gorilla/websocket"
)

func TestACloseCodeIsKeptAndSaid(t *testing.T) {
	code, text, ok := closeCode(&websocket.CloseError{Code: 4001, Text: "invalid_auth"})
	if !ok || code != 4001 || text != "invalid_auth" {
		t.Fatalf("a close code came back as %d %q %v", code, text, ok)
	}
	if _, _, ok := closeCode(errors.New("the connection died")); ok {
		t.Fatal("a plain error was taken for a close code")
	}
	if _, _, ok := closeCode(nil); ok {
		t.Fatal("no error was taken for a close code")
	}
}

func TestTheSessionSaysTheCloseCodeItWasGiven(t *testing.T) {
	w := aWorkspaceFor("https://acme.slack.com")
	w.who = session{TeamID: "T1", UserID: "U1"}

	if got := w.public("live"); got.Close != 0 || got.CloseText != "" {
		t.Fatalf("a session with no close code carried %d %q", got.Close, got.CloseText)
	}

	w.mu.Lock()
	w.close, w.closeText = 4001, "invalid_auth"
	w.mu.Unlock()
	got := w.public("reconnecting")
	if got.Close != 4001 || got.CloseText != "invalid_auth" {
		t.Fatalf("the session carried %d %q, wanted the close code that explains it", got.Close, got.CloseText)
	}
	if got.State != "reconnecting" || got.TeamID != "T1" {
		t.Fatalf("the session lost its own fields: %+v", got)
	}
}
