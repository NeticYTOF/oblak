package main

import (
	"net/http"
	"testing"
	"time"
)

// A hint Slack's answer already knows about goes when the answer arrives.
func TestAnAnswerClearsAHintItKnowsAbout(t *testing.T) {
	n := newNotifier()
	n.bump("C1", "1.0", false)
	n.beginCounts()
	n.endCounts()

	rows, total, _ := n.hintRows()
	if len(rows) != 0 || total != 0 {
		t.Fatalf("hints = %+v total = %d", rows, total)
	}
}

// A message counted while the counts request was in flight is newer than the
// answer, so the answer must not clear it.
func TestAHintSurvivesTheCountsItBeat(t *testing.T) {
	n := newNotifier()
	n.bump("C1", "1.0", false) // counted before the request
	n.beginCounts()
	n.bump("C1", "2.0", true) // arrived while the request was in flight
	n.endCounts()

	rows, total, anyMention := n.hintRows()
	if len(rows) != 1 || total != 1 || !anyMention {
		t.Fatalf("hints = %+v total = %d mention = %v", rows, total, anyMention)
	}
	if rows[0]["channel_id"] != "C1" {
		t.Errorf("row = %+v", rows[0])
	}
}

// A failed counts request leaves the hints exactly as they were: nothing arrived
// to replace them.
func TestAFailedCountsKeepsTheHints(t *testing.T) {
	n := newNotifier()
	n.bump("C1", "1.0", false)
	n.beginCounts()
	n.abortCounts()

	rows, total, _ := n.hintRows()
	if len(rows) != 1 || total != 1 {
		t.Fatalf("hints = %+v total = %d", rows, total)
	}
}

// Two requests can be out at once - the Activity screen and a reconnect - and
// the first answer back must not close the other's window or apply its own.
func TestOverlappingCountsRequestsNest(t *testing.T) {
	n := newNotifier()
	n.beginCounts()
	n.bump("C1", "1.0", false)
	n.beginCounts() // second request starts; the first is still out
	n.bump("C1", "2.0", false)
	n.endCounts() // first answer: the message from before the second request stays

	if _, total, _ := n.hintRows(); total != 2 {
		t.Fatalf("after the first answer total = %d, want 2", total)
	}
	n.endCounts() // second answer settles it
	if rows, total, _ := n.hintRows(); len(rows) != 1 || total != 2 {
		t.Fatalf("after the second answer hints = %+v total = %d", rows, total)
	}
}

// And the whole path: a message that lands during activity's counts request is
// still counted when the view comes back. This is the one that failed before
// the notifier was created up front: the request had no notifier to mark, so the
// answer cleared a hint it had never been told about.
func TestActivityKeepsAMessageThatLandedMidRequest(t *testing.T) {
	started := make(chan struct{})
	release := make(chan struct{})
	srv := muxServer(t, func(mux *http.ServeMux) {
		mux.HandleFunc("/api/client.counts", func(w http.ResponseWriter, r *http.Request) {
			close(started)
			<-release
			w.Header().Set("Content-Type", "application/json")
			_, _ = w.Write([]byte(`{"ok":true,"channels":[],"ims":[],"mpims":[]}`))
		})
	})
	m := managerWithURL(t, srv.URL, "U1")

	go func() {
		<-started
		dispatchMsg(m, "C1", "5.0", "U2", "are you there", "")
		// dispatch hands the frame to the read loop, so wait until the notifier
		// has counted it. The request is still blocked here, so the bump is
		// inside its window by construction.
		for i := 0; i < 400; i++ {
			if _, total, _ := m.get("T1").note.hintRows(); total > 0 {
				break
			}
			time.Sleep(5 * time.Millisecond)
		}
		close(release)
	}()

	if _, err := m.activity("T1"); err != nil {
		t.Fatalf("activity: %v", err)
	}
	rows, total, _ := m.get("T1").note.hintRows()
	if len(rows) != 1 || total != 1 {
		t.Errorf("the message that landed during the request was cleared: %+v total %d", rows, total)
	}
}
