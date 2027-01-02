//go:build manager

package main

import (
	"bufio"
	"encoding/json"
	"strconv"
	"strings"
	"testing"
)

// Activity answers from one counts request plus what this session already knows,
// so the row count does not depend on how much history exists.
func TestActivityListsUnreadsAndFollowedThreads(t *testing.T) {
	f := newFakeSlack(t)
	buf := newSafeBuf()
	m := managerWithUser(f, buf, "U1")

	got, err := m.activity("T1")
	if err != nil {
		t.Fatalf("activity: %v", err)
	}
	rows := got["channels"].([]map[string]interface{})
	if len(rows) != 2 {
		t.Fatalf("rows = %+v", rows)
	}
	// mentions sort first, so the loudest channel is the first row
	if rows[0]["channel_id"] != "C1" || rows[0]["mentions"] != 2 {
		t.Errorf("first row = %+v", rows[0])
	}
	if got["unread_channels"] != 2 || got["mentions"] != 2 || got["stale"] != false {
		t.Errorf("totals = %+v", got)
	}
	if threads := got["threads"].([]map[string]interface{}); len(threads) != 0 {
		t.Errorf("threads before following = %+v", threads)
	}

	if err := m.followThread("T1", "C1", "20.0", true); err != nil {
		t.Fatalf("follow: %v", err)
	}
	got, err = m.activity("T1")
	if err != nil {
		t.Fatalf("activity: %v", err)
	}
	threads := got["threads"].([]map[string]interface{})
	if len(threads) != 1 || threads[0]["channel_id"] != "C1" || threads[0]["root_ts"] != "20.0" {
		t.Fatalf("threads = %+v", threads)
	}
}

// Mark all read walks the unread channels and marks each at its newest message.
// The cap is reported, so a big workspace shows what was left rather than
// pretending it was all done.
func TestMarkAllReadMarksEachUnreadChannel(t *testing.T) {
	f := newFakeSlack(t)
	buf := newSafeBuf()
	m := managerWithUser(f, buf, "U1")

	got, err := m.markAllRead("T1")
	if err != nil {
		t.Fatalf("mark all read: %v", err)
	}
	marked := got["marked"].([]string)
	if len(marked) != 2 {
		t.Fatalf("marked = %+v (skipped %+v failed %+v)", marked, got["skipped"], got["failed"])
	}
	if got["candidates"] != 2 || got["cap"] != 25 {
		t.Errorf("counts = %+v", got)
	}
	// the fake answers history with ts 2.0 first, so that is what was marked
	if f.posted["marked"] != "2.0" {
		t.Errorf("marked at %q", f.posted["marked"])
	}
	if f.historyQ["limit"] != "1" {
		t.Errorf("history limit = %q, want 1", f.historyQ["limit"])
	}

	// and the cache no longer reports them, so a sidebar drawn before the next
	// counts request shows no badge for something already marked
	if left := m.get("T1").cache.unreadChannels(); len(left) != 0 {
		t.Errorf("unreads survived: %+v", left)
	}
}

// The cap is a cap: with more unread channels than it allows, the rest are
// reported as skipped instead of vanishing.
func TestMarkAllReadReportsWhatItSkipped(t *testing.T) {
	f := newFakeSlack(t)
	buf := newSafeBuf()
	m := managerWithUser(f, buf, "U1")

	var parts []string
	for i := 0; i < 30; i++ {
		parts = append(parts, `{"id":"C`+strconv.Itoa(i)+`","has_unreads":true,"last_read":"1.0"}`)
	}
	f.countsBody = `{"ok":true,"channels":[` + strings.Join(parts, ",") + `],"ims":[],"mpims":[]}`

	got, err := m.markAllRead("T1")
	if err != nil {
		t.Fatalf("mark all read: %v", err)
	}
	if len(got["marked"].([]string)) != 25 || len(got["skipped"].([]string)) != 5 {
		t.Fatalf("marked %d skipped %d", len(got["marked"].([]string)), len(got["skipped"].([]string)))
	}
}

func TestUnsnoozeEndsTheWindow(t *testing.T) {
	f := newFakeSlack(t)
	buf := newSafeBuf()
	m := managerWithUser(f, buf, "U1")

	if err := m.unsnooze("T1"); err != nil {
		t.Fatalf("unsnooze: %v", err)
	}
	if f.posted["snooze"] != "ended" {
		t.Errorf("snooze = %q", f.posted["snooze"])
	}
	evs := events(t, buf)
	if len(evs) != 1 || evs[0]["event"] != "session" {
		t.Fatalf("events = %+v", evs)
	}
}

