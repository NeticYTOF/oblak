package main

import (
	"bufio"
	"bytes"
	"encoding/json"
	"net/http"
	"net/http/httptest"
	"strings"
	"testing"
)

// fakeSlack answers the handful of methods the runtime uses. Each handler is
// overridable per test so a failure case is one line.
type fakeSlack struct {
	srv      *httptest.Server
	posted   map[string]string
	historyQ map[string]string
}

func newFakeSlack(t *testing.T) *fakeSlack {
	t.Helper()
	f := &fakeSlack{posted: map[string]string{}, historyQ: map[string]string{}}
	mux := http.NewServeMux()
	mux.HandleFunc("/api/client.userBoot", func(w http.ResponseWriter, r *http.Request) {
		writeJSON(w, `{"ok":true,"channels":[
			{"id":"C1","name":"general","is_channel":true,"is_member":true},
			{"id":"C2","name":"leadership","is_group":true,"is_private":true,"is_member":true},
			{"id":"C3","name":"archived","is_channel":true,"is_archived":true}
		],"ims":[{"id":"D1","is_im":true,"user":"U9"}]}`)
	})
	mux.HandleFunc("/api/client.counts", func(w http.ResponseWriter, r *http.Request) {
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
	f.srv = httptest.NewServer(mux)
	t.Cleanup(f.srv.Close)
	return f
}

func writeJSON(w http.ResponseWriter, body string) {
	w.Header().Set("Content-Type", "application/json")
	_, _ = w.Write([]byte(body))
}

// managerWith returns a manager holding one live session pointed at the fake.
func managerWith(f *fakeSlack, buf *bytes.Buffer) *manager {
	c := newConn(buf)
	m := newManager(c)
	m.sessions["T1"] = &live{
		rec:   session{TeamID: "T1", Token: "xoxc-t", Cookie: "d=c"},
		api:   newAPI(f.srv.URL+"/api", "xoxc-t", "d=c"),
		cache: newCache(),
		names: nil,
	}
	return m
}

func events(t *testing.T, buf *bytes.Buffer) []map[string]interface{} {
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
	buf := &bytes.Buffer{}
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
	m := managerWith(f, &bytes.Buffer{})

	got, err := m.history("T1", "C1", "", 999)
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
	buf := &bytes.Buffer{}
	m := managerWith(f, buf)

	data, err := m.send("T1", "C1", "hello there", "", "")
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
	m := managerWith(f, &bytes.Buffer{})
	if _, err := m.send("T1", "C1", "   ", "", ""); err == nil {
		t.Fatal("want an error for empty text")
	}
}

func TestDispatchMapsFrames(t *testing.T) {
	f := newFakeSlack(t)
	buf := &bytes.Buffer{}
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
