package main

// The say-and-forget commands: the ones whose answer is dropped, so a wrong
// field name would do nothing at all and say nothing about it. What is held
// here is what each one puts in the form it posts, and where it posts it.

import (
	"bytes"
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"net/http"
	"net/http/httptest"
	"net/url"
	"os"
	"strings"
	"sync"
	"testing"
	"time"
)

type posted struct {
	method string
	form   url.Values
}

func recordingSlack(t *testing.T) (*httptest.Server, func() []posted) {
	t.Helper()
	var mu sync.Mutex
	var all []posted
	srv := httptest.NewServer(http.HandlerFunc(func(rw http.ResponseWriter, r *http.Request) {
		_ = r.ParseForm()
		mu.Lock()
		all = append(all, posted{method: strings.TrimPrefix(r.URL.Path, "/api/"), form: r.PostForm})
		mu.Unlock()
		rw.Header().Set("Content-Type", "application/json")
		_, _ = rw.Write([]byte(`{"ok":true}`))
	}))
	t.Cleanup(srv.Close)
	return srv, func() []posted {
		mu.Lock()
		defer mu.Unlock()
		return append([]posted(nil), all...)
	}
}

func TestWhatTheSayAndForgetCommandsPutInTheForm(t *testing.T) {
	cases := []struct {
		name   string
		method string
		send   func(*workspace, context.Context) error
		want   map[string]string
	}{
		{
			name: "set_topic", method: "conversations.setTopic",
			send: func(w *workspace, ctx context.Context) error {
				_, err := w.setTopic(ctx, args{ChannelID: "C1", Text: "a topic"})
				return err
			},
			want: map[string]string{"channel": "C1", "topic": "a topic"},
		},
		{
			name: "set_purpose", method: "conversations.setPurpose",
			send: func(w *workspace, ctx context.Context) error {
				_, err := w.setPurpose(ctx, args{ChannelID: "C1", Text: "a purpose"})
				return err
			},
			want: map[string]string{"channel": "C1", "purpose": "a purpose"},
		},
		{
			name: "leave", method: "conversations.leave",
			send: func(w *workspace, ctx context.Context) error {
				_, err := w.leave(ctx, args{ChannelID: "C1"})
				return err
			},
			want: map[string]string{"channel": "C1"},
		},
		{
			name: "mark_read", method: "conversations.mark",
			send: func(w *workspace, ctx context.Context) error {
				_, err := w.markRead(ctx, args{ChannelID: "C1", TS: "1700000000.000100"})
				return err
			},
			want: map[string]string{"channel": "C1", "ts": "1700000000.000100"},
		},
		{
			name: "invite", method: "conversations.invite",
			send: func(w *workspace, ctx context.Context) error {
				_, err := w.invite(ctx, args{ChannelID: "C1", Users: []string{"U02", "U03"}})
				return err
			},
			want: map[string]string{"channel": "C1", "users": "U02,U03"},
		},
		{
			name: "set_presence", method: "users.setPresence",
			send: func(w *workspace, ctx context.Context) error {
				_, err := w.setPresence(ctx, args{State: "away"})
				return err
			},
			want: map[string]string{"presence": "away"},
		},
		{
			name: "snooze", method: "dnd.setSnooze",
			send: func(w *workspace, ctx context.Context) error {
				_, err := w.snooze(ctx, args{Minutes: 30})
				return err
			},
			want: map[string]string{"num_minutes": "30"},
		},
		{
			name: "unschedule", method: "chat.deleteScheduledMessage",
			send: func(w *workspace, ctx context.Context) error {
				_, err := w.unschedule(ctx, args{ChannelID: "C1", ID: "Q1"})
				return err
			},
			want: map[string]string{"channel": "C1", "scheduled_message_id": "Q1"},
		},
		{
			name: "kick", method: "conversations.kick",
			send: func(w *workspace, ctx context.Context) error {
				_, err := w.kick(ctx, args{ChannelID: "C1", UserID: "U02"})
				return err
			},
			want: map[string]string{"channel": "C1", "user": "U02"},
		},
		{
			name: "archive", method: "conversations.archive",
			send: func(w *workspace, ctx context.Context) error {
				_, err := w.archive(ctx, args{ChannelID: "C1"})
				return err
			},
			want: map[string]string{"channel": "C1"},
		},
		{
			name: "close_dm", method: "conversations.close",
			send: func(w *workspace, ctx context.Context) error {
				_, err := w.closeDM(ctx, args{ChannelID: "D1"})
				return err
			},
			want: map[string]string{"channel": "D1"},
		},
		{
			name: "add_bookmark", method: "bookmarks.add",
			send: func(w *workspace, ctx context.Context) error {
				_, err := w.addBookmark(ctx, args{ChannelID: "C1", Name: "the plan", URL: "https://example.com/plan"})
				return err
			},
			want: map[string]string{"channel_id": "C1", "title": "the plan", "link": "https://example.com/plan", "type": "link"},
		},
		{
			name: "remove_bookmark", method: "bookmarks.remove",
			send: func(w *workspace, ctx context.Context) error {
				_, err := w.removeBookmark(ctx, args{ChannelID: "C1", ID: "Bk1"})
				return err
			},
			want: map[string]string{"channel_id": "C1", "bookmark_id": "Bk1"},
		},
		{
			name: "remind", method: "reminders.add",
			send: func(w *workspace, ctx context.Context) error {
				_, err := w.remind(ctx, args{Text: "stand up", At: 1700000000})
				return err
			},
			want: map[string]string{"text": "stand up", "time": "1700000000"},
		},
		{
			name: "finish_reminder", method: "reminders.complete",
			send: func(w *workspace, ctx context.Context) error {
				_, err := w.finishReminder(ctx, args{ID: "Rm1"})
				return err
			},
			want: map[string]string{"reminder": "Rm1"},
		},
		{
			name: "unsave", method: "saved.delete",
			send: func(w *workspace, ctx context.Context) error {
				_, err := w.unsave(ctx, args{ChannelID: "C1", TS: "1700000000.000100"})
				return err
			},
			want: map[string]string{"item_type": "message", "item_id": "C1", "ts": "1700000000.000100"},
		},
	}

	for _, c := range cases {
		t.Run(c.name, func(t *testing.T) {
			srv, seen := recordingSlack(t)
			w := aWorkspaceFor(srv.URL)

			if err := c.send(w, context.Background()); err != nil {
				t.Fatalf("%s: %v", c.name, err)
			}
			all := seen()
			if len(all) != 1 {
				t.Fatalf("%s posted %d times, wanted once: %+v", c.name, len(all), all)
			}
			if all[0].method != c.method {
				t.Fatalf("%s called %q, wanted %q", c.name, all[0].method, c.method)
			}
			for field, want := range c.want {
				if got := all[0].form.Get(field); got != want {
					t.Errorf("%s sent %s=%q, wanted %q", c.name, field, got, want)
				}
			}
			if all[0].form.Get("token") != "xoxc-a-token" {
				t.Errorf("%s did not send the token", c.name)
			}
		})
	}
}

func TestSnoozeForNoMinutesEndsTheSnoozeInstead(t *testing.T) {
	srv, seen := recordingSlack(t)
	w := aWorkspaceFor(srv.URL)

	if _, err := w.snooze(context.Background(), args{Minutes: 0}); err != nil {
		t.Fatalf("snooze: %v", err)
	}
	all := seen()
	if len(all) != 1 || all[0].method != "dnd.endSnooze" {
		t.Fatalf("snooze for no minutes posted %+v, wanted one dnd.endSnooze", all)
	}
}

func TestATopicSetToNothingIsStillSent(t *testing.T) {
	// an empty topic is how a topic is taken away, so the field has to be there
	srv, seen := recordingSlack(t)
	w := aWorkspaceFor(srv.URL)

	if _, err := w.setTopic(context.Background(), args{ChannelID: "C1"}); err != nil {
		t.Fatalf("setTopic: %v", err)
	}
	all := seen()
	if len(all) != 1 {
		t.Fatalf("%d posts, wanted 1", len(all))
	}
	if _, sent := all[0].form["topic"]; !sent {
		t.Fatalf("the topic field was left out of %v", all[0].form)
	}
	if got := all[0].form.Get("topic"); got != "" {
		t.Fatalf("the topic was sent as %q", got)
	}
}

// aWorkspaceFor is a workspace with an api, somewhere for events to go and an
// empty cache of people, so a command that looks somebody up does not write to
// a nil map.
func aWorkspaceFor(base string) *workspace {
	return &workspace{
		api:     newAPI(base+"/api", "xoxc-a-token", "d=xoxd-a-cookie"),
		out:     newConn(&bytes.Buffer{}),
		ctx:     context.Background(),
		users:   map[string]wireUser{},
		asking:  map[string]chan struct{}{},
		lookups: make(chan struct{}, 8),
	}
}

