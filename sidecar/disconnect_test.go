//go:build manager

package main

// `disconnect` with a team id used to close every workspace and answer ok. For a person with two
// workspaces that is a disconnect they did not ask for, and an id nobody is connected to looked
// exactly like success (review-log 327).

import "testing"

func TestDisconnectClosesOnlyTheWorkspaceItNames(t *testing.T) {
	f := newFakeSlack(t)
	s, buf := serverWith(t, f.srv, "U1")
	got := runLines(t, s, buf,
		`{"kind":"cmd","id":1,"cmd":"disconnect","args":{"team_id":"T-NOPE"}}`,
		`{"kind":"cmd","id":2,"cmd":"disconnect","args":{}}`,
	)
	if code := codeOf(got[1]); code != "no_such_workspace" {
		t.Fatalf("disconnect for an unconnected team answered %v, want no_such_workspace", got[1])
	}
	if ok, _ := got[2]["ok"].(bool); !ok {
		t.Fatalf("disconnect with no team id must still close everything: %v", got[2])
	}
}

func TestCloseOneRefusesATeamItDoesNotHave(t *testing.T) {
	m := managerWith(newFakeSlack(t), newSafeBuf())
	if err := m.closeOne("T-NOPE"); err == nil {
		t.Fatal("closeOne accepted a team that is not connected")
	}
}
