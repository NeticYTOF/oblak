package main

import (
	"sort"
	"sync"
	"time"
)

// Fixed-size caches. docs/memory.md rule 8: the sidecar's memory does not grow
// with the workspace. Every cap lives here, nowhere else.

const (
	maxCachedChannels   = 4
	maxMessagesPerCache = 200
	maxCachedUsers      = 2000
	maxCachedChannelIDs = 500
)

// pageTTL is how long a cached channel page is served, and the number the
// diagnostics screen reports as page_cache_seconds. One constant so the two
// cannot drift apart.
const pageTTL = 45 * time.Second

type cache struct {
	mu        sync.Mutex
	users     map[string]map[string]interface{}
	counts    map[string]countItem
	userOrder []string // ids in the order they were first cached, oldest first
}

func newCache() *cache {
	return &cache{
		users:  make(map[string]map[string]interface{}),
		counts: make(map[string]countItem),
	}
}

// putUser caches one profile and evicts the oldest when the cap is reached. It
// used to evict whichever id the map handed back first, which meant a page being
// drawn could lose the profile it had just fetched and ask for it again on the
// next redraw, while a profile nobody had looked at in an hour stayed.
func (c *cache) putUser(id string, u map[string]interface{}) {
	c.mu.Lock()
	defer c.mu.Unlock()
	if _, known := c.users[id]; !known {
		c.userOrder = append(c.userOrder, id)
	}
	c.users[id] = u
	for len(c.users) > maxCachedUsers && len(c.userOrder) > 0 {
		oldest := c.userOrder[0]
		c.userOrder = c.userOrder[1:]
		delete(c.users, oldest)
	}
	// forgetUser leaves its id behind in the order; compact so the bookkeeping
	// cannot outgrow the cache it describes.
	if len(c.userOrder) > 4*maxCachedUsers {
		live := c.userOrder[:0]
		seen := make(map[string]bool, len(c.users))
		for _, id := range c.userOrder {
			if _, ok := c.users[id]; ok && !seen[id] {
				seen[id] = true
				live = append(live, id)
			}
		}
		c.userOrder = live
	}
}

// forgetUser drops one cached profile. A profile can change while the session
// runs - a display name, a title, an avatar - and a cache with no way to forget
// one keeps serving the old name until the process restarts.
func (c *cache) forgetUser(id string) {
	c.mu.Lock()
	defer c.mu.Unlock()
	delete(c.users, id)
}

// user returns a cached profile. A nil profile with ok true is an id Slack has
// already said it does not know.
func (c *cache) user(id string) (map[string]interface{}, bool) {
	c.mu.Lock()
	defer c.mu.Unlock()
	u, ok := c.users[id]
	return u, ok
}

// putCounts stores unread state. Counts are cheap and small, so all of them are
// kept: the sidebar needs every channel's badge, not one page.
func (c *cache) putCounts(cs counts) {
	c.mu.Lock()
	defer c.mu.Unlock()
	c.counts = make(map[string]countItem, len(cs.Channels)+len(cs.IMs)+len(cs.MPIMs))
	for _, it := range cs.Channels {
		c.counts[it.ID] = it
	}
	for _, it := range cs.IMs {
		c.counts[it.ID] = it
	}
	for _, it := range cs.MPIMs {
		c.counts[it.ID] = it
	}
}

// occupancy is the diagnostics view of what is in memory right now. It is how a
// reviewer checks the caps instead of taking them on faith.
func (c *cache) occupancy() map[string]interface{} {
	c.mu.Lock()
	defer c.mu.Unlock()
	// Messages are not counted here: pageCache holds them, and a second count
	// kept in this struct was a number nothing updated.
	return map[string]interface{}{
		"users": len(c.users), "counts": len(c.counts),
	}
}

// unreadChannels lists the channels Slack said have unreads, most mentions
// first, so a bulk action can walk them without asking Slack again.
func (c *cache) unreadChannels() []countItem {
	c.mu.Lock()
	defer c.mu.Unlock()
	out := make([]countItem, 0, len(c.counts))
	for _, it := range c.counts {
		if it.HasUnreads {
			out = append(out, it)
		}
	}
	sort.Slice(out, func(i, j int) bool {
		if out[i].MentionCount != out[j].MentionCount {
			return out[i].MentionCount > out[j].MentionCount
		}
		return out[i].ID < out[j].ID
	})
	return out
}

// clearUnread records that a channel was just read, so a later sidebar does not
// show a badge for something this session already cleared. Slack's next counts
// are the authority either way.
func (c *cache) clearUnread(id string) {
	c.mu.Lock()
	defer c.mu.Unlock()
	it, ok := c.counts[id]
	if !ok {
		return
	}
	it.HasUnreads = false
	it.MentionCount = 0
	c.counts[id] = it
}

// hasCounts says whether Slack's counts have ever been read for this session.
// An empty table is why a sidebar drawn before connect would show no badges.
func (c *cache) hasCounts() bool {
	c.mu.Lock()
	defer c.mu.Unlock()
	return len(c.counts) > 0
}

func (c *cache) unreadFor(id string) countItem {
	c.mu.Lock()
	defer c.mu.Unlock()
	return c.counts[id]
}

