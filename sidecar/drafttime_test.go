package main

import (
	"net/http"
	"testing"
)

// Slack encodes a draft's timestamps as strings in some answers and numbers in
// others. A plain int64 made the second kind a failed parse for the whole draft,
// which showed up as a workspace with no drafts at all.
func TestDraftTimestampsInEitherEncoding(t *testing.T) {
	srv := muxServer(t, func(mux *http.ServeMux) {
		mux.HandleFunc("/api/drafts.list", func(w http.ResponseWriter, r *http.Request) {
			w.Header().Set("Content-Type", "application/json")
			_, _ = w.Write([]byte(`{"ok":true,"drafts":[
				{"id":"D1","date_created":"1700000000","last_updated_ts":1700000001.5,"destinations":[{"channel_id":"C1"}],"text":"a"},
				{"id":"D2","date_created":1700000002,"last_updated_ts":"1700000003.000000","destinations":[{"channel_id":"C2"}],"text":"b"}
			]}`))
		})
	})
	m := managerWithURL(t, srv.URL, "U1")

	got, err := m.drafts("T1")
	if err != nil {
		t.Fatalf("drafts: %v", err)
	}
	if got["available"] != true {
		t.Fatalf("drafts reported unavailable: %+v", got)
	}
	rows, _ := got["drafts"].([]map[string]interface{})
	if len(rows) != 2 {
		t.Fatalf("drafts = %+v", got)
	}
	if rows[0]["created"] != int64(1700000000) {
		t.Errorf("created = %v, want the string read as seconds", rows[0]["created"])
	}
	if rows[0]["updated"] != "1700000001.5" {
		t.Errorf("updated = %v, want the number read as a ts", rows[0]["updated"])
	}
	if rows[1]["created"] != int64(1700000002) {
		t.Errorf("created = %v", rows[1]["created"])
	}
}
