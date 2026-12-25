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
	"sync/atomic"
	"time"

	"github.com/gorilla/websocket"
)

// wsBase is a variable only so a test can point the socket at a local server. It
// is behind a mutex because a reconnect goroutine from one test can still be
// reading it when the next test points it somewhere else, which the race detector
// found once the leak test started leaving loops alive on purpose.
var (
	wsBaseMu  sync.RWMutex
	wsBaseURL = "wss://wss-primary.slack.com"
)

func wsBaseNow() string {
	wsBaseMu.RLock()
	defer wsBaseMu.RUnlock()
	return wsBaseURL
}

func setWSBase(u string) {
	wsBaseMu.Lock()
	wsBaseURL = u
	wsBaseMu.Unlock()
}

// socketURL builds the URL the official web client opens. Which keys gate which
// event types is undocumented; a partial set silently stopped typing frames, so
// the whole set goes out. This is the protocol fingerprint, not a preference.
func socketURL(teamID, token string) string {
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
	return wsBaseNow() + "/?" + q.Encode()
}

// frame is one websocket message. Slack wraps some frames in an envelope that
// carries _x_version_ts; the payload is what the event handlers want.
type frame struct {
	Type string `json:"type"`
	// tsField, not string: a number in this envelope field used to fail the whole
	// unmarshal, and a frame that fails to unmarshal is dropped in silence - every
	// event of that type, for as long as Slack keeps sending it that way.
	VersionTS tsField         `json:"_x_version_ts"`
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
	conn     *websocket.Conn
	onFrame  func(frame)
	deadline time.Duration
	writeMu  sync.Mutex
}

// dial opens the socket with the session cookie attached to the upgrade.
func dial(ctx context.Context, teamID, token, cookie string) (*socket, error) {
	d := websocket.Dialer{
		HandshakeTimeout: 15 * time.Second,
		Proxy:            http.ProxyFromEnvironment,
	}
	header := http.Header{}
	header.Set("Cookie", cookie)
	header.Set("User-Agent", "Mozilla/5.0 oblak/0.1")
	conn, _, err := d.DialContext(ctx, socketURL(teamID, token), header)
	if err != nil {
		return nil, err
	}
	return &socket{conn: conn, deadline: 60 * time.Second}, nil
}

// run reads until the connection dies. Slack pings about every 30 seconds; a
// 60 second read deadline reset by every message and pong is what keeps a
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

	// The watcher closes the connection when the context ends, and stops when
	// run returns for any other reason. Without the done channel one of these
	// stayed alive per connection for the life of the session, which is a slow
	// leak that only shows on a flapping link.
	done := make(chan struct{})
	defer close(done)
	go func() {
		select {
		case <-ctx.Done():
			_ = s.conn.Close()
		case <-done:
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
// backoffBase is a variable so a test can shrink the wait. It is read by the
// reconnect goroutine and written by tests, so it goes through an atomic: a
// plain global here is a data race the moment a test restores it while a loop is
// still backing off, which the race detector found.
var backoffBaseNanos int64 = int64(time.Second)

func setBackoffBase(d time.Duration) { atomic.StoreInt64(&backoffBaseNanos, int64(d)) }

func backoffBaseNow() time.Duration { return time.Duration(atomic.LoadInt64(&backoffBaseNanos)) }

func backoff(attempt int) time.Duration {
	d := backoffBaseNow() << uint(attempt)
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

// sendJSON writes one frame. The web client sends typing over this socket, so
// there is one writer path and a mutex around it.
func (s *socket) sendJSON(v interface{}) error {
	s.writeMu.Lock()
	defer s.writeMu.Unlock()
	_ = s.conn.SetWriteDeadline(time.Now().Add(10 * time.Second))
	return s.conn.WriteJSON(v)
}
