package main

// connect, and the one thing it must never do: take away the session that was working
// because the next one was refused. See docs/audits.md 19.

import (
	"bytes"
	"context"
	"net/http"
	"net/http/httptest"
	"strings"
	"sync"
	"testing"
)

// aSlackThatAnswersPerToken answers by the token it is sent, so one saved session can be
// good and the next refused, which is the whole of what connect is tested for here.
func aSlackThatAnswersPerToken(t *testing.T, answer func(token string) (int, string)) (*httptest.Server, func() []posted) {
	t.Helper()
	var mu sync.Mutex
	var all []posted
	srv := httptest.NewServer(http.HandlerFunc(func(rw http.ResponseWriter, r *http.Request) {
		_ = r.ParseForm()
		method := strings.TrimPrefix(r.URL.Path, "/api/")
		mu.Lock()
		all = append(all, posted{method: method, form: r.PostForm})
		mu.Unlock()
		status, body := answer(r.PostForm.Get("token"))
		rw.Header().Set("Content-Type", "application/json")
		rw.WriteHeader(status)
		_, _ = rw.Write([]byte(body))
	}))
	t.Cleanup(srv.Close)
	return srv, func() []posted {
		mu.Lock()
		defer mu.Unlock()
		return append([]posted(nil), all...)
	}
}

// aSessionThatStillWorks is what Slack answers auth.test for a session that has not died.
func aSessionThatStillWorks(base, team string) string {
	return `{"ok":true,"team_id":"` + team + `","user_id":"U1","user":"aarav","url":"` + base + `"}`
}

// aClientWithTwoSessions is a client whose saved sessions are T1 and T2, both pointed at
// the same stand-in. Its socket stand-in refuses every dial, so no test leaves a loop
// retrying in the background.
func aClientWithTwoSessions(t *testing.T, api *httptest.Server) *client {
	t.Helper()
	sock, _ := aSlackSocket(t, func(int) int { return http.StatusUnauthorized }, nil)
	sockets := wsURL(sock)
	var buf bytes.Buffer
	k := newClient(newConn(&buf))
	k.load = func() []session {
		return []session{
			{TeamID: "T1", TeamName: "acme", Token: "xoxc-one", Cookie: "d=one", APIBase: api.URL + "/", sockets: sockets},
			{TeamID: "T2", TeamName: "other", Token: "xoxc-two", Cookie: "d=two", APIBase: api.URL + "/", sockets: sockets},
		}
	}
	t.Cleanup(k.stop)
	return k
}

// The one the fix is for: a person switches to a team Slack refuses, and the session they
// were using is still open and still answers afterwards.
func TestAConnectSlackRefusesLeavesTheOpenSessionWorking(t *testing.T) {
	var api *httptest.Server
	api, _ = aSlackThatAnswersPerToken(t, func(token string) (int, string) {
		if token == "xoxc-one" {
			return http.StatusOK, aSessionThatStillWorks(api.URL+"/", "T1")
		}
		return http.StatusOK, `{"ok":false,"error":"invalid_auth"}`
	})
	k := aClientWithTwoSessions(t, api)

	if _, err := k.connect("T1"); err != nil {
		t.Fatalf("the first connect: %v", err)
	}
	was := k.current()
	if was == nil {
		t.Fatal("T1 did not open, so there is nothing to keep")
	}

	if _, err := k.connect("T2"); err == nil {
		t.Fatal("a team Slack refuses was connected")
	} else if !said(err, "invalid_auth") {
		t.Errorf("the refusal came back as %v, wanted invalid_auth and not no_session", err)
	}

	if k.current() != was {
		t.Fatal("the refused connect took away the session that was working")
	}
	if was.ctx.Err() != nil {
		t.Error("the working session was shut")
	}
	if _, err := was.api.authTest(context.Background()); err != nil {
		t.Errorf("the working session no longer answers Slack: %v", err)
	}
	k.mu.Lock()
	_, eavesdropping := k.quiet["T1"]
	k.mu.Unlock()
	if eavesdropping {
		t.Error("the refused connect started a second workspace on the team that was open")
	}
}

// A blip is not a refusal, and costs nothing either.
func TestAConnectWithNoVerdictLeavesTheOpenSessionWorking(t *testing.T) {
	var api *httptest.Server
	api, _ = aSlackThatAnswersPerToken(t, func(token string) (int, string) {
		if token == "xoxc-one" {
			return http.StatusOK, aSessionThatStillWorks(api.URL+"/", "T1")
		}
		return http.StatusInternalServerError, `{"ok":false,"error":"internal_error"}`
	})
	k := aClientWithTwoSessions(t, api)

	if _, err := k.connect("T1"); err != nil {
		t.Fatalf("the first connect: %v", err)
	}
	was := k.current()

	if _, err := k.connect("T2"); err == nil {
		t.Fatal("a connect that got no answer from Slack was installed anyway")
	}
	if k.current() != was {
		t.Fatal("a 500 from Slack cost the session that was working")
	}
}

// The guard against the fix over-reaching: opening the app with the network down still
// reaches the socket's retry loop instead of asking the person to try again.
func TestAConnectWithNoVerdictOnAColdStartStillOpens(t *testing.T) {
	api, _ := aSlackThatAnswersPerToken(t, func(token string) (int, string) {
		return http.StatusInternalServerError, `{"ok":false,"error":"internal_error"}`
	})
	sock, _ := aSlackSocket(t, func(int) int { return http.StatusUnauthorized }, nil)
	var buf bytes.Buffer
	k := newClient(newConn(&buf))
	defer k.stop()
	k.load = func() []session {
		return []session{{TeamID: "T9", TeamName: "acme", Token: "xoxc-nine", Cookie: "d=nine",
			APIBase: api.URL + "/", sockets: wsURL(sock)}}
	}

	if _, err := k.connect("T9"); err != nil {
		t.Fatalf("a cold start with no answer from Slack: %v", err)
	}
	if k.current() == nil {
		t.Fatal("nothing is open after a cold start that got no answer")
	}
	if got := k.current().who.TeamID; got != "T9" {
		t.Errorf("the cold start opened %q, wanted T9", got)
	}
}
