package main

import "testing"

// A message row must not need a second request to know it was edited, reacted
// to, or had a file on it. This is the one conversion that guarantees that.
func TestToWireMessageCarriesWhatARowDraws(t *testing.T) {
	msg := slackMessage{
		TS: "10.1", User: "U2", Text: "shipped it", ThreadTS: "10.0",
		ReplyCount: 3, ReplyUsers: []string{"U1", "U3"}, LatestReply: "10.9",
	}
	msg.Edited = &struct {
		TS string `json:"ts"`
	}{TS: "10.5"}
	msg.Reactions = []slackReaction{{Name: "tada", Count: 2, Users: []string{"U1", "U3"}}}
	msg.Files = []slackFile{
		{ID: "F1", Name: "log.txt", Mimetype: "text/plain", Size: 12, Thumb: "https://t/360"},
		{ID: "F2", Name: "tiny.png", Mimetype: "image/png", Size: 900, Thumb64: "https://t/64"},
	}

	w := toWireMessage(msg)
	if w.EditedTS != "10.5" {
		t.Errorf("edited = %q", w.EditedTS)
	}
	if len(w.Reactions) != 1 || w.Reactions[0].Name != "tada" || w.Reactions[0].Count != 2 {
		t.Errorf("reactions = %+v", w.Reactions)
	}
	if len(w.Files) != 2 {
		t.Fatalf("files = %+v", w.Files)
	}
	if w.Files[0].Thumb != "https://t/360" {
		t.Errorf("first thumb = %q", w.Files[0].Thumb)
	}
	// the small thumbnail is the fallback, not nothing
	if w.Files[1].Thumb != "https://t/64" {
		t.Errorf("fallback thumb = %q", w.Files[1].Thumb)
	}
	if w.ReplyCount != 3 || w.LatestReply != "10.9" || len(w.ReplyUsers) != 2 {
		t.Errorf("thread fields = %+v", w)
	}
}

// An app message with no user still has to draw as something, and a bot id is
// honest about what it is.
func TestToWireMessageFallsBackToBotID(t *testing.T) {
	w := toWireMessage(slackMessage{TS: "11.1", BotID: "B9", Text: "deploy finished"})
	if w.UserID != "B9" {
		t.Errorf("user id = %q", w.UserID)
	}
	if w.EditedTS != "" || w.Reactions != nil || w.Files != nil {
		t.Errorf("empty fields were invented: %+v", w)
	}
}

// The history path and the thread path both go through the same conversion, so a
// reaction drawn in a channel also draws inside its thread.
func TestHistoryAndThreadAgreeOnShape(t *testing.T) {
	f := newFakeSlack(t)
	m := managerWith(f, newSafeBuf())

	hist, err := m.history("T1", "C1", "", 50, "", "")
	if err != nil {
		t.Fatalf("history: %v", err)
	}
	thr, err := m.thread("T1", "C1", "1.0", "", 50)
	if err != nil {
		t.Fatalf("thread: %v", err)
	}
	if len(hist.Messages) == 0 || len(thr.Replies) == 0 {
		t.Fatalf("empty pages: %d %d", len(hist.Messages), len(thr.Replies))
	}
	if hist.Messages[0].TS != "1.0" || thr.Replies[0].TS != "1.0" {
		t.Errorf("shapes disagree: %+v %+v", hist.Messages[0], thr.Replies[0])
	}
}
