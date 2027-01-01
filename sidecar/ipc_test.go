package main

// The line protocol from the sidecar's end: one line out for one line in, a
// frame over the limit refused rather than truncated, and a line that is not
// JSON answered once and survived.

import (
	"bytes"
	"context"
	"encoding/json"
	"errors"
	"strings"
	"testing"
)

// lines splits what the sidecar wrote into the lines it wrote.
func lines(t *testing.T, raw string) []string {
	t.Helper()
	out := strings.Split(strings.TrimSuffix(raw, "\n"), "\n")
	if len(out) == 1 && out[0] == "" {
		return nil
	}
	return out
}

// TestTheLimitsAreTheOnesTheseTestsAreWrittenAgainst pins the numbers the boundary tests are
// written against. Without it, a test that compares against maxLineBytes, protocolVersion or
// queueDepth passes whatever those constants become: it would be checking that a number equals
// itself. These three are promises, not preferences - the UI is written against protocol 1, and
// the sizes are the ones the design note names.
func TestTheLimitsAreTheOnesTheseTestsAreWrittenAgainst(t *testing.T) {
	if maxLineBytes != 8*1024*1024 {
		t.Errorf("maxLineBytes is %d; the frame tests are written against 8 MiB", maxLineBytes)
	}
	if protocolVersion != 1 {
		t.Errorf("protocolVersion is %d; the UI is written against 1", protocolVersion)
	}
	if queueDepth != 1024 {
		t.Errorf("queueDepth is %d; the drop test is written against 1024", queueDepth)
	}
}

func TestAFrameOverTheLimitIsRefusedAndNothingIsWritten(t *testing.T) {
	var buf bytes.Buffer
	c := newConn(&buf)

	if err := c.put(make([]byte, maxLineBytes+1)); err == nil {
		t.Fatal("a frame over the limit was written")
	}
	if buf.Len() != 0 {
		t.Fatalf("%d bytes went out anyway", buf.Len())
	}
}

func TestAFrameAtTheLimitGoesWithItsNewline(t *testing.T) {
	var buf bytes.Buffer
	c := newConn(&buf)

	if err := c.put(make([]byte, maxLineBytes)); err != nil {
		t.Fatalf("a frame exactly at the limit was refused: %v", err)
	}
	if buf.Len() != maxLineBytes+1 {
		t.Fatalf("%d bytes went out, wanted %d", buf.Len(), maxLineBytes+1)
	}
	if got := buf.Bytes()[maxLineBytes]; got != '\n' {
		t.Fatalf("the frame does not end in a newline: %q", got)
	}
}

func TestAReplyCarriesItsIdAndItsData(t *testing.T) {
	var buf bytes.Buffer
	c := newConn(&buf)

	if err := c.reply(7, obj{"protocol": protocolVersion}); err != nil {
		t.Fatalf("reply: %v", err)
	}
	got := lines(t, buf.String())
	if len(got) != 1 {
		t.Fatalf("wrote %d lines, wanted 1", len(got))
	}
	var r struct {
		Kind string                 `json:"kind"`
		ID   uint64                 `json:"id"`
		OK   bool                   `json:"ok"`
		Data map[string]interface{} `json:"data"`
	}
	if err := json.Unmarshal([]byte(got[0]), &r); err != nil {
		t.Fatalf("the reply is not JSON: %v\n%s", err, got[0])
	}
	if r.Kind != "reply" || r.ID != 7 || !r.OK {
		t.Fatalf("reply = %+v", r)
	}
	if r.Data["protocol"] != float64(protocolVersion) {
		t.Fatalf("data = %v", r.Data)
	}
}

