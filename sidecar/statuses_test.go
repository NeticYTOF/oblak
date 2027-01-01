package main

// Statuses arrive on the socket, are stored on the user, and until now nothing listed them: a person
// could see one by opening somebody's profile and never all at once. This is the projection, and it
// says only what the bridge gave us - the emoji and the words - because our user record carries no
// expiry, and a made-up one would be a screen that lies about when somebody becomes available again.

import "testing"

func TestTheStatusesAreListedFromWhatTheBridgeGaveUs(t *testing.T) {
	r := aConnectedRig(t)

	var dir struct {
		Users []struct {
			ID string `json:"id"`
		} `json:"users"`
	}
	r.must("directory", obj{"kind": "people"}, &dir)

	var got struct {
		Statuses []struct {
			UserID string `json:"user_id"`
			Name   string `json:"name"`
			Emoji  string `json:"status_emoji"`
			Text   string `json:"status_text"`
		} `json:"statuses"`
		Count int `json:"count"`
	}
	r.must("statuses", obj{}, &got)

	if got.Count != len(got.Statuses) {
		t.Fatalf("count says %d and there are %d", got.Count, len(got.Statuses))
	}
	for _, s := range got.Statuses {
		if s.Emoji == "" && s.Text == "" {
			t.Fatalf("%s is listed with no status at all", s.Name)
		}
		if s.UserID == "" {
			t.Fatalf("%s is listed with no id", s.Name)
		}
	}
	// somebody in the directory who has no status must not be in the list
	known := map[string]bool{}
	for _, u := range dir.Users {
		known[u.ID] = true
	}
	for _, s := range got.Statuses {
		if !known[s.UserID] {
			t.Fatalf("%s is listed as having a status and is not in the directory", s.UserID)
		}
	}
	if got.Count == 0 {
		t.Skip("no seeded user has a status, so this workspace cannot show the projection")
	}
}
