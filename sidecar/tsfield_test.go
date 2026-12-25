package main

import "testing"

// Slack sends a ts as a string here and there as a number. A number used to fail
// the whole frame parse, which took the channel id with it and left the badge on.
func TestAReadFrameWithANumericTimestampStillClearsTheBadge(t *testing.T) {
	f := newFakeSlack(t)
	buf := newSafeBuf()
	m := managerWithUser(f, buf, "U1")
	l := m.get("T1")
	l.cache.putCounts(counts{Channels: []countItem{{ID: "C1", HasUnreads: true}}})

	m.dispatch("T1", frame{Type: "read_state_changed", raw: []byte(`{"type":"read_state_changed","channel_id":"C1","latest":1700000000.123456}`)})

	if l.cache.unreadFor("C1").HasUnreads {
		t.Error("a numeric latest lost the channel id and the badge stayed on")
	}
}
