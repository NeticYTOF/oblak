//go:build manager

package main

import "testing"

// notifyNames dispatches one mention and returns the names on its notify event.
// It fails if the event is missing or if naming anyone asked Slack for anything.
func notifyNames(t *testing.T, m *manager, buf *safeBuf, log *slackLog, channel, ts, user string) [2]interface{} {
	t.Helper()
	before := len(notifies(t, buf))
	log.take()
	dispatchMsg(m, channel, ts, user, "<@U1> look", "")
	if p := log.take(); len(p) != 0 {
		t.Errorf("notify asked Slack for %v", p)
	}
	got := notifies(t, buf)
	if len(got) != before+1 {
		t.Fatalf("notifies = %+v", got)
	}
	data := got[before]["data"].(map[string]interface{})
	return [2]interface{}{data["channel_name"], data["user_name"]}
}

// Cold caches: the event still arrives, with both names present and empty.
func TestNotifyArrivesUnnamedWhenTheCachesAreCold(t *testing.T) {
	f := newFakeSlack(t)
	log := logRequests(f)
	buf := newSafeBuf()
	m := managerWithUser(f, buf, "U1")
	if got := notifyNames(t, m, buf, log, "C1", "10.1", "U9"); got != [2]interface{}{"", ""} {
		t.Errorf("names = %v, want both empty", got)
	}
}

// Warm caches: the channel from boot, the sender from the users cache.
func TestNotifyNamesTheChannelAndSender(t *testing.T) {
	f := newFakeSlack(t)
	log := logRequests(f)
	buf := newSafeBuf()
	m := managerWithUser(f, buf, "U1")
	if _, err := m.sidebar("T1"); err != nil {
		t.Fatalf("sidebar: %v", err)
	}
	// U2 is known only to the users cache; the sidebar's users.list has U9 alone.
	l := m.get("T1")
	l.cache.putUser("U2", personRow(userInfo{ID: "U2", Name: "bob"}))
	l.cache.putUser("U3", nil) // an id Slack said it does not know

	cases := []struct {
		channel, ts, user string
		want              [2]interface{}
	}{
		{"C1", "10.1", "U2", [2]interface{}{"general", "bob"}},
		{"C1", "10.2", "U9", [2]interface{}{"general", "alice"}}, // named by the sidebar
		{"C1", "10.3", "U3", [2]interface{}{"general", ""}},
		{"C404", "10.4", "U2", [2]interface{}{"", "bob"}},
		{"C1", "10.5", "", [2]interface{}{"general", ""}}, // an app post with no user
	}
	for _, c := range cases {
		if got := notifyNames(t, m, buf, log, c.channel, c.ts, c.user); got != c.want {
			t.Errorf("%s in %s: names = %v, want %v", c.user, c.channel, got, c.want)
		}
	}
}
