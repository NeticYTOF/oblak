package main

// Two refusals that reach Slack rather than being caught here first: a person who is not in the
// workspace, and a thread root that is not there. Both are ordinary in a real workspace - a link
// to somebody who left, a message deleted while a thread was open - and both have to come back as
// the code Slack sent, without the session being treated as over.

import "testing"

func TestAPersonWhoIsNotThereIsSaidSoAndIsNotADeadSession(t *testing.T) {
	r := aConnectedRig(t)

	got := r.ask("person", obj{"user_id": "U-NOT-HERE"})
	if got.OK {
		t.Fatalf("the fake answered ok for a person it does not have")
	}
	if got.Error == nil || got.Error.Code != "user_not_found" {
		t.Fatalf("error = %+v, wanted user_not_found", got.Error)
	}
	if got.Error.Fatal {
		t.Fatalf("somebody who left is not a reason to ask anybody to sign in again")
	}
}

func TestAThreadRootThatIsNotThereIsSaidSoAndIsNotADeadSession(t *testing.T) {
	r := aConnectedRig(t)

	got := r.ask("thread", obj{"channel_id": "C2", "root_ts": "404.0"})
	if got.OK {
		t.Fatalf("the fake opened a thread it does not have")
	}
	if got.Error == nil || got.Error.Code != "thread_not_found" {
		t.Fatalf("error = %+v, wanted thread_not_found", got.Error)
	}
	if got.Error.Fatal {
		t.Fatalf("a deleted message is not a reason to ask anybody to sign in again")
	}
}
