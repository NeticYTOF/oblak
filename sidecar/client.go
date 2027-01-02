package main

// What the UI asks for, handed to the workspace that is open. The others there
// are sessions for are only listened to for what they count. See quiet.go.

import (
	"context"
	"encoding/json"
	"errors"
	"net/url"
	"regexp"
	"sync"
	"time"
)

const (
	// docs/memory.md rule 8: this side does not grow with the workspace
	maxCachedUsers = 2000
	// slack puts no ceiling on custom emoji and a workspace with thousands is ordinary, so
	// the list is capped where it is handed over. the answer carries the total, so a picker
	// can say what it is not showing instead of quietly not finding it
	maxEmojiNames = 4000
	// how long a page waits for the names in it before it goes without them
	nameWait = 1500 * time.Millisecond
	patience = 60 * time.Second
	// how long a screen keeps what it was answered, so opening it twice in a minute costs
	// one read. Later and Activity are N+1 calls each; see commands.go.
	screenCache = 60 * time.Second
)

// args is every argument any command takes. One that a command has no use for
// is left alone.
type args struct {
	TeamID    string   `json:"team_id"`
	ChannelID string   `json:"channel_id"`
	TS        string   `json:"ts"`
	RootTS    string   `json:"root_ts"`
	ThreadTS  string   `json:"thread_ts"`
	Around    string   `json:"around"`
	Before    string   `json:"before"`
	Cursor    string   `json:"cursor"`
	Limit     int      `json:"limit"`
	Page      int      `json:"page"`
	Text      string   `json:"text"`
	Emoji     string   `json:"emoji"`
	Others    []string `json:"others"`
	Query     string   `json:"query"`
	Kind      string   `json:"kind"`
	Name      string   `json:"name"`
	UserID    string   `json:"user_id"`
	Users     []string `json:"users"`
	Paths     []string `json:"paths"`
	ToPath    string   `json:"to_path"`
	FileID    string   `json:"file_id"`
	URL       string   `json:"url"`
	ID        string   `json:"id"`
	DraftID   string   `json:"draft_id"`
	To        string   `json:"to"`
	ClientID  string   `json:"client_id"`
	State     string   `json:"state"`
	Minutes   int      `json:"minutes"`
	At        int64    `json:"at"`
	Width     int      `json:"width"`
	Height    int      `json:"height"`
	On        bool     `json:"on"`
	Private   bool     `json:"private"`
	Broadcast bool     `json:"broadcast"`
	Under     string   `json:"under"`
	Value     interface{} `json:"value"`
}

type obj = map[string]interface{}

var errNoSession = &apiError{Code: "no_session"}

// lookAgain is how long a person who could not be fetched is left alone. Long enough that
// scrolling a channel does not ask again on every page, short enough that somebody briefly
// unreachable comes back without restarting anything. A var, not a const, only so the test
// can set it to zero.
var lookAgain = 5 * time.Minute

type client struct {
	out *conn
	// load is where the saved sessions come from; the demo has its own
	load func() []session

	switching   sync.Mutex // one workspace is put in another's place at a time
	mu          sync.Mutex
	open        *workspace
	quiet       map[string]*workspace // by team
	cancelLogin context.CancelFunc
}

func newClient(out *conn) *client {
	return &client{out: out, load: loadAllSessions, quiet: map[string]*workspace{}}
}

func (k *client) current() *workspace {
	k.mu.Lock()
	defer k.mu.Unlock()
	return k.open
}

// swap puts a workspace in the open one's place and shuts the old one.
func (k *client) swap(w *workspace) {
	k.mu.Lock()
	old := k.open
	k.open = w
	k.mu.Unlock()
	if old != nil {
		old.cancel()
	}
}

func (k *client) stop() {
	k.swap(nil)
	k.mu.Lock()
	defer k.mu.Unlock()
	for _, w := range k.quiet {
		w.cancel()
	}
	if k.cancelLogin != nil {
		k.cancelLogin()
	}
}

func (k *client) handle(cmd command) {
	var in args
	if len(cmd.Args) > 0 {
		if err := json.Unmarshal(cmd.Args, &in); err != nil {
			_ = k.out.fail(cmd.ID, "bad_args", err.Error())
			return
		}
	}
	data, err := k.run(cmd.Cmd, in)
	// what the command caused is written before the answer to it, and the client that
	// asked is by definition reading, so this flush cannot hang the socket
	if w := k.current(); w != nil && w.q != nil {
		w.q.flush()
	}
	if err != nil {
		_ = k.out.failWith(cmd.ID, err)
		return
	}
	if data == nil {
		data = obj{}
	}
	if err := k.out.reply(cmd.ID, data); err != nil {
		_ = k.out.fail(cmd.ID, "too_large", err.Error())
	}
}

