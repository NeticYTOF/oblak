package main

// The whole way: a command line in, Slack's api and socket in the middle, the
// reply and the events out.

import (
	"bufio"
	"encoding/json"
	"io"
	"os"
	"strconv"
	"path/filepath"
	"strings"
	"testing"
	"time"
)

type line struct {
	Kind  string          `json:"kind"`
	ID    uint64          `json:"id"`
	OK    bool            `json:"ok"`
	Event string          `json:"event"`
	Data  json.RawMessage `json:"data"`
	Error *wireError      `json:"error"`
}

type rig struct {
	t     *testing.T
	in    io.WriteCloser
	lines chan line
	early []line
	id    uint64
	raw   strings.Builder
}

func newRig(t *testing.T) (*rig, *demoSlack) {
	t.Helper()
	fake, err := startDemo(false)
	if err != nil {
		t.Fatal(err)
	}
	inR, inW := io.Pipe()
	outR, outW := io.Pipe()
	c := newConn(outW)
	k := newClient(c)
	fake.wire(k)
	r := &rig{t: t, in: inW, lines: make(chan line, 1000)}
	ended := make(chan struct{})
	go func() { defer close(ended); _ = serve(inR, c, k); outW.Close() }()
	go func() {
		sc := bufio.NewScanner(outR)
		sc.Buffer(nil, maxLineBytes)
		for sc.Scan() {
			var l line
			_ = json.Unmarshal(sc.Bytes(), &l)
			if strings.Contains(sc.Text(), demoToken) || strings.Contains(sc.Text(), "d=demo") {
				l.Event = "LEAK"
			}
			r.lines <- l
		}
		close(r.lines)
	}()
	t.Cleanup(func() {
		inW.Close()
		select {
		case <-ended:
		case <-time.After(5 * time.Second):
			t.Error("the sidecar did not end when its input did")
		}
		fake.close()
	})
	return r, fake
}

func (r *rig) wait(what string, is func(line) bool) line {
	r.t.Helper()
	for i, l := range r.early {
		if is(l) {
			r.early = append(r.early[:i:i], r.early[i+1:]...)
			return l
		}
	}
	late := time.After(5 * time.Second)
	for {
		select {
		case l := <-r.lines:
			if l.Event == "LEAK" {
				r.t.Fatal("the token or the cookie went over the pipe")
			}
			if is(l) {
				return l
			}
			r.early = append(r.early, l)
		case <-late:
			r.t.Fatalf("no %s", what)
		}
	}
}

func (r *rig) ask(cmd string, in obj) line {
	r.t.Helper()
	r.id++
	id := r.id
	b, _ := json.Marshal(obj{"kind": "cmd", "id": id, "cmd": cmd, "args": in})
	if _, err := r.in.Write(append(b, '\n')); err != nil {
		r.t.Fatal(err)
	}
	return r.wait("reply to "+cmd, func(l line) bool { return l.Kind == "reply" && l.ID == id })
}

func (r *rig) must(cmd string, in obj, out interface{}) {
	r.t.Helper()
	l := r.ask(cmd, in)
	if !l.OK {
		r.t.Fatalf("%s: %+v", cmd, l.Error)
	}
	if out != nil {
		if err := json.Unmarshal(l.Data, out); err != nil {
			r.t.Fatalf("%s: %v", cmd, err)
		}
	}
}

func (r *rig) event(name, has string) line {
	r.t.Helper()
	return r.wait("event "+name+" with "+has, func(l line) bool {
		return l.Event == name && strings.Contains(string(l.Data), has)
	})
}

func (r *rig) connect() {
	r.t.Helper()
	r.must("connect", obj{}, nil)
	r.event("session", `"live"`)
}

type found struct {
	Found    []wireMessage `json:"found"`
	Messages []wireMessage `json:"messages"`
	Replies  []wireMessage `json:"replies"`
}

