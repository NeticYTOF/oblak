package main

// Slack's own error tables, read against what this client does with the codes. Three of them
// changed behaviour here: `ratelimited` arrives in a 200 body as well as behind a 429, a
// `token_expired` token is as dead as an invalid one, and four codes mean the server failed
// rather than the request, which is the difference between trying again and telling somebody.

import (
	"context"
	"errors"
	"net/http"
	"net/http/httptest"
	"testing"
)

func aSlackSaying(status int, retryAfter, body string) *httptest.Server {
	return httptest.NewServer(http.HandlerFunc(func(rw http.ResponseWriter, r *http.Request) {
		if retryAfter != "" {
			rw.Header().Set("Retry-After", retryAfter)
		}
		rw.Header().Set("Content-Type", "application/json")
		rw.WriteHeader(status)
		_, _ = rw.Write([]byte(body))
	}))
}

func TestRateLimitedInATwoHundredBodyIsAWaitAndNotAnError(t *testing.T) {
	srv := aSlackSaying(200, "12", `{"ok":false,"error":"ratelimited"}`)
	defer srv.Close()

	err := newAPI(srv.URL+"/api", "t", "d=c").call(context.Background(), "conversations.history", nil, nil)
	if !errors.Is(err, errRateLimited) {
		t.Fatalf("want a rate limit, got %v", err)
	}
	var limited *rateLimit
	if !errors.As(err, &limited) {
		t.Fatalf("want the wait, got %T", err)
	}
	if limited.seconds != 12 {
		t.Fatalf("wait = %d seconds, wanted the header's 12", limited.seconds)
	}
}

func TestAnExpiredTokenIsADeadSessionLikeAnInvalidOne(t *testing.T) {
	srv := aSlackSaying(200, "", `{"ok":false,"error":"token_expired"}`)
	defer srv.Close()

	err := newAPI(srv.URL+"/api", "t", "d=c").call(context.Background(), "conversations.history", nil, nil)
	if !errors.Is(err, errSessionDead) {
		t.Fatalf("want a dead session, got %v", err)
	}
}

func TestTheServersOwnFailuresAreMarkedTransientAndAChannelsAbsenceIsNot(t *testing.T) {
	for _, code := range []string{"fatal_error", "internal_error", "service_unavailable", "request_timeout"} {
		srv := aSlackSaying(200, "", `{"ok":false,"error":"`+code+`"}`)
		err := newAPI(srv.URL+"/api", "t", "d=c").call(context.Background(), "conversations.history", nil, nil)
		srv.Close()

		var e *apiError
		if !errors.As(err, &e) {
			t.Fatalf("%s: want an apiError, got %v", code, err)
		}
		if !e.Transient || !e.Temporary() {
			t.Fatalf("%s is the server failing, so it is worth another try", code)
		}
		if e.Error() != code {
			t.Fatalf("says %q, wanted the code %q", e.Error(), code)
		}
	}

	srv := aSlackSaying(200, "", `{"ok":false,"error":"channel_not_found"}`)
	defer srv.Close()
	err := newAPI(srv.URL+"/api", "t", "d=c").call(context.Background(), "conversations.history", nil, nil)
	var e *apiError
	if !errors.As(err, &e) {
		t.Fatalf("want an apiError, got %v", err)
	}
	if e.Transient || e.Temporary() {
		t.Fatalf("a missing channel is not going to appear on a second try")
	}
}
