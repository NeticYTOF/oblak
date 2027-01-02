// The other lineage's runtime: nothing constructs it, and the client's api is a
// different type, so it cannot compile beside that one. main.go builds newClient(c) and
// runs serve(os.Stdin, c, k); newManager(c) is called from one test and nowhere else.
// Tagged out of the default build at the 04:00 gate on 2 Jan 2027, not deleted: the
// deletion is its own workstream (docs/manager-deletion.md). Do not remove this tag
// as tidiness - the code under it does not compile against this package's api.
//go:build manager

package main

// One live session per workspace, and the manager that owns them.
//
// A session is: the stored record, the HTTP client, the socket, and a bounded
// cache of what the UI is likely to ask for next. Nothing else. Closing it must
// leave nothing running.

import (
	"context"
	"errors"
	"fmt"
	"regexp"
	"sync"
	"time"
)

type live struct {
	rec   session
	api   *api
	cache *cache
	pages *pageCache

	// stMu guards state, sock and cancel: the reconnect goroutine writes them
	// while commands read them, and before this the two raced - a session could
	// be marked expired by a failed command and then flipped back to live by the
	// loop that had not noticed yet.
	stMu   sync.RWMutex
	cancel context.CancelFunc
	state  string // connecting | live | reconnecting | expired | dead
	sock   *socket

	// nameMu guards names and chNames: commands fill them, the socket reads them.
	// names is user id to name from users.list. chNames is what the last
	// sidebar's boot called each conversation, a DM by the person's name. Both are
	// nil until fetched.
	nameMu  sync.Mutex
	names   map[string]string
	chNames map[string]string

	note    *notifier
	presMu  sync.Mutex
	pres    map[string]presenceEntry
	emojiMu sync.Mutex
	emojis  map[string]string // the one emoji table this session keeps
	emojiAt time.Time
	upMu    sync.Mutex
	// inflight holds the stop function of every transfer that is moving bytes right now, by file
	// id, so a cancel can reach it (review-log 377).
	inflight map[string]context.CancelFunc
	uploads  map[string]*pendingUpload
	kindMu   sync.Mutex
	kinds    map[string]string // channel id -> dm | mpdm, only where we know it
}

func (l *live) stateNow() string {
	l.stMu.RLock()
	defer l.stMu.RUnlock()
	return l.state
}

func (l *live) setState(s string) {
	l.stMu.Lock()
	defer l.stMu.Unlock()
	// expired is terminal for this live object. A command that learns the session
	// is dead must not be undone by a reconnect loop that has not noticed yet,
	// and a loop must not resurrect a session the user is about to sign into
	// again. A fresh sign-in builds a new live, so nothing needs this to reopen.
	if l.state == "expired" && s != "expired" {
		return
	}
	l.state = s
}

func (l *live) sockNow() *socket {
	l.stMu.RLock()
	defer l.stMu.RUnlock()
	return l.sock
}

func (l *live) setSock(s *socket) {
	l.stMu.Lock()
	l.sock = s
	l.stMu.Unlock()
}

func (l *live) cancelFn() context.CancelFunc {
	l.stMu.RLock()
	defer l.stMu.RUnlock()
	return l.cancel
}

func (l *live) setCancel(c context.CancelFunc) {
	l.stMu.Lock()
	l.cancel = c
	l.stMu.Unlock()
}

// presenceEntry is one cached presence answer. Bounded, and old enough to expire
// on its own so a person who goes away is not shown active for the whole session.
type presenceEntry struct {
	state string
	at    time.Time
}

type manager struct {
	mu       sync.Mutex
	conn     *conn
	sessions map[string]*live
	seq      int
	// lastErrs is each workspace's recent Slack errors, newest first and capped at
	// maxKeptErrors. It is kept here and not on live because a refused sign-in
	// leaves no live session behind. 10.16 asks the diagnostics screen for the last
	// 20 with codes; this held one, which is the row the screen already drew.
	lastErrs map[string][]lastError

	// frames is the socket's queue of frames waiting to be handled, drained by
	// one goroutine. See queueFrame for why the read loop must not handle them
	// itself.
	frameMu   sync.Mutex
	frames    chan frameJob
	frameQuit chan struct{}
}

