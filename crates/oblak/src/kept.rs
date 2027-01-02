//! What oblak remembers between runs that is not Slack's to know: where one was,
//! what was half written, which sections are folded.

use oblak_tui::App;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct State {
    team: String,
    /// The last open channel of each workspace.
    channels: BTreeMap<String, String>,
    drafts: BTreeMap<String, String>,
    folded: BTreeSet<String>,
    #[serde(default = "yes")]
    pictures: bool,
    /// The emoji last reacted with.
    recent: Vec<String>,
}

// docs/memory.md rule 8: what is kept between runs has a bound too, and it is the only one
// here that grows across runs rather than with the workspace. a draft is a person's words, so
// the bound never takes the one being typed into: the open channel's drafts stay whatever the
// count, and past it the others go in key order, which is the same order on every run.
const KEPT_DRAFTS: usize = 200;
const KEPT_DRAFT_BYTES: usize = 64 * 1024;

// A field missing from an older state.json was written before the field existed, and the
// default is on: `bool::default()` would turn pictures off for everyone who upgraded.
fn yes() -> bool {
    true
}

pub struct Kept {
    path: Option<PathBuf>,
    state: State,
    /// Something the person should be told once, when what was on disk could not be
    /// read or what is being written cannot be.
    said: Option<String>,
    /// Whether a failed save has already been said. A channel change saves again, and a
    /// sentence that repeats itself is noise.
    warned: bool,
}

impl Kept {
    pub fn nowhere() -> Self {
        Self { path: None, state: State::default(), said: None, warned: false }
    }

    /// The same, at a path the caller picks. `None` is beside the theme; a test passes a folder of
    /// its own so it never reads or writes the drafts of the person who ran it.
    pub fn load_at(app: &mut App, path: Option<PathBuf>) -> Self {
        // beside the theme
        let path = path
            .or_else(|| oblak_tui::theme::default_path().map(|path| path.with_file_name("state.json")));
        let mut kept = Self::read(path);
        if let Some(said) = kept.said.take() {
            app.status = said;
        }
        kept.give(app);
        kept
    }

    fn read(path: Option<PathBuf>) -> Self {
        let mut kept = Self {
            path,
            state: State { pictures: true, ..State::default() },
            said: None,
            warned: false,
        };
        let Some(path) = kept.path.clone() else { return kept };
        let text = match std::fs::read_to_string(&path) {
            Ok(text) => text,
            // absent is the first run, and nothing is worth saying about it
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => return kept,
            Err(err) => return kept.aside(&path, format!("state.json could not be read ({err})")),
        };
        match serde_json::from_str::<State>(&text) {
            Ok(state) => kept.state = state,
            Err(err) => return kept.aside(&path, format!("state.json was not readable ({err})")),
        }
        kept
    }

    /// A file that cannot be read is not an empty one. Keep it, under .bad, so the drafts
    /// in it can be found again; if it cannot even be moved, do not write this run at all
    /// rather than write over what was never read.
    fn aside(mut self, path: &std::path::Path, said: String) -> Self {
        let bad = path.with_extension("json.bad");
        match std::fs::rename(path, &bad) {
            Ok(()) => self.said = Some(format!("{said}; the old one is at {}", bad.display())),
            Err(err) => {
                self.path = None;
                self.said = Some(format!(
                    "{said}, and it could not be moved aside ({err}); nothing will be saved this run"
                ));
            }
        }
        self
    }

    fn give(&mut self, app: &mut App) {
        app.team_id.clone_from(&self.state.team);
        app.last_in = self.state.channels.clone().into_iter().collect();
        app.recent.clone_from(&self.state.recent);
        // a file is not a promise about length: the client keeps twelve, so it keeps twelve
        app.recent.truncate(oblak_tui::app::RECENT);
        app.last_open = self.state.channels.get(&self.state.team).cloned();
        app.drafts = self.state.drafts.clone().into_iter().collect();
        app.folded = self.state.folded.iter().cloned().collect();
        app.show_pictures = self.state.pictures;
    }

    /// Whether there is a draft in the app that is not in what was last written.
    pub fn drafts_differ(&self, app: &App) -> bool {
        let now: BTreeMap<String, String> = app.drafts.clone().into_iter().collect();
        now != self.state.drafts
    }

    /// The last thing that happens to the app. Nothing will answer now, so what was still
    /// on its way goes back to where it was written, and then all of it goes on disk. The
    /// order is the whole function: refuse marks a message failed, leave() gathers a failed
    /// message into its channel's draft, and save writes the drafts. Take the first line out
    /// and a message entered at the last moment is gone.
    pub fn close(&mut self, app: &mut App) -> Option<String> {
        app.refuse();
        // what was on its way is in the composer now, and a close that does not put it
        // away loses the message the person was writing
        app.keep_drafts();
        app.leave();
        self.save(app)
    }

