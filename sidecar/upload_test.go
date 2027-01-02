//go:build manager

package main

import (
	"errors"
	"fmt"
	"net/http"
	"os"
	"path/filepath"
	"strings"
	"testing"
)

// begin takes the ticket and moves no bytes: that is what lets the UI draw a real
// bar during commit instead of a spinner over one opaque call.
func TestUploadBeginHoldsTheTicket(t *testing.T) {
	f := newFakeSlack(t)
	buf := newSafeBuf()
	m := managerWithUser(f, buf, "U1")

	dir := t.TempDir()
	path := filepath.Join(dir, "shot.png")
	if err := os.WriteFile(path, []byte("hello"), 0o644); err != nil {
		t.Fatal(err)
	}

	got, err := m.uploadBegin("T1", path, "")
	if err != nil {
		t.Fatalf("begin: %v", err)
	}
	if got["upload_id"] != "F1" || got["name"] != "shot.png" || got["bytes"] != int64(5) {
		t.Fatalf("got = %+v", got)
	}
	if f.posted["uploaded_bytes"] != "" {
		t.Error("begin moved bytes")
	}
	if evs := events(t, buf); len(evs) != 0 {
		t.Errorf("begin emitted events: %+v", evs)
	}

	if _, err := m.uploadBegin("T1", "", ""); !errors.Is(err, errBadArgs) {
		t.Errorf("empty path err = %v", err)
	}
	if _, err := m.uploadBegin("T1", dir, ""); err == nil {
		t.Error("a directory was accepted")
	}
}

// commit sends the bytes, reports progress as it goes, then posts the message.
func TestUploadCommitReportsProgressAndPosts(t *testing.T) {
	f := newFakeSlack(t)
	buf := newSafeBuf()
	m := managerWithUser(f, buf, "U1")

	dir := t.TempDir()
	path := filepath.Join(dir, "a.txt")
	if err := os.WriteFile(path, []byte("hello"), 0o644); err != nil {
		t.Fatal(err)
	}
	up, err := m.uploadBegin("T1", path, "")
	if err != nil {
		t.Fatalf("begin: %v", err)
	}

	got, err := m.uploadCommit("T1", up["upload_id"].(string), "C1", "here it is", "", false)
	if err != nil {
		t.Fatalf("commit: %v", err)
	}
	if got["file_id"] != "F1" || got["channel_id"] != "C1" {
		t.Errorf("got = %+v", got)
	}
	if f.posted["uploaded_bytes"] == "" {
		t.Error("commit moved no bytes")
	}
	if f.posted["complete_channel"] != "C1" || f.posted["complete_comment"] != "here it is" {
		t.Errorf("complete = %+v", f.posted)
	}

	var progress, results int
	for _, e := range events(t, buf) {
		switch e["event"] {
		case "upload_progress":
			progress++
			data := e["data"].(map[string]interface{})
			if data["percent"] == nil || data["total"] == nil {
				t.Errorf("progress payload = %+v", data)
			}
		case "send_result":
			results++
		}
	}
	if progress == 0 {
		t.Error("no progress events")
	}
	if results != 1 {
		t.Errorf("send_result events = %d", results)
	}

	// the ticket is single use
	if _, err := m.uploadCommit("T1", "F1", "C1", "", "", false); !errors.Is(err, errUnknownUpload) {
		t.Errorf("second commit err = %v", err)
	}
	if _, err := m.uploadCommit("T1", "", "C1", "", "", false); !errors.Is(err, errBadArgs) {
		t.Errorf("empty id err = %v", err)
	}
}

// Two files and one caption are one message. Completing each file separately
// posted the caption once per file, so a pair of screenshots said the same thing
// twice and drew as two messages.
func TestUploadingTwoFilesPostsOneMessage(t *testing.T) {
	f := newFakeSlack(t)
	buf := newSafeBuf()
	m := managerWithUser(f, buf, "U1")

	dir := t.TempDir()
	a := filepath.Join(dir, "a.txt")
	b := filepath.Join(dir, "b.txt")
	for _, p := range []string{a, b} {
		if err := os.WriteFile(p, []byte("hello"), 0o644); err != nil {
			t.Fatal(err)
		}
	}
	got, err := m.upload("T1", "C1", "both of them", "", []string{a, b})
	if err != nil {
		t.Fatalf("upload: %v", err)
	}
	if got["files"] != 2 {
		t.Errorf("got = %+v", got)
	}
	if f.completeCalls != 1 {
		t.Errorf("complete called %d times, want 1", f.completeCalls)
	}
	if f.posted["complete_comment"] != "both of them" {
		t.Errorf("comment = %q", f.posted["complete_comment"])
	}
	results := 0
	for _, e := range events(t, buf) {
		if e["event"] == "send_result" {
			results++
			data := e["data"].(map[string]interface{})
			if data["files"] != float64(2) {
				t.Errorf("send_result files = %v", data["files"])
			}
		}
	}
	if results != 1 {
		t.Errorf("send_result events = %d, want 1", results)
	}
}

