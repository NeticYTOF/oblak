package main

import "testing"

// The feed names messages and the card lists channels, so the fold is where the two meet.
// Every expectation here is written out: a value read back from the thing it checks would
// pass whether the fold works or not.
func TestTheActivityFoldPutsEachMessageOnItsChannel(t *testing.T) {
	kept := []wireMessage{
		{TS: "10.0"},
		{TS: "11.0"},
		{TS: "12.0", ThreadTS: "10.0"},
		{TS: "13.0"},
	}
	why := map[string]string{
		"10.0": "mentioned you",
		"11.0": "replied",
		"12.0": "replied",
		"13.0": "<@U2> reacted :tada:",
	}
	where := map[string]string{
		"10.0": "C1",
		"11.0": "C2",
		"12.0": "C1",
		// 13.0 has no channel: the fold must drop it rather than invent one
	}

	channels, threads, mentions := foldActivity(kept, why, where)

	if len(channels) != 2 {
		t.Fatalf("channels = %+v, wanted two", channels)
	}
	if channels[0].ChannelID != "C1" || channels[0].Mentions != 1 || channels[0].LastTS != "10.0" {
		t.Errorf("first channel = %+v, wanted C1 with one mention and last_ts 10.0", channels[0])
	}
	if channels[1].ChannelID != "C2" || channels[1].Mentions != 0 || channels[1].LastTS != "11.0" {
		t.Errorf("second channel = %+v, wanted C2 with no mention and last_ts 11.0", channels[1])
	}
	if len(threads) != 1 || threads[0].ChannelID != "C1" || threads[0].RootTS != "10.0" || threads[0].LastTS != "12.0" {
		t.Fatalf("threads = %+v, wanted one row for C1 rooted at 10.0 with 12.0 newest", threads)
	}
	if mentions != 1 {
		t.Errorf("mentions = %d, wanted 1: a reaction is a reason but it is not a mention", mentions)
	}
}

// A channel that appears twice takes the newest message, not the last one the feed happened to
// return: the feed is newest-first for some item types and not others.
func TestTheActivityFoldKeepsTheNewestMessagePerChannel(t *testing.T) {
	kept := []wireMessage{{TS: "20.0"}, {TS: "22.0"}, {TS: "21.0"}}
	where := map[string]string{"20.0": "C9", "21.0": "C9", "22.0": "C9"}

	channels, threads, mentions := foldActivity(kept, map[string]string{}, where)

	if len(channels) != 1 {
		t.Fatalf("channels = %+v, wanted one", channels)
	}
	if channels[0].LastTS != "22.0" {
		t.Errorf("last_ts = %q, wanted 22.0", channels[0].LastTS)
	}
	if len(threads) != 0 || mentions != 0 {
		t.Errorf("threads = %+v mentions = %d, wanted neither", threads, mentions)
	}
}
