package main

// Every event the sidecar can emit, against every event the TUI handles.
//
// This is the check that would have found `stale`. The sidecar emitted it after a
// reconnect and nothing in apply.rs read it, so the screen kept claiming numbers
// that were counted before the socket dropped. When this test was written the same
// hole had eight more tenants, and each one is named below with what the person
// loses while it stays open.
//
// The list is a ratchet. An event that starts being handled has to come off it, and
// an event nothing emits any more has to come off it too, or the test fails: a list
// of known gaps that nobody prunes stops being a list of gaps and becomes a list of
// lies with a delay on it.
//
// liveEmitters is the binary: main -> client.run -> live.go's socket loop and
// commands.go's answers, over ipc.go's connection. runtime.go, sessions.go,
// notify.go and quiet.go are the manager, which has no non-test caller - events
// emitted only there are the fake's, and a handler written against them proves
// nothing about the binary. That is the same lesson as the manager command suite:
// a test that describes a layer the binary does not run is worse than no test.

import (
	"os"
	"regexp"
	"strconv"
	"strings"
	"testing"
)

var liveEmitters = []string{"main.go", "client.go", "live.go", "ipc.go", "commands.go"}

// liveEventNames is every event name a live emitter can produce, mapped to where.
// The names built in a variable - live.go's message name, which is message_new or
// message_changed - are read from their assignments rather than listed by hand,
// so a new one is caught the same way a literal is.
func liveEventNames(t *testing.T) map[string]string {
	t.Helper()
	out := map[string]string{}
	literal := regexp.MustCompile(`emit\(\s*"([a-z_]+)"`)
	assigned := regexp.MustCompile(`\bname\s*:?=\s*"([a-z_]+)"`)
	for _, file := range liveEmitters {
		b, err := os.ReadFile(file)
		if err != nil {
			t.Fatalf("%s: %v", file, err)
		}
		for i, line := range strings.Split(string(b), "\n") {
			where := file + ":" + strconv.Itoa(i+1)
			for _, m := range literal.FindAllStringSubmatch(line, -1) {
				out[m[1]] = where
			}
			for _, m := range assigned.FindAllStringSubmatch(line, -1) {
				out[m[1]] = where
			}
		}
	}
	return out
}

// handledEventNames is the arm names of the one event dispatch in the TUI.
// apply.rs:1448 is the only place a Line::Event is matched, and its arms sit at
// twelve spaces; anything deeper is a match inside an arm, and reading one of
// those as an event name is how this check would pass on a name nobody handles.
func handledEventNames(t *testing.T) map[string]bool {
	t.Helper()
	b, err := os.ReadFile("../crates/oblak-tui/src/apply.rs")
	if err != nil {
		t.Fatalf("apply.rs: %v", err)
	}
	lines := strings.Split(string(b), "\n")
	start := -1
	for i, line := range lines {
		if strings.Contains(line, "match event.as_str()") {
			start = i
			break
		}
	}
	if start < 0 {
		t.Fatal("apply.rs has no match on event.as_str(): the dispatcher moved or was renamed, so this check is reading a file that no longer answers the question")
	}
	arm := regexp.MustCompile(`^            "[a-z_]+"(\s*\|\s*"[a-z_]+")*\s*=>`)
	name := regexp.MustCompile(`"([a-z_]+)"`)
	out := map[string]bool{}
	for i := start; i < len(lines); i++ {
		if lines[i] == "        }," {
			break
		}
		if !arm.MatchString(lines[i]) {
			continue
		}
		left := strings.SplitN(lines[i], "=>", 2)[0]
		for _, m := range name.FindAllStringSubmatch(left, -1) {
			out[m[1]] = true
		}
	}
	return out
}