// The three new commands are reachable over the line protocol, which is the only
// way a UI gets at them.
func TestActivityRoutesOverIPC(t *testing.T) {
	f := newFakeSlack(t)
	buf := newSafeBuf()
	c := newConn(buf)
	s := newServer(c)
	s.m.sessions["T1"] = &live{
		rec:   session{TeamID: "T1", Token: "xoxc-t", Cookie: "d=c", UserID: "U1"},
		api:   newAPI(f.srv.URL+"/api", "xoxc-t", "d=c"),
		cache: newCache(),
		pages: newPageCache(),
	}

	lines := []string{
		`{"kind":"cmd","id":1,"cmd":"activity","args":{"team_id":"T1"}}`,
		`{"kind":"cmd","id":2,"cmd":"mark_all_read","args":{"team_id":"T1"}}`,
		`{"kind":"cmd","id":3,"cmd":"unsnooze","args":{"team_id":"T1"}}`,
	}
	if err := serveWith(strings.NewReader(strings.Join(lines, "\n")), s); err != nil {
		t.Fatalf("serve: %v", err)
	}

	replies := map[uint64]map[string]interface{}{}
	sc := bufio.NewScanner(strings.NewReader(buf.String()))
	for sc.Scan() {
		var v map[string]interface{}
		if err := json.Unmarshal(sc.Bytes(), &v); err != nil {
			t.Fatalf("bad line %q", sc.Text())
		}
		if id, ok := v["id"].(float64); ok {
			replies[uint64(id)] = v
		}
	}
	for _, id := range []uint64{1, 2, 3} {
		if ok, _ := replies[id]["ok"].(bool); !ok {
			t.Errorf("command %d failed: %+v", id, replies[id])
		}
	}
	data := replies[1]["data"].(map[string]interface{})
	if data["unread_channels"] != float64(2) {
		t.Errorf("activity = %+v", data)
	}
}

// The unread divider needs the messages after a read cursor, so history takes
// Slack's oldest and latest bounds and passes them through.
func TestHistoryRangePassesBoundsAndSkipsTheCache(t *testing.T) {
	f := newFakeSlack(t)
	buf := newSafeBuf()
	m := managerWithUser(f, buf, "U1")

	if _, err := m.history("T1", "C1", "", 50, "10.0", ""); err != nil {
		t.Fatalf("history: %v", err)
	}
	if f.historyQ["oldest"] != "10.0" {
		t.Errorf("oldest sent = %q", f.historyQ["oldest"])
	}
	// a range page must not be stored as the channel's last page
	if n := m.get("T1").pages.count(); n != 0 {
		t.Errorf("range page was cached (%d entries)", n)
	}

	if _, err := m.history("T1", "C1", "", 50, "", "20.0"); err != nil {
		t.Fatalf("history: %v", err)
	}
	if f.historyQ["latest"] != "20.0" {
		t.Errorf("latest sent = %q", f.historyQ["latest"])
	}

	// the plain last page is still cached, because that is the one worth keeping
	if _, err := m.history("T1", "C1", "", 50, "", ""); err != nil {
		t.Fatalf("history: %v", err)
	}
	if n := m.get("T1").pages.count(); n != 1 {
		t.Errorf("plain page not cached (%d entries)", n)
	}
}

// Diagnostics answers from memory, including for a workspace that was never
// connected, because that is the state a diagnostics screen has to draw.
func TestDiagnosticsReportsStateAndCaps(t *testing.T) {
	f := newFakeSlack(t)
	buf := newSafeBuf()
	m := managerWithUser(f, buf, "U1")

	got, err := m.diagnostics("T1")
	if err != nil {
		t.Fatalf("diagnostics: %v", err)
	}
	if got["sidecar"] != version || got["protocol"] != protocolVersion {
		t.Errorf("versions = %+v", got)
	}
	if got["team_id"] != "T1" || got["user_id"] != "U1" {
		t.Errorf("ids = %+v", got)
	}
	caps := got["caps"].(map[string]interface{})
	if caps["mark_all_read"] != 25 || caps["channels"] != maxCachedChannels {
		t.Errorf("caps = %+v", caps)
	}

	idle, err := m.diagnostics("T404")
	if err != nil {
		t.Fatalf("diagnostics for an unknown workspace: %v", err)
	}
	if idle["state"] != "idle" || idle["connected"] != false {
		t.Errorf("idle = %+v", idle)
	}
	if got["queue_depth"] != 0 {
		t.Errorf("queue_depth on an idle sidecar = %v", got["queue_depth"])
	}
	if errs, ok := got["errors"].([]lastError); !ok || len(errs) != 0 {
		t.Errorf("errors before anything was refused = %v", got["errors"])
	}
}

// 10.16 asks the diagnostics screen for the last 20 errors with codes, and the
// sidecar kept one: three refusals in a session looked like one. The ring is capped
// so a long session cannot grow it, and its front is still the single error the
// screen drew before the ring existed.
func TestDiagnosticsKeepsTheLastTwentyErrors(t *testing.T) {
	f := newFakeSlack(t)
	buf := newSafeBuf()
	m := managerWithUser(f, buf, "U1")

	for i := 0; i < maxKeptErrors+5; i++ {
		m.noteError("T1", &apiError{Code: "code" + strconv.Itoa(i)})
	}
	got, err := m.diagnostics("T1")
	if err != nil {
		t.Fatalf("diagnostics: %v", err)
	}
	errs, ok := got["errors"].([]lastError)
	if !ok {
		t.Fatalf("errors = %T, want the ring", got["errors"])
	}
	if len(errs) != maxKeptErrors {
		t.Fatalf("kept %d errors, want %d", len(errs), maxKeptErrors)
	}
	if errs[0].Code != "code24" || errs[len(errs)-1].Code != "code5" {
		t.Errorf("ring = %s .. %s, want code24 .. code5", errs[0].Code, errs[len(errs)-1].Code)
	}
	if last, ok := m.lastErrorFor("T1"); !ok || last.Code != "code24" {
		t.Errorf("last error = %+v, %v; want the newest", last, ok)
	}
	// The row the screen already drew is the same error, not a second one.
	if got["last_error"].(lastError).Code != errs[0].Code {
		t.Errorf("last_error = %+v, front of the ring = %+v", got["last_error"], errs[0])
	}
}