func TestNothingWorksBeforeASession(t *testing.T) {
	r, _ := newRig(t)
	if l := r.ask("history", obj{"channel_id": "C2"}); l.OK || l.Error.Code != "no_session" {
		t.Fatalf("%+v", l)
	}
	if l := r.ask("connect", obj{"team_id": "T404"}); l.OK {
		t.Fatal("connected to a team there is no session for")
	}
}

func TestSessionSidebarAndHistory(t *testing.T) {
	r, _ := newRig(t)
	r.must("session", obj{}, nil)
	r.connect()
	var side struct {
		Sections []wireSection
		Channels []wireChannel
	}
	r.must("sidebar", obj{}, &side)
	var names []string
	for _, s := range side.Sections {
		names = append(names, s.Name)
	}
	if got := strings.Join(names, ","); got != "Starred,Channels,Direct messages,Apps" {
		t.Errorf("sections: %s", got)
	}
	by := map[string]wireChannel{}
	for _, c := range side.Channels {
		by[c.ID] = c
	}
	if by["D1"].Name != "alice" || by["D1"].Mention != 1 || by["G1"].Name != "alice, carol, you" {
		t.Errorf("conversations: %+v %+v", by["D1"], by["G1"])
	}
	if !by["C5"].Muted || by["C4"].Kind != "private" || by["C2"].Unread != 1 || by["C1"].Unread != 0 {
		t.Errorf("channels: %+v", side.Channels)
	}
	if _, in := by["C8"]; in {
		t.Error("a channel nobody joined is in the sidebar")
	}

	var page found
	r.must("history", obj{"channel_id": "C2", "limit": 3}, &page)
	if len(page.Messages) != 3 {
		t.Fatalf("%d messages", len(page.Messages))
	}
	oldest := page.Messages[2].TS
	var before found
	r.must("history", obj{"channel_id": "C2", "limit": 3, "before": oldest}, &before)
	if len(before.Messages) != 3 || before.Messages[0].TS >= oldest {
		t.Errorf("the page before is not before: %+v", before.Messages)
	}
	var mid found
	r.must("history", obj{"channel_id": "C2", "around": oldest}, &mid)
	n := 0
	for _, m := range mid.Messages {
		if m.TS == oldest {
			n++
		}
	}
	if n != 1 {
		t.Errorf("the message a page is around is in it %d times", n)
	}
	r.event("user_upsert", `"alice"`)
}

func TestWritingReactingAndReplying(t *testing.T) {
	r, _ := newRig(t)
	r.connect()
	var sent struct{ Message wireMessage }
	r.must("send", obj{"channel_id": "C2", "text": "hello", "client_id": "c-1"}, &sent)
	ts := sent.Message.TS
	if ts == "" || sent.Message.ClientID != "c-1" || sent.Message.UserID != demoMe {
		t.Fatalf("%+v", sent)
	}
	r.event("message_new", ts)
	at := obj{"channel_id": "C2", "ts": ts}
	add := func(more obj) obj {
		out := obj{}
		for k, v := range at {
			out[k] = v
		}
		for k, v := range more {
			out[k] = v
		}
		return out
	}
	r.must("react", add(obj{"emoji": "tada"}), nil)
	r.event("reaction", `"on":true`)
	r.must("react", add(obj{"emoji": "tada"}), nil) // twice is once
	r.must("unreact", add(obj{"emoji": "tada"}), nil)
	r.event("reaction", `"on":false`)
	r.must("edit", add(obj{"text": "hello again"}), nil)
	r.event("message_changed", "hello again")
	r.must("send", obj{"channel_id": "C2", "text": "under it", "thread_ts": ts}, nil)
	r.event("message_changed", `"reply_count":1`)
	var thread found
	r.must("thread", obj{"channel_id": "C2", "root_ts": ts}, &thread)
	if len(thread.Replies) != 1 || thread.Replies[0].Text != "under it" {
		t.Errorf("%+v", thread)
	}
	r.must("pin", at, nil)
	var pins found
	r.must("pins", at, &pins)
	if len(pins.Found) != 2 {
		t.Errorf("%d pins", len(pins.Found))
	}
	r.must("save", at, nil)
	var saved found
	r.must("saved", obj{}, &saved)
	if len(saved.Found) != 1 || saved.Found[0].Text != "hello again" {
		t.Errorf("%+v", saved)
	}
	r.must("search", obj{"query": "hello again"}, &saved)
	if len(saved.Found) != 1 || saved.Found[0].ChannelID != "C2" {
		t.Errorf("%+v", saved)
	}
	r.must("forward", add(obj{"to": "D2", "text": "see"}), &sent)
	if sent.Message.ChannelID != "D2" || !strings.Contains(sent.Message.Text, "slack.com/archives/C2") {
		t.Errorf("%+v", sent)
	}
	r.must("delete", at, nil)
	r.event("message_deleted", ts)
	if l := r.ask("delete", obj{"channel_id": "C2", "ts": "404.0"}); !l.OK {
		t.Error("deleting what is gone is not a failure")
	}
	// the feed is refused by the fake one, and mentions come instead
	r.must("activity", obj{}, &saved)
	if len(saved.Found) == 0 {
		t.Error("no mentions")
	}
}

