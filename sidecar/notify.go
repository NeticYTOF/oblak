// The other lineage's runtime: nothing constructs it, and the client's api is a
// different type, so it cannot compile beside that one. main.go builds newClient(c) and
// runs serve(os.Stdin, c, k); newManager(c) is called from one test and nowhere else.
// Tagged out of the default build at the 04:00 gate on 2 Jan 2027, not deleted: the
// deletion is its own workstream (docs/manager-deletion.md). Do not remove this tag
// as tidiness - the code under it does not compile against this package's api.
//go:build manager

package main

// Notification hints, built from the socket alone.
//
// Slack's own unread and mention counts come from client.counts, which is a
// request. A message that arrives while the UI is open should not cost one, so
// this file keeps the smallest state that turns a frame into "you might want to
// look at this": a dedupe set, the threads you follow, and a per-channel count
// of messages seen since the counts were last read from Slack.
//
// Nothing here is authoritative. The counts from client.counts are, and they
// reset the hints every time the sidebar is fetched. That is deliberate: a hint
// that can drift forever is worse than no hint.

import (
	"regexp"
	"sort"
	"strings"
	"sync"
	"time"
)

const (
	// notifierSeenMax bounds the dedupe set. Slack re-delivers frames after a
	// reconnect; 512 keys covers a busy minute and costs about 40 KB.
	notifierSeenMax = 512
	notifierSeenCut = 128

	// maxThreadTimes bounds how many threads keep the time of their newest reply.
	maxThreadTimes = 512
)

var mentionRE = regexp.MustCompile(`<@([A-Z0-9]+)(?:\|[^>]*)?>`)

// mentionsUser reports whether text mentions one person. Slack writes mentions
// as <@U123> or <@U123|name>; both are handled, and the name form is why this
// is not a plain string search.
func mentionsUser(text, userID string) bool {
	if userID == "" {
		return false
	}
	for _, m := range mentionRE.FindAllStringSubmatch(text, -1) {
		if len(m) > 1 && m[1] == userID {
			return true
		}
	}
	return false
}

type unreadHint struct {
	Count   int
	Mention bool
	LastTS  string
	// after counts the messages that arrived while a counts request was in
	// flight. Slack's answer was taken before they existed, so they are not in it
	// and must survive the clear that answer causes.
	after        int
	afterMention bool
}

type notifier struct {
	mu      sync.Mutex
	seen    map[string]struct{}
	order   []string
	hints   map[string]*unreadHint
	follows map[string]bool
	// lastReply is the newest ts dispatched per thread, followed or not, so a
	// thread followed later still knows about the reply that made you follow it.
	lastReply map[string]string
	// counting is how many client.counts requests are in flight. It is a depth,
	// not a flag: the Activity screen and the reconnect loop can both ask at
	// once, and the first answer back must not close the other one's window.
	counting int
}

func newNotifier() *notifier {
	return &notifier{
		seen:    make(map[string]struct{}, notifierSeenMax),
		hints:   make(map[string]*unreadHint),
		follows: make(map[string]bool),

		lastReply: make(map[string]string),
	}
}

// firstTime records key and reports whether it is new. It is the whole dedupe
// story: a frame delivered twice notifies once.
func (n *notifier) firstTime(key string) bool {
	if n == nil {
		return false
	}
	n.mu.Lock()
	defer n.mu.Unlock()
	if _, ok := n.seen[key]; ok {
		return false
	}
	n.seen[key] = struct{}{}
	n.order = append(n.order, key)
	if len(n.order) > notifierSeenMax {
		for _, k := range n.order[:notifierSeenCut] {
			delete(n.seen, k)
		}
		n.order = append([]string(nil), n.order[notifierSeenCut:]...)
	}
	return true
}

// bump counts one message into a channel's hint and reports the new total.
func (n *notifier) bump(channel, ts string, mention bool) unreadHint {
	if n == nil {
		return unreadHint{}
	}
	n.mu.Lock()
	defer n.mu.Unlock()
	h := n.hints[channel]
	if h == nil {
		h = &unreadHint{}
		n.hints[channel] = h
	}
	h.Count++
	if mention {
		h.Mention = true
	}
	if n.counting > 0 {
		h.after++
		if mention {
			h.afterMention = true
		}
	}
	if ts > h.LastTS {
		h.LastTS = ts
	}
	return *h
}

