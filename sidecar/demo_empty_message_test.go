package main

// An empty message is refused by Slack, not by us: `send` puts the text in the form and posts it,
// so `no_text` is the answer that comes back. It has to arrive as words a person can act on rather
// than as the code, and it must not read as a session that ended.

import "testing"

func TestAnEmptyMessageIsRefusedInWordsAPersonCanRead(t *testing.T) {
	r := aConnectedRig(t)

	got := r.ask("send", obj{"channel_id": "C2", "text": "   "})
	if got.OK {
		t.Fatalf("the fake accepted a message with nothing in it")
	}
	if got.Error == nil {
		t.Fatalf("a refused send carried no error at all")
	}
	if got.Error.Code != "no_text" {
		t.Fatalf("code = %q, wanted Slack's no_text", got.Error.Code)
	}
	if got.Error.Message != "that message is empty" {
		t.Fatalf("the reply says %q, so a person reads a code", got.Error.Message)
	}
	if got.Error.Fatal {
		t.Fatalf("an empty message is not a reason to ask somebody to sign in again")
	}
}
