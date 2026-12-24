package main

import (
	"testing"
	"time"
)

// The page cache's eviction order must not grow with use: a channel opened and
// evicted over and over used to leave one order entry behind each time, so the
// pages stayed capped while the bookkeeping leaked.
func TestPageCacheOrderStaysBounded(t *testing.T) {
	p := newPageCache()
	for i := 0; i < 500; i++ {
		id := "C" + string(rune('a'+i%26)) + string(rune('a'+(i/26)%26))
		p.put(id, cachedPage{at: time.Now()})
		if n := len(p.pages); n > maxCachedChannels {
			t.Fatalf("pages = %d at step %d", n, i)
		}
	}
	p.mu.Lock()
	order, pages := len(p.order), len(p.pages)
	p.mu.Unlock()
	if order > 4*maxCachedChannels {
		t.Fatalf("order grew to %d with %d pages cached", order, pages)
	}
	if pages > maxCachedChannels {
		t.Fatalf("pages = %d", pages)
	}
	// and the cache still serves after a compaction
	p.put("fresh", cachedPage{at: time.Now()})
	if _, ok := p.get("fresh", time.Minute); !ok {
		t.Fatal("a fresh page was not served after compaction")
	}
}

func TestPageCacheServesWithinTTLAndExpires(t *testing.T) {
	p := newPageCache()
	cp := cachedPage{messages: []wireMessage{{TS: "1.0", Text: "hi"}}, at: time.Now()}
	p.put("C1", cp)

	if _, ok := p.get("C1", 45*time.Second); !ok {
		t.Fatal("want a hit inside the ttl")
	}
	if _, ok := p.get("C1", 0); ok {
		t.Fatal("want a miss once the ttl is zero")
	}
	if _, ok := p.get("C2", 45*time.Second); ok {
		t.Fatal("want a miss for an uncached channel")
	}
}

func TestPageCacheIsBounded(t *testing.T) {
	p := newPageCache()
	for i := 0; i < 50; i++ {
		p.put(string(rune('A'+i%26))+string(rune('a'+i/26)), cachedPage{at: time.Now()})
	}
	if n := p.len(); n > maxCachedChannels {
		t.Fatalf("cache holds %d pages, cap is %d", n, maxCachedChannels)
	}
}

func TestHistorySecondCallIsServedFromCache(t *testing.T) {
	f := newFakeSlack(t)
	m := managerWith(f, newSafeBuf())

	if _, err := m.history("T1", "C1", "", 0, "", ""); err != nil {
		t.Fatalf("first history: %v", err)
	}
	// Break the server: a cached answer must not need it.
	f.srv.Close()
	if _, err := m.history("T1", "C1", "", 0, "", ""); err != nil {
		t.Fatalf("second history should come from cache: %v", err)
	}
}
