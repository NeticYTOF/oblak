package main

// The line protocol, sidecar side. Newline-delimited JSON on stdin/stdout.
// See docs/protocol.md.

import (
	"bufio"
	"encoding/json"
	"errors"
	"fmt"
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
	if len(b) > maxLineBytes {
		return errors.New("frame over limit")
	}
	c.mu.Lock()
	defer c.mu.Unlock()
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
	c.mu.Lock()
	c.seq++
	seq := c.seq
	c.mu.Unlock()
	return c.write(event{Kind: "event", Seq: seq, Event: name, Data: data})
}

// serve reads commands until stdin closes. Each command gets exactly one reply.
func serve(r io.Reader, c *conn) error {
	sc := bufio.NewScanner(r)
	sc.Buffer(make([]byte, 0, 64*1024), maxLineBytes)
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
		handle(c, cmd)
	}
	return sc.Err()
}

func handle(c *conn, cmd command) {
	switch cmd.Cmd {
	case "hello":
		_ = c.reply(cmd.ID, map[string]interface{}{
			"protocol": protocolVersion,
			"sidecar":  version,
		})
		_ = c.emit("hello", map[string]interface{}{
			"protocol": protocolVersion,
			"sidecar":  version,
		})
	case "session":
		_ = c.reply(cmd.ID, map[string]interface{}{"sessions": loadAllSessions()})
	case "sidebar":
		_ = c.reply(cmd.ID, map[string]interface{}{"sections": []interface{}{}, "channels": []interface{}{}})
	case "history", "thread", "search", "send", "react", "login":
		_ = c.fail(cmd.ID, "not_implemented", fmt.Sprintf("%s is not wired yet (Tier 0)", cmd.Cmd))
	default:
		_ = c.fail(cmd.ID, "unknown_cmd", "no such command")
	}
}
