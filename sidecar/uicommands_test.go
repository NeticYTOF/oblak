package main

import (
	"os"
	"regexp"
	"strings"
	"testing"
)

// docs/ui-spec.md is the page a UI is written against, and a command with no row on it is a
// command nobody can find - the same failure as a command with no handler, one step earlier.
// This check exists because the surface grows: every name the switch answers has to have a
// row, and the row is what says which screen asks for it.
func TestEveryCommandHasARowInTheSpec(t *testing.T) {
	raw, err := os.ReadFile("../docs/ui-spec.md")
	if err != nil {
		t.Skip("the docs are not next to this package:", err)
	}
	doc := strings.ReplaceAll(string(raw), "\r\n", "\n")
	// Only the commands section: the spec has other tables whose first cells are palette
	// tokens and colours, and their shape looks the same.
	const heading = "## commands and the surface that asks for them"
	start := strings.Index(doc, heading)
	if start < 0 {
		t.Fatalf("ui-spec.md has no %q section", heading)
	}
	cell := regexp.MustCompile("^\\| `([a-z_0-9]+)`")
	named := map[string]bool{}
	inTable := false
	for _, line := range strings.Split(doc[start:], "\n") {
		if strings.HasPrefix(line, "| `") {
			inTable = true
			if m := cell.FindStringSubmatch(line); m != nil {
				named[m[1]] = true
			}
			continue
		}
		if inTable && !strings.HasPrefix(line, "|") {
			break
		}
	}
	if len(named) < 20 {
		t.Fatalf("read only %d commands out of the spec's table; the parser is wrong", len(named))
	}
	// The command-line verbs are documented under Command line, and connect_all is answered
	// by the switch but left out of everyCommand() for its own reason.
	allowed := map[string]bool{"login": true, "logout": true, "connect_all": true}
	for _, c := range everyCommand() {
		if allowed[c] {
			continue
		}
		if !named[c] {
			t.Errorf("the switch answers %q and docs/ui-spec.md has no row for it", c)
		}
	}
}
