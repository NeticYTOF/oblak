package main

import "testing"

// TestSessionRoundTrip proves a saved session can be read back and deleted. It
// only runs where the session encryption exists, which is Windows.
func TestSessionRoundTrip(t *testing.T) {
	rec := session{TeamID: "TCLI", TeamName: "cli", UserName: "aarav", Token: "xoxc-x", Cookie: "d=y"}
	if err := saveSession(rec); err != nil {
		t.Skip("session storage is windows-only:", err)
	}
	t.Cleanup(func() { _ = deleteSession("TCLI") })

	var found *session
	for _, r := range loadAllSessions() {
		if r.TeamID == "TCLI" {
			cp := r
			found = &cp
		}
	}
	if found == nil {
		t.Fatal("saved session was not read back")
	}
	if found.Token != "xoxc-x" || found.Cookie != "d=y" || found.TeamName != "cli" {
		t.Fatalf("round trip changed the record: %+v", *found)
	}

	if err := deleteSession("TCLI"); err != nil {
		t.Fatalf("delete: %v", err)
	}
	for _, r := range loadAllSessions() {
		if r.TeamID == "TCLI" {
			t.Fatal("session survived deletion")
		}
	}
}
