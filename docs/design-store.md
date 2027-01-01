
# the store patch, designed before the window

two of the five things in `audits.md` section 13 are worth fixing and small enough to decide now: a state file that
cannot be read is replaced instead of kept, and a save that fails says nothing. the other three - drafts saved only
on focus loss, the `pictures` default flipping off for existing users, and the theme file being written in place -
stay written down there and are not touched by this patch.

one thing that was open and is now settled, 31 dec: `kept.rs` is in `crates/oblak`, and section 1 of this branch's
audit records that crate alongside `crates/oblak-tui` as not ours to change. the decision is that a file which
persists drafts and the last channel is store, not UI, so this patch is allowed there and **only** there. nothing
else in `crates/oblak` changes, and `main.rs` changes by the one call site each named in section 3, with nothing
around them touched. the sentence a failure puts on the screen goes through the existing status line: no new
surface, no new glyph, no wording that reads like a menu.

Applied on 1 Jan, commit `830a110`, on `backend/audits`: the read, the `.bad` copy, the never-write-over fallback,
the sentence `save` returns and all three call sites.

**State on the night of 1 Jan, corrected:** the four tests below are no longer elsewhere. They are in the
`#[cfg(test)]` module at the bottom of `crates/oblak/src/kept.rs` on this branch, alongside the three that were
already there, and `crates/oblak/src/kept_planned.rs` - which this page used to say held them, undeclared and
uncompiled - does not exist. Nothing in this file has been compiled yet either; the 04:00 window is the first run.
One call site has moved since this page was written: the exit path is no longer `main.rs:92` with a bare `save`, it
is `Kept::close`, which refuses what was still in flight, leaves, and then saves (audits 31.2).

## 1. a file that cannot be read is not an empty one

today, `kept.rs:39-45`:

```rust
    fn read(path: Option<PathBuf>) -> Self {
        let read = path.as_ref().and_then(|path| std::fs::read_to_string(path).ok());
        let state = read.and_then(|text| serde_json::from_str(&text).ok());
        Self { path, state: state.unwrap_or(State { pictures: true, ..State::default() }) }
    }
```

absent, unreadable and corrupt all land on the same line, and the next `save` writes the defaults over whatever was
there. after:

```rust
    fn read(path: Option<PathBuf>) -> Self {
        let mut kept = Self { path, state: State { pictures: true, ..State::default() }, said: None, warned: false };
        let Some(path) = kept.path.clone() else { return kept };
        let text = match std::fs::read_to_string(&path) {
            Ok(text) => text,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => return kept,
            Err(err) => return kept.aside(&path, format!("state.json could not be read ({err})")),
        };
        match serde_json::from_str::<State>(&text) {
            Ok(state) => kept.state = state,
            Err(err) => return kept.aside(&path, format!("state.json was not readable ({err})")),
        }
        kept
    }

    /// A file that cannot be read is not an empty one. Keep it, under .bad, so the
    /// drafts in it can be found again; if it cannot even be moved, do not write this
    /// run at all rather than write over what was never read.
    fn aside(mut self, path: &std::path::Path, said: String) -> Self {
        let bad = path.with_extension("json.bad");
        match std::fs::rename(path, &bad) {
            Ok(()) => self.said = Some(format!("{said}; the old one is at {}", bad.display())),
            Err(err) => {
                self.path = None;
                self.said = Some(format!("{said}, and it could not be moved aside ({err}); nothing will be saved this run"));
            }
        }
        self
    }
```

`with_extension("json.bad")` on `state.json` gives `state.json.bad`. an older `.bad` is replaced, which is right:
it is already the broken one.

`said` is a new field, `Option<String>`, and `load` puts it on the status line once:

```rust
    pub fn load(app: &mut App) -> Self {
        let path = oblak_tui::theme::default_path().map(|path| path.with_file_name("state.json"));
        let mut kept = Self::read(path);
        if let Some(said) = kept.said.take() {
            app.status = said;
        }
        kept.give(app);
        kept
    }
```

the struct gains `said: Option<String>` and `warned: bool`, and `nowhere()` (`kept.rs:28`) sets both to empty.

## 2. a save that fails says so

today, `kept.rs:63-82`: `save` returns nothing, and `written.is_ok()` only decides whether the in-memory copy moves.
after, the signature changes and the failure comes back as one sentence, once per run:

