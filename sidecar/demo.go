package main

// A Slack that is not Slack: enough of its web api and its socket, on this
// machine only, to use oblak without an account and to test the whole way from
// a command to what comes back. Nothing here is ever sent anywhere, and all of
// it is gone when the process ends.

import (
	"encoding/json"
	"fmt"
	"image"
	"image/color"
	"image/png"
	"io"
	"net"
	"net/http"
	"net/url"
	"slices"
	"strconv"
	"strings"
	"sync"
	"time"

	"github.com/gorilla/websocket"
)

const demoToken = "xoxc-demo"

type demoReaction struct {
	Name  string   `json:"name"`
	Count int      `json:"count"`
	Users []string `json:"users"`
}

type demoMsg struct {
	Type        string         `json:"type"`
	Subtype     string         `json:"subtype,omitempty"`
	TS          string         `json:"ts"`
	ThreadTS    string         `json:"thread_ts,omitempty"`
	User        string         `json:"user,omitempty"`
	Username    string         `json:"username,omitempty"`
	Text        string         `json:"text"`
	ClientID    string         `json:"client_msg_id,omitempty"`
	ReplyCount  int            `json:"reply_count,omitempty"`
	ReplyUsers  []string       `json:"reply_users,omitempty"`
	Reactions   []demoReaction `json:"reactions,omitempty"`
	Files       []obj          `json:"files,omitempty"`
	Attachments []obj          `json:"attachments,omitempty"`
	Blocks      []obj          `json:"blocks,omitempty"`
	Edited      obj            `json:"edited,omitempty"`
	PinnedTo    []string       `json:"pinned_to,omitempty"`
	Subscribed  bool           `json:"subscribed,omitempty"`
}

type demoChannel struct {
	id, name, user, topic, purpose, read string
	private, group, member, archived     bool
	closed, muted, star                  bool
	notify                               string
	mentions                             int
	members                              []string
	msgs                                 []*demoMsg
	bookmarks                            []obj
}

type demoSlack struct {
	team, name string
	other      *demoSlack // a second workspace, for having two
	words      string     // its keywords
	deaf       bool       // it no longer takes the session
	limited    string     // a method it says to wait with
	mu         sync.Mutex
	srv        *http.Server
	base       string
	talks      bool // the people in it answer
	quit       chan struct{}
	last       int64
	next       int
	users      []obj
	channels   []*demoChannel
	drafts     []obj
	saved      []obj
	scheduled  []obj
	reminders  []obj
	files      []obj
	uploads    map[string]obj
	blobs      map[string][]byte // what went up, so a download of it is those bytes
	mimes      map[string]string
	sockets    map[*websocket.Conn]*sync.Mutex
	snooze     int64
}

const demoMe = "U4"

func startDemo(talks bool) (*demoSlack, error) {
	d, err := startWorkspace("T1", "oblak demo", talks)
	if err != nil {
		return nil, err
	}
	if d.other, err = startWorkspace("T2", "allotment club", talks); err != nil {
		d.close()
		return nil, err
	}
	return d, nil
}

func startWorkspace(team, name string, talks bool) (*demoSlack, error) {
	ln, err := net.Listen("tcp", "127.0.0.1:0")
	if err != nil {
		return nil, err
	}
	d := &demoSlack{
		team: team, name: name, words: "ferry",
		base: "http://" + ln.Addr().String(), talks: talks, quit: make(chan struct{}),
		uploads: map[string]obj{}, blobs: map[string][]byte{}, mimes: map[string]string{},
		sockets: map[*websocket.Conn]*sync.Mutex{},
	}
	if team == "T1" {
		d.furnish()
	} else {
		d.furnishClub()
	}
	mux := http.NewServeMux()
	mux.HandleFunc("/api/", d.serveAPI)
	mux.HandleFunc("/upload/", d.serveUpload)
	mux.HandleFunc("/file/", d.serveFile)
	mux.HandleFunc("/", d.serveSocket)
	d.srv = &http.Server{Handler: mux, ReadHeaderTimeout: 10 * time.Second}
	go func() { _ = d.srv.Serve(ln) }()
	if talks {
		go d.chatter()
	}
	return d, nil
}

func (d *demoSlack) close() {
	close(d.quit)
	_ = d.srv.Close()
	if d.other != nil {
		d.other.close()
	}
}

func (d *demoSlack) session() session {
	return session{
		TeamID: d.team, TeamName: d.name, TeamDomain: "demo", APIBase: d.base + "/api/",
		UserID: demoMe, UserName: "you", Token: demoToken, Cookie: "d=demo",
		sockets: "ws" + strings.TrimPrefix(d.base, "http"),
	}
}

func (d *demoSlack) wire(k *client) {
	k.load = func() []session { return []session{d.session(), d.other.session()} }
}

// ---- what is in it ----

func demoUser(id, name, real, title, emoji, status string) obj {
	return obj{"id": id, "name": name, "tz": "Europe/London", "tz_offset": 0, "profile": obj{
		"real_name": real, "display_name": name, "title": title, "status_emoji": emoji, "status_text": status,
		"email": name + "@example.com",
	}}
}

// furnishClub is the second workspace: small, and somebody in it wants something.
func (d *demoSlack) furnishClub() {
	now := time.Now().Unix()
	at := func(ago int64) string { return fmt.Sprintf("%d.%06d", now-ago, 100+ago%7) }
	d.users = []obj{
		demoUser("U1", "ines", "Ines Duarte", "Plot 7", ":tomato:", "in the greenhouse"),
		demoUser("U2", "marek", "Marek Zielinski", "Plot 12", "", ""),
		demoUser(demoMe, "you", "You", "Plot 9", "", ""),
	}
	msg := func(ago int64, user, text string) *demoMsg {
		return &demoMsg{Type: "message", TS: at(ago), User: user, Text: text}
	}
	everyone := []string{"U1", "U2", demoMe}
	d.channels = []*demoChannel{
		{id: "K1", name: "watering", topic: "whose turn it is", member: true, members: everyone, mentions: 1, read: at(9000),
			msgs: []*demoMsg{msg(90000, "U2", "did plots 1 to 6 this morning"), msg(8000, "U1", "<@U4> can you take tomorrow? :droplet:")}},
		{id: "K2", name: "seed-swap", topic: "take one, leave one", member: true, members: everyone, read: at(1),
			msgs: []*demoMsg{msg(70000, "U1", "too many courgettes. again")}},
		{id: "D91", user: "U1", member: true, read: at(1), msgs: []*demoMsg{msg(50000, "U1", "the gate code changed, ask me")}},
	}
}

