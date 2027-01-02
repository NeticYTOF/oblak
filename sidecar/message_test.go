package main

import (
	"encoding/json"
	"errors"
	"os"
	"testing"
)

// A message from an app can carry a row of buttons, and a terminal cannot press one. The wire says
// how many of a message's blocks are interactive so the row can say so; blocks that are only text
// count as none, and a block of the wrong shape costs nothing (review-log 393). The JSON here is
// Slack's block-kit shape from its own docs: a section, an actions row, and a section with an
// accessory.
func TestInteractiveBlocksAreCounted(t *testing.T) {
	withButtons := `{"ts":"1.0","text":"deploy?","blocks":[
		{"type":"section","text":{"type":"mrkdwn","text":"deploy?"}},
		{"type":"actions","elements":[{"type":"button","text":{"type":"plain_text","text":"Yes"}}]},
		{"type":"section","text":{"type":"mrkdwn","text":"pick one"},"accessory":{"type":"static_select"}}]}`
	var msg slackMessage
	if err := json.Unmarshal([]byte(withButtons), &msg); err != nil {
		t.Fatalf("decode: %v", err)
	}
	if w := toWireMessage(msg, ""); w.Blocks != 2 {
		t.Fatalf("blocks = %d, want 2", w.Blocks)
	}

	textOnly := `{"ts":"2.0","text":"plain","blocks":[{"type":"section","text":{"type":"mrkdwn","text":"plain"}}]}`
	var m2 slackMessage
	if err := json.Unmarshal([]byte(textOnly), &m2); err != nil {
		t.Fatalf("decode: %v", err)
	}
	if w := toWireMessage(m2, ""); w.Blocks != 0 {
		t.Fatalf("text blocks counted as interactive: %d", w.Blocks)
	}

	junk := `{"ts":"3.0","text":"x","blocks":["not a block", 7, null]}`
	var m3 slackMessage
	if err := json.Unmarshal([]byte(junk), &m3); err != nil {
		t.Fatalf("a bad block must not cost the message: %v", err)
	}
	if w := toWireMessage(m3, ""); w.Blocks != 0 || w.TS != "3.0" {
		t.Fatalf("junk blocks: %+v", w)
	}
}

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
		{ID: "F2", Name: "tiny.png", Mimetype: "image/png", Size: 900, Thumb64: "https://t/64",
			Width: 1920, Height: 1080},
	}

	w := toWireMessage(msg, "")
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
	// A picture carries the pixel size 10.7's card prints, and a text file carries none
	// rather than a zero the card would have to know to skip.
	if w.Files[1].Width != 1920 || w.Files[1].Height != 1080 {
		t.Errorf("picture size = %dx%d", w.Files[1].Width, w.Files[1].Height)
	}
	if w.Files[0].Width != 0 || w.Files[0].Height != 0 {
		t.Errorf("a text file has no picture size: %+v", w.Files[0])
	}
}

// Slack sends a picture's pixel size as numbers or as strings; either is a size, and a file
// that has none costs only itself.
func TestSlackFileReadsThePixelSize(t *testing.T) {
	var f slackFile
	if err := json.Unmarshal([]byte(`{"id":"F1","name":"a.png","original_w":1920,"original_h":"1080"}`), &f); err != nil {
		t.Fatal(err)
	}
	if f.Width != 1920 || f.Height != 1080 {
		t.Errorf("size = %dx%d", f.Width, f.Height)
	}
	var none slackFile
	if err := json.Unmarshal([]byte(`{"id":"F2","original_w":"wide"}`), &none); err != nil {
		t.Fatal(err)
	}
	if none.Width != 0 || none.Height != 0 {
		t.Errorf("a nonsense size was taken: %+v", none)
	}
}

// An app message with no user still has to draw as something, and a bot id is
// honest about what it is.
func TestToWireMessageFallsBackToBotID(t *testing.T) {
	w := toWireMessage(slackMessage{TS: "11.1", BotID: "B9", Text: "deploy finished"}, "")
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

// A link preview or a bot card has to reach the UI as something drawable, or the
// message is a blank row with a timestamp.
func TestToWireMessageKeepsCards(t *testing.T) {
	msg := slackMessage{TS: "12.1", User: "U2", Text: ""}
	msg.Attachments = []slackAttachment{
		{Title: "a post", TitleLink: "https://x/p", Text: "the body", ServiceName: "github"},
		{Fallback: "only a fallback"},
		{FromURL: "https://y/q", ThumbURL: "https://y/t.png"},
	}
	w := toWireMessage(msg, "")
	if len(w.Cards) != 3 {
		t.Fatalf("cards = %+v", w.Cards)
	}
	if w.Cards[0].Title != "a post" || w.Cards[0].Link != "https://x/p" || w.Cards[0].Service != "github" {
		t.Errorf("first card = %+v", w.Cards[0])
	}
	// nothing drawable falls back to the one field Slack always sends
	if w.Cards[1].Text != "only a fallback" {
		t.Errorf("fallback card = %+v", w.Cards[1])
	}
	// from_url becomes the link when there is no title link, and the thumb the image
	if w.Cards[2].Link != "https://y/q" || w.Cards[2].Image != "https://y/t.png" {
		t.Errorf("third card = %+v", w.Cards[2])
	}
}

// A bot that posts a pile of cards must not turn one row into a page.
func TestToWireMessageCapsCards(t *testing.T) {
	msg := slackMessage{TS: "13.1"}
	for i := 0; i < 20; i++ {
		msg.Attachments = append(msg.Attachments, slackAttachment{Title: "card"})
	}
	if n := len(toWireMessage(msg, "").Cards); n != 4 {
		t.Errorf("cards kept = %d", n)
	}
}

// A reply can be broadcast to its channel; a top-level message cannot, and the
// flag is dropped rather than sent as something Slack ignores.
func TestSendBroadcastsAThreadReply(t *testing.T) {
	f := newFakeSlack(t)
	buf := newSafeBuf()
	m := managerWithUser(f, buf, "U1")

	if _, err := m.send("T1", "C1", "also to the channel", "70.0", "cid-b", true); err != nil {
		t.Fatalf("send: %v", err)
	}
	if f.posted["reply_broadcast"] != "true" {
		t.Errorf("broadcast not sent: %+v", f.posted)
	}

	delete(f.posted, "reply_broadcast")
	if _, err := m.send("T1", "C1", "top level", "", "cid-c", true); err != nil {
		t.Fatalf("send: %v", err)
	}
	if _, ok := f.posted["reply_broadcast"]; ok {
		t.Error("broadcast was sent on a top-level message")
	}
}
