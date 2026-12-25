package main

import (
	"os"
	"reflect"
	"sort"
	"testing"
)

// Channel and Unread are maps, not structs, so they are compared by their keys. The
// header reply adds pins and bookmarks to the channel row, which the page marks as
// header-only; everything else has to be on both sides.
func TestTheChannelAndUnreadBlocksMatchTheirRows(t *testing.T) {
	raw, err := os.ReadFile("../docs/protocol.md")
	if err != nil {
		t.Skip("the docs are not next to this package:", err)
	}
	got := docBlockFields(t, string(raw), "Channel")
	want := make([]string, 0, 12)
	for k := range channelRowOf(channelRow{}) {
		want = append(want, k)
	}
	want = append(want, "pins", "bookmarks")
	sort.Strings(got)
	sort.Strings(want)
	if !reflect.DeepEqual(got, want) {
		t.Errorf("the page lists %v, the channel row carries %v", got, want)
	}

	gotUnread := docBlockFields(t, string(raw), "Unread")
	wantUnread := structJSONNames(reflect.TypeOf(countItem{}))
	sort.Strings(gotUnread)
	sort.Strings(wantUnread)
	if !reflect.DeepEqual(gotUnread, wantUnread) {
		t.Errorf("the page lists %v for Unread, the counts row carries %v", gotUnread, wantUnread)
	}
}