func (k *client) run(name string, in args) (interface{}, error) {
	switch name {
	case "hello":
		return obj{"protocol": protocolVersion, "sidecar": version}, nil
	case "session":
		return k.sessions(), nil
	case "connect":
		return k.connect(in.TeamID)
	case "login":
		return k.login()
	case "login_cancel":
		k.mu.Lock()
		defer k.mu.Unlock()
		if k.cancelLogin != nil {
			k.cancelLogin()
		}
		return nil, nil
	case "logout":
		return k.logout(in.TeamID)
	}
	do, ok := commands[name]
	if !ok {
		return nil, &apiError{Code: "unknown_cmd"}
	}
	w := k.current()
	if w == nil {
		return nil, errNoSession
	}
	ctx := w.ctx
	if !slow[name] {
		var cancel context.CancelFunc
		ctx, cancel = context.WithTimeout(ctx, patience)
		defer cancel()
	}
	data, err := do(w, ctx, in)
	if ended(err) {
		w.emit("session", w.public("expired"))
		// Slack has already refused this session once, so the loop must not keep dialling
		w.stopListening()
	}
	return data, err
}

// ended reports whether Slack no longer takes the session an error is about.
func ended(err error) bool {
	return errors.Is(err, errSessionDead) || errors.Is(err, errNotAJSON)
}

func (k *client) sessions() obj {
	list := []wireSession{}
	for _, s := range k.load() {
		list = append(list, s.public(""))
	}
	open := ""
	if w := k.current(); w != nil {
		open = w.who.TeamID
	}
	return obj{"sessions": list, "open": open}
}

func (k *client) connect(team string) (interface{}, error) {
	var who session
	for _, s := range k.load() {
		if team == "" || s.TeamID == team {
			who = s
			break
		}
	}
	if who.TeamID == "" {
		return nil, errNoSession
	}
	k.switching.Lock()
	defer k.switching.Unlock()

	// build the candidate and ask Slack about it before anything on screen changes: a
	// session Slack refuses must not take away the one that was working
	w := newWorkspace(who, k.out)
	ctx, cancel := context.WithTimeout(w.ctx, 20*time.Second)
	_, err := w.api.authTest(ctx)
	cancel()
	if err != nil {
		// no verdict from Slack is not a dead session. With one already open, that one
		// stays and the switch is refused here; on a cold start the socket keeps trying,
		// which is what a person opening the app with the network down needs. Only the
		// paths that return shut the candidate; the cold start keeps it.
		if ended(err) || k.current() != nil {
			w.cancel()
			if ended(err) {
				_ = k.out.emit("session", who.public("expired"))
			}
			return nil, err
		}
	}
	k.hush(who.TeamID)
	k.swap(w)
	_ = k.out.emit("session", who.public("connecting"))
	k.overhear(who.TeamID)
	go w.listen()
	return who.public("connecting"), nil
}

func (k *client) login() (interface{}, error) {
	ctx, cancel := context.WithCancel(context.Background())
	k.mu.Lock()
	if k.cancelLogin != nil {
		k.mu.Unlock()
		cancel()
		return nil, &apiError{Code: "login_already_open"}
	}
	k.cancelLogin = cancel
	k.mu.Unlock()
	defer func() {
		cancel()
		k.mu.Lock()
		k.cancelLogin = nil
		k.mu.Unlock()
	}()
	err := runLogin(ctx, 10*time.Minute, func(line string) {
		_ = k.out.emit("login", obj{"text": line})
	})
	if err != nil {
		return nil, err
	}
	return k.sessions(), nil
}

// logout forgets the session here. Slack still counts it as signed in until it
// is ended from Slack's own account page.
func (k *client) logout(team string) (interface{}, error) {
	w := k.current()
	if team == "" && w != nil {
		team = w.who.TeamID
	}
	if team == "" {
		return nil, errNoSession
	}
	if w != nil && w.who.TeamID == team {
		k.swap(nil)
	}
	k.hush(team)
	if err := deleteSession(team); err != nil {
		return nil, err
	}
	return k.sessions(), nil
}

