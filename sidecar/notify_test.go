//go:build manager

package main

import (
	"fmt"
	"testing"
)

// managerWithUser is managerWith with the signed-in user set, because half of
// what a notification decides is "is this you".
func managerWithUser(f *fakeSlack, buf *safeBuf, userID string) *manager {
	m := managerWith(f, buf)
	m.sessions["T1"].rec.UserID = userID
	return m
}

func notifies(t *testing.T, buf *safeBuf) []map[string]interface{} {
	t.Helper()
	var out []map[string]interface{}
	for _, e := range events(t, buf) {
		if e["event"] == "notify" {
			out = append(out, e)
		}
	}
	return out
}

func dispatchMsg(m *manager, channel, ts, user, text, threadTS string) {
	payload := fmt.Sprintf(`{"type":"message","channel":"%s","ts":"%s","user":"%s","text":%q`,
		channel, ts, user, text)
	if threadTS != "" {
		payload += fmt.Sprintf(`,"thread_ts":"%s"`, threadTS)
	}
	payload += "}"
	m.dispatch("T1", frame{Type: "message", raw: []byte(payload)})
}

// A mention notifies, and the reason says why, so the UI can draw it as a
// mention instead of a vague badge.
func TestMentionNotifies(t *testing.T) {
	f := newFakeSlack(t)
	buf := newSafeBuf()
	m := managerWithUser(f, buf, "U1")

	dispatchMsg(m, "C1", "10.1", "U2", "hey <@U1> can you look", "")
	got := notifies(t, buf)
	if len(got) != 1 {
		t.Fatalf("notifies = %+v", got)
	}
	data := got[0]["data"].(map[string]interface{})
	reasons := data["reasons"].([]interface{})
	if len(reasons) != 1 || reasons[0] != "mention" {
		t.Errorf("reasons = %+v", reasons)
	}
	if data["unread_hint"] != float64(1) {
		t.Errorf("hint = %v", data["unread_hint"])
	}

	// the <@U1|name> form is the same mention
	buf2 := newSafeBuf()
	m2 := managerWithUser(f, buf2, "U1")
	dispatchMsg(m2, "C1", "10.2", "U2", "hi <@U1|aarav> again", "")
	if len(notifies(t, buf2)) != 1 {
		t.Error("named mention did not notify")
	}

	// and a mention of somebody else does not
	buf3 := newSafeBuf()
	m3 := managerWithUser(f, buf3, "U1")
	dispatchMsg(m3, "C1", "10.3", "U2", "hey <@U5> look", "")
	if len(notifies(t, buf3)) != 0 {
		t.Error("somebody else's mention notified")
	}
}

// Your own message never notifies and never counts: the badge on the channel you
// are typing in is the one thing that would look obviously broken.
func TestOwnMessageDoesNotNotify(t *testing.T) {
	f := newFakeSlack(t)
	buf := newSafeBuf()
	m := managerWithUser(f, buf, "U1")

	dispatchMsg(m, "C1", "11.1", "U1", "my own <@U1> mention of myself", "")
	if n := notifies(t, buf); len(n) != 0 {
		t.Fatalf("own message notified: %+v", n)
	}
	if evs := events(t, buf); len(evs) != 1 || evs[0]["event"] != "message_new" {
		t.Errorf("events = %+v", evs)
	}
}

// A DM notifies without a mention, because a DM is addressed to you by existing.
func TestDmNotifiesWithReason(t *testing.T) {
	f := newFakeSlack(t)
	buf := newSafeBuf()
	m := managerWithUser(f, buf, "U1")

	if _, err := m.openDM("T1", []string{"U9"}); err != nil {
		t.Fatalf("open dm: %v", err)
	}
	dispatchMsg(m, "D77", "12.1", "U9", "you around?", "")
	got := notifies(t, buf)
	if len(got) != 1 {
		t.Fatalf("notifies = %+v", got)
	}
	reasons := got[0]["data"].(map[string]interface{})["reasons"].([]interface{})
	if len(reasons) != 1 || reasons[0] != "dm" {
		t.Errorf("reasons = %+v", reasons)
	}

	// an unknown G id is not guessed into a DM: no reason, no notification
	buf2 := newSafeBuf()
	m2 := managerWithUser(f, buf2, "U1")
	dispatchMsg(m2, "G99", "12.2", "U9", "just chatter", "")
	if len(notifies(t, buf2)) != 0 {
		t.Error("unknown G channel notified as a dm")
	}
}

