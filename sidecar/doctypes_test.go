package main

import (
	"os"
	"reflect"
	"sort"
	"strings"
	"testing"
)

// docBlockFields reads a type block out of docs/protocol.md: the header line that
// starts with name, then every line under it that is indented, until a line that
// starts in column 0. The first token of an indented line is a field name, with a
// trailing "?" allowed.
func docBlockFields(t *testing.T, raw, name string) []string {
	t.Helper()
	lines := strings.Split(strings.ReplaceAll(raw, "\r\n", "\n"), "\n")
	var fields []string
	in := false
	for i, line := range lines {
		if !in {
			// A header is the name followed by a space or nothing, and the line
			// under it has to be a field: prose that happens to start with the
			// same word is not a type block.
			if strings.HasPrefix(line, name) && (len(line) == len(name) || line[len(name)] == ' ') &&
				i+1 < len(lines) && strings.HasPrefix(lines[i+1], "  ") {
				in = true
			}
			continue
		}
		if !strings.HasPrefix(line, "  ") {
			break
		}
		f := strings.TrimSuffix(strings.Fields(line)[0], "?")
		if f != "" {
			fields = append(fields, f)
		}
	}
	if len(fields) == 0 {
		t.Fatalf("no block named %q with fields under it in protocol.md", name)
	}
	return fields
}

// structJSONNames is the field names a struct actually puts on the wire.
func structJSONNames(t reflect.Type) []string {
	var names []string
	for i := 0; i < t.NumField(); i++ {
		tag := t.Field(i).Tag.Get("json")
		if tag == "" || tag == "-" {
			continue
		}
		names = append(names, strings.Split(tag, ",")[0])
	}
	return names
}

// A UI is written from the type blocks in protocol.md, so a field the page names
// and the sidecar does not send is a column that is always blank, and a field the
// sidecar sends and the page omits is one nobody draws. This compares the three
// blocks a message carries inside it against the structs that produce them; the
// file block was wrong for weeks - it described `bytes`, `kind`, `width`, `height`
// and `local`, and the sidecar sends `size` and `url` (entry 93).
func TestTheWireTypeBlocksMatchTheStructs(t *testing.T) {
	raw, err := os.ReadFile("../docs/protocol.md")
	if err != nil {
		t.Skip("the docs are not next to this package:", err)
	}
	cases := []struct {
		block string
		typ   reflect.Type
	}{
		{"Message", reflect.TypeOf(wireMessage{})},
		{"Section", reflect.TypeOf(sidebarSection{})},
		{"Draft", reflect.TypeOf(wireDraft{})},
		{"ThreadPage", reflect.TypeOf(threadPayload{})},
		{"WireFile", reflect.TypeOf(wireFile{})},
		{"WireCard", reflect.TypeOf(wireCard{})},
		{"WireReaction", reflect.TypeOf(wireReaction{})},
	}
	for _, c := range cases {
		got := docBlockFields(t, string(raw), c.block)
		want := structJSONNames(c.typ)
		sort.Strings(got)
		sort.Strings(want)
		if !reflect.DeepEqual(got, want) {
			t.Errorf("%s: the page lists %v, the struct sends %v", c.block, got, want)
		}
	}
}
