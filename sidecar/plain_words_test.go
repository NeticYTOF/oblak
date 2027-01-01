package main

// Slack's code is not a sentence, and a raw one on the screen is our failure. Seven codes have
// wording of ours; the expectation here is written out rather than read from the table, because a
// test that asks the thing under test what it says proves nothing.

import "testing"

func TestTheCodesAPersonMeetsComeBackAsSentences(t *testing.T) {
	want := map[string]string{
		"no_text":           "that message is empty",
		"invalid_name":      "that name cannot be used here",
		"time_in_past":      "that time has already passed",
		"user_not_found":    "that person is not in this workspace",
		"thread_not_found":  "that thread is gone",
		"draft_not_found":   "that draft is gone",
		"channel_not_found": "that channel is not there, or you cannot see it",
		"draft_copy_left":   "the old draft is still there, so drafts holds two",
		"picture_too_large": "that file is too big to send",
		"no_cloud_drafts":   "this workspace does not keep drafts",
		"bad_args":          "that request was missing something",
	}
	for code, sentence := range want {
		if got := plain(code); got != sentence {
			t.Errorf("%s reads %q, wanted %q", code, got, sentence)
		}
	}

	// a code nobody has worded yet keeps Slack's own word rather than inventing a sentence
	if got := plain("some_future_code"); got != "some_future_code" {
		t.Errorf("an unknown code reads %q, wanted it left alone", got)
	}
}

func TestTheWordsReachTheReplyAndNotJustTheTable(t *testing.T) {
	r := aConnectedRig(t)

	got := r.ask("person", obj{"user_id": "U-NOT-HERE"})
	if got.Error == nil {
		t.Fatalf("no error at all")
	}
	if got.Error.Code != "user_not_found" {
		t.Fatalf("code = %q", got.Error.Code)
	}
	if got.Error.Message != "that person is not in this workspace" {
		t.Fatalf("the reply says %q, so a person reads a code", got.Error.Message)
	}
}