// A reply in a thread you follow notifies; the same reply in a thread you do not
// follow does not, because following is the only thing that makes a thread yours.
func TestThreadReplyNotifiesOnlyWhenFollowed(t *testing.T) {
	f := newFakeSlack(t)
	buf := newSafeBuf()
	m := managerWithUser(f, buf, "U1")

	dispatchMsg(m, "C1", "20.2", "U2", "reply one", "20.0")
	if n := notifies(t, buf); len(n) != 0 {
		t.Fatalf("unfollowed thread notified: %+v", n)
	}

	if err := m.followThread("T1", "C1", "20.0", true); err != nil {
		t.Fatalf("follow: %v", err)
	}
	dispatchMsg(m, "C1", "20.3", "U2", "reply two", "20.0")
	got := notifies(t, buf)
	if len(got) != 1 {
		t.Fatalf("notifies = %+v", got)
	}
	reasons := got[0]["data"].(map[string]interface{})["reasons"].([]interface{})
	if len(reasons) != 1 || reasons[0] != "thread_reply" {
		t.Errorf("reasons = %+v", reasons)
	}

	// unfollowing turns it off again
	if err := m.followThread("T1", "C1", "20.0", false); err != nil {
		t.Fatalf("unfollow: %v", err)
	}
	dispatchMsg(m, "C1", "20.4", "U2", "reply three", "20.0")
	if len(notifies(t, buf)) != 1 {
		t.Error("an unfollowed thread still notified")
	}
}

// One message, one notification, even when Slack delivers the frame twice after
// a reconnect, and even when it is a mention inside a DM.
func TestNotifyDedupesAndKeepsReasons(t *testing.T) {
	f := newFakeSlack(t)
	buf := newSafeBuf()
	m := managerWithUser(f, buf, "U1")

	if _, err := m.openDM("T1", []string{"U9"}); err != nil {
		t.Fatalf("open dm: %v", err)
	}
	dispatchMsg(m, "D77", "30.1", "U9", "<@U1> ping", "")
	dispatchMsg(m, "D77", "30.1", "U9", "<@U1> ping", "")

	got := notifies(t, buf)
	if len(got) != 1 {
		t.Fatalf("notifies = %+v", got)
	}
	reasons := got[0]["data"].(map[string]interface{})["reasons"].([]interface{})
	if len(reasons) != 2 || reasons[0] != "mention" || reasons[1] != "dm" {
		t.Errorf("reasons = %+v", reasons)
	}
}

// The hint resets when Slack's own counts arrive (sidebar) and when a channel is
// read, so it can never drift into a badge that will not go away.
func TestUnreadHintResetsOnSidebarAndRead(t *testing.T) {
	f := newFakeSlack(t)
	buf := newSafeBuf()
	m := managerWithUser(f, buf, "U1")

	dispatchMsg(m, "C1", "40.1", "U2", "one", "")
	dispatchMsg(m, "C1", "40.2", "U2", "two", "")
	l := m.get("T1")
	rows, total, anyMention := l.note.hintRows()
	if len(rows) != 1 || total != 2 || anyMention {
		t.Fatalf("hints = %+v total %d mention %v", rows, total, anyMention)
	}

	if _, err := m.sidebar("T1"); err != nil {
		t.Fatalf("sidebar: %v", err)
	}
	rows, total, _ = l.note.hintRows()
	if len(rows) != 0 || total != 0 {
		t.Fatalf("hint survived the sidebar: %+v", rows)
	}

	dispatchMsg(m, "C1", "40.3", "U2", "<@U1> three", "")
	if err := m.markRead("T1", "C1", "40.3"); err != nil {
		t.Fatalf("mark read: %v", err)
	}
	rows, total, _ = l.note.hintRows()
	if len(rows) != 0 || total != 0 {
		t.Fatalf("hint survived mark_read: %+v", rows)
	}
}

