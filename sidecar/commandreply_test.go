package main

import (
	"bufio"
	"encoding/json"
	"net/http"
	"net/http/httptest"
	"strings"
	"testing"
)

// everyCommand is every name the switch answers, except `connect_all`: that one
// reads the stored sessions and connects each of them, which on a machine where
// somebody has signed in means a real request to Slack with their token. A test does
// not get to do that. Everything else is here, and adding a command without adding it
// to this list is the one-line miss the test below cannot see.
//
// It is written out rather than derived, because deriving it from the switch would
// make the test agree with the switch by construction.
var everyCommand = []string{
	"hello",
	"session",
	"connect",
	"sidebar",
	"history",
	"send",
	"conversation_open",
	"thread",
	"react",
	"unreact",
	"edit",
	"delete",
	"mark_read",
	"person",
	"people",
	"search",
	"typing",
	"upload",
	"upload_begin",
	"upload_commit",
	"upload_finish",
	"upload_cancel",
	"save_thumb",
	"save_file",
	"workspaces",
	"pins",
	"pin",
	"unpin",
	"bookmarks",
	"follow_thread",
	"subscribe_thread",
	"directory",
	"members",
	"join",
	"leave",
	"set_presence",
	"set_status",
	"snooze",
	"drafts",
	"save_draft",
	"delete_draft",
	"create_channel",
	"rename_channel",
	"set_topic",
	"emoji",
	"presence",
	"dnd",
	"channels",
	"channels_page",
	"open_dm",
	"diagnostics",
	"activity",
	"mark_all_read",
	"unsnooze",
	"channel_info",
	"usergroups",
	"prefs",
	"prefs_get",
	"notify_settings_get",
	"set_pref",
	"prefs_set",
	"notify_settings_set",
	"own_profile",
	"permalink",
	"files",
	"search_files",
	"reactions",
	"archive_channel",
	"invite",
	"kick",
	"disconnect",
	"logout",
	"login",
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

	for _, name := range everyCommand {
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
