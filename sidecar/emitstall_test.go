//go:build manager

package main

import (
	"sync"
	"testing"
	"time"
)

// stuckWriter is what a UI that stopped reading its pipe looks like from here:
// every write blocks until the test lets it go.
type stuckWriter struct {
	mu      sync.Mutex
	release chan struct{}
	buf     []byte
}

func newStuckWriter() *stuckWriter { return &stuckWriter{release: make(chan struct{})} }

func (s *stuckWriter) Write(p []byte) (int, error) {
	<-s.release
	s.mu.Lock()
	s.buf = append(s.buf, p...)
	s.mu.Unlock()
	return len(p), nil
}

func (s *stuckWriter) letGo() { close(s.release) }

// A dropped event burns a sequence number, because a gap in seq is how the UI is
// told it missed something. Without it a dropped frame is a message that never
// arrives and never says so.
func TestADroppedFrameLeavesAGap(t *testing.T) {
	buf := newSafeBuf()
	c := newConn(buf)
	if err := c.emit("one", nil); err != nil {
		t.Fatalf("emit: %v", err)
	}
	c.noteDropped()
	c.noteDropped()
	if err := c.emit("two", nil); err != nil {
		t.Fatalf("emit: %v", err)
	}
	frames := framesOf(t, buf.String())
	if len(frames) != 2 {
		t.Fatalf("frames = %d", len(frames))
	}
	if frames[0]["seq"] != float64(1) || frames[1]["seq"] != float64(4) {
		t.Errorf("seqs = %v and %v, want 1 and 4 (two drops between them)",
			frames[0]["seq"], frames[1]["seq"])
	}
}

// With the writer stuck, queueing frames must not block and must start dropping.
// This is the socket read loop's whole protection: it hands frames over and is
// never the thing waiting on a pipe.
func TestQueueingNeverWaitsOnAStuckWriter(t *testing.T) {
	w := newStuckWriter()
	m := newManager(newConn(w))
	m.sessions["T1"] = &live{
		rec:   session{TeamID: "T1", Token: "xoxc-t", Cookie: "d=c", UserID: "U1"},
		api:   newAPI("http://127.0.0.1:1/api", "xoxc-t", "d=c"),
		cache: newCache(),
		pages: newPageCache(),
		state: "live",
	}
	msg := []byte(`{"type":"message","channel":"C1","ts":"1.0","user":"U2","text":"hi"}`)
	m.queueFrame("T1", frame{Type: "message", raw: msg})
	// let the dispatch goroutine reach its first write and stay there
	time.Sleep(50 * time.Millisecond)

	done := make(chan struct{})
	go func() {
		for i := 0; i < frameQueueMax+20; i++ {
			m.queueFrame("T1", frame{Type: "message", raw: msg})
		}
		close(done)
	}()
	select {
	case <-done:
	case <-time.After(3 * time.Second):
		t.Fatal("queueing a frame blocked on the stuck writer")
	}
	if got := m.conn.dropped.Load(); got == 0 {
		t.Error("nothing was dropped while the writer was stuck")
	}
	w.letGo()
	m.closeAll()
}
