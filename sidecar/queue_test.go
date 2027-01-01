package main

// The tests for the event queue, written before the queue and not run.
//
// These are the test half of docs/design-queue-and-session.md 4.2. They do not
// compile against this tree yet: they name `queue`, `newQueue`, `queueDepth` and
// `workspace.q`, which the patch adds.
//
// Each one is named after the invariant it holds.

import (
	"bytes"
	"context"
	"encoding/json"
	"strings"
	"sync"
	"testing"
	"time"
)

// aWriterThatBlocks is a client that has stopped reading: every write waits for
// release. It is what a long paint or a paused process looks like from the sidecar.
type aWriterThatBlocks struct {
	release chan struct{}
	mu      sync.Mutex
	written bytes.Buffer
}

func (b *aWriterThatBlocks) Write(p []byte) (int, error) {
	<-b.release
	b.mu.Lock()
	defer b.mu.Unlock()
	return b.written.Write(p)
}

// said records what a sink was asked to say.
type aSink struct {
	mu   sync.Mutex
	name []string
	n    []int
}

func (s *aSink) sink(_ context.Context, name string, data interface{}) error {
	n := -1
	if m, ok := data.(obj); ok {
		if v, ok := m["n"].(int); ok {
			n = v
		}
	}
	s.mu.Lock()
	defer s.mu.Unlock()
	s.name = append(s.name, name)
	s.n = append(s.n, n)
	return nil
}

func (s *aSink) count() int {
	s.mu.Lock()
	defer s.mu.Unlock()
	return len(s.name)
}

func TestTheReaderNeverWaitsOnAWrite(t *testing.T) {
	blocked := &aWriterThatBlocks{release: make(chan struct{})}
	q := newQueue(func(_ context.Context, name string, data interface{}) error {
		_, err := blocked.Write([]byte(name))
		return err
	})
	ctx, cancel := context.WithCancel(context.Background())
	defer cancel()
	go q.run(ctx)

	// one push to put the writer on the blocked write, then the rest must not care
	q.push("message_new", obj{"n": 0})
	time.Sleep(20 * time.Millisecond)

	pushed := make(chan struct{})
	go func() {
		for i := 1; i < 2000; i++ {
			q.push("message_new", obj{"n": i})
		}
		close(pushed)
	}()
	select {
	case <-pushed:
	case <-time.After(2 * time.Second):
		t.Fatal("the reader waited on a write: 2000 pushes did not return while the client was not reading")
	}
	close(blocked.release)
}

func TestADroppedEventIsCountedAndSaidOnce(t *testing.T) {
	s := &aSink{}
	q := newQueue(s.sink)

	// nothing is draining, so the queue fills and starts dropping the oldest
	for i := 0; i < queueDepth+3; i++ {
		q.push("message_new", obj{"n": i})
	}

	ctx, cancel := context.WithCancel(context.Background())
	defer cancel()
	go q.run(ctx)

	deadline := time.Now().Add(2 * time.Second)
	for time.Now().Before(deadline) && s.count() < queueDepth+1 {
		time.Sleep(10 * time.Millisecond)
	}

	s.mu.Lock()
	defer s.mu.Unlock()
	if len(s.name) != queueDepth+1 {
		t.Fatalf("said %d things, wanted the %d that fitted plus one word about the rest", len(s.name), queueDepth)
	}
	if s.name[len(s.name)-1] != "error" {
		t.Errorf("the last thing said was %q, wanted one error naming the drops", s.name[len(s.name)-1])
	}
	if got := s.n[0]; got != 3 {
		t.Errorf("the oldest kept event is n=%d, wanted 3: the three oldest were the ones dropped", got)
	}
	if got := s.n[queueDepth-1]; got != queueDepth+2 {
		t.Errorf("the newest event is n=%d, wanted %d", got, queueDepth+2)
	}
}

