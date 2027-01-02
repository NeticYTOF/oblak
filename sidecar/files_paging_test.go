package main

// files.list pages with `paging`, which Slack's own example answer shows as count, total, page and
// pages, and nothing that looks like next_cursor. a client that asked for fifty files and read
// nothing back would show the first fifty of a channel forever, with no sign there were more.

import (
	"context"
	"net/http"
	"net/http/httptest"
	"testing"
)

func TestFilesAskForAPageByNumberAndSayWhereTheyAreInTheList(t *testing.T) {
	var asked []string
	srv := httptest.NewServer(http.HandlerFunc(func(rw http.ResponseWriter, r *http.Request) {
		_ = r.ParseForm()
		asked = append(asked, r.PostForm.Get("page"))
		rw.Header().Set("Content-Type", "application/json")
		_, _ = rw.Write([]byte(`{"ok":true,"files":[{"id":"F1","name":"plan.md"}],"paging":{"count":100,"total":120,"page":1,"pages":2}}`))
	}))
	defer srv.Close()

	w := &workspace{api: newAPI(srv.URL+"/api/", "xoxc-test", "d=xoxd-test"), users: map[string]wireUser{}}

	got, err := w.files(context.Background(), args{ChannelID: "C1"})
	if err != nil {
		t.Fatalf("files: %v", err)
	}
	answered, isObj := got.(obj)
	if !isObj {
		t.Fatalf("the answer is %T, not an obj", got)
	}
	if answered["page"] != 1 || answered["pages"] != 2 || answered["total"] != 120 {
		t.Fatalf("the answer says page %v of %v, %v in all", answered["page"], answered["pages"], answered["total"])
	}
	if len(asked) != 1 || asked[0] != "1" {
		t.Fatalf("asked for pages %v, wanted the first one named", asked)
	}

	// the second page is asked for by number, which is how this method pages
	if _, err := w.files(context.Background(), args{ChannelID: "C1", Page: 2}); err != nil {
		t.Fatalf("files page 2: %v", err)
	}
	if len(asked) != 2 || asked[1] != "2" {
		t.Fatalf("asked for pages %v, wanted 2 on the second ask", asked)
	}
}
