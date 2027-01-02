//go:build manager

package main

import (
	"context"
	"errors"
	"net/http"
	"strings"
	"testing"
)

// A failed upload's body belongs in the message. `error.code` is an identifier the
// UI switches on, and what comes back here is whatever the endpoint felt like
// saying, which is not always Slack.
func TestAFailedUploadKeepsItsBodyOutOfTheCode(t *testing.T) {
	srv := muxServer(t, func(mux *http.ServeMux) {
		mux.HandleFunc("/upload", func(w http.ResponseWriter, r *http.Request) {
			w.WriteHeader(http.StatusInternalServerError)
			_, _ = w.Write([]byte("proxy says no"))
		})
	})
	a := newAPI(srv.URL+"/api/", "xoxc-t", "d=x")

	err := a.putStream(context.Background(), srv.URL+"/upload", strings.NewReader("body"), 4, nil)
	if err == nil {
		t.Fatal("a 500 upload reported success")
	}
	var ae *apiError
	if errors.As(err, &ae) {
		t.Errorf("the body became the code: %q", ae.Code)
	}
	if got := errorCode(err); got != "failed" {
		t.Errorf("code = %q, want failed", got)
	}
	if !strings.Contains(err.Error(), "proxy says no") {
		t.Errorf("message = %q, want the body in it", err.Error())
	}
}
