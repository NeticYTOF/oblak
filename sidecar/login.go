package main

// Login: open a real browser window with a throwaway profile, let the person
// sign in on Slack's own page, then take the session out of that profile and
// close it.
//
// The boundary is deliberate: this code creates the profile, launches the
// browser and waits. It never types a credential, never touches the person's own
// browser profile, and never signs in on their behalf. See docs/backend.md.

import (
	"bufio"
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"net/http"
	"os"
	"os/exec"
	"path/filepath"
	"strings"
	"time"

	"github.com/gorilla/websocket"
)

const slackStartURL = "https://app.slack.com/client"

// browsers lists the executables we are willing to launch, in order. Only real
// Chromium-family browsers: CDP is the whole mechanism.
func browserCandidates() []string {
	programFiles := os.Getenv("ProgramFiles")
	programFilesX86 := os.Getenv("ProgramFiles(x86)")
	localAppData := os.Getenv("LOCALAPPDATA")
	return []string{
		filepath.Join(programFilesX86, `Microsoft\Edge\Application\msedge.exe`),
		filepath.Join(programFiles, `Microsoft\Edge\Application\msedge.exe`),
		filepath.Join(programFiles, `Google\Chrome\Application\chrome.exe`),
		filepath.Join(programFilesX86, `Google\Chrome\Application\chrome.exe`),
		filepath.Join(localAppData, `Google\Chrome\Application\chrome.exe`),
	}
}

func findBrowser() (string, error) {
	for _, p := range browserCandidates() {
		if p == "" {
			continue
		}
		if st, err := os.Stat(p); err == nil && !st.IsDir() {
			return p, nil
		}
	}
	return "", errors.New("no chromium-family browser found (Edge or Chrome)")
}

type loginSession struct {
	profile string
	cmd     *exec.Cmd
	port    int
	// say is how a failure after the command has answered still reaches the person. The
	// profile delete is the one that matters: it runs on every path out of runLogin, and a
	// message on stderr is a message behind the interface.
	say func(string)
}

// startLogin creates a throwaway profile and opens the browser at Slack's login
// page. It returns as soon as the browser is up; the person signs in themselves.
func startLogin() (*loginSession, error) {
	browser, err := findBrowser()
	if err != nil {
		return nil, err
	}
	profile, err := os.MkdirTemp("", "oblak-login-")
	if err != nil {
		return nil, err
	}

	args := []string{
		"--user-data-dir=" + profile,
		"--remote-debugging-port=0",
		"--no-first-run",
		"--no-default-browser-check",
		"--disable-features=Translate,MediaRouter",
		slackStartURL,
	}
	cmd := exec.Command(browser, args...)
	if err := cmd.Start(); err != nil {
		_ = os.RemoveAll(profile)
		return nil, err
	}

	s := &loginSession{profile: profile, cmd: cmd}
	port, err := waitForDevTools(profile, 30*time.Second)
	if err != nil {
		s.Close()
		return nil, err
	}
	s.port = port
	return s, nil
}

// waitForDevTools reads DevToolsActivePort, which Chromium writes once the
// debugging server is listening. The first line is the port.
func waitForDevTools(profile string, timeout time.Duration) (int, error) {
	path := filepath.Join(profile, "DevToolsActivePort")
	deadline := time.Now().Add(timeout)
	for time.Now().Before(deadline) {
		f, err := os.Open(path)
		if err == nil {
			sc := bufio.NewScanner(f)
			if sc.Scan() {
				var port int
				if _, err := fmt.Sscanf(strings.TrimSpace(sc.Text()), "%d", &port); err == nil && port > 0 {
					_ = f.Close()
					return port, nil
				}
			}
			_ = f.Close()
		}
		time.Sleep(250 * time.Millisecond)
	}
	return 0, errors.New("the browser never opened its debugging port")
}

// Close shuts the browser and deletes the throwaway profile. Called on every
// path, including errors: a login profile left on disk is a session left on disk.
func (s *loginSession) Close() {
	if s.cmd != nil && s.cmd.Process != nil {
		_ = s.cmd.Process.Kill()
		_, _ = s.cmd.Process.Wait()
	}
	// The browser's own child processes outlive the process this sidecar
	// started, and for a moment they still hold files in the profile. Deleting
	// once and ignoring the error is how a throwaway profile holding a live
	// Slack session stays on disk, which is the one thing this file promises
	// not to leave behind.
	if err := removeProfile(s.profile); err != nil {
		line := fmt.Sprintf("could not delete the login profile at %s: %v", s.profile, err)
		hand := "it holds a slack session; delete that folder by hand."
		if s.say != nil {
			s.say(line)
			s.say(hand)
			return
		}
		fmt.Fprintln(os.Stderr, line)
		fmt.Fprintln(os.Stderr, hand)
	}
}