// frameJob is one socket frame waiting for the dispatch goroutine.
type frameJob struct {
	teamID string
	f      frame
}

// frameQueueMax is how many socket frames may wait to be handled. Past it, frames
// are dropped with their sequence number burnt.
const frameQueueMax = 1024

// queueFrame hands one frame to the dispatch goroutine and never blocks.
//
// Handling a frame writes to stdout, and a write to a pipe the UI has stopped
// reading blocks until the UI reads again. That used to happen on the socket's
// own read goroutine: the write blocked, the read loop blocked behind it, frames
// piled up in the socket, and Slack dropped a connection whose client had
// stopped reading. Now only this one goroutine can block, and a frame that cannot
// be queued is dropped and counted.
func (m *manager) queueFrame(teamID string, f frame) {
	m.frameMu.Lock()
	if m.frames == nil {
		m.frames = make(chan frameJob, frameQueueMax)
		m.frameQuit = make(chan struct{})
		go m.frameLoop(m.frames, m.frameQuit)
	}
	ch := m.frames
	m.frameMu.Unlock()
	if ch == nil {
		m.conn.noteDropped()
		return
	}
	select {
	case ch <- frameJob{teamID: teamID, f: f}:
	default:
		m.conn.noteDropped()
	}
}

// queueDepth is how many socket frames are waiting to be handled right now. It is
// the one queue in this process that can grow, so it is what 10.16's "event queue
// depth" means here: a number above zero is the UI not reading, which is the thing
// that used to block the socket.
func (m *manager) queueDepth() int {
	m.frameMu.Lock()
	defer m.frameMu.Unlock()
	if m.frames == nil {
		return 0
	}
	return len(m.frames)
}

// frameLoop handles queued frames in arrival order, one at a time.
func (m *manager) frameLoop(ch chan frameJob, quit chan struct{}) {
	for {
		select {
		case <-quit:
			return
		case job := <-ch:
			m.dispatchSafe(job.teamID, job.f)
		}
	}
}

// lastError is what diagnostics reports about the last command Slack refused.
type lastError struct {
	Code    string `json:"code"`
	Message string `json:"message"`
	At      int64  `json:"at"`
}

// maxErrorText bounds each field of a lastError, in characters.
const maxErrorText = 200

// maxKeptErrors is how many of a workspace's errors are kept for the diagnostics
// screen. ui-spec 10.16 says "last 20 errors with codes", so the ring is that long
// and its front is the single error the screen drew before it existed.
const maxKeptErrors = 20

// secretRE matches what must not reach a diagnostics screen: URLs, and Slack
// tokens and cookies (xoxc-, xoxd-, xoxe.xoxp-, xapp-).
var secretRE = regexp.MustCompile(`(?i)[a-z][a-z0-9+.-]*://\S+|(?:xox[a-z0-9.]*|xapp)-\S+`)

// safeErrorText cleans before it cuts, so a cut cannot hide a token's prefix.
func safeErrorText(s string) string {
	r := []rune(secretRE.ReplaceAllString(s, "[removed]"))
	if len(r) > maxErrorText {
		r = r[:maxErrorText]
	}
	return string(r)
}

