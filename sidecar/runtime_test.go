package main

import (
	"bufio"
	"bytes"
	"encoding/json"
	"errors"
	"io"
	"net/http"
	"net/http/httptest"
	"net/url"
	"os"
	"path/filepath"
	"strings"
	"sync"
	"testing"
	"time"
)

// safeBuf is a bytes.Buffer that can be written by the sidecar while the test
// reads it. The real UI reads a pipe, so this only exists for tests.
type safeBuf struct {
	mu sync.Mutex
	b  bytes.Buffer
}

func newSafeBuf() *safeBuf { return &safeBuf{} }

func (s *safeBuf) Write(p []byte) (int, error) {
	s.mu.Lock()
	defer s.mu.Unlock()
	return s.b.Write(p)
}

func (s *safeBuf) String() string {
	s.mu.Lock()
	defer s.mu.Unlock()
	return s.b.String()
}

// fakeSlack answers the handful of methods the runtime uses. Each handler is
// overridable per test so a failure case is one line.
type fakeSlack struct {
	countsBody     string // when set, /api/client.counts answers with this instead
	pinsBody       string // when set, /api/pins.list answers with this instead
	bookmarksBody  string // when set, /api/bookmarks.list answers with this instead
	infoBody       string // when set, /api/conversations.info answers with this instead
	srv            *httptest.Server
	posted         map[string]string
	historyQ       map[string]string
	searchQ        map[string]url.Values // last form per search method
	alreadyReacted bool
	expired        bool
	// completeCalls counts files.completeUploadExternal calls, because one upload
	// of several files must complete them in one call and post one message.
	completeCalls int
}

