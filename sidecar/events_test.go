package main

import (
	"bufio"
	"encoding/json"
	"strings"
	"sync"
	"testing"
)

// Event sequence numbers have to match the order the frames land on the wire: the
// UI reads a gap in seq as "I missed something" and reloads. Numbering a frame in
// one critical section and writing it in another let two emitters put seq 5 out
// before seq 4.
func TestEmitNumbersFramesInWriteOrder(t *testing.T) {
	buf := newSafeBuf()
	c := newConn(buf)

	var wg sync.WaitGroup
	for i := 0; i < 64; i++ {
		wg.Add(1)
		go func(i int) {
			defer wg.Done()
			_ = c.emit("tick", map[string]int{"i": i})
		}(i)
	}
	wg.Wait()

	sc := bufio.NewScanner(strings.NewReader(buf.String()))
	want := uint64(1)
	seen := 0
	for sc.Scan() {
		var v map[string]interface{}
		if err := json.Unmarshal(sc.Bytes(), &v); err != nil {
			t.Fatalf("bad line %q", sc.Text())
		}
		seq, ok := v["seq"].(float64)
		if !ok {
			t.Fatalf("frame without a seq: %q", sc.Text())
		}
		if uint64(seq) != want {
			t.Fatalf("frame %d carried seq %v, want %d", seen+1, seq, want)
		}
		want++
		seen++
	}
	if seen != 64 {
		t.Fatalf("read %d frames, want 64", seen)
	}
}

// Replies and events share one writer, so a reply never lands in the middle of an
// event's bytes.
func TestReplyAndEventShareOneWriter(t *testing.T) {
	buf := newSafeBuf()
	c := newConn(buf)

	var wg sync.WaitGroup
	for i := 0; i < 32; i++ {
		wg.Add(2)
		go func(i int) { defer wg.Done(); _ = c.reply(uint64(i), map[string]int{"n": i}) }(i)
		go func(i int) { defer wg.Done(); _ = c.emit("tick", map[string]int{"i": i}) }(i)
	}
	wg.Wait()

	sc := bufio.NewScanner(strings.NewReader(buf.String()))
	lines := 0
	for sc.Scan() {
		var v map[string]interface{}
		if err := json.Unmarshal(sc.Bytes(), &v); err != nil {
			t.Fatalf("a frame was interleaved with another: %q", sc.Text())
		}
		lines++
	}
	if lines != 64 {
		t.Fatalf("read %d lines, want 64", lines)
	}
}
