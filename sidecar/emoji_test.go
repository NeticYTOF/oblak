//go:build manager

package main

import (
	"fmt"
	"net/http"
	"net/http/httptest"
	"sync/atomic"
	"testing"
	"time"
)

// emojiSlack answers emoji.list with a table naming the request it came from, so
// a test can tell which fetch it is looking at. Request number failOn answers
// with failBody instead.
func emojiSlack(t *testing.T, hits *int32, failOn int32, failBody string) *httptest.Server {
	t.Helper()
	return muxServer(t, func(mux *http.ServeMux) {
		mux.HandleFunc("/api/emoji.list", func(w http.ResponseWriter, r *http.Request) {
			n := atomic.AddInt32(hits, 1)
			if n == failOn {
				writeJSON(w, failBody)
				return
			}
			writeJSON(w, fmt.Sprintf(`{"ok":true,"emoji":{"shipit":"v%d"}}`, n))
		})
	})
}

func shipit(reply map[string]interface{}) interface{} {
	data, _ := reply["data"].(map[string]interface{})
	table, _ := data["emoji"].(map[string]interface{})
	return table["shipit"]
}

const (
	emojiLine   = `{"kind":"cmd","id":%d,"cmd":"emoji","args":{"team_id":"T1"}}`
	refreshLine = `{"kind":"cmd","id":%d,"cmd":"emoji","args":{"team_id":"T1","refresh":true}}`
)

func TestEmojiSecondCallIsServedFromCache(t *testing.T) {
	var hits int32
	s, buf := serverWith(t, emojiSlack(t, &hits, 0, ""), "U1")
	got := runLines(t, s, buf, fmt.Sprintf(emojiLine, 1), fmt.Sprintf(emojiLine, 2))
	if n := atomic.LoadInt32(&hits); n != 1 {
		t.Errorf("two calls made %d requests, want 1", n)
	}
	if shipit(got[1]) != "v1" || shipit(got[2]) != "v1" {
		t.Errorf("replies = %v, %v", got[1], got[2])
	}
}

func TestEmojiRefreshForcesARefetch(t *testing.T) {
	var hits int32
	s, buf := serverWith(t, emojiSlack(t, &hits, 0, ""), "U1")
	got := runLines(t, s, buf, fmt.Sprintf(emojiLine, 1), fmt.Sprintf(refreshLine, 2), fmt.Sprintf(emojiLine, 3))
	if n := atomic.LoadInt32(&hits); n != 2 {
		t.Errorf("call, refresh, call made %d requests, want 2", n)
	}
	if shipit(got[2]) != "v2" || shipit(got[3]) != "v2" {
		t.Errorf("refreshed table was not kept: %v, %v", got[2], got[3])
	}
}

// A refresh that fails says so, and the table from before it is still served.
func TestEmojiFailedRefreshKeepsThePreviousTable(t *testing.T) {
	var hits int32
	s, buf := serverWith(t, emojiSlack(t, &hits, 2, `{"ok":false,"error":"internal_error"}`), "U1")
	got := runLines(t, s, buf, fmt.Sprintf(emojiLine, 1), fmt.Sprintf(refreshLine, 2), fmt.Sprintf(emojiLine, 3))
	if codeOf(got[2]) != "internal_error" {
		t.Errorf("failed refresh reply = %v", got[2])
	}
	if shipit(got[3]) != "v1" {
		t.Errorf("table after a failed refresh = %v, want the previous one", got[3])
	}
	if n := atomic.LoadInt32(&hits); n != 2 {
		t.Errorf("made %d requests, want 2", n)
	}
}

// After ten minutes the table is fetched again. If that fails the old table is
// still better than an empty picker, unless the session itself is dead.
func TestEmojiExpiry(t *testing.T) {
	cases := []struct {
		name, failBody string
		failOn         int32
		want           string
		wantErr        bool
	}{
		{name: "refetched", want: "v2"},
		{name: "failed refetch serves the old table", failOn: 2, failBody: `{"ok":false,"error":"internal_error"}`, want: "v1"},
		{name: "dead session is reported", failOn: 2, failBody: `{"ok":false,"error":"invalid_auth"}`, wantErr: true},
	}
	for _, tc := range cases {
		t.Run(tc.name, func(t *testing.T) {
			var hits int32
			m := managerWithURL(t, emojiSlack(t, &hits, tc.failOn, tc.failBody).URL, "U1")
			if _, err := m.emoji("T1", false); err != nil {
				t.Fatalf("emoji: %v", err)
			}
			m.sessions["T1"].emojiAt = time.Now().Add(-emojiTTL - time.Second)
			got, err := m.emoji("T1", false)
			if n := atomic.LoadInt32(&hits); n != 2 {
				t.Errorf("made %d requests, want 2", n)
			}
			if tc.wantErr {
				if errorCode(err) != "session_expired" {
					t.Fatalf("err = %v, want a dead session", err)
				}
				return
			}
			if err != nil {
				t.Fatalf("emoji: %v", err)
			}
			if table := got["emoji"].(map[string]string); table["shipit"] != tc.want {
				t.Errorf("table = %v, want %s", table, tc.want)
			}
		})
	}
}
