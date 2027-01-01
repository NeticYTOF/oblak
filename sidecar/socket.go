package main

// The event socket. One connection per workspace, the web client's own query
// string, an envelope-aware reader, and a reconnect that does not pretend the
// gap did not happen. See docs/backend.md section 4.

import (
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"net/http"
	"net/url"
	"sync"
	"time"

	"github.com/gorilla/websocket"
)

const wsBase = "wss://wss-primary.slack.com"

// socketURL builds the URL the official web client opens. Which keys gate which
// event types is undocumented; a partial set silently stopped typing frames, so
// the whole set goes out. This is the protocol fingerprint, not a preference.
func socketURL(base, teamID, token string) string {
	startArgs := "?agent=client&org_wide_aware=true&agent_version=&eac_cache_ts=true&cache_ts=0" +
		"&name_tagging=true&only_self_subteams=true&connect_only=true&ms_latest=true"
	q := url.Values{}
	q.Set("token", token)
	q.Set("sync_desync", "1")
	q.Set("slack_client", "desktop")
	q.Set("start_args", startArgs)
	q.Set("no_query_on_subscribe", "1")
	q.Set("flannel", "3")
	q.Set("lazy_channels", "1")
	q.Set("gateway_server", teamID+"-1")
	q.Set("batch_presence_aware", "1")
	return base + "/?" + q.Encode()
}

// frame is one websocket message. Slack wraps some frames in an envelope that
// carries _x_version_ts; the payload is what the event handlers want.
type frame struct {
	Type      string          `json:"type"`
	VersionTS string          `json:"_x_version_ts"`
	Payload   json.RawMessage `json:"payload"`
	raw       json.RawMessage
}

func parseFrame(data []byte) (frame, error) {
	var f frame
	if err := json.Unmarshal(data, &f); err != nil {
		return f, err
	}
	f.raw = data
	if len(f.Payload) > 0 && f.Type == "" {
		var inner struct {
			Type string `json:"type"`
		}
		_ = json.Unmarshal(f.Payload, &inner)
		f.Type = inner.Type
	}
	if f.Type == "" {
		return f, errors.New("frame has no type")
	}
	return f, nil
}

type socket struct {
	mu       sync.Mutex
	next     int
	conn     *websocket.Conn
	onFrame  func(frame)
	deadline time.Duration
}

// dial opens the socket with the session cookie attached to the upgrade.
func dial(ctx context.Context, base, teamID, token, cookie string) (*socket, error) {
	d := websocket.Dialer{
		HandshakeTimeout: 15 * time.Second,
		Proxy:            http.ProxyFromEnvironment,
	}
	header := http.Header{}
	header.Set("Cookie", cookie)
	header.Set("User-Agent", "Mozilla/5.0 oblak/0.1")
	conn, resp, err := d.DialContext(ctx, socketURL(base, teamID, token), header)
	if err != nil {
		return nil, &dialError{err: err, status: statusOf(resp)}
	}
	return &socket{conn: conn, deadline: 60 * time.Second}, nil
}

// dialError is a handshake that did not become a socket, with the status Slack answered
// with when there was one. A 401 or a 403 is a refusal, not a bad network.
type dialError struct {
	err    error
	status int
}

func (e *dialError) Error() string { return fmt.Sprintf("dial: %s (status %d)", e.err, e.status) }
func (e *dialError) Unwrap() error { return e.err }

func statusOf(resp *http.Response) int {
	if resp == nil {
		return 0
	}
	return resp.StatusCode
}

// closeCode is the code and words Slack closed the socket with, when it closed it with a code
// rather than the connection simply dying. The design calls this the only evidence there will
// ever be about which codes mean a revoked session, so it is kept rather than dropped.
func closeCode(err error) (int, string, bool) {
	var closed *websocket.CloseError
	if !errors.As(err, &closed) {
		return 0, "", false
	}
	return closed.Code, closed.Text, true
}

// refused says whether Slack answered the handshake by refusing this session.
func refused(err error) bool {
	var d *dialError
	if !errors.As(err, &d) {
		return false
	}
	return d.status == http.StatusUnauthorized || d.status == http.StatusForbidden
}

// run reads until the connection dies. It is pinged every 24 seconds, and a 60
// second read deadline reset by every message, ping and pong is what keeps a
// silently dropped TCP connection from hanging forever.
func (s *socket) run(ctx context.Context) error {
	_ = s.conn.SetReadDeadline(time.Now().Add(s.deadline))
	s.conn.SetPongHandler(func(string) error {
		return s.conn.SetReadDeadline(time.Now().Add(s.deadline))
	})
	s.conn.SetPingHandler(func(msg string) error {
		_ = s.conn.SetReadDeadline(time.Now().Add(s.deadline))
		return s.conn.WriteControl(websocket.PongMessage, []byte(msg), time.Now().Add(10*time.Second))
	})

	go func() {
		defer s.conn.Close()
		// a quiet workspace is not a dead one: our own ping makes it say so
		beat := time.NewTicker(s.deadline * 2 / 5)
		defer beat.Stop()
		for {
			select {
			case <-ctx.Done():
				return
			case <-beat.C:
				if s.conn.WriteControl(websocket.PingMessage, nil, time.Now().Add(10*time.Second)) != nil {
					return
				}
			}
		}
	}()

	for {
		_, data, err := s.conn.ReadMessage()
		if err != nil {
			return err
		}
		_ = s.conn.SetReadDeadline(time.Now().Add(s.deadline))
		f, err := parseFrame(data)
		if err != nil {
			continue // an unknown or malformed frame is not fatal
		}
		if s.onFrame != nil {
			s.onFrame(f)
		}
	}
}

// send writes one frame. Typing and presence go this way and no other.
func (s *socket) send(v map[string]interface{}) error {
	s.mu.Lock()
	defer s.mu.Unlock()
	s.next++
	v["id"] = s.next
	_ = s.conn.SetWriteDeadline(time.Now().Add(10 * time.Second))
	return s.conn.WriteJSON(v)
}

func (s *socket) close() {
	_ = s.conn.WriteControl(
		websocket.CloseMessage,
		websocket.FormatCloseMessage(websocket.CloseNormalClosure, ""),
		time.Now().Add(2*time.Second),
	)
	_ = s.conn.Close()
}

// backoff is the reconnect delay: 1s, 2s, 4s ... capped, with jitter added by
// the caller if it wants it. Never zero: a tight reconnect loop is how a client
// gets rate limited.
func backoff(attempt int) time.Duration {
	d := time.Second << uint(attempt)
	if d > 30*time.Second {
		d = 30 * time.Second
	}
	return d
}

func describe(f frame) string {
	if f.VersionTS != "" {
		return fmt.Sprintf("%s@%s", f.Type, f.VersionTS)
	}
	return f.Type
}
