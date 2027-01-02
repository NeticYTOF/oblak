package main

// Cloud drafts, both halves: what is sent to Slack's own draft endpoints, and what comes
// back from them. Three things in these shapes are not guessable and each one ruins the
// feature quietly if it is wrong, so each has its own test.

import (
	"context"
	"encoding/json"
	"strings"
	"testing"
)

func TestDraftsListReadsTheWordsAndThePlaceOutOfWhatSlackSends(t *testing.T) {
	srv, _ := aSlackThatAnswers(t, map[string]string{
		"drafts.list": `{"ok":true,"drafts":[
			{"id":"D1","date_created":"1700000000","destinations":[{"channel_id":"C1"}],
			 "blocks":[{"type":"rich_text","elements":[{"type":"rich_text_section","elements":[{"type":"text","text":"half a thought"}]}]}]},
			{"id":"D2","date_created":1700000001,"channel_id":"C2","text":"the flat shape","thread_ts":"1.0"}]}`,
	})
	w := aWorkspaceFor(srv.URL)

	got, err := w.drafts(context.Background(), args{})
	if err != nil {
		t.Fatalf("drafts: %v", err)
	}
	answered := got.(obj)
	rows, ok := answered["drafts"].([]wireDraft)
	if !ok || len(rows) != 2 {
		t.Fatalf("drafts = %v", answered["drafts"])
	}
	// the web client's shape: no channel_id and no text, both inside destinations and blocks
	if rows[0].ID != "D1" || rows[0].ChannelID != "C1" || rows[0].Text != "half a thought" {
		t.Fatalf("a draft with blocks and destinations reads %+v", rows[0])
	}
	// and the flat shape somebody else's client sends still works
	if rows[1].ChannelID != "C2" || rows[1].Text != "the flat shape" || rows[1].ThreadTS != "1.0" {
		t.Fatalf("a flat draft reads %+v", rows[1])
	}
	// the created time arrives as a string once and a number once, and both survive
	if rows[0].Created != 1700000000 || rows[1].Created != 1700000001 {
		t.Fatalf("created = %d and %d", rows[0].Created, rows[1].Created)
	}
	if answered["count"] != 2 {
		t.Fatalf("count = %v", answered["count"])
	}
}

func TestADraftIsWrittenTheWaySlacksOwnClientWritesIt(t *testing.T) {
	srv, seen := aSlackThatAnswers(t, map[string]string{
		"drafts.create": `{"ok":true,"draft":{"id":"D9","channel_id":"C1","text":"half a thought"}}`,
	})
	w := aWorkspaceFor(srv.URL)

	if _, err := w.saveDraft(context.Background(), args{ChannelID: "C1", Text: "half a thought", ThreadTS: "1.0"}); err != nil {
		t.Fatalf("saveDraft: %v", err)
	}
	all := seen()
	if len(all) != 1 || all[0].method != "drafts.create" {
		t.Fatalf("posted %+v", all)
	}
	form := all[0].form
	// the three that are refused or silently ignored when they are missing or flat
	if form.Get("is_from_composer") != "false" {
		t.Fatalf("is_from_composer = %q, and a draft without it is refused outright", form.Get("is_from_composer"))
	}
	if form.Get("client_msg_id") == "" {
		t.Fatal("no client_msg_id was sent")
	}
	if form.Get("file_ids") != "[]" {
		t.Fatalf("file_ids = %q", form.Get("file_ids"))
	}
	if form.Get("channel_id") != "" || form.Get("text") != "" {
		t.Fatalf("a flat channel_id or text was sent as well: %v", form)
	}
	var destinations []struct {
		ChannelID string `json:"channel_id"`
		ThreadTS  string `json:"thread_ts"`
	}
	if err := json.Unmarshal([]byte(form.Get("destinations")), &destinations); err != nil {
		t.Fatalf("destinations is not json: %v", err)
	}
	if len(destinations) != 1 || destinations[0].ChannelID != "C1" || destinations[0].ThreadTS != "1.0" {
		t.Fatalf("destinations = %+v", destinations)
	}
	blocks := form.Get("blocks")
	if !strings.Contains(blocks, `"rich_text"`) || !strings.Contains(blocks, "half a thought") {
		t.Fatalf("blocks = %q", blocks)
	}
}

