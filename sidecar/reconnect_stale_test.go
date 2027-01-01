package main

// A reconnect missed whatever was marked read while the socket was down, so the badges on
// screen are stale and the sidecar has to say so. docs/backend.md: do not pretend the gap
// did not happen. See docs/audits.md 26.

import (
	"bytes"
	"context"
	"encoding/json"
	"strings"
	"testing"
)

func TestAReconnectSaysTheCountsOnScreenAreStale(t *testing.T) {
	var buf bytes.Buffer
	w := &workspace{
		out: newConn(&buf), ctx: context.Background(), who: session{UserID: "U1", TeamID: "T1"},
		users: map[string]wireUser{}, asking: map[string]chan struct{}{}, lookups: make(chan struct{}, 8),
	}
	hello := func() {
		w.frame(frame{Type: "hello", raw: json.RawMessage(`{"type":"hello"}`)})
	}

	hello()
	if got := buf.String(); strings.Contains(got, "stale") {
		t.Fatalf("the first connection said the counts were stale:\n%s", got)
	}

	hello()
	said := buf.String()
	if !strings.Contains(said, `"event":"stale"`) || !strings.Contains(said, `"what":"sidebar"`) {
		t.Fatalf("a reconnect said nothing about the counts being stale:\n%s", said)
	}
	if n := strings.Count(said, `"event":"session"`); n != 2 {
		t.Fatalf("the session was announced %d times, wanted once per hello", n)
	}
}
