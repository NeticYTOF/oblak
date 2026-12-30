package main

import (
	"encoding/json"
	"fmt"
	"net/http"
	"strings"
	"sync/atomic"
	"testing"
	"time"
)

// Slack cuts the list of who reacted on a message with very many, and a page with a cut list
// cannot say whether our own reaction is in its count. The message is asked about by itself
// then, and only then (review-log 724).

const (
	cutRow   = `{"ts":"5.0","user":"U2","text":"green","reactions":[{"name":"tada","count":900,"users":["U2","U3"]}]}`
	wholeRow = `{"ts":"5.0","user":"U2","text":"green","reactions":[{"name":"tada","count":2,"users":["U2","U3"]}]}`

	openC1   = `{"kind":"cmd","id":1,"cmd":"history","args":{"team_id":"T1","channel_id":"C1"}}`
	threadC1 = `{"kind":"cmd","id":1,"cmd":"thread","args":{"team_id":"T1","channel_id":"C1","root_ts":"5.0"}}`
	wholeC1  = `{"kind":"cmd","id":1,"cmd":"conversation_open","args":{"team_id":"T1","channel_id":"C1"}}`
	reactC1  = `{"kind":"cmd","id":2,"cmd":"react","args":{"team_id":"T1","channel_id":"C1","ts":"5.0","emoji":"tada"}}`

	ourEcho   = `{"type":"reaction_added","user":"U1","reaction":"tada","item":{"type":"message","channel":"C1","ts":"5.0"}}`
	theirEcho = `{"type":"reaction_added","user":"U4","reaction":"tada","item":{"type":"message","channel":"C1","ts":"5.0"}}`

	// the whole list, with ours in it. three names stand for all of them, so the count is three.
	wholeWithUs = `{"ok":true,"message":{"reactions":[{"name":"tada","count":3,"users":["U2","U3","U1"]}]}}`
)

// settleServer answers the pages with `row` and reactions.get with what `get` says to its
// nth ask.
func settleServer(t *testing.T, row string, get func(n int32) string) (*server, *safeBuf, *atomic.Int32) {
	t.Helper()
	asked := &atomic.Int32{}
	page := func(w http.ResponseWriter, r *http.Request) { writeJSON(w, pageOf(row)) }
	srv := muxServer(t, func(mux *http.ServeMux) {
		mux.HandleFunc("/api/conversations.history", page)
		mux.HandleFunc("/api/conversations.replies", page)
		mux.HandleFunc("/api/reactions.add", func(w http.ResponseWriter, r *http.Request) {
			writeJSON(w, `{"ok":true}`)
		})
		mux.HandleFunc("/api/reactions.get", func(w http.ResponseWriter, r *http.Request) {
			_ = r.ParseForm()
			if got := r.Form.Get("channel") + " " + r.Form.Get("timestamp") + " " + r.Form.Get("full"); got != "C1 5.0 true" {
				t.Errorf("asked about %q, want %q", got, "C1 5.0 true")
			}
			writeJSON(w, get(asked.Add(1)))
		})
	})
	s, buf := serverWith(t, srv, "U1")
	return s, buf, asked
}

func say(t *testing.T, s *server, line string) {
	t.Helper()
	var cmd command
	if err := json.Unmarshal([]byte(line), &cmd); err != nil {
		t.Fatalf("bad command %q: %v", line, err)
	}
	s.handle(cmd)
}

// settledAfter waits for `want` settled events, then a moment more for one too many.
func settledAfter(t *testing.T, buf *safeBuf, want int) []map[string]interface{} {
	t.Helper()
	read := func() []map[string]interface{} {
		var out []map[string]interface{}
		for _, line := range events(t, buf) {
			if line["event"] == "reactions_settled" {
				out = append(out, line["data"].(map[string]interface{}))
			}
		}
		return out
	}
	until := time.Now().Add(5 * time.Second)
	for len(read()) < want && time.Now().Before(until) {
		time.Sleep(time.Millisecond)
	}
	time.Sleep(50 * time.Millisecond)
	got := read()
	if len(got) != want {
		t.Fatalf("%d settled events, want %d: %+v", len(got), want, got)
	}
	return got
}

