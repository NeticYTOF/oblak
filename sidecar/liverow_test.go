package main

import (
	"testing"
)

// A message that arrives over the socket is the same row conversations.history
// draws. It was not: the live payload was built by hand with five fields, so a file
// or a link preview posted while the user was looking at the channel arrived with no
// `files` and no `cards`, and only appeared after the next page fetch.
func TestALiveMessageCarriesItsFilesAndCards(t *testing.T) {
	f := newFakeSlack(t)
	buf := newSafeBuf()
	m := managerWithUser(f, buf, "U1")

	m.dispatch("T1", frame{Type: "message", raw: []byte(`{"type":"message","channel":"C1","ts":"90.1","user":"U2","text":"here you go",
		"files":[{"id":"F1","name":"notes.txt","mimetype":"text/plain","size":"2048"}],
		"attachments":[{"title":"Card","text":"body"}]}`)})

	var data map[string]interface{}
	for _, ev := range events(t, buf) {
		if ev["event"] == "message_new" {
			data = ev["data"].(map[string]interface{})
		}
	}
	if data == nil {
		t.Fatal("no message_new arrived")
	}
	if data["channel_id"] != "C1" || data["ts"] != "90.1" || data["user_id"] != "U2" || data["text"] != "here you go" {
		t.Errorf("the row lost a field it always had: %+v", data)
	}
	files, _ := data["files"].([]interface{})
	if len(files) != 1 {
		t.Fatalf("files on the live row: %v", data["files"])
	}
	file, _ := files[0].(map[string]interface{})
	if file["name"] != "notes.txt" || file["size"] != float64(2048) {
		t.Errorf("the file read as %+v", file)
	}
	cards, _ := data["cards"].([]interface{})
	if len(cards) != 1 {
		t.Fatalf("cards on the live row: %v", data["cards"])
	}
	card, _ := cards[0].(map[string]interface{})
	if card["title"] != "Card" {
		t.Errorf("the card read as %+v", card)
	}
}

// The flags entry 94 added are on the live row too, not only on the fetched one.
func TestALiveMessageCarriesItsPin(t *testing.T) {
	f := newFakeSlack(t)
	buf := newSafeBuf()
	m := managerWithUser(f, buf, "U1")

	m.dispatch("T1", frame{Type: "message", raw: []byte(`{"type":"message","channel":"C1","ts":"91.1","user":"U2","text":"pinned","pinned_to":["C1"]}`)})

	var data map[string]interface{}
	for _, ev := range events(t, buf) {
		if ev["event"] == "message_new" {
			data = ev["data"].(map[string]interface{})
		}
	}
	if data == nil {
		t.Fatal("no message_new arrived")
	}
	if data["pinned"] != true {
		t.Errorf("a pinned live message read as %+v", data)
	}
}

// One odd field in a frame costs that field, not the frame. The frame decode used to
// be a struct with tags, so a `reply_count` sent as a string dropped the whole frame -
// a message that arrived live and then simply was not there.
func TestAFrameWithAnOddFieldStillArrives(t *testing.T) {
	f := newFakeSlack(t)
	buf := newSafeBuf()
	m := managerWithUser(f, buf, "U1")

	m.dispatch("T1", frame{Type: "message", raw: []byte(`{"type":"message","channel":"C1","ts":"92.1","user":"U2","text":"still here","reply_count":"two"}`)})

	var data map[string]interface{}
	for _, ev := range events(t, buf) {
		if ev["event"] == "message_new" {
			data = ev["data"].(map[string]interface{})
		}
	}
	if data == nil {
		t.Fatal("the frame was dropped for one odd field")
	}
	if data["text"] != "still here" || data["user_id"] != "U2" {
		t.Errorf("the row lost a good field: %+v", data)
	}
}
