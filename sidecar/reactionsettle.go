package main

// Settling a reaction count.
//
// Slack cuts the list of who reacted on a message with very many, and then a page cannot say
// whether a reaction of our own is in its count. After one of ours on such a message, the
// message is asked about by itself (review-log 724).

import (
	"context"
	"sync"
	"time"
)

const (
	// ownReactionWait is how long after one of our own a page is still doubted, and how long
	// its echo is taken for the same reaction. The client waits as long (ECHO_WAIT, app.rs).
	ownReactionWait = 60 * time.Second
	// maxCutLists bounds the cut lists remembered. One forgotten costs a settled count until
	// the next page, not a wrong one that stays.
	maxCutLists = 512
)

// reactionKey is one emoji on one message.
type reactionKey struct{ channel, ts, name string }

type ownReaction struct {
	added bool
	at    time.Time
}

// reactionAsk is an ask on its way. told counts the reactions told about its message
// meanwhile, which its answer may not have.
type reactionAsk struct {
	channel, ts string
	told        int
}

// reactionBook is what one workspace knows about its cut lists and its own reactions. The
// zero value is an empty book.
type reactionBook struct {
	mu   sync.Mutex
	cut  map[reactionKey]bool
	own  map[reactionKey]ownReaction
	asks map[*reactionAsk]bool
}

// ownLocked is our own reaction there, if it was told a moment ago.
func (b *reactionBook) ownLocked(k reactionKey) (ownReaction, bool) {
	o, ok := b.own[k]
	return o, ok && time.Since(o.at) < ownReactionWait
}

// told notes a reaction before its event is sent, and answers whether the message has to be
// asked about: it is ours, on a list Slack cut. Ours is told twice, by the command and by
// Slack's echo, and the second is not another one.
func (b *reactionBook) told(k reactionKey, added, ours bool) bool {
	b.mu.Lock()
	defer b.mu.Unlock()
	if ours {
		if o, ok := b.ownLocked(k); ok && o.added == added {
			return false
		}
		for old := range b.own {
			if _, ok := b.ownLocked(old); !ok {
				delete(b.own, old)
			}
		}
		if b.own == nil {
			b.own = make(map[reactionKey]ownReaction)
		}
		b.own[k] = ownReaction{added: added, at: time.Now()}
	}
	for a := range b.asks {
		if a.channel == k.channel && a.ts == k.ts {
			a.told++
		}
	}
	return ours && b.cut[k]
}

// seen notes whether a list on a page the UI was sent is cut, and answers whether the message
// has to be asked about: we have just reacted there, and the list does not show it.
func (b *reactionBook) seen(k reactionKey, r wireReaction, me string) bool {
	b.mu.Lock()
	defer b.mu.Unlock()
	if len(r.Users) >= r.Count {
		delete(b.cut, k)
		return false
	}
	if !b.cut[k] {
		for old := range b.cut {
			if len(b.cut) < maxCutLists {
				break
			}
			delete(b.cut, old)
		}
		if b.cut == nil {
			b.cut = make(map[reactionKey]bool)
		}
		b.cut[k] = true
	}
	o, ok := b.ownLocked(k)
	return ok && !(o.added && namesUser(r.Users, me))
}

func (b *reactionBook) asking(k reactionKey) *reactionAsk {
	b.mu.Lock()
	defer b.mu.Unlock()
	if b.asks == nil {
		b.asks = make(map[*reactionAsk]bool)
	}
	a := &reactionAsk{channel: k.channel, ts: k.ts}
	b.asks[a] = true
	return a
}

func (b *reactionBook) answered(a *reactionAsk) {
	b.mu.Lock()
	defer b.mu.Unlock()
	delete(b.asks, a)
}

// settle runs `send` if the answer can be believed, and answers false when a reaction was
// told while it was on its way, so it is worth asking again. The look and the sending are
// under the lock told takes before its event is sent, so no event the answer may not have is
// on the wire before it.
func (b *reactionBook) settle(a *reactionAsk, k reactionKey, groups []wireReaction, me string, send func()) bool {
	b.mu.Lock()
	defer b.mu.Unlock()
	if a.told != 0 {
		return false
	}
	if o, ok := b.ownLocked(k); ok && showsOwn(groups, k.name, me, o.added) {
		send()
	}
	return true
}

func namesUser(users []string, id string) bool {
	for _, u := range users {
		if id != "" && u == id {
			return true
		}
	}
	return false
}

// showsOwn says whether an answer has our reaction in it, or has it gone. One that was made
// before it, or is cut as well, does not, and the count it carries can be one off, which is
// what is being put right. The emoji was on more people than Slack names, so an answer
// without it at all is not one to believe either.
func showsOwn(groups []wireReaction, name, me string, added bool) bool {
	for _, r := range groups {
		if !sameEmoji(r.Name, name) {
			continue
		}
		if named := namesUser(r.Users, me); named || added {
			return named && added
		}
		return me != "" && len(r.Users) >= r.Count
	}
	return false
}

// settlePage looks at the rows of a page the UI has just been sent. It is called after the
// page's line is written, because the event has to come after the page it puts right.
func (m *manager) settlePage(teamID, channelID string, rows []wireMessage) {
	l := m.get(teamID)
	if l == nil {
		return
	}
	for _, row := range rows {
		for _, r := range row.Reactions {
			k := reactionKey{channel: channelID, ts: row.TS, name: canonEmoji(r.Name)}
			if l.reacts.seen(k, r, l.rec.UserID) {
				go m.settleReactions(teamID, l, k)
			}
		}
	}
}

// settleReactions asks Slack for every reaction on one message and tells the UI. It runs on
// its own goroutine, so neither a command nor the socket waits for it. A refusal is not
// reported anywhere, on purpose: nobody asked for this, and the row shows what it showed.
func (m *manager) settleReactions(teamID string, l *live, k reactionKey) {
	defer func() {
		// a panic on a goroutine of its own ends the process.
		if r := recover(); r != nil {
			logf("settling a reaction panicked: %v", r)
		}
	}()
	ctx, cancel := context.WithTimeout(context.Background(), 20*time.Second)
	defer cancel()
	// twice at most, as a page is: a message people keep reacting to is not worth chasing.
	for try := 0; try < 2; try++ {
		if m.settleOnce(ctx, teamID, l, k) {
			return
		}
	}
}

// settleOnce answers false when the answer crossed another reaction.
func (m *manager) settleOnce(ctx context.Context, teamID string, l *live, k reactionKey) bool {
	a := l.reacts.asking(k)
	defer l.reacts.answered(a)
	rows, err := l.api.reactionsGet(ctx, k.channel, k.ts)
	if err != nil {
		return true
	}
	groups := make([]wireReaction, 0, len(rows))
	for _, r := range rows {
		// an empty list and not null, which the client cannot read as a list.
		groups = append(groups, wireReaction{Name: r.Name, Count: r.Count, Users: append([]string{}, r.Users...)})
	}
	return l.reacts.settle(a, k, groups, l.rec.UserID, func() {
		// before the event, as everywhere: the kept page would take the count back.
		if l.pages != nil {
			l.pages.settled(k.channel, k.ts, groups)
		}
		m.emit("reactions_settled", map[string]interface{}{
			"team_id": teamID, "channel_id": k.channel, "ts": k.ts, "reactions": groups,
		})
	})
}