func newFakeSlack(t *testing.T) *fakeSlack {
	t.Helper()
	f := &fakeSlack{posted: map[string]string{}, historyQ: map[string]string{}, searchQ: map[string]url.Values{}}
	mux := http.NewServeMux()
	mux.HandleFunc("/api/client.userBoot", func(w http.ResponseWriter, r *http.Request) {
		writeJSON(w, `{"ok":true,"channels":[
			{"id":"C1","name":"general","is_channel":true,"is_member":true},
			{"id":"C2","name":"leadership","is_group":true,"is_private":true,"is_member":true},
			{"id":"C3","name":"archived","is_channel":true,"is_archived":true}
		],"ims":[{"id":"D1","is_im":true,"user":"U9"}]}`)
	})
	mux.HandleFunc("/api/client.counts", func(w http.ResponseWriter, r *http.Request) {
		if f.countsBody != "" {
			writeJSON(w, f.countsBody)
			return
		}
		writeJSON(w, `{"ok":true,"channels":[{"id":"C1","has_unreads":true,"mention_count":2,"last_read":"1.0"}],
			"ims":[{"id":"D1","has_unreads":true,"mention_count":0}],"mpims":[]}`)
	})
	mux.HandleFunc("/api/users.list", func(w http.ResponseWriter, r *http.Request) {
		writeJSON(w, `{"ok":true,"members":[{"id":"U9","name":"alice","profile":{"display_name":"alice"}}]}`)
	})
	mux.HandleFunc("/api/users.channelSections.list", func(w http.ResponseWriter, r *http.Request) {
		// Deliberately unavailable, to exercise the fallback.
		writeJSON(w, `{"ok":false,"error":"unknown_method"}`)
	})
	mux.HandleFunc("/api/conversations.history", func(w http.ResponseWriter, r *http.Request) {
		_ = r.ParseForm()
		f.historyQ["channel"] = r.Form.Get("channel")
		f.historyQ["limit"] = r.Form.Get("limit")
		f.historyQ["oldest"] = r.Form.Get("oldest")
		f.historyQ["latest"] = r.Form.Get("latest")
		writeJSON(w, `{"ok":true,"has_more":true,"response_metadata":{"next_cursor":"cur2"},
			"messages":[{"ts":"2.0","user":"U1","text":"second"},{"ts":"1.0","user":"U1","text":"first"}]}`)
	})
	mux.HandleFunc("/api/chat.postMessage", func(w http.ResponseWriter, r *http.Request) {
		_ = r.ParseForm()
		for k := range r.Form {
			f.posted[k] = r.Form.Get(k)
		}
		writeJSON(w, `{"ok":true,"channel":"C1","ts":"9.9"}`)
	})
	mux.HandleFunc("/api/conversations.replies", func(w http.ResponseWriter, r *http.Request) {
		writeJSON(w, `{"ok":true,"has_more":false,"messages":[
			{"ts":"1.0","user":"U1","text":"root","reply_count":2},
			{"ts":"2.0","user":"U2","text":"reply one","thread_ts":"1.0"},
			{"ts":"3.0","user":"U3","text":"reply two","thread_ts":"1.0"}]}`)
	})
	mux.HandleFunc("/api/reactions.add", func(w http.ResponseWriter, r *http.Request) {
		_ = r.ParseForm()
		f.posted["reaction."+r.Form.Get("name")] = r.Form.Get("timestamp")
		if f.alreadyReacted {
			writeJSON(w, `{"ok":false,"error":"already_reacted"}`)
			return
		}
		writeJSON(w, `{"ok":true}`)
	})
	mux.HandleFunc("/api/reactions.remove", func(w http.ResponseWriter, r *http.Request) {
		_ = r.ParseForm()
		f.posted["removed."+r.Form.Get("name")] = r.Form.Get("timestamp")
		writeJSON(w, `{"ok":true}`)
	})
	mux.HandleFunc("/api/chat.update", func(w http.ResponseWriter, r *http.Request) {
		_ = r.ParseForm()
		f.posted["update"] = r.Form.Get("text")
		writeJSON(w, `{"ok":true,"channel":"C1","ts":"1.0"}`)
	})
	mux.HandleFunc("/api/chat.delete", func(w http.ResponseWriter, r *http.Request) {
		_ = r.ParseForm()
		f.posted["deleted"] = r.Form.Get("ts")
		writeJSON(w, `{"ok":true}`)
	})
	mux.HandleFunc("/api/conversations.mark", func(w http.ResponseWriter, r *http.Request) {
		_ = r.ParseForm()
		f.posted["marked"] = r.Form.Get("ts")
		writeJSON(w, `{"ok":true}`)
	})
	mux.HandleFunc("/api/users.info", func(w http.ResponseWriter, r *http.Request) {
		writeJSON(w, `{"ok":true,"user":{"id":"U9","name":"alice","real_name":"Alice Chen","tz_label":"IST",
			"profile":{"display_name":"alice","title":"Design","email":"alice@example.com","status_emoji":":palm_tree:","status_text":"On holiday"}}}`)
	})
	mux.HandleFunc("/api/search.messages", func(w http.ResponseWriter, r *http.Request) {
		_ = r.ParseForm()
		f.searchQ["search.messages"] = r.Form
		writeJSON(w, `{"ok":true,"messages":{"total":2,"matches":[
			{"channel_id":"C1","channel_name":"general","ts":"5.0","user":"U1","text":"deploy green","permalink":"https://x/archives/C1/p5"}]}}`)
	})
	mux.HandleFunc("/api/files.getUploadURLExternal", func(w http.ResponseWriter, r *http.Request) {
		writeJSON(w, `{"ok":true,"upload_url":"http://`+r.Host+`/upload","file_id":"F1"}`)
	})
	mux.HandleFunc("/upload", func(w http.ResponseWriter, r *http.Request) {
		body, _ := io.ReadAll(r.Body)
		f.posted["uploaded_bytes"] = string(rune(len(body)))
		w.WriteHeader(http.StatusOK)
	})
	mux.HandleFunc("/api/files.completeUploadExternal", func(w http.ResponseWriter, r *http.Request) {
		_ = r.ParseForm()
		f.completeCalls++
		f.posted["complete_channel"] = r.Form.Get("channel_id")
		f.posted["complete_files"] = r.Form.Get("files")
		f.posted["complete_comment"] = r.Form.Get("initial_comment")
		writeJSON(w, `{"ok":true}`)
	})
	mux.HandleFunc("/api/files.info", func(w http.ResponseWriter, r *http.Request) {
		_ = r.ParseForm()
		if r.Form.Get("file") == "F1" {
			writeJSON(w, `{"ok":true,"file":{"id":"F1","name":"a.txt","size":5,"url_private_download":"http://`+r.Host+`/files/F1","thumb_360":"http://`+r.Host+`/files/F1"}}`)
			return
		}
		writeJSON(w, `{"ok":true,"file":{"id":"F2","name":"a.zip","size":5,"url_private_download":"http://`+r.Host+`/files/F1"}}`)
	})
	mux.HandleFunc("/files/F1", func(w http.ResponseWriter, r *http.Request) {
		if r.Header.Get("Cookie") == "" {
			w.WriteHeader(http.StatusForbidden)
			return
		}
		_, _ = w.Write([]byte("hello"))
	})
	mux.HandleFunc("/api/pins.list", func(w http.ResponseWriter, r *http.Request) {
		if f.pinsBody != "" {
			writeJSON(w, f.pinsBody)
			return
		}
		writeJSON(w, `{"ok":true,"items":[{"channel":"C1","created":1700000000,"created_by":"U1","message":{"ts":"2.0","user":"U2","text":"pinned one"}}]}`)
	})
	mux.HandleFunc("/api/pins.add", func(w http.ResponseWriter, r *http.Request) {
		_ = r.ParseForm()
		f.posted["pinned"] = r.Form.Get("timestamp")
		writeJSON(w, `{"ok":true}`)
	})
	mux.HandleFunc("/api/pins.remove", func(w http.ResponseWriter, r *http.Request) {
		_ = r.ParseForm()
		f.posted["unpinned"] = r.Form.Get("timestamp")
		writeJSON(w, `{"ok":true}`)
	})
	mux.HandleFunc("/api/bookmarks.list", func(w http.ResponseWriter, r *http.Request) {
		if f.bookmarksBody != "" {
			writeJSON(w, f.bookmarksBody)
			return
		}
		writeJSON(w, `{"ok":true,"bookmarks":[{"id":"B1","title":"Handbook","link":"https://x/handbook","type":"link","emoji":":book:"}]}`)
	})
	mux.HandleFunc("/api/subscriptions.thread.add", func(w http.ResponseWriter, r *http.Request) {
		_ = r.ParseForm()
		f.posted["followed"] = r.Form.Get("thread_ts")
		writeJSON(w, `{"ok":true}`)
	})
	mux.HandleFunc("/api/subscriptions.thread.remove", func(w http.ResponseWriter, r *http.Request) {
		_ = r.ParseForm()
		f.posted["unfollowed"] = r.Form.Get("thread_ts")
		writeJSON(w, `{"ok":true}`)
	})
	mux.HandleFunc("/api/auth.test", func(w http.ResponseWriter, r *http.Request) {
		if f.expired {
			writeJSON(w, `{"ok":false,"error":"invalid_auth"}`)
			return
		}
		writeJSON(w, `{"ok":true,"team_id":"T1","team":"hackclub","user_id":"U1","user":"aarav","url":"https://hackclub.slack.com/"}`)
	})
	mux.HandleFunc("/api/conversations.members", func(w http.ResponseWriter, r *http.Request) {
		writeJSON(w, `{"ok":true,"members":["U1","U2"],"response_metadata":{"next_cursor":""}}`)
	})
	mux.HandleFunc("/api/conversations.join", func(w http.ResponseWriter, r *http.Request) {
		_ = r.ParseForm()
		f.posted["joined"] = r.Form.Get("channel")
		writeJSON(w, `{"ok":true}`)
	})
	mux.HandleFunc("/api/conversations.leave", func(w http.ResponseWriter, r *http.Request) {
		_ = r.ParseForm()
		f.posted["left"] = r.Form.Get("channel")
		writeJSON(w, `{"ok":true}`)
	})
	mux.HandleFunc("/api/users.setPresence", func(w http.ResponseWriter, r *http.Request) {
		_ = r.ParseForm()
		f.posted["presence"] = r.Form.Get("presence")
		writeJSON(w, `{"ok":true}`)
	})
	mux.HandleFunc("/api/users.profile.set", func(w http.ResponseWriter, r *http.Request) {
		_ = r.ParseForm()
		f.posted["profile"] = r.Form.Get("profile")
		writeJSON(w, `{"ok":true}`)
	})
	mux.HandleFunc("/api/dnd.setSnooze", func(w http.ResponseWriter, r *http.Request) {
		_ = r.ParseForm()
		f.posted["snooze"] = r.Form.Get("num_minutes")
		writeJSON(w, `{"ok":true}`)
	})
	mux.HandleFunc("/api/dnd.endSnooze", func(w http.ResponseWriter, r *http.Request) {
		f.posted["snooze"] = "ended"
		writeJSON(w, `{"ok":true}`)
	})
	mux.HandleFunc("/api/drafts.list", func(w http.ResponseWriter, r *http.Request) {
		writeJSON(w, `{"ok":true,"drafts":[{"id":"D1","channel_id":"C1","text":"unfinished thought","date_created":1700000000}]}`)
	})
	mux.HandleFunc("/api/drafts.create", func(w http.ResponseWriter, r *http.Request) {
		_ = r.ParseForm()
		f.posted["draft_blocks"] = r.Form.Get("blocks")
		f.posted["draft_destinations"] = r.Form.Get("destinations")
		f.posted["draft_composer"] = r.Form.Get("is_from_composer")
		writeJSON(w, `{"ok":true,"draft":{"id":"D2","channel_id":"C1","text":"saved"}}`)
	})
	mux.HandleFunc("/api/conversations.create", func(w http.ResponseWriter, r *http.Request) {
		_ = r.ParseForm()
		f.posted["created"] = r.Form.Get("name")
		writeJSON(w, `{"ok":true,"channel":{"id":"C99"}}`)
	})
	mux.HandleFunc("/api/conversations.rename", func(w http.ResponseWriter, r *http.Request) {
		_ = r.ParseForm()
		f.posted["renamed"] = r.Form.Get("name")
		writeJSON(w, `{"ok":true}`)
	})
	mux.HandleFunc("/api/conversations.setTopic", func(w http.ResponseWriter, r *http.Request) {
		_ = r.ParseForm()
		f.posted["topic"] = r.Form.Get("topic")
		writeJSON(w, `{"ok":true}`)
	})
	mux.HandleFunc("/api/emoji.list", func(w http.ResponseWriter, r *http.Request) {
		writeJSON(w, `{"ok":true,"emoji":{"shipit":"https://x/shipit.png","tada":":tada:"}}`)
	})
	mux.HandleFunc("/api/users.getPresence", func(w http.ResponseWriter, r *http.Request) {
		_ = r.ParseForm()
		state := "away"
		if r.Form.Get("user") == "U1" {
			state = "active"
		}
		writeJSON(w, `{"ok":true,"presence":"`+state+`","online":true}`)
	})
	mux.HandleFunc("/api/dnd.info", func(w http.ResponseWriter, r *http.Request) {
		writeJSON(w, `{"ok":true,"dnd_enabled":true,"snooze_enabled":false,"next_dnd_end_ts":1700000000}`)
	})
	mux.HandleFunc("/api/conversations.list", func(w http.ResponseWriter, r *http.Request) {
		writeJSON(w, `{"ok":true,"channels":[
			{"id":"C1","name":"general","is_channel":true,"is_member":true,"num_members":48,"topic":{"value":"all hands"}},
			{"id":"C5","name":"secret","is_private":true,"is_member":false,"num_members":3}],
			"response_metadata":{"next_cursor":"more"}}`)
	})
	mux.HandleFunc("/api/conversations.open", func(w http.ResponseWriter, r *http.Request) {
		_ = r.ParseForm()
		f.posted["dm_user"] = r.Form.Get("users")
		if strings.Contains(r.Form.Get("users"), ",") {
			writeJSON(w, `{"ok":true,"channel":{"id":"G88","name":"mpdm-a--b--c-1","is_mpim":true}}`)
			return
		}
		writeJSON(w, `{"ok":true,"channel":{"id":"D77"}}`)
	})
	mux.HandleFunc("/api/conversations.info", func(w http.ResponseWriter, r *http.Request) {
		if f.infoBody != "" {
			writeJSON(w, f.infoBody)
			return
		}
		writeJSON(w, `{"ok":true,"channel":{"id":"C1","name":"general","is_member":true,"num_members":48,"topic":{"value":"all hands"},"purpose":{"value":"the main room"}}}`)
	})
	mux.HandleFunc("/api/usergroups.list", func(w http.ResponseWriter, r *http.Request) {
		writeJSON(w, `{"ok":true,"usergroups":[{"id":"S1","name":"Design","handle":"design","description":"designers","user_count":4,"users":["U1","U2"]}]}`)
	})
	mux.HandleFunc("/api/users.prefs.get", func(w http.ResponseWriter, r *http.Request) {
		writeJSON(w, `{"ok":true,"prefs":{"all_notifications_prefs":"{\"push\":true}","muteSounds":false}}`)
	})
	mux.HandleFunc("/api/users.prefs.set", func(w http.ResponseWriter, r *http.Request) {
		_ = r.ParseForm()
		f.posted["pref"] = r.Form.Get("name") + "=" + r.Form.Get("value")
		writeJSON(w, `{"ok":true}`)
	})
	mux.HandleFunc("/api/users.profile.get", func(w http.ResponseWriter, r *http.Request) {
		writeJSON(w, `{"ok":true,"profile":{"display_name":"aarav","real_name":"Aarav Singh","title":"","email":"a@x","status_emoji":":palm_tree:","status_text":"On holiday"}}`)
	})
	mux.HandleFunc("/api/chat.getPermalink", func(w http.ResponseWriter, r *http.Request) {
		writeJSON(w, `{"ok":true,"permalink":"https://hackclub.slack.com/archives/C1/p100"}`)
	})
	mux.HandleFunc("/api/files.list", func(w http.ResponseWriter, r *http.Request) {
		writeJSON(w, `{"ok":true,"files":[{"id":"F1","name":"plan.pdf","mimetype":"application/pdf","size":1024,"user":"U1","permalink":"https://x/f1"}],
			"response_metadata":{"next_cursor":"n2"}}`)
	})
	mux.HandleFunc("/api/search.files", func(w http.ResponseWriter, r *http.Request) {
		_ = r.ParseForm()
		f.searchQ["search.files"] = r.Form
		writeJSON(w, `{"ok":true,"files":{"total":1,"matches":[{"id":"F2","name":"deploy.log","mimetype":"text/plain","size":10}]}}`)
	})
	mux.HandleFunc("/api/reactions.get", func(w http.ResponseWriter, r *http.Request) {
		writeJSON(w, `{"ok":true,"message":{"reactions":[{"name":"tada","count":2,"users":["U1","U9"]}]}}`)
	})
	mux.HandleFunc("/api/conversations.archive", func(w http.ResponseWriter, r *http.Request) {
		_ = r.ParseForm()
		f.posted["archived"] = r.Form.Get("channel")
		writeJSON(w, `{"ok":true}`)
	})
	mux.HandleFunc("/api/conversations.invite", func(w http.ResponseWriter, r *http.Request) {
		_ = r.ParseForm()
		f.posted["invited"] = r.Form.Get("users")
		writeJSON(w, `{"ok":true}`)
	})
	mux.HandleFunc("/api/conversations.kick", func(w http.ResponseWriter, r *http.Request) {
		_ = r.ParseForm()
		f.posted["kicked"] = r.Form.Get("user")
		writeJSON(w, `{"ok":true}`)
	})
	f.srv = httptest.NewServer(mux)
	t.Cleanup(f.srv.Close)
	return f
}