```rust
    /// Write it down, when there is anything in it that was not there before. A write
    /// that fails comes back as a sentence, once: being told is better than typing into
    /// something that is not keeping it.
    pub fn save(&mut self, app: &App) -> Option<String> {
        let Some(path) = self.path.clone() else { return None };
        ...
        let half = path.with_extension("json.new");
        let written = path.parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|()| {
            std::fs::write(&half, serde_json::to_vec_pretty(&now).map_err(std::io::Error::other)?)?;
            std::fs::rename(&half, &path)
        });
        match written {
            Ok(()) => {
                self.state = now;
                None
            }
            Err(err) => {
                let _ = std::fs::remove_file(&half); // a half left behind helps nobody
                if self.warned {
                    return None;
                }
                self.warned = true;
                Some(format!("nothing is being saved ({err}); what you write here will not be kept"))
            }
        }
    }
```

once per run, because a channel change saves again and a status line that repeats itself is noise.

## 3. the three call sites

at exit, which is `Kept::close` now rather than a bare save: the terminal is about to be restored, so the status
line is no use there and the sentence goes to stderr.
`if let Some(said) = kept.close(&mut app) { eprintln!("{said}"); }`

`main.rs:275`, on focus loss, and `main.rs:288`, on a channel change: `if let Some(said) = kept.save(app) { app.status = said; }`
- both are after the borrow ends, so this compiles as written.

## 4. the tests

four, in the `#[cfg(test)] mod tests` at the bottom of `kept.rs`, named after what they hold:

1. `a_file_that_cannot_be_read_is_kept_rather_than_replaced` - the upgrade case. write a truncated `state.json`,
   `Kept::read` it, assert `state.json.bad` exists and holds the original bytes, assert the in-memory state is the
   default with `pictures` true, and assert `said` names the `.bad` path.
2. `a_file_that_cannot_be_moved_aside_is_never_written_over` - make `state.json.bad` an existing *directory*, so the
   rename cannot succeed, then read a corrupt `state.json`, then `save` and assert the original file still holds its
   bytes and `save` said something. the directory is contrived; it is the only way to produce the branch on both
   platforms without a hook.
3. `a_save_that_fails_says_so_once` - point the path at `file/state.json` where `file` is an existing file, so
   `create_dir_all` fails; assert the first `save` returns a sentence, the second returns nothing, and the in-memory
   state did not move.
4. `nothing_is_said_when_nothing_changed` - save twice with no change; the second returns nothing and the file's
   modified time does not move, so the warning cannot fire on the early return.

all four are in `crates/oblak/src/kept.rs` on `backend/audits` now, with three more added since: what was half
written is there the next time, an older state file keeps the pictures on, and a draft that is not on disk is a
difference. none of them has been compiled on this branch; `backend/store-tests` still exists and its bodies are the
same four.

## 5. what this patch does not do

- it does not change when a save happens. drafts still go to disk on focus loss, a channel change and exit, not
  after a pause in typing. that is section 13's third item and it is a different shape of change.
- it does not fix the `pictures` default. a `state.json` written before the field existed still parses it as false.
- it does not touch the theme writer, which is in `crates/oblak-tui`.

## 7. the theme file, planned and waiting on a ruling

`theme::keep` (`crates/oblak-tui/src/theme.rs:452`) reads the file, patches one top level key and writes it back with
`std::fs::write`, which truncates first. A crash between the two leaves a truncated `theme.toml`; the next start says
so (`theme.rs:286-291` reports the parse error and uses the default) but the person's theme is gone and there is no
copy to recover it from.

The fix is the same shape as `kept.rs`, four lines:

```rust
    let half = path.with_extension("toml.new");
    std::fs::write(&half, patched(&text, key, value))?;
    std::fs::rename(&half, path)
```

with the same rule on failure: the `.new` is removed, so a folder with one in it means something went wrong and not
that something is in progress.

One test, beside the existing ones in `theme.rs`: after `keep`, the file holds the new value and there is no
`theme.toml.new` left next to it.

Why it is not applied: this one is in `crates/oblak-tui`, and the ruling that made `kept.rs` ours was about a file
that persists drafts and the last channel. A theme file is a setting, but the file lives in the UI crate, so it needs
the same explicit word before anyone touches it. Written down here so the answer is one sentence when it comes.
