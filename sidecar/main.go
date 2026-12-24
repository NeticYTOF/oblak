// oblak-sidecar holds the Slack web session and nothing else.
//
// It reads commands as NDJSON on stdin and writes replies and events on stdout.
// It never draws, never keeps history beyond a fixed cache, and exits when
// stdin closes. See docs/architecture.md.

package main

import (
	"fmt"
	"os"
)

func main() {
	c := newConn(os.Stdout)
	if err := serve(os.Stdin, c); err != nil {
		fmt.Fprintln(os.Stderr, "oblak-sidecar:", err)
		os.Exit(1)
	}
}
