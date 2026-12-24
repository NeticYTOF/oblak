package main

// One live session per workspace, and the manager that owns them.
//
// A session is: the stored record, the HTTP client, the socket, and a bounded
// cache of what the UI is likely to ask for next. Nothing else. Closing it must
// leave nothing running.

import (
	"context"
	"errors"
	"sync"
	"time"
)

type live struct {
	rec   session
	api   *api
	sock  *socket
	cache *cache
	pages *pageCache

	cancel context.CancelFunc
	state  string // connecting | live | reconnecting | expired | dead
	names  map[string]string

	note    *notifier
	upMu    sync.Mutex
	uploads map[string]*pendingUpload
	kindMu  sync.Mutex
	kinds   map[string]string // channel id -> dm | mpdm, only where we know it
}

type manager struct {
	mu       sync.Mutex
	conn     *conn
	sessions map[string]*live
	seq      int
}

func newManager(c *conn) *manager {
	return &manager{conn: c, sessions: make(map[string]*live)}
}

// markExpired puts one workspace in the expired state and tells the UI once. A
// second call for an already expired workspace emits nothing, so a screen that
// retries does not produce a stream of identical events.
func (m *manager) markExpired(teamID string, err error) {
	l := m.get(teamID)
	if l == nil || l.state == "expired" {
		return
	}
	l.state = "expired"
	m.emit("session", map[string]interface{}{
		"team_id": teamID, "state": "expired", "error": err.Error(),
	})
}

func (m *manager) get(teamID string) *live {
	m.mu.Lock()
	defer m.mu.Unlock()
	return m.sessions[teamID]
}

// connect loads a stored workspace, validates the session, opens the socket and
// primes the sidebar. It returns as soon as the session is usable; the socket
// runs in the background.
func (m *manager) connect(teamID string) error {
	records := loadAllSessions()
	var rec session
	found := false
	for _, r := range records {
		if r.TeamID == teamID {
			rec, found = r, true
			break
		}
	}
	if !found {
		return errNoSuchWorkspace
	}

	base := rec.APIBase
	if base == "" {
		base = "https://slack.com/api/"
	}
	l := &live{
		rec:   rec,
		api:   newAPI(base, rec.Token, rec.Cookie),
		cache: newCache(),
		pages: newPageCache(),
		state: "connecting",
	}

	ctx, cancel := context.WithTimeout(context.Background(), 20*time.Second)
	info, err := l.api.authTest(ctx)
	cancel()
	if err != nil {
		l.state = "expired"
		m.emit("session", map[string]interface{}{"team_id": rec.TeamID, "state": "expired", "error": err.Error()})
		return err
	}
	// auth.test is the authority on the API base and on identity.
	if info.URL != "" {
		l.rec.APIBase = apiBaseFrom(info.URL)
		l.api = newAPI(l.rec.APIBase, l.rec.Token, l.rec.Cookie)
	}
	if info.TeamID != "" {
		l.rec.TeamID = info.TeamID
	}
	l.rec.TeamName = info.Team
	l.rec.UserID = info.UserID
	l.rec.UserName = info.User

	m.mu.Lock()
	m.sessions[l.rec.TeamID] = l
	m.mu.Unlock()

	m.emit("session", map[string]interface{}{
		"team_id":     l.rec.TeamID,
		"team_name":   l.rec.TeamName,
		"team_domain": l.rec.TeamDomain,
		"user_id":     l.rec.UserID,
		"user_name":   l.rec.UserName,
		"state":       "connecting",
	})
	return nil
}

// startSocket connects the event socket and keeps it connected. Reconnects are
// backed off, and every reconnect re-primes the counts, because the socket does
// not replay what was missed.
func (m *manager) startSocket(teamID string) error {
	l := m.get(teamID)
	if l == nil {
		return errNoSuchWorkspace
	}
	// Starting a socket for a workspace that already has one must not leave the
	// old loop running: two reconnect loops on one session is a goroutine leak
	// that only shows up after an hour of flapping.
	if l.cancel != nil {
		l.cancel()
	}
	if l.sock != nil {
		l.sock.close()
		l.sock = nil
	}
	ctx, cancel := context.WithCancel(context.Background())
	l.cancel = cancel

	go func() {
		attempt := 0
		for ctx.Err() == nil {
			s, err := dial(ctx, l.rec.TeamID, l.rec.Token, l.rec.Cookie)
			if err != nil {
				l.state = "reconnecting"
				m.emit("session", map[string]interface{}{"team_id": teamID, "state": "reconnecting", "error": err.Error()})
				if !sleepCtx(ctx, backoff(attempt)) {
					return
				}
				attempt++
				continue
			}
			attempt = 0
			l.sock = s
			l.state = "live"
			m.emit("session", map[string]interface{}{"team_id": teamID, "state": "live"})
			if counts, err := l.api.clientCounts(ctx); err == nil {
				l.cache.putCounts(counts)
			}

			s.onFrame = func(f frame) { m.dispatch(teamID, f) }
			err = s.run(ctx)
			l.sock = nil
			if ctx.Err() != nil {
				return
			}
			// Before retrying, ask Slack whether the session is still valid. A
			// dead session retried forever is a client that burns the user's
			// rate limit and never tells them why.
			ctx2, cancel2 := context.WithTimeout(context.Background(), 15*time.Second)
			_, authErr := l.api.authTest(ctx2)
			cancel2()
			if authErr != nil && errors.Is(authErr, errSessionDead) {
				l.state = "expired"
				m.emit("session", map[string]interface{}{"team_id": teamID, "state": "expired", "error": authErr.Error()})
				return
			}

			l.state = "reconnecting"
			m.emit("session", map[string]interface{}{"team_id": teamID, "state": "reconnecting", "error": err.Error()})
			if !sleepCtx(ctx, backoff(attempt)) {
				return
			}
			attempt++
		}
	}()
	return nil
}

// sleepCtx waits for d, or returns false at once if the context is done. A plain
// time.Sleep here would keep a goroutine alive for the whole backoff after a
// disconnect, which is a leak that looks like nothing until it is thousands.
func sleepCtx(ctx context.Context, d time.Duration) bool {
	t := time.NewTimer(d)
	defer t.Stop()
	select {
	case <-ctx.Done():
		return false
	case <-t.C:
		return true
	}
}

func (m *manager) closeAll() {
	m.mu.Lock()
	defer m.mu.Unlock()
	for _, l := range m.sessions {
		if l.cancel != nil {
			l.cancel()
		}
		if l.sock != nil {
			l.sock.close()
		}
	}
	m.sessions = make(map[string]*live)
}

func (m *manager) emit(name string, data interface{}) {
	if m.conn == nil {
		return
	}
	_ = m.conn.emit(name, data)
}