// noteError remembers err as the workspace's last one if Slack is who said no.
// A missing argument, a local file or a dropped link is not a Slack error.
func (m *manager) noteError(teamID string, err error) {
	var ae *apiError
	if !errors.As(err, &ae) && !errors.Is(err, errRateLimited) &&
		!errors.Is(err, errSessionDead) && !errors.Is(err, errNotAJSON) {
		return
	}
	m.mu.Lock()
	defer m.mu.Unlock()
	if m.lastErrs == nil {
		m.lastErrs = make(map[string][]lastError)
	}
	// Newest first, so the screen reads the ring from the front and the oldest falls
	// off the back once it is full.
	ring := make([]lastError, 0, maxKeptErrors)
	ring = append(ring, lastError{
		Code: safeErrorText(errorCode(err)), Message: safeErrorText(err.Error()), At: time.Now().Unix(),
	})
	ring = append(ring, m.lastErrs[teamID]...)
	if len(ring) > maxKeptErrors {
		ring = ring[:maxKeptErrors]
	}
	m.lastErrs[teamID] = ring
}

func (m *manager) lastErrorFor(teamID string) (lastError, bool) {
	m.mu.Lock()
	defer m.mu.Unlock()
	ring := m.lastErrs[teamID]
	if len(ring) == 0 {
		return lastError{}, false
	}
	return ring[0], true
}

// errorsFor is the diagnostics screen's list: every error this workspace has kept,
// newest first. It is a copy, so a caller cannot watch the ring change under it.
func (m *manager) errorsFor(teamID string) []lastError {
	m.mu.Lock()
	defer m.mu.Unlock()
	ring := m.lastErrs[teamID]
	out := make([]lastError, len(ring))
	copy(out, ring)
	return out
}

func newManager(c *conn) *manager {
	return &manager{conn: c, sessions: make(map[string]*live)}
}

// markExpired puts one workspace in the expired state and tells the UI once. A
// second call for an already expired workspace emits nothing, so a screen that
// retries does not produce a stream of identical events.
func (m *manager) markExpired(teamID string, err error) {
	l := m.get(teamID)
	if l == nil || l.stateNow() == "expired" {
		return
	}
	l.setState("expired")
	logf("workspace %s expired: %s", teamID, safeErrorText(err.Error()))
	m.emit("session", map[string]interface{}{
		"team_id": teamID, "state": "expired", "error": err.Error(),
	})
}

// notifier returns the workspace's notifier, creating it on first use.
//
// Every caller needs the same one. The notifier was created lazily by whoever
// needed it first, so a counts request that started before the first message of
// a session had no notifier to mark, and the answer that came back cleared a
// hint it had never been told about. Creating it here, under the same lock that
// guards the workspace, means a message and a counts request always see the same
// object.
func (m *manager) notifier(l *live) *notifier {
	m.mu.Lock()
	defer m.mu.Unlock()
	if l.note == nil {
		l.note = newNotifier()
	}
	return l.note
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
		if sessionRecordUnreadable(teamID) {
			return errUnreadableSession
		}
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
	l.api.notify = func(wait int) {
		m.emit("rate_limited", map[string]interface{}{"wait": wait})
	}

	ctx, cancel := context.WithTimeout(context.Background(), 20*time.Second)
	info, err := l.api.authTest(ctx)
	cancel()
	if err != nil {
		l.setState("expired")
		m.emit("session", map[string]interface{}{"team_id": rec.TeamID, "state": "expired", "error": err.Error()})
		return err
	}
	// auth.test is the authority on the API base and on identity.
	if info.URL != "" {
		l.rec.APIBase = apiBaseFrom(info.URL)
		l.api = newAPI(l.rec.APIBase, l.rec.Token, l.rec.Cookie)
		l.api.notify = func(wait int) {
			m.emit("rate_limited", map[string]interface{}{"wait": wait})
		}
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
	if c := l.cancelFn(); c != nil {
		c()
	}
	if s := l.sockNow(); s != nil {
		s.close()
		l.setSock(nil)
	}
	ctx, cancel := context.WithCancel(context.Background())
	l.setCancel(cancel)

	go m.guardLoop(teamID, l, func() {
		attempt := 0
		for ctx.Err() == nil {
			s, err := dial(ctx, l.rec.TeamID, l.rec.Token, l.rec.Cookie)
			if err != nil {
				state := offlineState(err)
				l.setState(state)
				m.emit("session", map[string]interface{}{"team_id": teamID, "state": state, "error": err.Error()})
				if !sleepCtx(ctx, backoff(attempt)) {
					return
				}
				attempt++
				continue
			}
			attempt = 0
			l.setSock(s)
			l.setState("live")
			// Whatever was cached before the socket dropped is older than the gap
			// the user is about to be told about, and the UI's first act after a
			// reconnect is to ask for the open channel again.
			if l.pages != nil {
				l.pages.clear()
			}
			m.emit("session", map[string]interface{}{"team_id": teamID, "state": "live"})
			note := m.notifier(l)
			note.beginCounts()
			if counts, err := l.api.clientCounts(ctx); err == nil {
				l.cache.putCounts(counts)
				// Slack's counts are the truth after a reconnect: the hints counted
				// frames from before the drop, and a message that arrived during the
				// outage is in both, so keeping them counts it twice. Anything that
				// arrives while this request is in flight is newer than the answer
				// and survives endCounts.
				note.endCounts()
			} else {
				note.abortCounts()
			}

			s.onFrame = func(f frame) { m.queueFrame(teamID, f) }
			err = s.run(ctx)
			l.setSock(nil)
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
				l.setState("expired")
				m.emit("session", map[string]interface{}{"team_id": teamID, "state": "expired", "error": authErr.Error()})
				return
			}

			state := offlineState(err)
			l.setState(state)
			m.emit("session", map[string]interface{}{"team_id": teamID, "state": state, "error": err.Error()})
			if !sleepCtx(ctx, backoff(attempt)) {
				return
			}
			attempt++
		}
	})
	return nil
}

