package main

// Cloud drafts: the drafts Slack's own web client keeps, so half-written words are in the
// account rather than only on this machine.
//
// The shapes here are not documented by Slack. They are the ones a working client sends
// (c3-oss/slack-mcp-server, pkg/provider/edge/drafts.go, whose comments say they were
// verified live), and the same ones the other branch of this repository arrived at
// independently. Three things in them are not guessable and each one silently ruins the
// feature if it is wrong:
//
//   - a draft's words go in `blocks` as a rich text section, and its target in
//     `destinations`; a flat channel_id and text is not what drafts.create takes.
//   - `is_from_composer` must be sent or the request is refused with invalid_arguments.
//   - a draft's date arrives as a number in some answers and as a string in others, so a
//     plain int64 turns the second kind into a failed parse for the whole list.
//
// There is no drafts.update among the endpoints anybody has recorded, so an edit is a
// create followed by a delete, in that order: if the create fails nothing is lost, and if
// the delete fails there is one draft too many rather than none.

import (
	"context"
	"crypto/rand"
	"encoding/hex"
	"encoding/json"
	"errors"
	"net/url"
	"strconv"
	"strings"
)

type draft struct {
	ID       string       `json:"id"`
	Channel  string       `json:"channel_id"`
	ThreadTS string       `json:"thread_ts"`
	Text     string       `json:"text"`
	Created  draftSeconds `json:"date_created"`
	Updated  draftSeconds `json:"date_updated"`
	// the web client stores a draft as destinations and blocks, and a client that reads
	// only channel_id and text sees a draft with no channel and no words in it
	Destinations []draftDestination `json:"destinations"`
	Blocks       json.RawMessage    `json:"blocks"`
}

// draftSeconds is a created time that Slack encodes as a number in some answers and as a
// string in others. one type for both, because a failed parse drops the whole draft.
type draftSeconds int64

func (d *draftSeconds) UnmarshalJSON(b []byte) error {
	raw := strings.Trim(string(b), `"`)
	if raw == "" || raw == "null" {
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

// draftText pulls the words out of a draft's blocks, walking `elements`, which is the one
// key rich text nests through, and keeping them in the order they appear. a draft that
// lists with no words in it is a draft nobody recognises.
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

// wire is what the interface draws: the id to act on, where it goes, and the words.
func (d draft) wire() wireDraft {
	channel, thread := d.Channel, d.ThreadTS
	if channel == "" && len(d.Destinations) > 0 {
		channel, thread = d.Destinations[0].ChannelID, d.Destinations[0].ThreadTS
	}
	text := d.Text
	if text == "" {
		text = draftText(d.Blocks)
	}
	// the stamp a delete is guarded with: when the draft last changed, or when it was made if
	// the answer carries no separate change time. an answer with neither gives an empty stamp,
	// and the delete then goes without a guard rather than with a made-up number.
	stamp := d.Updated
	if stamp == 0 {
		stamp = d.Created
	}
	ts := ""
	if stamp != 0 {
		ts = strconv.FormatInt(int64(stamp), 10)
	}
	return wireDraft{ID: d.ID, ChannelID: channel, ThreadTS: thread, Text: text, Created: int64(d.Created), TS: ts}
}

func (a *api) draftsList(ctx context.Context) ([]draft, error) {
	var out struct {
		Drafts []draft `json:"drafts"`
	}
	err := a.call(ctx, "drafts.list", nil, &out)
	return out.Drafts, err
}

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
	form.Set("client_msg_id", newDraftClientID())
	// required for the draft to appear in the conversation's own composer: omitting it is
	// refused outright
	form.Set("is_from_composer", "false")
	var out struct {
		Draft draft `json:"draft"`
	}
	err = a.call(ctx, "drafts.create", form, &out)
	return out.Draft, err
}

// draftDelete removes one cloud draft. the timestamp it was last seen at goes with it,
// padded to microseconds, so a draft somebody edited on another device is not deleted out
// from under them.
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

// padDraftTS pads a Slack ts to the six decimal places the drafts endpoint expects. a ts
// that is not a number is passed through: refusing here would hide what Slack has to say.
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

// newDraftClientID is the idempotency key the endpoint wants. it is not a message id and
// nothing reads it back, so sixteen random bytes are enough.
func newDraftClientID() string {
	var b [16]byte
	if _, err := rand.Read(b[:]); err != nil {
		return strconv.FormatInt(int64(len(b)), 10) + "-draft"
	}
	return hex.EncodeToString(b[:])
}

// draftRefusal turns the codes a workspace without cloud drafts answers with into one code
// the interface can say a sentence about. everything else is passed through: a refusal with
// a reason of its own is more use than a refusal that says only "not available".
func draftRefusal(err error) error {
	var e *apiError
	if errors.As(err, &e) {
		switch e.Code {
		case "unknown_method", "not_allowed", "method_not_supported", "missing_scope":
			return &apiError{Code: "no_cloud_drafts"}
		}
	}
	return err
}

// ---- the commands ----

func (w *workspace) drafts(ctx context.Context, _ args) (interface{}, error) {
	all, err := w.api.draftsList(ctx)
	if err != nil {
		return nil, draftRefusal(err)
	}
	out := make([]wireDraft, 0, len(all))
	for _, d := range all {
		out = append(out, d.wire())
	}
	return obj{"drafts": out, "count": len(out)}, nil
}

// draft is one draft by id, read from the list: there is no drafts.info to ask.
func (w *workspace) draft(ctx context.Context, in args) (interface{}, error) {
	if in.DraftID == "" {
		return nil, &apiError{Code: "bad_args"}
	}
	all, err := w.api.draftsList(ctx)
	if err != nil {
		return nil, draftRefusal(err)
	}
	for _, d := range all {
		if d.ID == in.DraftID {
			return obj{"draft": d.wire()}, nil
		}
	}
	return nil, &apiError{Code: "draft_not_found"}
}

func (w *workspace) saveDraft(ctx context.Context, in args) (interface{}, error) {
	if in.ChannelID == "" || strings.TrimSpace(in.Text) == "" {
		return nil, &apiError{Code: "bad_args"}
	}
	d, err := w.api.draftCreate(ctx, in.ChannelID, in.Text, in.ThreadTS)
	if err != nil {
		return nil, draftRefusal(err)
	}
	return obj{"draft": d.wire()}, nil
}

// editDraft writes the new words first and deletes the old draft after them. the order is
// the whole point: if the create fails nothing has been lost, and if the delete fails there
// is a draft too many rather than a half-written thought gone.
func (w *workspace) editDraft(ctx context.Context, in args) (interface{}, error) {
	if in.DraftID == "" || in.ChannelID == "" || strings.TrimSpace(in.Text) == "" {
		return nil, &apiError{Code: "bad_args"}
	}
	d, err := w.api.draftCreate(ctx, in.ChannelID, in.Text, in.ThreadTS)
	if err != nil {
		return nil, draftRefusal(err)
	}
	out := obj{"draft": d.wire()}
	if err := w.api.draftDelete(ctx, in.DraftID, in.TS); err != nil {
		// the new draft is written and the old one is still there: say both, because the
		// person can delete the copy and cannot retype what was never saved
		return out, &apiError{Code: "draft_copy_left"}
	}
	return out, nil
}

func (w *workspace) deleteDraft(ctx context.Context, in args) (interface{}, error) {
	if in.DraftID == "" {
		return nil, &apiError{Code: "bad_args"}
	}
	if err := w.api.draftDelete(ctx, in.DraftID, in.TS); err != nil {
		return nil, draftRefusal(err)
	}
	return obj{"gone": in.DraftID}, nil
}
