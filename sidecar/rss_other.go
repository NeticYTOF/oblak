//go:build !windows

package main

// rssKB has no answer off Windows, where this sidecar does not run: 10.16 asks for the resident
// set, and the field is left out of the diagnostics reply rather than reported as zero.
func rssKB() (uint64, bool) {
	return 0, false
}
