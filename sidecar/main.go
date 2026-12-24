// oblak-sidecar holds the Slack web session and nothing else.
//
// It reads commands as NDJSON on stdin and writes replies and events on stdout.
// It never draws, never keeps history beyond a fixed cache, and exits when
// stdin closes. See docs/architecture.md.

package main

import (
	"context"
	"fmt"
	"os"
	"time"
)

func main() {
	if len(os.Args) > 1 && os.Args[1] == "login" {
		timeout := 10 * time.Minute
		if err := runLogin(context.Background(), timeout, func(line string) { fmt.Println(line) }); err != nil {
			fmt.Fprintln(os.Stderr, "login:", err)
			os.Exit(1)
		}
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
	c := newConn(os.Stdout)
	k := newClient(c)
	if len(os.Args) > 1 && os.Args[1] == "demo" {
		fake, err := startDemo(true)
		if err != nil {
			fmt.Fprintln(os.Stderr, "demo:", err)
			os.Exit(1)
		}
		defer fake.close()
		fake.wire(k)
	}
	_ = c.emit("hello", obj{"protocol": protocolVersion, "sidecar": version})
	if err := serve(os.Stdin, c, k); err != nil {
		fmt.Fprintln(os.Stderr, "oblak-sidecar:", err)
		os.Exit(1)
	}
}