// The old one-shot upload has to keep working, because a UI is being written
// against it right now.
func TestOldUploadStillWorks(t *testing.T) {
	f := newFakeSlack(t)
	buf := newSafeBuf()
	m := managerWithUser(f, buf, "U1")

	dir := t.TempDir()
	path := filepath.Join(dir, "b.txt")
	if err := os.WriteFile(path, []byte("hello"), 0o644); err != nil {
		t.Fatal(err)
	}
	got, err := m.upload("T1", "C1", "one call", "", []string{path})
	if err != nil {
		t.Fatalf("upload: %v", err)
	}
	if got["files"] != 1 {
		t.Errorf("got = %+v", got)
	}
	if f.posted["complete_channel"] != "C1" {
		t.Errorf("posted = %+v", f.posted)
	}
	// The one-shot reports progress now. It is the path the client sends and the composer draws a
	// bar for it, so suppressing the events left that bar empty for the whole upload
	// (review-log 376).
	progress := 0
	for _, e := range events(t, buf) {
		if e["event"] == "upload_progress" {
			progress++
		}
	}
	if progress == 0 {
		t.Error("the one-shot upload emitted no progress")
	}
}

// Slack's upload ticket takes a length of at least one byte, so an empty file is refused here,
// with a sentence, rather than being asked for and rejected there (review-log 376).
func TestAnEmptyFileIsRefusedBeforeTheTicket(t *testing.T) {
	f := newFakeSlack(t)
	buf := newSafeBuf()
	m := managerWithUser(f, buf, "U1")

	dir := t.TempDir()
	path := filepath.Join(dir, "empty.txt")
	if err := os.WriteFile(path, nil, 0o644); err != nil {
		t.Fatal(err)
	}
	_, err := m.uploadBegin("T1", path, "")
	if err == nil {
		t.Fatal("an empty file was accepted")
	}
	if !strings.Contains(err.Error(), "empty") {
		t.Fatalf("err = %v", err)
	}
	if f.posted["uploaded_bytes"] != "" {
		t.Error("an empty file moved bytes")
	}
}

// A save reports how far it has got, from the length the file host sends, and says nothing when the
// host sends none: a percent with no denominator is a guess (review-log 378).
func TestSaveReportsProgressOnlyWhenTheLengthIsKnown(t *testing.T) {
	body := strings.Repeat("x", 200)
	sized := true
	srv := muxServer(t, func(mux *http.ServeMux) {
		mux.HandleFunc("/api/files.info", func(w http.ResponseWriter, r *http.Request) {
			writeJSON(w, fmt.Sprintf(`{"ok":true,"file":{"id":"F1","name":"big.iso","size":200,"url_private_download":"http://%s/dl"}}`, r.Host))
		})
		mux.HandleFunc("/dl", func(w http.ResponseWriter, r *http.Request) {
			if sized {
				w.Header().Set("Content-Length", fmt.Sprint(len(body)))
			} else {
				// A chunked response has no length, which is the case the percent must stay silent
				// for: flushing first stops Go filling one in for a small body.
				w.(http.Flusher).Flush()
			}
			_, _ = w.Write([]byte(body))
		})
	})
	buf := newSafeBuf()
	m := newManager(newConn(buf))
	m.sessions["T1"] = &live{
		rec:   session{TeamID: "T1", Token: "xoxc-t", Cookie: "d=c", UserID: "U1"},
		api:   newAPI(srv.URL+"/api", "xoxc-t", "d=c"),
		cache: newCache(),
		pages: newPageCache(),
		state: "live",
	}

	countProgress := func() int {
		n := 0
		for _, e := range events(t, buf) {
			if e["event"] == "save_progress" {
				n++
			}
		}
		return n
	}

	dest := filepath.Join(t.TempDir(), "out.iso")
	if _, err := m.saveFile("T1", "F1", dest); err != nil {
		t.Fatalf("save: %v", err)
	}
	if countProgress() == 0 {
		t.Error("a save with a known length emitted no progress")
	}
	if got, err := os.ReadFile(dest); err != nil || len(got) != len(body) {
		t.Fatalf("saved %d bytes, err %v", len(got), err)
	}

	before := countProgress()
	sized = false
	if _, err := m.saveFile("T1", "F1", filepath.Join(t.TempDir(), "out2.iso")); err != nil {
		t.Fatalf("save without a length: %v", err)
	}
	if after := countProgress(); after != before {
		t.Errorf("a save with no length reported a percent: %d then %d", before, after)
	}
}
