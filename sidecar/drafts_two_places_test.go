package main

// Two drafts can live in the same channel: one on the channel's own line and one inside a thread. The
// client now syncs both, so the sidecar has to hand them back told apart - a list where the thread
// draft came back as a channel draft would make the next sync edit the wrong one, and the person
// would watch a reply overwrite what they were writing to the channel.

import "testing"

func TestTwoDraftsInOneChannelComeBackToldApart(t *testing.T) {
	r := aConnectedRig(t)

	r.must("save_draft", obj{"channel_id": "C2", "text": "on the channel"}, nil)
	r.must("save_draft", obj{"channel_id": "C2", "thread_ts": "1700000000.000100", "text": "in a thread"}, nil)

	var list struct {
		Drafts []struct {
			ChannelID string `json:"channel_id"`
			ThreadTS  string `json:"thread_ts"`
			Text      string `json:"text"`
		} `json:"drafts"`
	}
	r.must("drafts", obj{}, &list)

	if len(list.Drafts) != 2 {
		t.Fatalf("%d drafts, wanted the two that were saved", len(list.Drafts))
	}
	threaded, plain := 0, 0
	for _, d := range list.Drafts {
		if d.ChannelID != "C2" {
			t.Fatalf("a draft came back in %q", d.ChannelID)
		}
		switch d.ThreadTS {
		case "":
			plain++
			if d.Text != "on the channel" {
				t.Fatalf("the channel draft says %q", d.Text)
			}
		case "1700000000.000100":
			threaded++
			if d.Text != "in a thread" {
				t.Fatalf("the thread draft says %q", d.Text)
			}
		default:
			t.Fatalf("a draft came back in thread %q", d.ThreadTS)
		}
	}
	if plain != 1 || threaded != 1 {
		t.Fatalf("%d channel drafts and %d thread drafts, wanted one of each", plain, threaded)
	}
}
