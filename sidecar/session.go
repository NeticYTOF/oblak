package main

// The stored session: what oblak needs to speak as the user, and nothing else.
// Written to %LOCALAPPDATA%\oblak\session\<team>.json encrypted with DPAPI.
// The encryption itself is not wired yet; see docs/backend.md section 5.

import (
	"encoding/json"
	"errors"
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
		b, err := os.ReadFile(filepath.Join(dir, e.Name()))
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

var errNotImplemented = errors.New("not implemented yet")

func saveSession(s session) error {
	return errNotImplemented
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
