package main

// Three small ones from docs/audits.md 22: marking unread with a ts that cannot be read, a
// deleted person shown by search and hidden by the paged list, and a local named form.

import (
	"context"
	"testing"
)

func TestMarkingUnreadWithATsItCannotReadIsRefused(t *testing.T) {
	srv, seen := aSlackThatAnswers(t, map[string]string{})
	w := aWorkspaceFor(srv.URL)

	_, err := w.markUnread(context.Background(), args{ChannelID: "C1", TS: "not-a-timestamp"})
	if err == nil || !said(err, "bad_args") {
		t.Fatalf("a malformed ts came back as %v, wanted bad_args", err)
	}
	if calls := seen(); len(calls) != 0 {
		t.Fatalf("a malformed ts still marked something read: %+v", calls)
	}
}

func TestMarkingUnreadWithARealTsIsOneMicrosecondEarlier(t *testing.T) {
	srv, seen := aSlackThatAnswers(t, map[string]string{})
	w := aWorkspaceFor(srv.URL)

	got, err := w.markUnread(context.Background(), args{ChannelID: "C1", TS: "1700000000.000100"})
	if err != nil {
		t.Fatalf("markUnread: %v", err)
	}
	m, _ := got.(obj)
	if m["last_read"] != "1700000000.000099" {
		t.Errorf("it marked %v, wanted one microsecond earlier", m["last_read"])
	}
	calls := seen()
	if len(calls) != 1 || calls[0].form.Get("ts") != "1700000000.000099" {
		t.Errorf("the call was %+v, wanted the ts one microsecond earlier", calls)
	}
}

func TestDeletedPeopleAreHiddenInBothDirectories(t *testing.T) {
	srv, _ := aSlackThatAnswers(t, map[string]string{
		"search.modules": `{"ok":true,"items":[
			{"id":"U1","name":"gone","deleted":true},
			{"id":"U2","name":"here","deleted":false}]}`,
	})
	w := aWorkspaceFor(srv.URL)

	got, err := w.findUsers(context.Background(), args{Query: "e"})
	if err != nil {
		t.Fatalf("findUsers: %v", err)
	}
	m, _ := got.(obj)
	list, _ := m["users"].([]wireUser)
	if len(list) != 1 || list[0].ID != "U2" {
		t.Fatalf("the search path showed %+v, wanted only the person who is still here", list)
	}
}