func aSlackThatAnswers(t *testing.T, answers map[string]string) (*httptest.Server, func() []posted) {
	t.Helper()
	var mu sync.Mutex
	var all []posted
	srv := httptest.NewServer(http.HandlerFunc(func(rw http.ResponseWriter, r *http.Request) {
		_ = r.ParseForm()
		method := strings.TrimPrefix(r.URL.Path, "/api/")
		mu.Lock()
		all = append(all, posted{method: method, form: r.PostForm})
		mu.Unlock()
		answer, ok := answers[method]
		if !ok {
			answer = `{"ok":true}`
		}
		rw.Header().Set("Content-Type", "application/json")
		_, _ = rw.Write([]byte(answer))
	}))
	t.Cleanup(srv.Close)
	return srv, func() []posted {
		mu.Lock()
		defer mu.Unlock()
		return append([]posted(nil), all...)
	}
}

func TestSearchAsksForOnePageOfFortyNewestFirst(t *testing.T) {
	srv, seen := aSlackThatAnswers(t, map[string]string{
		"search.messages": `{"ok":true,"messages":{"total":0,"matches":[]}}`,
	})
	w := aWorkspaceFor(srv.URL)

	got, err := w.search(context.Background(), args{Query: "hello"})
	if err != nil {
		t.Fatalf("search: %v", err)
	}
	all := seen()
	if len(all) != 1 || all[0].method != "search.messages" {
		t.Fatalf("search posted %+v", all)
	}
	for field, want := range map[string]string{"query": "hello", "count": "40", "page": "1", "sort": "timestamp"} {
		if v := all[0].form.Get(field); v != want {
			t.Errorf("search sent %s=%q, wanted %q", field, v, want)
		}
	}
	if page := got.(obj)["page"]; page != 1 {
		t.Errorf("a search for page nothing came back as page %v", page)
	}
}

func TestASearchSaysWhichPageItIsOn(t *testing.T) {
	srv, seen := aSlackThatAnswers(t, map[string]string{
		"search.messages": `{"ok":true,"messages":{"total":0,"matches":[]}}`,
	})
	w := aWorkspaceFor(srv.URL)

	got, err := w.search(context.Background(), args{Query: "hello", Page: 5})
	if err != nil {
		t.Fatalf("search: %v", err)
	}
	if all := seen(); len(all) != 1 || all[0].form.Get("page") != "5" {
		t.Fatalf("posted %+v", all)
	}
	if page := got.(obj)["page"]; page != 5 {
		t.Fatalf("the answer says page %v", page)
	}
}

func TestSearchForFilesAsksForFiles(t *testing.T) {
	srv, seen := aSlackThatAnswers(t, map[string]string{
		"search.files": `{"ok":true,"files":{"total":0,"matches":[]}}`,
	})
	w := aWorkspaceFor(srv.URL)

	if _, err := w.search(context.Background(), args{Query: "plan", Kind: "files", Page: 3}); err != nil {
		t.Fatalf("search: %v", err)
	}
	all := seen()
	if len(all) != 1 || all[0].method != "search.files" {
		t.Fatalf("a file search posted %+v", all)
	}
	if page := all[0].form.Get("page"); page != "3" {
		t.Errorf("the page asked for is %q, wanted 3", page)
	}
}

func TestTheCommandsThatChangeAChannelAskThenReadItBack(t *testing.T) {
	cases := []struct {
		name   string
		method string
		send   func(*workspace, context.Context) (interface{}, error)
		want   map[string]string
	}{
		{
			name: "join", method: "conversations.join",
			send: func(w *workspace, ctx context.Context) (interface{}, error) {
				return w.join(ctx, args{ChannelID: "C1"})
			},
			want: map[string]string{"channel": "C1"},
		},
		{
			name: "create", method: "conversations.create",
			send: func(w *workspace, ctx context.Context) (interface{}, error) {
				return w.create(ctx, args{Name: "new-one", Private: true})
			},
			want: map[string]string{"name": "new-one", "is_private": "true"},
		},
		{
			name: "rename", method: "conversations.rename",
			send: func(w *workspace, ctx context.Context) (interface{}, error) {
				return w.rename(ctx, args{ChannelID: "C1", Name: "renamed"})
			},
			want: map[string]string{"channel": "C1", "name": "renamed"},
		},
	}

	for _, c := range cases {
		t.Run(c.name, func(t *testing.T) {
			srv, seen := aSlackThatAnswers(t, map[string]string{
				c.method:             `{"ok":true,"channel":{"id":"C1","name":"renamed","is_member":true}}`,
				"conversations.info": `{"ok":true,"channel":{"id":"C1","name":"renamed","is_member":true}}`,
			})
			w := aWorkspaceFor(srv.URL)

			got, err := c.send(w, context.Background())
			if err != nil {
				t.Fatalf("%s: %v", c.name, err)
			}
			all := seen()
			if len(all) < 2 {
				t.Fatalf("%s posted %+v, wanted the change and then the channel", c.name, all)
			}
			if all[0].method != c.method {
				t.Fatalf("%s called %q, wanted %q", c.name, all[0].method, c.method)
			}
			for field, want := range c.want {
				if v := all[0].form.Get(field); v != want {
					t.Errorf("%s sent %s=%q, wanted %q", c.name, field, v, want)
				}
			}
			if all[1].method != "conversations.info" {
				t.Errorf("%s read back with %q, wanted conversations.info", c.name, all[1].method)
			}
			if _, ok := got.(obj)["channel"]; !ok {
				t.Errorf("%s answered without a channel: %v", c.name, got)
			}
		})
	}
}

func TestHistoryAsksForOnePageAndSaysWhatItIsBefore(t *testing.T) {
	srv, seen := aSlackThatAnswers(t, map[string]string{
		"conversations.history": `{"ok":true,"messages":[],"has_more":false}`,
	})
	w := aWorkspaceFor(srv.URL)

	if _, err := w.api.history(context.Background(), "C1", "1700000000.000100", 0); err != nil {
		t.Fatalf("history: %v", err)
	}
	all := seen()
	if len(all) != 1 || all[0].method != "conversations.history" {
		t.Fatalf("history posted %+v", all)
	}
	for field, want := range map[string]string{
		"channel": "C1",
		"limit":   "50",
		"latest":  "1700000000.000100",
	} {
		if got := all[0].form.Get(field); got != want {
			t.Errorf("history sent %s=%q, wanted %q", field, got, want)
		}
	}
	if _, sent := all[0].form["oldest"]; sent {
		t.Errorf("history sent an oldest it was not asked for: %v", all[0].form)
	}
}

func TestHistoryClampsWhatIsTooBigAndKeepsWhatIsAskedFor(t *testing.T) {
	for _, c := range []struct {
		asked int
		want  string
	}{
		{0, "50"},
		{-5, "50"},
		{25, "25"},
		{200, "200"},
		{9999, "200"},
	} {
		srv, seen := aSlackThatAnswers(t, map[string]string{
			"conversations.history": `{"ok":true,"messages":[],"has_more":false}`,
		})
		w := aWorkspaceFor(srv.URL)

		if _, err := w.api.history(context.Background(), "C1", "", c.asked); err != nil {
			t.Fatalf("history %d: %v", c.asked, err)
		}
		all := seen()
		if len(all) != 1 {
			t.Fatalf("history %d posted %+v", c.asked, all)
		}
		if got := all[0].form.Get("limit"); got != c.want {
			t.Errorf("a limit of %d was asked for as %q, wanted %q", c.asked, got, c.want)
		}
		if _, sent := all[0].form["latest"]; sent {
			t.Errorf("history %d sent a latest it was not asked for", c.asked)
		}
	}
}

func TestWhatIsToldAboutNotifications(t *testing.T) {
	cases := []struct {
		name string
		send func(*workspace, context.Context) error
		want map[string]string
	}{
		{
			name: "mute",
			send: func(w *workspace, ctx context.Context) error {
				_, err := w.mute(ctx, args{ChannelID: "C1", On: true})
				return err
			},
			want: map[string]string{"name": "muted", "value": "true", "channel_id": "C1", "global": "false", "sync": "false"},
		},
		{
			name: "unmute",
			send: func(w *workspace, ctx context.Context) error {
				_, err := w.mute(ctx, args{ChannelID: "C1", On: false})
				return err
			},
			want: map[string]string{"name": "muted", "value": "false"},
		},
		{
			name: "notify",
			send: func(w *workspace, ctx context.Context) error {
				_, err := w.notify(ctx, args{ChannelID: "C1", Name: "mentions"})
				return err
			},
			want: map[string]string{"name": "desktop", "value": "mentions", "channel_id": "C1"},
		},
		{
			name: "notify back to the default",
			send: func(w *workspace, ctx context.Context) error {
				_, err := w.notify(ctx, args{ChannelID: "C1", Name: "default"})
				return err
			},
			want: map[string]string{"name": "desktop", "value": "default"},
		},
	}

	for _, c := range cases {
		t.Run(c.name, func(t *testing.T) {
			srv, seen := aSlackThatAnswers(t, nil)
			w := aWorkspaceFor(srv.URL)

			if err := c.send(w, context.Background()); err != nil {
				t.Fatalf("%s: %v", c.name, err)
			}
			all := seen()
			if len(all) != 1 || all[0].method != "users.prefs.setNotifications" {
				t.Fatalf("%s posted %+v", c.name, all)
			}
			for field, want := range c.want {
				if got := all[0].form.Get(field); got != want {
					t.Errorf("%s sent %s=%q, wanted %q", c.name, field, got, want)
				}
			}
		})
	}
}