func (d *demoSlack) furnish() {
	now := time.Now().Unix()
	d.users = []obj{
		demoUser("U1", "alice", "Alice Marsh", "Design", ":palm_tree:", "back on monday"),
		demoUser("U2", "bob", "Bob Tan", "Infrastructure", "", ""),
		demoUser("U3", "carol", "Carol Reyes", "Writes things down", ":headphones:", "focusing"),
		demoUser(demoMe, "you", "You", "", "", ""),
		demoUser("U5", "dev_null", "Dev Null", "Sidecars", "", ""),
	}
	bot := demoUser("U6", "deploybot", "Deploybot", "", "", "")
	bot["is_bot"] = true
	d.users = append(d.users, bot)
	everyone := []string{"U1", "U2", "U3", demoMe, "U5"}

	at := func(ago int64) string { return fmt.Sprintf("%d.%06d", now-ago, 100+ago%7) }
	msg := func(ago int64, user, text string) *demoMsg {
		return &demoMsg{Type: "message", TS: at(ago), User: user, Text: text}
	}
	with := func(m *demoMsg, names ...string) *demoMsg {
		for i, name := range names {
			users := everyone[:1+(i+1)%3]
			if i == 0 {
				users = []string{"U1", demoMe}
			}
			m.Reactions = append(m.Reactions, demoReaction{name, len(users), slices.Clone(users)})
		}
		return m
	}
	d.files = []obj{{
		"id": "F1", "name": "harbour.png", "mimetype": "image/png", "size": 48213, "original_w": 320, "original_h": 200,
		"thumb_360": d.base + "/file/F1.png", "url_private_download": d.base + "/file/F1.png", "user": "U1", "created": now - 5000,
	}, {
		"id": "F2", "name": "notes.txt", "mimetype": "text/plain", "size": 62,
		"url_private_download": d.base + "/file/F2.txt", "user": "U5", "created": now - 90000,
	}}

	general := &demoChannel{id: "C2", name: "general", topic: "everything that has no channel of its own", member: true, members: everyone, mentions: 1}
	root := msg(7200, "U1", "morning all :wave: who is about today?")
	root.ReplyCount, root.ReplyUsers, root.ThreadTS, root.Subscribed = 3, []string{"U2", "U3", demoMe}, root.TS, true
	reply := func(ago int64, user, text string) *demoMsg {
		m := msg(ago, user, text)
		m.ThreadTS = root.TS
		return m
	}
	pinned := with(msg(90000, "U5", "rewrote the sidecar's socket loop last night. it backs off now instead of hammering"), "tada", "rocket")
	pinned.PinnedTo = []string{"C2"}
	picture := with(msg(5000, "U1", "the harbour, from the ferry"), "heart", "heart_eyes", "flag-pt")
	picture.Files = []obj{d.files[0]}
	deploy := msg(1500, "", "")
	deploy.Subtype, deploy.Username = "bot_message", "deploybot"
	deploy.Blocks = []obj{{"type": "section", "text": obj{"type": "mrkdwn", "text": ":white_check_mark: *web* is live, `4f1c9e2` by <@U2>"}}}
	notes := with(msg(89000, "U5", "notes are in <https://example.com/notes/socket|the write-up>"), "eyes", "+1::skin-tone-4", "party-parrot")
	notes.Files = []obj{d.files[1]}
	general.msgs = []*demoMsg{
		pinned, notes, with(msg(86000, "U3", "that explains why it stopped dropping me on the train :sweat_smile:"), "joy"),
		root, reply(7100, "U2", "morning"), reply(7000, "U3", "is it though :coffee:"), with(reply(6900, demoMe, "it is somewhere"), "joy"),
		picture,
		msg(3600, "U2", "three things before lunch:\n• the *cache* is bounded now\n• `history` pages by timestamp\n• ~the old poller~ is gone\n&gt; and nobody noticed\n```\nfor frame in socket {\n    apply(frame)\n}\n```"),
		deploy,
		with(msg(700, "U3", "<@U4> can you look at the release notes when you have a minute? :warning: they are long"), "warning", "eyes"),
		msg(600, "U3", "<!here> lunch is at one :pizza:"),
	}
	general.read = at(1400)
	general.bookmarks = []obj{{"id": "Bk1", "title": "Handbook", "link": "https://example.com/handbook", "emoji": ":book:"}}

	d.channels = []*demoChannel{
		general,
		{id: "C1", name: "pxl", topic: "pixels, and what to do with them", member: true, star: true, members: everyone[:4],
			msgs: []*demoMsg{msg(200000, "U1", "new icons are up"), with(msg(190000, demoMe, "they look sharp"), "sparkles")}, read: at(1)},
		{id: "C3", name: "announcements", topic: "read only, more or less", member: true, members: everyone,
			msgs: []*demoMsg{msg(180000, "U2", "<!channel> the office is closed on friday"), msg(9000, "U2", "and it is open again on monday")}, read: at(10000)},
		{id: "C4", name: "leads", private: true, member: true, members: []string{"U1", "U2", demoMe},
			msgs: []*demoMsg{msg(40000, "U1", "agenda is in the usual place")}, read: at(1)},
		{id: "C5", name: "random", topic: "", member: true, muted: true, members: everyone,
			msgs: []*demoMsg{with(msg(30000, "U5", "there is a heron on the roof"), "bird", "eyes")}, read: at(40000)},
		{id: "C8", name: "gardening", topic: "", purpose: "what is growing on the balcony", members: []string{"U1", "U3"},
			msgs: []*demoMsg{msg(50000, "U3", "tomatoes: up")}},
		{id: "C9", name: "help-desk", purpose: "ask here first", members: []string{"U2", "U5"}},
		{id: "D1", user: "U1", member: true, msgs: []*demoMsg{msg(20000, "U1", "did you see the harbour picture?"), msg(400, "U1", "also, are we still on for four?")}, read: at(1000), mentions: 1},
		{id: "D2", user: "U2", member: true, msgs: []*demoMsg{msg(70000, demoMe, "thanks for the fix"), msg(69000, "U2", "any time")}, read: at(1)},
		{id: "D5", user: "U6", member: true, msgs: []*demoMsg{msg(1500, "U6", "web is live")}, read: at(1)},
		{id: "G1", name: "mpdm-alice--carol--you-1", group: true, member: true, members: []string{"U1", "U3", demoMe},
			msgs: []*demoMsg{msg(60000, "U3", "draft two is in the folder")}, read: at(1)},
	}
}

// ---- its socket ----

func (d *demoSlack) serveSocket(rw http.ResponseWriter, r *http.Request) {
	if r.URL.Query().Get("token") != demoToken {
		http.Error(rw, "no", http.StatusForbidden)
		return
	}
	up := websocket.Upgrader{CheckOrigin: func(*http.Request) bool { return true }}
	c, err := up.Upgrade(rw, r, nil)
	if err != nil {
		return
	}
	d.mu.Lock()
	d.sockets[c] = &sync.Mutex{}
	d.mu.Unlock()
	d.tell(obj{"type": "hello"})
	defer func() {
		d.mu.Lock()
		delete(d.sockets, c)
		d.mu.Unlock()
		c.Close()
	}()
	for {
		var in struct {
			Type string   `json:"type"`
			IDs  []string `json:"ids"`
		}
		if c.ReadJSON(&in) != nil {
			return
		}
		if in.Type == "presence_sub" {
			d.tell(obj{"type": "presence_change", "presence": "active", "users": []string{"U1", "U2", "U6"}})
			d.tell(obj{"type": "presence_change", "presence": "away", "user": "U3"})
		}
	}
}

