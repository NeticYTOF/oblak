package main

import (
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
