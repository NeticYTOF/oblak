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

type cache struct {
	mu       sync.Mutex
	channels map[string][]map[string]interface{}
	users    map[string]map[string]interface{}
	counts   map[string]countItem
	order    []string // insertion order, oldest first
}

func newCache() *cache {
	return &cache{
		channels: make(map[string][]map[string]interface{}),
		users:    make(map[string]map[string]interface{}),
		counts:   make(map[string]countItem),
	}
}

// putMessages stores a channel's page and evicts the least recently added
// channel when over the cap.
func (c *cache) putMessages(channelID string, rows []map[string]interface{}) {
	c.mu.Lock()
	defer c.mu.Unlock()
	if _, ok := c.channels[channelID]; !ok {
		c.order = append(c.order, channelID)
	}
	if len(rows) > maxMessagesPerCache {
		rows = rows[len(rows)-maxMessagesPerCache:]
	}
	c.channels[channelID] = rows
	for len(c.channels) > maxCachedChannels && len(c.order) > 0 {
		oldest := c.order[0]
		c.order = c.order[1:]
		delete(c.channels, oldest)
	}
}

func (c *cache) putUser(id string, u map[string]interface{}) {
	c.mu.Lock()
	defer c.mu.Unlock()
	if len(c.users) >= maxCachedUsers {
		for k := range c.users {
			delete(c.users, k)
			break
		}
	}
	c.users[id] = u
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
	messages := 0
	for _, rows := range c.channels {
		messages += len(rows)
	}
	return map[string]interface{}{
		"channels": len(c.channels), "messages": messages,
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
}

type cachedPage struct {
	messages []wireMessage
	cursor   string
	at       time.Time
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

// count is how many channels have a live page cached.
func (p *pageCache) count() int {
	p.mu.Lock()
	defer p.mu.Unlock()
	return len(p.pages)
}

func (p *pageCache) put(channel string, cp cachedPage) {
	p.mu.Lock()
	defer p.mu.Unlock()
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

func (p *pageCache) len() int {
	p.mu.Lock()
	defer p.mu.Unlock()
	return len(p.pages)
}
