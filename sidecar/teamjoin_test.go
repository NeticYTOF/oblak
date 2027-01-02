package main

import "testing"

// people caches an id Slack said it did not know. Somebody who joins after the
// session started was that id a moment ago, and without this stayed unknown for
// the rest of the session.
func TestAJoiningUserIsFetchedAgain(t *testing.T) {
	f := newFakeSlack(t)
	buf := newSafeBuf()
	m := managerWithUser(f, buf, "U1")
	l := m.get("T1")

	l.cache.putUser("U9", nil) // cached as an id Slack does not know
	m.dispatch("T1", frame{Type: "team_join", raw: []byte(`{"type":"team_join","user":{"id":"U9","name":"new-person"}}`)})
	if _, ok := l.cache.user("U9"); ok {
		t.Error("the joining user stayed cached as unknown")
	}
}