func said(data map[string]interface{}) string {
	return fmt.Sprintf("%v %v %v %v", data["team_id"], data["channel_id"], data["ts"], data["reactions"])
}

const settledLine = "T1 C1 5.0 [map[count:3 name:tada users:[U2 U3 U1]]]"

// The command tells our reaction and Slack's echo tells it again: one reaction, one ask.
func TestACutListIsAskedAboutOnceAfterOurReaction(t *testing.T) {
	for name, open := range map[string]string{"history": openC1, "thread": threadC1, "open": wholeC1} {
		s, buf, asked := settleServer(t, cutRow, func(int32) string { return wholeWithUs })
		say(t, s, open)
		settledAfter(t, buf, 0)
		say(t, s, reactC1)
		s.m.dispatch("T1", frame{raw: []byte(ourEcho)})
		if got := said(settledAfter(t, buf, 1)[0]); got != settledLine {
			t.Errorf("%s: settled = %q, want %q", name, got, settledLine)
		}
		if n := asked.Load(); n != 1 {
			t.Errorf("%s: slack was asked %d times, want 1", name, n)
		}
	}
}

// One made on another device is told by the echo alone.
func TestAnEchoAloneAsksAboutACutList(t *testing.T) {
	s, buf, asked := settleServer(t, cutRow, func(int32) string { return wholeWithUs })
	say(t, s, openC1)
	s.m.dispatch("T1", frame{raw: []byte(ourEcho)})
	settledAfter(t, buf, 1)
	if n := asked.Load(); n != 1 {
		t.Errorf("slack was asked %d times, want 1", n)
	}
}

func TestOnlyOurReactionOnACutListIsAskedAbout(t *testing.T) {
	for _, tc := range []struct{ name, row, event string }{
		{"a whole list", wholeRow, ourEcho},
		{"somebody else's", cutRow, theirEcho},
	} {
		s, buf, asked := settleServer(t, tc.row, func(int32) string { return wholeWithUs })
		say(t, s, openC1)
		s.m.dispatch("T1", frame{raw: []byte(tc.event)})
		say(t, s, openC1)
		settledAfter(t, buf, 0)
		if n := asked.Load(); n != 0 {
			t.Errorf("%s: slack was asked %d times, want 0", tc.name, n)
		}
	}
}

// The defect itself: a page Slack made without our reaction lands after it was told. The
// answer goes out after that page's line, or the page would be drawn over it.
func TestAPageThatLandsAfterOurReactionIsSettledAfterItsLine(t *testing.T) {
	for name, open := range map[string]string{"history": openC1, "thread": threadC1, "open": wholeC1} {
		s, buf, asked := settleServer(t, cutRow, func(int32) string { return wholeWithUs })
		// nothing is known of the message yet, so telling it asks nothing.
		s.m.dispatch("T1", frame{raw: []byte(ourEcho)})
		say(t, s, open)
		if got := said(settledAfter(t, buf, 1)[0]); got != settledLine {
			t.Errorf("%s: settled = %q, want %q", name, got, settledLine)
		}
		if n := asked.Load(); n != 1 {
			t.Errorf("%s: slack was asked %d times, want 1", name, n)
		}
		order := ""
		for _, line := range events(t, buf) {
			if line["kind"] == "reply" {
				order += "page "
			} else if line["event"] == "reactions_settled" {
				order += "settled "
			}
		}
		if order != "page settled " {
			t.Errorf("%s: the lines came as %q, want %q", name, order, "page settled ")
		}
	}
}

