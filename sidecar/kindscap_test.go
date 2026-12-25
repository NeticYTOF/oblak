package main

import (
	"fmt"
	"testing"
)

// The cap the diagnostics screen advertises has to be the cap that applies. This
// map learns one entry per channel ever opened, which is the workspace growing in
// the sidecar's memory, the one thing memory.md rule 8 forbids.
func TestLearnedChannelKindsStayCapped(t *testing.T) {
	f := newFakeSlack(t)
	buf := newSafeBuf()
	m := managerWithUser(f, buf, "U1")
	l := m.get("T1")

	for i := 0; i < maxCachedChannelIDs+50; i++ {
		l.setChannelKind(fmt.Sprintf("C%d", i), "dm")
	}
	l.kindMu.Lock()
	n := len(l.kinds)
	l.kindMu.Unlock()
	if n > maxCachedChannelIDs {
		t.Errorf("kinds = %d, cap is %d", n, maxCachedChannelIDs)
	}
	if n == 0 {
		t.Error("everything was evicted")
	}
}
