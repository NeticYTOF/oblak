package main

// A person who cannot be fetched is asked for once, not once per page that names them.
// See docs/audits.md 21.

import "testing"

func howManyCalls(all []posted, method string) int {
	n := 0
	for _, call := range all {
		if call.method == method {
			n++
		}
	}
	return n
}

func TestAPersonWhoCannotBeFetchedIsNotAskedForAgainOnEveryPage(t *testing.T) {
	srv, seen := aSlackThatAnswers(t, map[string]string{
		"users.info": `{"ok":false,"error":"user_not_found"}`,
	})
	w := aWorkspaceFor(srv.URL)

	w.know("U404")
	w.know("U404") // the next page names the same person
	if got := howManyCalls(seen(), "users.info"); got != 1 {
		t.Fatalf("users.info was asked %d times for one person who cannot be found, wanted once", got)
	}

	// and it is not forever: once the wait is over the person is asked for again
	was := lookAgain
	lookAgain = 0
	defer func() { lookAgain = was }()
	w.know("U404")
	if got := howManyCalls(seen(), "users.info"); got != 2 {
		t.Fatalf("users.info was asked %d times after the wait was over, wanted twice", got)
	}
}

func TestAPersonWhoArrivesAnotherWayIsNotHeldBackByAnOldMiss(t *testing.T) {
	srv, seen := aSlackThatAnswers(t, map[string]string{
		"users.info": `{"ok":false,"error":"user_not_found"}`,
	})
	w := aWorkspaceFor(srv.URL)

	w.know("U7")
	w.meet(wireUser{ID: "U7", Name: "seven"})
	if _, ok := w.user("U7"); !ok {
		t.Fatal("the person who arrived by another route was not kept")
	}
	w.know("U7")
	if got := howManyCalls(seen(), "users.info"); got != 1 {
		t.Fatalf("users.info was asked %d times after the person had already arrived", got)
	}
}