func TestChannelsPeopleAndOneself(t *testing.T) {
	r, _ := newRig(t)
	r.connect()
	var dir struct {
		Channels []wireChannel
		Users    []wireUser
	}
	r.must("directory", obj{"kind": "channels", "query": "garden"}, &dir)
	if len(dir.Channels) != 1 || dir.Channels[0].IsMember {
		t.Fatalf("%+v", dir)
	}
	r.must("join", obj{"channel_id": "C8"}, nil)
	r.event("channel_upsert", "gardening")
	r.must("set_topic", obj{"channel_id": "C8", "text": "beans"}, nil)
	r.event("channel_upsert", "beans")
	r.must("leave", obj{"channel_id": "C8"}, nil)
	r.event("channel_gone", "C8")
	r.must("directory", obj{"kind": "users", "query": "car"}, &dir)
	if len(dir.Users) != 1 || dir.Users[0].Name != "carol" {
		t.Errorf("%+v", dir.Users)
	}
	r.must("directory", obj{"kind": "members", "channel_id": "C2"}, &dir)
	if len(dir.Users) != 5 || dir.Users[0].Name != "alice" {
		t.Errorf("%+v", dir.Users)
	}
	r.must("open_dm", obj{"users": []string{"U3"}}, nil)
	r.must("open_dm", obj{"users": []string{"U2", "U3"}}, nil)
	r.must("create", obj{"name": "new-place"}, nil)
	if l := r.ask("create", obj{"name": "new-place"}); l.OK || l.Error.Code != "name_taken" {
		t.Errorf("%+v", l)
	}
	r.must("set_status", obj{"emoji": "coffee", "text": "out"}, nil)
	r.event("user_upsert", `":coffee:"`)
	r.must("snooze", obj{"minutes": 30}, nil)
	r.event("snooze", "until")
	var who struct{ User wireUser }
	r.must("person", obj{"user_id": demoMe}, &who)
	if who.User.Presence != "dnd" {
		t.Errorf("%+v", who.User)
	}
	r.must("schedule", obj{"channel_id": "C2", "text": "later", "at": time.Now().Unix() + 600}, nil)
	for _, cmd := range []string{"scheduled", "reminders", "threads", "commands", "emoji", "usergroups"} {
		r.must(cmd, obj{}, nil)
	}
	for _, cmd := range []string{"bookmarks", "files", "channel_info"} {
		r.must(cmd, obj{"channel_id": "C2"}, nil)
	}
	r.must("mark_unread", obj{"channel_id": "C2", "ts": "100.000000"}, nil)
	if l := r.ask("nonsense", obj{}); l.OK || l.Error.Code != "unknown_cmd" {
		t.Errorf("%+v", l)
	}
}

