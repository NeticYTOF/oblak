//go:build manager

package main

import (
	"bufio"
	"encoding/json"
	"strings"
	"testing"
)

// TestServeEndToEnd drives the real command loop against a fake Slack: ipc
// routing, runtime, HTTP and events in one path. This is the test that would
// have caught a wiring mistake between the UI's commands and Slack.
func TestServeEndToEnd(t *testing.T) {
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
		`{"kind":"cmd","id":1,"cmd":"hello"}`,
		`{"kind":"cmd","id":2,"cmd":"sidebar","args":{"team_id":"T1"}}`,
		`{"kind":"cmd","id":3,"cmd":"history","args":{"team_id":"T1","channel_id":"C1","limit":50}}`,
		`{"kind":"cmd","id":4,"cmd":"send","args":{"team_id":"T1","channel_id":"C1","text":"hello"}}`,
		`{"kind":"cmd","id":5,"cmd":"thread","args":{"team_id":"T1","channel_id":"C1","root_ts":"1.0"}}`,
		`{"kind":"cmd","id":6,"cmd":"search","args":{"team_id":"T1","query":"deploy"}}`,
		`{"kind":"cmd","id":7,"cmd":"nope"}`,
	}
	if err := serveWith(strings.NewReader(strings.Join(lines, "\n")), s); err != nil {
		t.Fatalf("serve: %v", err)
	}

	replies := map[uint64]map[string]interface{}{}
	evs := 0
	sc := bufio.NewScanner(strings.NewReader(buf.String()))
	for sc.Scan() {
		var v map[string]interface{}
		if err := json.Unmarshal(sc.Bytes(), &v); err != nil {
			t.Fatalf("bad line %q", sc.Text())
		}
		if v["kind"] == "event" {
			evs++
			continue
		}
		if id, ok := v["id"].(float64); ok {
			replies[uint64(id)] = v
		}
	}

	if evs == 0 {
		t.Fatal("no events emitted")
	}
	if !replies[1]["ok"].(bool) {
		t.Errorf("hello failed: %+v", replies[1])
	}
	if data, ok := replies[2]["data"].(map[string]interface{}); !ok || data["sections"] == nil {
		t.Errorf("sidebar reply = %+v", replies[2])
	}
	if data, ok := replies[3]["data"].(map[string]interface{}); !ok || data["messages"] == nil {
		t.Errorf("history reply = %+v", replies[3])
	}
	if data, ok := replies[4]["data"].(map[string]interface{}); !ok || data["ts"] != "9.9" {
		t.Errorf("send reply = %+v", replies[4])
	}
	if data, ok := replies[5]["data"].(map[string]interface{}); !ok || data["replies"] == nil {
		t.Errorf("thread reply = %+v", replies[5])
	}
	if data, ok := replies[6]["data"].(map[string]interface{}); !ok || data["results"] == nil {
		t.Errorf("search reply = %+v", replies[6])
	}
	if replies[7]["ok"].(bool) {
		t.Errorf("unknown command should fail: %+v", replies[7])
	}
}
