package main

import (
	"os"
	"reflect"
	"regexp"
	"sort"
	"strings"
	"testing"
)

// docEventFields reads the `Name{field, field?}` list for one event out of
// protocol.md's event section. `channels[]` counts as `channels`.
func docEventFields(t *testing.T, raw, name string) []string {
	t.Helper()
	for _, line := range strings.Split(strings.ReplaceAll(raw, "\r\n", "\n"), "\n") {
		i := strings.Index(line, name+"{")
		if i < 0 {
			continue
		}
		open := i + len(name)
		end := strings.Index(line[open:], "}")
		if end < 0 {
			continue
		}
		var out []string
		for _, f := range strings.Split(line[open+1:open+end], ",") {
			f = strings.TrimSuffix(strings.TrimSpace(f), "?")
			f = strings.TrimSuffix(f, "[]")
			if f != "" {
				out = append(out, f)
			}
		}
		return out
	}
	t.Fatalf("protocol.md has no %s{...} list", name)
	return nil
}

// emittedKeys is every key any emit of one event puts in its payload. The payloads
// are maps built by hand at the emit site, so this is the only way to check the page
// against them: a field added at one emit and not to the page is a field no UI draws.
func emittedKeys(t *testing.T, src, event string) []string {
	t.Helper()
	re := regexp.MustCompile(`(?s)m\.emit\("` + regexp.QuoteMeta(event) + `", map\[string\]interface\{\}\{(.*?)\}\)`)
	keys := map[string]bool{}
	for _, m := range re.FindAllStringSubmatch(src, -1) {
		for _, k := range regexp.MustCompile(`"([a-z_]+)":`).FindAllStringSubmatch(m[1], -1) {
			keys[k[1]] = true
		}
	}
	if len(keys) == 0 {
		t.Fatalf("no emit of %q with a payload found in runtime.go", event)
	}
	out := make([]string, 0, len(keys))
	for k := range keys {
		out = append(out, k)
	}
	return out
}

// An event's payload is described once, in protocol.md, and built by hand in as many
// places as it is emitted. `channel_upsert` said `id`, `name`, `topic`, `is_member` and
// `archived`; opening a DM also sends `kind` and `users`, which no page mentioned, so a
// UI could not draw the DM it had just opened (entry 104).
func TestTheEventPayloadsMatchTheirEmits(t *testing.T) {
	docs, err := os.ReadFile("../docs/protocol.md")
	if err != nil {
		t.Skip("the docs are not next to this package:", err)
	}
	src, err := os.ReadFile("runtime.go")
	if err != nil {
		t.Fatalf("runtime.go: %v", err)
	}
	cases := []struct{ doc, event string }{
		{"ChannelUpsert", "channel_upsert"},
		{"ReadStateChanged", "read_state_changed"},
	}
	for _, c := range cases {
		got := docEventFields(t, string(docs), c.doc)
		want := emittedKeys(t, string(src), c.event)
		sort.Strings(got)
		sort.Strings(want)
		if !reflect.DeepEqual(got, want) {
			t.Errorf("%s: the page lists %v, the emits carry %v", c.doc, got, want)
		}
	}
}
