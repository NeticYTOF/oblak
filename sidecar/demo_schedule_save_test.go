package main

// Two refusals and one non-refusal, all three from the fake's own conditions rather than from a
// guess: a scheduled time that has passed, and saving something that is already saved. The second
// is the interesting one - "already so" is not a failure, and a client that reports it as one
// teaches a person to distrust a thing that worked.

import "testing"

func TestAScheduledTimeThatHasPassedIsRefusedInWords(t *testing.T) {
	r := aConnectedRig(t)

	got := r.ask("schedule", obj{"channel_id": "C2", "text": "later", "at": 1})
	if got.OK {
		t.Fatalf("the fake accepted a time in 1970")
	}
	if got.Error == nil || got.Error.Code != "time_in_past" {
		t.Fatalf("error = %+v, wanted time_in_past", got.Error)
	}
	if got.Error.Message != "that time has already passed" {
		t.Fatalf("the reply says %q", got.Error.Message)
	}
}

func TestSavingWhatIsAlreadySavedIsNotAFailure(t *testing.T) {
	r := aConnectedRig(t)

	var here struct {
		Messages []wireMessage `json:"messages"`
	}
	r.must("history", obj{"channel_id": "C2"}, &here)
	if len(here.Messages) == 0 {
		t.Fatalf("no message to save")
	}
	at := obj{"channel_id": "C2", "ts": here.Messages[0].TS}

	r.must("save", at, nil)
	if second := r.ask("save", at); !second.OK {
		t.Fatalf("saving what is already saved came back as a failure: %+v", second.Error)
	}
}
