package main

import (
	"os"
	"regexp"
	"sort"
	"strings"
	"testing"
)

// emittedEventsIn is every event name the code emits, from any file in the package.
func emittedEventsIn(t *testing.T, src string) map[string]bool {
	t.Helper()
	out := map[string]bool{}
	for _, m := range regexp.MustCompile(`[A-Za-z_][\w.]*\.emit\("([a-z_]+)"`).FindAllStringSubmatch(src, -1) {
		out[m[1]] = true
	}
	if len(out) < 10 {
		t.Fatalf("read only %d event names out of the source; the parser is wrong", len(out))
	}
	return out
}

// The frames table in sidecar-coverage.md says which socket frame becomes which UI
// event. A row naming an event the sidecar never emits is a UI waiting for something
// that will not arrive, and an event the sidecar emits that the file never mentions is
// one nobody writes a handler for.
func TestTheFramesTableNamesOnlyRealEvents(t *testing.T) {
	raw, err := os.ReadFile("../docs/sidecar-coverage.md")
	if err != nil {
		t.Skip("the docs are not next to this package:", err)
	}
	entries, err := os.ReadDir(".")
	if err != nil {
		t.Fatalf("readdir: %v", err)
	}
	var src []byte
	for _, e := range entries {
		n := e.Name()
		if e.IsDir() || !strings.HasSuffix(n, ".go") || strings.HasSuffix(n, "_test.go") {
			continue
		}
		b, err := os.ReadFile(n)
		if err != nil {
			t.Fatalf("%s: %v", n, err)
		}
		src = append(src, b...)
		src = append(src, '\n')
	}
	emitted := emittedEventsIn(t, string(src))

	doc := strings.ReplaceAll(string(raw), "\r\n", "\n")
	oneName := regexp.MustCompile("^`([a-z_0-9]+)`$")
	inCommands := false
	var frameEvents []string
	for _, line := range strings.Split(doc, "\n") {
		if strings.HasPrefix(line, "## ") {
			inCommands = line == "## Commands"
			continue
		}
		if !inCommands || !strings.HasPrefix(line, "|") {
			continue
		}
		cells := strings.Split(line, "|")
		if len(cells) < 4 || !strings.HasPrefix(strings.TrimSpace(cells[1]), "`") {
			continue
		}
		// A frames-table row has one backticked event name, or a dash, in its second
		// cell. A command row has a sentence there, which is how the two are told
		// apart without depending on the order the tables appear in.
		if m := oneName.FindStringSubmatch(strings.TrimSpace(cells[2])); m != nil {
			frameEvents = append(frameEvents, m[1])
		}
	}
	if len(frameEvents) < 4 {
		t.Fatalf("read only %d event names out of the frames table; the parser is wrong", len(frameEvents))
	}
	sort.Strings(frameEvents)
	for _, name := range frameEvents {
		if !emitted[name] {
			t.Errorf("the frames table names %q and nothing emits it", name)
		}
	}
	var undocumented []string
	for name := range emitted {
		if !strings.Contains(doc, "`"+name+"`") {
			undocumented = append(undocumented, name)
		}
	}
	sort.Strings(undocumented)
	for _, name := range undocumented {
		t.Errorf("the sidecar emits %q and sidecar-coverage.md never mentions it", name)
	}
}
