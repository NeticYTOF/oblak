package main

import (
	"bufio"
	"encoding/json"
	"net/http"
	"net/http/httptest"
	"os"
	"regexp"
	"sort"
	"strings"
	"testing"
)

// everyCommand is every name the switch answers, derived from the switch itself rather
// than written out. It used to be a hand list, and a hand list goes out of date without
// saying so: it ended up missing 34 names the map dispatches and carrying 28 that nothing
// dispatches, while two tests kept passing over the surface it described.
func everyCommand() []string {
	names := make([]string, 0, len(commands)+len(nameSwitchCommands))
	for name := range commands {
		names = append(names, name)
	}
	names = append(names, nameSwitchCommands...)
	sort.Strings(names)
	return names
}

// nameSwitchCommands is the part a map cannot give: the socket switches on the request
// name itself in client.go and queue.go. The test below reads those two files, so a case
// label added there without being added here fails, and a name left here after its case
// label went away fails too.
var nameSwitchCommands = []string{
	"connect",
	"hello",
	"login",
	"login_cancel",
	"logout",
	"presence",
	"session",
	"stale",
	"user_upsert",
}

func nameSwitchHas(name string) bool {
	for _, n := range nameSwitchCommands {
		if n == name {
			return true
		}
	}
	return false
}

func TestTheNameSwitchCommandsAreTheOnesInTheSwitch(t *testing.T) {
	label := regexp.MustCompile(`case "([a-z_]+)"`)
	seen := map[string]bool{}
	for _, file := range []string{"client.go", "queue.go"} {
		raw, err := os.ReadFile(file)
		if err != nil {
			t.Fatalf("reading %s: %v", file, err)
		}
		lines := strings.Split(strings.ReplaceAll(string(raw), "\r\n", "\n"), "\n")
		in := false
		for _, line := range lines {
			if strings.TrimSpace(line) == "switch name {" {
				in = true
				continue
			}
			if in && strings.HasPrefix(line, "}") {
				in = false
				continue
			}
			if !in {
				continue
			}
			for _, c := range label.FindAllStringSubmatch(line, -1) {
				seen[c[1]] = true
			}
		}
	}
	for name := range seen {
		if !nameSwitchHas(name) {
			t.Errorf("the socket switches on %q and nameSwitchCommands does not carry it", name)
		}
	}
	for _, name := range nameSwitchCommands {
		if !seen[name] {
			t.Errorf("nameSwitchCommands carries %q and neither switch has a case for it", name)
		}
	}
}

// No command may leave the UI waiting. Each has to answer exactly one reply - ok or
// not - even when it is given nothing at all, because a reply that never comes is a
// screen that spins forever and a person who cannot tell whether the client is broken
// or slow.
func TestEveryCommandAnswersExactlyOneReply(t *testing.T) {
	// Anything Slack-shaped answers ok, and the socket points at a dead local port,
	// so nothing here reaches the network.
	srv := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		w.Header().Set("Content-Type", "application/json")
		_, _ = w.Write([]byte(`{"ok":true,"members":[],"channels":[],"ims":[],"mpims":[],"messages":[],"files":[],"drafts":[],"items":[]}`))
	}))
	defer srv.Close()
	oldBase := wsBaseNow()
	setWSBase("ws://127.0.0.1:1")
	t.Cleanup(func() { setWSBase(oldBase) })

	for _, name := range everyCommand() {
		buf := newSafeBuf()
		c := newConn(buf)
		s := newServer(c)
		s.m.sessions["T1"] = &live{
			rec:   session{TeamID: "T1", Token: "xoxc-t", Cookie: "d=c", UserID: "U1"},
			api:   newAPI(srv.URL+"/api", "xoxc-t", "d=c"),
			cache: newCache(),
			pages: newPageCache(),
			state: "live",
		}

		s.handle(command{Kind: "cmd", ID: 1, Cmd: name})

		replies := 0
		sc := bufio.NewScanner(strings.NewReader(buf.String()))
		for sc.Scan() {
			var v map[string]interface{}
			if err := json.Unmarshal(sc.Bytes(), &v); err != nil {
				t.Fatalf("%s wrote a line that is not json: %q", name, sc.Text())
			}
			if v["kind"] == "reply" {
				replies++
			}
		}
		if replies != 1 {
			t.Errorf("%s answered %d replies, want exactly 1 (output: %s)", name, replies, buf.String())
		}
		s.m.closeAll()
	}
}
