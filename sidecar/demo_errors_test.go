package main

// The fake answers eighteen of Slack's own error codes. Before this, only a few of them were ever
// reached through a command, and `channel_not_found` was not one: the code a real workspace hands
// out most often, for a channel that was archived or that the account cannot see. The client has to
// say which channel and stay alive, and it must not read as a dead session, because that is the one
// failure that asks somebody to sign in again.

import "testing"

func TestAChannelThatIsNotThereIsSaidSoAndIsNotADeadSession(t *testing.T) {
	r := aConnectedRig(t)

	got := r.ask("history", obj{"channel_id": "C-NOT-HERE"})
	if got.OK {
		t.Fatalf("the fake answered ok for a channel it does not have")
	}
	if got.Error == nil {
		t.Fatalf("a refused history carried no error at all")
	}
	if got.Error.Code != "channel_not_found" {
		t.Fatalf("code = %q, wanted channel_not_found", got.Error.Code)
	}
	if got.Error.Fatal {
		t.Fatalf("a missing channel is not a reason to ask somebody to sign in again")
	}

	// and the next command still works: one refused channel does not end the session
	var here struct {
		Messages []wireMessage `json:"messages"`
	}
	r.must("history", obj{"channel_id": "C2"}, &here)
	if len(here.Messages) == 0 {
		t.Fatalf("the room after the refusal came back empty")
	}
}
