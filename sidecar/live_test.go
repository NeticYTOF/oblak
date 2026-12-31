package main

// The socket's frames as protocol events, without a socket: each frame is fed
// straight to the handler and what comes out is read back. The frames that go
// on to fetch a name or a channel are not here, because they need a workspace
// with an api behind it; everything that answers from the frame alone is.

import (
	"bytes"
	"context"
	"encoding/json"
	"strings"
	"testing"
)

// aLiveWorkspace is a workspace with somewhere for its events to go.
func aLiveWorkspace() (*workspace, *bytes.Buffer) {
	var buf bytes.Buffer
	w := &workspace{out: newConn(&buf), ctx: context.Background(), who: session{UserID: "U01"}}
	return w, &buf
}

// eventsOf reads back the events a workspace has said.
func eventsOf(t *testing.T, buf *bytes.Buffer) []struct {
	Event string                 `json:"event"`
	Data  map[string]interface{} `json:"data"`
} {
	t.Helper()
	out := []struct {
		Event string                 `json:"event"`
		Data  map[string]interface{} `json:"data"`
	}{}
	for _, line := range strings.Split(strings.TrimSuffix(buf.String(), "\n"), "\n") {
		if line == "" {
			continue
		}
		var e struct {
			Event string                 `json:"event"`
			Data  map[string]interface{} `json:"data"`
		}
		if err := json.Unmarshal([]byte(line), &e); err != nil {
			t.Fatalf("a line that is not an event: %v\n%s", err, line)
		}
		out = append(out, e)
	}
	return out
}

func fed(t *testing.T, w *workspace, kind, body string) {
	t.Helper()
	w.frame(frame{Type: kind, raw: json.RawMessage(body)})
}

func TestAnIdIsAnIdWhetherItComesAloneOrWhole(t *testing.T) {
	if got := idOf(json.RawMessage(`"U01"`)); got != "U01" {
		t.Fatalf("an id on its own = %q", got)
	}
	if got := idOf(json.RawMessage(`{"id":"U02","name":"bob"}`)); got != "U02" {
		t.Fatalf("a whole object = %q", got)
	}
	if got := idOf(json.RawMessage(`not json`)); got != "" {
		t.Fatalf("nonsense = %q", got)
	}
	if got := idOf(nil); got != "" {
		t.Fatalf("nothing at all = %q", got)
	}
}

func TestAPresenceChangeIsSaidForEachPerson(t *testing.T) {
	w, buf := aLiveWorkspace()
	fed(t, w, "presence_change", `{"users":["U02","U03"],"presence":"away"}`)

	got := eventsOf(t, buf)
	if len(got) != 2 {
		t.Fatalf("%d events, wanted 2: %+v", len(got), got)
	}
	for i, want := range []string{"U02", "U03"} {
		if got[i].Event != "presence" || got[i].Data["user_id"] != want || got[i].Data["presence"] != "away" {
			t.Fatalf("event %d = %+v", i, got[i])
		}
	}
}

func TestAPresenceChangeForOnePersonCountsAsOne(t *testing.T) {
	w, buf := aLiveWorkspace()
	fed(t, w, "presence_change", `{"user":"U02","presence":"active"}`)

	got := eventsOf(t, buf)
	if len(got) != 1 || got[0].Data["user_id"] != "U02" || got[0].Data["presence"] != "active" {
		t.Fatalf("events = %+v", got)
	}
}

func TestOurOwnPresenceIsSaidUnderOurName(t *testing.T) {
	w, buf := aLiveWorkspace()
	fed(t, w, "manual_presence_change", `{"presence":"away"}`)

	got := eventsOf(t, buf)
	if len(got) != 1 || got[0].Event != "presence" || got[0].Data["user_id"] != "U01" {
		t.Fatalf("events = %+v", got)
	}
}

func TestSnoozeIsSaidAsAnEndTimeOrZero(t *testing.T) {
	w, buf := aLiveWorkspace()
	fed(t, w, "dnd_updated", `{"dnd_status":{"snooze_enabled":true,"snooze_endtime":1700000000}}`)
	fed(t, w, "dnd_updated", `{"dnd_status":{"snooze_enabled":false,"snooze_endtime":1700000000}}`)

	got := eventsOf(t, buf)
	if len(got) != 2 {
		t.Fatalf("%d events, wanted 2", len(got))
	}
	if got[0].Data["until"] != float64(1700000000) {
		t.Fatalf("a snooze that is on = %+v", got[0])
	}
	if got[1].Data["until"] != float64(0) {
		t.Fatalf("a snooze that is off = %+v", got[1])
	}
}

