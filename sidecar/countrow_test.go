package main

import (
	"encoding/json"
	"testing"
)

// A badge row with one odd field keeps the rest of itself. A row dropped whole costs
// that channel's badge, and a badge that is missing reads as "nothing unread here" -
// a claim about the channel, not a visible error.
func TestAnUnreadRowKeepsItsGoodFields(t *testing.T) {
	raw := []byte(`{"id":"C1","latest":1750000000.5,"last_read":"1749999999.1",
		"mention_count":"4","has_unreads":"true","is_muted":1}`)
	var c countItem
	if err := json.Unmarshal(raw, &c); err != nil {
		t.Fatalf("decode: %v", err)
	}
	if c.ID != "C1" {
		t.Errorf("id = %q", c.ID)
	}
	if c.Latest != "1750000000.5" {
		t.Errorf("latest = %q, want the number read as a timestamp", c.Latest)
	}
	if c.LastRead != "1749999999.1" {
		t.Errorf("last_read = %q", c.LastRead)
	}
	if c.MentionCount != 4 {
		t.Errorf("mention_count = %d, want 4 from a string", c.MentionCount)
	}
	if !c.HasUnreads {
		t.Error("has_unreads was \"true\" and the row says no")
	}
	if !c.Muted {
		t.Error("is_muted was 1 and the row says no")
	}
}

// An unreadable unread flag falls back to the mention count rather than to "nothing
// unread": a missing badge hides a message, an eager one does not.
func TestAnUnreadableFlagFallsBackToTheCount(t *testing.T) {
	var c countItem
	if err := json.Unmarshal([]byte(`{"id":"C2","has_unreads":"yes","mention_count":1}`), &c); err != nil {
		t.Fatalf("decode: %v", err)
	}
	if !c.HasUnreads {
		t.Error("an unreadable flag with one mention read as nothing unread")
	}

	var quiet countItem
	if err := json.Unmarshal([]byte(`{"id":"C3","has_unreads":{},"mention_count":0}`), &quiet); err != nil {
		t.Fatalf("decode: %v", err)
	}
	if quiet.HasUnreads {
		t.Error("an unreadable flag with no mentions read as unread")
	}
}

// The ordinary shape is unchanged.
func TestAnOrdinaryUnreadRowDecodesAsBefore(t *testing.T) {
	raw := []byte(`{"id":"C1","latest":"2.0","last_read":"1.0","mention_count":3,` +
		`"has_unreads":true,"is_muted":false}`)
	var c countItem
	if err := json.Unmarshal(raw, &c); err != nil {
		t.Fatalf("decode: %v", err)
	}
	if c.ID != "C1" || c.Latest != "2.0" || c.LastRead != "1.0" ||
		c.MentionCount != 3 || !c.HasUnreads || c.Muted {
		t.Fatalf("decoded = %+v", c)
	}
}
