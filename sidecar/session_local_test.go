package main

import (
	"errors"
	"os"
	"path/filepath"
	"strings"
	"testing"
)

// The docs put the session under %LOCALAPPDATA%. os.UserConfigDir is %APPDATA%
// on Windows, which is the roaming profile, so the two disagreed.
func TestSessionDirIsLocalAppData(t *testing.T) {
	base := t.TempDir()
	t.Setenv("LOCALAPPDATA", base)
	dir, err := sessionDir()
	if err != nil {
		t.Fatalf("session dir: %v", err)
	}
	want := filepath.Join(base, "oblak", "session")
	if dir != want {
		t.Errorf("dir = %q, want %q", dir, want)
	}
	if fi, err := os.Stat(dir); err != nil || !fi.IsDir() {
		t.Errorf("dir was not created: %v", err)
	}
}

// A workspace whose record will not open is not "no such workspace": the person did sign in, and
// telling them the workspace does not exist sends them looking for the wrong problem.
func TestConnectSaysWhenTheRecordWillNotOpen(t *testing.T) {
	base := t.TempDir()
	t.Setenv("LOCALAPPDATA", base)
	dir, err := sessionDir()
	if err != nil {
		t.Fatalf("session dir: %v", err)
	}
	if err := os.WriteFile(filepath.Join(dir, "T-BAD.json"), []byte("not a sealed record"), 0o600); err != nil {
		t.Fatalf("write: %v", err)
	}
	m := managerWith(newFakeSlack(t), newSafeBuf())
	m.sessions = map[string]*live{}
	if err := m.connect("T-BAD"); !errors.Is(err, errUnreadableSession) {
		t.Fatalf("connect on an unreadable record answered %v, want errUnreadableSession", err)
	}
	if err := m.connect("T-NONE"); !errors.Is(err, errNoSuchWorkspace) {
		t.Fatalf("connect on a workspace with no record answered %v, want errNoSuchWorkspace", err)
	}
}

// A record that will not open is counted, not silently dropped: an empty list with no reason is
// indistinguishable from never having signed in.
func TestAnUnreadableRecordIsCounted(t *testing.T) {
	base := t.TempDir()
	t.Setenv("LOCALAPPDATA", base)
	dir, err := sessionDir()
	if err != nil {
		t.Fatalf("session dir: %v", err)
	}
	if err := saveSession(session{TeamID: "T1", Token: "xoxc-t", Cookie: "d=c"}); err != nil {
		t.Fatalf("save: %v", err)
	}
	if err := os.WriteFile(filepath.Join(dir, "T2.json"), []byte("not a sealed record"), 0o600); err != nil {
		t.Fatalf("write: %v", err)
	}
	records, unreadable := loadSessionsReport()
	if len(records) != 1 || records[0].TeamID != "T1" {
		t.Fatalf("records = %v, want the one good record", records)
	}
	if unreadable != 1 {
		t.Fatalf("unreadable = %d, want 1", unreadable)
	}
}

// A workspace id from a command line must not be able to name a path.
func TestSessionPathRefusesATraversalID(t *testing.T) {
	base := t.TempDir()
	t.Setenv("LOCALAPPDATA", base)
	for _, id := range []string{`..\..\evil`, `../evil`, `T1/../../evil`, "", `T1.json`} {
		if _, err := sessionPath(id); err == nil {
			t.Errorf("sessionPath(%q) accepted it", id)
		}
		if err := deleteSession(id); err == nil {
			t.Errorf("deleteSession(%q) accepted it", id)
		}
	}
	if _, err := sessionPath("T1"); err != nil {
		t.Errorf("a real id was refused: %v", err)
	}
	if err := deleteSession("T1"); err != nil {
		t.Errorf("delete of a missing real id should be a no-op: %v", err)
	}
	if strings.ContainsAny(base, "..") {
		t.Skip()
	}
}
