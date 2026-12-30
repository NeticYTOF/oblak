package main

import (
	"fmt"
	"net/http"
	"strings"
	"sync/atomic"
	"testing"
	"time"
)

// An event and a page of its channel can cross: Slack made the page before the event, and it
// lands after the UI was sent the event. Kept, it was served without the event for as long as
// a page is kept (review-log 719).

const (
	greenRow = `{"ts":"5.0","user":"U2","text":"green"}`
	blueRow  = `{"ts":"6.0","user":"U2","text":"blue"}`
	oliveRow = `{"ts":"5.0","user":"U2","text":"olive"}`
	blueSaid = `{"type":"message","channel":"C1","ts":"6.0","user":"U2","text":"blue"}`
)

func pageOf(rows ...string) string {
	return `{"ok":true,"has_more":false,"messages":[` + strings.Join(rows, ",") + `]}`
}

func wordsOn(rows []wireMessage) string {
	words := make([]string, 0, len(rows))
	for _, r := range rows {
		words = append(words, r.Text)
	}
	return strings.Join(words, ",")
}

func TestAPageThatCrossesAnEventHasIt(t *testing.T) {
	reads := map[string]func(m *manager) ([]wireMessage, error){
		"history": func(m *manager) ([]wireMessage, error) {
			got, err := m.history("T1", "C1", "", 50, "", "")
			return got.Messages, err
		},
		"open": func(m *manager) ([]wireMessage, error) {
			got, err := m.conversationOpen("T1", "C1", "", 50)
			rows, _ := got["messages"].([]wireMessage)
			return rows, err
		},
	}
	for _, tc := range []struct {
		name  string
		event string
		then  string
		want  string
		asked int32
	}{
		{"a message", blueSaid, pageOf(greenRow, blueRow), "green,blue", 2},
		{"an edit", `{"type":"message","subtype":"message_changed","channel":"C1","ts":"7.0","message":{"ts":"5.0","text":"olive"}}`,
			pageOf(oliveRow), "olive", 2},
		{"a delete", `{"type":"message","subtype":"message_deleted","channel":"C1","ts":"7.0","deleted_ts":"5.0"}`,
			pageOf(), "", 2},
		// another channel's message says nothing about this page, so it costs no request.
		{"elsewhere", `{"type":"message","channel":"C2","ts":"6.0","user":"U2","text":"blue"}`,
			pageOf(oliveRow), "green", 1},
	} {
		for how, read := range reads {
			var m *manager
			var asked atomic.Int32
			srv := muxServer(t, func(mux *http.ServeMux) {
				mux.HandleFunc("/api/conversations.history", func(w http.ResponseWriter, r *http.Request) {
					if asked.Add(1) > 1 {
						writeJSON(w, tc.then)
						return
					}
					// the event is told while this page is on its way, and is not on it.
					m.dispatch("T1", frame{raw: []byte(tc.event)})
					writeJSON(w, pageOf(greenRow))
				})
			})
			m = managerWithURL(t, srv.URL, "U1")
			for _, from := range []string{"slack", "memory"} {
				rows, err := read(m)
				if err != nil {
					t.Fatalf("%s, %s from %s: %v", tc.name, how, from, err)
				}
				if got := wordsOn(rows); got != tc.want {
					t.Errorf("%s, %s from %s = %q, want %q", tc.name, how, from, got, tc.want)
				}
				if n := asked.Load(); n != tc.asked {
					t.Errorf("%s, %s from %s: slack was asked %d times, want %d", tc.name, how, from, n, tc.asked)
				}
			}
			if n := len(m.get("T1").pages.asks); n != 0 {
				t.Errorf("%s, %s: %d pages still counted as on their way", tc.name, how, n)
			}
		}
	}
}

// The second ask is refused: the page from before the message is shown, because it is a page
// to read, and is not kept, so the next open has the message.
func TestAPageThatCrossedAndWasRefusedIsNotKept(t *testing.T) {
	var m *manager
	var asked atomic.Int32
	srv := muxServer(t, func(mux *http.ServeMux) {
		mux.HandleFunc("/api/conversations.history", func(w http.ResponseWriter, r *http.Request) {
			switch asked.Add(1) {
			case 1:
				m.dispatch("T1", frame{raw: []byte(blueSaid)})
				writeJSON(w, pageOf(greenRow))
			case 2:
				writeJSON(w, `{"ok":false,"error":"internal_error"}`)
			default:
				writeJSON(w, pageOf(greenRow, blueRow))
			}
		})
	})
	m = managerWithURL(t, srv.URL, "U1")
	for _, want := range []string{"green", "green,blue"} {
		got, err := m.history("T1", "C1", "", 50, "", "")
		if err != nil {
			t.Fatalf("history: %v", err)
		}
		if words := wordsOn(got.Messages); words != want {
			t.Errorf("page = %q, want %q", words, want)
		}
	}
	if n := asked.Load(); n != 3 {
		t.Errorf("slack was asked %d times, want 3", n)
	}
}

