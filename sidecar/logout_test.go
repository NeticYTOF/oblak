package main

// Sign out of one workspace over the protocol. The CLI has always had `logout <team id>`; the
// protocol had no arm, so the client could not offer a sign-out at all (review-log 333).

import (
	"os"
	"path/filepath"
	"testing"
)

func TestLogoutForgetsTheWorkspaceAndNothingElse(t *testing.T) {
	base := t.TempDir()
	t.Setenv("LOCALAPPDATA", base)
	dir, err := sessionDir()
	if err != nil {
		t.Fatalf("session dir: %v", err)
	}
	if err := saveSession(session{TeamID: "T1", Token: "xoxc-t", Cookie: "d=c"}); err != nil {
		t.Skip("session storage is not available here:", err)
	}
	if err := saveSession(session{TeamID: "T2", Token: "xoxc-t", Cookie: "d=c"}); err != nil {
		t.Skip("session storage is not available here:", err)
	}
	f := newFakeSlack(t)
	s, buf := serverWith(t, f.srv, "U1")
	got := runLines(t, s, buf,
		`{"kind":"cmd","id":1,"cmd":"logout","args":{"team_id":"T1"}}`,
		`{"kind":"cmd","id":2,"cmd":"logout","args":{"team_id":"T-NONE"}}`,
		`{"kind":"cmd","id":3,"cmd":"logout","args":{}}`,
	)
	if got[1]["ok"] != true {
		t.Fatalf("logout answered %v", got[1])
	}
	if _, err := os.Stat(filepath.Join(dir, "T1.json")); !os.IsNotExist(err) {
		t.Fatalf("T1 record survived the logout: %v", err)
	}
	if _, err := os.Stat(filepath.Join(dir, "T2.json")); err != nil {
		t.Fatalf("T2 record went with it: %v", err)
	}
	if code := codeOf(got[2]); code != "no_such_workspace" {
		t.Fatalf("logout for a workspace with no record answered %v", got[2])
	}
	if code := codeOf(got[3]); code == "" {
		t.Fatalf("logout with no team id answered %v, want a refusal", got[3])
	}
}
