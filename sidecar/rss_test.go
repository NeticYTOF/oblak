package main

import "testing"

// 10.16 asks for the sidecar's own RSS and only the OS knows it, so this test cannot say what the
// number should be. It says what has to be true of any real answer - a running process holds
// memory, and not an absurd amount of it - and then that the diagnostics reply carries it.
func TestRSSIsTheProcessesOwnWorkingSet(t *testing.T) {
	kb, ok := rssKB()
	if !ok {
		t.Skip("no resident-set call on this platform")
	}
	if kb < 1024 {
		t.Errorf("rss = %d KB, want at least a megabyte for a running process", kb)
	}
	if kb > 8*1024*1024 {
		t.Errorf("rss = %d KB, want less than 8 GB", kb)
	}
	f := newFakeSlack(t)
	buf := newSafeBuf()
	m := managerWithUser(f, buf, "U1")
	got, err := m.diagnostics("T1")
	if err != nil {
		t.Fatalf("diagnostics: %v", err)
	}
	if v, ok := got["rss_sidecar"].(uint64); !ok || v == 0 {
		t.Errorf("rss_sidecar = %v (%T), want kilobytes", got["rss_sidecar"], got["rss_sidecar"])
	}
	// An idle workspace is a process too, and the question "why is it slow" is asked about both.
	idle, err := m.diagnostics("T404")
	if err != nil {
		t.Fatalf("diagnostics for an unknown workspace: %v", err)
	}
	if v, ok := idle["rss_sidecar"].(uint64); !ok || v == 0 {
		t.Errorf("rss_sidecar on an idle workspace = %v, want kilobytes", idle["rss_sidecar"])
	}
}