// workspace is one signed-in session: its web api, its socket, and the people
// it has met.
type workspace struct {
	api    *api
	who    session
	out    *conn
	ctx    context.Context
	cancel context.CancelFunc

	mu        sync.Mutex
	hellos    int                  // frames of hello: the first is the connection, the rest are reconnects
	missed    map[string]time.Time // people who could not be fetched, and when
	close     int                  // the last websocket close code Slack gave, and its words
	closeText string
	users     map[string]wireUser
	seen      map[string]uint64 // when each was last met or read, for eviction
	screen    map[string]bool   // who the last answer drew, which eviction never takes
	tick      uint64
	asking    map[string]chan struct{}
	watched   []string // whose presence is wanted
	sock      *socket
	live      bool // a socket that has answered hello, so Slack is delivering
	stop      chan struct{}
	stopOnce  sync.Once
	q         *queue // events on their way to the client, written by one goroutine
	lookups   chan struct{}
	tally     tally // of one that is not open
	// what a screen was answered and when, so a second open in the same minute is free
	savedFor    time.Time
	savedOut    interface{}
	activityFor time.Time
	activityOut interface{}
}

func newWorkspace(who session, out *conn) *workspace {
	ctx, cancel := context.WithCancel(context.Background())
	w := &workspace{
		api: newAPI(who.APIBase, who.Token, who.Cookie), who: who, out: out,
		ctx: ctx, cancel: cancel,
		users: map[string]wireUser{}, asking: map[string]chan struct{}{}, lookups: make(chan struct{}, 8),
		seen: map[string]uint64{}, screen: map[string]bool{},
		missed: map[string]time.Time{},
		stop:   make(chan struct{}),
	}
	w.q = newQueue(func(ctx context.Context, name string, data interface{}) error {
		return w.out.emitWhile(ctx, name, data)
	})
	go w.q.run(ctx)
	return w
}

func (w *workspace) call(ctx context.Context, method string, form url.Values, out interface{}) error {
	return w.api.call(ctx, method, form, out)
}

// form builds a request from pairs. A pair with nothing in it is left out.
func form(pairs ...string) url.Values {
	v := url.Values{}
	for i := 0; i+1 < len(pairs); i += 2 {
		if pairs[i+1] != "" {
			v.Set(pairs[i], pairs[i+1])
		}
	}
	return v
}

// ---- people ----

var mention = regexp.MustCompile(`<@([UW][A-Z0-9]+)`)

// meet keeps a user and tells the UI about them.
func (w *workspace) meet(u wireUser) {
	if u.ID == "" {
		return
	}
	w.mu.Lock()
	if w.seen == nil {
		w.seen = map[string]uint64{}
	}
	if _, had := w.users[u.ID]; !had && len(w.users) >= maxCachedUsers {
		if !w.makeRoomLocked() {
			// everybody left is on the screen. somebody the interface is drawing is worth
			// more than somebody it might ask for next, and a person not kept costs one
			// lookup when they are asked about. the map does not grow either way.
			w.mu.Unlock()
			w.emit("user_upsert", obj{"user": u})
			return
		}
	}
	// a presence we already know is not wiped by an update that does not carry one: the socket
	// sends presence as its own event, and losing it here would empty a person every time they
	// edited their name.
	if was, had := w.users[u.ID]; had && u.Presence == "" {
		u.Presence = was.Presence
	}
	w.tick++
	w.users[u.ID] = u
	w.seen[u.ID] = w.tick
	delete(w.missed, u.ID) // arrived by another route, so an old miss must not hold them back
	w.mu.Unlock()
	w.emit("user_upsert", obj{"user": u})
}

// keepPresence keeps a presence change on the person it is about, so a directory read after a
// reconnect says who is around instead of nothing until each person is asked for one at a time.
// somebody not met yet is not created here: presence arrives for the people on screen, and a record
// made from a presence event alone would be a name nobody has.
func (w *workspace) keepPresence(userID, presence string) {
	if userID == "" || presence == "" {
		return
	}
	w.mu.Lock()
	if u, had := w.users[userID]; had {
		u.Presence = presence
		w.users[userID] = u
	}
	w.mu.Unlock()
}

// makeRoomLocked drops the person who has gone longest without being used and is not on the
// screen, and says whether it found one. false means everybody held is being drawn, which is
// the one case where the newcomer is not kept rather than somebody on screen being taken.
func (w *workspace) makeRoomLocked() bool {
	oldest := ""
	var when uint64
	for id, at := range w.seen {
		if w.screen[id] {
			continue
		}
		if oldest == "" || at < when {
			oldest, when = id, at
		}
	}
	if oldest == "" {
		return false
	}
	delete(w.users, oldest)
	delete(w.seen, oldest)
	return true
}