func TestAFailureCarriesItsCodeAndNotAnOk(t *testing.T) {
	var buf bytes.Buffer
	c := newConn(&buf)

	if err := c.fail(9, "no_session", "there is no workspace open"); err != nil {
		t.Fatalf("fail: %v", err)
	}
	var r struct {
		Kind  string `json:"kind"`
		ID    uint64 `json:"id"`
		OK    bool   `json:"ok"`
		Error struct {
			Code    string `json:"code"`
			Message string `json:"message"`
		} `json:"error"`
	}
	if err := json.Unmarshal([]byte(lines(t, buf.String())[0]), &r); err != nil {
		t.Fatalf("the failure is not JSON: %v", err)
	}
	if r.Kind != "reply" || r.ID != 9 || r.OK {
		t.Fatalf("failure = %+v", r)
	}
	if r.Error.Code != "no_session" || r.Error.Message != "there is no workspace open" {
		t.Fatalf("error = %+v", r.Error)
	}
}

func TestEventsAreNumberedFromOneInTheOrderTheyAreSaid(t *testing.T) {
	var buf bytes.Buffer
	c := newConn(&buf)

	if err := c.emit("first", obj{"a": 1}); err != nil {
		t.Fatalf("emit: %v", err)
	}
	if err := c.emit("second", obj{"b": 2}); err != nil {
		t.Fatalf("emit: %v", err)
	}
	got := lines(t, buf.String())
	if len(got) != 2 {
		t.Fatalf("wrote %d lines, wanted 2", len(got))
	}
	for i, want := range []struct {
		seq  float64
		name string
	}{{1, "first"}, {2, "second"}} {
		var e struct {
			Kind  string  `json:"kind"`
			Seq   float64 `json:"seq"`
			Event string  `json:"event"`
		}
		if err := json.Unmarshal([]byte(got[i]), &e); err != nil {
			t.Fatalf("line %d is not JSON: %v", i, err)
		}
		if e.Kind != "event" || e.Seq != want.seq || e.Event != want.name {
			t.Fatalf("line %d = %+v, wanted seq %v %q", i, e, want.seq, want.name)
		}
	}
}

func TestAnEventIsNotSaidAfterItsContextEnds(t *testing.T) {
	var buf bytes.Buffer
	c := newConn(&buf)
	done, cancel := context.WithCancel(context.Background())
	cancel()

	if err := c.emitWhile(done, "late", obj{}); err == nil {
		t.Fatal("an event was said after its context ended")
	}
	if buf.Len() != 0 {
		t.Fatalf("%d bytes went out after the context ended", buf.Len())
	}
	if c.seq != 0 {
		t.Fatalf("a number was spent on an event that was not said: %d", c.seq)
	}
}

func serveFor(t *testing.T, in string) []string {
	t.Helper()
	var buf bytes.Buffer
	c := newConn(&buf)
	k := newClient(c)
	k.load = func() []session { return nil } // never his own sessions
	if err := serve(strings.NewReader(in), c, k); err != nil {
		t.Fatalf("serve: %v", err)
	}
	return lines(t, buf.String())
}

func TestServeAnswersHelloOnce(t *testing.T) {
	got := serveFor(t, `{"kind":"cmd","id":7,"cmd":"hello"}`+"\n")
	if len(got) != 1 {
		t.Fatalf("wrote %d lines for one command, wanted 1: %q", len(got), got)
	}
	var r struct {
		Kind string                 `json:"kind"`
		ID   uint64                 `json:"id"`
		OK   bool                   `json:"ok"`
		Data map[string]interface{} `json:"data"`
	}
	if err := json.Unmarshal([]byte(got[0]), &r); err != nil {
		t.Fatalf("the reply is not JSON: %v", err)
	}
	if r.Kind != "reply" || r.ID != 7 || !r.OK {
		t.Fatalf("reply = %+v", r)
	}
	if r.Data["protocol"] != float64(protocolVersion) {
		t.Fatalf("data = %v", r.Data)
	}
	if r.Data["sidecar"] != version {
		t.Fatalf("sidecar version = %v, wanted %q", r.Data["sidecar"], version)
	}
}

