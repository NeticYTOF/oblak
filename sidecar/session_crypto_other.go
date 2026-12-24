//go:build !windows

package main

import "errors"

// On anything that is not Windows there is no DPAPI, and oblak does not claim
// to protect a session there. It refuses rather than writing a secret in the
// clear under a name that promises encryption.

var errNoDPAPI = errors.New("session encryption is windows-only")

func protect([]byte) ([]byte, error)   { return nil, errNoDPAPI }
func unprotect([]byte) ([]byte, error) { return nil, errNoDPAPI }
