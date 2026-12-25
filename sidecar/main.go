// oblak-sidecar holds the Slack web session and nothing else.
//
// It reads commands as NDJSON on stdin and writes replies and events on stdout.
// It never draws, never keeps history beyond a fixed cache, and exits when
// stdin closes. See docs/architecture.md.

package main

import (
	"fmt"
	"os"
	"time"
)

func main() {
	if len(os.Args) > 1 && os.Args[1] == "login" {
		timeout := 10 * time.Minute
		if err := runLogin(timeout); err != nil {
			fmt.Fprintln(os.Stderr, "login:", err)
			os.Exit(1)
		}
		return
	}
	if len(os.Args) > 1 && os.Args[1] == "status" {
		// Prints what is stored, never a secret: no token, no cookie.
		records := loadAllSessions()
		if len(records) == 0 {
			fmt.Println("no workspaces stored. run: oblak-sidecar.exe login")
			return
		}
		for _, r := range records {
			fmt.Printf("%s\t%s\t@%s\t%s\n", r.TeamID, r.TeamName, r.UserName, r.APIBase)
		}
		return
	}

	if len(os.Args) > 2 && os.Args[1] == "logout" {
		if err := deleteSession(os.Args[2]); err != nil {
			fmt.Fprintln(os.Stderr, "logout:", err)
			os.Exit(1)
		}
		fmt.Println("forgot", os.Args[2])
		return
	}

	if len(os.Args) > 1 && os.Args[1] == "selftest" {
		// Proves the session encryption round-trips on this machine without
		// touching any account.
		plain := []byte("oblak selftest")
		sealed, err := protect(plain)
		if err != nil {
			fmt.Fprintln(os.Stderr, "selftest: protect:", err)
			os.Exit(1)
		}
		back, err := unprotect(sealed)
		if err != nil {
			fmt.Fprintln(os.Stderr, "selftest: unprotect:", err)
			os.Exit(1)
		}
		if string(back) != string(plain) {
			fmt.Fprintln(os.Stderr, "selftest: round trip changed the value")
			os.Exit(1)
		}
		fmt.Printf("selftest ok: %d bytes sealed, round trip matches\n", len(sealed))
		return
	}
	logf("sidecar %s starting, protocol %d", version, protocolVersion)
	c := newConn(os.Stdout)
	if err := serve(os.Stdin, c); err != nil {
		logf("sidecar stopping: %s", safeErrorText(err.Error()))
		fmt.Fprintln(os.Stderr, "oblak-sidecar:", err)
		os.Exit(1)
	}
}
