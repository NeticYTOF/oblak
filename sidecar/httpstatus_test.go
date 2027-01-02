//go:build manager

package main

import (
	"context"
	"errors"
	"net/http"
	"net/http/httptest"
	"testing"
)

// A page that is not Slack's is not a verdict on the session. Each of these used
// to reach the user as "session expired", which is a re-login for a network
// problem.
func TestAnHTTPErrorIsNotADeadSession(t *testing.T) {
	cases := []struct {
		name   string
		status int
		ctype  string
		body   string
	}{
		{"proxy error page", http.StatusBadGateway, "text/html", "<html>bad gateway</html>"},
		{"cloudflare challenge", http.StatusForbidden, "text/html", "<html>checking your browser</html>"},
		{"captive portal", http.StatusFound, "text/html", "<html>log in to wifi</html>"},
		{"server error with json type", http.StatusInternalServerError, "application/json", `{"ok":false}`},
	}
	for _, c := range cases {
		t.Run(c.name, func(t *testing.T) {
			srv := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
				w.Header().Set("Content-Type", c.ctype)
				w.WriteHeader(c.status)
				_, _ = w.Write([]byte(c.body))
			}))
			defer srv.Close()
			a := newAPI(srv.URL+"/api/", "xoxc-t", "d=x")
			err := a.call(context.Background(), "auth.test", nil, nil)
			if err == nil {
				t.Fatal("no error")
			}
			if errors.Is(err, errNotAJSON) || errors.Is(err, errSessionDead) {
				t.Errorf("err = %v, which the ui reads as a dead session", err)
			}
			if got := errorCode(err); got == "session_expired" {
				t.Errorf("code = %q for http %d", got, c.status)
			}
		})
	}
}

// Slack's own dead-session answer is still a dead session.
func TestSlacksOwnDeadSessionStillSaysSo(t *testing.T) {
	srv := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		w.Header().Set("Content-Type", "application/json")
		_, _ = w.Write([]byte(`{"ok":false,"error":"invalid_auth"}`))
	}))
	defer srv.Close()
	a := newAPI(srv.URL+"/api/", "xoxc-t", "d=x")
	err := a.call(context.Background(), "auth.test", nil, nil)
	if !errors.Is(err, errSessionDead) {
		t.Errorf("err = %v, want a dead session", err)
	}
}
