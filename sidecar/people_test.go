//go:build manager

package main

import (
	"encoding/json"
	"fmt"
	"net/http"
	"net/http/httptest"
	"reflect"
	"sync"
	"testing"
)

// peopleSlack answers users.info for any id, and records who was asked about.
// An id in codes gets that Slack error instead.
type peopleSlack struct {
	mu    sync.Mutex
	asked map[string]int
	codes map[string]string
	title string
}

func (p *peopleSlack) total() int {
	p.mu.Lock()
	defer p.mu.Unlock()
	n := 0
	for _, c := range p.asked {
		n += c
	}
	return n
}

func newPeopleSlack(t *testing.T) (*peopleSlack, *httptest.Server) {
	t.Helper()
	p := &peopleSlack{asked: map[string]int{}, codes: map[string]string{}, title: "Design"}
	return p, muxServer(t, func(mux *http.ServeMux) {
		mux.HandleFunc("/api/users.info", func(w http.ResponseWriter, r *http.Request) {
			_ = r.ParseForm()
			id := r.Form.Get("user")
			p.mu.Lock()
			defer p.mu.Unlock()
			p.asked[id]++
			if code := p.codes[id]; code != "" {
				writeJSON(w, fmt.Sprintf(`{"ok":false,"error":%q}`, code))
				return
			}
			writeJSON(w, fmt.Sprintf(`{"ok":true,"user":{"id":%q,"name":"n-%s","real_name":"Real %s","tz_label":"IST",
				"profile":{"title":%q,"email":"%s@example.com"}}}`, id, id, id, p.title, id))
		})
	})
}

func peopleLine(id int, users ...string) string {
	b, _ := json.Marshal(users)
	return fmt.Sprintf(`{"kind":"cmd","id":%d,"cmd":"people","args":{"team_id":"T1","user_ids":%s}}`, id, b)
}

func personLine(id int, user string) string {
	return fmt.Sprintf(`{"kind":"cmd","id":%d,"cmd":"person","args":{"team_id":"T1","user_id":%q}}`, id, user)
}

func peopleRows(t *testing.T, reply map[string]interface{}) []map[string]interface{} {
	t.Helper()
	data, _ := reply["data"].(map[string]interface{})
	raw, ok := data["people"].([]interface{})
	if !ok {
		t.Fatalf("no people in reply %v", reply)
	}
	out := make([]map[string]interface{}, 0, len(raw))
	for _, r := range raw {
		out = append(out, r.(map[string]interface{}))
	}
	return out
}

func rowIDs(rows []map[string]interface{}) []string {
	out := []string{}
	for _, r := range rows {
		id, _ := r["id"].(string)
		out = append(out, id)
	}
	return out
}

func TestPeopleAsksOncePerPersonThenNever(t *testing.T) {
	p, srv := newPeopleSlack(t)
	s, buf := serverWith(t, srv, "U0")
	// U1 twice: a page of messages repeats its senders.
	got := runLines(t, s, buf, peopleLine(1, "U1", "U2", "U1", "U3"), peopleLine(2, "U1", "U2", "U3"))
	for _, id := range []uint64{1, 2} {
		if ids := rowIDs(peopleRows(t, got[id])); !reflect.DeepEqual(ids, []string{"U1", "U2", "U3"}) {
			t.Errorf("reply %d ids = %v", id, ids)
		}
	}
	if n := p.total(); n != 3 {
		t.Errorf("two batches of the same 3 made %d users.info calls, want 3", n)
	}
}

func TestPeopleAsksOnlyForWhoItDoesNotKnow(t *testing.T) {
	p, srv := newPeopleSlack(t)
	s, buf := serverWith(t, srv, "U0")
	runLines(t, s, buf, peopleLine(1, "U1", "U2"), peopleLine(2, "U1", "U2", "U3"))
	if want := map[string]int{"U1": 1, "U2": 1, "U3": 1}; !reflect.DeepEqual(p.asked, want) {
		t.Errorf("asked = %v, want %v", p.asked, want)
	}
}

