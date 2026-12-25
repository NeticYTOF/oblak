package main

import (
	"net/http"
	"testing"
)

// The web client stores a draft as destinations and blocks. The old fake answered
// with a channel_id and a text field, which is the shape this code assumed rather
// than the shape Slack sends, so the fake agreed with the bug.
func TestDraftsInTheShapeSlackSends(t *testing.T) {
	srv := muxServer(t, func(mux *http.ServeMux) {
		mux.HandleFunc("/api/drafts.list", func(w http.ResponseWriter, r *http.Request) {
			w.Header().Set("Content-Type", "application/json")
			_, _ = w.Write([]byte(`{"ok":true,"drafts":[{
				"id":"D1",
				"last_updated_ts":"1700000000.000100",
				"destinations":[{"channel_id":"C9","thread_ts":"5.0"}],
				"blocks":[{"type":"rich_text","elements":[
					{"type":"rich_text_section","elements":[
						{"type":"text","text":"half a "},
						{"type":"text","text":"thought"}
					]}
				]}]
			}]}`))
		})
	})
	m := managerWithURL(t, srv.URL, "U1")

	got, err := m.drafts("T1")
	if err != nil {
		t.Fatalf("drafts: %v", err)
	}
	rows, _ := got["drafts"].([]map[string]interface{})
	if len(rows) != 1 {
		t.Fatalf("drafts = %+v", got)
	}
	if rows[0]["channel_id"] != "C9" {
		t.Errorf("channel_id = %v, want the destination's", rows[0]["channel_id"])
	}
	if rows[0]["thread_ts"] != "5.0" {
		t.Errorf("thread_ts = %v", rows[0]["thread_ts"])
	}
	if rows[0]["text"] != "half a thought" {
		t.Errorf("text = %q, want the words out of the blocks", rows[0]["text"])
	}
	if rows[0]["updated"] != "1700000000.000100" {
		t.Errorf("updated = %v, want it for delete", rows[0]["updated"])
	}
}
