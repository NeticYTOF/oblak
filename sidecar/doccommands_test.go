package main

import (
	"os"
	"regexp"
	"testing"
)

// protocol.md is the page a UI is written from, so a command it names that the
// sidecar does not answer is a screen that fails on its first tap. This is the check
// that would have caught `logout` being listed next to `connect` (entry 78): it reads
// the command block out of the page and compares it with the commands the switch
// answers.
func TestTheProtocolOnlyNamesCommandsThatExist(t *testing.T) {
	raw, err := os.ReadFile("../docs/protocol.md")
	if err != nil {
		t.Skip("the docs are not next to this package:", err)
	}
	// The names are the first token of a line inside the commands section, and the
	// alias that follows "also" on the same line.
	named := map[string]bool{}
	inBlock := false
	for _, line := range regexp.MustCompile(`\r?\n`).Split(string(raw), -1) {
		if line == "## 2. Commands" {
			inBlock = true
			continue
		}
		if inBlock && line == "```" && len(named) > 0 {
			inBlock = false
		}
		if !inBlock {
			continue
		}
		if m := regexp.MustCompile(`^\s*([a-z_0-9]+)\{`).FindStringSubmatch(line); m != nil {
			named[m[1]] = true
		}
		for _, a := range regexp.MustCompile(`also ([a-z_0-9]+)`).FindAllStringSubmatch(line, -1) {
			named[a[1]] = true
		}
	}
	if len(named) < 20 {
		t.Fatalf("read only %d command names out of protocol.md; the parser is wrong", len(named))
	}

	known := map[string]bool{}
	for _, c := range everyCommand() {
		known[c] = true
	}
	// The two the page says are command-line verbs.
	known["login"] = true
	known["logout"] = true

	for name := range named {
		if !known[name] {
			t.Errorf("protocol.md lists %q and the switch does not answer it", name)
		}
	}
}
