package main

// The stored session: what oblak needs to speak as the user, and nothing else.
// Written to %APPDATA%\oblak\session\<team>.json encrypted with DPAPI, through
// crypt32 directly (session_crypto_windows.go). On a machine that is not Windows it
// refuses rather than writing a secret in the clear; see docs/backend.md section 5.

import (
	"encoding/json"
	"os"
	"path/filepath"
)

const version = "0.1.0"

type session struct {
	TeamID     string `json:"team_id"`
	TeamName   string `json:"team_name"`
	TeamDomain string `json:"team_domain"`
	APIBase    string `json:"api_base"`
	UserID     string `json:"user_id"`
	UserName   string `json:"user_name"`
	Token      string `json:"token"`  // xoxc-…
	Cookie     string `json:"cookie"` // d=xoxd-…
	CreatedAt  int64  `json:"created_at"`

	sockets string // where its socket is, when that is not Slack's
}

func (s session) socketBase() string {
	if s.sockets != "" {
		return s.sockets
	}
	return wsBase
}

func sessionDir() (string, error) {
	base, err := os.UserConfigDir()
	if err != nil {
		return "", err
	}
	dir := filepath.Join(base, "oblak", "session")
	if err := os.MkdirAll(dir, 0o700); err != nil {
		return "", err
	}
	return dir, nil
}

func sessionPath(teamID string) (string, error) {
	dir, err := sessionDir()
	if err != nil {
		return "", err
	}
	return filepath.Join(dir, teamID+".json"), nil
}

// loadAllSessions reads every stored session record. A record that cannot be
// read is skipped, not fatal: one bad file must not hide the others.
func loadAllSessions() []session {
	dir, err := sessionDir()
	if err != nil {
		return nil
	}
	entries, err := os.ReadDir(dir)
	if err != nil {
		return nil
	}
	out := make([]session, 0, len(entries))
	for _, e := range entries {
		if e.IsDir() || filepath.Ext(e.Name()) != ".json" {
			continue
		}
		sealed, err := os.ReadFile(filepath.Join(dir, e.Name()))
		if err != nil {
			continue
		}
		b, err := unprotect(sealed)
		if err != nil {
			continue
		}
		var s session
		if err := json.Unmarshal(b, &s); err != nil {
			continue
		}
		out = append(out, s)
	}
	return out
}

// saveSession writes one record, encrypted, replacing any earlier record for
// the same workspace. Written to a temporary file and renamed so a crash cannot
// leave half a session behind.
func saveSession(s session) error {
	p, err := sessionPath(s.TeamID)
	if err != nil {
		return err
	}
	plain, err := json.Marshal(s)
	if err != nil {
		return err
	}
	sealed, err := protect(plain)
	if err != nil {
		return err
	}
	tmp := p + ".tmp"
	if err := os.WriteFile(tmp, sealed, 0o600); err != nil {
		return err
	}
	return os.Rename(tmp, p)
}

func deleteSession(teamID string) error {
	p, err := sessionPath(teamID)
	if err != nil {
		return err
	}
	if err := os.Remove(p); err != nil && !os.IsNotExist(err) {
		return err
	}
	return nil
}
