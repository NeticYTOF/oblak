package main

// Presence arrives as its own socket event, was passed to the interface, and was never kept: a
// directory read after a reconnect had nothing to say about who was around, and the only way to
// learn was to ask about each person one at a time. These hold the two halves of keeping it - that a
// change is stored, and that an update which does not carry a presence does not wipe the one there.

import (
	"io"
	"testing"
)

func TestAPresenceIsStoredOnThePersonItIsAbout(t *testing.T) {
	w := newWorkspace(session{}, newConn(io.Discard))
	w.meet(wireUser{ID: "U1", Name: "alice"})

	w.setPresence("U1", "active")

	if got := w.users["U1"].Presence; got != "active" {
		t.Fatalf("presence = %q, wanted active", got)
	}
	// somebody never met is not created from a presence event alone
	w.setPresence("U-NEVER-MET", "active")
	if _, made := w.users["U-NEVER-MET"]; made {
		t.Fatalf("a presence event made a user record for somebody nobody has met")
	}
}

func TestAnUpdateWithoutAPresenceDoesNotWipeTheOneWeHave(t *testing.T) {
	w := newWorkspace(session{}, newConn(io.Discard))
	w.meet(wireUser{ID: "U1", Name: "alice"})
	w.setPresence("U1", "active")

	// the socket's user_change carries a profile and no presence, and it arrives every time
	// somebody edits their name or title
	w.meet(wireUser{ID: "U1", Name: "alice", Title: "Design"})

	if got := w.users["U1"].Presence; got != "active" {
		t.Fatalf("presence = %q after an update that did not carry one, wanted active kept", got)
	}
	if got := w.users["U1"].Title; got != "Design" {
		t.Fatalf("title = %q, so the update itself was lost", got)
	}
}

func TestADirectoryAnswerCarriesThePresenceTheSessionAlreadyKnows(t *testing.T) {
	w := newWorkspace(session{}, newConn(io.Discard))
	w.meet(wireUser{ID: "U1", Name: "alice"})
	w.setPresence("U1", "active")

	// users.list and the people search have no presence in them, so the answer brings none and
	// the store is what makes the directory able to say who is around
	if got := w.withPresence(wireUser{ID: "U1", Name: "alice"}); got.Presence != "active" {
		t.Fatalf("presence = %q, wanted the active the session already knew", got.Presence)
	}
	// an answer that does bring one keeps its own
	if got := w.withPresence(wireUser{ID: "U1", Presence: "away"}); got.Presence != "away" {
		t.Fatalf("presence = %q, wanted the answer's own away", got.Presence)
	}
	// and somebody never seen borrows nobody else's
	if got := w.withPresence(wireUser{ID: "U-OTHER"}); got.Presence != "" {
		t.Fatalf("presence = %q for somebody never seen", got.Presence)
	}
}
