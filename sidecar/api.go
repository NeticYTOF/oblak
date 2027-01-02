package main

// The Slack web-session client. One file, because a Slack change should be one
// file. Every assumption about endpoint shapes lives here; the UI never sees one.

import (
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"io"
	"net/http"
	"net/url"
	"strconv"
	"strings"
	"time"
)

const (
	// A response bigger than this is not a page, it is a bug or an attack.
	maxResponseBytes = 8 * 1024 * 1024
	// Page sizes. docs/protocol.md: history default 50, max 200.
	historyDefault = 50
	historyMax     = 200
)

var (
	errRateLimited = errors.New("ratelimited")
	errSessionDead = errors.New("session dead")
	errNotAJSON    = errors.New("slack returned non-json")
)

// api is one workspace session. Not safe to copy; make one per session.
type api struct {
	base   string // e.g. https://slack.com/api/ , ends in /
	token  string // xoxc-…
	cookie string // d=xoxd-…
	hc     *http.Client
}

func newAPI(base, token, cookie string) *api {
	if !strings.HasSuffix(base, "/") {
		base += "/"
	}
	return &api{
		base:   base,
		token:  token,
		cookie: cookie,
		hc: &http.Client{
			Timeout: 30 * time.Second,
		},
	}
}

type apiError struct {
	Code    string
	Message string // what to say when the code alone is not enough
	// Transient says the same call could work in a moment. Slack's error tables list
	// these as the server failing rather than the request. Nothing here retries on it: Slack
	// says part of the operation may already have happened, so a retried write can write
	// twice. It is for the screen, and for a read somebody chooses to repeat.
	Transient bool
}

func (e *apiError) Error() string {
	if e.Message != "" {
		return e.Message
	}
	return e.Code
}

// plain is the sentence a person reads for a code we know. Slack's own code is not a
// sentence, and a raw one on the screen is our failure rather than Slack's. Anything not
// here keeps Slack's word: a wrong sentence is worse than an odd one.
func plain(code string) string {
	switch code {
	case "no_text":
		return "that message is empty"
	case "invalid_name":
		return "that name cannot be used here"
	case "time_in_past":
		return "that time has already passed"
	case "user_not_found":
		return "that person is not in this workspace"
	case "thread_not_found":
		return "that thread is gone"
	case "draft_not_found":
		return "that draft is gone"
	case "channel_not_found":
		return "that channel is not there, or you cannot see it"
	case "message_not_found":
		return "that message is gone"
	case "not_in_channel":
		return "you are not in that channel"
	case "draft_copy_left":
		return "the old draft is still there, so drafts holds two"
	case "picture_too_large", "too_large":
		return "that file is too big to send"
	case "no_cloud_drafts":
		return "this workspace does not keep drafts"
	case "bad_args":
		return "that request was missing something"
	}
	return code
}

type rateLimit struct{ seconds uint64 }

func (e *rateLimit) Error() string { return fmt.Sprintf("ratelimited retry_after=%d", e.seconds) }
func (e *rateLimit) Unwrap() error { return errRateLimited }

// call posts a form to one method and decodes the JSON into out.
//
// The envelope is {ok:true,...} or {ok:false,error:"code"}. A 429 is not an
// error string, it is an HTTP status with Retry-After, and it is reported as
// errRateLimited with the wait in seconds.
func (a *api) call(ctx context.Context, method string, form url.Values, out interface{}) error {
	err := a.once(ctx, method, form, out, false)
	if err == nil || !errors.Is(err, errSessionDead) {
		return err
	}
	// The header was refused. Slack documents the bearer header for the Web API, but an xoxc
	// token from a browser session is the kind clients usually send as a body field, so the
	// same call is tried once more with the token in the body. Loud rather than silent: a
	// client that cannot sign in is worse than a token in a body, and a line in the log is
	// what makes this a decision somebody can find instead of a habit nobody knows about.
	logf("the bearer header was refused (%v); retrying once with the token in the body", err)
	body := url.Values{}
	for k, v := range form {
		body[k] = v
	}
	return a.once(ctx, method, body, out, true)
}

