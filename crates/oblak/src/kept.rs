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
}

impl Kept {
    pub fn nowhere() -> Self {
        Self { path: None, state: State::default() }
    }

    pub fn load(app: &mut App) -> Self {
        // beside the theme
        let path = oblak_tui::theme::default_path().map(|path| path.with_file_name("state.json"));
        let mut kept = Self::read(path);
        kept.give(app);
        kept
    }

    fn read(path: Option<PathBuf>) -> Self {
        let read = path.as_ref().and_then(|path| std::fs::read_to_string(path).ok());
        let state = read.and_then(|text| serde_json::from_str(&text).ok());
        Self { path, state: state.unwrap_or(State { pictures: true, ..State::default() }) }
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

    /// Write it down, when there is anything in it that was not there before.
    pub fn save(&mut self, app: &App) {
        let Some(path) = &self.path else { return };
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
            return;
        }
        // whole or not at all: a file that is half written is no file
        let half = path.with_extension("json.new");
        let written = path.parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|()| {
            std::fs::write(&half, serde_json::to_vec_pretty(&now).map_err(std::io::Error::other)?)?;
            std::fs::rename(&half, path)
        });
        if written.is_ok() {
            self.state = now;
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
        kept.save(&app);

        let mut next = App::new("x");
        Kept::read(Some(path.clone())).give(&mut next);
        assert_eq!((next.team_id.as_str(), next.last_open.as_deref()), ("T1", Some("C2")));
        assert_eq!((next.last_in["T1"].as_str(), next.recent[0].as_str()), ("C2", "tada"));
        assert_eq!(next.drafts["C2"], "half a thought");
        assert!(next.folded.contains("Starred"));
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }
}
