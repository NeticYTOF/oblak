package main

import (
	"os"
	"path/filepath"
	"strings"
	"testing"
)

func resetLogForTest(t *testing.T) {
	t.Helper()
	logMu.Lock()
	if logOut != nil {
		_ = logOut.Close()
	}
	logOut, logTried = nil, false
	logMu.Unlock()
	t.Cleanup(func() {
		logMu.Lock()
		if logOut != nil {
			_ = logOut.Close()
		}
		logOut, logTried = nil, false
		logMu.Unlock()
	})
}

// Nothing is written unless the process was asked to keep a log.
func TestNoLogUnlessAsked(t *testing.T) {
	base := t.TempDir()
	// after TempDir, so this cleanup runs first and the file is closed before
	// the folder is deleted
	resetLogForTest(t)
	t.Setenv("LOCALAPPDATA", base)
	t.Setenv(logEnv, "")

	logf("this should go nowhere")
	if _, err := os.Stat(filepath.Join(base, "oblak", "log")); !os.IsNotExist(err) {
		t.Errorf("a log directory appeared without being asked for: %v", err)
	}
}

// With the switch on, a line reaches the file the architecture page names.
func TestTheLogGoesWhereThePageSays(t *testing.T) {
	base := t.TempDir()
	// after TempDir, so this cleanup runs first and the file is closed before
	// the folder is deleted
	resetLogForTest(t)
	t.Setenv("LOCALAPPDATA", base)
	t.Setenv(logEnv, "1")

	logf("connected %s", "T1")

	path := filepath.Join(base, "oblak", "log", logName)
	b, err := os.ReadFile(path)
	if err != nil {
		t.Fatalf("no log at %s: %v", path, err)
	}
	if !strings.Contains(string(b), "connected T1") {
		t.Errorf("log = %q", string(b))
	}
}

// A full log is rotated, not appended to forever: the folder holds two files at
// most, whatever the client does.
func TestTheLogRotatesOnceAndStaysSmall(t *testing.T) {
	base := t.TempDir()
	// after TempDir, so this cleanup runs first and the file is closed before
	// the folder is deleted
	resetLogForTest(t)
	t.Setenv("LOCALAPPDATA", base)
	t.Setenv(logEnv, "1")
	dir := filepath.Join(base, "oblak", "log")
	if err := os.MkdirAll(dir, 0o700); err != nil {
		t.Fatal(err)
	}
	path := filepath.Join(dir, logName)
	if err := os.WriteFile(path, make([]byte, logMaxBytes+1), 0o600); err != nil {
		t.Fatal(err)
	}

	logf("after rotation")

	if _, err := os.Stat(path + ".1"); err != nil {
		t.Errorf("the full log was not rotated: %v", err)
	}
	st, err := os.Stat(path)
	if err != nil {
		t.Fatal(err)
	}
	if st.Size() > 4096 {
		t.Errorf("the new log is %d bytes", st.Size())
	}
}
