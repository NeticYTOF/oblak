package main

// The harness both lineages' tests use: a fake Slack over httptest, a buffer that is safe to read while
// it is being written, and the small helpers around them. It carries no build tag, because it builds
// nothing from either lineage's runtime - which is exactly why it cannot live in a file that does. Moved
// here on 2 jan after the window shut; the 04:00 build is the proof, not this comment.

import (
	"bufio"
	"bytes"
	"encoding/json"
	"io"
	"net/http"
	"net/http/httptest"
	"net/url"
	"strings"
	"sync"
	"testing"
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
	mux.HandleFunc("/api/activity.feed", func(w http.ResponseWriter, r *http.Request) {
		writeJSON(w, `{"ok":true,"items":[
			{"item":{"type":"message_reaction","message":{"channel":"C1","ts":"10.0"},"reaction":{"user":"U2","name":"tada"}}},
			{"item":{"type":"thread_reply","message":{"channel":"C1","ts":"11.0"}}}
		]}`)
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

// The fake in runtime_test answers like a healthy workspace. These tests answer
// like a real one on a bad day, and assert what the user sees: the error code on
// the reply, no retry where a retry would post twice, and a session marked dead
// only when it actually is.
func muxServer(t *testing.T, h func(mux *http.ServeMux)) *httptest.Server {
	t.Helper()
	mux := http.NewServeMux()
	h(mux)
	srv := httptest.NewServer(mux)
	t.Cleanup(srv.Close)
	return srv
}

func notifies(t *testing.T, buf *safeBuf) []map[string]interface{} {
	t.Helper()
	var out []map[string]interface{}
	for _, e := range events(t, buf) {
		if e["event"] == "notify" {
			out = append(out, e)
		}
	}
	return out
}


func (s *safeBuf) String() string {
	s.mu.Lock()
	defer s.mu.Unlock()
	return s.b.String()
}