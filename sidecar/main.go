// oblak-sidecar holds the Slack web session and nothing else.
//
// It reads commands as NDJSON on stdin and writes replies and events on stdout.
// It never draws, never keeps history beyond a fixed cache, and exits when
// stdin closes. See docs/architecture.md.

package main

import (
	"fmt"
	"io"
	"os"
	"time"
)

// usage is what an argument this program does not know prints.
//
// Without it, `oblak-sidecar.exe help` fell through to the protocol loop and waited
// on stdin, which looks exactly like a hung process. The same was true of `logout`
// with no workspace id, which is a mistake worth one line, not a wait.
func usage(w io.Writer) {
	fmt.Fprintln(w, "oblak sidecar")
	fmt.Fprintln(w, "  (no arguments)     run the line protocol on stdin and stdout")
	fmt.Fprintln(w, "  login              sign in through a throwaway browser profile")
	fmt.Fprintln(w, "  status             list stored workspaces, no secrets")
	fmt.Fprintln(w, "  logout <team id>   forget one workspace")
	fmt.Fprintln(w, "  selftest           prove the session encryption round-trips here")
}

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

	if len(os.Args) > 1 && os.Args[1] == "logout" && len(os.Args) < 3 {
		fmt.Fprintln(os.Stderr, "logout needs a workspace id; run: oblak-sidecar.exe status")
		os.Exit(2)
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
	if len(os.Args) > 1 {
		fmt.Fprintf(os.Stderr, "unknown argument %q\n\n", os.Args[1])
		usage(os.Stderr)
		os.Exit(2)
	}

	logf("sidecar %s starting, protocol %d", version, protocolVersion)
	c := newConn(os.Stdout)
	if err := serve(os.Stdin, c); err != nil {
		logf("sidecar stopping: %s", safeErrorText(err.Error()))
		fmt.Fprintln(os.Stderr, "oblak-sidecar:", err)
		os.Exit(1)
	}
}
