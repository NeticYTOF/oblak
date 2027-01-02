package main

import (
	"os"
	"path/filepath"
	"regexp"
	"strings"
	"testing"
)

// snakeCase turns the page's CamelCase event names into the names that go on the wire.
func snakeCase(name string) string {
	var b strings.Builder
	for i, r := range name {
		if r >= 'A' && r <= 'Z' {
			if i > 0 {
				b.WriteByte('_')
			}
			b.WriteRune(r - 'A' + 'a')
			continue
		}
		b.WriteRune(r)
	}
	return b.String()
}

// emittedEvents reads the event names out of the package's own source, so this test
// cannot agree with a copy of the list.
func emittedEvents(t *testing.T) map[string]bool {
	t.Helper()
	files, err := filepath.Glob("*.go")
	if err != nil {
		t.Fatal(err)
	}
	re := regexp.MustCompile(`emit\("([a-z_0-9]+)"`)
	out := map[string]bool{}
	for _, f := range files {
		if strings.HasSuffix(f, "_test.go") {
			continue
		}
		src, err := os.ReadFile(f)
		if err != nil {
			t.Fatal(err)
		}
		for _, m := range re.FindAllStringSubmatch(string(src), -1) {
			out[m[1]] = true
		}
	}
	return out
}

// The event block in protocol.md is what a UI subscribes to. An event it lists that
// nothing emits is a screen waiting for something that never arrives; this is the
// check that would have caught the three reply payloads entry 79 found in that list.
func TestTheProtocolOnlyNamesEventsThatAreEmitted(t *testing.T) {
	raw, err := os.ReadFile("../docs/protocol.md")
	if err != nil {
		t.Skip("the docs are not next to this package:", err)
	}
	emitted := emittedEvents(t)
	if len(emitted) < 10 {
		t.Fatalf("read only %d emitted events out of the source; the parser is wrong", len(emitted))
	}

	// Reply payloads an earlier version of the page listed as events. They are named
	// in the page's own note now, which is why they are allowed here.
	replyPayloads := map[string]bool{
		"channel_list_page": true,
		"history_page":      true,
		"thread_page":       true,
	}

	listed := 0
	for _, line := range strings.Split(string(raw), "\n") {
		m := regexp.MustCompile(`^\s{2}([A-Z][A-Za-z]+)\{`).FindStringSubmatch(line)
		if m == nil {
			continue
		}
		name := snakeCase(m[1])
		listed++
		if emitted[name] || replyPayloads[name] {
			continue
		}
		t.Errorf("protocol.md lists the event %q (%s) and nothing emits it", name, m[1])
	}
	if listed < 10 {
		t.Fatalf("read only %d event names out of protocol.md; the parser is wrong", listed)
	}
}
