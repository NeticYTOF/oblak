//go:build manager

package main

import (
	"net/http"
	"testing"
)

// A draft can be deleted now, which is the only way a composer cleared to empty
// text can actually clear it.
func TestDeleteDraft(t *testing.T) {
	var gotID, gotTS string
	srv := muxServer(t, func(mux *http.ServeMux) {
		mux.HandleFunc("/api/drafts.delete", func(w http.ResponseWriter, r *http.Request) {
			_ = r.ParseForm()
			gotID = r.Form.Get("draft_id")
			gotTS = r.Form.Get("client_last_updated_ts")
			w.Header().Set("Content-Type", "application/json")
			_, _ = w.Write([]byte(`{"ok":true}`))
		})
	})
	s, buf := serverWith(t, srv, "U1")

	replies := runLines(t, s, buf,
		`{"kind":"cmd","id":1,"cmd":"delete_draft","args":{"team_id":"T1","draft_id":"D1","ts":"1700000000.5"}}`,
		`{"kind":"cmd","id":2,"cmd":"delete_draft","args":{"team_id":"T1","draft_id":""}}`,
	)
	if ok, _ := replies[1]["ok"].(bool); !ok {
		t.Fatalf("delete_draft failed: %+v", replies[1])
	}
	if gotID != "D1" {
		t.Errorf("draft_id = %q", gotID)
	}
	if gotTS != "1700000000.500000" {
		t.Errorf("client_last_updated_ts = %q, want it padded", gotTS)
	}
	if ok, _ := replies[2]["ok"].(bool); ok {
		t.Errorf("an empty draft id was accepted: %+v", replies[2])
	}
}

// The padding is what the endpoint expects, and a ts that is not a number is left
// alone rather than turned into something meaningless.
func TestPadDraftTS(t *testing.T) {
	for in, want := range map[string]string{
		"1700000000":           "1700000000.000000",
		"1700000000.5":         "1700000000.500000",
		"1700000000.123456":    "1700000000.123456",
		"1700000000.123456789": "1700000000.123456789",
		"not-a-ts":             "not-a-ts",
	} {
		if got := padDraftTS(in); got != want {
			t.Errorf("padDraftTS(%q) = %q, want %q", in, got, want)
		}
	}
}
