package main

// `drafts.delete` is the draft failure a person will actually meet: a draft written on one device
// and sent from another is gone by the time the first one deletes it. The fake answers
// `draft_not_found` for it, and until now no test had ever asked.

import "testing"

func TestDeletingADraftThatIsAlreadyGoneSaysSoAndTheSessionSurvives(t *testing.T) {
	r := aConnectedRig(t)

	got := r.ask("delete_draft", obj{"draft_id": "D-NOT-HERE"})
	if got.OK {
		t.Fatalf("the fake deleted a draft it does not have")
	}
	if got.Error == nil {
		t.Fatalf("a refused delete carried no error at all")
	}
	if got.Error.Code != "draft_not_found" {
		t.Fatalf("code = %q, wanted draft_not_found", got.Error.Code)
	}
	if got.Error.Fatal {
		t.Fatalf("a draft that is already gone is not a reason to ask somebody to sign in again")
	}

	var here struct {
		Messages []wireMessage `json:"messages"`
	}
	r.must("history", obj{"channel_id": "C2"}, &here)
	if len(here.Messages) == 0 {
		t.Fatalf("the room after the refusal came back empty")
	}
}
