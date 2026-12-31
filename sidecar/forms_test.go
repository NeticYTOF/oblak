package main

// The say-and-forget commands: the ones whose answer is dropped, so a wrong
// field name would do nothing at all and say nothing about it. What is held
// here is what each one puts in the form it posts, and where it posts it.

import (
	"bytes"
	"context"
	"net/http"
	"net/http/httptest"
	"net/url"
	"strings"
	"sync"
	"testing"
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
		api:   newAPI(base+"/api", "xoxc-a-token", "d=xoxd-a-cookie"),
		out:   newConn(&bytes.Buffer{}),
		ctx:   context.Background(),
		users: map[string]wireUser{},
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
