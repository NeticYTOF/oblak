package main

import "testing"

// sawReply makes room by evicting the oldest thread nobody follows. If every
// entry could be followed, that loop would find nothing to evict and the table
// would grow past its cap for the life of the session. The two numbers are only
// correct together, so the relation between them is a test rather than a comment.
func TestTheFollowsCapLeavesRoomForTheReplyTable(t *testing.T) {
	if maxFollowedThreads >= maxThreadTimes {
		t.Fatalf("maxFollowedThreads %d must stay below maxThreadTimes %d, or the reply table cannot evict",
			maxFollowedThreads, maxThreadTimes)
	}
}
