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
    pictures: bool,
    /// The emoji last reacted with.
    recent: Vec<String>,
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

    pub fn load(app: &mut App) -> Self {
        // beside the theme
        let path = oblak_tui::theme::default_path().map(|path| path.with_file_name("state.json"));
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
        app.last_open = self.state.channels.get(&self.state.team).cloned();
        app.drafts = self.state.drafts.clone().into_iter().collect();
        app.folded = self.state.folded.iter().cloned().collect();
        app.show_pictures = self.state.pictures;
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
        app.fold(0);
        app.recent = vec!["tada".into()];
        app.keep_drafts();
        let _ = kept.save(&app);

        let mut next = App::new("x");
        Kept::read(Some(path.clone())).give(&mut next);
        assert_eq!((next.team_id.as_str(), next.last_open.as_deref()), ("T1", Some("C2")));
        assert_eq!((next.last_in["T1"].as_str(), next.recent[0].as_str()), ("C2", "tada"));
        assert_eq!(next.drafts["C2"], "half a thought");
        assert!(next.folded.contains("Starred"));
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }
}
