//go:build manager

package main

import (
	"bytes"
	"net/http"
	"os"
	"path/filepath"
	"testing"
)

// A thumbnail is read into memory because the caller draws it, so it has its own
// cap. It used to borrow the upload cap, which would have started holding a whole
// image here the day that cap was raised for uploads.
func TestAThumbnailOverItsOwnLimitIsRefused(t *testing.T) {
	big := bytes.Repeat([]byte("a"), maxThumbBytes+1)
	srv := muxServer(t, func(mux *http.ServeMux) {
		mux.HandleFunc("/api/files.info", func(w http.ResponseWriter, r *http.Request) {
			_, _ = w.Write([]byte(`{"ok":true,"file":{"id":"F1","name":"big.png","thumb_480":"http://` +
				r.Host + `/thumb"}}`))
		})
		mux.HandleFunc("/thumb", func(w http.ResponseWriter, r *http.Request) {
			_, _ = w.Write(big)
		})
	})
	m := managerWithURL(t, srv.URL, "U1")
	dest := filepath.Join(t.TempDir(), "t.png")
	if _, err := m.saveThumb("T1", "F1", dest); err == nil {
		t.Fatal("a thumbnail over the limit was accepted")
	}
	if _, err := os.Stat(dest); !os.IsNotExist(err) {
		t.Error("a refused thumbnail left a file behind")
	}
}

// And the caps table says which number is which, because that table is how these
// are checked instead of taken on faith.
func TestTheCapsTableNamesBothLimits(t *testing.T) {
	f := newFakeSlack(t)
	buf := newSafeBuf()
	m := managerWithUser(f, buf, "U1")

	out, err := m.diagnostics("T1")
	if err != nil {
		t.Fatalf("diagnostics: %v", err)
	}
	caps, ok := out["caps"].(map[string]interface{})
	if !ok {
		t.Fatalf("caps = %+v", out["caps"])
	}
	if caps["thumb_bytes"] != maxThumbBytes {
		t.Errorf("thumb_bytes = %v, want %d", caps["thumb_bytes"], maxThumbBytes)
	}
	if caps["download_bytes"] != maxDownloadBytes {
		t.Errorf("download_bytes = %v, want %d", caps["download_bytes"], maxDownloadBytes)
	}
	if maxThumbBytes >= maxUploadBytes {
		t.Errorf("the thumbnail cap %d is not smaller than the upload cap %d", maxThumbBytes, maxUploadBytes)
	}
}