// tell sends a frame to every socket. Not to be called with the lock held.
func (d *demoSlack) tell(v obj) {
	d.mu.Lock()
	to := map[*websocket.Conn]*sync.Mutex{}
	for c, m := range d.sockets {
		to[c] = m
	}
	b, _ := json.Marshal(v) // what is told is how it was when it was told
	d.mu.Unlock()
	for c, m := range to {
		m.Lock()
		_ = c.SetWriteDeadline(time.Now().Add(5 * time.Second))
		_ = c.WriteMessage(websocket.TextMessage, b)
		m.Unlock()
	}
}

// post puts a message in a channel and tells everybody.
func (d *demoSlack) post(ch *demoChannel, m *demoMsg) *demoMsg {
	d.mu.Lock()
	now := max(time.Now().UnixMicro(), d.last+1)
	d.last = now
	m.Type, m.TS = "message", fmt.Sprintf("%d.%06d", now/1e6, now%1e6)
	ch.msgs = append(ch.msgs, m)
	var root *demoMsg
	if m.ThreadTS != "" {
		if root = ch.find(m.ThreadTS); root != nil {
			root.ThreadTS, root.ReplyCount = root.TS, root.ReplyCount+1
			if !slices.Contains(root.ReplyUsers, m.User) {
				root.ReplyUsers = append(root.ReplyUsers, m.User)
			}
		}
	}
	if m.User == demoMe {
		ch.read = m.TS
	} else if ch.user != "" || strings.Contains(m.Text, "<@"+demoMe+">") {
		ch.mentions++
	}
	d.mu.Unlock()
	d.tellMsg(ch, m, "")
	if root != nil {
		d.tellMsg(ch, root, "message_replied")
	}
	return m
}

func (d *demoSlack) tellMsg(ch *demoChannel, m *demoMsg, subtype string) {
	d.mu.Lock()
	b, _ := json.Marshal(m)
	d.mu.Unlock()
	if subtype != "" {
		d.tell(obj{"type": "message", "subtype": subtype, "channel": ch.id, "message": json.RawMessage(b), "ts": m.TS})
		return
	}
	var v obj
	_ = json.Unmarshal(b, &v)
	v["channel"] = ch.id
	d.tell(v)
}

func (ch *demoChannel) find(ts string) *demoMsg {
	for _, m := range ch.msgs {
		if m.TS == ts {
			return m
		}
	}
	return nil
}

func (d *demoSlack) wait(t time.Duration) bool {
	select {
	case <-time.After(t):
		return true
	case <-d.quit:
		return false
	}
}

var demoAnswers = []string{
	"sounds good to me", "on it :+1:", "ha, fair :smile:", "let me check and come back to you", "that works :tada:",
	"can you put that in the thread?", "*yes*. finally", "I will have a look after lunch :sandwich:",
}

// answer is somebody in the channel writing back.
func (d *demoSlack) answer(ch *demoChannel, m *demoMsg) {
	d.mu.Lock()
	who := ch.user
	if who == "" {
		others := []string{"U1", "U2", "U3", "U5"}
		who = others[len(ch.msgs)%len(others)]
	}
	text := demoAnswers[(len(ch.msgs)+len(m.Text))%len(demoAnswers)]
	d.mu.Unlock()
	if !d.wait(700 * time.Millisecond) {
		return
	}
	d.reactAs(ch, m.TS, "eyes", who, true)
	d.tell(obj{"type": "user_typing", "channel": ch.id, "user": who, "thread_ts": m.ThreadTS})
	if d.wait(1800 * time.Millisecond) {
		d.post(ch, &demoMsg{User: who, Text: text, ThreadTS: m.ThreadTS})
	}
}

// chatter is the rest of the workspace getting on with its day.
func (d *demoSlack) chatter() {
	lines := []struct{ channel, user, text string }{
		{"C5", "U3", "the heron is back"}, {"C1", "U1", "trying a warmer orange on the icons :art:"},
		{"C2", "U2", "<@U4> build is green again :white_check_mark:"}, {"D1", "U1", "no rush on that, by the way"},
		{"C4", "U2", "numbers are in"}, {"C2", "U5", "anybody else losing the wifi? :satellite_antenna:"},
	}
	if d.team != "T1" {
		lines = lines[:0]
		lines = append(lines, struct{ channel, user, text string }{"D91", "U1", "are you around this weekend? :sunflower:"},
			struct{ channel, user, text string }{"K2", "U2", "free rhubarb by the shed"})
	}
	for i := 0; d.wait(25 * time.Second); i++ {
		l := lines[i%len(lines)]
		if ch := d.channel(l.channel); ch != nil {
			d.tell(obj{"type": "user_typing", "channel": ch.id, "user": l.user})
			if d.wait(2 * time.Second) {
				d.post(ch, &demoMsg{User: l.user, Text: l.text})
			}
		}
	}
}

func (d *demoSlack) channel(id string) *demoChannel {
	d.mu.Lock()
	defer d.mu.Unlock()
	return d.at(id)
}

func (d *demoSlack) at(id string) *demoChannel {
	for _, ch := range d.channels {
		if ch.id == id {
			return ch
		}
	}
	return nil
}

func (d *demoSlack) reactAs(ch *demoChannel, ts, name, user string, on bool) string {
	d.mu.Lock()
	m := ch.find(ts)
	if m == nil {
		d.mu.Unlock()
		return "message_not_found"
	}
	at := slices.IndexFunc(m.Reactions, func(r demoReaction) bool { return r.Name == name })
	has := at >= 0 && slices.Contains(m.Reactions[at].Users, user)
	switch {
	case on && has:
		d.mu.Unlock()
		return "already_reacted"
	case !on && !has:
		d.mu.Unlock()
		return "no_reaction"
	case on && at < 0:
		m.Reactions = append(m.Reactions, demoReaction{name, 1, []string{user}})
	case on:
		m.Reactions[at].Users = append(m.Reactions[at].Users, user)
		m.Reactions[at].Count++
	default:
		r := &m.Reactions[at]
		r.Users = slices.DeleteFunc(r.Users, func(u string) bool { return u == user })
		if r.Count--; r.Count <= 0 {
			m.Reactions = slices.Delete(m.Reactions, at, at+1)
		}
	}
	d.mu.Unlock()
	kind := "reaction_added"
	if !on {
		kind = "reaction_removed"
	}
	d.tell(obj{"type": kind, "user": user, "reaction": name, "item": obj{"type": "message", "channel": ch.id, "ts": ts}})
	return ""
}

