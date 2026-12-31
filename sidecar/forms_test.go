package main

// The say-and-forget commands: the ones whose answer is dropped, so a wrong
// field name would do nothing at all and say nothing about it. What is held
// here is what each one puts in the form it posts, and where it posts it.

import (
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
			w := &workspace{api: newAPI(srv.URL+"/api", "xoxc-a-token", "d=xoxd-a-cookie")}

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
	w := &workspace{api: newAPI(srv.URL+"/api", "xoxc-a-token", "d=xoxd-a-cookie")}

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
	w := &workspace{api: newAPI(srv.URL+"/api", "xoxc-a-token", "d=xoxd-a-cookie")}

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
