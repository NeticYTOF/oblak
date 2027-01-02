//go:build manager

package main

import (
	"errors"
	"net/http"
	"testing"
)

// A mutation with an empty id is a caller mistake, and the most damaging one this
// sidecar can make: an empty user id sent to conversations.kick, or an empty channel
// id to conversations.archive. Both used to reach Slack.
func TestMutationsRefuseEmptyIds(t *testing.T) {
	srv := muxServer(t, func(mux *http.ServeMux) {
		for _, path := range []string{"/api/conversations.kick", "/api/conversations.archive", "/api/conversations.invite"} {
			path := path
			mux.HandleFunc(path, func(w http.ResponseWriter, r *http.Request) {
				t.Errorf("%s was called with an empty id", path)
				w.Header().Set("Content-Type", "application/json")
				_, _ = w.Write([]byte(`{"ok":true}`))
			})
		}
	})
	m := managerWithURL(t, srv.URL, "U1")

	if err := m.kick("T1", "C1", ""); !errors.Is(err, errBadArgs) {
		t.Errorf("kick with no user err = %v", err)
	}
	if err := m.kick("T1", "", "U2"); !errors.Is(err, errBadArgs) {
		t.Errorf("kick with no channel err = %v", err)
	}
	if err := m.archiveChannel("T1", ""); !errors.Is(err, errBadArgs) {
		t.Errorf("archive with no channel err = %v", err)
	}
	if _, err := m.invite("T1", "", []string{"U2"}); !errors.Is(err, errBadArgs) {
		t.Errorf("invite with no channel err = %v", err)
	}
	if _, err := m.invite("T1", "C1", []string{"", ""}); err == nil {
		t.Error("an invite of nothing but blanks was accepted")
	}
}

// One blank or repeated row in a UI selection is not an error worth failing the whole
// invite for: the real people are still invited.
func TestInviteDropsBlanksAndRepeats(t *testing.T) {
	var invited string
	srv := muxServer(t, func(mux *http.ServeMux) {
		mux.HandleFunc("/api/conversations.invite", func(w http.ResponseWriter, r *http.Request) {
			_ = r.ParseForm()
			invited = r.Form.Get("users")
			w.Header().Set("Content-Type", "application/json")
			_, _ = w.Write([]byte(`{"ok":true}`))
		})
	})
	m := managerWithURL(t, srv.URL, "U1")

	got, err := m.invite("T1", "C1", []string{"U2", "", "U2", "U3"})
	if err != nil {
		t.Fatalf("invite: %v", err)
	}
	if got["invited"] != 2 {
		t.Errorf("invited = %v, want 2", got["invited"])
	}
	if invited != "U2,U3" {
		t.Errorf("users sent = %q, want U2,U3", invited)
	}
}

// The rest of the mutations check their ids the same way, so a blank row in a UI
// never becomes a Slack error that reads like a session problem.
func TestEveryMutationChecksItsIds(t *testing.T) {
	srv := muxServer(t, func(mux *http.ServeMux) {
		for _, path := range []string{
			"/api/chat.postMessage", "/api/chat.update", "/api/chat.delete",
			"/api/conversations.join", "/api/conversations.leave",
			"/api/conversations.rename", "/api/conversations.setTopic",
			"/api/pins.add", "/api/pins.remove",
		} {
			path := path
			mux.HandleFunc(path, func(w http.ResponseWriter, r *http.Request) {
				t.Errorf("%s was called with an empty id", path)
				w.Header().Set("Content-Type", "application/json")
				_, _ = w.Write([]byte(`{"ok":true}`))
			})
		}
	})
	m := managerWithURL(t, srv.URL, "U1")

	if _, err := m.send("T1", "", "hello", "", "", false); !errors.Is(err, errBadArgs) {
		t.Errorf("send with no channel err = %v", err)
	}
	if err := m.editMessage("T1", "", "1.0", "text"); !errors.Is(err, errBadArgs) {
		t.Errorf("edit with no channel err = %v", err)
	}
	if err := m.editMessage("T1", "C1", "", "text"); !errors.Is(err, errBadArgs) {
		t.Errorf("edit with no ts err = %v", err)
	}
	if err := m.deleteMessage("T1", "C1", ""); !errors.Is(err, errBadArgs) {
		t.Errorf("delete with no ts err = %v", err)
	}
	if err := m.joinChannel("T1", ""); !errors.Is(err, errBadArgs) {
		t.Errorf("join with no channel err = %v", err)
	}
	if err := m.leaveChannel("T1", ""); !errors.Is(err, errBadArgs) {
		t.Errorf("leave with no channel err = %v", err)
	}
	if err := m.renameChannel("T1", "", "newname"); !errors.Is(err, errBadArgs) {
		t.Errorf("rename with no channel err = %v", err)
	}
	if err := m.renameChannel("T1", "C1", "   "); !errors.Is(err, errBadArgs) {
		t.Errorf("rename to nothing err = %v", err)
	}
	if err := m.setTopic("T1", "", "topic"); !errors.Is(err, errBadArgs) {
		t.Errorf("topic with no channel err = %v", err)
	}
	if err := m.pin("T1", "C1", "", true); !errors.Is(err, errBadArgs) {
		t.Errorf("pin with no ts err = %v", err)
	}
}