// ---- its files ----

func (d *demoSlack) allowed(r *http.Request) bool {
	return r.Header.Get("Authorization") == "Bearer "+demoToken
}

func (d *demoSlack) serveFile(rw http.ResponseWriter, r *http.Request) {
	if !d.allowed(r) {
		rw.Header().Set("Content-Type", "text/html")
		_, _ = rw.Write([]byte("<html>sign in</html>"))
		return
	}
	// an upload comes back as the bytes that went up, not as a picture of something else
	if id := strings.TrimPrefix(r.URL.Path, "/file/"); id != r.URL.Path {
		d.mu.Lock()
		body, ok := d.blobs[id]
		mime := d.mimes[id]
		d.mu.Unlock()
		if ok {
			if mime == "" {
				mime = "application/octet-stream"
			}
			rw.Header().Set("Content-Type", mime)
			_, _ = rw.Write(body)
			return
		}
	}
	if strings.HasSuffix(r.URL.Path, ".txt") {
		rw.Header().Set("Content-Type", "text/plain")
		_, _ = rw.Write([]byte("back off, then try again.\nnever hammer.\nsay so when it breaks.\n"))
		return
	}
	// a harbour at dusk: sky, sun, water
	img := image.NewRGBA(image.Rect(0, 0, 320, 200))
	for y := range 200 {
		for x := range 320 {
			c := color.RGBA{uint8(40 + y), uint8(50 + y/2), uint8(110 - y/4), 255}
			if dx, dy := x-220, y-95; dx*dx+dy*dy < 900 {
				c = color.RGBA{255, 214, 130, 255}
			}
			if y > 120 {
				c = color.RGBA{20, uint8(60 + (x*7+y*13)%24), uint8(90 + (y-120)/2), 255}
				if x > 200 && x < 240 && (y/3)%2 == 0 {
					c = color.RGBA{235, 180, 110, 255}
				}
			}
			img.Set(x, y, c)
		}
	}
	rw.Header().Set("Content-Type", "image/png")
	_ = png.Encode(rw, img)
}

func (d *demoSlack) serveUpload(rw http.ResponseWriter, r *http.Request) {
	id := strings.TrimPrefix(r.URL.Path, "/upload/")
	body, _ := io.ReadAll(io.LimitReader(r.Body, 8*1024*1024))
	d.mu.Lock()
	defer d.mu.Unlock()
	f, ok := d.uploads[id]
	if !ok {
		http.NotFound(rw, r)
		return
	}
	f["size"] = len(body)
	d.blobs[id] = body
}

// ---- its web api ----

func (d *demoSlack) serveAPI(rw http.ResponseWriter, r *http.Request) {
	_ = r.ParseForm()
	out, code := obj{}, "invalid_auth"
	method := strings.TrimPrefix(r.URL.Path, "/api/")
	d.mu.Lock()
	deaf, limited := d.deaf, d.limited == method
	d.mu.Unlock()
	if limited {
		rw.Header().Set("Retry-After", "0")
		rw.WriteHeader(http.StatusTooManyRequests)
		return
	}
	if r.Form.Get("token") == demoToken && !deaf {
		out, code = d.api(method, r.Form)
	}
	if out == nil {
		out = obj{}
	}
	out["ok"] = code == ""
	if code != "" {
		out["error"] = code
	}
	rw.Header().Set("Content-Type", "application/json")
	d.mu.Lock()
	b, _ := json.Marshal(out)
	d.mu.Unlock()
	_, _ = rw.Write(b)
}

func (d *demoSlack) describe(ch *demoChannel) obj {
	return obj{
		"id": ch.id, "name": ch.name, "user": ch.user, "is_im": ch.user != "", "is_mpim": ch.group, "is_private": ch.private,
		"is_member": ch.member, "is_archived": ch.archived, "is_open": !ch.closed, "num_members": len(ch.members),
		"member_count": len(ch.members), "topic": obj{"value": ch.topic}, "purpose": obj{"value": ch.purpose}, "last_read": ch.read,
	}
}

func (d *demoSlack) person(id string) obj {
	for _, u := range d.users {
		if u["id"] == id {
			return u
		}
	}
	return nil
}

// page cuts a list into the page a request asked for, the way Slack's cursor does: the cursor
// is opaque to the caller and is an offset here, and it is empty when the list is finished.
// Slack's docs for conversations.list, users.list and conversations.members all say the
// answer carries `response_metadata.next_cursor`, and a fake that never sends one cannot show
// a caller that stopped paging.
func page[T any](all []T, f url.Values, limit int) ([]T, string) {
	start := 0
	if c := f.Get("cursor"); c != "" {
		if n, err := strconv.Atoi(c); err == nil && n > 0 {
			start = n
		}
	}
	if start > len(all) {
		start = len(all)
	}
	end := start + limit
	next := ""
	if end < len(all) {
		next = strconv.Itoa(end)
	} else {
		end = len(all)
	}
	return all[start:end], next
}

// ---- what is a guess ----
//
// Everything else in this file is answered from Slack's own method docs, and a wrong shape
// here is a wrong test: conversations.history, conversations.replies, conversations.list,
// conversations.members, conversations.info, users.list, users.info, users.getPresence,
// dnd.info, chat.postMessage, chat.update, chat.delete, chat.getPermalink,
// chat.scheduleMessage, chat.scheduledMessages.list, chat.deleteScheduledMessage,
// reactions.add, reactions.remove, pins.add, pins.remove, pins.list, files.list, files.info,
// files.getUploadURLExternal, files.completeUploadExternal, usergroups.list, reminders.add,
// reminders.list, reminders.complete, auth.test, stars.add, stars.remove,
// users.profile.set, users.prefs.set, users.setPresence, dnd.setSnooze, dnd.endSnooze,
// emoji.list, conversations.open, conversations.create, conversations.invite,
// conversations.kick, conversations.close, conversations.rename, conversations.setTopic,
// conversations.setPurpose, conversations.archive, conversations.join, conversations.leave.
//
// These are **not** in Slack's public docs and are guesses, shaped from what this client
// reads: client.userBoot, client.counts, search.modules, search.messages and search.files,
// channels, people, subscriptions.thread.getView and .add/.remove/.mark, saved.list and
// .add/.update/.delete, bookmarks.list and .add/.remove, users.channelSections.list,
// chat.command, commands.list, and drafts.list and .create/.delete. A guess that is wrong
// makes a test pass against a Slack that does not exist. The first real workspace settles
// each one, and docs/audits.md 37.4 lists the ones that matter first.
//
// Read field by field against those docs on 1 Jan, and the documented answers carry every
// field this client reads, with one exception that costs nothing: conversations.list does
// not put `last_read` on a channel, and the client only takes it as an override on top of
// client.counts, so a real workspace and this fake behave the same way. The message object
// here carries reply_count, reply_users, client_msg_id, subscribed, last_read and pinned_to,
// which the docs' example answer does not show; that example is one plain message, so it
// settles none of them and they stay unverified rather than fixed. files.list pages with
// `paging` (count, total, page, pages) and has no cursor, which is why this fake answers one.

