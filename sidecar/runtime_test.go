//go:build manager

package main

import (
	"bufio"
	"encoding/json"
	"errors"
	"os"
	"path/filepath"
	"strings"
	"testing"
	"time"
)

func (s *safeBuf) String() string {
	s.mu.Lock()
	defer s.mu.Unlock()
	return s.b.String()
}

// managerWith returns a manager holding one live session pointed at the fake.
func managerWith(f *fakeSlack, buf *safeBuf) *manager {
	c := newConn(buf)
	m := newManager(c)
	m.sessions["T1"] = &live{
		rec:   session{TeamID: "T1", Token: "xoxc-t", Cookie: "d=c"},
		api:   newAPI(f.srv.URL+"/api", "xoxc-t", "d=c"),
		cache: newCache(),
		pages: newPageCache(),
		names: nil,
	}
	return m
}

func TestSidebarBuildsSectionsAndBadges(t *testing.T) {
	f := newFakeSlack(t)
	buf := newSafeBuf()
	m := managerWith(f, buf)
	m.sessions["T1"].cache.putCounts(counts{
		Channels: []countItem{{ID: "C1", HasUnreads: true, MentionCount: 2}},
		IMs:      []countItem{{ID: "D1", HasUnreads: true}},
	})

	got, err := m.sidebar("T1")
	if err != nil {
		t.Fatalf("sidebar: %v", err)
	}
	if len(got.Channels) != 3 {
		t.Fatalf("channels = %d, want 3 (archived excluded)", len(got.Channels))
	}
	byID := map[string]sidebarChannel{}
	for _, c := range got.Channels {
		byID[c.ID] = c
	}
	if byID["C1"].Mention != 2 || byID["C1"].Unread != 1 {
		t.Errorf("C1 badges = %+v", byID["C1"])
	}
	if byID["D1"].Name != "alice" || byID["D1"].Kind != "dm" {
		t.Errorf("dm = %+v", byID["D1"])
	}
	// The person the DM stands for, which is what a presence event is matched on: the client
	// cannot find the row for a `presence_changed` without it (review-log 515).
	if byID["D1"].User != "U9" {
		t.Errorf("dm user = %q, want U9", byID["D1"].User)
	}
	if byID["C1"].User != "" {
		t.Errorf("a channel carries no user: %q", byID["C1"].User)
	}
	if byID["C2"].Kind != "private" {
		t.Errorf("private kind = %q", byID["C2"].Kind)
	}
	if len(got.Sections) != 2 || got.Sections[0].Name != "Channels" || got.Sections[1].Name != "Direct messages" {
		t.Fatalf("fallback sections = %+v", got.Sections)
	}
	if len(got.Sections[0].ChannelIDs) != 2 {
		t.Errorf("channel section ids = %v", got.Sections[0].ChannelIDs)
	}
}

func TestHistorySortsOldestFirstAndKeepsCursor(t *testing.T) {
	f := newFakeSlack(t)
	m := managerWith(f, newSafeBuf())

	got, err := m.history("T1", "C1", "", 999, "", "")
	if err != nil {
		t.Fatalf("history: %v", err)
	}
	if len(got.Messages) != 2 || got.Messages[0].TS != "1.0" || got.Messages[1].TS != "2.0" {
		t.Fatalf("messages = %+v", got.Messages)
	}
	if got.NextCursor != "cur2" || got.ReachedStart {
		t.Errorf("cursor=%q reachedStart=%v", got.NextCursor, got.ReachedStart)
	}
	if f.historyQ["limit"] != "200" {
		t.Errorf("limit = %q, want clamped to 200", f.historyQ["limit"])
	}
}

func TestSendPostsClientIDAndEmitsResult(t *testing.T) {
	f := newFakeSlack(t)
	buf := newSafeBuf()
	m := managerWith(f, buf)

	data, err := m.send("T1", "C1", "hello there", "", "", false)
	if err != nil {
		t.Fatalf("send: %v", err)
	}
	if f.posted["text"] != "hello there" || f.posted["channel"] != "C1" {
		t.Errorf("posted = %+v", f.posted)
	}
	if len(f.posted["client_msg_id"]) != 32 {
		t.Errorf("client_msg_id = %q", f.posted["client_msg_id"])
	}
	if data["ts"] != "9.9" {
		t.Errorf("data = %+v", data)
	}
	evs := events(t, buf)
	if len(evs) != 1 || evs[0]["event"] != "send_result" {
		t.Fatalf("events = %+v", evs)
	}
}

func TestSendRefusesEmptyText(t *testing.T) {
	f := newFakeSlack(t)
	m := managerWith(f, newSafeBuf())
	if _, err := m.send("T1", "C1", "   ", "", "", false); err == nil {
		t.Fatal("want an error for empty text")
	}
}

