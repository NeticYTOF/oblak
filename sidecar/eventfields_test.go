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

// emittedKeys is every key any emit of one event puts in its payload, across every
// file in the package. The payloads are maps built by hand at the emit site, so this
// is the only way to check the page against them: a field added at one emit and not to
// the page is a field no UI draws.
func emittedKeys(t *testing.T, src, event string) []string {
	t.Helper()
	q := regexp.QuoteMeta(event)
	keys := map[string]bool{}
	addKeys := func(body string) {
		for _, k := range regexp.MustCompile(`"([a-z_]+)":`).FindAllStringSubmatch(body, -1) {
			keys[k[1]] = true
		}
	}
	// Written out at the emit site.
	inline := regexp.MustCompile(`(?s)[A-Za-z_][\w.]*\.emit\("` + q + `", map\[string\](interface\{\}|string)\{(.*?)\}\)`)
	for _, m := range inline.FindAllStringSubmatch(src, -1) {
		addKeys(m[2])
	}
	// Built in a variable first, and added to before the emit - which is how
	// message_changed sends its subtype and its new text.
	byVar := regexp.MustCompile(`[A-Za-z_][\w.]*\.emit\("` + q + `",\s*([A-Za-z_]\w*)\)`)
	for _, m := range byVar.FindAllStringSubmatch(src, -1) {
		name := regexp.QuoteMeta(m[1])
		lit := regexp.MustCompile(`(?s)\b` + name + `\s*:?=\s*map\[string\]interface\{\}\{(.*?)\n\s*\}`)
		for _, l := range lit.FindAllStringSubmatch(src, -1) {
			addKeys(l[1])
		}
		for _, k := range regexp.MustCompile(`\b`+name+`\["([a-z_]+)"\]\s*=`).FindAllStringSubmatch(src, -1) {
			keys[k[1]] = true
		}
	}
	if len(keys) == 0 {
		t.Fatalf("no emit of %q with a payload found in the package", event)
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
// UI could not draw the DM it had just opened (entry 104). `send_result` sends a `ts`
// and an `error` the page never listed, and `session` carries the four fields the
// workspace picker draws from.
func TestTheEventPayloadsMatchTheirEmits(t *testing.T) {
	docs, err := os.ReadFile("../docs/protocol.md")
	if err != nil {
		t.Skip("the docs are not next to this package:", err)
	}
	// Every file in the package, not only runtime.go: sessions.go emits `session`
	// with the reason a session died, and ipc.go emits `hello`.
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
	cases := []struct{ doc, event string }{
		{"Session", "session"},
		{"ChannelUpsert", "channel_upsert"},
		{"MessageChanged", "message_changed"},
		{"MessageDeleted", "message_deleted"},
		{"ReactionsChanged", "reactions_changed"},
		{"ReactionsSettled", "reactions_settled"},
		{"ReadStateChanged", "read_state_changed"},
		{"TypingStart", "typing_start"},
		{"PresenceChanged", "presence_changed"},
		{"ThreadUpsert", "thread_upsert"},
		{"SendResult", "send_result"},
		{"UploadProgress", "upload_progress"},
		{"UploadFailed", "upload_failed"},
		{"Hello", "hello"},
		{"Error", "error"},
		{"UserUpsert", "user_upsert"},
		{"MembersChanged", "members_changed"},
		{"Notify", "notify"},
		{"SaveProgress", "save_progress"},
		{"RateLimited", "rate_limited"},
		// MessageNew is the one event left out: its payload is built by marshalling
		// the wireMessage struct, so the page's "every field of Message" is already
		// kept true by the Message block's own diff.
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
