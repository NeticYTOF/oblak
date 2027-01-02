//go:build manager

package main

import (
	"bufio"
	"encoding/json"
	"strings"
	"testing"
)

// The IPC switch is the one place a command's argument names are decided, and only
// seven commands were ever driven through it. A rename in ipc.go - team_id to team,
// ts to timestamp - breaks the UI and nothing else notices, because every other test
// calls the runtime directly. This drives the commands a conversation screen uses
// through the real loop.
func TestTheIPCSwitchWiresEveryCommandArgument(t *testing.T) {
	f := newFakeSlack(t)
	buf := newSafeBuf()
	c := newConn(buf)
	s := newServer(c)
	s.m.sessions["T1"] = &live{
		rec:   session{TeamID: "T1", Token: "xoxc-t", Cookie: "d=c", UserID: "U1"},
		api:   newAPI(f.srv.URL+"/api", "xoxc-t", "d=c"),
		cache: newCache(),
		pages: newPageCache(),
		state: "live",
	}

	lines := []string{
		`{"kind":"cmd","id":1,"cmd":"conversation_open","args":{"team_id":"T1","channel_id":"C1"}}`,
		`{"kind":"cmd","id":2,"cmd":"activity","args":{"team_id":"T1"}}`,
		`{"kind":"cmd","id":3,"cmd":"mark_read","args":{"team_id":"T1","channel_id":"C1","ts":"9.9"}}`,
		`{"kind":"cmd","id":4,"cmd":"react","args":{"team_id":"T1","channel_id":"C1","ts":"9.9","emoji":"thumbsup"}}`,
		`{"kind":"cmd","id":5,"cmd":"drafts","args":{"team_id":"T1"}}`,
		`{"kind":"cmd","id":6,"cmd":"edit","args":{"team_id":"T1","channel_id":"C1","ts":"9.9","text":"fixed"}}`,
		`{"kind":"cmd","id":7,"cmd":"mark_read","args":{"team_id":"T1","channel_id":"C1"}}`,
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

	ok := func(id uint64) map[string]interface{} {
		t.Helper()
		r, found := replies[id]
		if !found {
			t.Fatalf("no reply to %d", id)
		}
		if r["ok"] != true {
			t.Fatalf("command %d failed: %+v", id, r)
		}
		data, _ := r["data"].(map[string]interface{})
		return data
	}

	if data := ok(1); data["channel"] == nil || data["messages"] == nil {
		t.Errorf("conversation_open = %+v", data)
	}
	if data := ok(2); data["channels"] == nil || data["threads"] == nil {
		t.Errorf("activity = %+v", data)
	}
	if data := ok(3); data["accepted"] != true {
		t.Errorf("mark_read = %+v", data)
	}
	if data := ok(4); data["accepted"] != true {
		t.Errorf("react = %+v", data)
	}
	if data := ok(5); data["available"] == nil {
		t.Errorf("drafts = %+v", data)
	}
	if data := ok(6); data["accepted"] != true {
		t.Errorf("edit = %+v", data)
	}
	// A mark with no ts is the caller mistake entry 69 fixed, seen through the
	// switch: it must come back as bad_args, not as a Slack error.
	if r := replies[7]; r["ok"] != false {
		t.Errorf("mark_read with no ts = %+v", r)
	} else if e, _ := r["error"].(map[string]interface{}); e["code"] != "bad_args" {
		t.Errorf("mark_read with no ts code = %v, want bad_args", e["code"])
	}
}
