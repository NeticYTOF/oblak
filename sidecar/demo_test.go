package main

// The fake's cursor, checked on its own: the client reads `response_metadata.next_cursor` from
// these three answers, and a fake that never sends one cannot show a caller that stopped paging.

import (
	"net/url"
	"testing"
)

func TestTheFakePagesTheWaySlacksCursorDoes(t *testing.T) {
	all := make([]int, 250)
	for i := range all {
		all[i] = i
	}

	first, next := page(all, url.Values{}, 100)
	if len(first) != 100 || first[0] != 0 || first[99] != 99 || next != "100" {
		t.Fatalf("first page: %d items, next %q", len(first), next)
	}
	second, next2 := page(all, url.Values{"cursor": {"100"}}, 100)
	if len(second) != 100 || second[0] != 100 || next2 != "200" {
		t.Fatalf("second page: %d items, first %d, next %q", len(second), second[0], next2)
	}
	last, next3 := page(all, url.Values{"cursor": {"200"}}, 100)
	if len(last) != 50 || next3 != "" {
		t.Fatalf("last page: %d items, next %q, wanted the rest and no cursor", len(last), next3)
	}
	// a cursor past the end is an empty page, not a panic
	over, next4 := page(all, url.Values{"cursor": {"999"}}, 100)
	if len(over) != 0 || next4 != "" {
		t.Fatalf("past the end: %d items, next %q", len(over), next4)
	}
	// and one that is not a number starts at the beginning rather than failing
	junk, _ := page(all, url.Values{"cursor": {"not-a-cursor"}}, 10)
	if len(junk) != 10 || junk[0] != 0 {
		t.Fatalf("a cursor that is not a number gave %d items", len(junk))
	}
}
