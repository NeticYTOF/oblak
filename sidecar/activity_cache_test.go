package main

// Activity is the one screen whose whole job is to be current, so a mention drops the held answer
// while Later keeps its minute. These hold the distinction, which is the whole point of having two
// functions instead of one.

import (
	"io"
	"testing"
	"time"
)

func TestAMentionDropsTheActivityAnswerAndLeavesLaterAlone(t *testing.T) {
	w := newWorkspace(session{}, newConn(io.Discard))
	w.activityOut, w.activityFor = obj{"held": true}, time.Now()
	w.savedOut, w.savedFor = obj{"held": true}, time.Now()

	w.forgetActivity()

	if w.activityOut != nil {
		t.Fatalf("Activity is still held after a mention")
	}
	if w.savedOut == nil {
		t.Fatalf("Later lost its minute because a mention arrived, and a saved message does not become urgent")
	}
}

func TestAMentionIsByIdOrByABroadcast(t *testing.T) {
	cases := []struct {
		text string
		want bool
	}{
		{"hey <@U1> look at this", true},
		{"hey <@U2> look at this", false},
		{"<!channel> standup in five", true},
		{"<!here> quick one", true},
		{"<!everyone> all hands", true},
		{"nothing is being asked of anybody", false},
		{"a <@U10> is not <@U1>", false},
	}
	for _, c := range cases {
		if got := mentionsMe(c.text, "U1"); got != c.want {
			t.Errorf("%q: %v, wanted %v", c.text, got, c.want)
		}
	}
}
