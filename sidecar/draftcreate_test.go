//go:build manager

package main

import (
	"encoding/json"
	"net/http"
	"strings"
	"testing"
)

// drafts.create takes blocks and destinations, not flat channel and text fields, and
// it refuses the request without is_from_composer. The old shape sent channel_id and
// text and nothing else, which Slack answers with invalid_arguments. The fields here
// are the ones a working client sends (c3-oss/slack-mcp-server, drafts.go).
func TestTheDraftFormCarriesBlocksAndDestinations(t *testing.T) {
	var got map[string]string
	srv := muxServer(t, func(mux *http.ServeMux) {
		mux.HandleFunc("/api/drafts.create", func(w http.ResponseWriter, r *http.Request) {
			_ = r.ParseForm()
			got = map[string]string{}
			for _, k := range []string{"blocks", "destinations", "file_ids", "client_msg_id", "is_from_composer", "channel_id", "text"} {
				got[k] = r.Form.Get(k)
			}
			w.Header().Set("Content-Type", "application/json")
			_, _ = w.Write([]byte(`{"ok":true,"draft":{"id":"D1"}}`))
		})
	})
	m := managerWithURL(t, srv.URL, "U1")
	if _, err := m.saveDraft("T1", "C1", "hello there", "9.5"); err != nil {
		t.Fatalf("saveDraft: %v", err)
	}

	var blocks []struct {
		Type     string `json:"type"`
		Elements []struct {
			Type     string `json:"type"`
			Elements []struct {
				Type string `json:"type"`
				Text string `json:"text"`
			} `json:"elements"`
		} `json:"elements"`
	}
	if err := json.Unmarshal([]byte(got["blocks"]), &blocks); err != nil {
		t.Fatalf("blocks are not json: %v (%q)", err, got["blocks"])
	}
	if len(blocks) != 1 || blocks[0].Type != "rich_text" {
		t.Fatalf("blocks = %+v", blocks)
	}
	section := blocks[0].Elements[0]
	if section.Type != "rich_text_section" || len(section.Elements) != 1 ||
		section.Elements[0].Type != "text" || section.Elements[0].Text != "hello there" {
		t.Errorf("section = %+v", section)
	}

	var dests []map[string]interface{}
	if err := json.Unmarshal([]byte(got["destinations"]), &dests); err != nil {
		t.Fatalf("destinations are not json: %v (%q)", err, got["destinations"])
	}
	if len(dests) != 1 || dests[0]["channel_id"] != "C1" || dests[0]["thread_ts"] != "9.5" {
		t.Errorf("destinations = %+v", dests)
	}
	if got["is_from_composer"] != "false" {
		t.Errorf("is_from_composer = %q, want false", got["is_from_composer"])
	}
	if got["file_ids"] != "[]" {
		t.Errorf("file_ids = %q, want an empty array", got["file_ids"])
	}
	if len(got["client_msg_id"]) == 0 {
		t.Error("no client_msg_id")
	}
	if got["channel_id"] != "" || got["text"] != "" {
		t.Errorf("the old flat fields are still being sent: %+v", got)
	}
	if !strings.Contains(got["blocks"], "hello there") {
		t.Errorf("blocks lost the text: %q", got["blocks"])
	}
}