func TestPeopleAnswersWithTheFieldsOfPerson(t *testing.T) {
	_, srv := newPeopleSlack(t)
	s, buf := serverWith(t, srv, "U0")
	got := runLines(t, s, buf, peopleLine(1, "U1"), personLine(2, "U1"))
	rows := peopleRows(t, got[1])
	if len(rows) != 1 || !reflect.DeepEqual(rows[0], got[2]["data"]) {
		t.Errorf("people = %v\nperson = %v", rows, got[2]["data"])
	}
}

func TestPeopleLeavesOutUnknownIDsAndRemembersThem(t *testing.T) {
	p, srv := newPeopleSlack(t)
	p.codes["B1"] = "user_not_found"
	s, buf := serverWith(t, srv, "U0")
	got := runLines(t, s, buf, peopleLine(1, "U1", "B1"), peopleLine(2, "U1", "B1"))
	for _, id := range []uint64{1, 2} {
		if ids := rowIDs(peopleRows(t, got[id])); !reflect.DeepEqual(ids, []string{"U1"}) {
			t.Errorf("reply %d ids = %v, want only U1", id, ids)
		}
	}
	if p.asked["B1"] != 1 {
		t.Errorf("asked about an unknown id %d times, want 1", p.asked["B1"])
	}
}

// A failure that is not "no such user" must not look like one.
func TestPeopleReportsARealFailure(t *testing.T) {
	for slack, want := range map[string]string{"internal_error": "internal_error", "invalid_auth": "session_expired"} {
		p, srv := newPeopleSlack(t)
		p.codes["U2"] = slack
		s, buf := serverWith(t, srv, "U0")
		got := runLines(t, s, buf, peopleLine(1, "U1", "U2"))
		if code := codeOf(got[1]); code != want {
			t.Errorf("%s: reply = %v, want %s", slack, got[1], want)
		}
	}
}

func TestPeopleRefusesBadArgs(t *testing.T) {
	p, srv := newPeopleSlack(t)
	s, buf := serverWith(t, srv, "U0")
	ids := make([]string, 51)
	for i := range ids {
		ids[i] = fmt.Sprintf("U%d", i)
	}
	got := runLines(t, s, buf, peopleLine(1, ids...), `{"kind":"cmd","id":2,"cmd":"people","args":{"team_id":"T1"}}`)
	if codeOf(got[1]) != "bad_args" || codeOf(got[2]) != "bad_args" {
		t.Errorf("51 ids = %v, no ids = %v, want bad_args", got[1], got[2])
	}
	if n := p.total(); n != 0 {
		t.Errorf("a refused batch made %d requests", n)
	}
}

func TestPeopleTakesFifty(t *testing.T) {
	_, srv := newPeopleSlack(t)
	s, buf := serverWith(t, srv, "U0")
	ids := make([]string, 50)
	for i := range ids {
		ids[i] = fmt.Sprintf("U%d", i)
	}
	got := runLines(t, s, buf, peopleLine(1, ids...))
	if rows := rowIDs(peopleRows(t, got[1])); !reflect.DeepEqual(rows, ids) {
		t.Errorf("ids = %v", rows)
	}
}

// person always asks Slack, so opening a card also corrects the cached row.
func TestPersonRefreshesWhatPeopleServes(t *testing.T) {
	p, srv := newPeopleSlack(t)
	m := managerWithURL(t, srv.URL, "U0")
	if _, err := m.people("T1", []string{"U1"}); err != nil {
		t.Fatal(err)
	}
	p.title = "Boss"
	if _, err := m.person("T1", "U1"); err != nil {
		t.Fatal(err)
	}
	got, err := m.people("T1", []string{"U1"})
	if err != nil {
		t.Fatal(err)
	}
	if rows := got["people"].([]map[string]interface{}); rows[0]["title"] != "Boss" {
		t.Errorf("title = %v, want the refreshed one", rows[0]["title"])
	}
}
