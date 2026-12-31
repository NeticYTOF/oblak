package main

// The line protocol, sidecar side. Newline-delimited JSON on stdin/stdout.
// See docs/protocol.md.

import (
	"bufio"
	"bytes"
	"encoding/json"
	"errors"
	"fmt"
	"io"
	"sync"
	"sync/atomic"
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
	// TeamID is the workspace the command named. The UI can have switched to another since
	// it asked, and nothing else on the line says whose page this is (review-log 719).
	TeamID string `json:"team_id,omitempty"`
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
	// dropped counts events given up on because the UI stopped reading its pipe.
	// It is atomic on purpose: the drop happens on the socket's read goroutine,
	// and waiting for mu there is the very block this avoids.
	dropped atomic.Uint64
	// teams is the workspace each unanswered command named, by the command's id. Kept here
	// and not passed along, so no command can answer without it.
	teams map[uint64]string
}

func newConn(w io.Writer) *conn {
	return &conn{w: bufio.NewWriterSize(w, 64*1024), teams: make(map[uint64]string)}
}

// asked notes which workspace a command is for, until it is answered.
func (c *conn) asked(id uint64, teamID string) {
	if teamID == "" {
		return
	}
	c.mu.Lock()
	defer c.mu.Unlock()
	c.teams[id] = teamID
}

// answer writes a reply with its command's workspace on it. A command is answered once, so
// the note goes with it.
func (c *conn) answer(r reply) error {
	c.mu.Lock()
	defer c.mu.Unlock()
	r.TeamID = c.teams[r.ID]
	delete(c.teams, r.ID)
	return c.writeLocked(r)
}

// writeLocked writes one frame with the lock already held. Everything that must
// stay in order - the sequence number and the bytes it labels - happens inside
// this one critical section.
func (c *conn) writeLocked(v interface{}) error {
	b, err := json.Marshal(v)
	if err != nil {
		return err
	}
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
	return c.answer(reply{Kind: "reply", ID: id, OK: true, Data: data})
}

func (c *conn) fail(id uint64, code, msg string) error {
	return c.answer(reply{Kind: "reply", ID: id, OK: false, Error: &wireError{Code: code, Message: msg}})
}

// emit numbers and writes one event under a single lock. Numbering it in one
// critical section and writing it in another let two concurrent emitters put
// seq 5 on the wire before seq 4, which is exactly the gap the UI uses to decide
// it has missed something.
func (c *conn) emit(name string, data interface{}) error {
	c.mu.Lock()
	defer c.mu.Unlock()
	c.seq++
	if d := c.dropped.Swap(0); d > 0 {
		// Burn one number per dropped event. A gap in seq is how the UI is told it
		// missed something, and a dropped event is exactly that.
		c.seq += d
	}
	return c.writeLocked(event{Kind: "event", Seq: c.seq, Event: name, Data: data})
}

// noteDropped records one event that never reached the pipe. It never blocks, so
// it is safe to call while a write is stuck.
func (c *conn) noteDropped() {
	if c == nil {
		return
	}
	if c.dropped.Add(1) == 1 {
		logf("the ui is not reading its pipe; dropping events until it does")
	}
}

// server routes commands to the session manager. One per process.
type server struct {
	c *conn
	m *manager
}

func newServer(c *conn) *server {
	return &server{c: c, m: newManager(c)}
}

// failErr is how a command failure reaches the UI: the session state is updated
// first, then the reply. Every command goes through it so a dead session is
// noticed wherever it happens, not only at connect.
func (s *server) failErr(id uint64, teamID string, err error) {
	s.markSessionDead(teamID, err)
	s.m.noteError(teamID, err)
	_ = s.c.fail(id, errorCode(err), err.Error())
}

// guard runs one command and turns a panic into a reply. A panic in a handler used
// to end the process, and the process is every workspace the person has open: one
// unexpected nil closes the whole client with nothing said. The reply carries the
// panic so it is visible instead of mysterious, and the loop keeps going.
func (s *server) guard(cmd command, run func()) (ok bool) {
	defer func() {
		if r := recover(); r != nil {
			logf("command %s panicked: %v", cmd.Cmd, r)
			_ = s.c.fail(cmd.ID, "failed", fmt.Sprintf("internal error: %v", r))
			ok = false
		}
	}()
	run()
	return true
}

