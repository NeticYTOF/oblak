package main

import (
	"encoding/json"
	"testing"
)

// The shape is Slack's users.channelSections.list payload as its reference names the
// fields: channel_sections[], each with channel_section_id, name, type and a
// channel_ids_page object holding channel_ids[]. Written out as JSON here rather than
// built from the struct, so a renamed field shows up as a failure.

// One odd section does not cost the sidebar its headings.
func TestASectionKeepsItsGoodFields(t *testing.T) {
	raw := `{"ok":true,"channel_sections":[
		{"channel_section_id":"S1","name":"Channels","type":"standard","channel_ids_page":{"channel_ids":["C1",{"bad":1},"C2"]}},
		"not-a-section",
		{"channel_section_id":"S2","name":"Stars","type":"stars","channel_ids_page":"not-an-object"}
	]}`
	var reply sectionsReply
	if err := json.Unmarshal([]byte(raw), &reply); err != nil {
		t.Fatalf("the reply did not decode at all: %v", err)
	}
	if len(reply.Sections) != 2 {
		t.Fatalf("sections kept: %d, want the two objects", len(reply.Sections))
	}
	s := reply.Sections[0]
	if s.ID != "S1" || s.Name != "Channels" || s.Type != "standard" {
		t.Errorf("the section lost a good field: %+v", s)
	}
	if len(s.Page.ChannelIDs) != 2 || s.Page.ChannelIDs[0] != "C1" || s.Page.ChannelIDs[1] != "C2" {
		t.Errorf("channel ids read as %v, want the two strings", s.Page.ChannelIDs)
	}
	if reply.Sections[1].Name != "Stars" {
		t.Errorf("the section after the odd one was hurt: %+v", reply.Sections[1])
	}
	if len(reply.Sections[1].Page.ChannelIDs) != 0 {
		t.Errorf("a channel_ids_page that is not an object produced %v", reply.Sections[1].Page.ChannelIDs)
	}
}

// The ordinary shape decodes exactly as the struct tags said.
func TestAnOrdinarySectionDecodesAsBefore(t *testing.T) {
	raw := `{"channel_sections":[{"channel_section_id":"S1","name":"Channels","type":"standard","channel_ids_page":{"channel_ids":["C1","C2"]}}]}`
	var reply sectionsReply
	if err := json.Unmarshal([]byte(raw), &reply); err != nil {
		t.Fatalf("decode: %v", err)
	}
	if len(reply.Sections) != 1 {
		t.Fatalf("sections: %d", len(reply.Sections))
	}
	s := reply.Sections[0]
	if s.ID != "S1" || s.Name != "Channels" || s.Type != "standard" ||
		len(s.Page.ChannelIDs) != 2 || s.Page.ChannelIDs[0] != "C1" || s.Page.ChannelIDs[1] != "C2" {
		t.Errorf("section read as %+v", s)
	}
}
