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
	if len(cs.Channels) != 2 {
		t.Fatalf("channels = %d, want the two that parse", len(cs.Channels))
	}
	if cs.Channels[0].ID != "C1" || cs.Channels[1].ID != "C3" {
		t.Errorf("channels = %+v", cs.Channels)
	}
	if !cs.Channels[0].HasUnreads || cs.Channels[0].MentionCount != 2 {
		t.Errorf("the good row lost its fields: %+v", cs.Channels[0])
	}
}
