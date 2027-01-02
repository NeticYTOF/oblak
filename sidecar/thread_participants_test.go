//go:build manager

package main

import (
	"encoding/json"
	"fmt"
	"net/http"
	"reflect"
	"strings"
	"testing"
)

// threadParticipants runs the thread command against a fake Slack that answers
// with these messages, and returns the participants in the reply.
func threadParticipants(t *testing.T, messages string) []string {
	t.Helper()
	srv := muxServer(t, func(mux *http.ServeMux) {
		mux.HandleFunc("/api/conversations.replies", func(w http.ResponseWriter, r *http.Request) {
			writeJSON(w, `{"ok":true,"has_more":false,"messages":[`+messages+`]}`)
		})
	})
	s, buf := serverWith(t, srv, "U1")
	got := runLines(t, s, buf, `{"kind":"cmd","id":1,"cmd":"thread","args":{"team_id":"T1","channel_id":"C1","root_ts":"1.0"}}`)
	data, _ := got[1]["data"].(map[string]interface{})
	raw, ok := data["participants"].([]interface{})
	if !ok {
		t.Fatalf("no participants list in %+v", got[1])
	}
	out := make([]string, 0, len(raw))
	for _, v := range raw {
		out = append(out, v.(string))
	}
	return out
}

// Two senders are reported in the order they first spoke, a repeat only once.
func TestThreadParticipantsAreDistinctInOrder(t *testing.T) {
	got := threadParticipants(t, `
		{"ts":"1.0","user":"U7","text":"root","reply_count":3},
		{"ts":"2.0","user":"U3","text":"a","thread_ts":"1.0"},
		{"ts":"3.0","user":"U7","text":"b","thread_ts":"1.0"},
		{"ts":"4.0","user":"U3","text":"c","thread_ts":"1.0"}`)
	if want := []string{"U7", "U3"}; !reflect.DeepEqual(got, want) {
		t.Errorf("participants = %v, want %v", got, want)
	}
}

// Someone whose reply is on another page is known only from the root's
// reply_users, and comes after everyone on this page.
func TestThreadParticipantsIncludeTheRootsReplyUsers(t *testing.T) {
	got := threadParticipants(t, `
		{"ts":"1.0","user":"U7","text":"root","reply_count":9,"reply_users":["U9","U3"]},
		{"ts":"2.0","user":"U3","text":"a","thread_ts":"1.0"}`)
	if want := []string{"U7", "U3", "U9"}; !reflect.DeepEqual(got, want) {
		t.Errorf("participants = %v, want %v", got, want)
	}
}

func TestThreadParticipantsAreCappedAtFifty(t *testing.T) {
	var ids []string
	for i := 0; i < 60; i++ {
		ids = append(ids, fmt.Sprintf("U%03d", i))
	}
	users, _ := json.Marshal(ids)
	got := threadParticipants(t, `{"ts":"1.0","user":"U000","text":"root","reply_users":`+string(users)+`}`)
	if len(got) != 50 || strings.Join(got, ",") != strings.Join(ids[:50], ",") {
		t.Errorf("got %d participants: %v", len(got), got)
	}
}
