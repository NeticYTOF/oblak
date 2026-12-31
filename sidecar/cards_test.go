package main

// The six commands whose answers fill a card. Each is asked through the whole
// way - a command line in, the fake workspace in the middle, a reply out - and
// what is held is the key the card reads, because a card with the wrong key
// under it draws nothing and says nothing about why.

import (
	"encoding/json"
	"os"
	"path/filepath"
	"testing"
)

func aConnectedRig(t *testing.T) *rig {
	t.Helper()
	r, _ := newRig(t)
	r.must("session", obj{}, nil)
	r.connect()
	return r
}

func TestTheCardCommandsAnswerUnderTheKeyTheirCardReads(t *testing.T) {
	r := aConnectedRig(t)

	for _, want := range []struct {
		cmd  string
		args obj
		key  string
	}{
		{"pins", obj{"channel_id": "C1"}, "found"},
		{"files", obj{"channel_id": "C1"}, "files"},
		{"bookmarks", obj{"channel_id": "C1"}, "bookmarks"},
		{"reminders", obj{}, "reminders"},
		{"scheduled", obj{}, "scheduled"},
	} {
		var got map[string]json.RawMessage
		r.must(want.cmd, want.args, &got)
		if _, ok := got[want.key]; !ok {
			t.Errorf("%s answered without %q: %v", want.cmd, want.key, got)
		}
	}
}

func TestASearchSaysWhatItFoundAndHowManyAndWhichPage(t *testing.T) {
	r := aConnectedRig(t)

	var got struct {
		Found []wireMessage `json:"found"`
		Total int           `json:"total"`
		Page  int           `json:"page"`
	}
	r.must("search", obj{"query": "the"}, &got)

	if got.Page != 1 {
		t.Errorf("the first page of a search is page %d", got.Page)
	}
	if got.Total < len(got.Found) {
		t.Errorf("%d found but a total of %d", len(got.Found), got.Total)
	}
}

func TestASearchForFilesAnswersWithFiles(t *testing.T) {
	r := aConnectedRig(t)

	var got map[string]json.RawMessage
	r.must("search", obj{"query": "notes", "kind": "files"}, &got)

	if _, ok := got["files"]; !ok {
		t.Fatalf("a file search answered without files: %v", got)
	}
	if _, wrong := got["found"]; wrong {
		t.Errorf("a file search answered with messages as well: %v", got)
	}
}

func TestUploadCarriesTheBytesToTheUrlItWasGivenAndThenListsTheFile(t *testing.T) {
	r := aConnectedRig(t)

	path := filepath.Join(t.TempDir(), "note.txt")
	content := []byte("the bytes of the note")
	if err := os.WriteFile(path, content, 0o600); err != nil {
		t.Fatalf("write: %v", err)
	}

	var answered map[string]json.RawMessage
	r.must("upload", obj{"channel_id": "C1", "paths": []string{path}, "text": "here it is"}, &answered)

	// the file the sidecar asked about, sent, and completed is now in the channel
	// with the size of the bytes that arrived - which only holds if they did
	// a file in a channel comes with who put it there and when, because the card draws
	// those too: the wrapper is the shape, not an accident
	var files struct {
		Files []struct {
			File wireFile `json:"file"`
		} `json:"files"`
	}
	r.must("files", obj{"channel_id": "C1"}, &files)

	for _, f := range files.Files {
		if f.File.Name == "note.txt" {
			if f.File.Bytes != int64(len(content)) {
				t.Fatalf("%q arrived as %d bytes, wanted %d", f.File.Name, f.File.Bytes, len(content))
			}
			return
		}
	}
	t.Fatalf("the uploaded file is not in the channel: %+v", files.Files)
}
