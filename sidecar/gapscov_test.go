package main

import (
	"os"
	"sort"
	"strings"
	"testing"
)

// backend-gaps.md is "spec surface by surface, against what the sidecar answers": a
// command the switch answers and that file never mentions is a surface with no verdict
// written down, which is how a UI author ends up asking whether something exists.
func TestEveryCommandHasAVerdictInTheGapsFile(t *testing.T) {
	raw, err := os.ReadFile("../docs/backend-gaps.md")
	if err != nil {
		t.Skip("the docs are not next to this package:", err)
	}
	doc := strings.ReplaceAll(string(raw), "\r\n", "\n")
	// Written down as not worth a row, with the reason: these are internal steps or
	// command-line verbs, not a surface a UI asks for.
	allowed := map[string]bool{
		"connect_all": true,
		"login":       true,
		"logout":      true,
	}
	var missing []string
	for _, c := range everyCommand() {
		if allowed[c] {
			continue
		}
		if !strings.Contains(doc, "`"+c+"`") {
			missing = append(missing, c)
		}
	}
	sort.Strings(missing)
	for _, c := range missing {
		t.Errorf("the switch answers %q and backend-gaps.md never mentions it", c)
	}
}