func (s *server) markSessionDead(teamID string, err error) {
	if !errors.Is(err, errSessionDead) {
		return
	}
	s.m.markExpired(teamID, err)
}

func (s *server) handle(cmd command) {
	args := map[string]interface{}{}
	if len(cmd.Args) > 0 {
		if err := json.Unmarshal(cmd.Args, &args); err != nil {
			// Malformed arguments used to become an empty map, so the command ran
			// on defaults and failed somewhere that made no sense to the caller.
			_ = s.c.fail(cmd.ID, "bad_args", "arguments are not valid json")
			return
		}
	}
	str := func(k string) string {
		v, _ := args[k].(string)
		return v
	}
	num := func(k string, def int) int {
		if v, ok := args[k].(float64); ok {
			return int(v)
		}
		return def
	}
	s.c.asked(cmd.ID, str("team_id"))

	switch cmd.Cmd {
	case "hello":
		_ = s.c.reply(cmd.ID, map[string]interface{}{"protocol": protocolVersion, "sidecar": version})
		_ = s.c.emit("hello", map[string]interface{}{"protocol": protocolVersion, "sidecar": version})

	case "session":
		records, unreadable := loadSessionsReport()
		_ = s.c.reply(cmd.ID, map[string]interface{}{"sessions": records, "unreadable": unreadable})

	case "connect":
		teamID := str("team_id")
		if err := s.m.connect(teamID); err != nil {
			s.failErr(cmd.ID, str("team_id"), err)
			return
		}
		_ = s.c.reply(cmd.ID, map[string]interface{}{"accepted": true})
		if err := s.m.startSocket(teamID); err != nil {
			_ = s.c.emit("error", map[string]string{"team_id": teamID, "code": errorCode(err), "message": err.Error()})
		}

	case "sidebar":
		payload, err := s.m.sidebar(str("team_id"))
		if err != nil {
			s.failErr(cmd.ID, str("team_id"), err)
			return
		}
		_ = s.c.reply(cmd.ID, payload)

	case "history":
		// oldest/latest are Slack's names; before/after are the spec's. Both are
		// accepted so the UI can be written from the spec without a translation
		// table, and neither is guessed at.
		oldest, latest := str("oldest"), str("latest")
		if oldest == "" {
			oldest = str("after")
		}
		if latest == "" {
			latest = str("before")
		}
		payload, err := s.m.history(str("team_id"), str("channel_id"), str("cursor"), num("limit", historyDefault), oldest, latest)
		if err != nil {
			s.failErr(cmd.ID, str("team_id"), err)
			return
		}
		_ = s.c.reply(cmd.ID, payload)
		s.m.settlePage(str("team_id"), str("channel_id"), payload.Messages)

	case "send":
		// A composer that has attached files sends one message with them, which is
		// what upload already does; send routes there instead of silently dropping
		// the attachments.
		var files []string
		for _, key := range []string{"files", "paths"} {
			if raw, ok := args[key].([]interface{}); ok {
				for _, v := range raw {
					if f, ok := v.(string); ok && f != "" {
						files = append(files, f)
					}
				}
			}
		}
		if len(files) > 0 {
			data, err := s.m.upload(str("team_id"), str("channel_id"), str("text"), str("thread_ts"), files)
			if err != nil {
				s.failErr(cmd.ID, str("team_id"), err)
				return
			}
			_ = s.c.reply(cmd.ID, data)
			return
		}
		broadcast, _ := args["broadcast"].(bool)
		data, err := s.m.send(str("team_id"), str("channel_id"), str("text"), str("thread_ts"), str("client_id"), broadcast)
		if err != nil {
			s.failErr(cmd.ID, str("team_id"), err)
			return
		}
		_ = s.c.reply(cmd.ID, data)

	case "conversation_open":
		data, err := s.m.conversationOpen(str("team_id"), str("channel_id"), str("cursor"), num("limit", historyDefault))
		if err != nil {
			s.failErr(cmd.ID, str("team_id"), err)
			return
		}
		_ = s.c.reply(cmd.ID, data)
		rows, _ := data["messages"].([]wireMessage)
		s.m.settlePage(str("team_id"), str("channel_id"), rows)

	case "thread":
		payload, err := s.m.thread(str("team_id"), str("channel_id"), str("root_ts"), str("cursor"), num("limit", historyDefault))
		if err != nil {
			s.failErr(cmd.ID, str("team_id"), err)
			return
		}
		_ = s.c.reply(cmd.ID, payload)
		s.m.settlePage(str("team_id"), str("channel_id"), payload.Replies)

	case "react", "unreact":
		remove := cmd.Cmd == "unreact"
		if err := s.m.react(str("team_id"), str("channel_id"), str("ts"), str("emoji"), remove); err != nil {
			s.failErr(cmd.ID, str("team_id"), err)
			return
		}
		_ = s.c.reply(cmd.ID, map[string]interface{}{"accepted": true})

	case "edit":
		if err := s.m.editMessage(str("team_id"), str("channel_id"), str("ts"), str("text")); err != nil {
			s.failErr(cmd.ID, str("team_id"), err)
			return
		}
		_ = s.c.reply(cmd.ID, map[string]interface{}{"accepted": true})

	case "delete":
		if err := s.m.deleteMessage(str("team_id"), str("channel_id"), str("ts")); err != nil {
			s.failErr(cmd.ID, str("team_id"), err)
			return
		}
		_ = s.c.reply(cmd.ID, map[string]interface{}{"accepted": true})

	case "mark_read":
		if err := s.m.markRead(str("team_id"), str("channel_id"), str("ts")); err != nil {
			s.failErr(cmd.ID, str("team_id"), err)
			return
		}
		_ = s.c.reply(cmd.ID, map[string]interface{}{"accepted": true})

	case "person":
		data, err := s.m.person(str("team_id"), str("user_id"))
		if err != nil {
			s.failErr(cmd.ID, str("team_id"), err)
			return
		}
		_ = s.c.reply(cmd.ID, data)

	case "people":
		raw, ok := args["user_ids"].([]interface{})
		if !ok || len(raw) > maxPeople {
			_ = s.c.fail(cmd.ID, "bad_args", "user_ids must be a list of at most 50 ids")
			return
		}
		ids := make([]string, 0, len(raw))
		for _, v := range raw {
			if id, ok := v.(string); ok {
				ids = append(ids, id)
			}
		}
		data, err := s.m.people(str("team_id"), ids)
		if err != nil {
			s.failErr(cmd.ID, str("team_id"), err)
			return
		}
		_ = s.c.reply(cmd.ID, data)

	case "search":
		if str("kind") == "files" {
			data, err := s.m.searchFiles(str("team_id"), str("query"), num("count", 20), num("page", 1), str("sort"))
			if err != nil {
				s.failErr(cmd.ID, str("team_id"), err)
				return
			}
			_ = s.c.reply(cmd.ID, data)
			return
		}
		data, err := s.m.search(str("team_id"), str("query"), num("count", 20), num("page", 1), str("sort"))
		if err != nil {
			s.failErr(cmd.ID, str("team_id"), err)
			return
		}
		_ = s.c.reply(cmd.ID, data)

	case "typing":
		start := true
		if v, ok := args["state"].(string); ok && v == "stop" {
			start = false
		}
		_ = s.m.typing(str("team_id"), str("channel_id"), str("thread_ts"), start)
		_ = s.c.reply(cmd.ID, map[string]interface{}{"accepted": true})

	case "upload":
		var paths []string
		if raw, ok := args["paths"].([]interface{}); ok {
			for _, v := range raw {
				if s, ok := v.(string); ok {
					paths = append(paths, s)
				}
			}
		}
		data, err := s.m.upload(str("team_id"), str("channel_id"), str("text"), str("thread_ts"), paths)
		if err != nil {
			s.failErr(cmd.ID, str("team_id"), err)
			return
		}
		_ = s.c.reply(cmd.ID, data)

	case "upload_begin":
		data, err := s.m.uploadBegin(str("team_id"), str("path"), str("name"))
		if err != nil {
			s.failErr(cmd.ID, str("team_id"), err)
			return
		}
		_ = s.c.reply(cmd.ID, data)

	case "upload_commit", "upload_finish":
		data, err := s.m.uploadCommit(str("team_id"), str("upload_id"), str("channel_id"), str("text"), str("thread_ts"), false)
		if err != nil {
			s.failErr(cmd.ID, str("team_id"), err)
			return
		}
		_ = s.c.reply(cmd.ID, data)

	case "upload_cancel":
		if err := s.m.uploadCancel(str("team_id"), str("upload_id")); err != nil {
			s.failErr(cmd.ID, str("team_id"), err)
			return
		}
		_ = s.c.reply(cmd.ID, map[string]interface{}{"accepted": true})

	case "save_thumb":
		to := str("path")
		if to == "" {
			to = str("to_path")
		}
		data, err := s.m.saveThumb(str("team_id"), str("file_id"), to)
		if err != nil {
			s.failErr(cmd.ID, str("team_id"), err)
			return
		}
		_ = s.c.reply(cmd.ID, data)

	case "save_file":
		to := str("path")
		if to == "" {
			to = str("to_path")
		}
		data, err := s.m.saveFile(str("team_id"), str("file_id"), to)
		if err != nil {
			s.failErr(cmd.ID, str("team_id"), err)
			return
		}
		_ = s.c.reply(cmd.ID, data)

	case "workspaces":
		_ = s.c.reply(cmd.ID, s.m.workspaces())

	case "pins":
		data, err := s.m.pins(str("team_id"), str("channel_id"))
		if err != nil {
			s.failErr(cmd.ID, str("team_id"), err)
			return
		}
		_ = s.c.reply(cmd.ID, data)

	case "pin", "unpin":
		if err := s.m.pin(str("team_id"), str("channel_id"), str("ts"), cmd.Cmd == "pin"); err != nil {
			s.failErr(cmd.ID, str("team_id"), err)
			return
		}
		_ = s.c.reply(cmd.ID, map[string]interface{}{"accepted": true})

	case "bookmarks":
		data, err := s.m.bookmarks(str("team_id"), str("channel_id"))
		if err != nil {
			s.failErr(cmd.ID, str("team_id"), err)
			return
		}
		_ = s.c.reply(cmd.ID, data)

	case "follow_thread", "subscribe_thread":
		on := true
		if v, ok := args["on"].(bool); ok {
			on = v
		}
		if err := s.m.followThread(str("team_id"), str("channel_id"), str("root_ts"), on); err != nil {
			s.failErr(cmd.ID, str("team_id"), err)
			return
		}
		_ = s.c.reply(cmd.ID, map[string]interface{}{"accepted": true})

	case "directory":
		data, err := s.m.directory(str("team_id"), str("cursor"), num("limit", 200), str("query"))
		if err != nil {
			s.failErr(cmd.ID, str("team_id"), err)
			return
		}
		_ = s.c.reply(cmd.ID, data)

	case "members":
		data, err := s.m.members(str("team_id"), str("channel_id"), str("cursor"), num("limit", 200))
		if err != nil {
			s.failErr(cmd.ID, str("team_id"), err)
			return
		}
		_ = s.c.reply(cmd.ID, data)

	case "join":
		if err := s.m.joinChannel(str("team_id"), str("channel_id")); err != nil {
			s.failErr(cmd.ID, str("team_id"), err)
			return
		}
		_ = s.c.reply(cmd.ID, map[string]interface{}{"accepted": true})

	case "leave":
		if err := s.m.leaveChannel(str("team_id"), str("channel_id")); err != nil {
			s.failErr(cmd.ID, str("team_id"), err)
			return
		}
		_ = s.c.reply(cmd.ID, map[string]interface{}{"accepted": true})

	case "set_presence":
		if err := s.m.setPresence(str("team_id"), str("state")); err != nil {
			s.failErr(cmd.ID, str("team_id"), err)
			return
		}
		_ = s.c.reply(cmd.ID, map[string]interface{}{"accepted": true})

	case "set_status":
		var expires int64
		if v, ok := args["expires_at"].(float64); ok {
			expires = int64(v)
		}
		if err := s.m.setStatus(str("team_id"), str("text"), str("emoji"), expires); err != nil {
			s.failErr(cmd.ID, str("team_id"), err)
			return
		}
		_ = s.c.reply(cmd.ID, map[string]interface{}{"accepted": true})

	case "snooze":
		if err := s.m.snooze(str("team_id"), num("minutes", 0)); err != nil {
			s.failErr(cmd.ID, str("team_id"), err)
			return
		}
		_ = s.c.reply(cmd.ID, map[string]interface{}{"accepted": true})

	case "drafts":
		data, err := s.m.drafts(str("team_id"))
		if err != nil {
			s.failErr(cmd.ID, str("team_id"), err)
			return
		}
		_ = s.c.reply(cmd.ID, data)

	case "save_draft":
		data, err := s.m.saveDraft(str("team_id"), str("channel_id"), str("text"), str("thread_ts"))
		if err != nil {
			s.failErr(cmd.ID, str("team_id"), err)
			return
		}
		_ = s.c.reply(cmd.ID, data)

	case "delete_draft":
		data, err := s.m.deleteDraft(str("team_id"), str("draft_id"), str("ts"))
		if err != nil {
			s.failErr(cmd.ID, str("team_id"), err)
			return
		}
		_ = s.c.reply(cmd.ID, data)

	case "create_channel":
		private := false
		if v, ok := args["private"].(bool); ok {
			private = v
		}
		data, err := s.m.createChannel(str("team_id"), str("name"), private)
		if err != nil {
			s.failErr(cmd.ID, str("team_id"), err)
			return
		}
		_ = s.c.reply(cmd.ID, data)

	case "rename_channel":
		if err := s.m.renameChannel(str("team_id"), str("channel_id"), str("name")); err != nil {
			s.failErr(cmd.ID, str("team_id"), err)
			return
		}
		_ = s.c.reply(cmd.ID, map[string]interface{}{"accepted": true})

	case "set_topic":
		if err := s.m.setTopic(str("team_id"), str("channel_id"), str("topic")); err != nil {
			s.failErr(cmd.ID, str("team_id"), err)
			return
		}
		_ = s.c.reply(cmd.ID, map[string]interface{}{"accepted": true})

	case "connect_all":
		_ = s.c.reply(cmd.ID, s.m.connectAll())

	case "emoji":
		refresh, _ := args["refresh"].(bool)
		data, err := s.m.emoji(str("team_id"), refresh)
		if err != nil {
			s.failErr(cmd.ID, str("team_id"), err)
			return
		}
		_ = s.c.reply(cmd.ID, data)

	case "presence":
		var users []string
		if raw, ok := args["users"].([]interface{}); ok {
			for _, v := range raw {
				if u, ok := v.(string); ok {
					users = append(users, u)
				}
			}
		}
		data, err := s.m.presence(str("team_id"), users)
		if err != nil {
			s.failErr(cmd.ID, str("team_id"), err)
			return
		}
		_ = s.c.reply(cmd.ID, data)

	case "dnd":
		data, err := s.m.dnd(str("team_id"))
		if err != nil {
			s.failErr(cmd.ID, str("team_id"), err)
			return
		}
		_ = s.c.reply(cmd.ID, data)

	case "channels", "channels_page":
		// section_id is accepted and ignored: Slack has no per-section channel
		// page, and filtering by the section the UI already has is cheaper than
		// a second round trip.

		data, err := s.m.channels(str("team_id"), str("cursor"), num("limit", 200))
		if err != nil {
			s.failErr(cmd.ID, str("team_id"), err)
			return
		}
		_ = s.c.reply(cmd.ID, data)

	case "open_dm":
		// user_id for a DM, user_ids for a group DM. Both are accepted so a UI
		// can use one command for either and only change how many people it sends.
		var users []string
		if raw, ok := args["user_ids"].([]interface{}); ok {
			for _, v := range raw {
				if u, ok := v.(string); ok {
					users = append(users, u)
				}
			}
		}
		if id := str("user_id"); id != "" {
			users = append(users, id)
		}
		data, err := s.m.openDM(str("team_id"), users)
		if err != nil {
			s.failErr(cmd.ID, str("team_id"), err)
			return
		}
		_ = s.c.reply(cmd.ID, data)

	case "diagnostics":
		data, err := s.m.diagnostics(str("team_id"))
		if err != nil {
			s.failErr(cmd.ID, str("team_id"), err)
			return
		}
		_ = s.c.reply(cmd.ID, data)

	case "activity":
		data, err := s.m.activity(str("team_id"))
		if err != nil {
			s.failErr(cmd.ID, str("team_id"), err)
			return
		}
		_ = s.c.reply(cmd.ID, data)

	case "mark_all_read":
		data, err := s.m.markAllRead(str("team_id"))
		if err != nil {
			s.failErr(cmd.ID, str("team_id"), err)
			return
		}
		_ = s.c.reply(cmd.ID, data)

	case "unsnooze":
		if err := s.m.unsnooze(str("team_id")); err != nil {
			s.failErr(cmd.ID, str("team_id"), err)
			return
		}
		_ = s.c.reply(cmd.ID, map[string]interface{}{"accepted": true})

	case "channel_info":
		data, err := s.m.channelInfo(str("team_id"), str("channel_id"))
		if err != nil {
			s.failErr(cmd.ID, str("team_id"), err)
			return
		}
		_ = s.c.reply(cmd.ID, data)

	case "usergroups":
		data, err := s.m.usergroups(str("team_id"))
		if err != nil {
			s.failErr(cmd.ID, str("team_id"), err)
			return
		}
		_ = s.c.reply(cmd.ID, data)

	case "prefs", "prefs_get", "notify_settings_get":
		data, err := s.m.prefs(str("team_id"))
		if err != nil {
			s.failErr(cmd.ID, str("team_id"), err)
			return
		}
		_ = s.c.reply(cmd.ID, data)

	case "set_pref", "prefs_set", "notify_settings_set":
		if err := s.m.setPref(str("team_id"), str("name"), args["value"]); err != nil {
			s.failErr(cmd.ID, str("team_id"), err)
			return
		}
		_ = s.c.reply(cmd.ID, map[string]interface{}{"accepted": true})

	case "own_profile":
		data, err := s.m.ownProfile(str("team_id"))
		if err != nil {
			s.failErr(cmd.ID, str("team_id"), err)
			return
		}
		_ = s.c.reply(cmd.ID, data)

	case "permalink":
		data, err := s.m.permalink(str("team_id"), str("channel_id"), str("ts"))
		if err != nil {
			s.failErr(cmd.ID, str("team_id"), err)
			return
		}
		_ = s.c.reply(cmd.ID, data)

	case "files":
		data, err := s.m.files(str("team_id"), str("channel_id"), str("cursor"), num("limit", 20))
		if err != nil {
			s.failErr(cmd.ID, str("team_id"), err)
			return
		}
		_ = s.c.reply(cmd.ID, data)

	case "search_files":
		data, err := s.m.searchFiles(str("team_id"), str("query"), num("count", 20), num("page", 1), str("sort"))
		if err != nil {
			s.failErr(cmd.ID, str("team_id"), err)
			return
		}
		_ = s.c.reply(cmd.ID, data)

	case "reactions":
		data, err := s.m.reactionsFor(str("team_id"), str("channel_id"), str("ts"))
		if err != nil {
			s.failErr(cmd.ID, str("team_id"), err)
			return
		}
		_ = s.c.reply(cmd.ID, data)

	case "archive_channel":
		if err := s.m.archiveChannel(str("team_id"), str("channel_id")); err != nil {
			s.failErr(cmd.ID, str("team_id"), err)
			return
		}
		_ = s.c.reply(cmd.ID, map[string]interface{}{"accepted": true})

	case "invite":
		var users []string
		if raw, ok := args["users"].([]interface{}); ok {
			for _, v := range raw {
				if u, ok := v.(string); ok {
					users = append(users, u)
				}
			}
		}
		data, err := s.m.invite(str("team_id"), str("channel_id"), users)
		if err != nil {
			s.failErr(cmd.ID, str("team_id"), err)
			return
		}
		_ = s.c.reply(cmd.ID, data)

	case "kick":
		if err := s.m.kick(str("team_id"), str("channel_id"), str("user_id")); err != nil {
			s.failErr(cmd.ID, str("team_id"), err)
			return
		}
		_ = s.c.reply(cmd.ID, map[string]interface{}{"accepted": true})

	case "disconnect":
		// The team id is optional. Given one, only that workspace is closed, and an id nobody is
		// connected to is refused rather than cheerfully accepted; given none, every workspace is
		// closed, which is what the command meant before it took an id at all.
		if team := str("team_id"); team != "" {
			if err := s.m.closeOne(team); err != nil {
				s.failErr(cmd.ID, team, err)
				return
			}
		} else {
			s.m.closeAll()
		}
		_ = s.c.reply(cmd.ID, map[string]interface{}{"accepted": true})

	case "logout":
		// Sign out of one workspace: close it if it is live, then forget the stored record. The CLI
		// has had this from the beginning (`oblak-sidecar.exe logout <team id>`); the protocol had
		// no arm for it, so the client could not offer it at all (review-log 333).
		team := str("team_id")
		if team == "" {
			s.failErr(cmd.ID, "", errBadArgs)
			return
		}
		if !sessionRecordExists(team) {
			s.failErr(cmd.ID, team, errNoSuchWorkspace)
			return
		}
		if err := s.m.closeOne(team); err != nil && !errors.Is(err, errNoSuchWorkspace) {
			s.failErr(cmd.ID, team, err)
			return
		}
		if err := deleteSession(team); err != nil {
			s.failErr(cmd.ID, team, err)
			return
		}
		_ = s.c.reply(cmd.ID, map[string]interface{}{"forgotten": team})

	case "login":
		_ = s.c.fail(cmd.ID, "use_cli", "run oblak-sidecar.exe login; the UI never drives a sign-in")

	default:
		_ = s.c.fail(cmd.ID, "unknown_cmd", "no such command")
	}
}

