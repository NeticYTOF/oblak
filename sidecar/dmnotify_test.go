package main

import "testing"

// A DM from somebody new must notify. The notifier only knows a conversation is a
// DM because something told it, and boot already knows: the sidebar is the first
// thing a client asks for, and it used to keep that knowledge to itself.
func TestADMNotifiesBeforeItIsEverOpened(t *testing.T) {
	f := newFakeSlack(t)
	buf := newSafeBuf()
	m := managerWithUser(f, buf, "U1")

	if _, err := m.sidebar("T1"); err != nil {
		t.Fatalf("sidebar: %v", err)
	}
	dispatchMsg(m, "D1", "60.1", "U9", "hey, are you around", "")
	got := notifies(t, buf)
	if len(got) != 1 {
		t.Fatalf("notifies = %d, want 1 for a dm from somebody new", len(got))
	}
	reasons := got[0]["data"].(map[string]interface{})["reasons"].([]interface{})
	found := false
	for _, r := range reasons {
		if r == "dm" {
			found = true
		}
	}
	if !found {
		t.Errorf("reasons = %+v, want dm among them", reasons)
	}
}