func TestDispatchMapsFrames(t *testing.T) {
	f := newFakeSlack(t)
	buf := newSafeBuf()
	m := managerWith(f, buf)

	m.dispatch("T1", frame{Type: "message", raw: []byte(`{"type":"message","channel":"C1","ts":"3.0","user":"U1","text":"hi"}`)})
	m.dispatch("T1", frame{Type: "presence_change", raw: []byte(`{"type":"presence_change","user":"U1","presence":"away"}`)})
	m.dispatch("T1", frame{Type: "user_typing", raw: []byte(`{"type":"user_typing","channel":"C1","user":"U1"}`)})
	m.dispatch("T1", frame{Type: "message", raw: []byte(`{"type":"message","subtype":"channel_join","channel":"C1","ts":"4.0","user":"U1"}`)})
	m.dispatch("T1", frame{Type: "something_new", raw: []byte(`{"type":"something_new","channel":"C1"}`)})

	evs := events(t, buf)
	if len(evs) != 3 {
		t.Fatalf("events = %d, want 3 (join and unknown dropped): %+v", len(evs), evs)
	}
	if evs[0]["event"] != "message_new" || evs[1]["event"] != "presence_changed" || evs[2]["event"] != "typing_start" {
		t.Fatalf("order = %v %v %v", evs[0]["event"], evs[1]["event"], evs[2]["event"])
	}
}

func TestErrorCodesAreTheUIsVocabulary(t *testing.T) {
	cases := []struct {
		err  error
		want string
	}{
		{&apiError{Code: "channel_not_found"}, "channel_not_found"},
		{errNoSuchWorkspace, "no_such_workspace"},
		{errNotAJSON, "session_expired"},
	}
	for _, c := range cases {
		if got := errorCode(c.err); got != c.want {
			t.Errorf("errorCode(%v) = %q, want %q", c.err, got, c.want)
		}
	}
}

func TestThreadMapsRootAndReplies(t *testing.T) {
	f := newFakeSlack(t)
	m := managerWith(f, newSafeBuf())
	got, err := m.thread("T1", "C1", "1.0", "", 0)
	if err != nil {
		t.Fatalf("thread: %v", err)
	}
	if len(got.Replies) != 3 || got.Replies[0].Text != "root" || got.Replies[2].Text != "reply two" {
		t.Fatalf("replies = %+v", got.Replies)
	}
	if got.RootTS != "1.0" || got.ChannelID != "C1" {
		t.Errorf("payload = %+v", got)
	}
}

func TestReactEmitsAndToleratesAlreadyReacted(t *testing.T) {
	f := newFakeSlack(t)
	buf := newSafeBuf()
	m := managerWith(f, buf)

	if err := m.react("T1", "C1", "1.0", "tada", false); err != nil {
		t.Fatalf("react: %v", err)
	}
	if f.posted["reaction.tada"] != "1.0" {
		t.Errorf("posted = %+v", f.posted)
	}
	f.alreadyReacted = true
	if err := m.react("T1", "C1", "1.0", "tada", false); err != nil {
		t.Fatalf("already_reacted should not be an error: %v", err)
	}
	if err := m.react("T1", "C1", "1.0", "tada", true); err != nil {
		t.Fatalf("unreact: %v", err)
	}
	// already_reacted changes nothing, so it emits nothing: two events, not three.
	evs := events(t, buf)
	if len(evs) != 2 || evs[0]["event"] != "reactions_changed" {
		t.Fatalf("events = %+v", evs)
	}
	if evs[1]["data"].(map[string]interface{})["action"] != "removed" {
		t.Errorf("last action = %+v", evs[1]["data"])
	}
}

func TestEditDeleteMarkReadEmitEvents(t *testing.T) {
	f := newFakeSlack(t)
	buf := newSafeBuf()
	m := managerWith(f, buf)

	if err := m.editMessage("T1", "C1", "1.0", "fixed"); err != nil {
		t.Fatalf("edit: %v", err)
	}
	if err := m.deleteMessage("T1", "C1", "1.0"); err != nil {
		t.Fatalf("delete: %v", err)
	}
	if err := m.markRead("T1", "C1", "9.0"); err != nil {
		t.Fatalf("mark: %v", err)
	}
	if f.posted["update"] != "fixed" || f.posted["deleted"] != "1.0" || f.posted["marked"] != "9.0" {
		t.Errorf("posted = %+v", f.posted)
	}
	evs := events(t, buf)
	if len(evs) != 3 {
		t.Fatalf("events = %+v", evs)
	}
	if evs[0]["event"] != "message_changed" || evs[1]["event"] != "message_deleted" || evs[2]["event"] != "read_state_changed" {
		t.Fatalf("order = %v %v %v", evs[0]["event"], evs[1]["event"], evs[2]["event"])
	}
}

func TestPersonMapsProfile(t *testing.T) {
	f := newFakeSlack(t)
	m := managerWith(f, newSafeBuf())
	p, err := m.person("T1", "U9")
	if err != nil {
		t.Fatalf("person: %v", err)
	}
	if p["display_name"] != "alice" || p["title"] != "Design" || p["status_text"] != "On holiday" {
		t.Fatalf("person = %+v", p)
	}
}

func TestSearchMapsResults(t *testing.T) {
	f := newFakeSlack(t)
	m := managerWith(f, newSafeBuf())
	got, err := m.search("T1", "deploy", 20, 1, "")
	if err != nil {
		t.Fatalf("search: %v", err)
	}
	rows := got["results"].([]map[string]interface{})
	if len(rows) != 1 || rows[0]["channel_name"] != "general" {
		t.Fatalf("results = %+v", rows)
	}
}

