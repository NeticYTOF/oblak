//go:build manager

package main

import (
	"bytes"
	"context"
	"net/http"
	"net/http/httptest"
	"testing"
)

// A download streams into the writer and reports how much it wrote, so a big file
// never has to fit in memory.
func TestDownloadStreamsToTheWriter(t *testing.T) {
	srv := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		if r.Header.Get("Cookie") == "" {
			t.Error("the download did not carry the session cookie")
		}
		_, _ = w.Write(bytes.Repeat([]byte("a"), 64*1024))
	}))
	defer srv.Close()

	a := newAPI("http://example.invalid/api", "xoxc-t", "d=c")
	var buf bytes.Buffer
	n, err := a.downloadTo(context.Background(), srv.URL, &buf, maxDownloadBytes, nil)
	if err != nil {
		t.Fatalf("downloadTo: %v", err)
	}
	if n != 64*1024 || buf.Len() != 64*1024 {
		t.Errorf("wrote %d bytes into %d", n, buf.Len())
	}
}

// The limit is enforced while streaming, so a file over it is refused rather than
// filling the disk.
func TestDownloadStopsAtTheLimit(t *testing.T) {
	srv := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		_, _ = w.Write(bytes.Repeat([]byte("a"), 4096))
	}))
	defer srv.Close()

	a := newAPI("http://example.invalid/api", "xoxc-t", "d=c")
	var buf bytes.Buffer
	if _, err := a.downloadTo(context.Background(), srv.URL, &buf, 1024, nil); err == nil {
		t.Fatal("a body over the limit was accepted")
	}
	if buf.Len() > 1025 {
		t.Errorf("wrote %d bytes past a 1024 byte limit", buf.Len())
	}
}

// A file over the limit is a code of its own, so the UI can say `too big` and offer no key rather
// than `failed` with a sentence about a byte count (review-log 380).
func TestAFileOverTheLimitIsItsOwnCode(t *testing.T) {
	srv := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		_, _ = w.Write(bytes.Repeat([]byte("a"), 4096))
	}))
	defer srv.Close()

	a := newAPI("http://example.invalid/api", "xoxc-t", "d=c")
	var buf bytes.Buffer
	_, err := a.downloadTo(context.Background(), srv.URL, &buf, 1024, nil)
	if err == nil {
		t.Fatal("a body over the limit was accepted")
	}
	if code := errorCode(err); code != "too_large" {
		t.Fatalf("code = %q, want too_large", code)
	}
}