func TestANotifyLevelSlackDoesNotKnowIsRefusedBeforeAnythingIsSent(t *testing.T) {
	srv, seen := aSlackThatAnswers(t, nil)
	w := aWorkspaceFor(srv.URL)

	_, err := w.notify(context.Background(), args{ChannelID: "C1", Name: "loud"})
	if err == nil {
		t.Fatal("a level Slack does not know was accepted")
	}
	if !said(err, "bad_args") {
		t.Fatalf("the refusal came back as %v", err)
	}
	if all := seen(); len(all) != 0 {
		t.Fatalf("it was sent anyway: %+v", all)
	}
}

func TestKeywordsAreSentAsOneCommaWrittenList(t *testing.T) {
	srv, seen := aSlackThatAnswers(t, nil)
	w := aWorkspaceFor(srv.URL)

	got, err := w.setKeywords(context.Background(), args{Text: " ferry, notes ,, later "})
	if err != nil {
		t.Fatalf("setKeywords: %v", err)
	}
	all := seen()
	if len(all) != 1 || all[0].method != "users.prefs.set" {
		t.Fatalf("setKeywords posted %+v", all)
	}
	if name, value := all[0].form.Get("name"), all[0].form.Get("value"); name != "highlight_words" || value != "ferry,notes,later" {
		t.Fatalf("sent %s=%q", name, value)
	}
	if list, ok := got.(obj)["keywords"].([]string); !ok || len(list) != 3 {
		t.Fatalf("answered with %v", got)
	}
}

func TestStarringAndFollowingAskTheTwoMethods(t *testing.T) {
	for _, c := range []struct {
		name   string
		send   func(*workspace, context.Context) error
		method string
		want   map[string]string
	}{
		{
			name: "star", method: "stars.add",
			send: func(w *workspace, ctx context.Context) error {
				_, err := w.star(ctx, args{ChannelID: "C1", On: true})
				return err
			},
			want: map[string]string{"channel": "C1"},
		},
		{
			name: "unstar", method: "stars.remove",
			send: func(w *workspace, ctx context.Context) error {
				_, err := w.star(ctx, args{ChannelID: "C1", On: false})
				return err
			},
			want: map[string]string{"channel": "C1"},
		},
		{
			name: "follow", method: "subscriptions.thread.add",
			send: func(w *workspace, ctx context.Context) error {
				_, err := w.subscribe(ctx, args{ChannelID: "C1", RootTS: "1700000000.000100", TS: "1700000000.000200", On: true})
				return err
			},
			want: map[string]string{"channel": "C1", "thread_ts": "1700000000.000100", "last_read": "1700000000.000200"},
		},
		{
			name: "unfollow", method: "subscriptions.thread.remove",
			send: func(w *workspace, ctx context.Context) error {
				_, err := w.subscribe(ctx, args{ChannelID: "C1", RootTS: "1700000000.000100", On: false})
				return err
			},
			want: map[string]string{"thread_ts": "1700000000.000100"},
		},
	} {
		t.Run(c.name, func(t *testing.T) {
			srv, seen := aSlackThatAnswers(t, nil)
			w := aWorkspaceFor(srv.URL)

			if err := c.send(w, context.Background()); err != nil {
				t.Fatalf("%s: %v", c.name, err)
			}
			all := seen()
			if len(all) != 1 || all[0].method != c.method {
				t.Fatalf("%s posted %+v, wanted %s", c.name, all, c.method)
			}
			for field, want := range c.want {
				if got := all[0].form.Get(field); got != want {
					t.Errorf("%s sent %s=%q, wanted %q", c.name, field, got, want)
				}
			}
		})
	}
}

// Two say-and-forget commands nothing held: mark_thread and slash. Both answer nothing, so a
// wrong field name would do nothing at all and say nothing about it, which is the whole reason
// this file exists.
func TestMarkingAThreadReadAsksForThatOneThread(t *testing.T) {
	srv, seen := aSlackThatAnswers(t, nil)
	w := aWorkspaceFor(srv.URL)

	if _, err := w.markThread(context.Background(), args{
		ChannelID: "C1", RootTS: "1700000000.000100", TS: "1700000000.000200"}); err != nil {
		t.Fatalf("mark_thread: %v", err)
	}
	all := seen()
	if len(all) != 1 || all[0].method != "subscriptions.thread.mark" {
		t.Fatalf("posted %+v", all)
	}
	for field, want := range map[string]string{
		"channel": "C1", "thread_ts": "1700000000.000100", "ts": "1700000000.000200", "read": "1",
	} {
		if got := all[0].form.Get(field); got != want {
			t.Errorf("mark_thread sent %s=%q, wanted %q", field, got, want)
		}
	}
}

func TestASlashCommandGoesAsChatCommandWithAClientToken(t *testing.T) {
	srv, seen := aSlackThatAnswers(t, map[string]string{"chat.command": `{"ok":true,"response":"shrugged"}`})
	w := aWorkspaceFor(srv.URL)

	got, err := w.slash(context.Background(), args{ChannelID: "C1", Name: "shrug", Text: "why", ThreadTS: "1.1"})
	if err != nil {
		t.Fatalf("slash: %v", err)
	}
	all := seen()
	if len(all) != 1 || all[0].method != "chat.command" {
		t.Fatalf("posted %+v", all)
	}
	for field, want := range map[string]string{
		"channel": "C1", "command": "/shrug", "disp": "/shrug", "text": "why", "thread_ts": "1.1",
	} {
		if v := all[0].form.Get(field); v != want {
			t.Errorf("slash sent %s=%q, wanted %q", field, v, want)
		}
	}
	if all[0].form.Get("client_token") == "" {
		t.Error("no client_token was sent, and a command without one is dropped")
	}
	out, ok := got.(obj)
	if !ok || out["text"] != "shrugged" {
		t.Errorf("slash answered %v, wanted the response slack gave", got)
	}
}

func aProfile(t *testing.T, send func(*workspace, context.Context) error) map[string]interface{} {
	t.Helper()
	srv, recorded := aSlackThatAnswers(t, nil)
	w := aWorkspaceFor(srv.URL)
	if err := send(w, context.Background()); err != nil {
		t.Fatalf("%v", err)
	}
	all := recorded()
	if len(all) != 1 || all[0].method != "users.profile.set" {
		t.Fatalf("posted %+v", all)
	}
	var profile map[string]interface{}
	if err := json.Unmarshal([]byte(all[0].form.Get("profile")), &profile); err != nil {
		t.Fatalf("the profile is not JSON: %v", err)
	}
	return profile
}

func TestAStatusGoesAsTextAndAnEmojiWithItsColons(t *testing.T) {
	profile := aProfile(t, func(w *workspace, ctx context.Context) error {
		_, err := w.setStatus(ctx, args{Text: "back soon", Emoji: "wave", At: 1700000000})
		return err
	}, nil)

	if profile["status_text"] != "back soon" {
		t.Errorf("status_text = %v", profile["status_text"])
	}
	if profile["status_emoji"] != ":wave:" {
		t.Errorf("status_emoji = %v", profile["status_emoji"])
	}
	if profile["status_expiration"] != float64(1700000000) {
		t.Errorf("status_expiration = %v", profile["status_expiration"])
	}
}

func TestAProfileFieldGoesAsItsOwnName(t *testing.T) {
	profile := aProfile(t, func(w *workspace, ctx context.Context) error {
		_, err := w.setProfile(ctx, args{Name: "display_name", Text: "Aarav"})
		return err
	}, nil)

	if len(profile) != 1 || profile["display_name"] != "Aarav" {
		t.Fatalf("profile = %v", profile)
	}
}

