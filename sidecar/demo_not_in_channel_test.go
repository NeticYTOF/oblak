package main

// Posting into a channel we are not in is ordinary: a public channel you can see in the directory
// and have never joined. The fake raises not_in_channel for it and no test had ever asked. The
// channel is found from the sidebar rather than written down, so the test cannot rot when the demo's
// seeds change - and if the demo ever stops seeding a channel we are not in, it says so and skips
// instead of passing quietly.

import "testing"

func TestPostingIntoAChannelWeAreNotInIsRefusedInWords(t *testing.T) {
	r := aConnectedRig(t)

	var list struct {
		Channels []struct {
			ID       string `json:"id"`
			Name     string `json:"name"`
			IsMember *bool  `json:"is_member"`
		} `json:"channels"`
	}
	r.must("sidebar", obj{}, &list)

	away := ""
	for _, ch := range list.Channels {
		if ch.IsMember != nil && !*ch.IsMember {
			away = ch.ID
			break
		}
	}
	if away == "" {
		t.Skip("the demo seeds no channel we are not in, so this refusal cannot be reached here")
	}

	got := r.ask("send", obj{"channel_id": away, "text": "hello"})
	if got.OK {
		t.Fatalf("the fake accepted a message into %s, which we are not in", away)
	}
	if got.Error == nil || got.Error.Code != "not_in_channel" {
		t.Fatalf("error = %+v, wanted not_in_channel", got.Error)
	}
	if got.Error.Message != "you are not in that channel" {
		t.Fatalf("the reply says %q, so a person reads a code", got.Error.Message)
	}
}