// clearHints drops every hint for one channel, or all of them when channel is
// empty. Called when Slack's own counts arrive and when a channel is read.
func (n *notifier) clearHints(channel string) {
	if n == nil {
		return
	}
	n.mu.Lock()
	defer n.mu.Unlock()
	if channel == "" {
		n.hints = make(map[string]*unreadHint)
		return
	}
	delete(n.hints, channel)
}

// beginCounts marks the start of a client.counts request. Anything counted from
// here until endCounts is newer than the answer that request will bring back, and
// must not be cleared by it.
func (n *notifier) beginCounts() {
	if n == nil {
		return
	}
	n.mu.Lock()
	defer n.mu.Unlock()
	if n.counting == 0 {
		// Outermost request: nothing counted before it is news any more.
		for _, h := range n.hints {
			h.after, h.afterMention = 0, false
		}
	}
	n.counting++
}

// endCounts applies an answer: every hint becomes what arrived while the request
// was in flight, and a hint with nothing left in it goes.
func (n *notifier) endCounts() {
	if n == nil {
		return
	}
	n.mu.Lock()
	defer n.mu.Unlock()
	if n.counting == 0 {
		return // no request in flight: nothing to apply
	}
	n.counting--
	if n.counting > 0 {
		return // another request is still out; its answer settles it
	}
	for channel, h := range n.hints {
		h.Count, h.Mention = h.after, h.afterMention
		h.after, h.afterMention = 0, false
		if h.Count == 0 && !h.Mention {
			delete(n.hints, channel)
		}
	}
}

// abortCounts is endCounts for a request that failed: the hints stay as they were,
// because nothing arrived to replace them.
func (n *notifier) abortCounts() {
	if n == nil {
		return
	}
	n.mu.Lock()
	defer n.mu.Unlock()
	if n.counting == 0 {
		return
	}
	n.counting--
	if n.counting > 0 {
		return // another request is still out and its answer still counts
	}
	for _, h := range n.hints {
		h.after, h.afterMention = 0, false
	}
}

// hintRows is the sorted hint table, for a UI that wants to paint badges before
// the next counts request comes back.
func (n *notifier) hintRows() ([]map[string]interface{}, int, bool) {
	if n == nil {
		return nil, 0, false
	}
	n.mu.Lock()
	defer n.mu.Unlock()
	rows := make([]map[string]interface{}, 0, len(n.hints))
	total := 0
	anyMention := false
	for channel, h := range n.hints {
		rows = append(rows, map[string]interface{}{
			"channel_id": channel, "count": h.Count,
			"mention": h.Mention, "last_ts": h.LastTS,
		})
		total += h.Count
		if h.Mention {
			anyMention = true
		}
	}
	sort.Slice(rows, func(i, j int) bool {
		a, _ := rows[i]["last_ts"].(string)
		b, _ := rows[j]["last_ts"].(string)
		return a > b
	})
	return rows, total, anyMention
}

// maxFollowedThreads bounds the threads this session follows. A follow is local:
// it exists so a reply in a thread you answered notifies, and the cost of
// forgetting one is that reply staying quiet, which is the same as before you
// replied. What it must not do is grow with the workspace, rule 8.
const maxFollowedThreads = 200

func (n *notifier) follow(key string, on bool) {
	if n == nil {
		return
	}
	n.mu.Lock()
	defer n.mu.Unlock()
	if on {
		if _, known := n.follows[key]; !known && len(n.follows) >= maxFollowedThreads {
			for k := range n.follows {
				delete(n.follows, k)
				break
			}
		}
		n.follows[key] = true
		return
	}
	delete(n.follows, key)
}

func (n *notifier) followed(key string) bool {
	if n == nil {
		return false
	}
	n.mu.Lock()
	defer n.mu.Unlock()
	return n.follows[key]
}

// sawReply records a dispatched reply as its thread's newest. When the table is
// full the oldest thread nobody follows makes room.
func (n *notifier) sawReply(channel, rootTS, ts string) {
	n.mu.Lock()
	defer n.mu.Unlock()
	key := threadKey(channel, rootTS)
	if ts <= n.lastReply[key] {
		return
	}
	n.lastReply[key] = ts
	if len(n.lastReply) <= maxThreadTimes {
		return
	}
	oldest := ""
	for k, v := range n.lastReply {
		if !n.follows[k] && (oldest == "" || v < n.lastReply[oldest]) {
			oldest = k
		}
	}
	delete(n.lastReply, oldest)
}