// screenOn records who the answer being built is drawing. The interface draws what the sidecar
// last answered, so this is as close as the sidecar gets to knowing what is on screen without
// the interface telling it, and eviction never takes one of these.
func (w *workspace) screenOn(ids ...string) {
	if len(ids) == 0 {
		return
	}
	screen := make(map[string]bool, len(ids))
	for _, id := range ids {
		if id != "" {
			screen[id] = true
		}
	}
	w.mu.Lock()
	w.screen = screen
	w.mu.Unlock()
}

// public is the session as the UI may see it, with the last close code riding along when
// there is one: it is the only evidence a real run can give about which codes Slack uses for
// a session it has revoked.
func (w *workspace) public(state string) wireSession {
	out := w.who.public(state)
	w.mu.Lock()
	out.Close, out.CloseText = w.close, w.closeText
	w.mu.Unlock()
	return out
}

// forget records that a person could not be fetched, for a while. Without it every page
// that names them asks again: one call each, on a workspace where a page is drawn every
// few seconds.
func (w *workspace) forget(id string) {
	w.mu.Lock()
	defer w.mu.Unlock()
	if w.missed == nil {
		w.missed = map[string]time.Time{}
	}
	if len(w.missed) >= maxCachedUsers {
		// full is forgotten whole rather than by a rule nobody can predict: they are asked
		// for again, which is what would have happened anyway
		w.missed = map[string]time.Time{}
	}
	w.missed[id] = time.Now()
}

func (w *workspace) user(id string) (wireUser, bool) {
	w.mu.Lock()
	defer w.mu.Unlock()
	u, ok := w.users[id]
	if ok {
		// a read is a use: whoever is asked about is being drawn or about to be
		if w.seen == nil {
			w.seen = map[string]uint64{}
		}
		w.tick++
		w.seen[id] = w.tick
	}
	return u, ok
}

// know looks up everybody in ids who has not been met. It waits a moment for
// the answers; the ones that take longer arrive by themselves.
func (w *workspace) know(ids ...string) {
	var waits []chan struct{}
	w.mu.Lock()
	for _, id := range ids {
		if id == "" {
			continue
		}
		if _, ok := w.users[id]; ok {
			continue
		}
		if when, missed := w.missed[id]; missed && time.Since(when) < lookAgain {
			continue
		}
		done, already := w.asking[id]
		if !already {
			done = make(chan struct{})
			w.asking[id] = done
			go w.look(id, done)
		}
		waits = append(waits, done)
	}
	w.mu.Unlock()
	if len(waits) == 0 {
		return
	}
	late := time.NewTimer(nameWait)
	defer late.Stop()
	for _, done := range waits {
		select {
		case <-done:
		case <-late.C:
			return
		case <-w.ctx.Done():
			return
		}
	}
}

func (w *workspace) look(id string, done chan struct{}) {
	defer func() {
		w.mu.Lock()
		delete(w.asking, id)
		w.mu.Unlock()
		close(done)
	}()
	select {
	case w.lookups <- struct{}{}:
	case <-w.ctx.Done():
		return
	}
	defer func() { <-w.lookups }()
	ctx, cancel := context.WithTimeout(w.ctx, 20*time.Second)
	defer cancel()
	for range 3 {
		u, err := w.fetchUser(ctx, id)
		var limited *rateLimit
		if errors.As(err, &limited) {
			select {
			case <-time.After(time.Duration(limited.seconds) * time.Second):
				continue
			case <-ctx.Done():
				return
			}
		}
		if err == nil {
			w.meet(u)
		} else if w.ctx.Err() == nil {
			// a page that names this person must not ask again on the next one
			w.forget(id)
		}
		return
	}
}

func (w *workspace) fetchUser(ctx context.Context, id string) (wireUser, error) {
	var got struct {
		User slackUser `json:"user"`
	}
	err := w.call(ctx, "users.info", form("user", id), &got)
	return got.User.wire(), err
}

// people is everybody a page of messages names.
func people(messages []wireMessage) []string {
	seen := map[string]bool{}
	var ids []string
	add := func(id string) {
		if id != "" && !seen[id] {
			seen[id] = true
			ids = append(ids, id)
		}
	}
	for _, m := range messages {
		add(m.UserID)
		for _, found := range mention.FindAllStringSubmatch(m.Text, -1) {
			add(found[1])
		}
		for i, id := range m.ReplyUsers {
			if i < 3 {
				add(id)
			}
		}
		for _, r := range m.Reactions {
			for i, id := range r.Users {
				if i < 6 {
					add(id)
				}
			}
		}
	}
	return ids
}
