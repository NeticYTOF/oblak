package main

// The sidecar's log: opt-in, capped, and the folder architecture.md names.
//
// Off unless OBLAK_LOG=1. The sidecar's job is to stay small and quiet, and a log
// nobody asked for is disk the person did not choose to spend. What it records is
// what a report needs and nothing the person wrote: panics, session state changes
// and start-up, never message text, tokens or file paths from Slack.

import (
	"fmt"
	"os"
	"path/filepath"
	"sync"
	"time"
)

const (
	logEnv      = "OBLAK_LOG"
	logMaxBytes = 1 << 20 // one generation, then the oldest is dropped
	logName     = "sidecar.log"
)

var (
	logMu    sync.Mutex
	logOut   *os.File
	logTried bool
)

// logEnabled reports whether this process was asked to keep a log.
func logEnabled() bool { return os.Getenv(logEnv) == "1" }

// logDir is %LOCALAPPDATA%\oblak\log, the folder the architecture page names.
func logDir() (string, error) {
	base := os.Getenv("LOCALAPPDATA")
	if base == "" {
		var err error
		base, err = os.UserConfigDir()
		if err != nil {
			return "", err
		}
	}
	dir := filepath.Join(base, "oblak", "log")
	if err := os.MkdirAll(dir, 0o700); err != nil {
		return "", err
	}
	return dir, nil
}

// openLog opens the log once per process, rotating first if the last one is full.
func openLog() *os.File {
	if logTried {
		return logOut
	}
	logTried = true
	if !logEnabled() {
		return nil
	}
	dir, err := logDir()
	if err != nil {
		return nil
	}
	path := filepath.Join(dir, logName)
	if st, err := os.Stat(path); err == nil && st.Size() > logMaxBytes {
		// One generation: the previous log is replaced, so the folder cannot grow
		// past two files no matter how long the client runs.
		_ = os.Remove(path + ".1")
		_ = os.Rename(path, path+".1")
	}
	f, err := os.OpenFile(path, os.O_CREATE|os.O_WRONLY|os.O_APPEND, 0o600)
	if err != nil {
		return nil
	}
	logOut = f
	return logOut
}

// logf writes one line. It never panics and never blocks the caller on an error:
// a log that breaks the client is worse than no log.
func logf(format string, args ...interface{}) {
	if !logEnabled() {
		return
	}
	logMu.Lock()
	defer logMu.Unlock()
	f := openLog()
	if f == nil {
		return
	}
	line := fmt.Sprintf(format, args...)
	_, _ = fmt.Fprintf(f, "%s %s\n", time.Now().Format(time.RFC3339), line)
}
