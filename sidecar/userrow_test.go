package main

import (
	"encoding/json"
	"testing"
)

// The shape is Slack's users.info payload as its reference names the fields: a `user`
// object with id, name, real_name, is_bot, deleted, tz, tz_label and a nested
// `profile` holding display_name, email, title, status_emoji, status_text, image_72.

// A profile with one odd field still gives the card everything else.
func TestAUserKeepsItsGoodFields(t *testing.T) {
	raw := `{"ok":true,"user":{"id":"U1","name":"aarav","real_name":"Aarav Singh","is_bot":"true","deleted":0,
		"tz":"Asia/Calcutta","tz_label":"IST",
		"profile":{"display_name":"aarav","email":{"a":1},"title":"dev","status_emoji":":house:","status_text":"out","image_72":"https://i"}}}`
	var out struct {
		User userInfo `json:"user"`
	}
	if err := json.Unmarshal([]byte(raw), &out); err != nil {
		t.Fatalf("the user did not decode at all: %v", err)
	}
	u := out.User
	if u.ID != "U1" || u.Name != "aarav" || u.RealName != "Aarav Singh" {
		t.Errorf("the user lost a good field: %+v", u)
	}
	if !u.IsBot {
		t.Errorf("is_bot sent as a string read as false")
	}
	if u.Deleted {
		t.Errorf("deleted sent as 0 read as true")
	}
	if u.TZ != "Asia/Calcutta" || u.TZLabel != "IST" {
		t.Errorf("the timezone was lost: %+v", u)
	}
	if u.Profile.DisplayName != "aarav" || u.Profile.Title != "dev" || u.Profile.StatusEmoji != ":house:" || u.Profile.StatusText != "out" || u.Profile.Image72 != "https://i" {
		t.Errorf("the profile lost a good field: %+v", u.Profile)
	}
	if u.Profile.Email != "" {
		t.Errorf("an email that is not a string read as %q", u.Profile.Email)
	}
}

// A profile that is not an object costs the profile and not the user.
func TestAUserWithAnOddProfileKeepsItsName(t *testing.T) {
	var out struct {
		User userInfo `json:"user"`
	}
	if err := json.Unmarshal([]byte(`{"user":{"id":"U2","name":"sam","real_name":"Sam","profile":"nope"}}`), &out); err != nil {
		t.Fatalf("decode: %v", err)
	}
	if out.User.Name != "sam" || out.User.RealName != "Sam" {
		t.Errorf("the user lost its name to an odd profile: %+v", out.User)
	}
	if out.User.Profile.DisplayName != "" {
		t.Errorf("a profile that is not an object produced %+v", out.User.Profile)
	}
}

// The ordinary shape decodes exactly as the struct tags said.
func TestAnOrdinaryUserDecodesAsBefore(t *testing.T) {
	raw := `{"user":{"id":"U1","name":"aarav","real_name":"Aarav Singh","is_bot":false,"deleted":false,
		"tz":"Asia/Calcutta","tz_label":"IST",
		"profile":{"display_name":"aarav","email":"a@b.c","title":"dev","status_emoji":":house:","status_text":"out","image_72":"https://i"}}}`
	var out struct {
		User userInfo `json:"user"`
	}
	if err := json.Unmarshal([]byte(raw), &out); err != nil {
		t.Fatalf("decode: %v", err)
	}
	u := out.User
	if u.ID != "U1" || u.Name != "aarav" || u.RealName != "Aarav Singh" || u.IsBot || u.Deleted || u.TZ != "Asia/Calcutta" || u.TZLabel != "IST" {
		t.Errorf("user read as %+v", u)
	}
	if u.Profile.DisplayName != "aarav" || u.Profile.Email != "a@b.c" || u.Profile.Title != "dev" || u.Profile.StatusEmoji != ":house:" || u.Profile.StatusText != "out" || u.Profile.Image72 != "https://i" {
		t.Errorf("profile read as %+v", u.Profile)
	}
}
