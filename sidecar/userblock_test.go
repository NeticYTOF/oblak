package main

import (
	"os"
	"reflect"
	"sort"
	"testing"
)

// The User block is the profile card and the row `people` returns, so a field the
// page names and `personRow` does not build is a line on the card that is always
// blank, and one it builds and the page omits is one nobody draws. It was wrong:
// the page said `avatar_url`, `is_deleted` and a `status` object, and the row has
// `avatar`, `deleted` and two flat status fields, plus a `timezone` the page never
// mentioned (entry 98).
func TestTheUserBlockMatchesThePersonRow(t *testing.T) {
	raw, err := os.ReadFile("../docs/protocol.md")
	if err != nil {
		t.Skip("the docs are not next to this package:", err)
	}
	got := docBlockFields(t, string(raw), "User")
	row := personRow(userInfo{})
	want := make([]string, 0, len(row))
	for k := range row {
		want = append(want, k)
	}
	sort.Strings(got)
	sort.Strings(want)
	if !reflect.DeepEqual(got, want) {
		t.Errorf("the page lists %v, personRow builds %v", got, want)
	}
}
