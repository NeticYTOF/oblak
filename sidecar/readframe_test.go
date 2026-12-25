package main

import "testing"

// Reading a channel on the phone must clear the badge here. Nothing else tells
// this session until the next client.counts, which the UI has no reason to ask for.
func TestAReadElsewhereClearsTheBadge(t *testing.T) {
	f := newFakeSlack(t)
	buf := newSafeBuf()
	m := managerWithUser(f, buf, "U1")
	l := m.get("T1")
	l.cache.putCounts(counts{Channels: []countItem{
		{ID: "C1", HasUnreads: true, MentionCount: 3},
		{ID: "C2", HasUnreads: true},
	}})

	m.dispatch("T1", frame{Type: "read_state_changed", raw: []byte(`{"type":"read_state_changed","channel_id":"C1","latest":"10.5"}`)})

	if l.cache.unreadFor("C1").HasUnreads {
		t.Error("the badge survived a read on another client")
	}
	if !l.cache.unreadFor("C2").HasUnreads {
		t.Error("another channel was cleared too")
	}
	evs := events(t, buf)
	found := false
	for _, ev := range evs {
		if ev["event"] == "read_state_changed" {
			found = true
			data := ev["data"].(map[string]interface{})
			if data["channel_id"] != "C1" || data["latest"] != "10.5" {
				t.Errorf("event = %+v", data)
			}
		}
	}
	if !found {
		t.Errorf("no read_state_changed event: %+v", evs)
	}
}

// A frame with no channel is ignored rather than clearing everything.
func TestAReadFrameWithNoChannelIsIgnored(t *testing.T) {
	f := newFakeSlack(t)
	buf := newSafeBuf()
	m := managerWithUser(f, buf, "U1")
	l := m.get("T1")
	l.cache.putCounts(counts{Channels: []countItem{{ID: "C1", HasUnreads: true}}})

	m.dispatch("T1", frame{Type: "read_state_changed", raw: []byte(`{"type":"read_state_changed","latest":"10.5"}`)})
	if !l.cache.unreadFor("C1").HasUnreads {
		t.Error("a frame with no channel cleared a badge")
	}
}