func TestAReplyNeverOvertakesTheEventItFollows(t *testing.T) {
	srv, _ := aSlackThatAnswers(t, map[string]string{
		"chat.update": `{"ok":true,"channel":"C1","ts":"1700000000.000100","text":"the new words"}`,
	})
	var buf bytes.Buffer
	out := newConn(&buf)
	k := newClient(out)
	w := aWorkspaceFor(srv.URL)
	w.out = out
	w.who = session{UserID: "U01"}
	// no writer goroutine: only the flush in handle can write, so the order is the
	// order under test and not a race with a tick.
	w.q = newQueue(func(_ context.Context, name string, data interface{}) error {
		return out.emitWhile(w.ctx, name, data)
	})
	k.open = w

	raw, err := json.Marshal(map[string]string{"channel_id": "C1", "ts": "1700000000.000100", "text": "the new words"})
	if err != nil {
		t.Fatalf("args: %v", err)
	}
	k.handle(command{ID: 7, Cmd: "edit", Args: raw})

	lines := strings.Split(strings.TrimSpace(buf.String()), "\n")
	if len(lines) != 2 {
		t.Fatalf("wrote %d lines, wanted the event and the reply:\n%s", len(lines), buf.String())
	}
	if !strings.Contains(lines[0], `"event":"message_changed"`) {
		t.Errorf("the first line is %q, wanted the message_changed event", lines[0])
	}
	if !strings.Contains(lines[1], `"kind":"reply"`) || !strings.Contains(lines[1], `"id":7`) {
		t.Errorf("the second line is %q, wanted the reply to command 7", lines[1])
	}
}

func TestAPendingReconnectingIsNeverDrawnAfterLive(t *testing.T) {
	var mu sync.Mutex
	var states []string
	q := newQueue(func(_ context.Context, name string, data interface{}) error {
		if name != "session" {
			t.Errorf("said %q, wanted only session events", name)
			return nil
		}
		m, _ := data.(obj)
		state, _ := m["state"].(string)
		mu.Lock()
		defer mu.Unlock()
		states = append(states, state)
		return nil
	})
	// a reconnect that has already been overtaken before the client could be told
	q.push("session", obj{"state": "reconnecting"})
	q.push("session", obj{"state": "live"})

	ctx, cancel := context.WithCancel(context.Background())
	defer cancel()
	go q.run(ctx)

	deadline := time.Now().Add(2 * time.Second)
	for time.Now().Before(deadline) {
		mu.Lock()
		got := len(states)
		mu.Unlock()
		if got > 0 {
			break
		}
		time.Sleep(10 * time.Millisecond)
	}
	time.Sleep(50 * time.Millisecond)

	mu.Lock()
	defer mu.Unlock()
	if len(states) != 1 || states[0] != "live" {
		t.Fatalf("said %v, wanted live once: a reconnecting the client never saw is not worth drawing", states)
	}
}

// A page of messages names dozens of people, and the same person arrives more than once.
// Without merging by id they push message events out of a full queue, so the newest record
// of each person is the only one kept.
func TestTheNewestRecordOfAPersonIsTheOnlyOneKept(t *testing.T) {
	var mu sync.Mutex
	var spoken []string
	q := newQueue(func(_ context.Context, name string, data interface{}) error {
		m, _ := data.(obj)
		u, _ := m["user"].(wireUser)
		mu.Lock()
		defer mu.Unlock()
		spoken = append(spoken, name+" "+u.ID+" "+u.DisplayName)
		return nil
	})
	q.push("user_upsert", obj{"user": wireUser{ID: "U1", DisplayName: "first"}})
	q.push("user_upsert", obj{"user": wireUser{ID: "U1", DisplayName: "newest"}})
	q.push("user_upsert", obj{"user": wireUser{ID: "U2", DisplayName: "other"}})

	ctx, cancel := context.WithCancel(context.Background())
	defer cancel()
	go q.run(ctx)

	deadline := time.Now().Add(2 * time.Second)
	for time.Now().Before(deadline) {
		mu.Lock()
		n := len(spoken)
		mu.Unlock()
		if n >= 2 {
			break
		}
		time.Sleep(10 * time.Millisecond)
	}
	time.Sleep(50 * time.Millisecond) // a third would have arrived by now

	mu.Lock()
	defer mu.Unlock()
	if len(spoken) != 2 {
		t.Fatalf("said %v, wanted two people", spoken)
	}
	if spoken[0] != "user_upsert U1 newest" {
		t.Errorf("the first thing said was %q, wanted the newest record of U1", spoken[0])
	}
	if spoken[1] != "user_upsert U2 other" {
		t.Errorf("the second thing said was %q, wanted U2", spoken[1])
	}
}
