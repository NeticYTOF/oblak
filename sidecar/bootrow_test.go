package main

import (
	"encoding/json"
	"testing"
)

// A conversation with one odd field keeps the rest of itself. The sidebar is the first
// screen the client draws, so a conversation dropped for one bad field reads as a
// workspace that does not have that channel.
func TestAConversationKeepsItsGoodFields(t *testing.T) {
	raw := []byte(`{"id":"C1","name":"general","is_channel":1,"is_member":"true",` +
		`"is_archived":"no","is_im":false,"user":42,"members":["U1",7,"U2"]}`)
	var c bootChannel
	if err := json.Unmarshal(raw, &c); err != nil {
		t.Fatalf("decode: %v", err)
	}
	if c.ID != "C1" || c.Name != "general" {
		t.Errorf("id/name = %q/%q", c.ID, c.Name)
	}
	if !c.IsChannel {
		t.Error("is_channel was 1 and the row says no")
	}
	if !c.IsMember {
		t.Error("is_member was \"true\" and the row says no")
	}
	if c.IsArchived {
		t.Error("is_archived was \"no\" and the row says archived")
	}
	if c.User != "" {
		t.Errorf("user = %q, want empty for a number", c.User)
	}
	if len(c.Members) != 2 || c.Members[0] != "U1" || c.Members[1] != "U2" {
		t.Errorf("members = %+v", c.Members)
	}
}

// The ordinary shape is unchanged.
func TestAnOrdinaryConversationDecodesAsBefore(t *testing.T) {
	raw := []byte(`{"id":"C1","name":"general","is_channel":true,"is_member":true,` +
		`"is_archived":false,"is_private":false,"is_im":false,"is_mpim":false,"user":"U1"}`)
	var c bootChannel
	if err := json.Unmarshal(raw, &c); err != nil {
		t.Fatalf("decode: %v", err)
	}
	if c.ID != "C1" || c.Name != "general" || !c.IsChannel || !c.IsMember ||
		c.IsArchived || c.IsPrivate || c.IsIM || c.IsMpIM || c.User != "U1" {
		t.Fatalf("decoded = %+v", c)
	}
}