func writeJSON(w http.ResponseWriter, body string) {
	w.Header().Set("Content-Type", "application/json")
	_, _ = w.Write([]byte(body))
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

func events(t *testing.T, buf *safeBuf) []map[string]interface{} {
	t.Helper()
	var out []map[string]interface{}
	sc := bufio.NewScanner(strings.NewReader(buf.String()))
	for sc.Scan() {
		var v map[string]interface{}
		if err := json.Unmarshal(sc.Bytes(), &v); err != nil {
			t.Fatalf("bad line %q", sc.Text())
		}
		out = append(out, v)
	}
	return out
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
	m := managerWithUser(f, buf, "U1")
	pages := m.get("T1").pages
	pages.put("C1", cachedPage{})

	if err := m.react("T1", "C1", "1.0", "tada", false); err != nil {
		t.Fatalf("react: %v", err)
	}
	if pages.count() != 0 {
		t.Error("the cached page survived a reaction")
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
	// The client tells its own reaction from anybody else's by this (review-log 713).
	for i, ev := range evs {
		if who := ev["data"].(map[string]interface{})["user_id"]; who != "U1" {
			t.Errorf("event %d is by %v, want U1", i, who)
		}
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

	// The callback connect leaves on the session names the workspace that is waiting
	// (review-log 706).
	l.api.notify(3)
	evs = events(t, buf)
	if len(evs) != 2 || evs[1]["event"] != "rate_limited" {
		t.Fatalf("events = %+v", evs)
	}
	if wait := evs[1]["data"].(map[string]interface{}); wait["team_id"] != "T1" || wait["wait"] != 3.0 {
		t.Errorf("rate_limited data = %+v", wait)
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

// A DM has no name at Slack. The header takes it from the names the sidebar already has, and
// says who the DM is with so the client can ask when nobody has named them (review-log 706).
func TestADMsHeaderNamesItsPerson(t *testing.T) {
	f := newFakeSlack(t)
	f.infoBody = `{"ok":true,"channel":{"id":"D1","is_im":true,"user":"U9"}}`
	m := managerWith(f, newSafeBuf())
	info, err := m.channelInfo("T1", "D1")
	if err != nil {
		t.Fatalf("channel info: %v", err)
	}
	if info["name"] != "" || info["user"] != "U9" || info["kind"] != "dm" {
		t.Errorf("before a sidebar = %+v", info)
	}
	if _, err := m.sidebar("T1"); err != nil {
		t.Fatalf("sidebar: %v", err)
	}
	info, err = m.channelInfo("T1", "D1")
	if err != nil {
		t.Fatalf("channel info: %v", err)
	}
	if info["name"] != "alice" || info["user"] != "U9" {
		t.Errorf("after a sidebar = %+v", info)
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
