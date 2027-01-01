package main

import (
	"fmt"
	"testing"
	"time"
)

// The diagnostics screen must describe what the code actually does.
func TestDiagnosticsNumbersMatchTheCaps(t *testing.T) {
	f := newFakeSlack(t)
	buf := newSafeBuf()
	m := managerWithUser(f, buf, "U1")

	got, err := m.diagnostics("T1")
	if err != nil {
		t.Fatalf("diagnostics: %v", err)
	}
	caps, _ := got["caps"].(map[string]interface{})
	if caps["page_cache_seconds"] != int(pageTTL.Seconds()) {
		t.Errorf("page_cache_seconds = %v, ttl is %v", caps["page_cache_seconds"], pageTTL.Seconds())
	}
	if caps["channels"] != maxCachedChannels || caps["messages_per_channel"] != maxMessagesPerCache {
		t.Errorf("caps = %+v", caps)
	}
}

// And the page cache must hold no more messages per channel than it advertises.
func TestAPageKeepsNoMoreMessagesThanTheCap(t *testing.T) {
	p := newPageCache()
	msgs := make([]wireMessage, maxMessagesPerCache+50)
	for i := range msgs {
		msgs[i] = wireMessage{TS: fmt.Sprintf("%d.0", i)}
	}
	p.put("C1", cachedPage{messages: msgs, at: time.Now()})
	cp, ok := p.get("C1", time.Minute)
	if !ok {
		t.Fatal("the page was not cached")
	}
	if len(cp.messages) > maxMessagesPerCache {
		t.Errorf("cached %d messages, cap is %d", len(cp.messages), maxMessagesPerCache)
	}
}