func threadKey(channel, rootTS string) string { return channel + "|" + rootTS }

// followedThreads lists the threads this session follows, oldest key first so
// the order is stable. There is no request behind it: these are the threads the
// UI subscribed to or replied in since the sidecar started.
func (n *notifier) followedThreads() []map[string]interface{} {
	if n == nil {
		return nil
	}
	n.mu.Lock()
	keys := make([]string, 0, len(n.follows))
	last := make(map[string]string, len(n.follows))
	for k := range n.follows {
		keys = append(keys, k)
		last[k] = n.lastReply[k]
	}
	n.mu.Unlock()
	sort.Strings(keys)
	out := make([]map[string]interface{}, 0, len(keys))
	for _, k := range keys {
		channel, root, ok := strings.Cut(k, "|")
		if !ok {
			continue
		}
		out = append(out, map[string]interface{}{
			"channel_id": channel, "root_ts": root, "last_ts": last[k],
		})
	}
	return out
}

// note turns one arrived message into a notify event, or into nothing.
//
// The reasons are explicit so the UI never has to guess why a message was worth
// surfacing, and so a notification can be drawn differently for a mention than
// for a DM. Own messages are dropped before any of it: your own post is not
// news, and counting it would put a badge on the channel you are looking at.
func (m *manager) note(teamID, channel, ts, user, text, threadTS string) {
	l := m.get(teamID)
	if l == nil || channel == "" || ts == "" {
		return
	}
	n := m.notifier(l)

	// Your own reply is not news, but it is still the newest one in its thread.
	if threadTS != "" {
		n.sawReply(channel, threadTS, ts)
	}
	if user != "" && user == l.rec.UserID {
		return
	}

	mention := mentionsUser(text, l.rec.UserID)

	// Dedupe before counting, not after. A frame delivered twice notified once
	// but counted twice, so a flapping link or a reconnect replay inflated the
	// badge on a channel nobody had written to since. The key is one message, so
	// a duplicate is now ignored outright.
	if !n.firstTime(channel + "|" + ts) {
		return
	}
	hint := n.bump(channel, ts, mention)

	reasons := make([]string, 0, 3)
	if mention {
		reasons = append(reasons, "mention")
	}
	if kind := l.channelKind(channel); kind != "" {
		reasons = append(reasons, kind)
	}
	if threadTS != "" && n.followed(threadKey(channel, threadTS)) {
		reasons = append(reasons, "thread_reply")
	}
	if len(reasons) == 0 {
		return
	}
	// One dedupe key per message, not per reason: a mention inside a DM is one
	// notification with two reasons, never two notifications. The key was already
	// taken above, before the count.
	m.emit("notify", map[string]interface{}{
		"channel_id":   channel,
		"channel_name": l.channelName(channel),
		"ts":           ts,
		"user_id":      user,
		"user_name":    l.userName(user),
		"text":         text,
		"thread_ts":    threadTS,
		"reasons":      reasons,
		"unread_hint":  hint.Count,
		"at":           time.Now().Unix(),
	})
}

// channelKind says dm or mpdm for a conversation we know to be one, and nothing
// otherwise. It is fed by open_dm and channel_info, so an unknown "G..." id is
// not guessed into a notification.
func (l *live) channelKind(channel string) string {
	l.kindMu.Lock()
	defer l.kindMu.Unlock()
	return l.kinds[channel]
}

func (l *live) setChannelKind(channel, kind string) {
	if channel == "" || kind == "" {
		return
	}
	l.kindMu.Lock()
	defer l.kindMu.Unlock()
	if l.kinds == nil {
		l.kinds = make(map[string]string)
	}
	if _, known := l.kinds[channel]; !known && len(l.kinds) >= maxCachedChannelIDs {
		// docs/memory.md rule 8: the sidecar's memory does not grow with the
		// workspace. This map learns one entry per channel ever opened, and the
		// cap diagnostics advertises was not applied to it. The entry dropped is
		// arbitrary: a forgotten kind is learned again the next time that channel
		// is opened, and until then its messages notify on a mention instead of a
		// dm.
		for k := range l.kinds {
			delete(l.kinds, k)
			break
		}
	}
	l.kinds[channel] = kind
}