// The frame queue is the one queue this process has that can grow, so it is what
// 10.16's "event queue depth" reports.
func TestDiagnosticsReportsTheFrameQueueDepth(t *testing.T) {
	f := newFakeSlack(t)
	buf := newSafeBuf()
	m := managerWithUser(f, buf, "U1")

	if d := m.queueDepth(); d != 0 {
		t.Errorf("depth before any frame = %d", d)
	}
	// A queue with no loop draining it, so the count is the queue and not a race
	// with the dispatcher.
	m.frames = make(chan frameJob, frameQueueMax)
	m.frames <- frameJob{teamID: "T1"}
	m.frames <- frameJob{teamID: "T1"}
	got, err := m.diagnostics("T1")
	if err != nil {
		t.Fatalf("diagnostics: %v", err)
	}
	if got["queue_depth"] != 2 {
		t.Errorf("queue_depth = %v, want 2", got["queue_depth"])
	}
}

// The spec names commands slightly differently from the sidecar (before/after,
// kind on search, to_path, prefs_get). The sidecar answers to both, so the UI can
// be written from the spec without a translation table.
func TestSpecCommandNamesAreAccepted(t *testing.T) {
	f := newFakeSlack(t)
	dir := t.TempDir()

	// serveWith closes every session when it returns, so each pass gets its own.
	newSrv := func() (*server, *safeBuf) {
		b := newSafeBuf()
		srv := newServer(newConn(b))
		srv.m.sessions["T1"] = &live{
			rec:   session{TeamID: "T1", Token: "xoxc-t", Cookie: "d=c", UserID: "U1"},
			api:   newAPI(f.srv.URL+"/api", "xoxc-t", "d=c"),
			cache: newCache(),
			pages: newPageCache(),
		}
		return srv, b
	}

	srv, _ := newSrv()
	if err := serveWith(strings.NewReader(`{"kind":"cmd","id":90,"cmd":"history","args":{"team_id":"T1","channel_id":"C1","before":"20.0"}}`), srv); err != nil {
		t.Fatalf("serve before: %v", err)
	}
	if f.historyQ["latest"] != "20.0" {
		t.Errorf("before was not sent as latest: %+v", f.historyQ)
	}

	srv, _ = newSrv()
	if err := serveWith(strings.NewReader(`{"kind":"cmd","id":91,"cmd":"history","args":{"team_id":"T1","channel_id":"C1","after":"10.0"}}`), srv); err != nil {
		t.Fatalf("serve after: %v", err)
	}
	if f.historyQ["oldest"] != "10.0" {
		t.Errorf("after was not sent as oldest: %+v", f.historyQ)
	}

	srv, buf := newSrv()
	toPath := strings.ReplaceAll(dir, `\`, `\\`) + `\\a.txt`
	lines := []string{
		`{"kind":"cmd","id":3,"cmd":"search","args":{"team_id":"T1","query":"deploy","kind":"files"}}`,
		`{"kind":"cmd","id":4,"cmd":"prefs_get","args":{"team_id":"T1"}}`,
		`{"kind":"cmd","id":5,"cmd":"notify_settings_get","args":{"team_id":"T1"}}`,
		`{"kind":"cmd","id":6,"cmd":"channels_page","args":{"team_id":"T1","section_id":"S1"}}`,
		`{"kind":"cmd","id":7,"cmd":"save_file","args":{"team_id":"T1","file_id":"F1","to_path":"` + toPath + `"}}`,
	}
	if err := serveWith(strings.NewReader(strings.Join(lines, "\n")), srv); err != nil {
		t.Fatalf("serve: %v", err)
	}
	replies := map[uint64]map[string]interface{}{}
	sc := bufio.NewScanner(strings.NewReader(buf.String()))
	for sc.Scan() {
		var v map[string]interface{}
		if err := json.Unmarshal(sc.Bytes(), &v); err != nil {
			t.Fatalf("bad line %q", sc.Text())
		}
		if id, ok := v["id"].(float64); ok {
			replies[uint64(id)] = v
		}
	}
	for _, id := range []uint64{3, 4, 5, 6, 7} {
		if ok, _ := replies[id]["ok"].(bool); !ok {
			t.Errorf("command %d failed: %+v", id, replies[id])
		}
	}
	// kind:"files" routed to file search: that answer carries a files block,
	// while a message search answer carries matches
	data, _ := replies[3]["data"].(map[string]interface{})
	if _, ok := data["files"]; !ok {
		t.Errorf("kind:files did not reach file search: %+v", data)
	}
}
