package main

// Files, both ways, without a Slack account: which links the session's cookie
// may be shown to, what a file name becomes before it is a path, where a second
// file of the same name goes, and the two size limits.

import (
	"context"
	"net/http"
	"net/http/httptest"
	"os"
	"path/filepath"
	"strings"
	"testing"
)

func aWorkspace(base string) *workspace {
	return &workspace{api: newAPI(base, "xoxc-a-token", "d=xoxd-a-cookie")}
}

func TestTheCookieGoesToSlacksOwnHostsAndNowhereElse(t *testing.T) {
	w := aWorkspace("https://acme.slack.com/api")

	for _, link := range []string{
		"https://slack.com/files-pri/T01-F01/x.png",
		"https://files.slack.com/files-pri/T01-F01/x.png",
		"https://acme.slack.com/api/files.info",
	} {
		if !w.trusted(link) {
			t.Errorf("%q was refused", link)
		}
	}
	for _, link := range []string{
		"http://files.slack.com/files-pri/T01-F01/x.png", // not https
		"https://notslack.com/x.png",
		"https://slack.com.evil.example/x.png",
		"https://evil.example/x.png",
		"://not a link",
	} {
		if w.trusted(link) {
			t.Errorf("%q was trusted", link)
		}
	}
}

func TestFetchRefusesALinkThatIsNotSlacksWithoutAsking(t *testing.T) {
	w := aWorkspace("https://acme.slack.com/api")

	_, err := w.fetch(context.Background(), "https://evil.example/x.png")
	if err == nil {
		t.Fatal("a link that is not Slack's was fetched")
	}
	if !said(err, "not_a_slack_file") {
		t.Fatalf("the refusal came back as %v", err)
	}
}

func TestFetchSendsTheCookieAndTheTokenToSlack(t *testing.T) {
	var gotCookie, gotAuth string
	srv := httptest.NewServer(http.HandlerFunc(func(rw http.ResponseWriter, r *http.Request) {
		gotCookie = r.Header.Get("Cookie")
		gotAuth = r.Header.Get("Authorization")
		_, _ = rw.Write([]byte("the bytes"))
	}))
	defer srv.Close()

	resp, err := aWorkspace(srv.URL+"/api").fetch(context.Background(), srv.URL+"/file")
	if err != nil {
		t.Fatalf("fetch: %v", err)
	}
	defer resp.Body.Close()

	if gotCookie != "d=xoxd-a-cookie" {
		t.Errorf("cookie = %q", gotCookie)
	}
	if gotAuth != "Bearer xoxc-a-token" {
		t.Errorf("authorization = %q", gotAuth)
	}
}

func TestFetchSaysWhatCameBackWhenItIsNotTheFile(t *testing.T) {
	srv := httptest.NewServer(http.HandlerFunc(func(rw http.ResponseWriter, r *http.Request) {
		http.Error(rw, "gone", http.StatusNotFound)
	}))
	defer srv.Close()

	_, err := aWorkspace(srv.URL+"/api").fetch(context.Background(), srv.URL+"/file")
	if err == nil {
		t.Fatal("a 404 came back as a file")
	}
	if !strings.Contains(err.Error(), "404") {
		t.Fatalf("the refusal does not say what came back: %v", err)
	}
}

func TestARedirectToAnotherHostLosesTheCookie(t *testing.T) {
	var elsewhereCookie, elsewhereAuth string
	elsewhere := httptest.NewServer(http.HandlerFunc(func(rw http.ResponseWriter, r *http.Request) {
		elsewhereCookie = r.Header.Get("Cookie")
		elsewhereAuth = r.Header.Get("Authorization")
		_, _ = rw.Write([]byte("the bytes"))
	}))
	defer elsewhere.Close()

	home := httptest.NewServer(http.HandlerFunc(func(rw http.ResponseWriter, r *http.Request) {
		http.Redirect(rw, r, elsewhere.URL+"/file", http.StatusFound)
	}))
	defer home.Close()

	resp, err := aWorkspace(home.URL+"/api").fetch(context.Background(), home.URL+"/file")
	if err != nil {
		t.Fatalf("fetch: %v", err)
	}
	defer resp.Body.Close()

	if elsewhereCookie != "" || elsewhereAuth != "" {
		t.Fatalf("the session went with the redirect: cookie %q, authorization %q", elsewhereCookie, elsewhereAuth)
	}
}

func TestAFileNameBecomesSomethingAPathCanBeMadeOf(t *testing.T) {
	for name, want := range map[string]string{
		"plan.md":               "plan.md",
		"a<b>c:d\"e/f\\g|h?i*j": "a_b_c_d_e_f_g_h_i_j",
		"  ..plan.md..  ":       "plan.md",
		"":                      "file",
		"CON":                   "_CON",
		"con.txt":               "_con.txt",
		"nul":                   "_nul",
	} {
		if got := plainName(name); got != want {
			t.Errorf("plainName(%q) = %q, wanted %q", name, got, want)
		}
	}
}

func TestALongFileNameKeepsItsExtension(t *testing.T) {
	got := plainName(strings.Repeat("a", 200) + ".png")

	if n := len([]rune(got)); n != 120 {
		t.Fatalf("%d runes, wanted 120", n)
	}
	if !strings.HasSuffix(got, ".png") {
		t.Fatalf("the extension was lost: %q", got[len(got)-8:])
	}
}

func TestASecondFileOfTheSameNameIsNumbered(t *testing.T) {
	dir := filepath.Join(t.TempDir(), "Downloads")

	first, err := place(dir, "plan.md")
	if err != nil {
		t.Fatalf("first: %v", err)
	}
	first.Close()
	second, err := place(dir, "plan.md")
	if err != nil {
		t.Fatalf("second: %v", err)
	}
	second.Close()

	if got := filepath.Base(second.Name()); got != "plan (1).md" {
		t.Fatalf("the second file is called %q", got)
	}
	if _, err := os.Stat(filepath.Join(dir, "plan.md")); err != nil {
		t.Fatalf("the first file is not there: %v", err)
	}
}

func TestAResponseOverTheLimitIsRefusedRatherThanRead(t *testing.T) {
	srv := httptest.NewServer(http.HandlerFunc(func(rw http.ResponseWriter, r *http.Request) {
		rw.Header().Set("Content-Type", "application/json")
		_, _ = rw.Write([]byte(`{"ok":true,"padding":"`))
		_, _ = rw.Write([]byte(strings.Repeat("a", maxResponseBytes)))
		_, _ = rw.Write([]byte(`"}`))
	}))
	defer srv.Close()

	err := newAPI(srv.URL+"/api/", "xoxc-a-token", "d=xoxd-a-cookie").
		call(context.Background(), "auth.test", nil, nil)
	if err == nil {
		t.Fatal("a response over the limit was read as an answer")
	}
	if !strings.Contains(err.Error(), "response over") {
		t.Fatalf("the refusal does not name the limit: %v", err)
	}
}
