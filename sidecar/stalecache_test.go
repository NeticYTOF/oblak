package main

import "testing"

// One field of an unexpected type used to drop the whole frame. A user_change
// carries `user` as an object, and the flat parse failed on it, so the frame
// vanished before the switch that knows what to do with it.
func TestAFrameWithAnObjectFieldStillReachesTheSwitch(t *testing.T) {
	f := newFakeSlack(t)
	buf := newSafeBuf()
	m := managerWithUser(f, buf, "U1")

	m.dispatch("T1", frame{Type: "reaction_added", raw: []byte(`{"type":"reaction_added","channel":{"id":"C1"},"ts":"9.1"}`)})
	evs := events(t, buf)
	found := false
	for _, ev := range evs {
		if ev["event"] == "reactions_changed" {
			found = true
		}
	}
	if !found {
		t.Fatalf("an object where a string was expected dropped the frame: %+v", evs)
	}
}

// A frame that is not json at all is still dropped, quietly.
func TestAGarbageFrameIsStillDropped(t *testing.T) {
	f := newFakeSlack(t)
	buf := newSafeBuf()
	m := managerWithUser(f, buf, "U1")

	m.dispatch("T1", frame{Type: "user_change", raw: []byte(`not json`)})
	m.dispatch("T1", frame{Type: "", raw: []byte(`{"no":"type"}`)})
	if evs := events(t, buf); len(evs) != 0 {
		t.Errorf("garbage produced events: %+v", evs)
	}
}

// A profile that changes during the session must not be served from memory for
// the rest of it.
func TestAChangedUserIsFetchedAgain(t *testing.T) {
	f := newFakeSlack(t)
	buf := newSafeBuf()
	m := managerWithUser(f, buf, "U1")

	l := m.get("T1")
	l.cache.putUser("U2", map[string]interface{}{"id": "U2", "name": "old-name"})
	if _, ok := l.cache.user("U2"); !ok {
		t.Fatal("the profile was not cached")
	}
	m.dispatch("T1", frame{Type: "user_change", raw: []byte(`{"type":"user_change","user":{"id":"U2","name":"new-name"}}`)})
	if _, ok := l.cache.user("U2"); ok {
		t.Error("the changed profile was still served from memory")
	}
}

// A renamed channel must not keep its old name in a cached page.
func TestARenamedChannelDropsItsPage(t *testing.T) {
	f := newFakeSlack(t)
	buf := newSafeBuf()
	m := managerWithUser(f, buf, "U1")

	l := m.get("T1")
	l.pages.put("C1", cachedPage{})
	if l.pages.count() != 1 {
		t.Fatal("the page was not cached")
	}
	m.dispatch("T1", frame{Type: "channel_rename", raw: []byte(`{"type":"channel_rename","channel":{"id":"C1","name":"new"}}`)})
	if l.pages.count() != 0 {
		t.Error("the renamed channel kept a cached page")
	}
}
