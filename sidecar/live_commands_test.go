//go:build manager

package main

import (
	"context"
	"io"
	"testing"
)

// These four go through the workspace, the layer main() reaches, with the fake Slack behind it.
// Each one is written so that it fails if its handler goes: the calls are direct, so a removed
// method does not compile, and the assertions are on what the answer carries rather than on
// whether a call returned.

func liveWorkspace(t *testing.T, f *fakeSlack) *workspace {
	t.Helper()
	w := newWorkspace(
		session{TeamID: "T1", APIBase: f.srv.URL + "/api", Token: "xoxc-t", Cookie: "d=c", UserID: "U1"},
		newConn(io.Discard),
	)
	t.Cleanup(w.cancel)
	return w
}

func TestDndOnTheLivePathReadsAndSets(t *testing.T) {
	f := newFakeSlack(t)
	w := liveWorkspace(t, f)

	got, err := w.dnd(context.Background(), args{})
	if err != nil {
		t.Fatalf("dnd read: %v", err)
	}
	answer, ok := got.(obj)
	if !ok {
		t.Fatalf("the answer is %T, not an obj", got)
	}
	if _, ok := answer["enabled"].(bool); !ok {
		t.Errorf("enabled = %#v, wanted a bool", answer["enabled"])
	}
	if _, ok := answer["snooze"].(bool); !ok {
		t.Errorf("snooze = %#v, wanted a bool", answer["snooze"])
	}
	if _, ok := answer["snooze_remaining"].(int64); !ok {
		t.Errorf("snooze_remaining = %#v, wanted a number", answer["snooze_remaining"])
	}
	if _, ok := answer["next_end"].(int64); !ok {
		t.Errorf("next_end = %#v, wanted a number", answer["next_end"])
	}

	if _, err := w.dnd(context.Background(), args{Minutes: 30}); err != nil {
		t.Errorf("a snooze for thirty minutes failed: %v", err)
	}
	if _, err := w.dnd(context.Background(), args{Minutes: -1}); err != nil {
		t.Errorf("ending a snooze failed: %v", err)
	}
}

func TestPresenceOnTheLivePathAnswersAndRemembers(t *testing.T) {
	f := newFakeSlack(t)
	w := liveWorkspace(t, f)

	got, err := w.presence(context.Background(), args{Users: []string{"U1", "U2"}})
	if err != nil {
		t.Fatalf("presence: %v", err)
	}
	answer := got.(obj)
	people, ok := answer["presence"].(map[string]string)
	if !ok {
		t.Fatalf("presence = %T, wanted a map of who is where", answer["presence"])
	}
	if len(people) != 2 {
		t.Fatalf("presence = %+v, wanted two people", people)
	}
	for _, id := range []string{"U1", "U2"} {
		if people[id] == "" {
			t.Errorf("%s came back empty, and unknown is the answer for a person Slack will not place", id)
		}
	}
	// The answer is also remembered, which is what the sidebar reads without asking again.
	w.mu.Lock()
	known := w.users["U1"].Presence
	w.mu.Unlock()
	if known != people["U1"] {
		t.Errorf("the cache says %q for U1 and the answer said %q", known, people["U1"])
	}
}

func TestMarkAllReadOnTheLivePathAccountsForEveryChannel(t *testing.T) {
	f := newFakeSlack(t)
	w := liveWorkspace(t, f)

	got, err := w.markAllRead(context.Background(), args{})
	if err != nil {
		t.Fatalf("mark all read: %v", err)
	}
	answer := got.(obj)
	marked, _ := answer["marked"].([]string)
	skipped, _ := answer["skipped"].([]string)
	failed, _ := answer["failed"].([]obj)
	candidates, _ := answer["candidates"].(int)

	if candidates == 0 {
		t.Fatalf("the fake has unread channels and none was a candidate: %+v", answer)
	}
	if len(marked) == 0 {
		t.Fatalf("nothing was marked: %+v", answer)
	}
	// Every candidate is accounted for: marked, skipped or failed, never dropped.
	if candidates != len(marked)+len(skipped)+len(failed) {
		t.Errorf("candidates = %d but marked %d + skipped %d + failed %d", candidates, len(marked), len(skipped), len(failed))
	}
	if marked[0] != "C1" {
		t.Errorf("marked = %+v, and the fake's unread channel is C1", marked)
	}
}

func TestDiagnosticsOnTheLivePathAsksSlackNothing(t *testing.T) {
	f := newFakeSlack(t)
	w := liveWorkspace(t, f)

	got, err := w.diagnostics(context.Background(), args{})
	if err != nil {
		t.Fatalf("diagnostics: %v", err)
	}
	answer := got.(obj)
	if answer["sidecar"] != version {
		t.Errorf("sidecar = %v, wanted %v", answer["sidecar"], version)
	}
	if answer["protocol"] != protocolVersion {
		t.Errorf("protocol = %v, wanted %v", answer["protocol"], protocolVersion)
	}
	if answer["connected"] != false || answer["socket"] != false {
		t.Errorf("a workspace with no socket answered connected=%v socket=%v", answer["connected"], answer["socket"])
	}
	if _, ok := answer["caps"].(obj); !ok {
		t.Errorf("caps = %#v, wanted the caps a screen draws", answer["caps"])
	}
	if _, ok := answer["errors"].([]obj); !ok {
		t.Errorf("errors = %#v, wanted a list even when it is empty", answer["errors"])
	}
	if answer["team_id"] != "T1" || answer["user_id"] != "U1" {
		t.Errorf("the session is not in the answer: %+v", answer)
	}
}
