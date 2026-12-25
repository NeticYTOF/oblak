package main

import "testing"

// A rename has to drop the cached name, not only the cached page. The name lives in
// its own table, and leaving it there kept the old name on the sidebar for the rest
// of the session - the exact staleness this frame exists to prevent.
func TestARenameForgetsTheCachedChannelName(t *testing.T) {
	f := newFakeSlack(t)
	buf := newSafeBuf()
	m := managerWithUser(f, buf, "U1")
	l := m.get("T1")

	l.nameMu.Lock()
	l.chNames = map[string]string{"C1": "old-name"}
	l.nameMu.Unlock()
	if got := l.channelName("C1"); got != "old-name" {
		t.Fatalf("fixture name = %q", got)
	}

	raw := []byte(`{"type":"channel_rename","channel":{"id":"C1","name":"new-name"}}`)
	if !m.dispatchSafe("T1", frame{Type: "channel_rename", raw: raw}) {
		t.Fatal("dispatchSafe failed")
	}
	if got := l.channelName("C1"); got != "" {
		t.Errorf("the cached name survived the rename: %q", got)
	}
}

// A profile change still forgets the person, which was the other half of that case.
func TestAProfileChangeForgetsTheCachedPerson(t *testing.T) {
	f := newFakeSlack(t)
	buf := newSafeBuf()
	m := managerWithUser(f, buf, "U1")
	l := m.get("T1")
	l.cache.putUser("U9", map[string]interface{}{"id": "U9", "name": "old"})
	if _, ok := l.cache.user("U9"); !ok {
		t.Fatal("fixture user was not cached")
	}

	raw := []byte(`{"type":"user_change","user":{"id":"U9","name":"new"}}`)
	if !m.dispatchSafe("T1", frame{Type: "user_change", raw: raw}) {
		t.Fatal("dispatchSafe failed")
	}
	if _, ok := l.cache.user("U9"); ok {
		t.Error("the cached profile survived the change")
	}
}
