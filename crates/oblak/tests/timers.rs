//! Rule 5 of `docs/memory.md`: no polling.
//!
//! Every `sleep` and `interval` in the client's compiled code has to be one of the allowed waits,
//! and each one says why in a comment on the line above. This walks the source rather than
//! trusting a grep somebody ran once, which is all the rule asked for before.
//!
//! A sleep in a test is not a poll, so everything after a file's `#[cfg(test)]` is skipped.

use std::fs;
use std::path::{Path, PathBuf};

#[test]
fn the_client_does_not_poll() {
    let mut found = Vec::new();
    for file in sources() {
        let Ok(text) = fs::read_to_string(&file) else { continue };
        let compiled = text.split("#[cfg(test)]").next().unwrap_or("");
        for (at, line) in compiled.lines().enumerate() {
            if line.contains("sleep(") || line.contains("interval(") {
                found.push(format!("{}:{}: {}", file.display(), at + 1, line.trim()));
            }
        }
    }
    found.sort();
    for line in &found {
        assert!(
            line.contains("ipc.rs"),
            "a wait outside ipc.rs, which rule 5 does not allow:\n{line}"
        );
    }
    // Rule 5 allows two waits, both in ipc.rs: the bounded look for a dead sidecar's last words,
    // and the wait for a child to leave in `Ipc::drop`. This lineage has neither - its `Ipc`
    // hands the child to `wait` on the way out and never sleeps - so the count is a ceiling and
    // not a quota: none is the rule kept, one or two are the two that are allowed, and a third
    // is a poll. Written as `== 2` it failed on a tree with no polls in it at all.
    assert!(
        found.len() <= 2,
        "rule 5 allows at most two waits, both in ipc.rs, and this found {}:\n{}",
        found.len(),
        found.join("\n")
    );
}

fn sources() -> Vec<PathBuf> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut out = Vec::new();
    for dir in ["crates/oblak/src", "crates/oblak-tui/src"] {
        walk(&root.join(dir), &mut out);
    }
    out
}

fn walk(dir: &Path, into: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            walk(&path, into);
        } else if path.extension().is_some_and(|ext| ext == "rs") {
            into.push(path);
        }
    }
}