// Both searches, and the kind:"files" route into the second, take the same
// parameters. A sort Slack does not have is sent as score, never passed on.
func TestSearchPassesSortAndPaging(t *testing.T) {
	routes := []struct{ cmd, extra, method string }{
		{"search", "", "search.messages"},
		{"search", `,"kind":"files"`, "search.files"},
		{"search_files", "", "search.files"},
	}
	sorts := []struct{ arg, want string }{
		{`,"sort":"timestamp"`, "timestamp"},
		{`,"sort":"score"`, "score"},
		{``, "score"},
		{`,"sort":"loudest"`, "score"},
	}
	for _, rt := range routes {
		for _, so := range sorts {
			f := newFakeSlack(t)
			s, buf := serverWith(t, f.srv, "U1")
			got := runLines(t, s, buf, `{"kind":"cmd","id":1,"cmd":"`+rt.cmd+`","args":{"team_id":"T1","query":"deploy","count":7,"page":3`+rt.extra+so.arg+`}}`)
			if ok, _ := got[1]["ok"].(bool); !ok {
				t.Fatalf("%s%s%s reply = %+v", rt.cmd, rt.extra, so.arg, got[1])
			}
			q := f.searchQ[rt.method]
			if q.Get("sort") != so.want {
				t.Errorf("%s%s%s sent sort %q, want %q", rt.cmd, rt.extra, so.arg, q.Get("sort"), so.want)
			}
			if q.Get("count") != "7" || q.Get("page") != "3" {
				t.Errorf("%s%s sent count %q page %q", rt.cmd, rt.extra, q.Get("count"), q.Get("page"))
			}
		}
	}
}

func TestTypingWithoutSocketIsNotAnError(t *testing.T) {
	f := newFakeSlack(t)
	m := managerWith(f, newSafeBuf())
	if err := m.typing("T1", "C1", "", true); err != nil {
		t.Fatalf("typing should be best effort: %v", err)
	}
}

func TestUploadSendsBytesThenCompletes(t *testing.T) {
	f := newFakeSlack(t)
	buf := newSafeBuf()
	m := managerWith(f, buf)

	dir := t.TempDir()
	path := filepath.Join(dir, "a.txt")
	if err := os.WriteFile(path, []byte("hello"), 0o644); err != nil {
		t.Fatal(err)
	}
	data, err := m.upload("T1", "C1", "here it is", "", []string{path})
	if err != nil {
		t.Fatalf("upload: %v", err)
	}
	if data["files"] != 1 {
		t.Errorf("data = %+v", data)
	}
	if f.posted["complete_channel"] != "C1" || !strings.Contains(f.posted["complete_files"], "F1") {
		t.Errorf("complete = %+v", f.posted)
	}
	if f.posted["complete_comment"] != "here it is" {
		t.Errorf("comment = %q", f.posted["complete_comment"])
	}
	// One progress event per whole percent, then the send result: the bytes going out are the
	// only thing that can say how far a big file has got (review-log 376).
	evs := events(t, buf)
	if len(evs) < 2 {
		t.Fatalf("events = %+v", evs)
	}
	if evs[0]["event"] != "upload_progress" {
		t.Errorf("first event = %+v", evs[0])
	}
	if last := evs[len(evs)-1]; last["event"] != "send_result" {
		t.Errorf("last event = %+v", last)
	}
}

func TestUploadRejectsAMissingFile(t *testing.T) {
	f := newFakeSlack(t)
	m := managerWith(f, newSafeBuf())
	if _, err := m.upload("T1", "C1", "", "", []string{"/nope/missing.txt"}); err == nil {
		t.Fatal("want an error for a missing file")
	}
}

func TestSaveFileWritesBytes(t *testing.T) {
	f := newFakeSlack(t)
	m := managerWith(f, newSafeBuf())

	dest := filepath.Join(t.TempDir(), "saved.txt")
	got, err := m.saveFile("T1", "F1", dest)
	if err != nil {
		t.Fatalf("save: %v", err)
	}
	if got["bytes"] != 5 {
		t.Errorf("bytes = %v", got["bytes"])
	}
	body, err := os.ReadFile(dest)
	if err != nil || string(body) != "hello" {
		t.Fatalf("file = %q err=%v", body, err)
	}
}

func TestSaveFileRefusesWithoutADestination(t *testing.T) {
	f := newFakeSlack(t)
	m := managerWith(f, newSafeBuf())
	if _, err := m.saveFile("T1", "F1", ""); err == nil {
		t.Fatal("want an error without a destination")
	}
}

func TestPinsListMapsMessages(t *testing.T) {
	f := newFakeSlack(t)
	m := managerWith(f, newSafeBuf())
	got, err := m.pins("T1", "C1")
	if err != nil {
		t.Fatalf("pins: %v", err)
	}
	rows := got["pins"].([]map[string]interface{})
	if len(rows) != 1 || rows[0]["text"] != "pinned one" || rows[0]["ts"] != "2.0" {
		t.Fatalf("pins = %+v", rows)
	}
}

func TestPinAndUnpinPostTheTimestamp(t *testing.T) {
	f := newFakeSlack(t)
	m := managerWith(f, newSafeBuf())
	if err := m.pin("T1", "C1", "2.0", true); err != nil {
		t.Fatalf("pin: %v", err)
	}
	if err := m.pin("T1", "C1", "2.0", false); err != nil {
		t.Fatalf("unpin: %v", err)
	}
	if f.posted["pinned"] != "2.0" || f.posted["unpinned"] != "2.0" {
		t.Errorf("posted = %+v", f.posted)
	}
}

