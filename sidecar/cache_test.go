package main

import (
	"testing"
	"time"
)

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
