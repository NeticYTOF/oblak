package main

// The stored session: what oblak needs to speak as the user, and nothing else.
// Written to %LOCALAPPDATA%\oblak\session\<team>.json, sealed with DPAPI.
// The sealing is real: session_crypto_windows.go does it, and a build without
// DPAPI refuses to store a session at all rather than write a token in the clear
// under a name that promises encryption. The comment here said the encryption
// was not wired months after it was.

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

// sessionDir is the folder the docs name. os.UserConfigDir is %APPDATA% on
// Windows - the roaming profile - so a workspace token saved through it lands in
// the part of the profile a domain or a backup tool copies between machines.
// %LOCALAPPDATA% is what architecture.md and backend.md both say, and it is what
// the UI's own files sit under. The fallback keeps a non-Windows build working.
func sessionDir() (string, error) {
	base := os.Getenv("LOCALAPPDATA")
	if base == "" {
		var err error
		base, err = os.UserConfigDir()
		if err != nil {
			return "", err
		}
	}
	dir := filepath.Join(base, "oblak", "session")
	if err := os.MkdirAll(dir, 0o700); err != nil {
		return "", err
	}
	return dir, nil
}

// validTeamID keeps a workspace id from becoming a path. Slack's ids are
// uppercase alphanumerics; a separator or a dot in one would write outside the
// session folder, and `oblak logout <id>` would delete a file oblak never made.
func validTeamID(teamID string) bool {
	if teamID == "" || len(teamID) > 64 {
		return false
	}
	for _, r := range teamID {
		switch {
		case r >= 'A' && r <= 'Z', r >= 'a' && r <= 'z', r >= '0' && r <= '9', r == '_', r == '-':
		default:
			return false
		}
	}
	return true
}

func sessionPath(teamID string) (string, error) {
	if !validTeamID(teamID) {
		return "", errors.New("team id is not a workspace id")
	}
	dir, err := sessionDir()
	if err != nil {
		return "", err
	}
	return filepath.Join(dir, teamID+".json"), nil
}

// loadAllSessions reads every stored session record. A record that cannot be
// read is skipped, not fatal: one bad file must not hide the others.
func loadAllSessions() []session {
	all, _ := loadSessionsReport()
	return all
}

// loadSessionsReport is loadAllSessions with the count of records it could not read. Without the
// count a corrupt or unreadable record is invisible: `session` answers an empty list and the
// person has no way to tell "never signed in" from "signed in, and the record will not open".
func loadSessionsReport() ([]session, int) {
	dir, err := sessionDir()
	if err != nil {
		return nil, 0
	}
	entries, err := os.ReadDir(dir)
	if err != nil {
		return nil, 0
	}
	skipped := 0
	out := make([]session, 0, len(entries))
	for _, e := range entries {
		if e.IsDir() || filepath.Ext(e.Name()) != ".json" {
			continue
		}
		sealed, err := os.ReadFile(filepath.Join(dir, e.Name()))
		if err != nil {
			skipped++
			continue
		}
		b, err := unprotect(sealed)
		if err != nil {
			skipped++
			continue
		}
		var s session
		if err := json.Unmarshal(b, &s); err != nil {
			skipped++
			continue
		}
		out = append(out, s)
	}
	return out, skipped
}

// saveSession writes one record, encrypted, replacing any earlier record for
// the same workspace. Written to a temporary file and renamed so a crash cannot
// leave half a session behind.
// sessionRecordUnreadable reports whether a record file exists for this workspace and will not
// open. `connect` says "no such workspace" for an id it cannot find among the readable records,
// which is misleading when the file is there and corrupt: the person did sign in, and the record
// will not open (review-log 329).
func sessionRecordUnreadable(teamID string) bool {
	p, err := sessionPath(teamID)
	if err != nil {
		return false
	}
	sealed, err := os.ReadFile(p)
	if err != nil {
		return false
	}
	b, err := unprotect(sealed)
	if err != nil {
		return true
	}
	var s session
	return json.Unmarshal(b, &s) != nil
}

// sessionRecordExists reports whether any record file is stored for this workspace.
func sessionRecordExists(teamID string) bool {
	p, err := sessionPath(teamID)
	if err != nil {
		return false
	}
	_, err = os.Stat(p)
	return err == nil
}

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
	if !validTeamID(teamID) {
		return errors.New("team id is not a workspace id")
	}
	p, err := sessionPath(teamID)
	if err != nil {
		return err
	}
	if err := os.Remove(p); err != nil && !os.IsNotExist(err) {
		return err
	}
	return nil
}
