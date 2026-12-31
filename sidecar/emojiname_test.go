package main

import "testing"

// the picker's name and slack's name for one emoji are one reaction, and a tone is its own
// (review-log 730).
func TestTwoNamesForOneEmojiAreOneReaction(t *testing.T) {
	for _, tc := range []struct {
		a, b string
		same bool
	}{
		{"thumbsup", "+1", true},
		{"+1", "thumbsup", true},
		{"thumbsup::skin-tone-2", "+1::skin-tone-2", true},
		{"thumbsup::skin-tone-2", "+1", false},
		{"joy", "smile", false},
		{"koi", "koi", true},
		{"sign_of_the_horns", "the_horns", true},
	} {
		if got := sameEmoji(tc.a, tc.b); got != tc.same {
			t.Errorf("sameEmoji(%q, %q) = %v, want %v", tc.a, tc.b, got, tc.same)
		}
	}
	if got := canonEmoji("+1"); got != "thumbsup" {
		t.Errorf("canonEmoji(+1) = %q, want thumbsup", got)
	}
}

// an echo under the other name is put on the reaction the page already has, and does not become a
// second one beside it (review-log 730).
func TestAnEchoUnderTheOtherNameFindsTheReaction(t *testing.T) {
	rows := []wireMessage{{
		TS:        "5.0",
		Reactions: []wireReaction{{Name: "+1", Count: 1, Users: []string{"U2"}}},
	}}
	out, ok := withReaction(rows, "5.0", "thumbsup", "U1", true)
	if !ok {
		t.Fatal("the reaction was not found")
	}
	if n := len(out[0].Reactions); n != 1 {
		t.Fatalf("%d reactions on the row, want 1: %v", n, out[0].Reactions)
	}
	got := out[0].Reactions[0]
	if got.Name != "+1" || got.Count != 2 {
		t.Errorf("name %q count %d, want +1 and 2", got.Name, got.Count)
	}
	if len(got.Users) != 2 || got.Users[0] != "U2" || got.Users[1] != "U1" {
		t.Errorf("users %v, want [U2 U1]", got.Users)
	}
}
