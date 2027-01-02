package main

import (
	"encoding/json"
	"testing"
)

// One odd unread row must not cost every badge.
func TestOneOddCountRowDoesNotLoseTheBadges(t *testing.T) {
	var cs counts
	body := `{"ok":true,"channels":[
		{"id":"C1","has_unreads":true,"mention_count":2},
		{"id":"C2","has_unreads":"yes","mention_count":1},
		{"id":"C3","has_unreads":true,"mention_count":0}
	],"ims":[],"mpims":[]}`
	if err := json.Unmarshal([]byte(body), &cs); err != nil {
		t.Fatalf("counts: %v", err)
	}
	// All three now. The row with `"has_unreads":"yes"` used to be dropped, which is
	// a channel whose badge silently disappears; it keeps its id and count and reads
	// as not-unread, which is the only thing "yes" can honestly mean here.
	if len(cs.Channels) != 3 {
		t.Fatalf("channels = %d, want all three", len(cs.Channels))
	}
	if cs.Channels[0].ID != "C1" || cs.Channels[1].ID != "C2" || cs.Channels[2].ID != "C3" {
		t.Errorf("channels = %+v", cs.Channels)
	}
	if !cs.Channels[0].HasUnreads || cs.Channels[0].MentionCount != 2 {
		t.Errorf("the good row lost its fields: %+v", cs.Channels[0])
	}
	// "yes" is not a boolean, so the flag falls back to the row's own count: one
	// mention means there is something there.
	if !cs.Channels[1].HasUnreads || cs.Channels[1].MentionCount != 1 {
		t.Errorf("the odd row = %+v", cs.Channels[1])
	}
}
