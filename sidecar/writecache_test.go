//go:build manager

package main

import (
	"net/http"
	"testing"
)

// A write makes the cached page wrong immediately. Waiting for the socket echo
// to fix it is fine until the socket is reconnecting, and then the message just
// sent is missing from the channel when it is opened again.
func TestAWriteDropsTheCachedPage(t *testing.T) {
	srv := muxServer(t, func(mux *http.ServeMux) {
		mux.HandleFunc("/api/chat.postMessage", func(w http.ResponseWriter, r *http.Request) {
			w.Header().Set("Content-Type", "application/json")
			_, _ = w.Write([]byte(`{"ok":true,"channel":"C1","ts":"99.1"}`))
		})
		mux.HandleFunc("/api/chat.update", func(w http.ResponseWriter, r *http.Request) {
			w.Header().Set("Content-Type", "application/json")
			_, _ = w.Write([]byte(`{"ok":true,"channel":"C1","ts":"99.1"}`))
		})
		mux.HandleFunc("/api/chat.delete", func(w http.ResponseWriter, r *http.Request) {
			w.Header().Set("Content-Type", "application/json")
			_, _ = w.Write([]byte(`{"ok":true,"channel":"C1","ts":"99.1"}`))
		})
	})
	m := managerWithURL(t, srv.URL, "U1")
	l := m.get("T1")

	for _, step := range []struct {
		name string
		run  func() error
	}{
		{"send", func() error { _, err := m.send("T1", "C1", "hello", "", "", false); return err }},
		{"edit", func() error { return m.editMessage("T1", "C1", "99.1", "hello again") }},
		{"delete", func() error { return m.deleteMessage("T1", "C1", "99.1") }},
	} {
		l.pages.put("C1", cachedPage{})
		if l.pages.count() != 1 {
			t.Fatalf("%s: the fixture did not cache a page", step.name)
		}
		if err := step.run(); err != nil {
			t.Fatalf("%s: %v", step.name, err)
		}
		if l.pages.count() != 0 {
			t.Errorf("%s: the cached page survived a write", step.name)
		}
	}
}
