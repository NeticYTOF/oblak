//go:build manager

package main

import (
	"net/http"
	"reflect"
	"sync/atomic"
	"testing"
	"time"
)

// runSidebarMe runs the sidebar command for a workspace signed in as U1 whose
// presence cache holds pres, and returns the reply's me block. It fails if the
// sidebar asks Slack for U1's presence.
func runSidebarMe(t *testing.T, pres map[string]presenceEntry) map[string]interface{} {
	t.Helper()
	var own, others int32
	srv := dmWorkspace(t, 2, func(w http.ResponseWriter, r *http.Request) {
		_ = r.ParseForm()
		if r.Form.Get("user") == "U1" {
			atomic.AddInt32(&own, 1)
		} else {
			atomic.AddInt32(&others, 1)
		}
		writeJSON(w, `{"ok":true,"presence":"away"}`)
	})
	s, buf := serverWith(t, srv, "U1")
	l := s.m.sessions["T1"]
	l.rec.UserName = "nia"
	l.rec.TeamName = "Acme"
	l.pres = pres
	got := runLines(t, s, buf, `{"kind":"cmd","id":1,"cmd":"sidebar","args":{"team_id":"T1"}}`)
	if n := atomic.LoadInt32(&own); n != 0 {
		t.Errorf("asked for our own presence %d times", n)
	}
	if atomic.LoadInt32(&others) == 0 {
		t.Error("the DM rows asked for no presence, so the check above proves nothing")
	}
	data, _ := got[1]["data"].(map[string]interface{})
	me, ok := data["me"].(map[string]interface{})
	if !ok {
		t.Fatalf("no me block in %+v", got[1])
	}
	return me
}

func meBlock(presence string) map[string]interface{} {
	return map[string]interface{}{
		"user_id": "U1", "user_name": "nia", "team_id": "T1", "team_name": "Acme", "presence": presence,
	}
}

func TestSidebarSaysWhoYouAre(t *testing.T) {
	if got, want := runSidebarMe(t, nil), meBlock("unknown"); !reflect.DeepEqual(got, want) {
		t.Errorf("me = %+v, want %+v", got, want)
	}
}

func TestSidebarMeUsesCachedPresence(t *testing.T) {
	got := runSidebarMe(t, map[string]presenceEntry{"U1": {state: "active", at: time.Now()}})
	if want := meBlock("active"); !reflect.DeepEqual(got, want) {
		t.Errorf("me = %+v, want %+v", got, want)
	}
}

// An answer too old for a DM row is too old here as well.
func TestSidebarMeIgnoresStalePresence(t *testing.T) {
	got := runSidebarMe(t, map[string]presenceEntry{"U1": {state: "active", at: time.Now().Add(-time.Hour)}})
	if want := meBlock("unknown"); !reflect.DeepEqual(got, want) {
		t.Errorf("me = %+v, want %+v", got, want)
	}
}