// guardLoop is the same recover as a command and a frame, for the reconnect
// goroutine - the last one that could take the process down, and the one that runs
// while the network is already misbehaving. It leaves the workspace saying
// `reconnecting` with the reason rather than the state it was in when it died: a
// workspace that says `live` with no socket behind it is the worst answer.
func (m *manager) guardLoop(teamID string, l *live, run func()) (ok bool) {
	defer func() {
		if r := recover(); r != nil {
			ok = false
			logf("reconnect loop for %s panicked: %v", teamID, r)
			func() {
				defer func() { _ = recover() }()
				l.setState("reconnecting")
				m.emit("session", map[string]interface{}{
					"team_id": teamID, "state": "reconnecting",
					"error": fmt.Sprintf("internal error while reconnecting: %v", r),
				})
			}()
		}
	}()
	run()
	return true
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

// closeOne disconnects one workspace and says so when there is no such workspace. `disconnect`
// used to ignore the team id it was given and close every workspace, which for a person with two
// of them is a disconnect they did not ask for (review-log 327).
func (m *manager) closeOne(teamID string) error {
	m.mu.Lock()
	defer m.mu.Unlock()
	l, ok := m.sessions[teamID]
	if !ok {
		return errNoSuchWorkspace
	}
	if c := l.cancelFn(); c != nil {
		c()
	}
	if s := l.sockNow(); s != nil {
		s.close()
	}
	delete(m.sessions, teamID)
	return nil
}

func (m *manager) closeAll() {
	// Stop the frame loop first, so nothing new queues while the sessions go. The
	// queue is dropped rather than closed: a sender may hold the channel already,
	// and a send to a closed channel is a panic. Clearing it here is what lets a
	// later connect start a fresh loop - closeAll is the `disconnect` command, not
	// the end of the process, and a workspace connected again after a disconnect
	// used to have every one of its frames dropped for good.
	m.frameMu.Lock()
	if m.frameQuit != nil {
		close(m.frameQuit)
	}
	m.frames, m.frameQuit = nil, nil
	m.frameMu.Unlock()

	m.mu.Lock()
	defer m.mu.Unlock()
	for _, l := range m.sessions {
		if c := l.cancelFn(); c != nil {
			c()
		}
		if s := l.sockNow(); s != nil {
			s.close()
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
