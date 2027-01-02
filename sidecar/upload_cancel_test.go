//go:build manager

package main

import (
	"encoding/json"
	"fmt"
	"net/http"
	"net/http/httptest"
	"os"
	"path/filepath"
	"sync/atomic"
	"testing"
	"time"
)

// ticketSlack hands out a new file id per ticket: F1, F2, F3 and so on.
func ticketSlack(t *testing.T) *httptest.Server {
	t.Helper()
	var n int32
	return muxServer(t, func(mux *http.ServeMux) {
		mux.HandleFunc("/api/files.getUploadURLExternal", func(w http.ResponseWriter, r *http.Request) {
			writeJSON(w, fmt.Sprintf(`{"ok":true,"upload_url":"http://%s/upload","file_id":"F%d"}`, r.Host, atomic.AddInt32(&n, 1)))
		})
		mux.HandleFunc("/upload", func(w http.ResponseWriter, r *http.Request) {
			w.WriteHeader(http.StatusOK)
		})
		mux.HandleFunc("/api/files.completeUploadExternal", func(w http.ResponseWriter, r *http.Request) {
			writeJSON(w, `{"ok":true}`)
		})
	})
}

func uploadLine(t *testing.T, id int, cmd string, args map[string]string) string {
	t.Helper()
	args["team_id"] = "T1"
	b, err := json.Marshal(map[string]interface{}{"kind": "cmd", "id": id, "cmd": cmd, "args": args})
	if err != nil {
		t.Fatal(err)
	}
	return string(b)
}

func uploadFile(t *testing.T) string {
	t.Helper()
	path := filepath.Join(t.TempDir(), "a.txt")
	if err := os.WriteFile(path, []byte("hello"), 0o644); err != nil {
		t.Fatal(err)
	}
	return path
}

// A cancelled ticket is gone: it can be neither committed nor cancelled again.
func TestUploadCancelDropsTheTicket(t *testing.T) {
	s, buf := serverWith(t, ticketSlack(t), "U1")
	got := runLines(t, s, buf,
		uploadLine(t, 1, "upload_begin", map[string]string{"path": uploadFile(t)}),
		uploadLine(t, 2, "upload_cancel", map[string]string{"upload_id": "F1"}),
		uploadLine(t, 3, "upload_commit", map[string]string{"upload_id": "F1", "channel_id": "C1"}),
		uploadLine(t, 4, "upload_cancel", map[string]string{"upload_id": "F1"}),
	)
	if got[1]["ok"] != true {
		t.Fatalf("begin = %+v", got[1])
	}
	data, _ := got[2]["data"].(map[string]interface{})
	if got[2]["ok"] != true || data["accepted"] != true {
		t.Errorf("cancel = %+v", got[2])
	}
	if c := codeOf(got[3]); c != "unknown_upload" {
		t.Errorf("commit after cancel code = %q, want unknown_upload", c)
	}
	if c := codeOf(got[4]); c != "unknown_upload" {
		t.Errorf("second cancel code = %q, want unknown_upload", c)
	}
}

// A fifth begin on a full set drops the oldest ticket, so its success alone
// proves nothing. After a cancel it must cost nobody: every other ticket commits.
func TestUploadCancelFreesASlot(t *testing.T) {
	s, buf := serverWith(t, ticketSlack(t), "U1")
	path := uploadFile(t)
	var lines []string
	for i := 1; i <= 4; i++ {
		lines = append(lines, uploadLine(t, i, "upload_begin", map[string]string{"path": path}))
	}
	lines = append(lines,
		uploadLine(t, 5, "upload_cancel", map[string]string{"upload_id": "F3"}),
		uploadLine(t, 6, "upload_begin", map[string]string{"path": path}),
	)
	kept := []string{"F1", "F2", "F4", "F5"}
	for i, id := range kept {
		lines = append(lines, uploadLine(t, 10+i, "upload_commit", map[string]string{"upload_id": id, "channel_id": "C1"}))
	}
	got := runLines(t, s, buf, lines...)
	for id := uint64(1); id <= 6; id++ {
		if got[id]["ok"] != true {
			t.Errorf("line %d = %+v", id, got[id])
		}
	}
	for i, id := range kept {
		if r := got[uint64(10+i)]; r["ok"] != true {
			t.Errorf("commit %s = %+v", id, r)
		}
	}
}

// A transfer that is already moving stops when it is cancelled. The ticket is not the only thing
// worth cancelling: a big file a person changed their mind about must not run to the end
// (review-log 377).
func TestUploadCancelStopsATransferInFlight(t *testing.T) {
	var n int32
	started := make(chan struct{}, 1)
	release := make(chan struct{})
	defer close(release)
	srv := muxServer(t, func(mux *http.ServeMux) {
		mux.HandleFunc("/api/files.getUploadURLExternal", func(w http.ResponseWriter, r *http.Request) {
			writeJSON(w, fmt.Sprintf(`{"ok":true,"upload_url":"http://%s/upload","file_id":"F%d"}`, r.Host, atomic.AddInt32(&n, 1)))
		})
		mux.HandleFunc("/upload", func(w http.ResponseWriter, r *http.Request) {
			select {
			case started <- struct{}{}:
			default:
			}
			<-release
			w.WriteHeader(http.StatusOK)
		})
		mux.HandleFunc("/api/files.completeUploadExternal", func(w http.ResponseWriter, r *http.Request) {
			writeJSON(w, `{"ok":true}`)
		})
	})
	m := managerWithURL(t, srv.URL, "U1")
	path := uploadFile(t)

	done := make(chan error, 1)
	go func() {
		_, err := m.upload("T1", "C1", "text", "", []string{path})
		done <- err
	}()
	select {
	case <-started:
	case <-time.After(5 * time.Second):
		t.Fatal("the bytes never started")
	}
	if err := m.uploadCancel("T1", "F1"); err != nil {
		t.Fatalf("cancel: %v", err)
	}
	select {
	case err := <-done:
		if err == nil {
			t.Fatal("the upload finished after it was cancelled")
		}
	case <-time.After(5 * time.Second):
		t.Fatal("the transfer kept going after the cancel")
	}
}
