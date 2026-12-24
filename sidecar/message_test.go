package main

import (
	"errors"
	"os"
	"testing"
)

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

// Opening a channel is one call: header, first page and cursor together.
func TestConversationOpenReturnsHeaderAndPage(t *testing.T) {
	f := newFakeSlack(t)
	buf := newSafeBuf()
	m := managerWithUser(f, buf, "U1")

	got, err := m.conversationOpen("T1", "C1", "", 50)
	if err != nil {
		t.Fatalf("conversation open: %v", err)
	}
	ch := got["channel"].(map[string]interface{})
	if ch["name"] != "general" || ch["members"] != 48 || ch["topic"] != "all hands" {
		t.Errorf("header = %+v", ch)
	}
	msgs := got["messages"].([]wireMessage)
	if len(msgs) != 2 || msgs[0].TS != "1.0" {
		t.Errorf("messages = %+v", msgs)
	}
	if got["next_cursor"] != "cur2" {
		t.Errorf("cursor = %v", got["next_cursor"])
	}

	// a channel with no id is refused before any request goes out
	if _, err := m.conversationOpen("T1", "", "", 50); !errors.Is(err, errBadArgs) {
		t.Errorf("empty channel err = %v", err)
	}
}

// A thumbnail is the only way an image gets on screen: the urls in a message
// need the session cookie, so the UI cannot fetch them itself.
func TestSaveThumbWritesTheThumbnail(t *testing.T) {
	f := newFakeSlack(t)
	buf := newSafeBuf()
	m := managerWithUser(f, buf, "U1")
	dir := t.TempDir()

	got, err := m.saveThumb("T1", "F1", dir+"/t.png")
	if err != nil {
		t.Fatalf("save thumb: %v", err)
	}
	if got["available"] != true || got["bytes"] != 5 {
		t.Errorf("got = %+v", got)
	}
	body, err := os.ReadFile(dir + "/t.png")
	if err != nil {
		t.Fatalf("read back: %v", err)
	}
	if string(body) != "hello" {
		t.Errorf("bytes = %q", body)
	}

	// a file with no thumbnail is not an error, it is a chip
	none, err := m.saveThumb("T1", "F2", dir+"/t2.png")
	if err != nil {
		t.Fatalf("save thumb for a file with none: %v", err)
	}
	if none["available"] != false {
		t.Errorf("got = %+v", none)
	}
	if _, err := m.saveThumb("T1", "", dir+"/x"); !errors.Is(err, errBadArgs) {
		t.Errorf("empty file err = %v", err)
	}
}