// pageCache keeps the last page of a channel so switching back does not spend a
// Slack request. It is bounded by maxCachedChannels and every entry expires.
type pageCache struct {
	mu    sync.Mutex
	pages map[string]cachedPage
	order []string
	// ours counts the reactions of our own that were told in this workspace. A page asked
	// for before one of them may not have it (review-log 718).
	ours int
}

type cachedPage struct {
	messages []wireMessage
	cursor   string
	at       time.Time
	// reachedStart is part of the answer: without it the same page said the channel
	// starts here when it was fetched and not when it was served from memory
	// (review-log 716).
	reachedStart bool
}

func newPageCache() *pageCache {
	return &pageCache{pages: make(map[string]cachedPage)}
}

func (p *pageCache) get(channel string, ttl time.Duration) (cachedPage, bool) {
	if ttl <= 0 {
		return cachedPage{}, false
	}
	p.mu.Lock()
	defer p.mu.Unlock()
	cp, ok := p.pages[channel]
	if !ok || time.Since(cp.at) > ttl {
		return cachedPage{}, false
	}
	// Reading a page makes its channel the newest, not the oldest. With four
	// slots and insertion order alone, the channel on screen was the first one
	// evicted by the next channel opened.
	p.touchLocked(channel)
	return cp, true
}

// touchLocked moves a channel to the newest end of the eviction order.
func (p *pageCache) touchLocked(channel string) {
	for i, id := range p.order {
		if id == channel {
			p.order = append(p.order[:i], p.order[i+1:]...)
			break
		}
	}
	p.order = append(p.order, channel)
}

// drop forgets one channel's page. A message that just arrived makes the cached
// page wrong, and a page that is wrong for 45 seconds is a message the user does
// not see until they switch away and back.
func (p *pageCache) drop(channel string) {
	p.mu.Lock()
	defer p.mu.Unlock()
	delete(p.pages, channel)
}

// reacted drops a channel's page because of a reaction of our own, and counts it. Both under
// one lock: between the two, a page from before it could be kept again.
func (p *pageCache) reacted(channel string) {
	p.mu.Lock()
	defer p.mu.Unlock()
	delete(p.pages, channel)
	p.ours++
}

// reactions is that count. Without a cache nothing is counted, and it stays at nought.
func (p *pageCache) reactions() int {
	if p == nil {
		return 0
	}
	p.mu.Lock()
	defer p.mu.Unlock()
	return p.ours
}

// putSince keeps a page unless one of our own reactions was told after `seen` was read, which
// is before the page was asked for: kept, it would be served without the reaction until its
// time is up.
func (p *pageCache) putSince(seen int, channel string, cp cachedPage) {
	p.mu.Lock()
	defer p.mu.Unlock()
	if p.ours == seen {
		p.putLocked(channel, cp)
	}
}

// count is how many channels have a live page cached.
func (p *pageCache) count() int {
	p.mu.Lock()
	defer p.mu.Unlock()
	return len(p.pages)
}

func (p *pageCache) put(channel string, cp cachedPage) {
	p.mu.Lock()
	defer p.mu.Unlock()
	p.putLocked(channel, cp)
}

func (p *pageCache) putLocked(channel string, cp cachedPage) {
	// The caps table advertises messages_per_channel, so this is where that
	// number is kept. Slack returns newest first, so the excess is the tail.
	if len(cp.messages) > maxMessagesPerCache {
		cp.messages = cp.messages[:maxMessagesPerCache]
	}
	p.pages[channel] = cp
	p.touchLocked(channel)
	for len(p.pages) > maxCachedChannels && len(p.order) > 0 {
		oldest := p.order[0]
		p.order = p.order[1:]
		if _, still := p.pages[oldest]; still {
			delete(p.pages, oldest)
		}
	}
	// order names channels to evict, and a channel opened and evicted over and
	// over left one entry behind each time: the pages stayed capped while the
	// bookkeeping grew forever. Compact it back to what is actually cached.
	if len(p.order) > 4*maxCachedChannels {
		live := p.order[:0]
		seen := make(map[string]bool, len(p.pages))
		for _, id := range p.order {
			if _, ok := p.pages[id]; ok && !seen[id] {
				seen[id] = true
				live = append(live, id)
			}
		}
		p.order = live
	}
}

// messages is how many messages the cached pages hold. The diagnostics view
// reports this rather than a count kept beside the messages themselves.
func (p *pageCache) messages() int {
	p.mu.Lock()
	defer p.mu.Unlock()
	n := 0
	for _, cp := range p.pages {
		n += len(cp.messages)
	}
	return n
}

// clear forgets every page. A socket that came back is the one moment the cache
// is certainly wrong about the channel on screen: backend.md tells the UI to
// refetch the open channel's last page after a reconnect, and a cached page
// served to that refetch is the messages missed during the outage.
func (p *pageCache) clear() {
	p.mu.Lock()
	defer p.mu.Unlock()
	p.pages = make(map[string]cachedPage)
	p.order = nil
}

func (p *pageCache) len() int {
	p.mu.Lock()
	defer p.mu.Unlock()
	return len(p.pages)
}