func TestBookmarksMap(t *testing.T) {
	f := newFakeSlack(t)
	m := managerWith(f, newSafeBuf())
	got, err := m.bookmarks("T1", "C1")
	if err != nil {
		t.Fatalf("bookmarks: %v", err)
	}
	rows := got["bookmarks"].([]map[string]interface{})
	if len(rows) != 1 || rows[0]["title"] != "Handbook" {
		t.Fatalf("bookmarks = %+v", rows)
	}
}

func TestFollowThreadEmitsUpsert(t *testing.T) {
	f := newFakeSlack(t)
	buf := newSafeBuf()
	m := managerWith(f, buf)
	if err := m.followThread("T1", "C1", "1.0", true); err != nil {
		t.Fatalf("follow: %v", err)
	}
	if err := m.followThread("T1", "C1", "1.0", false); err != nil {
		t.Fatalf("unfollow: %v", err)
	}
	if f.posted["followed"] != "1.0" || f.posted["unfollowed"] != "1.0" {
		t.Errorf("posted = %+v", f.posted)
	}
	evs := events(t, buf)
	if len(evs) != 2 || evs[0]["event"] != "thread_upsert" {
		t.Fatalf("events = %+v", evs)
	}
}

func TestConnectValidatesAndPublishesIdentity(t *testing.T) {
	f := newFakeSlack(t)
	buf := newSafeBuf()
	m := managerWith(f, buf)
	m.sessions = map[string]*live{}

	// A stored record for T1, with no API base yet: auth.test supplies it.
	// Point the stored record at the fake: a test must never reach slack.com.
	if err := saveSession(session{TeamID: "T1", Token: "xoxc-t", Cookie: "d=c", APIBase: f.srv.URL + "/api/"}); err != nil {
		t.Skip("session storage is windows-only:", err)
	}
	t.Cleanup(func() { _ = deleteSession("T1") })

	if err := m.connect("T1"); err != nil {
		t.Fatalf("connect: %v", err)
	}
	l := m.get("T1")
	if l == nil || l.state != "connecting" {
		t.Fatalf("live = %+v", l)
	}
	evs := events(t, buf)
	if len(evs) != 1 || evs[0]["event"] != "session" {
		t.Fatalf("events = %+v", evs)
	}
	data := evs[0]["data"].(map[string]interface{})
	if data["team_name"] != "hackclub" || data["user_name"] != "aarav" {
		t.Errorf("session data = %+v", data)
	}
}

func TestConnectWithNoStoredWorkspaceFails(t *testing.T) {
	f := newFakeSlack(t)
	m := managerWith(f, newSafeBuf())
	m.sessions = map[string]*live{}
	if err := m.connect("NOPE"); err == nil {
		t.Fatal("want an error for an unknown workspace")
	}
}

func TestDirectoryPagesAndFilters(t *testing.T) {
	f := newFakeSlack(t)
	m := managerWith(f, newSafeBuf())
	got, err := m.directory("T1", "", 200, "ali")
	if err != nil {
		t.Fatalf("directory: %v", err)
	}
	rows := got["people"].([]map[string]interface{})
	if len(rows) != 1 || rows[0]["display_name"] != "alice" {
		t.Fatalf("people = %+v", rows)
	}
	if _, err := m.directory("T1", "", 200, "zzz"); err != nil {
		t.Fatalf("directory: %v", err)
	}
}

func TestMembersJoinLeave(t *testing.T) {
	f := newFakeSlack(t)
	buf := newSafeBuf()
	m := managerWith(f, buf)

	got, err := m.members("T1", "C1", "", 200)
	if err != nil {
		t.Fatalf("members: %v", err)
	}
	if ids := got["members"].([]string); len(ids) != 2 {
		t.Fatalf("members = %+v", ids)
	}
	if err := m.joinChannel("T1", "C9"); err != nil {
		t.Fatalf("join: %v", err)
	}
	if err := m.leaveChannel("T1", "C9"); err != nil {
		t.Fatalf("leave: %v", err)
	}
	if f.posted["joined"] != "C9" || f.posted["left"] != "C9" {
		t.Errorf("posted = %+v", f.posted)
	}
	evs := events(t, buf)
	if len(evs) != 2 || evs[0]["event"] != "channel_upsert" {
		t.Fatalf("events = %+v", evs)
	}
}

func TestPresenceStatusSnooze(t *testing.T) {
	f := newFakeSlack(t)
	buf := newSafeBuf()
	m := managerWith(f, buf)

	if err := m.setPresence("T1", "away"); err != nil {
		t.Fatalf("presence: %v", err)
	}
	if err := m.setPresence("T1", "sleeping"); err == nil {
		t.Fatal("want an error for an invalid presence")
	}
	if err := m.setStatus("T1", "On holiday", ":palm_tree:", 0); err != nil {
		t.Fatalf("status: %v", err)
	}
	if err := m.snooze("T1", 30); err != nil {
		t.Fatalf("snooze: %v", err)
	}
	if err := m.snooze("T1", 0); err != nil {
		t.Fatalf("end snooze: %v", err)
	}
	if f.posted["presence"] != "away" || f.posted["snooze"] != "ended" {
		t.Errorf("posted = %+v", f.posted)
	}
	if !strings.Contains(f.posted["profile"], "On holiday") {
		t.Errorf("profile = %q", f.posted["profile"])
	}
	if evs := events(t, buf); len(evs) != 4 {
		t.Fatalf("events = %d, want 4: %+v", len(evs), evs)
	}
}

