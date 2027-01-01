package main

// The queue between a frame handler and the client's pipe, and the one goroutine that
// writes events out of it. The socket reader must never wait on a write: it is the
// goroutine that answers Slack's pings, and a client that stops reading used to take the
// socket - and every command reply behind the same lock - down with it. See
// docs/design-queue-and-session.md.

import (
	"context"
	"fmt"
	"sync"
)

// queueDepth is how many events are held before the oldest is dropped. A ring, not a
// promise: big enough that a slow paint never fills it, small enough that a client which
// has genuinely stopped costs a few hundred kilobytes.
const queueDepth = 1024

// queued is one event waiting to be written. key is empty when the event cannot be merged
// with an older one of the same kind.
type queued struct {
	name string
	data interface{}
	key  string
}

type queue struct {
	sink func(ctx context.Context, name string, data interface{}) error

	mu    sync.Mutex
	held  []queued
	drops int
	wake  chan struct{}
}

func newQueue(sink func(ctx context.Context, name string, data interface{}) error) *queue {
	return &queue{sink: sink, wake: make(chan struct{}, 1)}
}

// mergeKey names the events where only the newest is worth drawing: a state that has been
// overtaken, a sidebar that is stale for the same reason, a person's presence.
func mergeKey(name string, data interface{}) string {
	switch name {
	case "session":
		return "session"
	case "stale":
		if m, ok := data.(obj); ok {
			if what, ok := m["what"].(string); ok {
				return "stale:" + what
			}
		}
	case "presence":
		if m, ok := data.(obj); ok {
			if who, ok := m["user_id"].(string); ok {
				return "presence:" + who
			}
		}
	case "user_upsert":
		// a page of messages names dozens of people; only the newest record of each is
		// worth drawing, and without this they push message events out of a full queue
		if m, ok := data.(obj); ok {
			if u, ok := m["user"].(wireUser); ok {
				return "user:" + u.ID
			}
		}
	}
	return ""
}

// push hands an event over and returns. It never waits for the write.
func (q *queue) push(name string, data interface{}) {
	key := mergeKey(name, data)
	q.mu.Lock()
	if key != "" {
		for i := range q.held {
			if q.held[i].key == key {
				q.held[i].data = data
				q.mu.Unlock()
				q.signal()
				return
			}
		}
	}
	if len(q.held) == queueDepth {
		// the oldest goes; the count is said once the queue has drained
		q.held = q.held[1:]
		q.drops++
	}
	q.held = append(q.held, queued{name: name, data: data, key: key})
	q.mu.Unlock()
	q.signal()
}

func (q *queue) signal() {
	select {
	case q.wake <- struct{}{}:
	default:
	}
}

// take removes everything held, oldest first.
func (q *queue) take() []queued {
	q.mu.Lock()
	defer q.mu.Unlock()
	if len(q.held) == 0 {
		return nil
	}
	out := make([]queued, len(q.held))
	copy(out, q.held)
	q.held = q.held[:0]
	return out
}

// flush writes what is waiting, now. It is called before a reply, because the client that
// asked for the reply is reading: an event must not land after the answer to the command
// that caused it.
func (q *queue) flush() {
	q.write(q.take(), context.Background())
	q.sayDrops()
}

// sayDrops says how many events went missing, once, after the queue has drained.
func (q *queue) sayDrops() {
	q.mu.Lock()
	n := q.drops
	q.drops = 0
	q.mu.Unlock()
	if n > 0 {
		_ = q.sink(context.Background(), "error", obj{"message": fmt.Sprintf(
			"%d events were dropped while the app was not reading; leaving this channel and coming back reloads it", n)})
	}
}

func (q *queue) write(from []queued, ctx context.Context) {
	for _, one := range from {
		_ = q.sink(ctx, one.name, one.data)
	}
}

// run writes events until the workspace ends, then drains what is left with a context that
// is not the one that just ended: the last thing said is often "expired", and the
// cancellation that produced it must not swallow it.
func (q *queue) run(ctx context.Context) {
	for {
		select {
		case <-ctx.Done():
			q.write(q.take(), context.Background())
			return
		case <-q.wake:
			q.write(q.take(), ctx)
			q.sayDrops()
		}
	}
}
