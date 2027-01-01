package main

import (
	"fmt"
	"testing"
	"time"
)

// The channel on screen must not be the first thing evicted. With four slots and
// insertion order alone, opening one more channel threw away the page the user
// was reading, and going back cost a Slack request for no reason.
func TestReadingAPageKeepsItCached(t *testing.T) {
	p := newPageCache()
	ttl := time.Minute
	for _, id := range []string{"C1", "C2", "C3", "C4"} {
		p.put(id, cachedPage{at: time.Now()})
	}
	if _, ok := p.get("C1", ttl); !ok {
		t.Fatal("C1 was not cached")
	}
	p.put("C5", cachedPage{at: time.Now()})
	if _, ok := p.get("C1", ttl); !ok {
		t.Error("the channel that was just read was evicted")
	}
	if _, ok := p.get("C2", ttl); ok {
		t.Error("the least recently read channel survived")
	}
	if p.count() > maxCachedChannels {
		t.Errorf("count = %d, over the cap", p.count())
	}
}

// A refreshed page is also a page in use.
func TestWritingAPageKeepsItCached(t *testing.T) {
	p := newPageCache()
	ttl := time.Minute
	for _, id := range []string{"C1", "C2", "C3", "C4"} {
		p.put(id, cachedPage{at: time.Now()})
	}
	p.put("C1", cachedPage{at: time.Now()})
	p.put("C5", cachedPage{at: time.Now()})
	if _, ok := p.get("C1", ttl); !ok {
		t.Error("C1 was rewritten and still evicted")
	}
	for i := 0; i < 40; i++ {
		id := fmt.Sprintf("X%d", i)
		p.put(id, cachedPage{at: time.Now()})
		p.get(id, ttl)
	}
	if len(p.order) > 4*maxCachedChannels {
		t.Errorf("order grew to %d entries", len(p.order))
	}
}