    /// Write it down, when there is anything in it that was not there before. A write
    /// that fails comes back as a sentence, once: being told is better than typing into
    /// something that is not keeping it.
    pub fn save(&mut self, app: &App) -> Option<String> {
        let Some(path) = self.path.clone() else { return None };
        let mut now = self.state.clone();
        if !app.team_id.is_empty() {
            now.team.clone_from(&app.team_id);
            if let Some(channel) = app.open_id() {
                now.channels.insert(app.team_id.clone(), channel.to_owned());
            }
        }
        now.drafts = app.drafts.clone().into_iter().collect();
        // the bound, and the one thing it may not take
        let open = app.open_id().map(str::to_owned);
        for text in now.drafts.values_mut() {
            if text.len() > KEPT_DRAFT_BYTES {
                let cut = (0..=KEPT_DRAFT_BYTES).rev().find(|at| text.is_char_boundary(*at)).unwrap_or(0);
                text.truncate(cut);
            }
        }
        while now.drafts.len() > KEPT_DRAFTS {
            let victim = now
                .drafts
                .keys()
                .find(|key| !open.as_deref().is_some_and(|open| *key == open || key.starts_with(&format!("{open}:"))))
                .cloned();
            match victim {
                Some(key) => {
                    now.drafts.remove(&key);
                }
                None => break,
            }
        }
        now.folded = app.folded.iter().cloned().collect();
        now.recent.clone_from(&app.recent);
        now.pictures = app.show_pictures;
        if now == self.state {
            return None;
        }
        // whole or not at all: a file that is half written is no file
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
                // a half left behind helps nobody read the folder
                let _ = std::fs::remove_file(&half);
                if self.warned {
                    return None;
                }
                self.warned = true;
                Some(format!("nothing is being saved ({err}); what you write here will not be kept"))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_was_half_written_is_there_the_next_time() {
        let path = std::env::temp_dir().join(format!("oblak-kept-{}", std::process::id())).join("state.json");
        let mut kept = Kept::read(Some(path.clone()));
        let mut app = oblak_tui::fixture::app();
        kept.give(&mut app);
        assert!(app.show_pictures);
        app.team_id = "T1".into();
        app.draft.push_str("half a thought");
        let first = app.sections[0].name.clone();
        app.fold(0);
        app.recent = vec!["tada".into()];
        app.keep_drafts();
        let _ = kept.save(&app);

        let mut next = App::new("x");
        Kept::read(Some(path.clone())).give(&mut next);
        assert_eq!((next.team_id.as_str(), next.last_open.as_deref()), ("T1", Some("C2")));
        assert_eq!((next.last_in["T1"].as_str(), next.recent[0].as_str()), ("C2", "tada"));
        assert_eq!(next.drafts["C2"], "half a thought");
        assert!(next.folded.contains(&first), "the folded section, {first:?}, is folded the next time");
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }

    fn a_folder(tag: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("oblak-kept-{}-{}", tag, std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn a_file_that_cannot_be_read_is_kept_rather_than_replaced() {
        let dir = a_folder("bad");
        let path = dir.join("state.json");
        // a write that was cut off: this is what a full disk or a kill looks like
        let broken = r#"{"team": "T1", "drafts": {"C1": "half a thou"#;
        std::fs::write(&path, broken).unwrap();

        let kept = Kept::read(Some(path.clone()));

        let bad = path.with_extension("json.bad");
        assert_eq!(
            std::fs::read_to_string(&bad).unwrap(),
            broken,
            "the file that could not be read is kept, not replaced"
        );
        assert_eq!(
            kept.state,
            State { pictures: true, ..State::default() },
            "the run starts from the defaults, with pictures on"
        );
        let said = kept.said.clone().unwrap_or_default();
        assert!(
            said.contains("state.json.bad"),
            "the person is told where the old file went, and the sentence was {said:?}"
        );
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_file_that_cannot_be_moved_aside_is_never_written_over() {
        let dir = a_folder("stuck");
        let path = dir.join("state.json");
        let broken = "{not json";
        std::fs::write(&path, broken).unwrap();
        // the .bad path is a folder, so the rename cannot succeed on any platform
        std::fs::create_dir_all(path.with_extension("json.bad")).unwrap();

        let mut kept = Kept::read(Some(path.clone()));
        let mut app = oblak_tui::fixture::app();
        app.team_id = "T1".into();
        let _ = kept.save(&app);

        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            broken,
            "a file that could not be read is not written over"
        );
        assert!(kept.path.is_none(), "nothing is saved this run");
        assert!(kept.said.is_some(), "and the person is told so, when the file is read");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_save_that_fails_says_so_once() {
        let dir = a_folder("full");
        let blocker = dir.join("file");
        std::fs::write(&blocker, "not a folder").unwrap();
        // create_dir_all under a file fails, which is what a full or locked disk does
        let path = blocker.join("state.json");

        let mut kept = Kept {
            path: Some(path),
            state: State { pictures: true, ..State::default() },
            said: None,
            warned: false,
        };
        let mut app = oblak_tui::fixture::app();
        app.team_id = "T1".into();

        let first = kept.save(&app);
        let second = kept.save(&app);

        assert!(first.is_some(), "a save that failed says so");
        assert!(second.is_none(), "and does not say it again on the next one");
        assert_eq!(kept.state.team, "", "the in-memory copy does not move when the write did not happen");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn nothing_is_said_when_nothing_changed() {
        let dir = a_folder("quiet");
        let path = dir.join("state.json");

        let mut kept = Kept::read(Some(path));
        let app = oblak_tui::fixture::app();
        let _ = kept.save(&app);
        assert!(
            kept.save(&app).is_none(),
            "a second save with nothing changed says nothing, so the warning cannot fire on the early return"
        );
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_draft_that_is_not_on_disk_is_a_difference() {
        let dir = a_folder("differ");
        let mut kept = Kept::read(Some(dir.join("state.json")));
        let mut app = oblak_tui::fixture::app();
        app.drafts.clear();
        assert!(!kept.drafts_differ(&app), "nothing typed is nothing to keep");

        app.draft.push_str("half a thought");
        app.keep_drafts();
        assert!(kept.drafts_differ(&app), "a draft that is not on disk is a difference");

        let _ = kept.save(&app);
        assert!(!kept.drafts_differ(&app), "and writing it makes it not one");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_message_still_on_its_way_when_the_window_closes_comes_back_as_a_draft() {
        let dir = a_folder("unsent");
        let mut kept = Kept::read(Some(dir.join("state.json")));
        let mut app = oblak_tui::fixture::app();
        app.team_id = "T1".into();
        // what the binary holds when the loop ends: a send that went out and was never answered
        // `say` is the real path: it puts the message in the list as Going and asks for it. The
        // ask alone is not the state `refuse` reads - that is the list, so the message has to be
        // in it for this to be the thing the test is named for.
        app.say("C2", None, "half a thought", false);

        let said = kept.close(&mut app);

        assert!(said.is_none(), "closing a folder that can be written says nothing, and it said {said:?}");
        assert_eq!(
            kept.state.drafts["C2"], "half a thought",
            "the message is kept as the draft of the channel it was written in"
        );
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn an_older_state_file_keeps_the_pictures_on() {
        let dir = a_folder("older");
        let path = dir.join("state.json");
        // written before `pictures` existed, which is every file from before this change
        std::fs::write(&path, r#"{"team": "T1", "drafts": {"C1": "half a thought"}}"#).unwrap();

        let kept = Kept::read(Some(path));

        assert!(kept.state.pictures, "a file from before the field existed must not turn pictures off");
        assert_eq!(kept.state.drafts["C1"], "half a thought", "and the rest of it still loads");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn the_draft_being_typed_is_kept_and_the_rest_are_bounded() {
        let dir = a_folder("drafts");
        let mut kept = Kept::read(Some(dir.join("state.json")));
        let mut app = oblak_tui::fixture::app();
        app.team_id = "T1".into();
        app.drafts.clear();
        let open = app.open_id().expect("the fixture has a channel open").to_owned();
        app.drafts.insert(open.clone(), "the one being typed".into());
        for i in 0..250 {
            app.drafts.insert(format!("C{i:04}"), "something half said".into());
        }

        let _ = kept.save(&app);

        assert_eq!(kept.state.drafts.len(), 200, "the file has a bound");
        assert_eq!(kept.state.drafts[&open], "the one being typed", "and the one on screen is in it");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_draft_over_the_size_bound_is_cut_rather_than_written_whole() {
        let dir = a_folder("long");
        let mut kept = Kept::read(Some(dir.join("state.json")));
        let mut app = oblak_tui::fixture::app();
        app.team_id = "T1".into();
        app.drafts.clear();
        let open = app.open_id().unwrap().to_owned();
        app.drafts.insert(open.clone(), "x".repeat(70_000));

        let _ = kept.save(&app);

        assert_eq!(kept.state.drafts[&open].len(), 65_536, "a draft is kept up to the bound, and the bound is 64 KiB");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_recent_list_that_came_from_a_file_is_cut_to_what_the_client_keeps() {
        let dir = a_folder("recent");
        let path = dir.join("state.json");
        let many: Vec<String> = (0..50).map(|i| format!("e{i}")).collect();
        std::fs::write(&path, serde_json::to_string(&serde_json::json!({"recent": many})).unwrap()).unwrap();

        let mut app = App::new("x");
        let mut kept = Kept::read(Some(path));
        kept.give(&mut app);

        assert_eq!(app.recent.len(), 12, "a file cannot make the list longer than the twelve the client keeps");
        std::fs::remove_dir_all(dir).unwrap();
    }
}