func TestSavingAMessageIsOneCallUnlessItWasAlreadySaved(t *testing.T) {
	t.Run("saved now", func(t *testing.T) {
		srv, seen := aSlackThatAnswers(t, nil)
		w := aWorkspaceFor(srv.URL)

		if _, err := w.save(context.Background(), args{ChannelID: "C1", TS: "1700000000.000100"}); err != nil {
			t.Fatalf("save: %v", err)
		}
		all := seen()
		if len(all) != 1 || all[0].method != "saved.add" {
			t.Fatalf("save posted %+v", all)
		}
		for field, want := range map[string]string{"item_type": "message", "item_id": "C1", "ts": "1700000000.000100"} {
			if got := all[0].form.Get(field); got != want {
				t.Errorf("save sent %s=%q, wanted %q", field, got, want)
			}
		}
		if _, sent := all[0].form["date_due"]; sent {
			t.Errorf("save sent a due date it was not given: %v", all[0].form)
		}
	})

	t.Run("already saved, with a new due date", func(t *testing.T) {
		srv, seen := aSlackThatAnswers(t, map[string]string{
			"saved.add": `{"ok":false,"error":"already_saved"}`,
		})
		w := aWorkspaceFor(srv.URL)

		if _, err := w.save(context.Background(), args{ChannelID: "C1", TS: "1700000000.000100", At: 1700000000}); err != nil {
			t.Fatalf("save: %v", err)
		}
		all := seen()
		if len(all) != 2 || all[0].method != "saved.add" || all[1].method != "saved.update" {
			t.Fatalf("save posted %+v, wanted saved.add then saved.update", all)
		}
		if got := all[1].form.Get("date_due"); got != "1700000000" {
			t.Errorf("the update sent date_due=%q", got)
		}
	})

	t.Run("already saved, with no due date, is not an error", func(t *testing.T) {
		srv, seen := aSlackThatAnswers(t, map[string]string{
			"saved.add": `{"ok":false,"error":"already_saved"}`,
		})
		w := aWorkspaceFor(srv.URL)

		if _, err := w.save(context.Background(), args{ChannelID: "C1", TS: "1700000000.000100"}); err != nil {
			t.Fatalf("save: %v", err)
		}
		if all := seen(); len(all) != 1 {
			t.Fatalf("save posted %+v, wanted only saved.add", all)
		}
	})
}

func TestSchedulingAMessageSendsItsWholeForm(t *testing.T) {
	srv, seen := aSlackThatAnswers(t, map[string]string{
		"chat.scheduleMessage": `{"ok":true,"scheduled_message_id":"Q1","post_at":1700000000}`,
	})
	w := aWorkspaceFor(srv.URL)

	got, err := w.schedule(context.Background(), args{ChannelID: "C1", Text: "later", ThreadTS: "1700000000.000100", At: 1700000000})
	if err != nil {
		t.Fatalf("schedule: %v", err)
	}
	all := seen()
	if len(all) != 1 || all[0].method != "chat.scheduleMessage" {
		t.Fatalf("schedule posted %+v", all)
	}
	for field, want := range map[string]string{
		"channel":   "C1",
		"text":      "later",
		"thread_ts": "1700000000.000100",
		"post_at":   "1700000000",
	} {
		if v := all[0].form.Get(field); v != want {
			t.Errorf("schedule sent %s=%q, wanted %q", field, v, want)
		}
	}
	answered := got.(obj)
	if answered["id"] != "Q1" || answered["at"] != int64(1700000000) {
		t.Fatalf("schedule answered %v", answered)
	}
}

func TestMovingAChannelSendsTheSectionsAsJson(t *testing.T) {
	type entry struct {
		ID       string   `json:"channel_section_id"`
		Channels []string `json:"channel_ids"`
	}
	read := func(t *testing.T, raw string) []entry {
		t.Helper()
		if raw == "" {
			return nil
		}
		var list []entry
		if err := json.Unmarshal([]byte(raw), &list); err != nil {
			t.Fatalf("not JSON: %v (%q)", err, raw)
		}
		return list
	}

	srv, seen := aSlackThatAnswers(t, nil)
	w := aWorkspaceFor(srv.URL)
	if _, err := w.move(context.Background(), args{ChannelID: "C1", To: "S1", ID: "S2"}); err != nil {
		t.Fatalf("move: %v", err)
	}
	all := seen()
	if len(all) != 1 || all[0].method != "users.channelSections.channels.bulkUpdate" {
		t.Fatalf("move posted %+v", all)
	}
	in := read(t, all[0].form.Get("insert"))
	out := read(t, all[0].form.Get("remove"))
	if len(in) != 1 || in[0].ID != "S1" || len(in[0].Channels) != 1 || in[0].Channels[0] != "C1" {
		t.Fatalf("insert = %+v", in)
	}
	if len(out) != 1 || out[0].ID != "S2" {
		t.Fatalf("remove = %+v", out)
	}

	srv2, seen2 := aSlackThatAnswers(t, nil)
	w2 := aWorkspaceFor(srv2.URL)
	if _, err := w2.move(context.Background(), args{ChannelID: "C1"}); err != nil {
		t.Fatalf("move with no section: %v", err)
	}
	plain := seen2()
	if len(plain) != 1 {
		t.Fatalf("move posted %+v", plain)
	}
	if plain[0].form.Get("insert") != "" || plain[0].form.Get("remove") != "" {
		t.Fatalf("a move with no section sent %v", plain[0].form)
	}
}

func TestOpeningADirectMessageAsksForThePeopleThenTheChannel(t *testing.T) {
	srv, seen := aSlackThatAnswers(t, map[string]string{
		"conversations.open": `{"ok":true,"channel":{"id":"D1","is_im":true}}`,
		"conversations.info": `{"ok":true,"channel":{"id":"D1","is_im":true}}`,
	})
	w := aWorkspaceFor(srv.URL)

	got, err := w.openDM(context.Background(), args{Users: []string{"U02", "U03"}})
	if err != nil {
		t.Fatalf("openDM: %v", err)
	}
	all := seen()
	if len(all) < 2 || all[0].method != "conversations.open" {
		t.Fatalf("openDM posted %+v", all)
	}
	if users, im := all[0].form.Get("users"), all[0].form.Get("return_im"); users != "U02,U03" || im != "true" {
		t.Fatalf("openDM sent users=%q return_im=%q", users, im)
	}
	if _, ok := got.(obj)["channel"]; !ok {
		t.Fatalf("openDM answered %v", got)
	}
}

func TestASectionIsMadeAndDroppedByItsOwnId(t *testing.T) {
	srv, seen := aSlackThatAnswers(t, map[string]string{
		"users.channelSections.create": `{"ok":true,"channel_section_id":"S9"}`,
	})
	w := aWorkspaceFor(srv.URL)

	got, err := w.createSection(context.Background(), args{Name: "Trips", Emoji: "airplane"})
	if err != nil {
		t.Fatalf("createSection: %v", err)
	}
	if got.(obj)["id"] != "S9" {
		t.Fatalf("createSection answered %v", got)
	}
	if _, err := w.deleteSection(context.Background(), args{ID: "S9"}); err != nil {
		t.Fatalf("deleteSection: %v", err)
	}

	all := seen()
	if len(all) != 2 {
		t.Fatalf("posted %+v", all)
	}
	if all[0].form.Get("name") != "Trips" || all[0].form.Get("emoji") != "airplane" {
		t.Errorf("create sent %v", all[0].form)
	}
	if all[1].method != "users.channelSections.delete" || all[1].form.Get("channel_section_id") != "S9" {
		t.Errorf("delete sent %+v", all[1])
	}
}

func TestASignInPageIsNotSavedAsAFile(t *testing.T) {
	dir := t.TempDir()
	var srv *httptest.Server
	srv = httptest.NewServer(http.HandlerFunc(func(rw http.ResponseWriter, r *http.Request) {
		if strings.HasPrefix(r.URL.Path, "/api/") {
			rw.Header().Set("Content-Type", "application/json")
			if strings.HasSuffix(r.URL.Path, "files.info") {
				_, _ = rw.Write([]byte(`{"ok":true,"file":{"id":"F1","name":"plan.md","url_private":"` + srv.URL + `/file/plan.md"}}`))
				return
			}
			_, _ = rw.Write([]byte(`{"ok":true}`))
			return
		}
		// a session Slack does not know gets a sign-in page and a 200
		rw.Header().Set("Content-Type", "text/html; charset=utf-8")
		_, _ = rw.Write([]byte("<html>sign in to Slack</html>"))
	}))
	defer srv.Close()

	w := aWorkspaceFor(srv.URL)
	_, err := w.saveFile(context.Background(), args{FileID: "F1", ToPath: dir})
	if err == nil {
		t.Fatal("a sign-in page was saved as a file")
	}
	if !errors.Is(err, errNotAJSON) {
		t.Fatalf("the refusal came back as %v", err)
	}
	entries, readErr := os.ReadDir(dir)
	if readErr != nil {
		t.Fatalf("readdir: %v", readErr)
	}
	if len(entries) != 0 {
		t.Fatalf("something was written anyway: %v", entries)
	}
}

