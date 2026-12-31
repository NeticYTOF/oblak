package main

// The Slack web-session client. One file, because a Slack change should be one
// file. Every assumption about endpoint shapes lives here; the UI never sees one.

import (
	"bytes"
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"io"
	"net"
	"net/http"
	"net/url"
	"os"
	"strconv"
	"strings"
	"syscall"
	"time"
)

const (
	// A response bigger than this is not a page, it is a bug or an attack.
	maxResponseBytes = 8 * 1024 * 1024
	// Page sizes. docs/protocol.md: history default 50, max 200.
	historyDefault = 50
	historyMax     = 200
	// maxSearchPage bounds a page number, not a page. Slack refuses deep pages
	// with its own error; a sentence of ours says the same thing sooner.
	maxSearchPage = 100
)

var (
	errRateLimited  = errors.New("ratelimited")
	errSessionDead  = errors.New("session dead")
	errNotAJSON     = errors.New("slack returned non-json")
	errNotInChannel = errors.New("not_in_channel")
)

// api is one workspace session. Not safe to copy; make one per session.
type api struct {
	base   string // e.g. https://slack.com/api/ , ends in /
	token  string // xoxc-…
	cookie string // d=xoxd-…
	hc     *http.Client
	// notify, when set, hears the wait of a rate limit before it is waited out. This is the only
	// place that knows the number, and 6's state table wants the client to say it (review-log 516).
	notify func(wait int)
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
	Code string
}

func (e *apiError) Error() string { return e.Code }

