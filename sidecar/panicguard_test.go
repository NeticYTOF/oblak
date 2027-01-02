//go:build manager

package main

import (
	"bufio"
	"encoding/json"
	"strings"
	"testing"
)

// A panic in one handler must not close the client. The reply says what happened
// and the loop is still there for the next command.
func TestAPanickingCommandDoesNotKillTheSidecar(t *testing.T) {
	buf := newSafeBuf()
	s := newServer(newConn(buf))

	if ok := s.guard(command{Kind: "command", ID: 7, Cmd: "sidebar"}, func() { panic("boom") }); ok {
		t.Fatal("guard reported that a panicking command succeeded")
	}

	sc := bufio.NewScanner(strings.NewReader(buf.String()))
	if !sc.Scan() {
		t.Fatal("a panic produced no reply at all")
	}
	var reply map[string]interface{}
	if err := json.Unmarshal(sc.Bytes(), &reply); err != nil {
		t.Fatalf("the reply was not json: %q", sc.Text())
	}
	if reply["ok"] != false {
		t.Errorf("reply = %+v, want a failure", reply)
	}
	if id, _ := reply["id"].(float64); uint64(id) != 7 {
		t.Errorf("id = %v, want 7", reply["id"])
	}
	if code := codeOf(reply); code != "failed" {
		t.Errorf("code = %q, want failed", code)
	}
	if msg, _ := reply["error"].(map[string]interface{})["message"].(string); !strings.Contains(msg, "boom") {
		t.Errorf("message = %q, want the panic in it", msg)
	}

	// and the loop still answers
	if ok := s.guard(command{Kind: "command", ID: 8, Cmd: "hello"}, func() { s.handle(command{Kind: "command", ID: 8, Cmd: "hello"}) }); !ok {
		t.Error("the next command did not run")
	}
}