func TestJustBeforeIsOneMicrosecondUnder(t *testing.T) {
	for ts, want := range map[string]string{
		"1700000000.000100": "1700000000.000099",
		"1700000000.000001": "1700000000.000000",
		"1700000000.000000": "1699999999.999999",
		"1700000001.500000": "1700000001.499999",
	} {
		if got := justBefore(ts); got != want {
			t.Errorf("justBefore(%q) = %q, wanted %q", ts, got, want)
		}
	}
}

func TestJustBeforeLeavesATsItCannotReadAlone(t *testing.T) {
	for _, ts := range []string{
		"",                 // nothing at all
		"1700000000",       // no microseconds
		"abc.123456",       // not a number
		"1700000000.00100", // five digits, not six
		"1700000000.1234567",
		"1700000000.abc123",
	} {
		if got := justBefore(ts); got != ts {
			t.Errorf("justBefore(%q) = %q, wanted it unchanged", ts, got)
		}
	}
}

func TestMarkingUnreadMarksJustBeforeTheMessage(t *testing.T) {
	srv, seen := aSlackThatAnswers(t, nil)
	w := aWorkspaceFor(srv.URL)

	got, err := w.markUnread(context.Background(), args{ChannelID: "C1", TS: "1700000000.000100"})
	if err != nil {
		t.Fatalf("markUnread: %v", err)
	}
	all := seen()
	if len(all) != 1 || all[0].method != "conversations.mark" {
		t.Fatalf("markUnread posted %+v", all)
	}
	if ts := all[0].form.Get("ts"); ts != "1700000000.000099" {
		t.Errorf("marked at %q, wanted one microsecond under the message", ts)
	}
	if last := got.(obj)["last_read"]; last != "1700000000.000099" {
		t.Errorf("answered with last_read %v", last)
	}
}

func TestCountsAreReadFromTheFieldsSlackSends(t *testing.T) {
	srv, seen := aSlackThatAnswers(t, map[string]string{
		"client.counts": `{"ok":true,
			"channels":[{"id":"C1","latest":"1700000000.000100","last_read":"1700000000.000000",
				"mention_count":2,"has_unreads":true,"is_muted":true}],
			"ims":[{"id":"D1","has_unreads":false}],
			"mpims":[{"id":"G1"}],
			"threads":{"has_unreads":true,"mention_count":1}}`,
	})
	w := aWorkspaceFor(srv.URL)

	got, err := w.api.clientCounts(context.Background())
	if err != nil {
		t.Fatalf("clientCounts: %v", err)
	}
	if all := seen(); len(all) != 1 || all[0].method != "client.counts" {
		t.Fatalf("posted %+v", all)
	}
	if len(got.Channels) != 1 {
		t.Fatalf("%d channels", len(got.Channels))
	}
	c := got.Channels[0]
	if c.ID != "C1" || c.Latest != "1700000000.000100" || c.LastRead != "1700000000.000000" {
		t.Fatalf("channel = %+v", c)
	}
	if c.MentionCount != 2 || !c.HasUnreads || !c.Muted {
		t.Fatalf("channel = %+v", c)
	}
	if len(got.IMs) != 1 || got.IMs[0].ID != "D1" || got.IMs[0].HasUnreads {
		t.Fatalf("ims = %+v", got.IMs)
	}
	if len(got.MPIMs) != 1 || got.MPIMs[0].ID != "G1" {
		t.Fatalf("mpims = %+v", got.MPIMs)
	}
	if !got.Threads.HasUnreads || got.Threads.MentionCount != 1 {
		t.Fatalf("threads = %+v", got.Threads)
	}
}

func TestAuthTestGivesTheTeamAndTheBaseToAskOn(t *testing.T) {
	srv, seen := aSlackThatAnswers(t, map[string]string{
		"auth.test": `{"ok":true,"team_id":"T01","team":"acme","user_id":"U01","user":"aarav",
			"url":"https://acme.slack.com/","team_domain":"acme"}`,
	})
	w := aWorkspaceFor(srv.URL)

	info, err := w.api.authTest(context.Background())
	if err != nil {
		t.Fatalf("authTest: %v", err)
	}
	if all := seen(); len(all) != 1 || all[0].method != "auth.test" {
		t.Fatalf("posted %+v", all)
	}
	if info.TeamID != "T01" || info.Team != "acme" || info.UserID != "U01" || info.User != "aarav" {
		t.Fatalf("info = %+v", info)
	}
	if got := apiBaseFrom(info.URL); got != "https://acme.slack.com/api/" {
		t.Fatalf("the base worked out from %q is %q", info.URL, got)
	}
}

func TestThreadsAreTheirRootsWithTheCountOfWhatWasNotRead(t *testing.T) {
	srv, seen := aSlackThatAnswers(t, map[string]string{
		"subscriptions.thread.getView": `{"ok":true,"threads":[
			{"root_msg":{"ts":"1700000000.000100","text":"the root","channel":"C1","user":"U02"},
			 "unread_replies":[{"ts":"1700000000.000200"},{"ts":"1700000000.000300"}]},
			{"root_msg":{"ts":"1700000000.000400","text":"all read","channel":"C2","user":"U03"},
			 "unread_replies":[]}]}`,
	})
	w := aWorkspaceFor(srv.URL)

	got, err := w.threads(context.Background(), args{})
	if err != nil {
		t.Fatalf("threads: %v", err)
	}
	all := seen()
	// the roots come back with who wrote them, so their names are looked up after the
	// one page that asked for the threads: the test is about that page, not about the
	// lookups that follow it
	if len(all) < 1 || all[0].method != "subscriptions.thread.getView" {
		t.Fatalf("threads posted %+v", all)
	}
	if got := all[0].form.Get("limit"); got != "20" {
		t.Errorf("the thread view asked for limit=%q, wanted 20", got)
	}
	for _, p := range all[1:] {
		if p.method != "users.info" {
			t.Errorf("threads posted %q after the view", p.method)
		}
	}

	answered := got.(obj)
	found, ok := answered["found"].([]wireMessage)
	if !ok || len(found) != 2 {
		t.Fatalf("found = %v", answered["found"])
	}
	if found[0].TS != "1700000000.000100" || found[0].ThreadTS != found[0].TS {
		t.Fatalf("a thread's root is not its own root: %+v", found[0])
	}
	if found[0].ChannelID != "C1" || found[0].Text != "the root" || found[0].UserID != "U02" {
		t.Fatalf("root = %+v", found[0])
	}
	unread, ok := answered["unread"].(map[string]int)
	if !ok {
		t.Fatalf("unread = %v", answered["unread"])
	}
	if unread["1700000000.000100"] != 2 {
		t.Fatalf("unread = %v", unread)
	}
	if _, wrong := unread["1700000000.000400"]; wrong {
		t.Fatalf("a thread with nothing unread is in the unread map: %v", unread)
	}
}

func TestEditingAndDeletingAMessageSayWhichOne(t *testing.T) {
	srv, seen := aSlackThatAnswers(t, nil)
	w := aWorkspaceFor(srv.URL)

	if _, err := w.edit(context.Background(), args{ChannelID: "C1", TS: "1700000000.000100", Text: "fixed"}); err != nil {
		t.Fatalf("edit: %v", err)
	}
	if _, err := w.remove(context.Background(), args{ChannelID: "C1", TS: "1700000000.000100"}); err != nil {
		t.Fatalf("delete: %v", err)
	}

	all := seen()
	if len(all) != 2 {
		t.Fatalf("posted %+v", all)
	}
	if all[0].method != "chat.update" {
		t.Errorf("an edit called %q", all[0].method)
	}
	for field, want := range map[string]string{"channel": "C1", "ts": "1700000000.000100", "text": "fixed"} {
		if got := all[0].form.Get(field); got != want {
			t.Errorf("edit sent %s=%q, wanted %q", field, got, want)
		}
	}
	if all[1].method != "chat.delete" {
		t.Errorf("a delete called %q", all[1].method)
	}
	if got := all[1].form.Get("ts"); got != "1700000000.000100" {
		t.Errorf("delete sent ts=%q", got)
	}
}

func TestReactionsAreTriedByNameUntilOneIsSlacks(t *testing.T) {
	// one emoji goes by several names and Slack takes only its own: the extra names are
	// alternatives, tried in order while Slack says the name is not one of its own, not
	// three reactions to add. The fake refuses every name, so every name is tried.
	srv, seen := aSlackThatAnswers(t, map[string]string{
		"reactions.add": `{"ok":false,"error":"invalid_name"}`,
	})
	w := aWorkspaceFor(srv.URL)

	if _, err := w.react(context.Background(), args{ChannelID: "C1", TS: "1700000000.000100", Emoji: "tada", Others: []string{"wave", "rocket"}}); err == nil {
		t.Fatal("react came back as done when every name was refused")
	}
	if _, err := w.unreact(context.Background(), args{ChannelID: "C1", TS: "1700000000.000100", Emoji: "tada"}); err != nil {
		t.Fatalf("unreact: %v", err)
	}

	all := seen()
	if len(all) != 4 {
		t.Fatalf("posted %+v, wanted three adds and one remove", all)
	}
	for i, want := range []string{"tada", "wave", "rocket"} {
		if all[i].method != "reactions.add" || all[i].form.Get("name") != want {
			t.Errorf("add %d = %q %q", i, all[i].method, all[i].form.Get("name"))
		}
		if all[i].form.Get("timestamp") != "1700000000.000100" || all[i].form.Get("channel") != "C1" {
			t.Errorf("add %d sent %v", i, all[i].form)
		}
	}
	if all[3].method != "reactions.remove" || all[3].form.Get("name") != "tada" {
		t.Errorf("remove = %q %q", all[3].method, all[3].form.Get("name"))
	}
}