func (d *demoSlack) api(method string, f url.Values) (obj, string) {
	id := f.Get("channel")
	if id == "" {
		id = f.Get("channel_id")
	}
	ch := d.channel(id)
	switch method { // these need a channel
	case "conversations.history", "conversations.replies", "conversations.info", "conversations.mark", "conversations.join",
		"conversations.leave", "conversations.setTopic", "conversations.setPurpose", "conversations.rename",
		"conversations.archive", "conversations.members", "conversations.invite", "conversations.kick", "conversations.close",
		"chat.postMessage", "chat.update", "chat.delete", "chat.scheduleMessage", "chat.command", "chat.getPermalink",
		"reactions.add", "reactions.remove", "pins.add", "pins.remove", "pins.list", "bookmarks.list", "bookmarks.add", "bookmarks.remove":
		if ch == nil {
			return nil, "channel_not_found"
		}
	}
	// these tell the room about it, so they take the lock themselves
	switch method {
	case "chat.postMessage":
		if strings.TrimSpace(f.Get("text")) == "" {
			return nil, "no_text"
		}
		if !ch.member {
			return nil, "not_in_channel"
		}
		m := &demoMsg{User: demoMe, Text: f.Get("text"), ThreadTS: f.Get("thread_ts"), ClientID: f.Get("client_msg_id")}
		if f.Get("reply_broadcast") != "" {
			m.Subtype = "thread_broadcast"
		}
		d.post(ch, m)
		if d.talks {
			go d.answer(ch, m)
		}
		return obj{"channel": ch.id, "ts": m.TS, "message": m}, ""
	case "chat.update", "chat.delete":
		d.mu.Lock()
		m := ch.find(f.Get("ts"))
		switch {
		case m == nil:
			d.mu.Unlock()
			return nil, "message_not_found"
		case m.User != demoMe:
			d.mu.Unlock()
			return nil, map[string]string{"chat.update": "cant_update_message", "chat.delete": "cant_delete_message"}[method]
		}
		if method == "chat.update" {
			// the edit's own time, not the message's: slack puts when it was edited in edited.ts
			now := time.Now().UnixMicro()
			edited := fmt.Sprintf("%d.%06d", now/1e6, now%1e6)
			m.Text, m.Edited = f.Get("text"), obj{"user": demoMe, "ts": edited}
			d.mu.Unlock()
			d.tellMsg(ch, m, "message_changed")
			return obj{"ts": m.TS}, ""
		}
		ch.msgs = slices.DeleteFunc(ch.msgs, func(x *demoMsg) bool { return x == m })
		d.mu.Unlock()
		d.tell(obj{"type": "message", "subtype": "message_deleted", "channel": ch.id, "deleted_ts": m.TS, "ts": m.TS})
		return nil, ""
	case "reactions.add", "reactions.remove":
		return nil, d.reactAs(ch, f.Get("timestamp"), f.Get("name"), demoMe, method == "reactions.add")
	case "chat.command":
		if f.Get("command") == "/shrug" {
			d.post(ch, &demoMsg{User: demoMe, Text: strings.TrimSpace(f.Get("text") + ` ¯\_(ツ)_/¯`)})
			return nil, ""
		}
		return obj{"response": "the demo has no " + f.Get("command")}, ""
	case "files.completeUploadExternal":
		var ids []struct{ ID string }
		_ = json.Unmarshal([]byte(f.Get("files")), &ids)
		m := &demoMsg{User: demoMe, Text: f.Get("initial_comment"), ThreadTS: f.Get("thread_ts"), Subtype: "file_share"}
		d.mu.Lock()
		for _, one := range ids {
			if file, ok := d.uploads[one.ID]; ok {
				m.Files = append(m.Files, file)
				d.files = append(d.files, file)
				delete(d.uploads, one.ID)
			}
		}
		d.mu.Unlock()
		if ch == nil || len(m.Files) == 0 {
			return nil, "invalid_arguments"
		}
		d.post(ch, m)
		return nil, ""
	case "conversations.join", "conversations.leave", "conversations.setTopic", "conversations.archive":
		d.mu.Lock()
		switch method {
		case "conversations.join":
			if !ch.member {
				ch.member, ch.members = true, append(slices.Clone(ch.members), demoMe)
			}
		case "conversations.leave":
			ch.member = false
			ch.members = slices.DeleteFunc(slices.Clone(ch.members), func(u string) bool { return u == demoMe })
		case "conversations.setTopic":
			ch.topic = f.Get("topic")
		case "conversations.archive":
			ch.archived = true
		}
		about := d.describe(ch)
		d.mu.Unlock()
		switch method {
		case "conversations.join":
			d.tell(obj{"type": "channel_joined", "channel": about})
		case "conversations.leave":
			d.tell(obj{"type": "channel_left", "channel": ch.id})
		case "conversations.archive":
			d.tell(obj{"type": "channel_archive", "channel": ch.id})
		case "conversations.setTopic":
			d.post(ch, &demoMsg{User: demoMe, Subtype: "channel_topic", Text: "set the channel topic: " + f.Get("topic")})
		}
		return obj{"channel": about}, ""
	case "drafts.create":
		text := draftText(json.RawMessage(f.Get("blocks")))
		channel, thread := "", ""
		var dest []draftDestination
		_ = json.Unmarshal([]byte(f.Get("destinations")), &dest)
		if len(dest) > 0 {
			channel, thread = dest[0].ChannelID, dest[0].ThreadTS
		}
		if channel == "" || text == "" || f.Get("is_from_composer") == "" {
			return nil, "invalid_arguments"
		}
		d.mu.Lock()
		d.next++
		one := obj{"id": fmt.Sprintf("DR%d", d.next), "channel_id": channel, "text": text,
			"date_created": time.Now().Unix(), "date_updated": time.Now().Unix()}
		if thread != "" {
			one["thread_ts"] = thread
		}
		d.drafts = append(d.drafts, one)
		d.mu.Unlock()
		return obj{"draft": one}, ""
	case "drafts.list":
		d.mu.Lock()
		all := make([]obj, len(d.drafts))
		copy(all, d.drafts)
		d.mu.Unlock()
		return obj{"drafts": all}, ""
	case "drafts.delete":
		id := f.Get("draft_id")
		d.mu.Lock()
		found := false
		for i, one := range d.drafts {
			if one["id"] == id {
				d.drafts = append(d.drafts[:i], d.drafts[i+1:]...)
				found = true
				break
			}
		}
		d.mu.Unlock()
		if !found {
			return nil, "draft_not_found"
		}
		return obj{}, ""
	case "users.profile.set":
		var p obj
		_ = json.Unmarshal([]byte(f.Get("profile")), &p)
		d.mu.Lock()
		me := d.person(demoMe)
		for k, v := range p {
			me["profile"].(obj)[k] = v
		}
		d.mu.Unlock()
		d.tell(obj{"type": "user_change", "user": me})
		return nil, ""
	case "users.prefs.set":
		if f.Get("name") != "highlight_words" {
			return nil, "invalid_name"
		}
		d.mu.Lock()
		d.words = f.Get("value")
		d.mu.Unlock()
		return nil, ""
	case "users.setPresence":
		now := "active"
		if f.Get("presence") == "away" {
			now = "away"
		}
		d.tell(obj{"type": "manual_presence_change", "presence": now})
		return nil, ""
	case "dnd.setSnooze", "dnd.endSnooze":
		n, _ := strconv.ParseInt(f.Get("num_minutes"), 10, 64)
		until := int64(0)
		if n > 0 {
			until = time.Now().Unix() + n*60
		}
		d.mu.Lock()
		d.snooze = until
		d.mu.Unlock()
		d.tell(obj{"type": "dnd_updated", "dnd_status": obj{"snooze_enabled": until > 0, "snooze_endtime": until}})
		return nil, ""
	case "stars.add", "stars.remove", "users.prefs.setNotifications":
		if ch == nil {
			return nil, "channel_not_found"
		}
		d.mu.Lock()
		switch {
		case method != "users.prefs.setNotifications":
			ch.star = method == "stars.add"
		case f.Get("name") == "muted":
			ch.muted = f.Get("value") == "true"
		case f.Get("value") == "default":
			ch.notify = ""
		default:
			ch.notify = f.Get("value")
		}
		d.mu.Unlock()
		// a star is told about, and says what was starred. a notification preference is not a
		// star: slack pushes no event for one, so neither does this.
		switch method {
		case "stars.add":
			d.tell(obj{"type": "star_added", "item": obj{"type": "channel", "channel": ch.id}})
		case "stars.remove":
			d.tell(obj{"type": "star_removed", "item": obj{"type": "channel", "channel": ch.id}})
		}
		return nil, ""
	}
	d.mu.Lock()
	defer d.mu.Unlock()
	return d.look(method, ch, f)
}