// The page is in and waits for the channel's header, and the message comes then.
func TestAPageThatWaitedForItsHeaderHasTheMessage(t *testing.T) {
	var m *manager
	var asked atomic.Int32
	srv := muxServer(t, func(mux *http.ServeMux) {
		mux.HandleFunc("/api/conversations.history", func(w http.ResponseWriter, r *http.Request) {
			if asked.Add(1) > 1 {
				writeJSON(w, pageOf(greenRow, blueRow))
				return
			}
			writeJSON(w, pageOf(greenRow))
		})
		mux.HandleFunc("/api/conversations.info", func(w http.ResponseWriter, r *http.Request) {
			// a page that was kept is a page that has been read.
			until := time.Now().Add(5 * time.Second)
			for m.get("T1").pages.count() == 0 && time.Now().Before(until) {
				time.Sleep(time.Millisecond)
			}
			m.dispatch("T1", frame{raw: []byte(blueSaid)})
			writeJSON(w, `{"ok":false,"error":"channel_not_found"}`)
		})
	})
	m = managerWithURL(t, srv.URL, "U1")
	got, err := m.conversationOpen("T1", "C1", "", 50)
	if err != nil {
		t.Fatalf("open: %v", err)
	}
	rows, _ := got["messages"].([]wireMessage)
	if words := wordsOn(rows); words != "green,blue" {
		t.Errorf("page = %q, want %q", words, "green,blue")
	}
	if n := asked.Load(); n != 2 {
		t.Errorf("slack was asked %d times, want 2", n)
	}
}

// A reaction Slack tells of goes on the kept page, once, whoever made it. A page that cannot
// say whether it has it already is dropped, as it always was.
func TestAnEchoIsPutOnTheKeptPage(t *testing.T) {
	f := newFakeSlack(t)
	m := managerWithUser(f, newSafeBuf(), "U1")
	pages := m.get("T1").pages
	for _, tc := range []struct {
		name  string
		users []string
		count int
		event string
		who   string
		kept  bool
		want  string
	}{
		{"ours, on the page already", []string{"U2", "U1"}, 2, "reaction_added", "U1", true, "tada 2 U2 U1"},
		{"ours, on a page from before it", []string{"U2"}, 1, "reaction_added", "U1", true, "tada 2 U2 U1"},
		{"ours, the first there", nil, 0, "reaction_added", "U1", true, "tada 1 U1"},
		{"ours, taken back", []string{"U2", "U1"}, 2, "reaction_removed", "U1", true, "tada 1 U2"},
		{"ours, taken back already", []string{"U2"}, 1, "reaction_removed", "U1", true, "tada 1 U2"},
		{"ours, the last there", []string{"U1"}, 1, "reaction_removed", "U1", true, ""},
		{"somebody else's", []string{"U2"}, 1, "reaction_added", "U3", true, "tada 2 U2 U3"},
		{"a cut list that names us", []string{"U1"}, 900, "reaction_removed", "U1", true, "tada 899 "},
		{"a cut list that does not", []string{"U2"}, 900, "reaction_added", "U1", false, ""},
	} {
		row := wireMessage{TS: "5.0", Text: "green"}
		if tc.count > 0 {
			row.Reactions = []wireReaction{{Name: "tada", Count: tc.count, Users: tc.users}}
		}
		handed := []wireMessage{row}
		pages.put("C1", cachedPage{messages: handed, at: time.Now()})
		m.dispatch("T1", frame{raw: []byte(`{"type":"` + tc.event + `","user":"` + tc.who +
			`","reaction":"tada","item":{"type":"message","channel":"C1","ts":"5.0"}}`)})

		cp, kept := pages.get("C1", pageTTL)
		if kept != tc.kept {
			t.Errorf("%s: kept = %v, want %v", tc.name, kept, tc.kept)
		}
		got := ""
		if kept {
			for _, r := range cp.messages[0].Reactions {
				got += fmt.Sprintf("%s %d %s", r.Name, r.Count, strings.Join(r.Users, " "))
			}
		}
		if got != tc.want {
			t.Errorf("%s: %q, want %q", tc.name, got, tc.want)
		}
		// the same rows can be on their way to the UI, so they are not the ones changed.
		if tc.count > 0 && handed[0].Reactions[0].Count != tc.count {
			t.Errorf("%s: the rows handed out changed to %d", tc.name, handed[0].Reactions[0].Count)
		}
	}
}

// An answer says which workspace it is about, a refusal too, or a page asked for before a
// switch cannot be told from one asked for after it. The process speaks for none.
func TestARepliesLineNamesItsWorkspace(t *testing.T) {
	srv := muxServer(t, func(mux *http.ServeMux) {
		mux.HandleFunc("/api/conversations.history", func(w http.ResponseWriter, r *http.Request) {
			writeJSON(w, pageOf(greenRow))
		})
	})
	s, buf := serverWith(t, srv, "U1")
	lines := []string{
		`{"kind":"cmd","id":1,"cmd":"history","args":{"team_id":"T1","channel_id":"C1"}}`,
		`{"kind":"cmd","id":2,"cmd":"history","args":{"team_id":"T9","channel_id":"C1"}}`,
		`{"kind":"cmd","id":3,"cmd":"hello"}`,
	}
	if err := serveWith(strings.NewReader(strings.Join(lines, "\n")), s); err != nil {
		t.Fatalf("serve: %v", err)
	}
	got := ""
	for _, line := range events(t, buf) {
		if line["kind"] == "reply" {
			got += fmt.Sprintf("%v %v %v;", line["id"], line["ok"], line["team_id"])
		}
	}
	if want := "1 true T1;2 false T9;3 true <nil>;"; got != want {
		t.Errorf("replies = %q, want %q", got, want)
	}
	if n := len(s.c.teams); n != 0 {
		t.Errorf("%d commands still noted after they were answered", n)
	}
}
