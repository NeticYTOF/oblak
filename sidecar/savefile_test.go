//go:build manager

package main

import (
	"net/http"
	"os"
	"path/filepath"
	"strings"
	"testing"
)

// A saved file must appear complete or not at all: a download that dies mid-write
// used to leave a truncated image the UI then failed to decode.
func TestSaveFileWritesWholeOrNothing(t *testing.T) {
	srv := muxServer(t, func(mux *http.ServeMux) {
		mux.HandleFunc("/api/files.info", func(w http.ResponseWriter, r *http.Request) {
			w.Header().Set("Content-Type", "application/json")
			_, _ = w.Write([]byte(`{"ok":true,"file":{"id":"F1","name":"a.txt","size":5,"url_private_download":"http://` + r.Host + `/files/F1"}}`))
		})
		mux.HandleFunc("/files/F1", func(w http.ResponseWriter, r *http.Request) {
			_, _ = w.Write([]byte("hello"))
		})
	})
	m := managerWithURL(t, srv.URL, "U1")
	dir := t.TempDir()
	dest := filepath.Join(dir, "sub", "a.txt")

	got, err := m.saveFile("T1", "F1", dest)
	if err != nil {
		t.Fatalf("save file: %v", err)
	}
	if got["bytes"] != 5 {
		t.Errorf("got = %+v", got)
	}
	body, err := os.ReadFile(dest)
	if err != nil {
		t.Fatalf("read back: %v", err)
	}
	if string(body) != "hello" {
		t.Errorf("bytes = %q", body)
	}

	// no temp file is left behind
	entries, err := os.ReadDir(filepath.Dir(dest))
	if err != nil {
		t.Fatal(err)
	}
	for _, e := range entries {
		if strings.HasPrefix(e.Name(), ".oblak-") {
			t.Errorf("a temp file was left: %s", e.Name())
		}
	}
}

// An existing file is replaced atomically, so a reader holding the old one never
// sees a mix of both.
func TestSaveFileReplacesAtomically(t *testing.T) {
	srv := muxServer(t, func(mux *http.ServeMux) {
		mux.HandleFunc("/api/files.info", func(w http.ResponseWriter, r *http.Request) {
			w.Header().Set("Content-Type", "application/json")
			_, _ = w.Write([]byte(`{"ok":true,"file":{"id":"F1","name":"a.txt","size":5,"url_private_download":"http://` + r.Host + `/files/F1"}}`))
		})
		mux.HandleFunc("/files/F1", func(w http.ResponseWriter, r *http.Request) {
			_, _ = w.Write([]byte("hello"))
		})
	})
	m := managerWithURL(t, srv.URL, "U1")
	dir := t.TempDir()
	dest := filepath.Join(dir, "a.txt")
	if err := os.WriteFile(dest, []byte("old contents that are longer"), 0o644); err != nil {
		t.Fatal(err)
	}
	if _, err := m.saveFile("T1", "F1", dest); err != nil {
		t.Fatalf("save file: %v", err)
	}
	body, err := os.ReadFile(dest)
	if err != nil {
		t.Fatal(err)
	}
	if string(body) != "hello" {
		t.Errorf("bytes = %q", body)
	}
}
