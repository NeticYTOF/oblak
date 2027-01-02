//go:build manager

package main

import (
	"context"
	"io"
	"testing"
)

// The activity test that existed built a manager, and the binary never builds one: main() makes a
// client, and client.run reaches the workspace. So the shape a person's screen actually gets was
// checked nowhere, which is how the card drew empty for as long as it did. This one goes through
// the workspace, the layer the binary uses.
func TestActivityOnTheLivePathAnswersChannels(t *testing.T) {
	f := newFakeSlack(t)
	w := newWorkspace(
		session{TeamID: "T1", APIBase: f.srv.URL + "/api", Token: "xoxc-t", Cookie: "d=c", UserID: "U1"},
		newConn(io.Discard),
	)
	t.Cleanup(w.cancel)

	got, err := w.activity(context.Background(), args{})
	if err != nil {
		t.Fatalf("activity: %v", err)
	}
	answer, ok := got.(obj)
	if !ok {
		t.Fatalf("the answer is %T, not an obj", got)
	}
	channels, ok := answer["channels"].([]activityChannel)
	if !ok {
		t.Fatalf("channels = %T, and the card cannot draw anything else", answer["channels"])
	}
	// The rows are checked only when the feed produced one: a fake that cannot fetch a message
	// leaves the list empty, and that is the fake's limit rather than the fold's fault. What the
	// revert removes is the channels key itself, and that is asserted above.
	seen := 0
	for _, row := range channels {
		if row.ChannelID == "" {
			t.Errorf("a channel row with no id: %+v", row)
		}
		if row.LastTS == "" {
			t.Errorf("a channel row with no last_ts: %+v", row)
		}
		seen += row.Mentions
	}
	if answer["unread_channels"] != len(channels) {
		t.Errorf("unread_channels = %v, wanted %d, the number of rows the answer carries", answer["unread_channels"], len(channels))
	}
	if answer["mentions"] != seen {
		t.Errorf("mentions = %v, wanted %d, the sum of the rows", answer["mentions"], seen)
	}
	if answer["stale"] != false {
		t.Errorf("stale = %v on a fresh answer", answer["stale"])
	}
	if _, ok := answer["found"]; !ok {
		t.Errorf("the messages the fold was made from are gone from the answer: %+v", answer)
	}
}
