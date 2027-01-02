//go:build manager

package main

import (
	"net/http"
	"testing"
)

// A workspace without cloud drafts and a request Slack refused look the same from
// inside drafts(). Reporting both as "not available" with no reason is how a wrong
// request shape hides behind a plausible empty list, so the code comes back with it.
func TestDraftsFailureSaysWhy(t *testing.T) {
	srv := muxServer(t, func(mux *http.ServeMux) {
		mux.HandleFunc("/api/drafts.list", func(w http.ResponseWriter, r *http.Request) {
			w.Header().Set("Content-Type", "application/json")
			_, _ = w.Write([]byte(`{"ok":false,"error":"invalid_arguments"}`))
		})
	})
	m := managerWithURL(t, srv.URL, "U1")

	out, err := m.drafts("T1")
	if err != nil {
		t.Fatalf("drafts: %v", err)
	}
	if out["available"] != false {
		t.Errorf("available = %v", out["available"])
	}
	if out["error"] != "invalid_arguments" {
		t.Errorf("error = %v, want the code slack gave", out["error"])
	}
}

// A successful list has no error field, so a UI can tell the two apart.
func TestDraftsSuccessCarriesNoError(t *testing.T) {
	srv := muxServer(t, func(mux *http.ServeMux) {
		mux.HandleFunc("/api/drafts.list", func(w http.ResponseWriter, r *http.Request) {
			w.Header().Set("Content-Type", "application/json")
			_, _ = w.Write([]byte(`{"ok":true,"drafts":[]}`))
		})
	})
	m := managerWithURL(t, srv.URL, "U1")

	out, err := m.drafts("T1")
	if err != nil {
		t.Fatalf("drafts: %v", err)
	}
	if out["available"] != true {
		t.Errorf("available = %v", out["available"])
	}
	if _, ok := out["error"]; ok {
		t.Errorf("a successful list carried an error: %v", out["error"])
	}
}
