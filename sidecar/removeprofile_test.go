package main

import (
	"errors"
	"testing"
	"time"
)

// A profile the browser's children still hold open must be retried, not given up
// on: the folder holds a live slack session.
func TestRemoveProfileRetriesWhileTheBrowserLetsGo(t *testing.T) {
	fails := 3
	var slept int
	err := removeProfileWith("/tmp/x", func(string) error {
		if fails > 0 {
			fails--
			return errors.New("in use")
		}
		return nil
	}, func(time.Duration) { slept++ })
	if err != nil {
		t.Fatalf("err = %v, want success after the retries", err)
	}
	if slept != 3 {
		t.Errorf("slept %d times, want 3", slept)
	}
}

// When it really cannot delete the profile, it says so instead of pretending.
func TestRemoveProfileReportsFailure(t *testing.T) {
	var slept int
	err := removeProfileWith("/tmp/x", func(string) error {
		return errors.New("in use")
	}, func(time.Duration) { slept++ })
	if err == nil {
		t.Fatal("a profile that could not be deleted reported success")
	}
	if slept != 20 {
		t.Errorf("tried %d times, want 20", slept)
	}
}
