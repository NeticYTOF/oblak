package main

import "sync"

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

func (c *cache) unreadFor(id string) countItem {
	c.mu.Lock()
	defer c.mu.Unlock()
	return c.counts[id]
}