// removeProfile deletes a browser profile, retrying while the browser's children
// let go of it. Twenty tries over two seconds, then it gives up and says so.
func removeProfile(dir string) error {
	return removeProfileWith(dir, os.RemoveAll, time.Sleep)
}

func removeProfileWith(dir string, remove func(string) error, sleep func(time.Duration)) error {
	var err error
	for i := 0; i < 20; i++ {
		if err = remove(dir); err == nil {
			return nil
		}
		sleep(100 * time.Millisecond)
	}
	return err
}

type cdpTarget struct {
	Type                 string `json:"type"`
	URL                  string `json:"url"`
	WebSocketDebuggerURL string `json:"webSocketDebuggerUrl"`
}

func (s *loginSession) targets(ctx context.Context) ([]cdpTarget, error) {
	// A debugging port that accepts and then does not answer must not hold the login past its
	// own deadline. The context is what ends this call, so the request carries it and the
	// client has a timeout of its own as well: http.Get has neither, and a wedged port would
	// otherwise stop the goroutine where login_cancel cannot reach it.
	req, err := http.NewRequestWithContext(ctx, http.MethodGet, fmt.Sprintf("http://127.0.0.1:%d/json/list", s.port), nil)
	if err != nil {
		return nil, err
	}
	hc := &http.Client{Timeout: 5 * time.Second}
	resp, err := hc.Do(req)
	if err != nil {
		return nil, err
	}
	defer resp.Body.Close()
	var out []cdpTarget
	if err := json.NewDecoder(resp.Body).Decode(&out); err != nil {
		return nil, err
	}
	return out, nil
}

// slackTarget picks the tab the person is actually using: the Slack page.
func (s *loginSession) slackTarget(ctx context.Context) (cdpTarget, error) {
	ts, err := s.targets(ctx)
	if err != nil {
		return cdpTarget{}, err
	}
	for _, t := range ts {
		if t.Type == "page" && strings.Contains(t.URL, "slack.com") && t.WebSocketDebuggerURL != "" {
			return t, nil
		}
	}
	return cdpTarget{}, errors.New("no slack tab is open")
}

// cdp is the smallest CDP client that does the job: send one command, read
// until its reply, ignore events.
type cdp struct {
	conn *websocket.Conn
	next int
}

func dialCDP(url string) (*cdp, error) {
	d := websocket.Dialer{HandshakeTimeout: 10 * time.Second}
	conn, _, err := d.Dial(url, nil)
	if err != nil {
		return nil, err
	}
	return &cdp{conn: conn}, nil
}

func (c *cdp) call(ctx context.Context, method string, params interface{}, out interface{}) error {
	c.next++
	id := c.next
	msg := map[string]interface{}{"id": id, "method": method}
	if params != nil {
		msg["params"] = params
	}
	if err := c.conn.WriteJSON(msg); err != nil {
		return err
	}
	deadline, ok := ctx.Deadline()
	if ok {
		_ = c.conn.SetReadDeadline(deadline)
	}
	for {
		_, data, err := c.conn.ReadMessage()
		if err != nil {
			return err
		}
		var reply struct {
			ID     int             `json:"id"`
			Result json.RawMessage `json:"result"`
			Error  *struct {
				Message string `json:"message"`
			} `json:"error"`
		}
		if err := json.Unmarshal(data, &reply); err != nil {
			continue
		}
		if reply.ID != id {
			continue // an event, or a reply to something else
		}
		if reply.Error != nil {
			return errors.New(reply.Error.Message)
		}
		if out != nil {
			return json.Unmarshal(reply.Result, out)
		}
		return nil
	}
}

type browserCookie struct {
	Name   string `json:"name"`
	Value  string `json:"value"`
	Domain string `json:"domain"`
}

// cookies reads the browser's cookies. Storage.getCookies is the call CDP keeps and
// Network.getAllCookies the one it deprecated; whichever answers is used, and a call that
// has stopped existing says so in its own words rather than as "you did not sign in".
func (c *cdp) cookies(ctx context.Context) ([]browserCookie, error) {
	var now struct {
		Cookies []browserCookie `json:"cookies"`
	}
	if err := c.call(ctx, "Storage.getCookies", nil, &now); err == nil {
		return now.Cookies, nil
	}
	var old struct {
		Cookies []browserCookie `json:"cookies"`
	}
	if err := c.call(ctx, "Network.getAllCookies", nil, &old); err != nil {
		return nil, fmt.Errorf("could not read the browser's cookies at all: %w", err)
	}
	return old.Cookies, nil
}