func TestPinningAndUnpinningCarryTheTimestamp(t *testing.T) {
	srv, seen := aSlackThatAnswers(t, nil)
	w := aWorkspaceFor(srv.URL)

	if _, err := w.pin(context.Background(), args{ChannelID: "C1", TS: "1700000000.000100"}); err != nil {
		t.Fatalf("pin: %v", err)
	}
	if _, err := w.unpin(context.Background(), args{ChannelID: "C1", TS: "1700000000.000100"}); err != nil {
		t.Fatalf("unpin: %v", err)
	}

	all := seen()
	if len(all) != 2 {
		t.Fatalf("posted %+v", all)
	}
	if all[0].method != "pins.add" || all[1].method != "pins.remove" {
		t.Fatalf("methods %q and %q", all[0].method, all[1].method)
	}
	for i := range all {
		if all[i].form.Get("channel") != "C1" || all[i].form.Get("timestamp") != "1700000000.000100" {
			t.Errorf("post %d sent %v", i, all[i].form)
		}
	}
}

func TestTheMemberDirectoryAsksOnePageOfAHundredAtACursor(t *testing.T) {
	srv, seen := aSlackThatAnswers(t, map[string]string{
		"conversations.members": `{"ok":true,"members":["U02","U03"]}`,
	})
	w := aWorkspaceFor(srv.URL)

	if _, err := w.directory(context.Background(), args{Kind: "members", ChannelID: "C1", Cursor: "abc"}); err != nil {
		t.Fatalf("directory: %v", err)
	}
	all := seen()
	// the page comes first; the names in it are looked up after
	if len(all) < 1 || all[0].method != "conversations.members" {
		t.Fatalf("posted %+v", all)
	}
	for _, p := range all[1:] {
		if p.method != "users.info" {
			t.Errorf("the member page posted %q after itself", p.method)
		}
	}
	for field, want := range map[string]string{"channel": "C1", "limit": "100", "cursor": "abc"} {
		if got := all[0].form.Get(field); got != want {
			t.Errorf("directory sent %s=%q, wanted %q", field, got, want)
		}
	}
}

// one page: `thread` follows up to five pages of 200 through `next_cursor`, and
// this fake answers one page with has_more false, so the second pass is untested
func TestAThreadIsItsRootAndItsReplies(t *testing.T) {
	srv, seen := aSlackThatAnswers(t, map[string]string{
		"conversations.replies": `{"ok":true,"has_more":false,"messages":[
			{"ts":"1700000000.000100","text":"the root","user":"U01"},
			{"ts":"1700000000.000200","text":"first reply","user":"U02"},
			{"ts":"1700000000.000300","text":"second reply","user":"U03"}]}`,
		"users.info": `{"ok":true,"user":{"id":"U01","name":"aarav"}}`,
	})
	w := aWorkspaceFor(srv.URL)

	got, err := w.thread(context.Background(), args{ChannelID: "C1", RootTS: "1700000000.000100"})
	if err != nil {
		t.Fatalf("thread: %v", err)
	}
	// the people in the thread are looked up after it is read, so the replies
	// call is first and the users.info calls follow it
	all := seen()
	if len(all) == 0 || all[0].method != "conversations.replies" {
		t.Fatalf("posted %+v", all)
	}
	if all[0].form.Get("ts") != "1700000000.000100" || all[0].form.Get("limit") != "200" {
		t.Fatalf("asked for %v", all[0].form)
	}

	answered := got.(obj)
	root, ok := answered["root"].(wireMessage)
	if !ok || root.TS != "1700000000.000100" || root.Text != "the root" {
		t.Fatalf("root = %v", answered["root"])
	}
	replies, ok := answered["replies"].([]wireMessage)
	if !ok || len(replies) != 2 {
		t.Fatalf("replies = %v", answered["replies"])
	}
	if replies[0].TS != "1700000000.000200" || replies[1].TS != "1700000000.000300" {
		t.Fatalf("replies = %+v", replies)
	}
	if answered["channel_id"] != "C1" || answered["root_ts"] != "1700000000.000100" {
		t.Fatalf("answered %v", answered)
	}
}

func TestACustomEmojiListIsSplitIntoNamesAndAliases(t *testing.T) {
	srv, seen := aSlackThatAnswers(t, map[string]string{
		"emoji.list": `{"ok":true,"emoji":{"tada":"https://emoji.slack-edge.com/1/tada.png","zzz":"https://e/zzz.png","party":"alias:tada"}}`,
	})
	w := aWorkspaceFor(srv.URL)

	got, err := w.emojiList(context.Background(), args{})
	if err != nil {
		t.Fatalf("emojiList: %v", err)
	}
	if all := seen(); len(all) != 1 || all[0].method != "emoji.list" {
		t.Fatalf("posted %+v", all)
	}
	answered := got.(obj)
	names, ok := answered["names"].([]string)
	if !ok || len(names) != 2 || names[0] != "tada" || names[1] != "zzz" {
		t.Fatalf("names = %v", answered["names"])
	}
	aliases, ok := answered["aliases"].(map[string]string)
	if !ok || len(aliases) != 1 || aliases["party"] != "tada" {
		t.Fatalf("aliases = %v", answered["aliases"])
	}
}

func TestAPersonIsTheirProfileAndWhetherTheyAreHere(t *testing.T) {
	srv, _ := aSlackThatAnswers(t, map[string]string{
		"users.info":        `{"ok":true,"user":{"id":"U02","name":"bob","profile":{"display_name":"bob","real_name":"Bob Smith","title":"engineer"}}}`,
		"users.getPresence": `{"ok":true,"presence":"away"}`,
		"dnd.info":          `{"ok":true,"dnd_enabled":false,"snooze_enabled":false}`,
	})
	w := aWorkspaceFor(srv.URL)

	got, err := w.person(context.Background(), args{UserID: "U02"})
	if err != nil {
		t.Fatalf("person: %v", err)
	}
	answered := got.(obj)
	u, ok := answered["user"].(wireUser)
	if !ok {
		t.Fatalf("user = %v", answered["user"])
	}
	if u.ID != "U02" || u.DisplayName != "bob" || u.RealName != "Bob Smith" || u.Title != "engineer" {
		t.Fatalf("user = %+v", u)
	}
	if u.Presence != "away" {
		t.Fatalf("presence = %q", u.Presence)
	}
}

func TestSomebodyInDoNotDisturbIsShownAsSuch(t *testing.T) {
	now := time.Now().Unix()
	srv, _ := aSlackThatAnswers(t, map[string]string{
		"users.info":        `{"ok":true,"user":{"id":"U02","name":"bob"}}`,
		"users.getPresence": `{"ok":true,"presence":"active"}`,
		"dnd.info":          fmt.Sprintf(`{"ok":true,"dnd_enabled":true,"next_dnd_start_ts":%d,"next_dnd_end_ts":%d,"snooze_enabled":false}`, now-60, now+3600),
	})
	w := aWorkspaceFor(srv.URL)

	got, err := w.person(context.Background(), args{UserID: "U02"})
	if err != nil {
		t.Fatalf("person: %v", err)
	}
	if u := got.(obj)["user"].(wireUser); u.Presence != "dnd" {
		t.Fatalf("presence = %q, wanted dnd", u.Presence)
	}
}

func TestForwardingSendsTheLinkToTheOtherChannel(t *testing.T) {
	srv, seen := aSlackThatAnswers(t, map[string]string{
		"chat.getPermalink": `{"ok":true,"permalink":"https://acme.slack.com/archives/C1/p1700000000000100"}`,
		"chat.postMessage":  `{"ok":true,"ts":"1700000000.000900"}`,
	})
	w := aWorkspaceFor(srv.URL)

	if _, err := w.forward(context.Background(), args{ChannelID: "C1", TS: "1700000000.000100", To: "C2", Text: "look"}); err != nil {
		t.Fatalf("forward: %v", err)
	}
	all := seen()
	if len(all) != 2 || all[0].method != "chat.getPermalink" || all[1].method != "chat.postMessage" {
		t.Fatalf("posted %+v", all)
	}
	if all[0].form.Get("channel") != "C1" || all[0].form.Get("message_ts") != "1700000000.000100" {
		t.Fatalf("the permalink was asked for with %v", all[0].form)
	}
	if all[1].form.Get("channel") != "C2" {
		t.Fatalf("forwarded to %q, wanted C2", all[1].form.Get("channel"))
	}
	if got := all[1].form.Get("text"); got != "look\n<https://acme.slack.com/archives/C1/p1700000000000100>" {
		t.Fatalf("forwarded text = %q", got)
	}
}

