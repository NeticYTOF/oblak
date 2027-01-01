package main

// An answer without `paging` is not an answer with one page: it is an answer that did not say. The
// page the client asked for comes back so a caller knows what it is looking at, and `pages` stays 0,
// which is unknown. Reading 0 as "the only page" would stop a client asking for the rest of a list
// it has never seen the end of, which is the failure the paging fix was for.

import (
	"context"
	"net/http"
	"net/http/httptest"
	"testing"
)

func TestFilesWithoutPagingSayWhichPageWasAskedForAndLeaveTheCountUnknown(t *testing.T) {
	srv := httptest.NewServer(http.HandlerFunc(func(rw http.ResponseWriter, r *http.Request) {
		rw.Header().Set("Content-Type", "application/json")
		_, _ = rw.Write([]byte(`{"ok":true,"files":[{"id":"F1","name":"plan.md"}]}`))
	}))
	defer srv.Close()

	w := &workspace{api: newAPI(srv.URL+"/api/", "xoxc-test", "d=xoxd-test"), users: map[string]wireUser{}}

	got, err := w.files(context.Background(), args{ChannelID: "C1", Page: 3})
	if err != nil {
		t.Fatalf("files: %v", err)
	}
	answered := got.(obj)
	if answered["page"] != 3 {
		t.Fatalf("page = %v, wanted the 3 that was asked for", answered["page"])
	}
	if answered["pages"] != 0 || answered["total"] != 0 {
		t.Fatalf("pages %v and total %v, wanted both left unknown", answered["pages"], answered["total"])
	}
}
