//go:build manager

package main

import (
	"net/http"
	"testing"
)

// Asking for more than Slack allows used to be answered with twenty, which reads
// as an empty page. Clamp to the maximum instead.
func TestFilesListClampsRatherThanResets(t *testing.T) {
	var asked string
	srv := muxServer(t, func(mux *http.ServeMux) {
		mux.HandleFunc("/api/files.list", func(w http.ResponseWriter, r *http.Request) {
			_ = r.ParseForm()
			asked = r.Form.Get("count")
			w.Header().Set("Content-Type", "application/json")
			_, _ = w.Write([]byte(`{"ok":true,"files":[
				{"id":"F1","name":"a"},{"id":"F2","name":"b"},{"id":"F3","name":"c"}]}`))
		})
	})
	m := managerWithURL(t, srv.URL, "U1")

	got, err := m.files("T1", "C1", "", 500)
	if err != nil {
		t.Fatalf("files: %v", err)
	}
	if asked != "100" {
		t.Errorf("asked slack for %s, want 100", asked)
	}
	rows, _ := got["files"].([]map[string]interface{})
	if len(rows) != 3 {
		t.Errorf("files = %d, want the 3 the server sent", len(rows))
	}
}

// A response that ignores count must not decide how much one reply carries.
func TestFilesListKeepsItsOwnBound(t *testing.T) {
	srv := muxServer(t, func(mux *http.ServeMux) {
		mux.HandleFunc("/api/files.list", func(w http.ResponseWriter, r *http.Request) {
			w.Header().Set("Content-Type", "application/json")
			_, _ = w.Write([]byte(`{"ok":true,"files":[
				{"id":"F1","name":"a"},{"id":"F2","name":"b"},{"id":"F3","name":"c"}]}`))
		})
	})
	m := managerWithURL(t, srv.URL, "U1")

	got, err := m.files("T1", "C1", "", 2)
	if err != nil {
		t.Fatalf("files: %v", err)
	}
	rows, _ := got["files"].([]map[string]interface{})
	if len(rows) != 2 {
		t.Errorf("files = %d, want 2", len(rows))
	}
}
