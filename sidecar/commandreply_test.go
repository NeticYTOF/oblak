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

// nameSwitchCommands is the part a map cannot give: client.go switches on the request name
// itself for the commands that are not workspace methods. The test below reads that file, so
// a case label added there without being added here fails, and a name left here after its
// case label went away fails too. queue.go has a switch on the event name and it is not this
// one: it keys the queue so a stale notice replaces the last one, it does not dispatch.
var nameSwitchCommands = []string{
	"connect",
	"hello",
	"login",
	"login_cancel",
	"logout",
	"session",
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
	raw, err := os.ReadFile("client.go")
	if err != nil {
		t.Fatalf("reading client.go: %v", err)
	}
	lines := strings.Split(strings.ReplaceAll(string(raw), "\r\n", "\n"), "\n")
	in := false
	seen := map[string]bool{}
	for _, line := range lines {
		if strings.TrimSpace(line) == "switch name {" {
			in = true
			continue
		}
		if in && strings.HasPrefix(line, "}") {
			break
		}
		if !in {
			continue
		}
		for _, c := range label.FindAllStringSubmatch(line, -1) {
			seen[c[1]] = true
		}
	}
	if len(seen) == 0 {
		t.Fatal("no case labels read out of client.go; the parser is wrong")
	}
	for name := range seen {
		if !nameSwitchHas(name) {
			t.Errorf("client.go switches on %q and nameSwitchCommands does not carry it", name)
		}
	}
	for _, name := range nameSwitchCommands {
		if !seen[name] {
			t.Errorf("nameSwitchCommands carries %q and client.go has no case for it", name)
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