func TestFilesGoBothWays(t *testing.T) {
	r, _ := newRig(t)
	r.connect()
	dir := t.TempDir()
	var got struct{ Path string }
	for _, want := range []string{"notes.txt", "notes (1).txt"} {
		r.must("save_file", obj{"file_id": "F2", "to_path": dir}, &got)
		if filepath.Base(got.Path) != want {
			t.Errorf("saved as %s, want %s", got.Path, want)
		}
	}
	r.must("upload", obj{"channel_id": "C2", "paths": []string{got.Path}, "text": "here"}, nil)
	r.event("message_new", "notes (1).txt")
	empty := filepath.Join(dir, "empty")
	_ = os.WriteFile(empty, nil, 0o600)
	if l := r.ask("upload", obj{"channel_id": "C2", "paths": []string{empty}}); l.OK {
		t.Error("an empty file went up")
	}
	var page found
	r.must("history", obj{"channel_id": "C2"}, &page)
	for _, m := range page.Messages {
		if len(m.Files) > 0 && m.Files[0].Thumb != "" {
			var pic struct{ Width, Height int }
			r.must("thumb", obj{"url": m.Files[0].Thumb, "width": 40, "height": 40}, &pic)
			if pic.Width != 40 || pic.Height != 25 {
				t.Errorf("%+v", pic)
			}
			return
		}
	}
	t.Error("no picture to look at")
}

func TestTheSessionGoesNowhereElse(t *testing.T) {
	w := newWorkspace(session{APIBase: "https://team.slack.com/api/"}, newConn(io.Discard))
	for link, want := range map[string]bool{
		"https://files.slack.com/a": true, "https://slack.com/a": true, "http://files.slack.com/a": false,
		"https://evilslack.com/a": false, "https://slack.com.evil.example/a": false, "https://slack.com@evil.example/": false,
	} {
		if w.trusted(link) != want {
			t.Errorf("trusted(%s) = %v", link, !want)
		}
	}
	for in, want := range map[string]string{
		"../../x.txt": "_.._x.txt", `C:\win.ini`: "C__win.ini", "": "file", "con.txt": "_con.txt", "a b.png": "a b.png",
	} {
		if got := plainName(in); got != want {
			t.Errorf("plainName(%q) = %q, want %q", in, got, want)
		}
	}
	if got := justBefore("100.000000"); got != "99.999999" {
		t.Error(got)
	}
}

// A thread is read in pages of 200 through next_cursor: a thread longer than one
// page has to come back whole, and the demo honours limit and cursor, so this is
// the loop in `thread` being exercised rather than a fake that answers everything.
func TestAThreadLongerThanOnePageIsFollowedToTheEnd(t *testing.T) {
	r, fake := newRig(t)
	ch := fake.channel("C1")
	if ch == nil {
		t.Fatal("the demo has no C1")
	}
	root := fake.post(ch, &demoMsg{User: "U1", Text: "the root"})
	for i := range 300 {
		fake.post(ch, &demoMsg{User: "U2", Text: "reply " + strconv.Itoa(i), ThreadTS: root.TS})
	}
	r.connect()

	var got found
	r.must("thread", obj{"channel_id": "C1", "root_ts": root.TS}, &got)
	if len(got.Replies) != 300 {
		t.Fatalf("%d replies came back, wanted 300 across two pages", len(got.Replies))
	}
	if got.Replies[0].Text != "reply 0" || got.Replies[299].Text != "reply 299" {
		t.Fatalf("the replies run %q to %q", got.Replies[0].Text, got.Replies[299].Text)
	}
}