func TestOneDraftIsReadFromTheListBecauseThereIsNoInfoToAsk(t *testing.T) {
	srv, seen := aSlackThatAnswers(t, map[string]string{
		"drafts.list": `{"ok":true,"drafts":[{"id":"D1","channel_id":"C1","text":"one"},{"id":"D2","channel_id":"C2","text":"two"}]}`,
	})
	w := aWorkspaceFor(srv.URL)

	got, err := w.draft(context.Background(), args{DraftID: "D2"})
	if err != nil {
		t.Fatalf("draft: %v", err)
	}
	if one, ok := got.(obj)["draft"].(wireDraft); !ok || one.ID != "D2" || one.Text != "two" {
		t.Fatalf("draft = %v", got)
	}
	if all := seen(); len(all) != 1 || all[0].method != "drafts.list" {
		t.Fatalf("posted %+v, wanted one drafts.list and no drafts.info", all)
	}

	if _, err := w.draft(context.Background(), args{DraftID: "D404"}); err == nil || !said(err, "draft_not_found") {
		t.Fatalf("a draft that is not there came back as %v", err)
	}
}

func TestEditingADraftWritesTheNewOneBeforeDeletingTheOld(t *testing.T) {
	srv, seen := aSlackThatAnswers(t, map[string]string{
		"drafts.create": `{"ok":true,"draft":{"id":"D9","channel_id":"C1","text":"the new words"}}`,
	})
	w := aWorkspaceFor(srv.URL)

	if _, err := w.editDraft(context.Background(), args{DraftID: "D1", ChannelID: "C1", Text: "the new words", TS: "1700000000.5"}); err != nil {
		t.Fatalf("editDraft: %v", err)
	}
	all := seen()
	if len(all) != 2 || all[0].method != "drafts.create" || all[1].method != "drafts.delete" {
		t.Fatalf("posted %+v, wanted the create before the delete", all)
	}
	if got := all[1].form.Get("draft_id"); got != "D1" {
		t.Fatalf("deleted %q", got)
	}
	// the ts goes to microseconds, so a draft somebody changed elsewhere is not taken away
	if got := all[1].form.Get("client_last_updated_ts"); got != "1700000000.500000" {
		t.Fatalf("client_last_updated_ts = %q, wanted it padded to microseconds", got)
	}
}

func TestAWorkspaceWithoutCloudDraftsSaysSoInOneCode(t *testing.T) {
	srv, _ := aSlackThatAnswers(t, map[string]string{
		"drafts.list": `{"ok":false,"error":"unknown_method"}`,
	})
	w := aWorkspaceFor(srv.URL)

	_, err := w.drafts(context.Background(), args{})
	if err == nil {
		t.Fatal("a workspace that does not know drafts.list came back as an empty list")
	}
	if !said(err, "no_cloud_drafts") {
		t.Fatalf("the refusal came back as %v, wanted the one code the interface can say a sentence about", err)
	}
}

func TestADraftTimestampIsPaddedToTheSixPlacesTheEndpointWants(t *testing.T) {
	for in, want := range map[string]string{
		"1700000000.5":      "1700000000.500000",
		"1700000000":        "1700000000.000000",
		"1700000000.123456": "1700000000.123456",
		"1700000000.1234":   "1700000000.123400",
		"":                  "",
		"abc":               "abc",
		"abc.1":             "abc.100000",
	} {
		if got := padDraftTS(in); got != want {
			t.Errorf("padDraftTS(%q) = %q, wanted %q", in, got, want)
		}
	}
}