// capture reads the d cookie and the workspace tokens from the signed-in tab.
func (s *loginSession) capture(ctx context.Context) ([]session, error) {
	target, err := s.slackTarget(ctx)
	if err != nil {
		return nil, err
	}
	c, err := dialCDP(target.WebSocketDebuggerURL)
	if err != nil {
		return nil, err
	}
	defer c.conn.Close()

	cookies, err := c.cookies(ctx)
	if err != nil {
		return nil, err
	}
	var dCookie string
	for _, ck := range cookies {
		if ck.Name == "d" && strings.Contains(ck.Domain, "slack.com") {
			dCookie = ck.Value
			break
		}
	}
	if dCookie == "" {
		return nil, errors.New("no slack session cookie in this window yet")
	}

	var evaluated struct {
		Result struct {
			Value string `json:"value"`
		} `json:"result"`
	}
	if err := c.call(ctx, "Runtime.evaluate", map[string]interface{}{
		"expression":    "localStorage.getItem('localConfig_v2')",
		"returnByValue": true,
	}, &evaluated); err != nil {
		return nil, err
	}
	if evaluated.Result.Value == "" {
		return nil, errors.New("no workspace token in this window yet")
	}

	var local struct {
		Teams map[string]struct {
			Token  string `json:"token"`
			Name   string `json:"name"`
			Domain string `json:"domain"`
		} `json:"teams"`
	}
	if err := json.Unmarshal([]byte(evaluated.Result.Value), &local); err != nil {
		return nil, fmt.Errorf("could not read the workspace list: %w", err)
	}

	out := make([]session, 0, len(local.Teams))
	for teamID, t := range local.Teams {
		if !strings.HasPrefix(t.Token, "xoxc-") {
			continue
		}
		out = append(out, session{
			TeamID:     teamID,
			TeamName:   t.Name,
			TeamDomain: t.Domain,
			Token:      t.Token,
			Cookie:     "d=" + dCookie,
			CreatedAt:  time.Now().Unix(),
		})
	}
	if len(out) == 0 {
		return nil, errors.New("signed in, but no workspace token was found")
	}
	return out, nil
}

// runLogin is the whole command: open a throwaway browser, wait for the person
// to sign in, take the session, validate it, save it, close everything.
//
// It never types a credential and never reads another browser's profile. If
// nothing is signed in within the timeout it says so and cleans up.
func runLogin(ctx0 context.Context, timeout time.Duration, say func(string)) error {
	s, err := startLogin()
	if err != nil {
		return err
	}
	s.say = say
	defer s.Close()

	say("a browser window is open. sign in to slack there, normally.")
	say("sso, 2fa and workspace choice all happen on slack's own page.")
	say("nothing is typed for you and your own browser profile is not touched.")
	say("waiting for a signed-in workspace...")

	deadline := time.Now().Add(timeout)
	var found []session
	for time.Now().Before(deadline) && ctx0.Err() == nil {
		ctx, cancel := context.WithTimeout(ctx0, 10*time.Second)
		got, err := s.capture(ctx)
		cancel()
		if err == nil {
			found = got
			break
		}
		time.Sleep(2 * time.Second)
	}
	if len(found) == 0 {
		return errors.New("nothing signed in before the timeout; nothing was saved")
	}

	saved := 0
	for _, candidate := range found {
		a := newAPI("https://slack.com/api/", candidate.Token, candidate.Cookie)
		ctx, cancel := context.WithTimeout(ctx0, 20*time.Second)
		info, err := a.authTest(ctx)
		cancel()
		if err != nil {
			say(fmt.Sprintf("  %s: %v", candidate.TeamName, err))
			continue
		}
		candidate.APIBase = apiBaseFrom(info.URL)
		candidate.TeamID = info.TeamID
		candidate.TeamName = info.Team
		candidate.UserID = info.UserID
		candidate.UserName = info.User
		if err := saveSession(candidate); err != nil {
			say(fmt.Sprintf("  %s: could not save: %v", candidate.TeamName, err))
			continue
		}
		say(fmt.Sprintf("  saved %s (%s) as @%s", candidate.TeamName, candidate.TeamID, candidate.UserName))
		saved++
	}
	if saved == 0 {
		return errors.New("no workspace validated; nothing was saved")
	}
	say(fmt.Sprintf("%d workspace(s) saved. the browser is being closed and its profile deleted.", saved))
	return nil
}