func TestDraftsListAndSave(t *testing.T) {
	f := newFakeSlack(t)
	m := managerWith(f, newSafeBuf())
	got, err := m.drafts("T1")
	if err != nil {
		t.Fatalf("drafts: %v", err)
	}
	rows := got["drafts"].([]wireDraft)
	if len(rows) != 1 || rows[0].Text != "unfinished thought" || got["available"] != true {
		t.Fatalf("drafts = %+v", got)
	}
	if _, err := m.saveDraft("T1", "C1", "saved", ""); err != nil {
		t.Fatalf("save draft: %v", err)
	}
	if !strings.Contains(f.posted["draft_blocks"], `"text":"saved"`) {
		t.Errorf("posted = %+v", f.posted)
	}
}

func TestChannelCreateRenameTopic(t *testing.T) {
	f := newFakeSlack(t)
	buf := newSafeBuf()
	m := managerWith(f, buf)

	if _, err := m.createChannel("T1", "New Channel", false); err == nil {
		t.Fatal("want an error for a name with spaces")
	}
	got, err := m.createChannel("T1", "new-channel", false)
	if err != nil {
		t.Fatalf("create: %v", err)
	}
	if got["id"] != "C99" {
		t.Errorf("created = %+v", got)
	}
	if err := m.renameChannel("T1", "C99", "renamed"); err != nil {
		t.Fatalf("rename: %v", err)
	}
	if err := m.setTopic("T1", "C99", "a topic"); err != nil {
		t.Fatalf("topic: %v", err)
	}
	if f.posted["created"] != "new-channel" || f.posted["renamed"] != "renamed" || f.posted["topic"] != "a topic" {
		t.Errorf("posted = %+v", f.posted)
	}
	if evs := events(t, buf); len(evs) != 3 {
		t.Fatalf("events = %d, want 3", len(evs))
	}
}

func TestEmojiPresenceAndDnd(t *testing.T) {
	f := newFakeSlack(t)
	m := managerWith(f, newSafeBuf())

	emoji, err := m.emoji("T1", false)
	if err != nil {
		t.Fatalf("emoji: %v", err)
	}
	table := emoji["emoji"].(map[string]string)
	if table["shipit"] == "" {
		t.Errorf("emoji = %+v", table)
	}

	got, err := m.presence("T1", []string{"U1", "U2"})
	if err != nil {
		t.Fatalf("presence: %v", err)
	}
	states := got["presence"].(map[string]string)
	if states["U1"] != "active" || states["U2"] != "away" {
		t.Errorf("presence = %+v", states)
	}

	dnd, err := m.dnd("T1")
	if err != nil {
		t.Fatalf("dnd: %v", err)
	}
	if dnd["enabled"] != true {
		t.Errorf("dnd = %+v", dnd)
	}
}

func TestPresenceIsBounded(t *testing.T) {
	f := newFakeSlack(t)
	m := managerWith(f, newSafeBuf())
	users := make([]string, 200)
	for i := range users {
		users[i] = "U1"
	}
	got, err := m.presence("T1", users)
	if err != nil {
		t.Fatalf("presence: %v", err)
	}
	if n := len(got["presence"].(map[string]string)); n != 1 {
		t.Errorf("distinct users = %d, want 1", n)
	}
}

func TestConnectAllConnectsStoredWorkspaces(t *testing.T) {
	f := newFakeSlack(t)
	m := managerWith(f, newSafeBuf())
	m.sessions = map[string]*live{}
	if err := saveSession(session{TeamID: "T1", Token: "xoxc-t", Cookie: "d=c", APIBase: f.srv.URL + "/api/"}); err != nil {
		t.Skip("session storage is windows-only:", err)
	}
	t.Cleanup(func() { _ = deleteSession("T1") })

	oldBase, oldBackoff := wsBaseNow(), backoffBaseNow()
	setWSBase("ws://127.0.0.1:1")
	setBackoffBase(50 * time.Millisecond)
	defer func() { setWSBase(oldBase); setBackoffBase(oldBackoff) }()

	got := m.connectAll()
	connected := got["connected"].([]string)
	if len(connected) != 1 || connected[0] != "T1" {
		t.Fatalf("connected = %+v failed=%+v", connected, got["failed"])
	}
	m.closeAll()
}

// A record that will not open is counted in the answer, not left out of it.
// The workspace picker's list carries the count of records that would not open, so a shorter list
// comes with its reason.
func TestWorkspacesCountsUnreadableRecords(t *testing.T) {
	base := t.TempDir()
	t.Setenv("LOCALAPPDATA", base)
	dir, err := sessionDir()
	if err != nil {
		t.Fatalf("session dir: %v", err)
	}
	if err := os.WriteFile(filepath.Join(dir, "T-BAD.json"), []byte("not a sealed record"), 0o600); err != nil {
		t.Fatalf("write: %v", err)
	}
	m := managerWith(newFakeSlack(t), newSafeBuf())
	got := m.workspaces()
	if n, _ := got["unreadable"].(int); n != 1 {
		t.Fatalf("unreadable = %v, want 1", got["unreadable"])
	}
	if rows, ok := got["workspaces"].([]map[string]interface{}); !ok || len(rows) != 0 {
		t.Fatalf("workspaces = %v, want an empty list beside the count", got["workspaces"])
	}
}

