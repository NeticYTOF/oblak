package main

// The delete that follows an edit is guarded with the stamp the draft was last seen at. That stamp
// has to survive the whole way: from the drafts answer, through the wire draft, to the client that
// passes it back. Until now it survived none of them, and the guard applied nowhere.

import (
	"strconv"
	"testing"
)

func TestADraftCarriesTheStampItsDeleteIsGuardedWith(t *testing.T) {
	r := aConnectedRig(t)

	r.must("save_draft", obj{"channel_id": "C2", "text": "half a thought"}, nil)

	var list struct {
		Drafts []struct {
			ID string `json:"id"`
			TS string `json:"ts"`
		} `json:"drafts"`
	}
	r.must("drafts", obj{}, &list)
	if len(list.Drafts) == 0 {
		t.Fatalf("no drafts after saving one")
	}
	if list.Drafts[0].TS == "" {
		t.Fatalf("the draft came back with no stamp, so the delete after an edit is unguarded")
	}
	if _, err := strconv.ParseInt(list.Drafts[0].TS, 10, 64); err != nil {
		t.Fatalf("the stamp is %q, which is not a time", list.Drafts[0].TS)
	}
}