// errorCode maps an error to the code the UI shows. Slack's own code wins when
// we have one, so the message in the UI is the one Slack would have given.
func errorCode(err error) string {
	var ae *apiError
	var tl tooLarge
	switch {
	case errors.As(err, &ae):
		return ae.Code
	case errors.Is(err, errRateLimited):
		return "ratelimited"
	case errors.Is(err, errSessionDead):
		return "session_expired"
	case errors.Is(err, errNotAJSON):
		return "session_expired"
	case errors.Is(err, errUnreadableSession):
		// Not session_expired: an expired token is fixed by signing in again from a browser that
		// still has the session, and an unreadable record may be a different machine or a
		// different user profile. The message says which.
		return "session_unreadable"
	case errors.Is(err, errBadArgs):
		// The same code the switch uses for arguments that are not JSON: a caller
		// mistake, told apart from a Slack refusal so the UI can say which side of
		// the wire was wrong.
		return "bad_args"
	case errors.Is(err, errNoSuchWorkspace):
		return "no_such_workspace"
	case errors.Is(err, errUnknownUpload):
		return "unknown_upload"
	case errors.As(err, &tl):
		// A file over the limit is not a failure to retry: the answer will be the same however
		// many times it is asked, so the UI says `too big` and offers no key (review-log 380).
		return "too_large"
	default:
		return "failed"
	}
}