// readCommands reads the command list back through JSON, because the list is a
// type made inside the handler and cannot be named here.
func readCommands(t *testing.T, got interface{}) []struct {
	Name  string `json:"name"`
	Desc  string `json:"desc"`
	Usage string `json:"usage"`
} {
	t.Helper()
	answered, ok := got.(obj)
	if !ok {
		t.Fatalf("answered with %T", got)
	}
	raw, err := json.Marshal(answered["commands"])
	if err != nil {
		t.Fatalf("the command list will not marshal: %v", err)
	}
	var list []struct {
		Name  string `json:"name"`
		Desc  string `json:"desc"`
		Usage string `json:"usage"`
	}
	if err := json.Unmarshal(raw, &list); err != nil {
		t.Fatalf("the command list is not a list: %v (%s)", err, raw)
	}
	return list
}

func TestTheCommandListIsReadAsAListOrAsAMap(t *testing.T) {
	t.Run("a list", func(t *testing.T) {
		srv, seen := aSlackThatAnswers(t, map[string]string{
			"commands.list": `{"ok":true,"commands":[
				{"name":"/away","desc":"set yourself away","usage":"/away"},
				{"name":"remind","desc":"remind me"},
				{"name":""}]}`,
		})
		w := aWorkspaceFor(srv.URL)

		got, err := w.slashList(context.Background(), args{})
		if err != nil {
			t.Fatalf("slashList: %v", err)
		}
		if all := seen(); len(all) != 1 || all[0].method != "commands.list" {
			t.Fatalf("posted %+v", all)
		}
		list := readCommands(t, got)
		if len(list) != 2 || list[0].Name != "away" || list[1].Name != "remind" {
			t.Fatalf("commands = %+v", list)
		}
	})

	t.Run("a map", func(t *testing.T) {
		srv, _ := aSlackThatAnswers(t, map[string]string{
			"commands.list": `{"ok":true,"commands":{"/away":{"desc":"set yourself away"},"remind":{"desc":"remind me"}}}`,
		})
		w := aWorkspaceFor(srv.URL)

		got, err := w.slashList(context.Background(), args{})
		if err != nil {
			t.Fatalf("slashList: %v", err)
		}
		list := readCommands(t, got)
		if len(list) != 2 || list[0].Name != "away" || list[1].Name != "remind" {
			t.Fatalf("commands = %+v", list)
		}
		if list[0].Desc != "set yourself away" {
			t.Fatalf("the description was lost: %+v", list[0])
		}
	})
}

func TestTypingWithNoSocketIsNotAFailure(t *testing.T) {
	w := aWorkspaceFor("http://127.0.0.1:1")

	got, err := w.typing(context.Background(), args{ChannelID: "C1", ThreadTS: "1700000000.000100"})
	if err != nil {
		t.Fatalf("typing with no socket came back as %v", err)
	}
	if got != nil {
		t.Fatalf("typing answered %v", got)
	}
}

func TestBootTakesWhatIsMutedAndWhatMakesANoiseFromThePrefs(t *testing.T) {
	srv, seen := aSlackThatAnswers(t, map[string]string{
		"client.userBoot": `{"ok":true,
			"channels":[{"id":"C1","name":"general","is_member":true},{"id":"C2","name":"quiet","is_member":true}],
			"ims":[{"id":"D1","user":"U02"}],
			"starred":["C1"],
			"prefs":{
				"muted_channels":"C1,C2",
				"highlight_words":" ferry, notes ",
				"all_notifications_prefs":"{\"channels\":{\"C3\":{\"muted\":true,\"desktop\":\"mentions\"}},\"global\":{\"global_desktop\":\"everything\"}}"
			},
			"subteams":{"self":["S1"]}}`,
	})
	w := aWorkspaceFor(srv.URL)

	channels, set, err := w.boot(context.Background())
	if err != nil {
		t.Fatalf("boot: %v", err)
	}
	all := seen()
	if len(all) != 1 || all[0].method != "client.userBoot" {
		t.Fatalf("posted %+v", all)
	}
	if all[0].form.Get("version_all_channels") != "false" || all[0].form.Get("return_all_relevant_mpdms") != "true" {
		t.Fatalf("asked with %v", all[0].form)
	}

	if len(channels) != 3 {
		t.Fatalf("%d channels and ims, wanted 3", len(channels))
	}
	if !channels[2].IsIM {
		t.Fatalf("the im was not marked as one: %+v", channels[2])
	}
	for _, id := range []string{"C1", "C2", "C3"} {
		if !set.muted[id] {
			t.Errorf("%s is not muted", id)
		}
	}
	if set.notify["C3"] != "mentions" {
		t.Errorf("C3 makes a noise for %q", set.notify["C3"])
	}
	if set.usual != "everything" {
		t.Errorf("the usual is %q", set.usual)
	}
	if len(set.keywords) != 2 || set.keywords[0] != "ferry" || set.keywords[1] != "notes" {
		t.Errorf("keywords = %v", set.keywords)
	}
	if len(set.groups) != 1 || set.groups[0] != "S1" {
		t.Errorf("groups = %v", set.groups)
	}
	if len(set.starred) != 1 || set.starred[0] != "C1" {
		t.Errorf("starred = %v", set.starred)
	}
}

func TestARefusedBootFallsBackToTheDocumentedWayAndKeepsWhatItHas(t *testing.T) {
	srv, seen := aSlackThatAnswers(t, map[string]string{
		"client.userBoot": `{"ok":false,"error":"missing_scope"}`,
		"users.conversations": `{"ok":true,"channels":[{"id":"C1","name":"general"}],
			"response_metadata":{"next_cursor":""}}`,
	})
	w := aWorkspaceFor(srv.URL)

	channels, set, err := w.boot(context.Background())
	if err != nil {
		t.Fatalf("boot: %v", err)
	}
	all := seen()
	if len(all) != 2 || all[1].method != "users.conversations" {
		t.Fatalf("posted %+v", all)
	}
	if all[1].form.Get("limit") != "200" || all[1].form.Get("types") != "public_channel,private_channel,mpim,im" {
		t.Fatalf("asked with %v", all[1].form)
	}
	if len(channels) != 1 || channels[0].ID != "C1" {
		t.Fatalf("channels = %+v", channels)
	}
	// the documented way knows no mutes, and the maps are still usable
	if set.muted == nil || set.notify == nil {
		t.Fatalf("the habits came back with nothing in them: %+v", set)
	}
}

func TestActivitySaysWhyEachThingIsThere(t *testing.T) {
	srv, seen := aSlackThatAnswers(t, map[string]string{
		"activity.feed": `{"ok":true,"items":[
			{"item":{"type":"message_reaction","message":{"channel":"C1","ts":"1700000000.000100"},
				"reaction":{"user":"U02","name":"tada"}}},
			{"item":{"type":"thread_reply","message":{"channel":"C2","ts":"1700000000.000200"}}},
			{"item":{"type":"at_user","message":{"channel":"C3","ts":"1700000000.000300"}}},
			{"item":{"type":"at_user","message":{"channel":"","ts":""}}}]}`,
		"conversations.replies": `{"ok":true,"messages":[{"ts":"1700000000.000100","text":"one","user":"U03"}]}`,
	})
	w := aWorkspaceFor(srv.URL)

	got, err := w.activity(context.Background(), args{})
	if err != nil {
		t.Fatalf("activity: %v", err)
	}
	all := seen()
	if len(all) == 0 || all[0].method != "activity.feed" {
		t.Fatalf("posted %+v", all)
	}
	if all[0].form.Get("limit") != "25" || all[0].form.Get("mode") != "chrono_reads_and_unreads" {
		t.Fatalf("asked with %v", all[0].form)
	}

	answered := got.(obj)
	why, ok := answered["why"].(map[string]string)
	if !ok {
		t.Fatalf("why = %v", answered["why"])
	}
	if why["1700000000.000100"] != "<@U02> reacted :tada:" {
		t.Errorf("a reaction reads %q", why["1700000000.000100"])
	}
	if why["1700000000.000200"] != "replied" {
		t.Errorf("a reply reads %q", why["1700000000.000200"])
	}
	if why["1700000000.000300"] != "mentioned you" {
		t.Errorf("a mention reads %q", why["1700000000.000300"])
	}
	if _, wrong := why[""]; wrong {
		t.Errorf("an item with no message was counted: %v", why)
	}
}

