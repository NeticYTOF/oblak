//go:build windows

package main

// The session is sealed with the current user's key through DPAPI. These hold
// the two things that matter: what comes back is what went in, and what is on
// disk is not it.

import (
	"bytes"
	"strings"
	"testing"
)

func TestWhatWasSealedComesBackWhole(t *testing.T) {
	plain := []byte(`{"team_id":"T01","token":"xoxc-a-secret-token"}`)

	sealed, err := protect(plain)
	if err != nil {
		t.Fatalf("protect: %v", err)
	}
	if bytes.Contains(sealed, plain) {
		t.Fatal("the sealed bytes contain the plaintext")
	}
	if strings.Contains(string(sealed), "xoxc-a-secret-token") {
		t.Fatal("the token is in the sealed bytes")
	}

	back, err := unprotect(sealed)
	if err != nil {
		t.Fatalf("unprotect: %v", err)
	}
	if !bytes.Equal(back, plain) {
		t.Fatalf("came back as %q, wanted %q", back, plain)
	}
}

func TestNothingToSealIsRefused(t *testing.T) {
	if _, err := protect(nil); err == nil {
		t.Fatal("nothing at all was sealed")
	}
	if _, err := unprotect(nil); err == nil {
		t.Fatal("nothing at all was unsealed")
	}
}

func TestBytesThatWereNotSealedHereAreRefused(t *testing.T) {
	if _, err := unprotect([]byte("this was never sealed by dpapi")); err == nil {
		t.Fatal("bytes that were never sealed were unsealed")
	}
}

func TestTwoPayloadsAreSealedAndOpenedApartFromEachOther(t *testing.T) {
	first := []byte(`{"team_id":"T01","token":"xoxc-first"}`)
	second := []byte(`{"team_id":"T02","token":"xoxc-second"}`)

	sealedFirst, err := protect(first)
	if err != nil {
		t.Fatalf("protect first: %v", err)
	}
	sealedSecond, err := protect(second)
	if err != nil {
		t.Fatalf("protect second: %v", err)
	}

	backFirst, err := unprotect(sealedFirst)
	if err != nil {
		t.Fatalf("unprotect first: %v", err)
	}
	backSecond, err := unprotect(sealedSecond)
	if err != nil {
		t.Fatalf("unprotect second: %v", err)
	}
	if !bytes.Equal(backFirst, first) {
		t.Fatalf("the first came back as %q", backFirst)
	}
	if !bytes.Equal(backSecond, second) {
		t.Fatalf("the second came back as %q", backSecond)
	}
}

func TestASealedBlobWithOneByteChangedIsRefused(t *testing.T) {
	sealed, err := protect([]byte(`{"team_id":"T01","token":"xoxc-a-token"}`))
	if err != nil {
		t.Fatalf("protect: %v", err)
	}

	broken := append([]byte(nil), sealed...)
	broken[len(broken)/2] ^= 0x01

	if _, err := unprotect(broken); err == nil {
		t.Fatal("a sealed blob with a changed byte was opened anyway")
	}
}