// And it stops: five pages of 200 is a thousand replies, and the sixth page is not
// asked for. Without the cap a thread somebody left open would be read forever.
func TestAThreadStopsAtFivePagesOfReplies(t *testing.T) {
	r, fake := newRig(t)
	ch := fake.channel("C1")
	if ch == nil {
		t.Fatal("the demo has no C1")
	}
	root := fake.post(ch, &demoMsg{User: "U1", Text: "the root"})
	for i := range 1200 {
		fake.post(ch, &demoMsg{User: "U2", Text: "reply " + strconv.Itoa(i), ThreadTS: root.TS})
	}
	r.connect()

	var got found
	r.must("thread", obj{"channel_id": "C1", "root_ts": root.TS}, &got)
	if len(got.Replies) != 1000 {
		t.Fatalf("%d replies came back, wanted the five-page cap of 1000", len(got.Replies))
	}
	if got.Replies[999].Text != "reply 999" {
		t.Fatalf("the thousandth reply is %q", got.Replies[999].Text)
	}
}

// test_cache_cap (docs/memory.md rule 8): the sidecar's memory does not grow with the
// workspace. two thousand people are kept and the two thousand and first takes somebody's
// place rather than being added beside them.
func TestCacheCap(t *testing.T) {
	srv, _ := aSlackThatAnswers(t, nil)
	w := aWorkspaceFor(srv.URL)

	for i := range 2001 {
		w.meet(wireUser{ID: "U" + strconv.Itoa(i)})
	}

	w.mu.Lock()
	held := len(w.users)
	w.mu.Unlock()
	if held != 2000 {
		t.Fatalf("%d people are held after 2001 were met, wanted the cap of 2000", held)
	}
}

// The rule for the cap: the person who has gone longest without being used goes first, and
// nobody the last answer drew is ever taken, even when that means the newcomer is not kept.
func TestTheOnesOnScreenSurviveTheCap(t *testing.T) {
	srv, _ := aSlackThatAnswers(t, nil)
	w := aWorkspaceFor(srv.URL)

	// a page is drawn, so these two are what is on screen
	w.meet(wireUser{ID: "U_drawn_a", DisplayName: "a"})
	w.meet(wireUser{ID: "U_drawn_b", DisplayName: "b"})
	w.screenOn("U_drawn_a", "U_drawn_b")

	for i := range 2500 {
		w.meet(wireUser{ID: "U" + strconv.Itoa(i)})
	}

	w.mu.Lock()
	held := len(w.users)
	w.mu.Unlock()
	if held != 2000 {
		t.Fatalf("%d people are held, wanted the cap of 2000", held)
	}
	for _, id := range []string{"U_drawn_a", "U_drawn_b"} {
		if _, had := w.user(id); !had {
			t.Fatalf("%s was on screen and was dropped", id)
		}
	}
	// and the ones nobody is drawing did go: the first met is the first to leave
	if _, had := w.user("U0"); had {
		t.Fatal("the person met first was still held after 2500 more arrived")
	}
}

// When every person held is on the screen, nobody is dropped: the newcomer is simply not kept,
// and the map stays at its cap instead of growing or taking a row out from under the painter.
func TestWhenEverythingHeldIsOnScreenNobodyIsDropped(t *testing.T) {
	srv, _ := aSlackThatAnswers(t, nil)
	w := aWorkspaceFor(srv.URL)

	ids := make([]string, 0, 2000)
	for i := range 2000 {
		id := "U" + strconv.Itoa(i)
		ids = append(ids, id)
		w.meet(wireUser{ID: id})
	}
	w.screenOn(ids...)

	w.meet(wireUser{ID: "U_extra"})

	w.mu.Lock()
	held := len(w.users)
	w.mu.Unlock()
	if held != 2000 {
		t.Fatalf("%d people are held, wanted the cap of 2000", held)
	}
	if _, had := w.user("U0"); !had {
		t.Fatal("somebody on screen was dropped to make room")
	}
	if _, had := w.user("U_extra"); had {
		t.Fatal("the map grew past its cap")
	}
}
