package main

import (
	"encoding/json"
	"strings"
	"testing"
)

// framesOf decodes what the sidecar wrote, one frame per line.
func framesOf(t *testing.T, s string) []map[string]interface{} {
	t.Helper()
	out := []map[string]interface{}{}
	for _, line := range strings.Split(strings.TrimSpace(s), "\n") {
		if line == "" {
			continue
		}
		var f map[string]interface{}
		if err := json.Unmarshal([]byte(line), &f); err != nil {
			t.Fatalf("frame is not json: %v (%q)", err, line)
		}
		out = append(out, f)
	}
	return out
}

func eventCode(f map[string]interface{}) string {
	if f["kind"] != "event" || f["event"] != "error" {
		return ""
	}
	data, _ := f["data"].(map[string]interface{})
	code, _ := data["code"].(string)
	return code
}

// One line past the limit used to stop the scanner, and a stopped scanner is the
// process exiting with every workspace on it. The line is refused and the next
// command is still answered.
func TestAnOversizedLineDoesNotEndTheLoop(t *testing.T) {
	buf := newSafeBuf()
	c := newConn(buf)
	input := strings.Repeat("x", maxLineBytes+10) + "\n" + `{"kind":"cmd","id":7,"cmd":"hello"}` + "\n"
	if err := serve(strings.NewReader(input), c); err != nil {
		t.Fatalf("serve returned %v, want nil", err)
	}
	sawTooLong, sawReply := false, false
	for _, f := range framesOf(t, buf.String()) {
		if eventCode(f) == "line_too_long" {
			sawTooLong = true
		}
		if f["kind"] == "reply" && f["id"] == float64(7) && f["ok"] == true {
			sawReply = true
		}
	}
	if !sawTooLong {
		t.Errorf("no line_too_long frame: %s", buf.String()[:200])
	}
	if !sawReply {
		t.Errorf("the command after the oversized line went unanswered: %s", buf.String()[:200])
	}
}

// The UI writes on Windows, so a line can arrive with a carriage return. The
// scanner this replaced dropped it; the reader must keep doing that or every
// frame fails to parse.
func TestACarriageReturnLineStillParses(t *testing.T) {
	buf := newSafeBuf()
	c := newConn(buf)
	if err := serve(strings.NewReader("{\"kind\":\"cmd\",\"id\":1,\"cmd\":\"hello\"}\r\n"), c); err != nil {
		t.Fatalf("serve: %v", err)
	}
	for _, f := range framesOf(t, buf.String()) {
		if f["kind"] == "reply" && f["id"] == float64(1) && f["ok"] == true {
			return
		}
	}
	t.Fatalf("no reply to a carriage-return frame: %s", buf.String())
}

// The last frame before the pipe closes has no newline after it, and it is a real
// command.
func TestTheLastLineWithoutANewlineIsRead(t *testing.T) {
	buf := newSafeBuf()
	c := newConn(buf)
	if err := serve(strings.NewReader(`{"kind":"cmd","id":2,"cmd":"hello"}`), c); err != nil {
		t.Fatalf("serve: %v", err)
	}
	for _, f := range framesOf(t, buf.String()) {
		if f["kind"] == "reply" && f["id"] == float64(2) && f["ok"] == true {
			return
		}
	}
	t.Fatalf("no reply to a final line without a newline: %s", buf.String())
}
