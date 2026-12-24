package main

// Fixed-size caches. docs/memory.md rule 8: the sidecar's memory does not grow
// with the workspace. Every cap lives here, nowhere else.

const (
	maxCachedChannels   = 4
	maxMessagesPerCache = 200
	maxCachedUsers      = 2000
	maxCachedChannelIDs = 500
)

type cache struct {
	channels map[string][]map[string]interface{}
	users    map[string]map[string]interface{}
	order    []string // insertion order, oldest first
}

func newCache() *cache {
	return &cache{
		channels: make(map[string][]map[string]interface{}),
		users:    make(map[string]map[string]interface{}),
	}
}

// putMessages stores a channel's page and evicts the least recently added
// channel when over the cap.
func (c *cache) putMessages(channelID string, rows []map[string]interface{}) {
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
	if len(c.users) >= maxCachedUsers {
		for k := range c.users {
			delete(c.users, k)
			break
		}
	}
	c.users[id] = u
}
