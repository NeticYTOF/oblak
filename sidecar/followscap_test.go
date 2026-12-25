package main

import (
	"fmt"
	"testing"
)

// A follow is local and cheap, but it must not grow with the workspace: every
// thread answered in this session adds one.
func TestFollowedThreadsStayCapped(t *testing.T) {
	n := newNotifier()
	for i := 0; i < maxFollowedThreads+50; i++ {
		n.follow(threadKey("C1", fmt.Sprintf("%d.0", i)), true)
	}
	if got := len(n.followedThreads()); got > maxFollowedThreads {
		t.Errorf("following %d threads, cap is %d", got, maxFollowedThreads)
	}
	if len(n.followedThreads()) == 0 {
		t.Error("everything was dropped")
	}
	// unfollowing still works on one that is still there
	n.follow(threadKey("C1", "0.0"), false)
	for _, row := range n.followedThreads() {
		if row["root_ts"] == "0.0" {
			t.Error("unfollow did not remove the thread")
		}
	}
}
