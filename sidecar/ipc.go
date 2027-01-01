package main

// The line protocol, sidecar side. Newline-delimited JSON on stdin/stdout.
// See docs/protocol.md.

import (
	"bufio"
	"context"
	"encoding/json"
	"errors"
	"io"
	"sync"
)

const (
	protocolVersion = 1
	maxLineBytes    = 8 * 1024 * 1024
)

type command struct {
	Kind string          `json:"kind"`
	ID   uint64          `json:"id"`
	Cmd  string          `json:"cmd"`
	Args json.RawMessage `json:"args"`
}

type reply struct {
	Kind  string      `json:"kind"`
	ID    uint64      `json:"id"`
	OK    bool        `json:"ok"`
	Data  interface{} `json:"data,omitempty"`
	Error *wireError  `json:"error,omitempty"`
}

type wireError struct {
	Code       string `json:"code"`
	Message    string `json:"message"`
	RetryAfter uint64 `json:"retry_after,omitempty"`
	Fatal      bool   `json:"fatal,omitempty"`
}

type event struct {
	Kind  string      `json:"kind"`
	Seq   uint64      `json:"seq"`
	Event string      `json:"event"`
	Data  interface{} `json:"data,omitempty"`
}

// conn is one writer around stdout, serialised, with a monotonic event seq.
type conn struct {
	mu  sync.Mutex
	w   *bufio.Writer
	seq uint64
}

func newConn(w io.Writer) *conn {
	return &conn{w: bufio.NewWriterSize(w, 64*1024)}
}

func (c *conn) write(v interface{}) error {
	b, err := json.Marshal(v)
	if err != nil {
		return err
	}
	c.mu.Lock()
	defer c.mu.Unlock()
	return c.put(b)
}

// put writes one line. The lock is held by whoever calls it.
func (c *conn) put(b []byte) error {
	if len(b) > maxLineBytes {
		return errors.New("frame over limit")
	}
	if _, err := c.w.Write(b); err != nil {
		return err
	}
	if err := c.w.WriteByte('\n'); err != nil {
		return err
	}
	return c.w.Flush()
}

func (c *conn) reply(id uint64, data interface{}) error {
	return c.write(reply{Kind: "reply", ID: id, OK: true, Data: data})
}

func (c *conn) fail(id uint64, code, msg string) error {
	return c.write(reply{Kind: "reply", ID: id, OK: false, Error: &wireError{Code: code, Message: msg}})
}

func (c *conn) emit(name string, data interface{}) error {
	return c.emitWhile(context.Background(), name, data)
}

// emitWhile says something unless ctx is over by the time it would be said. The
// number is given and the line is written under one lock, so events go out in
// the order they are numbered and none follows the end of what it is about.
func (c *conn) emitWhile(ctx context.Context, name string, data interface{}) error {
	raw, err := json.Marshal(data)
	if err != nil {
		return err
	}
	c.mu.Lock()
	defer c.mu.Unlock()
	if ctx.Err() != nil {
		return ctx.Err()
	}
	b, err := json.Marshal(event{Kind: "event", Seq: c.seq + 1, Event: name, Data: json.RawMessage(raw)})
	if err != nil {
		return err
	}
	c.seq++
	return c.put(b)
}

func (c *conn) failWith(id uint64, err error) error {
	w := &wireError{Code: "failed", Message: err.Error()}
	var limited *rateLimit
	var said *apiError
	switch {
	case errors.As(err, &limited):
		w.Code, w.RetryAfter = "ratelimited", limited.seconds
	case errors.Is(err, errSessionDead), errors.Is(err, errNotAJSON):
		w.Code, w.Fatal = "session_expired", true
	case errors.As(err, &said):
		w.Code = said.Code
		if said.Message == "" {
			w.Message = plain(said.Code)
		}
	}
	return c.write(reply{Kind: "reply", ID: id, Error: w})
}

// serve reads commands until stdin closes. Each command gets exactly one reply,
// and a slow one does not hold up the next.
func serve(r io.Reader, c *conn, k *client) error {
	sc := bufio.NewScanner(r)
	sc.Buffer(make([]byte, 0, 64*1024), maxLineBytes)
	var running sync.WaitGroup
	// stop runs last, after the commands already asked for have been answered: a
	// workspace cancelled underneath the writer is a reply nobody gets
	defer k.stop()
	defer running.Wait()
	// writes keep the order they were asked for in, and nothing else has to
	writes := make(chan command, 256)
	defer close(writes)
	running.Add(1)
	go func() {
		defer running.Done()
		for cmd := range writes {
			k.handle(cmd)
		}
	}()
	reads := make(chan struct{}, 8)
	for sc.Scan() {
		line := sc.Bytes()
		if len(line) == 0 {
			continue
		}
		var cmd command
		if err := json.Unmarshal(line, &cmd); err != nil {
			// No id to answer to; say so once and keep going.
			_ = c.emit("error", map[string]string{"code": "bad_json", "message": err.Error()})
			continue
		}
		if ordered[cmd.Cmd] {
			writes <- cmd
			continue
		}
		reads <- struct{}{}
		running.Add(1)
		go func() {
			defer running.Done()
			defer func() { <-reads }()
			k.handle(cmd)
		}()
	}
	return sc.Err()
}