// Diagnostics names what is on disk, because "idle" alone does not say whether to sign in again
// or to look for a corrupt file.
func TestDiagnosticsNamesTheSessionRecord(t *testing.T) {
	base := t.TempDir()
	t.Setenv("LOCALAPPDATA", base)
	dir, err := sessionDir()
	if err != nil {
		t.Fatalf("session dir: %v", err)
	}
	f := newFakeSlack(t)
	m := managerWith(f, newSafeBuf())
	m.sessions = map[string]*live{}

	none, err := m.diagnostics("T-NONE")
	if err != nil {
		t.Fatalf("diagnostics: %v", err)
	}
	if none["session_record"] != "missing" {
		t.Fatalf("session_record = %v, want missing", none["session_record"])
	}
	if err := saveSession(session{TeamID: "T-OK", Token: "xoxc-t", Cookie: "d=c"}); err != nil {
		t.Skip("session storage is not available here:", err)
	}
	ok, err := m.diagnostics("T-OK")
	if err != nil {
		t.Fatalf("diagnostics: %v", err)
	}
	if ok["session_record"] != "ok" {
		t.Fatalf("session_record = %v, want ok", ok["session_record"])
	}
	if err := os.WriteFile(filepath.Join(dir, "T-BAD.json"), []byte("not a sealed record"), 0o600); err != nil {
		t.Fatalf("write: %v", err)
	}
	bad, err := m.diagnostics("T-BAD")
	if err != nil {
		t.Fatalf("diagnostics: %v", err)
	}
	if bad["session_record"] != "unreadable" {
		t.Fatalf("session_record = %v, want unreadable", bad["session_record"])
	}
}

func TestConnectAllCountsUnreadableRecords(t *testing.T) {
	f := newFakeSlack(t)
	m := managerWith(f, newSafeBuf())
	m.sessions = map[string]*live{}
	dir, err := sessionDir()
	if err != nil {
		t.Skip("session storage is not available here:", err)
	}
	bad := filepath.Join(dir, "T-BAD.json")
	if err := os.WriteFile(bad, []byte("not a sealed record"), 0o600); err != nil {
		t.Skip("session storage is not writable here:", err)
	}
	t.Cleanup(func() { _ = os.Remove(bad) })

	got := m.connectAll()
	if n, _ := got["unreadable"].(int); n < 1 {
		t.Fatalf("unreadable = %v, want at least 1", got["unreadable"])
	}
}

func TestChannelsPageMapsRows(t *testing.T) {
	f := newFakeSlack(t)
	m := managerWith(f, newSafeBuf())
	got, err := m.channels("T1", "", 200)
	if err != nil {
		t.Fatalf("channels: %v", err)
	}
	rows := got["channels"].([]map[string]interface{})
	if len(rows) != 2 {
		t.Fatalf("rows = %+v", rows)
	}
	if rows[0]["name"] != "general" || rows[0]["topic"] != "all hands" || rows[0]["members"] != 48 {
		t.Errorf("row = %+v", rows[0])
	}
	if rows[1]["private"] != true || rows[1]["member"] != false {
		t.Errorf("private row = %+v", rows[1])
	}
	if got["next_cursor"] != "more" {
		t.Errorf("cursor = %v", got["next_cursor"])
	}
}

func TestOpenDMOpensTheConversation(t *testing.T) {
	f := newFakeSlack(t)
	buf := newSafeBuf()
	m := managerWith(f, buf)
	got, err := m.openDM("T1", []string{"U9"})
	if err != nil {
		t.Fatalf("open dm: %v", err)
	}
	if got["channel_id"] != "D77" || f.posted["dm_user"] != "U9" || got["kind"] != "dm" {
		t.Fatalf("got %+v posted %+v", got, f.posted)
	}
	if evs := events(t, buf); len(evs) != 1 || evs[0]["event"] != "channel_upsert" {
		t.Fatalf("events = %+v", evs)
	}
}

// A group DM is the same command with more people, and Slack's mpdm name comes
// back with it so the UI does not have to build "alice, bob, carol" itself.
func TestOpenGroupDMDedupesAndNames(t *testing.T) {
	f := newFakeSlack(t)
	buf := newSafeBuf()
	m := managerWith(f, buf)

	got, err := m.openDM("T1", []string{"U1", "U2", "U1", " U3 "})
	if err != nil {
		t.Fatalf("open group dm: %v", err)
	}
	if got["channel_id"] != "G88" || got["kind"] != "mpdm" || got["name"] != "mpdm-a--b--c-1" {
		t.Fatalf("got %+v", got)
	}
	if f.posted["dm_user"] != "U1,U2,U3" {
		t.Fatalf("users sent = %q", f.posted["dm_user"])
	}
	evs := events(t, buf)
	if len(evs) != 1 {
		t.Fatalf("events = %+v", evs)
	}
	data, _ := evs[0]["data"].(map[string]interface{})
	if data["kind"] != "mpdm" || data["id"] != "G88" {
		t.Fatalf("event data = %+v", data)
	}
}