// whenOf is a message's ts as unix seconds.
func whenOf(ts string) int64 {
	n, _ := strconv.ParseInt(strings.SplitN(ts, ".", 2)[0], 10, 64)
	return n
}

// dayOf is a search date like 2026-12-01 as unix seconds, or 0 when it is not one.
func dayOf(text string) int64 {
	t, err := time.Parse("2006-01-02", text)
	if err != nil {
		return 0
	}
	return t.Unix()
}

// look is every method that only reads, or that nobody else hears about.
func (d *demoSlack) look(method string, ch *demoChannel, f url.Values) (obj, string) {
	limit, _ := strconv.Atoi(f.Get("limit"))
	if limit <= 0 {
		limit = 100
	}
	query := strings.ToLower(f.Get("query"))
	switch method {
	case "auth.test":
		return obj{"team_id": d.team, "team": d.name, "user_id": demoMe, "user": "you", "url": d.base + "/"}, ""
	case "client.userBoot":
		var channels, ims []obj
		starred, muted, told := []string{}, []string{}, obj{}
		for _, c := range d.channels {
			switch {
			case c.user != "":
				ims = append(ims, d.describe(c))
			case c.member:
				channels = append(channels, d.describe(c))
			}
			if c.star {
				starred = append(starred, c.id)
			}
			if c.muted {
				muted = append(muted, c.id)
			}
			if c.notify != "" {
				told[c.id] = obj{"desktop": c.notify, "muted": c.muted}
			}
		}
		all, _ := json.Marshal(obj{"channels": told, "global": obj{"global_desktop": "mentions_dms"}})
		return obj{"channels": channels, "ims": ims, "starred": starred, "subteams": obj{"self": []string{"S01"}},
			"prefs": obj{"muted_channels": strings.Join(muted, ","), "all_notifications_prefs": string(all), "highlight_words": d.words}}, ""
	case "client.counts":
		// a followed thread is unread when a reply in it is newer than the channel's read mark
		threads, mentions := false, 0
		for _, c := range d.channels {
			for _, m := range c.msgs {
				if !m.Subscribed || m.ThreadTS != m.TS {
					continue
				}
				for _, r := range c.msgs {
					if r.ThreadTS == m.TS && r.TS > c.read {
						threads = true
						if strings.Contains(r.Text, "<@"+demoMe+">") {
							mentions++
						}
					}
				}
			}
		}
		out := obj{"threads": obj{"has_unreads": threads, "mention_count": mentions}}
		for _, kind := range []string{"channels", "ims", "mpims"} {
			list := []obj{}
			for _, c := range d.channels {
				if c.member && (kind == "ims") == (c.user != "") && (kind == "mpims") == c.group {
					latest, unread := "", false
					for _, m := range c.msgs {
						if m.ThreadTS == "" || m.ThreadTS == m.TS {
							latest, unread = m.TS, m.TS > c.read
						}
					}
					list = append(list, obj{"id": c.id, "latest": latest, "last_read": c.read, "has_unreads": unread, "mention_count": c.mentions})
				}
			}
			out[kind] = list
		}
		return out, ""
	case "users.channelSections.list":
		return obj{"channel_sections": []obj{
			{"channel_section_id": "S3", "type": "direct_messages", "next_channel_section_id": "S4"},
			{"channel_section_id": "S1", "type": "stars", "next_channel_section_id": "S2"},
			{"channel_section_id": "S2", "type": "channels", "next_channel_section_id": "S3"},
			{"channel_section_id": "S4", "type": "recent_apps"},
		}}, ""
	case "search.modules":
		// private: the channel browser and the people picker ask slack's own search box first.
		// without it the demo always fell back to conversations.list, so the browser's search
		// path was never the one the demo exercised.
		var items []obj
		switch f.Get("module") {
		case "channels":
			for _, c := range d.channels {
				if c.user != "" || c.group || !strings.Contains(strings.ToLower(c.name), query) {
					continue
				}
				items = append(items, obj{"id": c.id, "name": c.name, "is_member": c.member,
					"member_count": len(c.members), "topic": obj{"value": c.topic}, "purpose": obj{"value": c.purpose}})
			}
		case "people":
			for _, u := range d.users {
				if !strings.Contains(strings.ToLower(u["name"].(string)), query) {
					continue
				}
				items = append(items, u)
			}
		default:
			return nil, "unknown_method"
		}
		if items == nil {
			items = []obj{}
		}
		return obj{"items": items}, ""
	case "conversations.history":
		var page []*demoMsg
		older := false
		up := f.Get("oldest") != "" && f.Get("latest") == ""
		for _, m := range ch.msgs {
			if m.ThreadTS != "" && m.ThreadTS != m.TS && m.Subtype != "thread_broadcast" {
				continue
			}
			if l := f.Get("latest"); l != "" && (m.TS > l || m.TS == l && f.Get("inclusive") == "") {
				continue
			}
			if o := f.Get("oldest"); o != "" && m.TS <= o {
				continue
			}
			page = append(page, m)
		}
		if len(page) > limit {
			older = true
			if up {
				page = page[:limit]
			} else {
				page = page[len(page)-limit:]
			}
		}
		slices.Reverse(page)
		return obj{"messages": page, "has_more": older}, ""
	case "conversations.replies":
		// the root comes first, then the replies in the window asked for, and a limit is a limit:
		// a fake that answers with the whole thread cannot show a caller that never pages
		root := ch.find(f.Get("ts"))
		if root == nil {
			return nil, "thread_not_found"
		}
		var replies []*demoMsg
		for _, m := range ch.msgs {
			if m.ThreadTS != root.TS || m.TS == root.TS {
				continue
			}
			if o := f.Get("oldest"); o != "" && m.TS <= o {
				continue
			}
			if l := f.Get("latest"); l != "" && m.TS >= l {
				continue
			}
			if c := f.Get("cursor"); c != "" && m.TS <= c {
				continue
			}
			replies = append(replies, m)
		}
		// the cursor is opaque to a caller, so it can be the last ts handed out
		next := ""
		if len(replies) > limit {
			replies = replies[:limit]
			next = replies[len(replies)-1].TS
		}
		page := append([]*demoMsg{root}, replies...)
		return obj{"messages": page, "has_more": next != "", "reply_count": len(replies),
			"response_metadata": obj{"next_cursor": next}}, ""
	case "conversations.info":
		return obj{"channel": d.describe(ch)}, ""
	case "conversations.mark":
		ch.read, ch.mentions = f.Get("ts"), 0
		return nil, ""
	case "conversations.members":
		who := ch.members
		if ch.user != "" {
			who = []string{ch.user, demoMe}
		}
		list, next := page(who, f, 200)
		return obj{"members": list, "response_metadata": obj{"next_cursor": next}}, ""
	case "conversations.invite":
		ch.members = append(slices.Clone(ch.members), strings.Split(f.Get("users"), ",")...)
		return obj{"channel": d.describe(ch)}, ""
	case "conversations.kick":
		ch.members = slices.DeleteFunc(slices.Clone(ch.members), func(u string) bool { return u == f.Get("user") })
		return nil, ""
	case "conversations.close":
		ch.closed = true
		return nil, ""
	case "conversations.rename":
		ch.name = f.Get("name")
		return obj{"channel": d.describe(ch)}, ""
	case "conversations.setPurpose":
		ch.purpose = f.Get("purpose")
		return nil, ""
	case "conversations.create":
		for _, c := range d.channels {
			if c.name == f.Get("name") {
				return nil, "name_taken"
			}
		}
		d.next++
		c := &demoChannel{id: fmt.Sprintf("CN%d", d.next), name: f.Get("name"), private: f.Get("is_private") == "true", member: true, members: []string{demoMe}}
		d.channels = append(d.channels, c)
		return obj{"channel": d.describe(c)}, ""
	case "conversations.open":
		who := strings.Split(f.Get("users"), ",")
		for _, c := range d.channels {
			if len(who) == 1 && c.user == who[0] {
				c.closed = false
				return obj{"channel": d.describe(c)}, ""
			}
		}
		d.next++
		c := &demoChannel{id: fmt.Sprintf("DN%d", d.next), member: true}
		if len(who) == 1 {
			c.user = who[0]
		} else {
			names := []string{}
			for _, u := range who {
				if p := d.person(u); p != nil {
					names = append(names, p["name"].(string))
				}
			}
			c.id, c.group, c.members = fmt.Sprintf("GN%d", d.next), true, append(who, demoMe)
			c.name = "mpdm-" + strings.Join(names, "--") + "-1"
		}
		d.channels = append(d.channels, c)
		return obj{"channel": d.describe(c)}, ""
	case "conversations.list":
		var list []obj
		for _, c := range d.channels {
			if c.user == "" && !c.group && !c.private && !c.archived {
				list = append(list, d.describe(c))
			}
		}
		list, next := page(list, f, 200)
		return obj{"channels": list, "response_metadata": obj{"next_cursor": next}}, ""
	case "users.list":
		list, next := page(d.users, f, 200)
		return obj{"members": list, "response_metadata": obj{"next_cursor": next}}, ""
	case "users.info":
		if u := d.person(f.Get("user")); u != nil {
			return obj{"user": u}, ""
		}
		return nil, "user_not_found"
	case "users.getPresence":
		return obj{"presence": map[bool]string{true: "away", false: "active"}[f.Get("user") == "U3"]}, ""
	case "dnd.info":
		return obj{"snooze_enabled": f.Get("user") == demoMe && d.snooze > time.Now().Unix()}, ""
	case "chat.getPermalink":
		return obj{"permalink": "https://demo.slack.com/archives/" + ch.id + "/p" + strings.Replace(f.Get("message_ts"), ".", "", 1)}, ""
	case "chat.scheduleMessage":
		d.next++
		at, _ := strconv.ParseInt(f.Get("post_at"), 10, 64)
		if at <= time.Now().Unix() {
			return nil, "time_in_past"
		}
		s := obj{"id": fmt.Sprintf("Q%d", d.next), "channel_id": ch.id, "post_at": at, "text": f.Get("text")}
		d.scheduled = append(d.scheduled, s)
		return obj{"scheduled_message_id": s["id"], "post_at": at}, ""
	case "chat.scheduledMessages.list":
		return obj{"scheduled_messages": d.scheduled}, ""
	case "chat.deleteScheduledMessage":
		d.scheduled = slices.DeleteFunc(d.scheduled, func(s obj) bool { return s["id"] == f.Get("scheduled_message_id") })
		return nil, ""
	case "commands.list":
		return obj{"commands": []obj{
			{"name": "/shrug", "desc": "Appends a shrug to your message", "usage": "[your message]"},
			{"name": "/deploy", "desc": "Ship something", "usage": "[service]"},
		}}, ""
	case "emoji.list":
		return obj{"emoji": obj{"party-parrot": d.base + "/file/p.png", "shipit": d.base + "/file/s.png", "parrot": "alias:party-parrot"}}, ""
	case "pins.add", "pins.remove":
		m := ch.find(f.Get("timestamp"))
		if m == nil {
			return nil, "message_not_found"
		}
		m.PinnedTo = nil
		if method == "pins.add" {
			m.PinnedTo = []string{ch.id}
		}
		return nil, ""
	case "pins.list":
		items := []obj{}
		for _, m := range ch.msgs {
			if len(m.PinnedTo) > 0 {
				items = append(items, obj{"type": "message", "message": m})
			}
		}
		return obj{"items": items}, ""
	case "bookmarks.list":
		return obj{"bookmarks": ch.bookmarks}, ""
	case "bookmarks.add":
		d.next++
		ch.bookmarks = append(ch.bookmarks, obj{"id": fmt.Sprintf("Bk%d", d.next+1), "title": f.Get("title"), "link": f.Get("link")})
		return nil, ""
	case "bookmarks.remove":
		ch.bookmarks = slices.DeleteFunc(ch.bookmarks, func(b obj) bool { return b["id"] == f.Get("bookmark_id") })
		return nil, ""
	case "saved.add", "saved.update", "saved.delete":
		same := func(s obj) bool { return s["ts"] == f.Get("ts") && s["item_id"] == f.Get("item_id") }
		had := slices.ContainsFunc(d.saved, same)
		if method == "saved.add" && had {
			return nil, "already_saved"
		}
		d.saved = slices.DeleteFunc(d.saved, same)
		if method != "saved.delete" {
			due, _ := strconv.ParseInt(f.Get("date_due"), 10, 64)
			d.saved = append(d.saved, obj{"item_type": "message", "item_id": f.Get("item_id"), "ts": f.Get("ts"), "date_due": due})
		}
		return nil, ""
	case "saved.list":
		return obj{"saved_items": d.saved}, ""
	case "subscriptions.thread.getView":
		list := []obj{}
		for _, c := range d.channels {
			for _, m := range c.msgs {
				if m.Subscribed {
					b, _ := json.Marshal(m)
					var root obj
					_ = json.Unmarshal(b, &root)
					root["channel"] = c.id
					list = append(list, obj{"root_msg": root, "unread_replies": []obj{}})
				}
			}
		}
		return obj{"threads": list}, ""
	case "subscriptions.thread.add", "subscriptions.thread.remove":
		if ch == nil || ch.find(f.Get("thread_ts")) == nil {
			return nil, "message_not_found"
		}
		ch.find(f.Get("thread_ts")).Subscribed = method == "subscriptions.thread.add"
		return nil, ""
	case "subscriptions.thread.mark":
		return nil, ""
	case "search.messages":
		// in:, from:, before: and after: are the filters the search screen offers, so the fake
		// understands all four. one that only knows in: hides every mistake in the other three.
		found := []obj{}
		in, from := "", ""
		before, after := int64(0), int64(0)
		var words []string
		for _, part := range strings.Fields(query) {
			switch {
			case strings.HasPrefix(part, "in:"):
				in = strings.TrimPrefix(part, "in:")
			case strings.HasPrefix(part, "from:"):
				from = strings.TrimPrefix(strings.TrimPrefix(part, "from:"), "@")
			case strings.HasPrefix(part, "before:"):
				before = dayOf(strings.TrimPrefix(part, "before:"))
			case strings.HasPrefix(part, "after:"):
				after = dayOf(strings.TrimPrefix(part, "after:"))
			default:
				words = append(words, part)
			}
		}
		said := strings.ToLower(strings.Join(words, " "))
		for _, c := range d.channels {
			who := ""
			if p := d.person(c.user); p != nil {
				who = "@" + p["name"].(string)
			}
			if !c.member || in != "" && in != "#"+c.name && in != who {
				continue
			}
			for _, m := range c.msgs {
				if from != "" {
					name := m.User
					if p := d.person(m.User); p != nil {
						name = p["name"].(string)
					}
					if !strings.EqualFold(name, from) && !strings.EqualFold(m.Username, from) {
						continue
					}
				}
				if before != 0 && whenOf(m.TS) >= before {
					continue
				}
				if after != 0 && whenOf(m.TS) < after {
					continue
				}
				if strings.Contains(strings.ToLower(m.Text), said) {
					b, _ := json.Marshal(m)
					var one obj
					_ = json.Unmarshal(b, &one)
					one["channel"] = obj{"id": c.id, "name": c.name}
					found = append(found, one)
				}
			}
		}
		slices.SortFunc(found, func(a, b obj) int { return strings.Compare(b["ts"].(string), a["ts"].(string)) })
		return obj{"messages": obj{"total": len(found), "matches": found}}, ""
	case "search.files":
		found := []obj{}
		for _, file := range d.files {
			if strings.Contains(strings.ToLower(file["name"].(string)), query) {
				found = append(found, file)
			}
		}
		return obj{"files": obj{"total": len(found), "matches": found}}, ""
	case "files.list":
		if ch == nil {
			return obj{"files": d.files, "paging": obj{"count": 100, "total": len(d.files), "page": 1, "pages": 1}}, ""
		}
		list := []obj{}
		for _, m := range ch.msgs {
			list = append(list, m.Files...)
		}
		return obj{"files": list, "paging": obj{"count": 100, "total": len(list), "page": 1, "pages": 1}}, ""
	case "files.info":
		for _, file := range d.files {
			if file["id"] == f.Get("file") {
				return obj{"file": file}, ""
			}
		}
		return nil, "file_not_found"
	case "files.getUploadURLExternal":
		d.next++
		id := fmt.Sprintf("FN%d", d.next)
		d.uploads[id] = obj{"id": id, "name": f.Get("filename"), "user": demoMe, "created": time.Now().Unix(),
			"url_private_download": d.base + "/file/" + id}
		name := strings.ToLower(f.Get("filename"))
		switch {
		case strings.HasSuffix(name, ".png"):
			d.mimes[id] = "image/png"
		case strings.HasSuffix(name, ".jpg"), strings.HasSuffix(name, ".jpeg"):
			d.mimes[id] = "image/jpeg"
		case strings.HasSuffix(name, ".txt"):
			d.mimes[id] = "text/plain"
		}
		return obj{"upload_url": d.base + "/upload/" + id, "file_id": id}, ""
	case "usergroups.list":
		return obj{"usergroups": []obj{{"id": "S01", "handle": "on-call", "name": "On call"}}}, ""
	case "reminders.add":
		d.next++
		at, _ := strconv.ParseInt(f.Get("time"), 10, 64)
		d.reminders = append(d.reminders, obj{"id": fmt.Sprintf("Rm%d", d.next), "text": f.Get("text"), "time": at})
		return nil, ""
	case "reminders.list":
		return obj{"reminders": d.reminders}, ""
	case "reminders.complete":
		d.reminders = slices.DeleteFunc(d.reminders, func(r obj) bool { return r["id"] == f.Get("reminder") })
		return nil, ""
	}
	return nil, "unknown_method" // and the sidecar has to manage without
}