func serve(r io.Reader, c *conn) error {
	s := newServer(c)
	return serveWith(r, s)
}

// errLineTooLong is one line past maxLineBytes. It is not fatal: the rest of the
// line is swallowed and the loop carries on from the next frame boundary.
var errLineTooLong = errors.New("line over limit")

// readLine returns one line without its ending, and without a trailing carriage
// return, which is what the old scanner did and what a UI writing on Windows
// sends. A line longer than max is swallowed to its end and reported as
// errLineTooLong: the scanner this replaced stopped on that error, and the
// scanner stopping is the process ending with every workspace on it, for one
// oversized paste.
func readLine(br *bufio.Reader, max int) ([]byte, error) {
	var buf []byte
	for {
		chunk, err := br.ReadSlice('\n')
		if len(buf)+len(chunk) > max {
			for errors.Is(err, bufio.ErrBufferFull) {
				chunk, err = br.ReadSlice('\n')
			}
			return nil, errLineTooLong
		}
		buf = append(buf, chunk...)
		switch {
		case err == nil:
			buf = bytes.TrimSuffix(buf, []byte("\n"))
			return bytes.TrimSuffix(buf, []byte("\r")), nil
		case errors.Is(err, bufio.ErrBufferFull):
			continue
		case errors.Is(err, io.EOF):
			if len(buf) == 0 {
				return nil, io.EOF
			}
			// A last frame written without a newline is still a frame.
			buf = bytes.TrimSuffix(buf, []byte("\r"))
			return buf, nil
		default:
			return buf, err
		}
	}
}

// serveWith is the loop with the server injected, so a test can drive the real
// routing against a fake Slack.
func serveWith(r io.Reader, s *server) error {
	defer s.m.closeAll()
	br := bufio.NewReaderSize(r, 64*1024)
	for {
		line, err := readLine(br, maxLineBytes)
		if err != nil {
			if errors.Is(err, errLineTooLong) {
				// Say so and keep going: the UI can shrink what it sent, and
				// every other workspace stays up either way.
				_ = s.c.emit("error", map[string]string{
					"code":    "line_too_long",
					"message": "one frame was over the 8 mb limit and was ignored",
				})
				continue
			}
			if errors.Is(err, io.EOF) {
				return nil
			}
			return err
		}
		if len(line) == 0 {
			continue
		}
		var cmd command
		if err := json.Unmarshal(line, &cmd); err != nil {
			_ = s.c.emit("error", map[string]string{"code": "bad_json", "message": err.Error()})
			continue
		}
		s.guard(cmd, func() { s.handle(cmd) })
	}
}