// Bad input is refused before any request goes out, so a half-filled composer
// cannot turn into a Slack error the UI has to translate.
func TestOpenDMRefusesEmptyAndCrowdedSets(t *testing.T) {
	f := newFakeSlack(t)
	m := managerWith(f, newSafeBuf())

	if _, err := m.openDM("T1", nil); !errors.Is(err, errBadArgs) {
		t.Fatalf("empty set err = %v", err)
	}
	if _, err := m.openDM("T1", []string{" ", ""}); !errors.Is(err, errBadArgs) {
		t.Fatalf("blank set err = %v", err)
	}
	nine := []string{"U1", "U2", "U3", "U4", "U5", "U6", "U7", "U8", "U9"}
	if _, err := m.openDM("T1", nine); !errors.Is(err, errTooManyPeople) {
		t.Fatalf("nine people err = %v", err)
	}
	if f.posted["dm_user"] != "" {
		t.Fatalf("a request went out anyway: %q", f.posted["dm_user"])
	}
}

// The IPC route takes either shape, so a UI does not need two commands for a
// DM and a group DM.
func TestOpenDMRouteTakesOneOrMany(t *testing.T) {
	f := newFakeSlack(t)
	buf := newSafeBuf()
	c := newConn(buf)
	s := newServer(c)
	s.m.sessions["T1"] = &live{
		rec:   session{TeamID: "T1", Token: "xoxc-t", Cookie: "d=c"},
		api:   newAPI(f.srv.URL+"/api", "xoxc-t", "d=c"),
		cache: newCache(),
	}

	lines := []string{
		`{"kind":"cmd","id":1,"cmd":"open_dm","args":{"team_id":"T1","user_id":"U9"}}`,
		`{"kind":"cmd","id":2,"cmd":"open_dm","args":{"team_id":"T1","user_ids":["U1","U2"]}}`,
		`{"kind":"cmd","id":3,"cmd":"open_dm","args":{"team_id":"T1","user_ids":[]}}`,
	}
	if err := serveWith(strings.NewReader(strings.Join(lines, "\n")), s); err != nil {
		t.Fatalf("serve: %v", err)
	}

	replies := map[uint64]map[string]interface{}{}
	sc := bufio.NewScanner(strings.NewReader(buf.String()))
	for sc.Scan() {
		var v map[string]interface{}
		if err := json.Unmarshal(sc.Bytes(), &v); err != nil {
			t.Fatalf("bad line %q", sc.Text())
		}
		if id, ok := v["id"].(float64); ok {
			replies[uint64(id)] = v
		}
	}

	one, _ := replies[1]["data"].(map[string]interface{})
	if one["kind"] != "dm" || one["channel_id"] != "D77" {
		t.Errorf("one person = %+v", replies[1])
	}
	many, _ := replies[2]["data"].(map[string]interface{})
	if many["kind"] != "mpdm" || many["channel_id"] != "G88" {
		t.Errorf("two people = %+v", replies[2])
	}
	if ok, _ := replies[3]["ok"].(bool); ok {
		t.Errorf("empty set was accepted: %+v", replies[3])
	}
}

func TestChannelInfoAndUsergroups(t *testing.T) {
	f := newFakeSlack(t)
	m := managerWith(f, newSafeBuf())

	info, err := m.channelInfo("T1", "C1")
	if err != nil {
		t.Fatalf("channel info: %v", err)
	}
	if info["topic"] != "all hands" || info["purpose"] != "the main room" || info["members"] != 48 {
		t.Errorf("info = %+v", info)
	}

	groups, err := m.usergroups("T1")
	if err != nil {
		t.Fatalf("usergroups: %v", err)
	}
	rows := groups["usergroups"].([]map[string]interface{})
	if len(rows) != 1 || rows[0]["handle"] != "design" || rows[0]["count"] != 4 {
		t.Fatalf("groups = %+v", rows)
	}
}

// channelBlocks runs channel_info and conversation_open over the command loop and
// returns the channel each one carries, because the header reads either.
func channelBlocks(t *testing.T, f *fakeSlack) map[string]map[string]interface{} {
	t.Helper()
	s, buf := serverWith(t, f.srv, "U1")
	got := runLines(t, s, buf,
		`{"kind":"cmd","id":1,"cmd":"channel_info","args":{"team_id":"T1","channel_id":"C1"}}`,
		`{"kind":"cmd","id":2,"cmd":"conversation_open","args":{"team_id":"T1","channel_id":"C1"}}`,
	)
	info, ok := got[1]["data"].(map[string]interface{})
	if !ok {
		t.Fatalf("channel_info reply = %+v", got[1])
	}
	open, ok := got[2]["data"].(map[string]interface{})
	if !ok {
		t.Fatalf("conversation_open reply = %+v", got[2])
	}
	return map[string]map[string]interface{}{
		"channel_info":      info,
		"conversation_open": open["channel"].(map[string]interface{}),
	}
}

func TestChannelInfoCarriesPinAndBookmarkCounts(t *testing.T) {
	f := newFakeSlack(t)
	f.pinsBody = `{"ok":true,"items":[{"message":{"ts":"1.0"}},{"message":{"ts":"2.0"}}]}`
	f.bookmarksBody = `{"ok":true,"bookmarks":[{"id":"B1"},{"id":"B2"},{"id":"B3"}]}`
	for cmd, ch := range channelBlocks(t, f) {
		if ch["pins"] != 2.0 || ch["bookmarks"] != 3.0 || ch["members"] != 48.0 {
			t.Errorf("%s channel = %+v", cmd, ch)
		}
	}
}