func (a *api) once(ctx context.Context, method string, form url.Values, out interface{}, bodyToken bool) error {
	if form == nil {
		form = url.Values{}
	}
	if bodyToken {
		form.Set("token", a.token)
	}
	req, err := http.NewRequestWithContext(ctx, http.MethodPost, a.base+method, strings.NewReader(form.Encode()))
	if err != nil {
		return err
	}
	req.Header.Set("Content-Type", "application/x-www-form-urlencoded")
	// The token goes in a header, not the body. A proxy that logs request bodies is common,
	// and a header is not in that log; a body field is. Slack's web API takes the bearer
	// header, and the cookie beside it is what makes an xoxc session work.
	if !bodyToken {
		req.Header.Set("Authorization", "Bearer "+a.token)
	}
	req.Header.Set("Cookie", a.cookie)
	req.Header.Set("User-Agent", "Mozilla/5.0 oblak/0.1")

	resp, err := a.hc.Do(req)
	if err != nil {
		return err
	}
	defer resp.Body.Close()

	if resp.StatusCode == http.StatusTooManyRequests {
		wait := resp.Header.Get("Retry-After")
		seconds, err := strconv.ParseUint(wait, 10, 32)
		if err != nil {
			seconds = 30
		}
		return &rateLimit{max(seconds, 1)}
	}
	if resp.StatusCode >= http.StatusInternalServerError {
		// a page that says so is not a page to sign in on
		return fmt.Errorf("slack is having trouble (%d)", resp.StatusCode)
	}

	body, err := io.ReadAll(io.LimitReader(resp.Body, maxResponseBytes+1))
	if err != nil {
		return err
	}
	if len(body) > maxResponseBytes {
		return fmt.Errorf("response over %d bytes", maxResponseBytes)
	}
	if ct := resp.Header.Get("Content-Type"); ct != "" && !strings.Contains(ct, "json") {
		// Slack answers a dead session with a redirect to a login page.
		return errNotAJSON
	}

	var env struct {
		OK    bool   `json:"ok"`
		Error string `json:"error"`
	}
	if err := json.Unmarshal(body, &env); err != nil {
		return errNotAJSON
	}
	if !env.OK {
		switch env.Error {
		case "invalid_auth", "not_authed", "token_revoked", "token_expired", "account_inactive":
			return fmt.Errorf("%w: %s", errSessionDead, env.Error)
		case "ratelimited":
			// documented for every method we use, and it arrives as ok:false in a 200 body
			// as well as behind a 429. the wait is in the same header either way, and without
			// reading it here the client shows an error where it should have waited.
			seconds, err := strconv.ParseUint(resp.Header.Get("Retry-After"), 10, 32)
			if err != nil {
				seconds = 30
			}
			return &rateLimit{max(seconds, 1)}
		case "fatal_error", "internal_error", "service_unavailable", "request_timeout":
			return &apiError{Code: env.Error, Transient: true}
		case "":
			return errors.New("slack said not ok with no error code")
		default:
			return &apiError{Code: env.Error}
		}
	}
	if out != nil {
		if err := json.Unmarshal(body, out); err != nil {
			return err
		}
	}
	return nil
}

// ---- auth.test ----

type authInfo struct {
	TeamID     string `json:"team_id"`
	Team       string `json:"team"`
	UserID     string `json:"user_id"`
	User       string `json:"user"`
	URL        string `json:"url"` // https://hackclub.slack.com/
	TeamDomain string `json:"team_domain"`
}

func (a *api) authTest(ctx context.Context) (authInfo, error) {
	var out authInfo
	err := a.call(ctx, "auth.test", nil, &out)
	return out, err
}

// apiBaseFrom returns the API base a session must use, given auth.test's url.
// Non-grid workspaces answer on slack.com/api; enterprise grids answer on their
// own host. This is the only place that decision is made.
func apiBaseFrom(teamURL string) string {
	u := strings.TrimSuffix(teamURL, "/")
	if u == "" {
		return "https://slack.com/api/"
	}
	return u + "/api/"
}

// ---- client.counts ----

type countItem struct {
	ID           string `json:"id"`
	Latest       string `json:"latest"`
	LastRead     string `json:"last_read"`
	MentionCount int    `json:"mention_count"`
	HasUnreads   bool   `json:"has_unreads"`
	Muted        bool   `json:"is_muted"`
}

type counts struct {
	Channels []countItem `json:"channels"`
	IMs      []countItem `json:"ims"`
	MPIMs    []countItem `json:"mpims"`
	Threads  struct {
		HasUnreads   bool `json:"has_unreads"`
		MentionCount int  `json:"mention_count"`
	} `json:"threads"`
}

func (a *api) clientCounts(ctx context.Context) (counts, error) {
	var out counts
	err := a.call(ctx, "client.counts", nil, &out)
	return out, err
}

// ---- conversations.history ----

type historyPage struct {
	Messages         []slackMessage `json:"messages"`
	HasMore          bool           `json:"has_more"`
	ResponseMetadata struct {
		NextCursor string `json:"next_cursor"`
	} `json:"response_metadata"`
}

// history reads one page. `before` is a ts: what comes back is older than it.
func (a *api) history(ctx context.Context, channel, before string, limit int) (historyPage, error) {
	form := url.Values{"channel": {channel}, "limit": {strconv.Itoa(clampPage(limit))}}
	if before != "" {
		form.Set("latest", before)
		// Slack treats `latest` as inclusive, so paging back returned the boundary message
		// again. `around` passes inclusive=true deliberately for the older half; this is the
		// other case (audits 40.4).
		form.Set("inclusive", "false")
		// Slack treats `latest` as inclusive, so paging back returned the boundary message
		// again. `around` passes inclusive=true deliberately for the older half; this is the
		// other case (audits 40.4).
		form.Set("inclusive", "false")
	}
	var out historyPage
	err := a.call(ctx, "conversations.history", form, &out)
	return out, err
}

func clampPage(limit int) int {
	if limit <= 0 {
		return historyDefault
	}
	return min(limit, historyMax)
}
