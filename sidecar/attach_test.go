
package main

import (
	"encoding/json"
	"testing"
)

// The shapes below are Slack's documented ones, as slack-go/slack declares them in
// files.go, attachments.go and reactions.go: a file is id, name, mimetype, size
// (integer), thumb_360, url_private; a reaction is name, count (integer), users; an
// attachment is fallback, title, title_link, text, image_url. They are written out
// here rather than built from our own structs, so a field we rename or mistype shows
// up as a failure rather than as a fixture that agrees with us.

// A file, a reaction and an attachment each keep the fields that decoded.
func TestAFileKeepsItsGoodFields(t *testing.T) {
	raw := `{"type":"message","ts":"1700000000.000100","text":"here","files":[
		{"id":"F1","name":"notes.txt","mimetype":"text/plain","size":"2048","thumb_360":{"w":1},"url_private":"https://files.slack.com/f1"},
		"not-a-file",
		{"id":"F2","name":"plain.txt","mimetype":"text/plain","size":10}
	],"reactions":[{"name":"tada","count":"3","users":["U1",{"x":1},"U2"]}],
	"attachments":[{"fallback":"f","title":"Card","title_link":{"href":"https://x"},"text":"body","image_url":"https://img"}]}`
	var msg slackMessage
	if err := json.Unmarshal([]byte(raw), &msg); err != nil {
		t.Fatalf("the message did not decode at all: %v", err)
	}
	if msg.Text != "here" {
		t.Errorf("the message text was lost: %q", msg.Text)
	}
	if len(msg.Files) != 2 {
		t.Fatalf("files kept: %d, want the two objects", len(msg.Files))
	}
	f := msg.Files[0]
	if f.ID != "F1" || f.Name != "notes.txt" || f.Mimetype != "text/plain" || f.URL != "https://files.slack.com/f1" {
		t.Errorf("the odd file lost a good field: %+v", f)
	}
	if f.Size != 2048 {
		t.Errorf("a size sent as a string read as %d, want 2048", f.Size)
	}
	if f.Thumb != "" {
		t.Errorf("a thumb that is not a string read as %q, want empty", f.Thumb)
	}
	if msg.Files[1].Name != "plain.txt" || msg.Files[1].Size != 10 {
		t.Errorf("the ordinary file after the odd one was hurt: %+v", msg.Files[1])
	}
	if len(msg.Reactions) != 1 {
		t.Fatalf("reactions kept: %d, want 1", len(msg.Reactions))
	}
	r := msg.Reactions[0]
	if r.Name != "tada" || r.Count != 3 {
		t.Errorf("the reaction lost a good field: %+v", r)
	}
	if len(r.Users) != 2 || r.Users[0] != "U1" || r.Users[1] != "U2" {
		t.Errorf("the user list read as %v, want the two strings", r.Users)
	}
	if len(msg.Attachments) != 1 {
		t.Fatalf("attachments kept: %d, want 1", len(msg.Attachments))
	}
	a := msg.Attachments[0]
	if a.Title != "Card" || a.Text != "body" || a.ImageURL != "https://img" || a.Fallback != "f" {
		t.Errorf("the attachment lost a good field: %+v", a)
	}
	if a.TitleLink != "" {
		t.Errorf("a title_link that is not a string read as %q, want empty", a.TitleLink)
	}
}

// The ordinary shapes decode exactly as the struct tags said they did.
func TestOrdinaryFilesDecodeAsBefore(t *testing.T) {
	raw := `{"files":[{"id":"F1","name":"a.txt","title":"A","mimetype":"text/plain","size":7,"mode":"hosted","thumb_360":"https://t","thumb_64":"https://t64","url_private":"https://u"}],
	"reactions":[{"name":"tada","count":2,"users":["U1","U3"]}],
	"attachments":[{"fallback":"fb","title":"T","title_link":"https://l","text":"body","from_url":"https://f","service_name":"svc","image_url":"https://i","thumb_url":"https://th"}]}`
	var msg slackMessage
	if err := json.Unmarshal([]byte(raw), &msg); err != nil {
		t.Fatalf("decode: %v", err)
	}
	wantFile := slackFile{ID: "F1", Name: "a.txt", Title: "A", Mimetype: "text/plain", Size: 7, Mode: "hosted", Thumb: "https://t", Thumb64: "https://t64", URL: "https://u"}
	if len(msg.Files) != 1 || msg.Files[0] != wantFile {
		t.Errorf("file read as %+v, want %+v", msg.Files, wantFile)
	}
	wantReaction := slackReaction{Name: "tada", Count: 2, Users: []string{"U1", "U3"}}
	if len(msg.Reactions) != 1 || msg.Reactions[0].Name != wantReaction.Name || msg.Reactions[0].Count != wantReaction.Count || len(msg.Reactions[0].Users) != 2 {
		t.Errorf("reaction read as %+v, want %+v", msg.Reactions, wantReaction)
	}
	wantAttachment := slackAttachment{Fallback: "fb", Title: "T", TitleLink: "https://l", Text: "body", FromURL: "https://f", ServiceName: "svc", ImageURL: "https://i", ThumbURL: "https://th"}
	if len(msg.Attachments) != 1 || msg.Attachments[0] != wantAttachment {
		t.Errorf("attachment read as %+v, want %+v", msg.Attachments, wantAttachment)
	}
}
