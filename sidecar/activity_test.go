package main

import (
	"bufio"
	"encoding/json"
	"strconv"
	"strings"
	"testing"
)

// Activity answers from one counts request plus what this session already knows,
// so the row count does not depend on how much history exists.
func TestActivityListsUnreadsAndFollowedThreads(t *testing.T) {
	f := newFakeSlack(t)
	buf := newSafeBuf()
	m := managerWithUser(f, buf, "U1")

	got, err := m.activity("T1")
	if err != nil {
		t.Fatalf("activity: %v", err)
	}
	rows := got["channels"].([]map[string]interface{})
	if len(rows) != 2 {
		t.Fatalf("rows = %+v", rows)
	}
	// mentions sort first, so the loudest channel is the first row
	if rows[0]["channel_id"] != "C1" || rows[0]["mentions"] != 2 {
		t.Errorf("first row = %+v", rows[0])
	}
	if got["unread_channels"] != 2 || got["mentions"] != 2 || got["stale"] != false {
		t.Errorf("totals = %+v", got)
	}
	if threads := got["threads"].([]map[string]interface{}); len(threads) != 0 {
		t.Errorf("threads before following = %+v", threads)
	}

	if err := m.followThread("T1", "C1", "20.0", true); err != nil {
		t.Fatalf("follow: %v", err)
	}
	got, err = m.activity("T1")
	if err != nil {
		t.Fatalf("activity: %v", err)
	}
	threads := got["threads"].([]map[string]interface{})
	if len(threads) != 1 || threads[0]["channel_id"] != "C1" || threads[0]["root_ts"] != "20.0" {
		t.Fatalf("threads = %+v", threads)
	}
}

// Mark all read walks the unread channels and marks each at its newest message.
// The cap is reported, so a big workspace shows what was left rather than
// pretending it was all done.
func TestMarkAllReadMarksEachUnreadChannel(t *testing.T) {
	f := newFakeSlack(t)
	buf := newSafeBuf()
	m := managerWithUser(f, buf, "U1")

	got, err := m.markAllRead("T1")
	if err != nil {
		t.Fatalf("mark all read: %v", err)
	}
	marked := got["marked"].([]string)
	if len(marked) != 2 {
		t.Fatalf("marked = %+v (skipped %+v failed %+v)", marked, got["skipped"], got["failed"])
	}
	if got["candidates"] != 2 || got["cap"] != 25 {
		t.Errorf("counts = %+v", got)
	}
	// the fake answers history with ts 2.0 first, so that is what was marked
	if f.posted["marked"] != "2.0" {
		t.Errorf("marked at %q", f.posted["marked"])
	}
	if f.historyQ["limit"] != "1" {
		t.Errorf("history limit = %q, want 1", f.historyQ["limit"])
	}

	// and the cache no longer reports them, so a sidebar drawn before the next
	// counts request shows no badge for something already marked
	if left := m.get("T1").cache.unreadChannels(); len(left) != 0 {
		t.Errorf("unreads survived: %+v", left)
	}
}

// The cap is a cap: with more unread channels than it allows, the rest are
// reported as skipped instead of vanishing.
func TestMarkAllReadReportsWhatItSkipped(t *testing.T) {
	f := newFakeSlack(t)
	buf := newSafeBuf()
	m := managerWithUser(f, buf, "U1")

	var parts []string
	for i := 0; i < 30; i++ {
		parts = append(parts, `{"id":"C`+strconv.Itoa(i)+`","has_unreads":true,"last_read":"1.0"}`)
	}
	f.countsBody = `{"ok":true,"channels":[` + strings.Join(parts, ",") + `],"ims":[],"mpims":[]}`

	got, err := m.markAllRead("T1")
	if err != nil {
		t.Fatalf("mark all read: %v", err)
	}
	if len(got["marked"].([]string)) != 25 || len(got["skipped"].([]string)) != 5 {
		t.Fatalf("marked %d skipped %d", len(got["marked"].([]string)), len(got["skipped"].([]string)))
	}
}

func TestUnsnoozeEndsTheWindow(t *testing.T) {
	f := newFakeSlack(t)
	buf := newSafeBuf()
	m := managerWithUser(f, buf, "U1")

	if err := m.unsnooze("T1"); err != nil {
		t.Fatalf("unsnooze: %v", err)
	}
	if f.posted["snooze"] != "ended" {
		t.Errorf("snooze = %q", f.posted["snooze"])
	}
	evs := events(t, buf)
	if len(evs) != 1 || evs[0]["event"] != "session" {
		t.Fatalf("events = %+v", evs)
	}
}

// The three new commands are reachable over the line protocol, which is the only
// way a UI gets at them.
func TestActivityRoutesOverIPC(t *testing.T) {
	f := newFakeSlack(t)
	buf := newSafeBuf()
	c := newConn(buf)
	s := newServer(c)
	s.m.sessions["T1"] = &live{
		rec:   session{TeamID: "T1", Token: "xoxc-t", Cookie: "d=c", UserID: "U1"},
		api:   newAPI(f.srv.URL+"/api", "xoxc-t", "d=c"),
		cache: newCache(),
		pages: newPageCache(),
	}

	lines := []string{
		`{"kind":"cmd","id":1,"cmd":"activity","args":{"team_id":"T1"}}`,
		`{"kind":"cmd","id":2,"cmd":"mark_all_read","args":{"team_id":"T1"}}`,
		`{"kind":"cmd","id":3,"cmd":"unsnooze","args":{"team_id":"T1"}}`,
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
	for _, id := range []uint64{1, 2, 3} {
		if ok, _ := replies[id]["ok"].(bool); !ok {
			t.Errorf("command %d failed: %+v", id, replies[id])
		}
	}
	data := replies[1]["data"].(map[string]interface{})
	if data["unread_channels"] != float64(2) {
		t.Errorf("activity = %+v", data)
	}
}
