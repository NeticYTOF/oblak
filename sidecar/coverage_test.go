package main

import (
	"os"
	"regexp"
	"sort"
	"strings"
	"testing"
)

// docs/sidecar-coverage.md is the table a UI is written against and the one the next
// session reads first: every command, the Slack method behind it and the events it
// answers with. Nothing checked it, so a command added to the switch and forgotten
// there was a command nobody could find - and a row naming a command that no longer
// exists sends a UI looking for a reply that never comes.
func TestTheCoverageTableListsEveryCommand(t *testing.T) {
	raw, err := os.ReadFile("../docs/sidecar-coverage.md")
	if err != nil {
		t.Skip("the docs are not next to this package:", err)
	}
	cell := regexp.MustCompile("`([a-z_0-9]+)`")
	named := map[string]bool{}
	// Only the Commands section: the socket-frame table and the error-code table
	// below it name Slack's things, not ours, and their first cells look the same.
	inCommands, inTable := false, false
	for _, line := range strings.Split(strings.ReplaceAll(string(raw), "\r\n", "\n"), "\n") {
		if strings.HasPrefix(line, "## ") {
			inCommands = line == "## Commands"
			inTable = false
			continue
		}
		if !inCommands {
			continue
		}
		// The command table is the first table in the section; the socket frames
		// have a table of their own further down, with names that are Slack's.
		if !strings.HasPrefix(line, "|") {
			if inTable {
				break
			}
			continue
		}
		inTable = true
		// Only the first cell: a command's row names it there, and later cells name
		// Slack methods, which are not ours to check.
		first := strings.SplitN(line, "|", 3)
		if len(first) < 2 {
			continue
		}
		for _, m := range cell.FindAllStringSubmatch(first[1], -1) {
			named[m[1]] = true
		}
	}
	if len(named) < 20 {
		t.Fatalf("read only %d command names out of the coverage table; the parser is wrong", len(named))
	}
	known := map[string]bool{}
	for _, c := range everyCommand() {
		known[c] = true
	}
	// The two command-line verbs are documented under "Command line" rather than as
	// commands, and `connect_all` is answered by the switch but left out of
	// everyCommand() for its own reason (see commandreply_test.go).
	known["login"] = true
	known["logout"] = true
	known["connect_all"] = true
	required := make([]string, 0, len(everyCommand()))
	for _, c := range everyCommand() {
		if c != "login" {
			required = append(required, c)
		}
	}
	for _, name := range required {
		if !named[name] {
			t.Errorf("the switch answers %q and the coverage table has no row for it", name)
		}
	}
	var extra []string
	for name := range named {
		if !known[name] {
			extra = append(extra, name)
		}
	}
	sort.Strings(extra)
	for _, name := range extra {
		t.Errorf("the coverage table has a row for %q, which the switch does not answer", name)
	}
}
