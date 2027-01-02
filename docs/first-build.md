# The first build, in order

Written during the compiler pause on 25 dec, with six commits in the tree that had never been
compiled. This is the order to take them in and what each has to show before it is believed.
Every command is run from `C:\Github Code etc v2\oblak-instinct`.

## 1. the cold build

    cargo build

The registry cache is intact and `target\` is not, so this is minutes rather than a hang. If it
stops, the errors belong to three places, in this order: `crates/oblak/src/open.rs` (a new
module, first compile), the failure arm in `crates/oblak-tui/src/apply.rs` (a new pattern on
`Reply`), and `crates/oblak-tui/src/text.rs` (a new const and function).

## 2. the suite, with a filter that cannot lie

    cargo test 2>&1 | findstr /i "error FAILED test result"

Three words, not one. A narrow filter read a failed doctest as green once and the gate refused
the push afterwards (review-log 158's lesson, learned the hard way).

Expected count: 92 at `0c9204a`, plus five tests written here, plus the drain test in the
dead-sidecar fix and the first-run frame test - so 99. A number below that means a test did
not build, which is a different failure from a test that failed and has to be read as one.

## 3. the plants, one per new test

Each test has to be seen failing once, with its own bug in place, and then the tree has to be
green again after the revert. Use the whole match arm as the anchor and re-run green after
every revert (review-log 158's other lesson: a revert that anchors on something that is not
unique leaves the bug in the tree while the suite says green).

| test | the bug to plant | what should fail |
| --- | --- | --- |
| `a_failed_reply_is_said_out_loud` | in the `ok: false` arm, set `app.status` to `String::new()` | the first `assert_eq!` on `slow down (retry in 30s)` |
| `a_query_string_is_still_a_link` | make `link_allowed` return `true` | `!link_allowed("javascript:alert(1)")` |
| `only_pages_and_addresses_get_through` | drop `mailto:` from `SCHEMES` | `link_allowed("mailto:...")` |
| `a_shared_files_name_is_not_a_path` | make `safe_name` return `name.to_string()` | the `../../Windows/...` case |
| `escape_sequences_are_drawn_as_themselves` | make `visible` return `s.to_string()` | the OSC 52 case |
| the drain test in the dead-sidecar fix | return `Drain::Empty` on a closed channel | `classify`'s closed case |
| the first-run frame test | draw the normal shell when `team_id` is empty | the frame comparison |

## 4. the exe, where a frame can show it

    taskkill /IM oblak.exe /F
    cargo build
    target\debug\oblak.exe --fake "C:\Github Code etc v2\fake_activity.jsonl" --keys "ctrl+comma" --dump-frame 100x22

`cargo test` does not rebuild the exe, so the build comes first and the kill comes before it
(the binary cannot be replaced while it runs). The settings frame is the one to look at: it is
the surface most of the recent work touched. The failure branch cannot be seen this way - it
needs a sidecar that refuses something - so it is the test that proves it, and that is said in
the review log rather than implied.

The first-run screen has its own frame: `--fake` with a fixture whose `team_id` is empty, or
the real binary with no `ui_state.json` and no stored workspace.

## 5. the push

    scripts\push.cmd origin backend/instinct-review

then, in the shared worktree:

    cd "C:\Github Code etc v2\oblak-backend"
    git merge --no-ff -q backend/instinct-review
    git push origin backend/sessions

The credential helper fails intermittently ("could not read Username"); a retry works and has
every time so far. The gate is `scripts\check.cmd` and the `pre-push` hook, both proved by
breaking a test on purpose on 25 dec.

## 6. after the push

The order in the roadmap: `mark_read` (168), then history paging (171), then the sidecar module
with its shape already written down. `docs/ui-coverage.md` says what else is missing, and
which of the missing commands are out of scope rather than undone.