func TestServeSaysOneThingAboutALineThatIsNotJSONAndCarriesOn(t *testing.T) {
	got := serveFor(t, "this is not json\n"+`{"kind":"cmd","id":7,"cmd":"hello"}`+"\n")
	if len(got) != 2 {
		t.Fatalf("wrote %d lines, wanted the complaint and the answer: %q", len(got), got)
	}
	var e struct {
		Kind  string `json:"kind"`
		Event string `json:"event"`
		Data  struct {
			Code string `json:"code"`
		} `json:"data"`
	}
	if err := json.Unmarshal([]byte(got[0]), &e); err != nil {
		t.Fatalf("the complaint is not JSON: %v", err)
	}
	if e.Kind != "event" || e.Event != "error" || e.Data.Code != "bad_json" {
		t.Fatalf("complaint = %+v", e)
	}
	var r struct {
		Kind string `json:"kind"`
		ID   uint64 `json:"id"`
		OK   bool   `json:"ok"`
	}
	if err := json.Unmarshal([]byte(got[1]), &r); err != nil {
		t.Fatalf("the answer is not JSON: %v", err)
	}
	if r.Kind != "reply" || r.ID != 7 || !r.OK {
		t.Fatalf("the reader did not carry on after a bad line: %+v", r)
	}
}

func TestACommandThatNeedsASessionSaysThereIsNone(t *testing.T) {
	got := serveFor(t, `{"kind":"cmd","id":9,"cmd":"history","args":{"channel_id":"C01"}}`+"\n")
	if len(got) != 1 {
		t.Fatalf("wrote %d lines, wanted 1: %q", len(got), got)
	}
	var r struct {
		Kind  string `json:"kind"`
		ID    uint64 `json:"id"`
		OK    bool   `json:"ok"`
		Error struct {
			Code string `json:"code"`
		} `json:"error"`
	}
	if err := json.Unmarshal([]byte(got[0]), &r); err != nil {
		t.Fatalf("the reply is not JSON: %v", err)
	}
	if r.OK || r.ID != 9 || r.Error.Code != "no_session" {
		t.Fatalf("reply = %+v", r)
	}
}

func TestAnEmptyLineIsNotACommand(t *testing.T) {
	if got := serveFor(t, "\n\n"); len(got) != 0 {
		t.Fatalf("an empty line was answered: %q", got)
	}
}

func aFailure(t *testing.T, err error) (code string, retry float64, fatal bool) {
	t.Helper()
	var buf bytes.Buffer
	c := newConn(&buf)
	if err := c.failWith(11, err); err != nil {
		t.Fatalf("failWith: %v", err)
	}
	var r struct {
		ID    uint64 `json:"id"`
		OK    bool   `json:"ok"`
		Error struct {
			Code       string  `json:"code"`
			RetryAfter float64 `json:"retry_after"`
			Fatal      bool    `json:"fatal"`
		} `json:"error"`
	}
	got := lines(t, buf.String())
	if len(got) != 1 {
		t.Fatalf("%d lines, wanted 1", len(got))
	}
	if err := json.Unmarshal([]byte(got[0]), &r); err != nil {
		t.Fatalf("the failure is not JSON: %v", err)
	}
	if r.OK || r.ID != 11 {
		t.Fatalf("failure = %+v", r)
	}
	return r.Error.Code, r.Error.RetryAfter, r.Error.Fatal
}

func TestARateLimitBecomesRetryAfter(t *testing.T) {
	code, retry, fatal := aFailure(t, &rateLimit{7})

	if code != "ratelimited" || retry != 7 || fatal {
		t.Fatalf("code %q, retry %v, fatal %v", code, retry, fatal)
	}
}

func TestADeadSessionIsFatal(t *testing.T) {
	for _, err := range []error{errSessionDead, errNotAJSON} {
		code, _, fatal := aFailure(t, err)
		if code != "session_expired" || !fatal {
			t.Errorf("%v became %q, fatal %v", err, code, fatal)
		}
	}
}

func TestSlacksOwnCodeIsCarriedThrough(t *testing.T) {
	code, _, fatal := aFailure(t, &apiError{Code: "channel_not_found"})

	if code != "channel_not_found" || fatal {
		t.Fatalf("code %q, fatal %v", code, fatal)
	}
}

func TestAnythingElseIsJustFailed(t *testing.T) {
	code, _, fatal := aFailure(t, errors.New("something went wrong"))

	if code != "failed" || fatal {
		t.Fatalf("code %q, fatal %v", code, fatal)
	}
}
