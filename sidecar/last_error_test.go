//go:build manager

package main

import (
	"fmt"
	"net/http"
	"strings"
	"testing"
	"time"
	"unicode/utf8"
)

// failingSlack answers conversations.history with body and pins.list with
// success, so a test can fail one command and then pass another.
func failingSlack(t *testing.T, history http.HandlerFunc) (*server, *safeBuf) {
	t.Helper()
	srv := muxServer(t, func(mux *http.ServeMux) {
		mux.HandleFunc("/api/conversations.history", history)
		mux.HandleFunc("/api/pins.list", func(w http.ResponseWriter, r *http.Request) {
			writeJSON(w, `{"ok":true,"items":[]}`)
		})
		mux.HandleFunc("/api/reactions.get", func(w http.ResponseWriter, r *http.Request) {
			writeJSON(w, `{"ok":false,"error":"message_not_found"}`)
		})
	})
	return serverWith(t, srv, "U1")
}

func slackSays(code string) http.HandlerFunc {
	return func(w http.ResponseWriter, r *http.Request) {
		writeJSON(w, fmt.Sprintf(`{"ok":false,"error":%q}`, code))
	}
}

const (
	historyCmd   = `{"kind":"cmd","id":1,"cmd":"history","args":{"team_id":"T1","channel_id":"C1"}}`
	pinsCmd      = `{"kind":"cmd","id":2,"cmd":"pins","args":{"team_id":"T1","channel_id":"C1"}}`
	reactionsCmd = `{"kind":"cmd","id":3,"cmd":"reactions","args":{"team_id":"T1","channel_id":"C1","ts":"1.0"}}`
	diagCmd      = `{"kind":"cmd","id":9,"cmd":"diagnostics","args":{"team_id":"T1"}}`
)

// lastErrorAfter runs the commands, then diagnostics, and returns last_error and
// whether the field was there at all.
func lastErrorAfter(t *testing.T, s *server, buf *safeBuf, lines ...string) (map[string]interface{}, bool) {
	t.Helper()
	data, ok := runLines(t, s, buf, append(lines, diagCmd)...)[9]["data"].(map[string]interface{})
	if !ok {
		t.Fatal("diagnostics did not answer")
	}
	raw, present := data["last_error"]
	e, _ := raw.(map[string]interface{})
	return e, present
}

func TestDiagnosticsKeepsTheLastSlackError(t *testing.T) {
	start := time.Now().Unix()
	s, buf := failingSlack(t, slackSays("channel_not_found"))
	e, _ := lastErrorAfter(t, s, buf, historyCmd)
	if e["code"] != "channel_not_found" || e["message"] != "channel_not_found" {
		t.Errorf("last_error = %+v", e)
	}
	if at, _ := e["at"].(float64); int64(at) < start || int64(at) > time.Now().Unix() {
		t.Errorf("at = %v", e["at"])
	}
}

func TestLastErrorSurvivesALaterSuccess(t *testing.T) {
	s, buf := failingSlack(t, slackSays("channel_not_found"))
	if e, _ := lastErrorAfter(t, s, buf, historyCmd, pinsCmd); e["code"] != "channel_not_found" {
		t.Errorf("last_error = %+v", e)
	}
}

func TestLastErrorIsTheNewestOne(t *testing.T) {
	s, buf := failingSlack(t, slackSays("channel_not_found"))
	if e, _ := lastErrorAfter(t, s, buf, historyCmd, reactionsCmd); e["code"] != "message_not_found" {
		t.Errorf("last_error = %+v", e)
	}
}

// Nothing failed, or what failed never reached Slack: the field is not there.
func TestLastErrorIsAbsentWithoutASlackError(t *testing.T) {
	localFailure := `{"kind":"cmd","id":4,"cmd":"upload_cancel","args":{"team_id":"T1","upload_id":"nope"}}`
	for name, cmd := range map[string]string{"success": pinsCmd, "local failure": localFailure} {
		s, buf := failingSlack(t, slackSays("channel_not_found"))
		if e, present := lastErrorAfter(t, s, buf, cmd); present {
			t.Errorf("%s: last_error = %+v", name, e)
		}
	}
}

// Rate limits and dead sessions carry the code the reply carried.
func TestLastErrorUsesTheReplysCode(t *testing.T) {
	limited := func(w http.ResponseWriter, r *http.Request) {
		w.Header().Set("Retry-After", "1") // 0 would wait the default five
		w.WriteHeader(http.StatusTooManyRequests)
	}
	loginPage := func(w http.ResponseWriter, r *http.Request) {
		w.Header().Set("Content-Type", "text/html")
		_, _ = w.Write([]byte("<html>sign in</html>"))
	}
	for want, h := range map[string][]http.HandlerFunc{
		"ratelimited":     {limited},
		"session_expired": {slackSays("invalid_auth"), loginPage},
	} {
		for _, handler := range h {
			s, buf := failingSlack(t, handler)
			if e, _ := lastErrorAfter(t, s, buf, historyCmd); e["code"] != want {
				t.Errorf("last_error = %+v, want code %s", e, want)
			}
		}
	}
}

// Slack's words are passed on, so whatever it echoes back is cleaned first: no
// token, no cookie, no URL, in either field, however the text is cut.
func TestLastErrorHasNoSecretsAndIsBounded(t *testing.T) {
	const token, cookie = "xoxc-111-222-abcdef", "xoxd-AbC%2Bdef%3D"
	for _, text := range []string{
		"bad token " + token + " here",
		"cookie d=" + cookie + "; rejected",
		"see https://files.example.com/upload/v1/secretpath?token=" + token + " now",
		strings.Repeat("é", 190) + " " + token,
		strings.Repeat("é", 400),
		"token=" + strings.ToUpper(token),
	} {
		s, buf := failingSlack(t, slackSays(text))
		e, _ := lastErrorAfter(t, s, buf, historyCmd)
		for _, field := range []string{"code", "message"} {
			got, _ := e[field].(string)
			if got == "" {
				t.Errorf("%q: %s is empty", text, field)
			}
			low := strings.ToLower(got)
			for _, bad := range []string{"xox", "abcdef", "://", "secretpath"} {
				if strings.Contains(low, bad) {
					t.Errorf("%s leaks %q: %q", field, bad, got)
				}
			}
			if n := utf8.RuneCountInString(got); n > 200 || !utf8.ValidString(got) {
				t.Errorf("%s is %d characters, valid %v", field, n, utf8.ValidString(got))
			}
		}
	}
}

// A sign-in that Slack refuses leaves no live session, which is exactly when the
// diagnostics screen is opened. connect_all reports it the same way.
func TestLastErrorIsKeptWhenConnectFails(t *testing.T) {
	for _, cmd := range []string{
		`{"kind":"cmd","id":1,"cmd":"connect","args":{"team_id":"T1"}}`,
		`{"kind":"cmd","id":1,"cmd":"connect_all"}`,
	} {
		// An empty config dir: a test must never load a real sign-in.
		t.Setenv("APPDATA", t.TempDir())
		t.Setenv("XDG_CONFIG_HOME", t.TempDir())
		f := newFakeSlack(t)
		f.expired = true
		if err := saveSession(session{TeamID: "T1", Token: "xoxc-t", Cookie: "d=c", APIBase: f.srv.URL + "/api/"}); err != nil {
			t.Skip("session storage is windows-only:", err)
		}
		buf := newSafeBuf()
		if e, _ := lastErrorAfter(t, newServer(newConn(buf)), buf, cmd); e["code"] != "session_expired" {
			t.Errorf("%s: last_error = %+v", cmd, e)
		}
	}
}
