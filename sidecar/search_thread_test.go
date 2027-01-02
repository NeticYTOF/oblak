//go:build manager

package main

import (
	"net/http"
	"testing"
)

const searchThreadMessages = `{"ok":true,"messages":{"total":4,"matches":[
	{"ts":"5.0","text":"field","thread_ts":"1.0","permalink":"https://x/archives/C1/p5"},
	{"ts":"6.0","text":"link","permalink":"https://x/archives/C1/p6?thread_ts=2.0&cid=C1"},
	{"ts":"7.0","text":"top","permalink":"https://x/archives/C1/p7"},
	{"ts":"8.0","text":"root","thread_ts":"8.0","permalink":"https://x/archives/C1/p8?thread_ts=8.0"}]}}`

const searchThreadFiles = `{"ok":true,"files":{"total":4,"matches":[
	{"id":"F1","name":"reply","shares":{"public":{"C1":[{"ts":"5.0","thread_ts":"1.0"}]}}},
	{"id":"F2","name":"private reply","shares":{"private":{"G1":[{"ts":"6.0","thread_ts":"2.0"}]}}},
	{"id":"F3","name":"top","shares":{"public":{"C1":[{"ts":"7.0"}]}}},
	{"id":"F4","name":"no shares"},
	{"id":"F7","name":"empty shares","shares":[]},
	{"id":"F5","name":"newest share wins","shares":{"public":{"C1":[{"ts":"5.0","thread_ts":"1.0"}],"C2":[{"ts":"9.0","thread_ts":"3.0"}]}}},
	{"id":"F6","name":"root","shares":{"public":{"C1":[{"ts":"8.0","thread_ts":"8.0"}]}}}]}}`

// checkThreads runs one search line and compares thread_ts row by row. The key
// is always there; empty means the result is not a reply.
func checkThreads(t *testing.T, line, rowsKey, nameKey string, want map[string]string) {
	t.Helper()
	srv := muxServer(t, func(mux *http.ServeMux) {
		mux.HandleFunc("/api/search.messages", func(w http.ResponseWriter, r *http.Request) {
			writeJSON(w, searchThreadMessages)
		})
		mux.HandleFunc("/api/search.files", func(w http.ResponseWriter, r *http.Request) {
			writeJSON(w, searchThreadFiles)
		})
	})
	s, buf := serverWith(t, srv, "U1")
	got := runLines(t, s, buf, line)
	data, _ := got[1]["data"].(map[string]interface{})
	rows, _ := data[rowsKey].([]interface{})
	if len(rows) != len(want) {
		t.Fatalf("rows = %v, want %d", got[1], len(want))
	}
	for _, r := range rows {
		row := r.(map[string]interface{})
		name := row[nameKey].(string)
		if ts, ok := row["thread_ts"].(string); !ok || ts != want[name] {
			t.Errorf("%s: thread_ts = %v, want %q", name, row["thread_ts"], want[name])
		}
	}
}

func TestSearchMatchCarriesItsThread(t *testing.T) {
	checkThreads(t, `{"kind":"cmd","id":1,"cmd":"search","args":{"team_id":"T1","query":"x"}}`, "results", "text",
		map[string]string{"field": "1.0", "link": "2.0", "top": "", "root": ""})
}

func TestFileSearchCarriesItsThread(t *testing.T) {
	checkThreads(t, `{"kind":"cmd","id":1,"cmd":"search_files","args":{"team_id":"T1","query":"x"}}`, "files", "name",
		map[string]string{"reply": "1.0", "private reply": "2.0", "top": "", "no shares": "", "empty shares": "", "newest share wins": "3.0", "root": ""})
}
