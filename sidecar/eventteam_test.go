package main

import (
	"os"
	"path/filepath"
	"testing"
)

// withASecondWorkspace is managerWith and a T2 beside its T1, signed in as U1.
func withASecondWorkspace(f *fakeSlack, buf *safeBuf) *manager {
	m := managerWith(f, buf)
	m.sessions["T2"] = &live{
		rec:   session{TeamID: "T2", UserID: "U1", Token: "xoxc-t", Cookie: "d=c"},
		api:   newAPI(f.srv.URL+"/api", "xoxc-t", "d=c"),
		cache: newCache(),
		pages: newPageCache(),
	}
	return m
}

// The events 705 left without a workspace: a reaction or a read mark in the background one
// landed on the open one (review-log 706). Two emits are not reached here: `rate_limited`,
// which TestConnectValidatesAndPublishesIdentity covers because connect sets it up, and the
// `error` of a socket that would not start.
func TestTheSmallerEventsNameTheirWorkspace(t *testing.T) {
	f := newFakeSlack(t)
	buf := newSafeBuf()
	m := withASecondWorkspace(f, buf)

	for _, raw := range []string{
		`{"type":"reaction_added","reaction":"tada","item":{"type":"message","channel":"C1","ts":"1.0"}}`,
		`{"type":"channel_marked","channel":"C1","ts":"2.0"}`,
		`{"type":"presence_change","user":"U2","presence":"away"}`,
		`{"type":"user_typing","channel":"C1","user":"U2"}`,
		`{"type":"message","channel":"C1","ts":"3.0","user":"U2","text":"<@U1> look"}`,
	} {
		m.dispatch("T2", frame{raw: []byte(raw)})
	}
	m.recoverFrame("T2", frame{Type: "message"}, func() { panic("boom") })

	for name, run := range map[string]func() error{
		"react":     func() error { return m.react("T2", "C1", "1.0", "tada", false) },
		"mark read": func() error { return m.markRead("T2", "C1", "2.0") },
		"mark all":  func() error { _, err := m.markAllRead("T2"); return err },
		"follow":    func() error { return m.followThread("T2", "C1", "1.0", true) },
		"join":      func() error { return m.joinChannel("T2", "C1") },
		"leave":     func() error { return m.leaveChannel("T2", "C1") },
		"create":    func() error { _, err := m.createChannel("T2", "new-room", false); return err },
		"rename":    func() error { return m.renameChannel("T2", "C1", "lobby") },
		"topic":     func() error { return m.setTopic("T2", "C1", "all hands") },
		"dm":        func() error { _, err := m.openDM("T2", []string{"U9"}); return err },
		"archive":   func() error { return m.archiveChannel("T2", "C1") },
		"presence":  func() error { return m.setPresence("T2", "away") },
		"status":    func() error { return m.setStatus("T2", "lunch", ":taco:", 0) },
		"snooze":    func() error { return m.snooze("T2", 30) },
		"unsnooze":  func() error { return m.unsnooze("T2") },
		"invite":    func() error { _, err := m.invite("T2", "C1", []string{"U2"}); return err },
		"kick":      func() error { return m.kick("T2", "C1", "U2") },
		"save": func() error {
			_, err := m.saveFile("T2", "F1", filepath.Join(t.TempDir(), "a.txt"))
			return err
		},
	} {
		if err := run(); err != nil {
			t.Fatalf("%s: %v", name, err)
		}
	}

	got := map[string]int{}
	for _, ev := range events(t, buf) {
		name, _ := ev["event"].(string)
		data, _ := ev["data"].(map[string]interface{})
		if data["team_id"] != "T2" {
			t.Errorf("%s names workspace %v, want T2: %+v", name, data["team_id"], data)
		}
		got[name]++
	}
	want := map[string]int{
		"reactions_changed":  2,
		"read_state_changed": 3,
		"presence_changed":   2,
		"typing_start":       1,
		"message_new":        1,
		"notify":             1,
		"error":              1,
		"thread_upsert":      1,
		"channel_upsert":     7,
		"user_upsert":        1,
		"session":            2,
		"members_changed":    2,
	}
	for name, n := range want {
		if got[name] != n {
			t.Errorf("%s sent %d times, want %d", name, got[name], n)
		}
	}
	if got["save_progress"] == 0 {
		t.Error("no save_progress was sent")
	}
}

// Every connected workspace writes to the one pipe the client reads, and the client shows
// one of them. A message, a send result or an upload that does not say whose it is was drawn
// on whichever was open (review-log 705). Two workspaces are connected here and everything
// happens in the second, so an event that carried the first one's id would fail too.
func TestLiveEventsNameTheirWorkspace(t *testing.T) {
	f := newFakeSlack(t)
	buf := newSafeBuf()
	m := withASecondWorkspace(f, buf)

	for _, raw := range []string{
		`{"type":"message","channel":"C1","ts":"3.0","user":"U2","text":"hi"}`,
		`{"type":"message","subtype":"message_changed","channel":"C1","ts":"4.0","message":{"ts":"3.0","text":"hi there"}}`,
		`{"type":"message","subtype":"message_deleted","channel":"C1","ts":"5.0","deleted_ts":"3.0"}`,
		`{"type":"message_changed","channel":"C1","ts":"3.0"}`,
		`{"type":"message_deleted","channel":"C1","ts":"3.0"}`,
	} {
		m.dispatch("T2", frame{raw: []byte(raw)})
	}
	if err := m.editMessage("T2", "C1", "1.0", "fixed"); err != nil {
		t.Fatalf("edit: %v", err)
	}
	if err := m.deleteMessage("T2", "C1", "1.0"); err != nil {
		t.Fatalf("delete: %v", err)
	}
	if _, err := m.send("T2", "C1", "hello", "", "", false); err != nil {
		t.Fatalf("send: %v", err)
	}
	path := filepath.Join(t.TempDir(), "a.txt")
	if err := os.WriteFile(path, []byte("hello"), 0o644); err != nil {
		t.Fatal(err)
	}
	if _, err := m.upload("T2", "C1", "", "", []string{path}); err != nil {
		t.Fatalf("upload: %v", err)
	}
	up, err := m.uploadBegin("T2", path, "")
	if err != nil {
		t.Fatalf("begin: %v", err)
	}
	if _, err := m.uploadCommit("T2", up["upload_id"].(string), "C1", "", "", true); err != nil {
		t.Fatalf("commit: %v", err)
	}

	// The two that only a failure sends: Slack's side is gone.
	f.srv.Close()
	if _, err := m.send("T2", "C1", "hello", "", "", false); err == nil {
		t.Fatal("a send to a closed server should fail")
	}
	lost := &pendingUpload{fileID: "F2", uploadURL: f.srv.URL + "/upload", path: path, name: "a.txt", size: 5}
	if err := m.putUploadBytes(m.get("T2"), lost, true); err == nil {
		t.Fatal("an upload to a closed server should fail")
	}

	got := map[string]int{}
	for _, ev := range events(t, buf) {
		name, _ := ev["event"].(string)
		data, _ := ev["data"].(map[string]interface{})
		if data["team_id"] != "T2" {
			t.Errorf("%s names workspace %v, want T2: %+v", name, data["team_id"], data)
		}
		got[name]++
	}
	want := map[string]int{
		"message_new":     1,
		"message_changed": 4,
		"message_deleted": 2,
		"send_result":     4,
		"upload_failed":   1,
	}
	for name, n := range want {
		if got[name] != n {
			t.Errorf("%s sent %d times, want %d", name, got[name], n)
		}
	}
	if got["upload_progress"] == 0 {
		t.Error("no upload_progress was sent")
	}
}