func TestAReadMarkIsSaidWithItsCounts(t *testing.T) {
	w, buf := aLiveWorkspace()
	fed(t, w, "channel_marked", `{"channel":"C01","ts":"1700000000.000100","unread_count_display":3,"mention_count_display":1}`)

	got := eventsOf(t, buf)
	if len(got) != 1 || got[0].Event != "read" {
		t.Fatalf("events = %+v", got)
	}
	if got[0].Data["channel_id"] != "C01" || got[0].Data["last_read"] != "1700000000.000100" {
		t.Fatalf("read = %+v", got[0])
	}
	if got[0].Data["unread"] != float64(3) || got[0].Data["mention"] != float64(1) {
		t.Fatalf("counts = %+v", got[0])
	}
}

func TestLeavingAChannelIsSaidAsGone(t *testing.T) {
	w, buf := aLiveWorkspace()
	fed(t, w, "channel_left", `{"channel":"C01"}`)

	got := eventsOf(t, buf)
	if len(got) != 1 || got[0].Event != "channel_gone" || got[0].Data["channel_id"] != "C01" {
		t.Fatalf("events = %+v", got)
	}
}

func TestAPinIsSaidFromTheItemOrItsMessage(t *testing.T) {
	w, buf := aLiveWorkspace()
	fed(t, w, "pin_added", `{"channel_id":"C01","item":{"type":"message","channel":"C01","message":{"ts":"1700000000.000100"}}}`)

	got := eventsOf(t, buf)
	if len(got) != 1 || got[0].Event != "pinned" {
		t.Fatalf("events = %+v", got)
	}
	if got[0].Data["ts"] != "1700000000.000100" || got[0].Data["on"] != true {
		t.Fatalf("pinned = %+v", got[0])
	}
}

func TestADeletedMessageIsSaidAsDeleted(t *testing.T) {
	w, buf := aLiveWorkspace()
	fed(t, w, "message", `{"type":"message","subtype":"message_deleted","channel":"C01","deleted_ts":"1700000000.000100"}`)

	got := eventsOf(t, buf)
	if len(got) != 1 || got[0].Event != "message_deleted" {
		t.Fatalf("events = %+v", got)
	}
	if got[0].Data["ts"] != "1700000000.000100" || got[0].Data["channel_id"] != "C01" {
		t.Fatalf("deleted = %+v", got[0])
	}
}

func TestWhatMakesTheSidebarStaleIsSaid(t *testing.T) {
	for _, frame := range []struct{ kind, body string }{
		{"emoji_changed", `{"name":"tada"}`},
		{"star_added", `{"item":{}}`},
		{"channel_section_update", `{}`},
		{"pref_change", `{"name":"muted_channels"}`},
		{"pref_change", `{"name":"highlight_words"}`},
	} {
		w, buf := aLiveWorkspace()
		fed(t, w, frame.kind, frame.body)

		got := eventsOf(t, buf)
		if len(got) != 1 || got[0].Event != "stale" {
			t.Errorf("%s said %+v", frame.kind, got)
		}
	}
}

func TestAPreferenceThatIsNotAboutTheSidebarSaysNothing(t *testing.T) {
	w, buf := aLiveWorkspace()
	fed(t, w, "pref_change", `{"name":"something_else"}`)

	if got := eventsOf(t, buf); len(got) != 0 {
		t.Fatalf("events = %+v", got)
	}
}

func TestAFrameNobodyReadsSaysNothing(t *testing.T) {
	w, buf := aLiveWorkspace()
	fed(t, w, "some_future_event", `{"whatever":1}`)
	fed(t, w, "message", `this is not json`)

	if got := eventsOf(t, buf); len(got) != 0 {
		t.Fatalf("events = %+v", got)
	}
}

func TestSayingSomethingWithNoSocketIsOffline(t *testing.T) {
	w := &workspace{}

	err := w.say(obj{"type": "typing", "channel": "C01"})
	if err == nil {
		t.Fatal("a frame was sent with no socket behind it")
	}
	if !said(err, "offline") {
		t.Fatalf("the refusal came back as %v", err)
	}
}
