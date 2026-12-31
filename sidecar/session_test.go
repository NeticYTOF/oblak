package main

// Stored sessions: one record per workspace, written encrypted, read back
// whole, and one unreadable file never hiding the others. Every test points
// the session directory at a temporary one, so his own sessions are never read
// or written.

import (
	"os"
	"path/filepath"
	"runtime"
	"strings"
	"testing"
)

// tempSessions points os.UserConfigDir at a directory of this test's own.
func tempSessions(t *testing.T) string {
	t.Helper()
	if runtime.GOOS != "windows" {
		t.Skip("there is no dpapi off windows, and saveSession refuses there")
	}
	dir := t.TempDir()
	t.Setenv("AppData", dir) // what os.UserConfigDir reads on windows
	return filepath.Join(dir, "oblak", "session")
}

func aSession(team, token string) session {
	return session{
		TeamID: team, TeamName: "acme", TeamDomain: "acme", APIBase: "https://acme.slack.com/api",
		UserID: "U01", UserName: "aarav", Token: token, Cookie: "d=xoxd-a-cookie", CreatedAt: 1700000000,
	}
}

func TestASavedSessionComesBackWhole(t *testing.T) {
	tempSessions(t)
	saved := aSession("T01", "xoxc-a-token")

	if err := saveSession(saved); err != nil {
		t.Fatalf("save: %v", err)
	}
	got := loadAllSessions()
	if len(got) != 1 {
		t.Fatalf("loaded %d sessions, wanted 1", len(got))
	}
	if got[0] != saved {
		t.Fatalf("loaded %+v, wanted %+v", got[0], saved)
	}
}

func TestASavedSessionIsNotTheTokenInTheClear(t *testing.T) {
	dir := tempSessions(t)
	if err := saveSession(aSession("T01", "xoxc-a-secret-token")); err != nil {
		t.Fatalf("save: %v", err)
	}

	raw, err := os.ReadFile(filepath.Join(dir, "T01.json"))
	if err != nil {
		t.Fatalf("read: %v", err)
	}
	if len(raw) == 0 {
		t.Fatal("the record is empty")
	}
	for _, secret := range []string{"xoxc-a-secret-token", "xoxd-a-cookie"} {
		if strings.Contains(string(raw), secret) {
			t.Fatalf("%q is in the file in the clear", secret)
		}
	}
}

func TestSavingTheSameWorkspaceTwiceKeepsOneRecordAndTheNewToken(t *testing.T) {
	dir := tempSessions(t)
	if err := saveSession(aSession("T01", "xoxc-first")); err != nil {
		t.Fatalf("save: %v", err)
	}
	if err := saveSession(aSession("T01", "xoxc-second")); err != nil {
		t.Fatalf("save again: %v", err)
	}

	entries, err := os.ReadDir(dir)
	if err != nil {
		t.Fatalf("readdir: %v", err)
	}
	if len(entries) != 1 {
		t.Fatalf("%d records on disk, wanted 1", len(entries))
	}
	got := loadAllSessions()
	if len(got) != 1 || got[0].Token != "xoxc-second" {
		t.Fatalf("loaded %+v", got)
	}
}

func TestSavingLeavesNoTemporaryFileBehind(t *testing.T) {
	dir := tempSessions(t)
	if err := saveSession(aSession("T01", "xoxc-a-token")); err != nil {
		t.Fatalf("save: %v", err)
	}

	entries, err := os.ReadDir(dir)
	if err != nil {
		t.Fatalf("readdir: %v", err)
	}
	for _, e := range entries {
		if strings.HasSuffix(e.Name(), ".tmp") {
			t.Fatalf("%q was left behind", e.Name())
		}
	}
}

func TestDeletingASessionRemovesItAndSaysNothingWhenItIsNotThere(t *testing.T) {
	tempSessions(t)
	if err := saveSession(aSession("T01", "xoxc-a-token")); err != nil {
		t.Fatalf("save: %v", err)
	}
	if err := deleteSession("T01"); err != nil {
		t.Fatalf("delete: %v", err)
	}
	if got := loadAllSessions(); len(got) != 0 {
		t.Fatalf("a deleted session came back: %+v", got)
	}
	if err := deleteSession("T01"); err != nil {
		t.Fatalf("deleting a session that is not there failed: %v", err)
	}
}

func TestOneUnreadableRecordDoesNotHideTheOthers(t *testing.T) {
	dir := tempSessions(t)
	if err := saveSession(aSession("T01", "xoxc-a-token")); err != nil {
		t.Fatalf("save: %v", err)
	}
	if err := os.WriteFile(filepath.Join(dir, "T02.json"), []byte("not a sealed session"), 0o600); err != nil {
		t.Fatalf("write the bad record: %v", err)
	}

	got := loadAllSessions()
	if len(got) != 1 || got[0].TeamID != "T01" {
		t.Fatalf("loaded %+v, wanted only T01", got)
	}
}

func TestAFileThatIsNotARecordIsNotLoaded(t *testing.T) {
	dir := tempSessions(t)
	if err := saveSession(aSession("T01", "xoxc-a-token")); err != nil {
		t.Fatalf("save: %v", err)
	}
	if err := os.WriteFile(filepath.Join(dir, "notes.txt"), []byte("x"), 0o600); err != nil {
		t.Fatalf("write: %v", err)
	}
	if err := os.MkdirAll(filepath.Join(dir, "sub"), 0o700); err != nil {
		t.Fatalf("mkdir: %v", err)
	}

	if got := loadAllSessions(); len(got) != 1 {
		t.Fatalf("loaded %d sessions, wanted only the record: %+v", len(got), got)
	}
}

func TestNoSessionsAtAllIsAnEmptyList(t *testing.T) {
	tempSessions(t)
	if got := loadAllSessions(); len(got) != 0 {
		t.Fatalf("loaded %+v from a directory that does not exist yet", got)
	}
}

func TestTwoWorkspacesAreTwoFilesAndBothComeBack(t *testing.T) {
	dir := tempSessions(t)
	if err := saveSession(aSession("T01", "xoxc-first")); err != nil {
		t.Fatalf("save first: %v", err)
	}
	if err := saveSession(aSession("T02", "xoxc-second")); err != nil {
		t.Fatalf("save second: %v", err)
	}

	entries, err := os.ReadDir(dir)
	if err != nil {
		t.Fatalf("readdir: %v", err)
	}
	if len(entries) != 2 {
		t.Fatalf("%d records on disk, wanted 2", len(entries))
	}

	got := loadAllSessions()
	if len(got) != 2 {
		t.Fatalf("loaded %d sessions, wanted 2", len(got))
	}
	byTeam := map[string]string{}
	for _, s := range got {
		byTeam[s.TeamID] = s.Token
	}
	if byTeam["T01"] != "xoxc-first" || byTeam["T02"] != "xoxc-second" {
		t.Fatalf("loaded %v", byTeam)
	}
}