// call posts a form to one method and decodes the JSON into out.
//
// The envelope is {ok:true,...} or {ok:false,error:"code"}. A 429 is not an
// error string, it is an HTTP status with Retry-After, and it is reported as
// errRateLimited with the wait in seconds.
func (a *api) call(ctx context.Context, method string, form url.Values, out interface{}) error {
	if form == nil {
		form = url.Values{}
	}
	form.Set("token", a.token)
	req, err := http.NewRequestWithContext(ctx, http.MethodPost, a.base+method, strings.NewReader(form.Encode()))
	if err != nil {
		return err
	}
	req.Header.Set("Content-Type", "application/x-www-form-urlencoded")
	req.Header.Set("Cookie", a.cookie)
	req.Header.Set("User-Agent", "Mozilla/5.0 oblak/0.1")

	resp, err := a.hc.Do(req)
	if err != nil {
		return err
	}
	defer resp.Body.Close()

	if resp.StatusCode == http.StatusTooManyRequests {
		wait := resp.Header.Get("Retry-After")
		if wait == "" {
			wait = "30"
		}
		return fmt.Errorf("%w retry_after=%s", errRateLimited, wait)
	}

	// Anything that is not a 2xx and not a 429 is not Slack talking. A proxy's
	// error page, a Cloudflare challenge and a hotel wifi captive portal all used
	// to fall through to the JSON check, become errNotAJSON, and reach the user as
	// "session expired" - which sends them through the cookie dance for a network
	// that came back a minute later. Only a JSON envelope gets to say the session
	// is dead.
	if resp.StatusCode < 200 || resp.StatusCode >= 300 {
		return fmt.Errorf("slack answered http %d", resp.StatusCode)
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
		case "invalid_auth", "not_authed", "token_revoked", "account_inactive":
			return fmt.Errorf("%w: %s", errSessionDead, env.Error)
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

// UnmarshalJSON decodes one unread row field by field. The list around it is already
// lenient, but a row with one odd field was dropped whole, which costs that channel's
// badge - and a badge that is missing reads as "nothing unread here", which is a claim
// about the channel rather than a visible error.
func (c *countItem) UnmarshalJSON(b []byte) error {
	var fields map[string]json.RawMessage
	if err := json.Unmarshal(b, &fields); err != nil {
		return err
	}
	str := func(k string) string {
		var s string
		_ = json.Unmarshal(fields[k], &s)
		return s
	}
	ts := func(k string) string {
		var t tsField
		_ = json.Unmarshal(fields[k], &t)
		return string(t)
	}
	// boolean reports whether the field could be read at all, so the caller can pick
	// a fallback instead of guessing.
	boolean := func(k string) (bool, bool) {
		var v bool
		if err := json.Unmarshal(fields[k], &v); err == nil {
			return v, true
		}
		var n int
		if err := json.Unmarshal(fields[k], &n); err == nil {
			return n != 0, true
		}
		var s string
		if err := json.Unmarshal(fields[k], &s); err == nil {
			switch s {
			case "true", "1":
				return true, true
			case "false", "0", "":
				return false, true
			}
		}
		return false, false
	}
	count := func(k string) int {
		var n int
		if err := json.Unmarshal(fields[k], &n); err == nil {
			return n
		}
		var s string
		if err := json.Unmarshal(fields[k], &s); err == nil {
			if v, err := strconv.Atoi(s); err == nil {
				return v
			}
		}
		return 0
	}

	c.ID = str("id")
	c.Latest = ts("latest")
	c.LastRead = ts("last_read")
	c.MentionCount = count("mention_count")
	unread, ok := boolean("has_unreads")
	if !ok {
		// An unreadable flag is not "no unread": if the row counts mentions, there is
		// something there. A missing badge hides a message; a badge that is one
		// message too eager does not.
		unread = c.MentionCount > 0
	}
	c.HasUnreads = unread
	c.Muted, _ = boolean("is_muted")
	return nil
}

type counts struct {
	// Lenient for the same reason as boot and history: one unread row with a field
	// of an unexpected type used to cost every badge in the workspace.
	Channels lenientList[countItem] `json:"channels"`
	IMs      lenientList[countItem] `json:"ims"`
	MPIMs    lenientList[countItem] `json:"mpims"`
}

func (a *api) clientCounts(ctx context.Context) (counts, error) {
	var out counts
	err := a.call(ctx, "client.counts", nil, &out)
	return out, err
}

// ---- conversations.history ----

type slackMessage struct {
	Type        string   `json:"type"`
	Subtype     string   `json:"subtype"`
	TS          string   `json:"ts"`
	ThreadTS    string   `json:"thread_ts"`
	User        string   `json:"user"`
	BotID       string   `json:"bot_id"`
	Text        string   `json:"text"`
	ReplyCount  int      `json:"reply_count"`
	LatestReply string   `json:"latest_reply"`
	ReplyUsers  []string `json:"reply_users"`
	Edited      *struct {
		TS string `json:"ts"`
	} `json:"edited"`
	Reactions   []slackReaction   `json:"reactions"`
	Attachments []slackAttachment `json:"attachments"`
	Files       []slackFile       `json:"files"`
	// Blocks are a message's rich content: text sections, and the buttons and selects a terminal
	// cannot press. They are kept raw because a block can nest anything, and the only question this
	// sidecar answers about them is how many are interactive (review-log 393).
	Blocks []json.RawMessage `json:"blocks"`
	// PinnedTo is the channels a message is pinned in. Slack puts it on the
	// message itself (slack-go calls it PinnedTo), so a pin mark costs no request.
	PinnedTo []string `json:"pinned_to"`
	// A message from an app carries bot_id and sometimes no user, which is why
	// the UI needs both rather than a guessed user id.
	Username   string `json:"username"`
	BotProfile *struct {
		Name string `json:"name"`
	} `json:"bot_profile"`
}

// UnmarshalJSON decodes one message field by field, so a field of the wrong type
// costs that field and not the message.
//
// The struct tags alone meant the opposite: a numeric `ts`, a `reply_count` sent as a
// string or a `text` that is not a string failed the decode of the whole message, and
// a message that fails to decode is dropped out of the page. On the hottest path in
// the client that is not a parse error, it is a channel with a message missing from
// it. Slack's own docs say `ts` is a string; the point of this is that it stops being
// true without taking the message with it.
func (m *slackMessage) UnmarshalJSON(b []byte) error {
	var fields map[string]json.RawMessage
	if err := json.Unmarshal(b, &fields); err != nil {
		return err
	}
	str := func(k string) string {
		var s string
		_ = json.Unmarshal(fields[k], &s)
		return s
	}
	ts := func(k string) string {
		var t tsField
		_ = json.Unmarshal(fields[k], &t)
		return string(t)
	}
	num := func(k string) int {
		var n int
		if err := json.Unmarshal(fields[k], &n); err == nil {
			return n
		}
		var s string
		if err := json.Unmarshal(fields[k], &s); err == nil {
			if v, err := strconv.Atoi(s); err == nil {
				return v
			}
		}
		return 0
	}

	m.Type = str("type")
	m.Subtype = str("subtype")
	m.TS = ts("ts")
	m.ThreadTS = ts("thread_ts")
	m.User = str("user")
	m.BotID = str("bot_id")
	m.Text = str("text")
	m.ReplyCount = num("reply_count")
	m.LatestReply = ts("latest_reply")
	m.Username = str("username")

	var users []json.RawMessage
	if err := json.Unmarshal(fields["reply_users"], &users); err == nil {
		m.ReplyUsers = make([]string, 0, len(users))
		for _, u := range users {
			var s string
			if err := json.Unmarshal(u, &s); err == nil {
				m.ReplyUsers = append(m.ReplyUsers, s)
			}
		}
	}
	if raw, ok := fields["edited"]; ok && len(raw) > 0 && string(raw) != "null" {
		var e map[string]json.RawMessage
		if err := json.Unmarshal(raw, &e); err == nil {
			var t tsField
			_ = json.Unmarshal(e["ts"], &t)
			m.Edited = &struct {
				TS string `json:"ts"`
			}{TS: string(t)}
		}
	}
	decodeList(fields["reactions"], &m.Reactions)
	decodeList(fields["attachments"], &m.Attachments)
	decodeList(fields["files"], &m.Files)
	decodeList(fields["blocks"], &m.Blocks)
	var pinned []json.RawMessage
	if err := json.Unmarshal(fields["pinned_to"], &pinned); err == nil {
		m.PinnedTo = make([]string, 0, len(pinned))
		for _, p := range pinned {
			if s := rawString(p); s != "" {
				m.PinnedTo = append(m.PinnedTo, s)
			}
		}
	}

	if raw, ok := fields["bot_profile"]; ok && len(raw) > 0 && string(raw) != "null" {
		var bp map[string]json.RawMessage
		if err := json.Unmarshal(raw, &bp); err == nil {
			var name string
			_ = json.Unmarshal(bp["name"], &name)
			m.BotProfile = &struct {
				Name string `json:"name"`
			}{Name: name}
		}
	}
	return nil
}

// decodeList fills out with the elements of raw that decode, one at a time.
func decodeList[T any](raw json.RawMessage, out *[]T) {
	if len(raw) == 0 {
		return
	}
	var raws []json.RawMessage
	if err := json.Unmarshal(raw, &raws); err != nil {
		return
	}
	list := make([]T, 0, len(raws))
	for _, r := range raws {
		var v T
		if err := json.Unmarshal(r, &v); err == nil {
			list = append(list, v)
		}
	}
	*out = list
}

// rawString returns the string in raw, or "" when raw is not a string.
func rawString(raw json.RawMessage) string {
	var s string
	_ = json.Unmarshal(raw, &s)
	return s
}

// rawInt64 reads a whole number that may arrive as a number, a float or a numeric
// string. Slack documents size and count as integers; the point of accepting the
// other two is that a payload which disagrees costs that one value and not the file,
// the reaction or the message it arrived in.
func rawInt64(raw json.RawMessage) (int64, bool) {
	var i int64
	if err := json.Unmarshal(raw, &i); err == nil {
		return i, true
	}
	var f float64
	if err := json.Unmarshal(raw, &f); err == nil {
		return int64(f), true
	}
	var s string
	if err := json.Unmarshal(raw, &s); err == nil {
		s = strings.TrimSpace(s)
		if v, err := strconv.ParseInt(s, 10, 64); err == nil {
			return v, true
		}
		if f, err := strconv.ParseFloat(s, 64); err == nil {
			return int64(f), true
		}
	}
	return 0, false
}

// slackReaction is a reaction as it arrives inside a message: name, count and
// who, which is enough to draw the row without a reactions.get call.
type slackReaction struct {
	Name  string   `json:"name"`
	Count int      `json:"count"`
	Users []string `json:"users"`
}

// UnmarshalJSON decodes a reaction field by field, so a count sent as a string or a
// users list with one bad entry costs only that value. A reaction that fails to
// decode is dropped out of the message, and a message that loses its reactions looks
// like nobody reacted to it.
func (r *slackReaction) UnmarshalJSON(b []byte) error {
	var fields map[string]json.RawMessage
	if err := json.Unmarshal(b, &fields); err != nil {
		return err
	}
	r.Name = rawString(fields["name"])
	if n, ok := rawInt64(fields["count"]); ok {
		r.Count = int(n)
	}
	var users []json.RawMessage
	if err := json.Unmarshal(fields["users"], &users); err == nil {
		r.Users = make([]string, 0, len(users))
		for _, u := range users {
			var s string
			if err := json.Unmarshal(u, &s); err == nil {
				r.Users = append(r.Users, s)
			}
		}
	}
	return nil
}

// slackAttachment is a link preview or a bot's card. Only the fields a terminal
// can draw are kept: the title, its link, the body text, the small image and
// where it came from. The rest of Slack's attachment schema (fields, actions,
// colours, blocks inside attachments) is not passed through, because drawing it
// would be a second renderer.
type slackAttachment struct {
	Fallback    string `json:"fallback"`
	Title       string `json:"title"`
	TitleLink   string `json:"title_link"`
	Text        string `json:"text"`
	FromURL     string `json:"from_url"`
	ServiceName string `json:"service_name"`
	ImageURL    string `json:"image_url"`
	ThumbURL    string `json:"thumb_url"`
}

// UnmarshalJSON decodes an attachment field by field. Slack's attachment schema is
// wide and partly free-form, and one field of the wrong type - a title_link that is
// not a string, a text that is an object - used to fail the whole attachment, which
// on screen is a message with a card that is simply not there.
func (a *slackAttachment) UnmarshalJSON(b []byte) error {
	var fields map[string]json.RawMessage
	if err := json.Unmarshal(b, &fields); err != nil {
		return err
	}
	a.Fallback = rawString(fields["fallback"])
	a.Title = rawString(fields["title"])
	a.TitleLink = rawString(fields["title_link"])
	a.Text = rawString(fields["text"])
	a.FromURL = rawString(fields["from_url"])
	a.ServiceName = rawString(fields["service_name"])
	a.ImageURL = rawString(fields["image_url"])
	a.ThumbURL = rawString(fields["thumb_url"])
	return nil
}

// slackFile is the subset of a file the message list draws: what it is called,
// what it is, how big, and where the thumbnail is.
type slackFile struct {
	ID       string `json:"id"`
	Name     string `json:"name"`
	Title    string `json:"title"`
	Mimetype string `json:"mimetype"`
	Size     int64  `json:"size"`
	// A picture's pixel size, which is what 10.7's card prints beside the weight. Slack sends
	// it as a number or as a string, and either is a size.
	Width   int    `json:"original_w"`
	Height  int    `json:"original_h"`
	Mode    string `json:"mode"`
	Thumb   string `json:"thumb_360"`
	Thumb64 string `json:"thumb_64"`
	URL     string `json:"url_private"`
}

// UnmarshalJSON decodes a file field by field, so a size sent as a string or a thumb
// that is not a string costs that value and not the file. A file dropped from a
// message whose whole content is that file draws as an empty message.
func (f *slackFile) UnmarshalJSON(b []byte) error {
	var fields map[string]json.RawMessage
	if err := json.Unmarshal(b, &fields); err != nil {
		return err
	}
	f.ID = rawString(fields["id"])
	f.Name = rawString(fields["name"])
	f.Title = rawString(fields["title"])
	f.Mimetype = rawString(fields["mimetype"])
	f.Mode = rawString(fields["mode"])
	f.Thumb = rawString(fields["thumb_360"])
	f.Thumb64 = rawString(fields["thumb_64"])
	f.URL = rawString(fields["url_private"])
	if n, ok := rawInt64(fields["size"]); ok {
		f.Size = n
	}
	if n, ok := rawInt64(fields["original_w"]); ok {
		f.Width = int(n)
	}
	if n, ok := rawInt64(fields["original_h"]); ok {
		f.Height = int(n)
	}
	return nil
}

// lenientList decodes one element at a time, so a single bad element costs itself
// and not the whole list. One odd row - a `reply_count` sent as a string, an
// `edited` that is not an object - used to fail the decode of an entire page, which
// from the outside is not a parse error: it is a channel that comes back empty with
// nothing to explain it, on the hottest path in the client.
type lenientList[T any] []T

func (l *lenientList[T]) UnmarshalJSON(b []byte) error {
	var raws []json.RawMessage
	if err := json.Unmarshal(b, &raws); err != nil {
		return err
	}
	out := make([]T, 0, len(raws))
	for _, r := range raws {
		var v T
		if err := json.Unmarshal(r, &v); err != nil {
			continue
		}
		out = append(out, v)
	}
	*l = out
	return nil
}

type historyPage struct {
	Messages         lenientList[slackMessage] `json:"messages"`
	HasMore          bool                      `json:"has_more"`
	ResponseMetadata struct {
		NextCursor string `json:"next_cursor"`
	} `json:"response_metadata"`
}

// history returns one page of a channel. oldest and latest are Slack ts bounds,
// both optional: oldest is how the UI loads the messages after a read cursor,
// latest is how it pages backwards from a point without a cursor.
func (a *api) history(ctx context.Context, channel, cursor string, limit int, oldest, latest string) (historyPage, error) {
	if limit <= 0 {
		limit = historyDefault
	}
	if limit > historyMax {
		limit = historyMax
	}
	form := url.Values{}
	form.Set("channel", channel)
	form.Set("limit", strconv.Itoa(limit))
	if cursor != "" {
		form.Set("cursor", cursor)
	}
	if oldest != "" {
		form.Set("oldest", oldest)
	}
	if latest != "" {
		form.Set("latest", latest)
	}
	var out historyPage
	err := a.callRetrying(ctx, "conversations.history", form, &out)
	if err == nil && len(out.Messages) > limit {
		// Slack honours limit, but the bound is ours to keep: a response that
		// ignores it must not decide how much this process holds. Newest first,
		// so the excess is the tail.
		out.Messages = out.Messages[:limit]
	}
	return out, err
}

// callRetrying waits out one rate limit and tries again. Only reads use it: a
// write retried blindly is how a message gets posted twice.
func (a *api) callRetrying(ctx context.Context, method string, form url.Values, out interface{}) error {
	err := a.call(ctx, method, form, out)
	if err == nil || !errors.Is(err, errRateLimited) {
		return err
	}
	wait := retryAfterSeconds(err)
	if wait > 30 {
		wait = 30
	}
	if a.notify != nil {
		a.notify(wait)
	}
	select {
	case <-ctx.Done():
		return ctx.Err()
	case <-time.After(time.Duration(wait) * time.Second):
	}
	return a.call(ctx, method, form, out)
}

// offlineState is the session state for a failure that is the network's rather than Slack's.
// 6's offline row says a person reading "no network" needs it to mean their side, and a Slack
// outage is not their side, so anything that is not one of these stays "reconnecting"
// (review-log 519).
func offlineState(err error) string {
	if isNetworkFailure(err) {
		return "offline"
	}
	return "reconnecting"
}

// isNetworkFailure is true for the failures a person can act on: a name that did not resolve, a
// dial that was refused or timed out, a socket that dropped. It reads the error's type and never
// its text, because a Slack answer is never one of these.
func isNetworkFailure(err error) bool {
	if err == nil {
		return false
	}
	var dns *net.DNSError
	if errors.As(err, &dns) {
		return true
	}
	var op *net.OpError
	if errors.As(err, &op) {
		return true
	}
	if errors.Is(err, context.DeadlineExceeded) || errors.Is(err, os.ErrDeadlineExceeded) {
		return true
	}
	for _, e := range []error{syscall.ECONNREFUSED, syscall.ECONNRESET, syscall.EHOSTUNREACH, syscall.ENETUNREACH} {
		if errors.Is(err, e) {
			return true
		}
	}
	return false
}

// retryAfterSeconds reads the wait out of a rate-limit error.
func retryAfterSeconds(err error) int {
	msg := err.Error()
	i := strings.LastIndex(msg, "retry_after=")
	if i < 0 {
		return 5
	}
	n := 0
	digits := false
	for _, c := range msg[i+len("retry_after="):] {
		if c < '0' || c > '9' {
			break
		}
		digits = true
		n = n*10 + int(c-'0')
	}
	if !digits {
		// No header at all: a guess is better than retrying at once.
		return 5
	}
	// An explicit zero means Slack is ready now, and waiting five seconds for
	// that is five seconds the UI spends looking stuck.
	return n
}

// ---- client.userBoot ----

type bootChannel struct {
	ID         string `json:"id"`
	Name       string `json:"name"`
	IsChannel  bool   `json:"is_channel"`
	IsGroup    bool   `json:"is_group"`
	IsPrivate  bool   `json:"is_private"`
	IsIM       bool   `json:"is_im"`
	IsMpIM     bool   `json:"is_mpim"`
	User       string `json:"user"`
	IsArchived bool   `json:"is_archived"`
	IsMember   bool   `json:"is_member"`
	// Members is read for group DMs only, and only when boot includes it.
	Members []string `json:"members"`
}

// UnmarshalJSON decodes one conversation field by field. The list around it is
// lenient, so one odd conversation no longer cost the whole boot, but that
// conversation was dropped - and the sidebar is the first screen the client draws, so
// a missing channel reads as a workspace that does not have it.
func (b *bootChannel) UnmarshalJSON(raw []byte) error {
	var fields map[string]json.RawMessage
	if err := json.Unmarshal(raw, &fields); err != nil {
		return err
	}
	str := func(k string) string {
		var s string
		_ = json.Unmarshal(fields[k], &s)
		return s
	}
	boolean := func(k string) bool {
		var v bool
		if err := json.Unmarshal(fields[k], &v); err == nil {
			return v
		}
		var n int
		if err := json.Unmarshal(fields[k], &n); err == nil {
			return n != 0
		}
		var s string
		if err := json.Unmarshal(fields[k], &s); err == nil {
			return s == "true" || s == "1"
		}
		return false
	}

	b.ID = str("id")
	b.Name = str("name")
	b.IsChannel = boolean("is_channel")
	b.IsGroup = boolean("is_group")
	b.IsPrivate = boolean("is_private")
	b.IsIM = boolean("is_im")
	b.IsMpIM = boolean("is_mpim")
	b.User = str("user")
	b.IsArchived = boolean("is_archived")
	b.IsMember = boolean("is_member")
	var members []json.RawMessage
	if err := json.Unmarshal(fields["members"], &members); err == nil {
		b.Members = make([]string, 0, len(members))
		for _, m := range members {
			var s string
			if err := json.Unmarshal(m, &s); err == nil {
				b.Members = append(b.Members, s)
			}
		}
	}
	return nil
}

type boot struct {
	// Lenient: one conversation with a field of an unexpected type used to fail the
	// whole boot payload, which is the first screen the client draws coming back
	// empty. One odd channel costs that channel.
	Channels lenientList[bootChannel] `json:"channels"`
	IMs      lenientList[bootChannel] `json:"ims"`
}

func (a *api) clientUserBoot(ctx context.Context) (boot, error) {
	var out boot
	err := a.call(ctx, "client.userBoot", nil, &out)
	return out, err
}

// ---- users.channelSections.list ----

type channelSection struct {
	ID   string `json:"channel_section_id"`
	Name string `json:"name"`
	Type string `json:"type"`
	Page struct {
		ChannelIDs []string `json:"channel_ids"`
	} `json:"channel_ids_page"`
}

// UnmarshalJSON decodes a section field by field. A section is a heading in the
// sidebar and Slack sends all of them in one list: one section with an odd field used
// to fail the decode of the whole list, which is a sidebar with no headings at all -
// the channels are then drawn under the fallback heading, in the wrong groups.
func (s *channelSection) UnmarshalJSON(b []byte) error {
	var fields map[string]json.RawMessage
	if err := json.Unmarshal(b, &fields); err != nil {
		return err
	}
	s.ID = rawString(fields["channel_section_id"])
	s.Name = rawString(fields["name"])
	s.Type = rawString(fields["type"])
	var page map[string]json.RawMessage
	if err := json.Unmarshal(fields["channel_ids_page"], &page); err == nil {
		var ids []json.RawMessage
		if err := json.Unmarshal(page["channel_ids"], &ids); err == nil {
			s.Page.ChannelIDs = make([]string, 0, len(ids))
			for _, id := range ids {
				var v string
				if err := json.Unmarshal(id, &v); err == nil {
					s.Page.ChannelIDs = append(s.Page.ChannelIDs, v)
				}
			}
		}
	}
	return nil
}

type sectionsReply struct {
	Sections lenientList[channelSection] `json:"channel_sections"`
}

func (a *api) channelSections(ctx context.Context) (sectionsReply, error) {
	var out sectionsReply
	err := a.call(ctx, "users.channelSections.list", url.Values{"types": {"standard,direct_messages,stars,slack_connect"}}, &out)
	return out, err
}

// ---- chat.postMessage ----

type postReply struct {
	Channel string `json:"channel"`
	TS      string `json:"ts"`
}

// postMessage sends text. client_msg_id is ours and is what makes a retry safe:
// Slack deduplicates on it.
func (a *api) postMessage(ctx context.Context, channel, text, threadTS, clientMsgID string, broadcast bool) (postReply, error) {
	form := url.Values{}
	form.Set("channel", channel)
	form.Set("text", text)
	form.Set("client_msg_id", clientMsgID)
	if threadTS != "" {
		form.Set("thread_ts", threadTS)
	}
	if broadcast && threadTS != "" {
		// Only meaningful as a reply: Slack ignores it on a top-level message.
		form.Set("reply_broadcast", "true")
	}
	var out postReply
	err := a.call(ctx, "chat.postMessage", form, &out)
	return out, err
}

// ---- conversations.replies ----

func (a *api) replies(ctx context.Context, channel, ts, cursor string, limit int) (historyPage, error) {
	if limit <= 0 {
		limit = historyDefault
	}
	if limit > historyMax {
		limit = historyMax
	}
	form := url.Values{}
	form.Set("channel", channel)
	form.Set("ts", ts)
	form.Set("limit", strconv.Itoa(limit))
	if cursor != "" {
		form.Set("cursor", cursor)
	}
	var out historyPage
	err := a.callRetrying(ctx, "conversations.replies", form, &out)
	if err == nil && len(out.Messages) > limit {
		// Same bound as history: a thread page that ignores limit must not decide
		// how much this process holds.
		out.Messages = out.Messages[:limit]
	}
	return out, err
}

// ---- reactions ----

func (a *api) addReaction(ctx context.Context, channel, ts, name string) error {
	form := url.Values{}
	form.Set("channel", channel)
	form.Set("timestamp", ts)
	form.Set("name", name)
	return a.call(ctx, "reactions.add", form, nil)
}

func (a *api) removeReaction(ctx context.Context, channel, ts, name string) error {
	form := url.Values{}
	form.Set("channel", channel)
	form.Set("timestamp", ts)
	form.Set("name", name)
	return a.call(ctx, "reactions.remove", form, nil)
}

// ---- chat.update / chat.delete ----

func (a *api) updateMessage(ctx context.Context, channel, ts, text string) (postReply, error) {
	form := url.Values{}
	form.Set("channel", channel)
	form.Set("ts", ts)
	form.Set("text", text)
	var out postReply
	err := a.call(ctx, "chat.update", form, &out)
	return out, err
}

func (a *api) deleteMessage(ctx context.Context, channel, ts string) error {
	form := url.Values{}
	form.Set("channel", channel)
	form.Set("ts", ts)
	return a.call(ctx, "chat.delete", form, nil)
}

// ---- conversations.mark ----

func (a *api) markRead(ctx context.Context, channel, ts string) error {
	form := url.Values{}
	form.Set("channel", channel)
	if ts != "" {
		form.Set("ts", ts)
	}
	return a.call(ctx, "conversations.mark", form, nil)
}

// ---- users.info ----

type userInfo struct {
	ID       string `json:"id"`
	Name     string `json:"name"`
	RealName string `json:"real_name"`
	Title    string `json:"title"`
	IsBot    bool   `json:"is_bot"`
	Deleted  bool   `json:"deleted"`
	TZ       string `json:"tz"`
	TZLabel  string `json:"tz_label"`
	Profile  struct {
		DisplayName string `json:"display_name"`
		Email       string `json:"email"`
		Title       string `json:"title"`
		StatusEmoji string `json:"status_emoji"`
		StatusText  string `json:"status_text"`
		Image72     string `json:"image_72"`
	} `json:"profile"`
}

// rawBool reads a flag that may arrive as a bool, a number or "true"/"1". Slack sends
// is_bot and deleted as booleans; the point of the other two is that a payload which
// disagrees costs that flag and not the person it describes.
func rawBool(raw json.RawMessage) bool {
	var v bool
	if err := json.Unmarshal(raw, &v); err == nil {
		return v
	}
	var n float64
	if err := json.Unmarshal(raw, &n); err == nil {
		return n != 0
	}
	var s string
	if err := json.Unmarshal(raw, &s); err == nil {
		return s == "true" || s == "1"
	}
	return false
}

// UnmarshalJSON decodes a user field by field. A profile card is one request and one
// card: a `deleted` sent as a number or a `profile` that is not an object used to fail
// the whole user, which is a name that does not resolve and a DM header with nothing
// in it.
func (u *userInfo) UnmarshalJSON(b []byte) error {
	var fields map[string]json.RawMessage
	if err := json.Unmarshal(b, &fields); err != nil {
		return err
	}
	u.ID = rawString(fields["id"])
	u.Name = rawString(fields["name"])
	u.RealName = rawString(fields["real_name"])
	u.Title = rawString(fields["title"])
	u.TZ = rawString(fields["tz"])
	u.TZLabel = rawString(fields["tz_label"])
	u.IsBot = rawBool(fields["is_bot"])
	u.Deleted = rawBool(fields["deleted"])
	var p map[string]json.RawMessage
	if err := json.Unmarshal(fields["profile"], &p); err == nil {
		u.Profile.DisplayName = rawString(p["display_name"])
		u.Profile.Email = rawString(p["email"])
		u.Profile.Title = rawString(p["title"])
		u.Profile.StatusEmoji = rawString(p["status_emoji"])
		u.Profile.StatusText = rawString(p["status_text"])
		u.Profile.Image72 = rawString(p["image_72"])
	}
	return nil
}

func (a *api) userInfo(ctx context.Context, userID string) (userInfo, error) {
	form := url.Values{}
	form.Set("user", userID)
	var out struct {
		User userInfo `json:"user"`
	}
	// A read like any other: wait out one 429 rather than failing a profile card.
	err := a.callRetrying(ctx, "users.info", form, &out)
	return out.User, err
}

// ---- search.messages ----

type searchMatch struct {
	ChannelID   string `json:"channel_id"`
	ChannelName string `json:"channel_name"`
	TS          string `json:"ts"`
	User        string `json:"user"`
	Username    string `json:"username"`
	Text        string `json:"text"`
	Permalink   string `json:"permalink"`
	ThreadTS    string `json:"thread_ts"`
}

// thread is the root of the thread this match replies to, empty for a top-level
// message. A match without the field still says so in its permalink. A root
// names itself as its thread, and is not a reply.
func (s searchMatch) thread() string {
	ts := s.ThreadTS
	if ts == "" {
		if u, err := url.Parse(s.Permalink); err == nil {
			ts = u.Query().Get("thread_ts")
		}
	}
	if ts == s.TS {
		return ""
	}
	return ts
}

// searchSort keeps to the two orders Slack's search has. Anything else is score,
// Slack's default, rather than a value it would refuse or ignore.
func searchSort(s string) string {
	if s == "timestamp" {
		return s
	}
	return "score"
}

func (a *api) searchMessages(ctx context.Context, query string, count, page int, sortBy string) ([]searchMatch, int, error) {
	if count <= 0 {
		count = 20
	}
	if count > 100 {
		count = 100
	}
	if page <= 0 {
		page = 1
	}
	if page > maxSearchPage {
		return nil, 0, fmt.Errorf("search page is capped at %d", maxSearchPage)
	}
	form := url.Values{}
	form.Set("query", query)
	form.Set("count", strconv.Itoa(count))
	form.Set("page", strconv.Itoa(page))
	form.Set("sort", searchSort(sortBy))
	var out struct {
		Messages struct {
			Matches lenientList[searchMatch] `json:"matches"`
			Total   int                      `json:"total"`
		} `json:"messages"`
	}
	err := a.call(ctx, "search.messages", form, &out)
	matches := out.Messages.Matches
	// Slack honours count, but the bound is ours to keep, the same way history
	// keeps its own: a response that ignores it must not decide how much this
	// process holds or how much one reply carries.
	if len(matches) > count {
		matches = matches[:count]
	}
	return matches, out.Messages.Total, err
}

// ---- files ----

// tooLarge is a file past the byte limit the sidecar will move, in either direction. It is a type of
// its own so the UI can say `too big` plainly instead of `failed` with a sentence about a number,
// and so no internal token ends up in a message a person reads (review-log 380).
type tooLarge struct{ msg string }

func (e tooLarge) Error() string { return e.msg }

type uploadTicket struct {
	UploadURL string `json:"upload_url"`
	FileID    string `json:"file_id"`
}

func (a *api) uploadTicket(ctx context.Context, name string, size int64) (uploadTicket, error) {
	form := url.Values{}
	form.Set("filename", name)
	form.Set("length", strconv.FormatInt(size, 10))
	var out uploadTicket
	err := a.call(ctx, "files.getUploadURLExternal", form, &out)
	return out, err
}

// putBytes posts the file body to the URL Slack handed back. That URL is not an
// API method and takes no token: it is a one-shot destination.
// putStream posts the file body to the URL Slack handed back, reporting how much
// has gone out. The body is read in chunks rather than held whole: an upload is
// the one place where "the file fits in memory" stops being a safe assumption,
// and progress is the only honest thing a terminal can draw for a slow network.
func (a *api) putStream(ctx context.Context, target string, r io.Reader, size int64, progress func(sent, total int64)) error {
	req, err := http.NewRequestWithContext(ctx, http.MethodPost, target, io.NopCloser(&countingReader{r: r, size: size, onRead: progress}))
	if err != nil {
		return err
	}
	req.Header.Set("Content-Type", "application/octet-stream")
	req.ContentLength = size
	resp, err := a.hc.Do(req)
	if err != nil {
		return err
	}
	defer resp.Body.Close()
	if resp.StatusCode/100 != 2 {
		head, _ := io.ReadAll(io.LimitReader(resp.Body, 512))
		// The body of a failed upload is usually a short plain-text reason, not a
		// Slack error envelope, so it is carried as the code.
		msg := strings.TrimSpace(string(head))
		if msg == "" {
			msg = "upload_failed"
		}
		if len(msg) > 120 {
			msg = msg[:120]
		}
		// The body goes in the message, not in the code. `error.code` is an
		// identifier the UI switches on - a sentence there, or a proxy's html,
		// is not a code - and the body is exactly the sort of thing that arrives
		// from something that is not Slack.
		return fmt.Errorf("upload failed: %s", msg)
	}
	return nil
}

// countingReader reports progress as the request body is drained, so progress
// follows the bytes actually sent and not a timer guessing at them.
type countingReader struct {
	r      io.Reader
	size   int64
	sent   int64
	onRead func(sent, total int64)
}

func (c *countingReader) Read(p []byte) (int, error) {
	n, err := c.r.Read(p)
	if n > 0 {
		c.sent += int64(n)
		if c.onRead != nil {
			c.onRead(c.sent, c.size)
		}
	}
	return n, err
}

func (a *api) putBytes(ctx context.Context, target string, body []byte) error {
	req, err := http.NewRequestWithContext(ctx, http.MethodPost, target, bytes.NewReader(body))
	if err != nil {
		return err
	}
	req.Header.Set("Content-Type", "application/octet-stream")
	resp, err := a.hc.Do(req)
	if err != nil {
		return err
	}
	defer resp.Body.Close()
	if resp.StatusCode >= 300 {
		return fmt.Errorf("upload failed with status %d", resp.StatusCode)
	}
	return nil
}

func (a *api) completeUpload(ctx context.Context, fileIDs []string, channel, text, threadTS string) error {
	form := url.Values{}
	list := make([]map[string]string, 0, len(fileIDs))
	for _, id := range fileIDs {
		list = append(list, map[string]string{"id": id})
	}
	files, _ := json.Marshal(list)
	form.Set("files", string(files))
	if channel != "" {
		form.Set("channel_id", channel)
	}
	if text != "" {
		form.Set("initial_comment", text)
	}
	if threadTS != "" {
		form.Set("thread_ts", threadTS)
	}
	return a.call(ctx, "files.completeUploadExternal", form, nil)
}

type fileInfo struct {
	ID         string `json:"id"`
	Name       string `json:"name"`
	Mimetype   string `json:"mimetype"`
	Size       int64  `json:"size"`
	URLPrivate string `json:"url_private_download"`
	Thumb360   string `json:"thumb_360"`
	Thumb480   string `json:"thumb_480"`
	Thumb160   string `json:"thumb_160"`
}

func (a *api) filesInfo(ctx context.Context, fileID string) (fileInfo, error) {
	form := url.Values{}
	form.Set("file", fileID)
	var out struct {
		File fileInfo `json:"file"`
	}
	err := a.call(ctx, "files.info", form, &out)
	return out.File, err
}

// downloadFile fetches a private file. Slack's file URLs need the session cookie,
// not the token, which is why this lives next to the API client.
func (a *api) downloadFile(ctx context.Context, target string, limit int64) ([]byte, error) {
	req, err := http.NewRequestWithContext(ctx, http.MethodGet, target, nil)
	if err != nil {
		return nil, err
	}
	req.Header.Set("Cookie", a.cookie)
	resp, err := a.hc.Do(req)
	if err != nil {
		return nil, err
	}
	defer resp.Body.Close()
	if resp.StatusCode != http.StatusOK {
		return nil, fmt.Errorf("download failed with status %d", resp.StatusCode)
	}
	body, err := io.ReadAll(io.LimitReader(resp.Body, limit+1))
	if err != nil {
		return nil, err
	}
	if int64(len(body)) > limit {
		return nil, fmt.Errorf("file is larger than the %d byte limit", limit)
	}
	return body, nil
}

// downloadTo streams a private file into w and returns how many bytes it wrote.
//
// A download used to be read into memory and then written, so saving a file
// bigger than the in-memory cap was impossible even though nothing about writing
// it to disk needs the whole thing. Slack's file urls need the session cookie,
// which is why this lives next to the API client.
func (a *api) downloadTo(ctx context.Context, target string, w io.Writer, limit int64, progress func(sent, total int64)) (int64, error) {
	req, err := http.NewRequestWithContext(ctx, http.MethodGet, target, nil)
	if err != nil {
		return 0, err
	}
	req.Header.Set("Cookie", a.cookie)
	resp, err := a.hc.Do(req)
	if err != nil {
		return 0, err
	}
	defer resp.Body.Close()
	if resp.StatusCode != http.StatusOK {
		return 0, fmt.Errorf("download failed with status %d", resp.StatusCode)
	}
	// The length Slack's file host sends is what makes a percent possible at all. When it does not
	// send one the total is zero and the sidecar reports nothing rather than inventing a
	// denominator (review-log 378).
	total := resp.ContentLength
	var src io.Reader = io.LimitReader(resp.Body, limit+1)
	if progress != nil {
		src = &countingReader{r: src, size: total, onRead: progress}
	}
	n, err := io.Copy(w, src)
	if err != nil {
		return n, err
	}
	if n > limit {
		return n, tooLarge{fmt.Sprintf("file is larger than the %d byte limit", limit)}
	}
	return n, nil
}

// ---- pins and bookmarks ----

type pinItem struct {
	Channel   string        `json:"channel"`
	Created   int64         `json:"created"`
	CreatedBy string        `json:"created_by"`
	Message   *slackMessage `json:"message"`
}

func (a *api) pinsList(ctx context.Context, channel string) ([]pinItem, error) {
	form := url.Values{}
	form.Set("channel", channel)
	var out struct {
		Items []pinItem `json:"items"`
	}
	err := a.call(ctx, "pins.list", form, &out)
	return out.Items, err
}

func (a *api) pinsAdd(ctx context.Context, channel, ts string) error {
	form := url.Values{}
	form.Set("channel", channel)
	form.Set("timestamp", ts)
	return a.call(ctx, "pins.add", form, nil)
}

func (a *api) pinsRemove(ctx context.Context, channel, ts string) error {
	form := url.Values{}
	form.Set("channel", channel)
	form.Set("timestamp", ts)
	return a.call(ctx, "pins.remove", form, nil)
}

type bookmark struct {
	ID    string `json:"id"`
	Title string `json:"title"`
	Link  string `json:"link"`
	Type  string `json:"type"`
	Emoji string `json:"emoji"`
}

func (a *api) bookmarksList(ctx context.Context, channel string) ([]bookmark, error) {
	form := url.Values{}
	form.Set("channel_id", channel)
	var out struct {
		Bookmarks []bookmark `json:"bookmarks"`
	}
	err := a.call(ctx, "bookmarks.list", form, &out)
	return out.Bookmarks, err
}

// ---- thread subscription ----

func (a *api) threadFollow(ctx context.Context, channel, ts string, on bool) error {
	form := url.Values{}
	form.Set("channel", channel)
	form.Set("thread_ts", ts)
	method := "subscriptions.thread.add"
	if !on {
		method = "subscriptions.thread.remove"
	}
	return a.call(ctx, method, form, nil)
}

// ---- directories ----

type member struct {
	ID       string `json:"id"`
	Name     string `json:"name"`
	RealName string `json:"real_name"`
	Deleted  bool   `json:"deleted"`
	IsBot    bool   `json:"is_bot"`
	Profile  struct {
		DisplayName string `json:"display_name"`
		Title       string `json:"title"`
	} `json:"profile"`
}

// usersPage is one page of the people directory. The cursor is Slack's; the
// caller never sees it.
func (a *api) usersPage(ctx context.Context, cursor string, limit int) ([]member, string, error) {
	if limit <= 0 || limit > 200 {
		limit = 200
	}
	form := url.Values{}
	form.Set("limit", strconv.Itoa(limit))
	if cursor != "" {
		form.Set("cursor", cursor)
	}
	var out struct {
		Members  []member `json:"members"`
		Metadata struct {
			NextCursor string `json:"next_cursor"`
		} `json:"response_metadata"`
	}
	err := a.call(ctx, "users.list", form, &out)
	members := out.Members
	// Slack honours limit, but the bound is ours to keep, the same way history and
	// search keep theirs: a response that ignores it must not decide how much this
	// process holds or how much one reply carries.
	if len(members) > limit {
		members = members[:limit]
	}
	return members, out.Metadata.NextCursor, err
}

func (a *api) conversationMembers(ctx context.Context, channel, cursor string, limit int) ([]string, string, error) {
	if limit <= 0 || limit > 200 {
		limit = 200
	}
	form := url.Values{}
	form.Set("channel", channel)
	form.Set("limit", strconv.Itoa(limit))
	if cursor != "" {
		form.Set("cursor", cursor)
	}
	var out struct {
		Members  []string `json:"members"`
		Metadata struct {
			NextCursor string `json:"next_cursor"`
		} `json:"response_metadata"`
	}
	err := a.call(ctx, "conversations.members", form, &out)
	ids := out.Members
	if len(ids) > limit {
		ids = ids[:limit]
	}
	return ids, out.Metadata.NextCursor, err
}

func (a *api) joinChannel(ctx context.Context, channel string) error {
	form := url.Values{}
	form.Set("channel", channel)
	return a.call(ctx, "conversations.join", form, nil)
}

func (a *api) leaveChannel(ctx context.Context, channel string) error {
	form := url.Values{}
	form.Set("channel", channel)
	return a.call(ctx, "conversations.leave", form, nil)
}

// ---- presence, status, do not disturb ----

func (a *api) setPresence(ctx context.Context, state string) error {
	form := url.Values{}
	form.Set("presence", state)
	return a.call(ctx, "users.setPresence", form, nil)
}

// setStatus writes the custom status. Slack wants the whole profile object, so
// the caller passes the three fields it owns and nothing else is touched.
func (a *api) setStatus(ctx context.Context, text, emoji string, expiresAt int64) error {
	profile := map[string]interface{}{
		"status_text":  text,
		"status_emoji": emoji,
	}
	if expiresAt > 0 {
		profile["status_expiration"] = expiresAt
	} else {
		profile["status_expiration"] = 0
	}
	body, err := json.Marshal(map[string]interface{}{"profile": profile})
	if err != nil {
		return err
	}
	form := url.Values{}
	form.Set("profile", string(body))
	return a.call(ctx, "users.profile.set", form, nil)
}

func (a *api) snooze(ctx context.Context, minutes int) error {
	form := url.Values{}
	form.Set("num_minutes", strconv.Itoa(minutes))
	return a.call(ctx, "dnd.setSnooze", form, nil)
}

func (a *api) endSnooze(ctx context.Context) error {
	return a.call(ctx, "dnd.endSnooze", nil, nil)
}

// ---- cloud drafts ----

type draft struct {
	ID            string       `json:"id"`
	ChannelID     string       `json:"channel_id"`
	ThreadTS      string       `json:"thread_ts"`
	Text          string       `json:"text"`
	Created       draftSeconds `json:"date_created"`
	LastUpdatedTS tsField      `json:"last_updated_ts"`
	// The web client stores a draft as destinations and blocks. A client that only
	// reads channel_id and text sees a draft with no channel and no words in it,
	// which is what this sidecar used to do.
	Destinations []draftDestination `json:"destinations"`
	Blocks       json.RawMessage    `json:"blocks"`
}

// draftSeconds is a draft's created time, which Slack encodes as a number in some
// answers and as a string in others. A plain int64 turns the second kind into a
// failed parse for the whole draft, which is why another client has a type for
// exactly this field.
type draftSeconds int64

func (d *draftSeconds) UnmarshalJSON(b []byte) error {
	if len(b) == 0 || string(b) == "null" {
		return nil
	}
	raw := strings.Trim(string(b), `"`)
	if raw == "" {
		return nil
	}
	f, err := strconv.ParseFloat(raw, 64)
	if err != nil {
		return err
	}
	*d = draftSeconds(int64(f))
	return nil
}

type draftDestination struct {
	ChannelID string `json:"channel_id"`
	ThreadTS  string `json:"thread_ts"`
}

// draftText pulls the words out of a draft's blocks. It walks `elements`, which is
// the one key rich text nests through, and collects the text elements in the order
// they appear: a draft that lists with no words in it is a draft nobody recognises.
func draftText(raw json.RawMessage) string {
	if len(raw) == 0 {
		return ""
	}
	var blocks []interface{}
	if err := json.Unmarshal(raw, &blocks); err != nil {
		return ""
	}
	var out []string
	var walk func(v interface{})
	walk = func(v interface{}) {
		switch t := v.(type) {
		case []interface{}:
			for _, x := range t {
				walk(x)
			}
		case map[string]interface{}:
			if kind, _ := t["type"].(string); kind == "text" {
				if s, _ := t["text"].(string); s != "" {
					out = append(out, s)
				}
				return
			}
			walk(t["elements"])
		}
	}
	walk(blocks)
	return strings.TrimSpace(strings.Join(out, ""))
}

func (a *api) draftsList(ctx context.Context) ([]draft, error) {
	var out struct {
		Drafts []draft `json:"drafts"`
	}
	err := a.call(ctx, "drafts.list", nil, &out)
	return out.Drafts, err
}

// draftCreate writes a cloud draft the way Slack's own client does.
//
// The flat shape this used to send - channel_id, text, thread_ts - is not what
// drafts.create takes: the draft's words go in `blocks` as a rich text section, its
// target in `destinations`, and `is_from_composer` must be present or the request is
// refused with invalid_arguments. The shape here is the one a working client sends
// (c3-oss/slack-mcp-server, pkg/provider/edge/drafts.go, which says it was verified
// live: an API-created draft only shows in the conversation composer, and not just
// in the drafts list, when the request has this shape).
func (a *api) draftCreate(ctx context.Context, channel, text, threadTS string) (draft, error) {
	if channel == "" {
		return draft{}, errors.New("a draft needs a channel")
	}
	blocks, err := json.Marshal([]map[string]interface{}{{
		"type": "rich_text",
		"elements": []map[string]interface{}{{
			"type":     "rich_text_section",
			"elements": []map[string]interface{}{{"type": "text", "text": text}},
		}},
	}})
	if err != nil {
		return draft{}, err
	}
	destination := map[string]interface{}{"channel_id": channel}
	if threadTS != "" {
		destination["thread_ts"] = threadTS
		destination["broadcast"] = false
	}
	destinations, err := json.Marshal([]map[string]interface{}{destination})
	if err != nil {
		return draft{}, err
	}
	form := url.Values{}
	form.Set("blocks", string(blocks))
	form.Set("destinations", string(destinations))
	form.Set("file_ids", "[]")
	form.Set("client_msg_id", newClientID())
	// Required for the draft to appear in the conversation composer; omitting it is
	// refused outright.
	form.Set("is_from_composer", "false")
	var out struct {
		Draft draft `json:"draft"`
	}
	err = a.call(ctx, "drafts.create", form, &out)
	return out.Draft, err
}

// draftDelete removes one cloud draft. Slack's client sends the timestamp it last
// saw the draft at, padded to microseconds, so a draft somebody edited on another
// device is not deleted out from under them.
func (a *api) draftDelete(ctx context.Context, draftID, ts string) error {
	if draftID == "" {
		return errors.New("no draft id")
	}
	form := url.Values{}
	form.Set("draft_id", draftID)
	if ts != "" {
		form.Set("client_last_updated_ts", padDraftTS(ts))
	}
	return a.call(ctx, "drafts.delete", form, nil)
}

// padDraftTS pads a Slack ts to the six decimal places the drafts endpoint expects.
// A ts that is not a number is passed through: refusing here would hide whatever
// Slack has to say about it.
func padDraftTS(ts string) string {
	dot := strings.IndexByte(ts, '.')
	if dot < 0 {
		if _, err := strconv.ParseInt(ts, 10, 64); err != nil {
			return ts
		}
		return ts + ".000000"
	}
	frac := ts[dot+1:]
	if len(frac) >= 6 {
		return ts
	}
	return ts + strings.Repeat("0", 6-len(frac))
}

// ---- channel management ----

func (a *api) createChannel(ctx context.Context, name string, private bool) (string, error) {
	form := url.Values{}
	form.Set("name", name)
	if private {
		form.Set("is_private", "true")
	}
	var out struct {
		Channel struct {
			ID string `json:"id"`
		} `json:"channel"`
	}
	err := a.call(ctx, "conversations.create", form, &out)
	return out.Channel.ID, err
}

func (a *api) renameChannel(ctx context.Context, channel, name string) error {
	form := url.Values{}
	form.Set("channel", channel)
	form.Set("name", name)
	return a.call(ctx, "conversations.rename", form, nil)
}

func (a *api) setTopic(ctx context.Context, channel, topic string) error {
	form := url.Values{}
	form.Set("channel", channel)
	form.Set("topic", topic)
	return a.call(ctx, "conversations.setTopic", form, nil)
}

// ---- emoji and presence ----

func (a *api) emojiList(ctx context.Context) (map[string]string, error) {
	var out struct {
		Emoji map[string]string `json:"emoji"`
	}
	err := a.call(ctx, "emoji.list", nil, &out)
	if out.Emoji == nil {
		out.Emoji = map[string]string{}
	}
	return out.Emoji, err
}

type presenceInfo struct {
	Presence        string `json:"presence"`
	Online          bool   `json:"online"`
	AutoAway        bool   `json:"auto_away"`
	ManualAway      bool   `json:"manual_away"`
	ConnectionCount int    `json:"connection_count"`
	LastActivity    int64  `json:"last_activity"`
}

func (a *api) userPresence(ctx context.Context, user string) (presenceInfo, error) {
	form := url.Values{}
	form.Set("user", user)
	var out presenceInfo
	err := a.call(ctx, "users.getPresence", form, &out)
	return out, err
}

type dndInfo struct {
	DndEnabled      bool  `json:"dnd_enabled"`
	NextStartTs     int64 `json:"next_dnd_start_ts"`
	NextEndTs       int64 `json:"next_dnd_end_ts"`
	SnoozeEnabled   bool  `json:"snooze_enabled"`
	SnoozeEndtime   int64 `json:"snooze_endtime"`
	SnoozeRemaining int   `json:"snooze_remaining"`
}

func (a *api) dndInfo(ctx context.Context) (dndInfo, error) {
	var out dndInfo
	err := a.call(ctx, "dnd.info", nil, &out)
	return out, err
}

// ---- conversations.list ----

type channelRow struct {
	ID         string `json:"id"`
	Name       string `json:"name"`
	IsChannel  bool   `json:"is_channel"`
	IsPrivate  bool   `json:"is_private"`
	IsArchived bool   `json:"is_archived"`
	IsMember   bool   `json:"is_member"`
	IsIm       bool   `json:"is_im"`
	IsMpim     bool   `json:"is_mpim"`
	User       string `json:"user"` // who a DM is with, empty on anything else
	NumMembers int    `json:"num_members"`
	Topic      struct {
		Value string `json:"value"`
	} `json:"topic"`
	Purpose struct {
		Value string `json:"value"`
	} `json:"purpose"`
}

func (a *api) conversationsPage(ctx context.Context, cursor string, limit int) ([]channelRow, string, error) {
	if limit <= 0 || limit > 500 {
		limit = 200
	}
	form := url.Values{}
	form.Set("limit", strconv.Itoa(limit))
	form.Set("exclude_archived", "true")
	form.Set("types", "public_channel,private_channel")
	if cursor != "" {
		form.Set("cursor", cursor)
	}
	var out struct {
		Channels []channelRow `json:"channels"`
		Metadata struct {
			NextCursor string `json:"next_cursor"`
		} `json:"response_metadata"`
	}
	err := a.call(ctx, "conversations.list", form, &out)
	return out.Channels, out.Metadata.NextCursor, err
}

// ---- conversations.open / info ----

// openConversation opens, or creates, a conversation with one or more people.
// One user is a DM; two or more is a group DM, which Slack answers with an
// mpdm channel named after its members.
func (a *api) openConversation(ctx context.Context, userIDs []string) (channelRow, error) {
	form := url.Values{}
	form.Set("users", strings.Join(userIDs, ","))
	var out struct {
		Channel channelRow `json:"channel"`
	}
	err := a.call(ctx, "conversations.open", form, &out)
	return out.Channel, err
}

func (a *api) conversationInfo(ctx context.Context, channel string) (channelRow, error) {
	form := url.Values{}
	form.Set("channel", channel)
	var out struct {
		Channel channelRow `json:"channel"`
	}
	err := a.call(ctx, "conversations.info", form, &out)
	return out.Channel, err
}

// ---- usergroups ----

type userGroup struct {
	ID          string   `json:"id"`
	Name        string   `json:"name"`
	Handle      string   `json:"handle"`
	Description string   `json:"description"`
	UserCount   int      `json:"user_count"`
	Users       []string `json:"users"`
	DeletedBy   string   `json:"deleted_by"`
}

func (a *api) userGroups(ctx context.Context) ([]userGroup, error) {
	form := url.Values{}
	form.Set("include_users", "true")
	form.Set("include_count", "true")
	var out struct {
		Usergroups []userGroup `json:"usergroups"`
	}
	err := a.call(ctx, "usergroups.list", form, &out)
	return out.Usergroups, err
}

// ---- preferences, own profile, permalinks ----

func (a *api) prefsGet(ctx context.Context) (map[string]interface{}, error) {
	var out struct {
		Prefs map[string]interface{} `json:"prefs"`
	}
	err := a.call(ctx, "users.prefs.get", nil, &out)
	if out.Prefs == nil {
		out.Prefs = map[string]interface{}{}
	}
	return out.Prefs, err
}

// prefsSet takes Slack's dotted preference name and a JSON value, because the
// types differ per preference and guessing one would corrupt the account's prefs.
func (a *api) prefsSet(ctx context.Context, name string, value interface{}) error {
	raw, err := json.Marshal(value)
	if err != nil {
		return err
	}
	form := url.Values{}
	form.Set("name", name)
	form.Set("value", string(raw))
	return a.call(ctx, "users.prefs.set", form, nil)
}

func (a *api) profileGet(ctx context.Context) (userInfo, error) {
	var out struct {
		Profile struct {
			DisplayName string `json:"display_name"`
			RealName    string `json:"real_name"`
			Title       string `json:"title"`
			Email       string `json:"email"`
			Image72     string `json:"image_72"`
			StatusEmoji string `json:"status_emoji"`
			StatusText  string `json:"status_text"`
		} `json:"profile"`
	}
	if err := a.call(ctx, "users.profile.get", nil, &out); err != nil {
		return userInfo{}, err
	}
	u := userInfo{RealName: out.Profile.RealName}
	u.Profile.DisplayName = out.Profile.DisplayName
	u.Profile.Title = out.Profile.Title
	u.Profile.Email = out.Profile.Email
	u.Profile.Image72 = out.Profile.Image72
	u.Profile.StatusEmoji = out.Profile.StatusEmoji
	u.Profile.StatusText = out.Profile.StatusText
	return u, nil
}

func (a *api) getPermalink(ctx context.Context, channel, ts string) (string, error) {
	form := url.Values{}
	form.Set("channel", channel)
	form.Set("message_ts", ts)
	var out struct {
		Permalink string `json:"permalink"`
	}
	err := a.call(ctx, "chat.getPermalink", form, &out)
	return out.Permalink, err
}

// ---- files list and search ----

type fileRow struct {
	ID        string `json:"id"`
	Name      string `json:"name"`
	Title     string `json:"title"`
	Mimetype  string `json:"mimetype"`
	Size      int64  `json:"size"`
	User      string `json:"user"`
	Created   int64  `json:"created"`
	Permalink string `json:"permalink"`
	// Raw, so a shape we did not expect costs one file its thread and not the
	// whole page.
	Shares json.RawMessage `json:"shares"`
}

// thread is the thread the file was last shared into, empty when that share was
// a top-level message or Slack did not say.
func (f fileRow) thread() string {
	type share struct {
		TS       string `json:"ts"`
		ThreadTS string `json:"thread_ts"`
	}
	var kinds map[string]map[string][]share // public | private -> channel -> shares
	if json.Unmarshal(f.Shares, &kinds) != nil {
		return ""
	}
	var last share
	for _, channels := range kinds {
		for _, shares := range channels {
			for _, s := range shares {
				if s.TS > last.TS {
					last = s
				}
			}
		}
	}
	if last.ThreadTS == last.TS {
		return ""
	}
	return last.ThreadTS
}

func (a *api) filesList(ctx context.Context, channel, cursor string, limit int) ([]fileRow, string, error) {
	// Clamp, do not reset: asking for 200 used to be answered with 20, which
	// looks like an empty page rather than a limit.
	if limit <= 0 {
		limit = 20
	}
	if limit > 100 {
		limit = 100
	}
	form := url.Values{}
	form.Set("count", strconv.Itoa(limit))
	if channel != "" {
		form.Set("channel", channel)
	}
	if cursor != "" {
		form.Set("cursor", cursor)
	}
	var out struct {
		Files    []fileRow `json:"files"`
		Metadata struct {
			NextCursor string `json:"next_cursor"`
		} `json:"response_metadata"`
	}
	err := a.call(ctx, "files.list", form, &out)
	files := out.Files
	if len(files) > limit {
		files = files[:limit]
	}
	return files, out.Metadata.NextCursor, err
}

func (a *api) searchFiles(ctx context.Context, query string, count, page int, sortBy string) ([]fileRow, int, error) {
	if count <= 0 {
		count = 20
	}
	if count > 100 {
		count = 100
	}
	if page <= 0 {
		page = 1
	}
	if page > maxSearchPage {
		return nil, 0, fmt.Errorf("search page is capped at %d", maxSearchPage)
	}
	form := url.Values{}
	form.Set("query", query)
	form.Set("count", strconv.Itoa(count))
	form.Set("page", strconv.Itoa(page))
	form.Set("sort", searchSort(sortBy))
	var out struct {
		Files struct {
			Matches lenientList[fileRow] `json:"matches"`
			Total   int                  `json:"total"`
		} `json:"files"`
	}
	err := a.call(ctx, "search.files", form, &out)
	matches := out.Files.Matches
	if len(matches) > count {
		matches = matches[:count]
	}
	return matches, out.Files.Total, err
}

// ---- reactions.get ----

type reactionRow struct {
	Name  string   `json:"name"`
	Count int      `json:"count"`
	Users []string `json:"users"`
}

func (a *api) reactionsGet(ctx context.Context, channel, ts string) ([]reactionRow, error) {
	form := url.Values{}
	form.Set("channel", channel)
	form.Set("timestamp", ts)
	form.Set("full", "true")
	var out struct {
		Message struct {
			Reactions []reactionRow `json:"reactions"`
		} `json:"message"`
	}
	err := a.call(ctx, "reactions.get", form, &out)
	return out.Message.Reactions, err
}

// ---- channel lifecycle ----

func (a *api) archiveChannel(ctx context.Context, channel string) error {
	form := url.Values{}
	form.Set("channel", channel)
	return a.call(ctx, "conversations.archive", form, nil)
}

func (a *api) inviteToChannel(ctx context.Context, channel string, users []string) error {
	form := url.Values{}
	form.Set("channel", channel)
	form.Set("users", strings.Join(users, ","))
	return a.call(ctx, "conversations.invite", form, nil)
}

func (a *api) kickFromChannel(ctx context.Context, channel, user string) error {
	form := url.Values{}
	form.Set("channel", channel)
	form.Set("user", user)
	return a.call(ctx, "conversations.kick", form, nil)
}
