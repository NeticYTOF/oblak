package main

import "testing"

// The kind is what the UI groups a heading by, so an unknown type lands in "other"
// rather than in a group it does not belong to.
func TestASectionSaysWhatKindItIs(t *testing.T) {
	cases := map[string]string{
		"standard":        "standard",
		"direct_messages": "dm",
		"stars":           "stars",
		"slack_connect":   "connect",
		"agents":          "agents",
		"something_new":   "other",
		"":                "other",
	}
	for in, want := range cases {
		if got := sectionKind(in); got != want {
			t.Errorf("sectionKind(%q) = %q, want %q", in, got, want)
		}
	}
}