// The kept page is put right too, or the next open would take the count back from memory.
func TestTheKeptPageIsSettled(t *testing.T) {
	s, buf, _ := settleServer(t, cutRow, func(int32) string { return wholeWithUs })
	s.m.dispatch("T1", frame{raw: []byte(ourEcho)})
	say(t, s, openC1)
	settledAfter(t, buf, 1)
	cp, ok := s.m.get("T1").pages.get("C1", pageTTL)
	if !ok {
		t.Fatal("the page was not kept")
	}
	if n := countOn(t, cp.messages); n != 3 {
		t.Errorf("kept count = %d, want 3", n)
	}
}

// Nothing is said when Slack refuses, and nothing when its answer does not show our reaction:
// that one is from before it, or is cut as well, and could take the count back by one.
func TestAnAskThatSettlesNothingSaysNothing(t *testing.T) {
	for name, answer := range map[string]string{
		"refused":       `{"ok":false,"error":"internal_error"}`,
		"dead session":  `{"ok":false,"error":"invalid_auth"}`,
		"cut as well":   `{"ok":true,"message":{"reactions":[{"name":"tada","count":900,"users":["U2","U3"]}]}}`,
		"from before":   `{"ok":true,"message":{"reactions":[{"name":"tada","count":2,"users":["U2","U3"]}]}}`,
		"without it":    `{"ok":true,"message":{"reactions":[]}}`,
		"not a message": `{"ok":true}`,
	} {
		s, buf, asked := settleServer(t, cutRow, func(int32) string { return answer })
		say(t, s, openC1)
		s.m.dispatch("T1", frame{raw: []byte(ourEcho)})
		until := time.Now().Add(5 * time.Second)
		for asked.Load() == 0 && time.Now().Before(until) {
			time.Sleep(time.Millisecond)
		}
		settledAfter(t, buf, 0)
		if n := asked.Load(); n != 1 {
			t.Errorf("%s: slack was asked %d times, want 1", name, n)
		}
		got := ""
		for _, line := range events(t, buf) {
			if line["kind"] == "event" {
				got += fmt.Sprintf("%v ", line["event"])
			}
		}
		if got != "reactions_changed " {
			t.Errorf("%s: events = %q, want %q", name, got, "reactions_changed ")
		}
	}
}

// Somebody else reacts while the ask is on its way: that answer may not have it, and the UI
// has counted it already, so it is asked for once more.
func TestAnAnswerThatCrossedAReactionIsAskedForAgain(t *testing.T) {
	var s *server
	s, buf, asked := settleServer(t, cutRow, func(n int32) string {
		if n == 1 {
			s.m.dispatch("T1", frame{raw: []byte(theirEcho)})
			return wholeWithUs
		}
		return `{"ok":true,"message":{"reactions":[{"name":"tada","count":4,"users":["U2","U3","U1","U4"]}]}}`
	})
	say(t, s, openC1)
	s.m.dispatch("T1", frame{raw: []byte(ourEcho)})
	want := "T1 C1 5.0 [map[count:4 name:tada users:[U2 U3 U1 U4]]]"
	if got := said(settledAfter(t, buf, 1)[0]); got != want {
		t.Errorf("settled = %q, want %q", got, want)
	}
	if n := asked.Load(); n != 2 {
		t.Errorf("slack was asked %d times, want 2", n)
	}
}

// Taken back: a whole list without us is the answer.
func TestAReactionTakenBackIsSettled(t *testing.T) {
	s, buf, _ := settleServer(t, cutRow, func(int32) string {
		return `{"ok":true,"message":{"reactions":[{"name":"tada","count":2,"users":["U2","U3"]}]}}`
	})
	say(t, s, openC1)
	s.m.dispatch("T1", frame{raw: []byte(strings.Replace(ourEcho, "reaction_added", "reaction_removed", 1))})
	want := "T1 C1 5.0 [map[count:2 name:tada users:[U2 U3]]]"
	if got := said(settledAfter(t, buf, 1)[0]); got != want {
		t.Errorf("settled = %q, want %q", got, want)
	}
}