// The dedupe set is bounded, so a long session cannot grow it forever.
func TestNotifySeenSetIsBounded(t *testing.T) {
	n := newNotifier()
	for i := 0; i < notifierSeenMax*3; i++ {
		n.firstTime(fmt.Sprintf("C1|%d", i))
	}
	if len(n.seen) > notifierSeenMax {
		t.Fatalf("seen set grew to %d", len(n.seen))
	}
	// and it still remembers the newest key
	if !n.firstTime("C1|newest") {
		t.Error("a new key was treated as seen")
	}
}

func TestMentionParsing(t *testing.T) {
	cases := []struct {
		text string
		want bool
	}{
		{"<@U1>", true},
		{"<@U1|aarav>", true},
		{"ping <@U12> and <@U1>", true},
		{"<@U11>", false},
		{"no mention at all", false},
		{"", false},
		{"<@u1>", false}, // Slack ids are uppercase
	}
	for _, c := range cases {
		if got := mentionsUser(c.text, "U1"); got != c.want {
			t.Errorf("mentionsUser(%q) = %v, want %v", c.text, got, c.want)
		}
	}
}

// A frame Slack sends twice - a reconnect replay, or a flapping link - is one
// message. It used to notify once but count twice, so the badge on a channel
// drifted upward with nobody having written to it.
func TestTheSameFrameCountsOnce(t *testing.T) {
	f := newFakeSlack(t)
	buf := newSafeBuf()
	m := managerWithUser(f, buf, "U1")

	dispatchMsg(m, "C1", "70.1", "U2", "<@U1> are you there", "")
	dispatchMsg(m, "C1", "70.1", "U2", "<@U1> are you there", "")

	if got := notifies(t, buf); len(got) != 1 {
		t.Fatalf("notifies = %d, want 1", len(got))
	}
	rows, total, _ := m.get("T1").note.hintRows()
	if len(rows) != 1 || total != 1 {
		t.Errorf("hints = %+v total = %d, want one message", rows, total)
	}
}

// A frame with no user (a bot post without one) is not treated as your own
// message, and an empty channel is dropped instead of creating a hint row.
func TestNotifySkipsJunkFrames(t *testing.T) {
	f := newFakeSlack(t)
	buf := newSafeBuf()
	m := managerWithUser(f, buf, "U1")

	m.note("T1", "", "50.1", "U2", "<@U1> nowhere", "")
	if len(notifies(t, buf)) != 0 {
		t.Error("a frame with no channel notified")
	}
	if rows, _, _ := m.get("T1").note.hintRows(); len(rows) != 0 {
		t.Errorf("hints = %+v", rows)
	}
}

// Answering in a thread is what makes a thread yours, so the reply after yours
// notifies without anyone calling follow_thread.
func TestSendingIntoAThreadFollowsIt(t *testing.T) {
	f := newFakeSlack(t)
	buf := newSafeBuf()
	m := managerWithUser(f, buf, "U1")

	if _, err := m.send("T1", "C1", "my answer", "60.0", "cid-1", false); err != nil {
		t.Fatalf("send: %v", err)
	}
	dispatchMsg(m, "C1", "60.1", "U2", "thanks", "60.0")
	got := notifies(t, buf)
	if len(got) != 1 {
		t.Fatalf("notifies = %+v", got)
	}
	reasons := got[0]["data"].(map[string]interface{})["reasons"].([]interface{})
	if len(reasons) != 1 || reasons[0] != "thread_reply" {
		t.Errorf("reasons = %+v", reasons)
	}
}
