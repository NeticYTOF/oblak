package main

// Editing a message that is gone is the one of the three message_not_found sites where the answer is
// a real refusal: delete and react on a missing message are already treated as "already so", and a
// test holds that. An edit has nothing to be idempotent about, so it comes back as words.

import "testing"

func TestEditingAMessageThatIsGoneIsRefusedInWords(t *testing.T) {
	r := aConnectedRig(t)

	got := r.ask("edit", obj{"channel_id": "C2", "ts": "404.0", "text": "changed"})
	if got.OK {
		t.Fatalf("the fake edited a message it does not have")
	}
	if got.Error == nil || got.Error.Code != "message_not_found" {
		t.Fatalf("error = %+v, wanted message_not_found", got.Error)
	}
	if got.Error.Message != "that message is gone" {
		t.Fatalf("the reply says %q, so a person reads a code", got.Error.Message)
	}
	if got.Error.Fatal {
		t.Fatalf("a deleted message is not a reason to ask somebody to sign in again")
	}
}
