package main

import (
	"testing"
	"time"
)

// A custom emoji added while the client is open must show up in the picker, not
// ten minutes later when the cached table expires.
func TestANewEmojiDropsTheCachedTable(t *testing.T) {
	f := newFakeSlack(t)
	buf := newSafeBuf()
	m := managerWithUser(f, buf, "U1")
	l := m.get("T1")

	l.emojiMu.Lock()
	l.emojis = map[string]string{"party": "https://example.invalid/party.png"}
	l.emojiAt = time.Now()
	l.emojiMu.Unlock()

	m.dispatch("T1", frame{Type: "emoji_changed", raw: []byte(`{"type":"emoji_changed","subtype":"add","name":"shipit"}`)})

	l.emojiMu.Lock()
	cached, at := l.emojis, l.emojiAt
	l.emojiMu.Unlock()
	if cached != nil || !at.IsZero() {
		t.Errorf("the emoji table survived a change: %+v", cached)
	}
}