// One refused count is -1; it takes neither the header nor the other count down.
func TestChannelInfoSurvivesAFailingCount(t *testing.T) {
	refused := `{"ok":false,"error":"missing_scope"}`

	f := newFakeSlack(t)
	f.pinsBody = refused
	for cmd, ch := range channelBlocks(t, f) {
		if ch["pins"] != -1.0 || ch["bookmarks"] != 1.0 || ch["name"] != "general" || ch["members"] != 48.0 {
			t.Errorf("%s with pins refused = %+v", cmd, ch)
		}
	}

	f = newFakeSlack(t)
	f.bookmarksBody = refused
	for cmd, ch := range channelBlocks(t, f) {
		if ch["pins"] != 1.0 || ch["bookmarks"] != -1.0 || ch["name"] != "general" || ch["members"] != 48.0 {
			t.Errorf("%s with bookmarks refused = %+v", cmd, ch)
		}
	}
}

// With no header at all the counts are unknown, not missing: a UI that reads an
// absent field as zero would draw "0 pins".
func TestConversationOpenWithoutAHeaderHasUnknownCounts(t *testing.T) {
	f := newFakeSlack(t)
	f.infoBody = `{"ok":false,"error":"channel_not_found"}`
	m := managerWith(f, newSafeBuf())
	got, err := m.conversationOpen("T1", "C1", "", 50)
	if err != nil {
		t.Fatalf("conversation open: %v", err)
	}
	ch := got["channel"].(map[string]interface{})
	if ch["id"] != "C1" || ch["pins"] != -1 || ch["bookmarks"] != -1 {
		t.Errorf("channel = %+v", ch)
	}
}

func TestPrefsProfileAndPermalink(t *testing.T) {
	f := newFakeSlack(t)
	m := managerWith(f, newSafeBuf())

	prefs, err := m.prefs("T1")
	if err != nil {
		t.Fatalf("prefs: %v", err)
	}
	if _, ok := prefs["prefs"].(map[string]interface{})["muteSounds"]; !ok {
		t.Errorf("prefs = %+v", prefs)
	}

	if err := m.setPref("T1", "muteSounds", true); err != nil {
		t.Fatalf("set pref: %v", err)
	}
	if f.posted["pref"] != "muteSounds=true" {
		t.Errorf("posted = %+v", f.posted)
	}
	if err := m.setPref("T1", "", true); err == nil {
		t.Fatal("want an error for an empty preference name")
	}

	own, err := m.ownProfile("T1")
	if err != nil {
		t.Fatalf("own profile: %v", err)
	}
	if own["display_name"] != "aarav" || own["status_text"] != "On holiday" {
		t.Errorf("own = %+v", own)
	}

	link, err := m.permalink("T1", "C1", "1.0")
	if err != nil {
		t.Fatalf("permalink: %v", err)
	}
	if link["permalink"] != "https://hackclub.slack.com/archives/C1/p100" {
		t.Errorf("link = %+v", link)
	}
}

func TestFilesListAndSearch(t *testing.T) {
	f := newFakeSlack(t)
	m := managerWith(f, newSafeBuf())

	got, err := m.files("T1", "C1", "", 20)
	if err != nil {
		t.Fatalf("files: %v", err)
	}
	rows := got["files"].([]map[string]interface{})
	if len(rows) != 1 || rows[0]["name"] != "plan.pdf" || got["next_cursor"] != "n2" {
		t.Fatalf("files = %+v", got)
	}

	found, err := m.searchFiles("T1", "deploy", 20, 1, "")
	if err != nil {
		t.Fatalf("search files: %v", err)
	}
	if n := len(found["files"].([]map[string]interface{})); n != 1 {
		t.Fatalf("search files = %+v", found)
	}
}

func TestReactionsForResolvesNames(t *testing.T) {
	f := newFakeSlack(t)
	m := managerWith(f, newSafeBuf())
	got, err := m.reactionsFor("T1", "C1", "1.0")
	if err != nil {
		t.Fatalf("reactions: %v", err)
	}
	rows := got["reactions"].([]map[string]interface{})
	if len(rows) != 1 || rows[0]["name"] != "tada" || rows[0]["count"] != 2 {
		t.Fatalf("rows = %+v", rows)
	}
	users := rows[0]["users"].([]string)
	if len(users) != 2 || users[1] != "alice" {
		t.Errorf("users = %+v (want the cached display name for U9)", users)
	}
}

func TestArchiveInviteKick(t *testing.T) {
	f := newFakeSlack(t)
	buf := newSafeBuf()
	m := managerWith(f, buf)

	if err := m.archiveChannel("T1", "C1"); err != nil {
		t.Fatalf("archive: %v", err)
	}
	if _, err := m.invite("T1", "C1", []string{"U1", "U2"}); err != nil {
		t.Fatalf("invite: %v", err)
	}
	if _, err := m.invite("T1", "C1", nil); err == nil {
		t.Fatal("want an error inviting nobody")
	}
	if err := m.kick("T1", "C1", "U2"); err != nil {
		t.Fatalf("kick: %v", err)
	}
	if f.posted["archived"] != "C1" || f.posted["invited"] != "U1,U2" || f.posted["kicked"] != "U2" {
		t.Errorf("posted = %+v", f.posted)
	}
	evs := events(t, buf)
	if len(evs) != 3 || evs[1]["event"] != "members_changed" {
		t.Fatalf("events = %+v", evs)
	}
}
