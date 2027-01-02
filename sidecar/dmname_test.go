package main

import (
	"net/http"
	"testing"
)

// The sidebar's name table is capped at maxUserNames, but a person this session has
// already resolved through `person` or `people` sits in the profile cache. A DM with
// somebody past that cap used to show their id while the name was already known.
func TestADMNameComesFromTheProfileCachePastTheCap(t *testing.T) {
	srv := muxServer(t, func(mux *http.ServeMux) {
		mux.HandleFunc("/api/client.userBoot", func(w http.ResponseWriter, r *http.Request) {
			w.Header().Set("Content-Type", "application/json")
			_, _ = w.Write([]byte(`{"ok":true,"channels":[],"ims":[{"id":"D777","is_im":true,"user":"U777"}]}`))
		})
		mux.HandleFunc("/api/client.counts", func(w http.ResponseWriter, r *http.Request) {
			w.Header().Set("Content-Type", "application/json")
			_, _ = w.Write([]byte(`{"ok":true,"channels":[],"ims":[],"mpims":[]}`))
		})
		// The name list knows nobody: exactly what a capped list looks like for
		// somebody past the cap.
		mux.HandleFunc("/api/users.list", func(w http.ResponseWriter, r *http.Request) {
			w.Header().Set("Content-Type", "application/json")
			_, _ = w.Write([]byte(`{"ok":true,"members":[]}`))
		})
	})
	m := managerWithURL(t, srv.URL, "U1")
	m.get("T1").cache.putUser("U777", map[string]interface{}{
		"id": "U777", "display_name": "Past The Cap",
	})

	payload, err := m.sidebar("T1")
	if err != nil {
		t.Fatalf("sidebar: %v", err)
	}
	found := false
	for _, row := range payload.Channels {
		if row.ID != "D777" {
			continue
		}
		found = true
		if row.Name != "Past The Cap" {
			t.Errorf("dm name = %q, want the cached person's name", row.Name)
		}
	}
	if !found {
		t.Fatalf("the fixture's DM is not in the sidebar: %+v", payload.Channels)
	}
}

// And the cap is reported where the other caps are, so the table cannot drift.
func TestTheCapsTableNamesTheDMNameCap(t *testing.T) {
	f := newFakeSlack(t)
	buf := newSafeBuf()
	m := managerWithUser(f, buf, "U1")

	out, err := m.diagnostics("T1")
	if err != nil {
		t.Fatalf("diagnostics: %v", err)
	}
	caps, ok := out["caps"].(map[string]interface{})
	if !ok {
		t.Fatalf("caps = %+v", out["caps"])
	}
	if caps["dm_names"] != maxUserNames {
		t.Errorf("dm_names = %v, want %d", caps["dm_names"], maxUserNames)
	}
}