func TestEveryLiveEventIsHandled(t *testing.T) {
	emitted := liveEventNames(t)
	handled := handledEventNames(t)

	unhandled := map[string]string{}
	unhandled["reaction"] = "live.go emits reaction on every reaction over the socket, and the arm that draws one is keyed to reactions_changed, which only the manager emits. so the code exists and the binary never runs it: a reaction someone adds in Slack does not move the count on screen"
	unhandled["presence"] = "live.go emits presence when someone's state changes and the arm is keyed to presence_changed, also the manager's. who is around goes stale in the directory while the socket is up and healthy"
	unhandled["read"] = "a read on another device never clears the unread mark here. only our own mark_all_read moves it, through read_state_changed, so the screen disagrees with Slack about what has been seen"
	unhandled["channel_gone"] = "a channel someone removes us from stays in the sidebar until the next full sidebar request, and a message sent into it fails with no explanation of why"
	unhandled["pinned"] = "a pin added or removed elsewhere does not change the pane, so the pinned list is whatever it was when it was last asked for"
	unhandled["snooze"] = "a dnd snooze set elsewhere does not move the clock on screen"
	unhandled["login"] = "the sign-in card opens and is never fed. client.go emits login with the line to show and nothing reads it, so the one flow the person cannot do without sits blank"
	unhandled["error"] = "an error event is dropped. a bad line and a partial send are the two the sidecar can report without a reply to carry them, and both are silent on screen"

	for name, where := range emitted {
		if handled[name] {
			continue
		}
		if _, known := unhandled[name]; known {
			continue
		}
		t.Errorf("%s emits %q and apply.rs has no arm for it, so the event is dropped on the floor. handle it, or add it to unhandled with what the person loses while it stays open", where, name)
	}
	for name, why := range unhandled {
		if handled[name] {
			t.Errorf("%q is handled now: take it off the unhandled list", name)
		}
		if _, ok := emitted[name]; !ok {
			t.Errorf("%q is on the unhandled list but no live emitter produces it any more: take it off", name)
		}
		t.Logf("known gap: %s - %s", name, why)
	}
	t.Logf("%d names emitted by the live path, %d handled by apply.rs, %d known gaps", len(emitted), len(handled), len(unhandled))
}

func TestEveryHandledEventHasAnEmitter(t *testing.T) {
	handled := handledEventNames(t)
	emitted := map[string]string{}
	literal := regexp.MustCompile(`emit\(\s*"([a-z_]+)"`)
	assigned := regexp.MustCompile(`\bname\s*:?=\s*"([a-z_]+)"`)
	files, err := os.ReadDir(".")
	if err != nil {
		t.Fatalf("sidecar: %v", err)
	}
	for _, f := range files {
		name := f.Name()
		if !strings.HasSuffix(name, ".go") || strings.HasSuffix(name, "_test.go") {
			continue
		}
		b, err := os.ReadFile(name)
		if err != nil {
			t.Fatalf("%s: %v", name, err)
		}
		for i, line := range strings.Split(string(b), "\n") {
			where := name + ":" + strconv.Itoa(i+1)
			for _, m := range literal.FindAllStringSubmatch(line, -1) {
				emitted[m[1]] = where
			}
			for _, m := range assigned.FindAllStringSubmatch(line, -1) {
				emitted[m[1]] = where
			}
		}
	}
	// The other direction: an arm for an event nobody sends. These are the same
	// fault as a handler written against a name the fake invented, just quieter,
	// because an arm that never fires looks exactly like an arm that works.
	orphans := map[string]string{}
	orphans["typing_stop"] = "nothing in the sidecar emits it: live.go emits typing_start and there is no stop to match. the hint still clears, because app.rs keeps typing_at and the loop drops the notice after silence, so the arm is unused rather than wrong. listed instead of deleted because deleting a screen's only clear is a UI decision"

	for name := range handled {
		if where, ok := emitted[name]; ok {
			if why, listed := orphans[name]; listed {
				t.Errorf("%q has an emitter now (%s): take it off the orphan list. %s", name, where, why)
			}
			continue
		}
		if _, listed := orphans[name]; listed {
			continue
		}
		t.Errorf("apply.rs handles %q and no Go file in the sidecar emits it: the arm is dead, and the reason it looks alive is a test fixture on the other side of the wire", name)
	}
	for name, why := range orphans {
		if _, ok := emitted[name]; !ok {
			t.Logf("orphan arm: %s - %s", name, why)
		}
	}
	t.Logf("%d names emitted anywhere in the sidecar, %d handled by apply.rs, %d orphan arms", len(emitted), len(handled), len(orphans))
}
