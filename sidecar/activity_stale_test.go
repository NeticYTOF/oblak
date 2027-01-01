package main

import (
	"context"
	"io"
	"testing"
	"time"
)

// The one change tonight that had no test that would fail without it: the copy served from the
// held answer. Reverting it left every other test passing, because the held answer and the
// fresh one carried the same keys.
func TestACachedActivityAnswerSaysItIsStale(t *testing.T) {
	w := newWorkspace(session{}, newConn(io.Discard))
	w.activityOut = obj{"unread_channels": 3, "stale": false}
	w.activityFor = time.Now()

	got, err := w.activity(context.Background(), args{})
	if err != nil {
		t.Fatalf("activity: %v", err)
	}
	answer, ok := got.(obj)
	if !ok {
		t.Fatalf("the answer is %T, not an obj", got)
	}
	if answer["stale"] != true {
		t.Errorf("stale = %v, wanted true: this answer came from the hold, not from Slack", answer["stale"])
	}
	if answer["unread_channels"] != 3 {
		t.Errorf("unread_channels = %v, wanted the held 3", answer["unread_channels"])
	}
	held, _ := w.activityOut.(obj)
	if held["stale"] != false {
		t.Errorf("the stored answer was changed in place: %v", w.activityOut)
	}
}
