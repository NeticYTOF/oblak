package main

import (
	"fmt"
	"testing"
)

// The cache evicts the oldest profile, not whichever one the map hands back: a
// page being drawn must not lose the profile it just fetched.
func TestThePeopleCacheEvictsTheOldest(t *testing.T) {
	c := newCache()
	for i := 0; i < maxCachedUsers; i++ {
		c.putUser(fmt.Sprintf("U%d", i), map[string]interface{}{"id": fmt.Sprintf("U%d", i)})
	}
	if _, ok := c.user("U0"); !ok {
		t.Fatal("the fixture is wrong")
	}
	c.putUser("UNEW", map[string]interface{}{"id": "UNEW"})

	if _, ok := c.user("U0"); ok {
		t.Error("the oldest profile survived the eviction")
	}
	if _, ok := c.user("UNEW"); !ok {
		t.Error("the profile just cached was evicted")
	}
	if _, ok := c.user(fmt.Sprintf("U%d", maxCachedUsers-1)); !ok {
		t.Error("a recent profile was evicted before an older one")
	}
}

// A forgotten id must not let the order grow without bound.
func TestThePeopleOrderStaysSmall(t *testing.T) {
	c := newCache()
	for i := 0; i < maxCachedUsers*6; i++ {
		id := fmt.Sprintf("U%d", i)
		c.putUser(id, map[string]interface{}{"id": id})
		c.forgetUser(id)
	}
	c.mu.Lock()
	order := len(c.userOrder)
	users := len(c.users)
	c.mu.Unlock()
	if order > 4*maxCachedUsers {
		t.Errorf("order grew to %d entries for %d users", order, users)
	}
}