func TestARefusedActivityFeedFallsBackToTheMentions(t *testing.T) {
	srv, seen := aSlackThatAnswers(t, map[string]string{
		"activity.feed":   `{"ok":false,"error":"unknown_method"}`,
		"search.messages": `{"ok":true,"messages":{"total":0,"matches":[]}}`,
	})
	w := aWorkspaceFor(srv.URL)
	w.who.UserID = "U01"

	if _, err := w.activity(context.Background(), args{}); err != nil {
		t.Fatalf("activity: %v", err)
	}
	all := seen()
	if len(all) != 2 || all[1].method != "search.messages" {
		t.Fatalf("posted %+v", all)
	}
	if q := all[1].form.Get("query"); q != "<@U01>" {
		t.Fatalf("the fallback searched for %q", q)
	}
}

func TestSavedMessagesComeWithWhatTheyAreDue(t *testing.T) {
	srv, seen := aSlackThatAnswers(t, map[string]string{
		// one message, because this fake answers every read of a message with the same
		// one: a second message could only be told apart by a fake that reads the
		// request, as the one in TestEachLeavesOutWhatItCannotRead does
		"saved.list": `{"ok":true,"saved_items":[
			{"item_type":"message","item_id":"C1","ts":"1700000000.000100","date_due":1700000000},
			{"item_type":"file","item_id":"F1","ts":"1700000000.000300"}]}`,
		"conversations.replies": `{"ok":true,"messages":[{"ts":"1700000000.000100","text":"kept","user":"U03"}]}`,
	})
	w := aWorkspaceFor(srv.URL)

	got, err := w.saved(context.Background(), args{})
	if err != nil {
		t.Fatalf("saved: %v", err)
	}
	all := seen()
	if len(all) == 0 || all[0].method != "saved.list" {
		t.Fatalf("posted %+v", all)
	}
	if all[0].form.Get("filter") != "saved" || all[0].form.Get("limit") != "40" {
		t.Fatalf("asked with %v", all[0].form)
	}
	answered := got.(obj)
	due, ok := answered["due"].(map[string]int64)
	if !ok {
		t.Fatalf("due = %v", answered["due"])
	}
	if due["1700000000.000100"] != 1700000000 {
		t.Errorf("due = %v", due)
	}
	if _, wrong := due["1700000000.000300"]; wrong {
		t.Errorf("a file with no due date is in the due map: %v", due)
	}
	found, ok := answered["found"].([]wireMessage)
	if !ok || len(found) != 1 {
		t.Fatalf("found = %v", answered["found"])
	}
}

func TestBookmarksAndUserGroupsComeBackAsTheFieldsTheCardDraws(t *testing.T) {
	srv, seen := aSlackThatAnswers(t, map[string]string{
		"bookmarks.list":  `{"ok":true,"bookmarks":[{"id":"Bk1","title":"the plan","link":"https://example.com/plan","emoji":"clipboard"}]}`,
		"usergroups.list": `{"ok":true,"usergroups":[{"id":"S01","handle":"on-call","name":"On call"}]}`,
	})
	w := aWorkspaceFor(srv.URL)

	got, err := w.bookmarks(context.Background(), args{ChannelID: "C1"})
	if err != nil {
		t.Fatalf("bookmarks: %v", err)
	}
	marks := got.(obj)["bookmarks"].([]obj)
	if len(marks) != 1 {
		t.Fatalf("bookmarks = %v", got)
	}
	if marks[0]["id"] != "Bk1" || marks[0]["title"] != "the plan" || marks[0]["url"] != "https://example.com/plan" || marks[0]["emoji"] != "clipboard" {
		t.Fatalf("a bookmark reads %v", marks[0])
	}

	groups, err := w.usergroups(context.Background(), args{})
	if err != nil {
		t.Fatalf("usergroups: %v", err)
	}
	list := groups.(obj)["usergroups"].([]obj)
	if len(list) != 1 || list[0]["handle"] != "on-call" || list[0]["name"] != "On call" {
		t.Fatalf("usergroups = %v", groups)
	}
	if all := seen(); len(all) != 2 || all[0].form.Get("channel_id") != "C1" {
		t.Fatalf("posted %+v", all)
	}
}

func TestOneMessageIsAskedForInclusivelyAndKeptOnlyIfItIsTheOne(t *testing.T) {
	srv, seen := aSlackThatAnswers(t, map[string]string{
		"conversations.replies": `{"ok":true,"messages":[
			{"ts":"1700000000.000050","text":"a neighbour"},
			{"ts":"1700000000.000100","text":"the one","user":"U01"}]}`,
	})
	w := aWorkspaceFor(srv.URL)

	got, err := w.one(context.Background(), "C1", "1700000000.000100")
	if err != nil {
		t.Fatalf("one: %v", err)
	}
	all := seen()
	if len(all) != 1 || all[0].method != "conversations.replies" {
		t.Fatalf("posted %+v", all)
	}
	for field, want := range map[string]string{"channel": "C1", "ts": "1700000000.000100", "limit": "1", "inclusive": "true"} {
		if v := all[0].form.Get(field); v != want {
			t.Errorf("asked for %s=%q, wanted %q", field, v, want)
		}
	}
	if got.TS != "1700000000.000100" || got.Text != "the one" || got.UserID != "U01" {
		t.Fatalf("got %+v", got)
	}
}

func TestAMessageThatIsNotInItsOwnAnswerIsNotFound(t *testing.T) {
	srv, _ := aSlackThatAnswers(t, map[string]string{
		"conversations.replies": `{"ok":true,"messages":[{"ts":"1700000000.000050","text":"a neighbour"}]}`,
	})
	w := aWorkspaceFor(srv.URL)

	_, err := w.one(context.Background(), "C1", "1700000000.000100")
	if err == nil {
		t.Fatal("a message that was not in the answer came back as found")
	}
	if !said(err, "message_not_found") {
		t.Fatalf("the refusal came back as %v", err)
	}
}

func TestEachLeavesOutWhatItCannotRead(t *testing.T) {
	srv := httptest.NewServer(http.HandlerFunc(func(rw http.ResponseWriter, r *http.Request) {
		_ = r.ParseForm()
		rw.Header().Set("Content-Type", "application/json")
		if strings.HasSuffix(r.URL.Path, "conversations.replies") {
			ts := r.PostForm.Get("ts")
			if ts == "1700000000.000200" {
				_, _ = rw.Write([]byte(`{"ok":false,"error":"message_not_found"}`))
				return
			}
			_, _ = rw.Write([]byte(`{"ok":true,"messages":[{"ts":"` + ts + `","text":"here","user":"U01"}]}`))
			return
		}
		_, _ = rw.Write([]byte(`{"ok":true}`))
	}))
	defer srv.Close()
	w := aWorkspaceFor(srv.URL)

	got := w.each(context.Background(), [][2]string{
		{"C1", "1700000000.000100"},
		{"C1", "1700000000.000200"},
		{"C1", "1700000000.000300"},
	})

	if len(got) != 2 {
		t.Fatalf("%d messages came back, wanted the two that could be read: %+v", len(got), got)
	}
	if got[0].TS != "1700000000.000100" || got[1].TS != "1700000000.000300" {
		t.Fatalf("kept %+v", got)
	}
}

// A message carries a truncated reactor list once it has a few, so the count on
// screen can be opened only by asking for the whole thing.
func TestReactionsAsksForTheWholeListAndNamesThePeopleInIt(t *testing.T) {
	srv, seen := aSlackThatAnswers(t, map[string]string{
		"reactions.get": `{"ok":true,"message":{"reactions":[
			{"name":"tada","count":42,"users":["U1","U2","U3"]},
			{"name":"eyes","count":1,"users":["U4"]}]}}`,
		"users.info": `{"ok":true,"user":{"id":"U1","name":"one","profile":{}}}`,
	})
	w := aWorkspaceFor(srv.URL)

	got, err := w.reactions(context.Background(), args{ChannelID: "C1", TS: "1700000000.000100"})
	if err != nil {
		t.Fatalf("reactions: %v", err)
	}
	m, ok := got.(obj)
	if !ok {
		t.Fatalf("reactions answered with %T", got)
	}
	list, ok := m["reactions"].([]wireReaction)
	if !ok {
		t.Fatalf("reactions came back as %T", m["reactions"])
	}
	if len(list) != 2 || list[0].Name != "tada" || list[0].Count != 42 || len(list[0].Users) != 3 {
		t.Fatalf("the list came back as %+v", list)
	}
	all := seen()
	if len(all) == 0 || all[0].method != "reactions.get" {
		t.Fatalf("the first call was %+v, wanted reactions.get", all)
	}
	if all[0].form.Get("full") != "true" || all[0].form.Get("timestamp") != "1700000000.000100" || all[0].form.Get("channel") != "C1" {
		t.Errorf("reactions.get was asked %+v, wanted full=true for C1 at that ts", all[0].form)
	}
}
