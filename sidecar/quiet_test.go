package main

import (
	"context"
	"image"
	"image/color"
	"io"
	"net/http"
	"net/http/httptest"
	"strconv"
	"strings"
	"sync"
	"testing"
	"time"

	"github.com/gorilla/websocket"
)

func TestTheOtherWorkspaceIsHeardWithoutBeingOpen(t *testing.T) {
	r, fake := newRig(t)
	r.connect()
	r.event("elsewhere", `"mention":1`)
	other := fake.other
	other.post(other.channel("K2"), &demoMsg{User: "U2", Text: "rhubarb"})
	other.post(other.channel("D91"), &demoMsg{User: "U1", Text: "hello?"})
	r.event("elsewhere", `"mention":2`)
	other.tell(obj{"type": "channel_marked", "channel": "K1", "ts": "9999999999.000000"})
	r.event("elsewhere", `"mention":1,"team_id":"T2","unread":true`)

	// going there turns the two round
	r.early = nil
	r.must("connect", obj{"team_id": "T2"}, nil)
	r.event("session", `"live"`)
	r.event("elsewhere", `"T1"`)
	other.post(other.channel("K2"), &demoMsg{User: "U2", Text: "strawberries"})
	r.event("message_new", "strawberries")
	fake.post(fake.channel("C2"), &demoMsg{User: "U2", Text: "nobody is looking at this"})
	r.must("hello", obj{}, nil)
	for _, l := range r.early {
		if l.Event == "message_new" && strings.Contains(string(l.Data), "nobody is looking") {
			t.Error("a workspace that is not open put its messages on the pipe")
		}
	}
}

func TestAFailedSwitchLeavesNothingOpenBehindIt(t *testing.T) {
	r, fake := newRig(t)
	r.connect()
	fake.other.mu.Lock()
	fake.other.deaf = true
	fake.other.mu.Unlock()
	if l := r.ask("connect", obj{"team_id": "T2"}); l.OK || !l.Error.Fatal {
		t.Fatalf("%+v", l)
	}
	if l := r.event("session", `"expired"`); !strings.Contains(string(l.Data), `"T2"`) {
		t.Errorf("the wrong workspace is said to have ended: %s", l.Data)
	}
	if l := r.ask("sidebar", obj{}); l.OK || l.Error.Code != "no_session" {
		t.Errorf("the workspace that was left still answers: %+v", l)
	}
}

func TestHowMuchIsToldAndWhichWordsCount(t *testing.T) {
	r, _ := newRig(t)
	r.connect()
	var side struct {
		Channels []wireChannel
		Keywords []string
		Groups   []string
		Notify   string
	}
	r.must("notify", obj{"channel_id": "C2", "name": "nothing"}, nil)
	r.must("set_keywords", obj{"text": " harbour, , release notes "}, nil)
	r.must("sidebar", obj{}, &side)
	if strings.Join(side.Keywords, "|") != "harbour|release notes" || len(side.Groups) != 1 || side.Notify != "mentions" {
		t.Errorf("%+v", side)
	}
	for _, c := range side.Channels {
		if want := map[bool]string{true: "nothing"}[c.ID == "C2"]; c.Notify != want {
			t.Errorf("%s is told %q", c.ID, c.Notify)
		}
	}
	r.must("notify", obj{"channel_id": "C2", "name": "default"}, nil)
	r.must("set_keywords", obj{"text": ""}, nil)
	if l := r.ask("notify", obj{"channel_id": "C2", "name": "loudly"}); l.OK {
		t.Error("took a level there is not")
	}
}

func TestASidebarThatWasHeldUpSaysSo(t *testing.T) {
	r, fake := newRig(t)
	r.connect()
	fake.mu.Lock()
	fake.limited = "client.counts"
	fake.mu.Unlock()
	if l := r.ask("sidebar", obj{}); l.OK || l.Error.RetryAfter != 1 {
		t.Fatalf("a sidebar without its counts: %+v", l)
	}
	fake.mu.Lock()
	fake.limited = ""
	fake.mu.Unlock()
	r.must("sidebar", obj{}, nil)
}

func TestATroubledSlackIsNotADeadSession(t *testing.T) {
	srv := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, _ *http.Request) {
		w.Header().Set("Content-Type", "text/html")
		w.WriteHeader(http.StatusBadGateway)
	}))
	defer srv.Close()
	if err := newAPI(srv.URL, "t", "c").call(context.Background(), "x", nil, nil); err == nil || ended(err) {
		t.Errorf("%v", err)
	}
}

func TestAQuietSocketIsKeptOpenByOurOwnPing(t *testing.T) {
	up := websocket.Upgrader{}
	srv := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		c, err := up.Upgrade(w, r, nil)
		if err != nil {
			return
		}
		defer c.Close()
		_, _, _ = c.ReadMessage() // answers pings and says nothing
	}))
	defer srv.Close()
	c, _, err := websocket.DefaultDialer.Dial("ws"+strings.TrimPrefix(srv.URL, "http"), nil)
	if err != nil {
		t.Fatal(err)
	}
	ctx, cancel := context.WithTimeout(context.Background(), 1200*time.Millisecond)
	defer cancel()
	began := time.Now()
	_ = (&socket{conn: c, deadline: 400 * time.Millisecond}).run(ctx)
	if lasted := time.Since(began); lasted < time.Second {
		t.Errorf("hung up after %v", lasted)
	}
}

func TestEventsGoOutInTheOrderTheyAreNumbered(t *testing.T) {
	in, out := io.Pipe()
	c := newConn(out)
	ctx, cancel := context.WithCancel(context.Background())
	var all sync.WaitGroup
	for range 20 {
		all.Add(1)
		go func() {
			defer all.Done()
			for range 20 {
				_ = c.emitWhile(ctx, "x", obj{})
			}
		}()
	}
	go func() {
		all.Wait()
		cancel()
		_ = c.emitWhile(ctx, "late", obj{})
		out.Close()
	}()
	b, _ := io.ReadAll(in)
	lines := strings.Split(strings.TrimSpace(string(b)), "\n")
	if len(lines) != 400 {
		t.Fatalf("%d lines", len(lines))
	}
	for i, l := range lines {
		if !strings.Contains(l, `"seq":`+strconv.Itoa(i+1)+`,`) {
			t.Fatalf("line %d is %s", i+1, l)
		}
	}
}

func TestWhatCanBeSeenThroughShowsWhatIsUnderIt(t *testing.T) {
	img := image.NewNRGBA(image.Rect(0, 0, 2, 1))
	img.Set(0, 0, color.NRGBA{255, 0, 0, 255})
	_, _, rgb := shrink(img, 2, 1, shade("102030"))
	if string(rgb) != "\xff\x00\x00\x10\x20\x30" {
		t.Errorf("% x", rgb)
	}
	if shade("nonsense") != [3]uint64{255, 255, 255} {
		t.Error("no colour is not white")
	}
}
