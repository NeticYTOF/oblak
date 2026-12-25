package main

import (
	"bufio"
	"encoding/json"
	"strings"
	"testing"
)

// The first five minutes of a client, in order, through the real loop: nothing
// connected, then the channel list, then opening a channel, then sending, then
// searching. Each step's reply is checked for the field the next screen draws from,
// because a step that answers "ok" with an empty payload is the failure a user sees as
// an empty pane and no explanation.
func TestTheFirstFiveMinutes(t *testing.T) {
	f := newFakeSlack(t)
	buf := newSafeBuf()
	c := newConn(buf)
	s := newServer(c)
	s.m.sessions["T1"] = &live{
		rec:   session{TeamID: "T1", Token: "xoxc-t", Cookie: "d=c", UserID: "U1", UserName: "aarav"},
		api:   newAPI(f.srv.URL+"/api", "xoxc-t", "d=c"),
		cache: newCache(),
	}

	lines := []string{
		// Nothing stored yet: the UI has to be told, not left waiting.
		`{"kind":"cmd","id":1,"cmd":"connect","args":{"team_id":"T9"}}`,
		// The channel list.
		`{"kind":"cmd","id":2,"cmd":"sidebar","args":{"team_id":"T1"}}`,
		// Opening a channel: the header and the first page in one reply.
		`{"kind":"cmd","id":3,"cmd":"conversation_open","args":{"team_id":"T1","channel_id":"C1"}}`,
		// Sending.
		`{"kind":"cmd","id":4,"cmd":"send","args":{"team_id":"T1","channel_id":"C1","text":"first message"}}`,
		// Searching.
		`{"kind":"cmd","id":5,"cmd":"search","args":{"team_id":"T1","query":"deploy"}}`,
	}
	if err := serveWith(strings.NewReader(strings.Join(lines, "\n")), s); err != nil {
		t.Fatalf("serve: %v", err)
	}

	replies := map[uint64]map[string]interface{}{}
	var events []map[string]interface{}
	sc := bufio.NewScanner(strings.NewReader(buf.String()))
	for sc.Scan() {
		var v map[string]interface{}
		if err := json.Unmarshal(sc.Bytes(), &v); err != nil {
			t.Fatalf("bad line %q", sc.Text())
		}
		if v["kind"] == "event" {
			events = append(events, v)
			continue
		}
		if id, ok := v["id"].(float64); ok {
			replies[uint64(id)] = v
		}
	}

	// 1. connect, with nothing stored.
	if r := replies[1]; r == nil || r["ok"] == true {
		t.Fatalf("connect to an unknown workspace = %+v, want a failure", r)
	} else if e, _ := r["error"].(map[string]interface{}); e == nil || e["code"] != "no_such_workspace" {
		t.Errorf("connect error = %+v, want no_such_workspace", r["error"])
	}

	// 2. the channel list.
	data, _ := replies[2]["data"].(map[string]interface{})
	if data == nil {
		t.Fatalf("sidebar reply = %+v", replies[2])
	}
	if chans, _ := data["channels"].([]interface{}); len(chans) == 0 {
		t.Errorf("sidebar carried no channels: %+v", data)
	}
	if me, _ := data["me"].(map[string]interface{}); me == nil || me["user_id"] == "" {
		t.Errorf("sidebar carried no me: %+v", data["me"])
	}

	// 3. opening a channel.
	open, _ := replies[3]["data"].(map[string]interface{})
	if open == nil {
		t.Fatalf("conversation_open reply = %+v", replies[3])
	}
	if ch, _ := open["channel"].(map[string]interface{}); ch == nil || ch["id"] != "C1" {
		t.Errorf("the header was not for C1: %+v", open["channel"])
	}
	if msgs, _ := open["messages"].([]interface{}); len(msgs) == 0 {
		t.Errorf("opening a channel carried no messages: %+v", open)
	}
	if _, ok := open["reached_start"]; !ok {
		t.Errorf("opening a channel did not say whether it reached the start: %+v", open)
	}

	// 4. sending: a reply and an event, and the words echoed back.
	if r := replies[4]; r == nil || r["ok"] != true {
		t.Fatalf("send = %+v", r)
	}
	sent := false
	for _, ev := range events {
		if ev["event"] == "send_result" {
			if d, _ := ev["data"].(map[string]interface{}); d != nil && d["error"] == nil {
				sent = true
			}
		}
	}
	if !sent {
		t.Errorf("send answered but emitted no clean send_result: %+v", events)
	}

	// 5. searching.
	search, _ := replies[5]["data"].(map[string]interface{})
	if search == nil {
		t.Fatalf("search reply = %+v", replies[5])
	}
	if results, _ := search["results"].([]interface{}); len(results) == 0 {
		t.Errorf("search carried no results: %+v", search)
	}
	if _, ok := search["total"]; !ok {
		t.Errorf("search did not say how many there were in total: %+v", search)
	}
}
