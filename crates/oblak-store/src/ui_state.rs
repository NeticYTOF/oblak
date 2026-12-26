//! The few values the UI remembers across restarts: theme, density, timestamps, whether
//! presence shows in the sidebar, where files are saved, how much history a channel keeps.
//!
//! One JSON file of short strings, because a settings value is worth a line of text and
//! not a database. When the store grows a database these move into it; until then this is
//! the one thing that has to survive a restart, and it is small enough to be boring.
//!
//! Two rules it keeps, both from the review log:
//! - a file that cannot be read costs the values in it, never the app: a corrupt file
//!   loads as empty and says why, so the UI can tell the user instead of looking like it
//!   forgot on its own.
//! - a key this version does not know is kept and written back, so a newer version's
//!   settings are not thrown away by an older one.

use std::collections::BTreeMap;
use std::io::Write;
use std::path::Path;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct UiState {
    values: BTreeMap<String, String>,
    /// Set when a load had to throw something away. The app says so once; it is not an
    /// error the user has to act on.
    pub load_error: Option<String>,
}

impl UiState {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn get(&self, key: &str) -> Option<&str> {
        self.values.get(key).map(|s| s.as_str())
    }

    pub fn get_or<'a>(&'a self, key: &str, default: &'a str) -> &'a str {
        self.get(key).unwrap_or(default)
    }

    pub fn set(&mut self, key: &str, value: &str) {
        self.values.insert(key.to_string(), value.to_string());
    }

    pub fn remove(&mut self, key: &str) -> Option<String> {
        self.values.remove(key)
    }

    pub fn len(&self) -> usize {
        self.values.len()
    }

    pub fn is_empty(&self) -> bool {
        self.values.is_empty()
    }

    /// A setting that is on or off. The words a person types into the file by hand are
    /// read too, because this file is plain text and someone will edit it.
    pub fn get_bool(&self, key: &str) -> Option<bool> {
        match self.get(key)?.trim().to_ascii_lowercase().as_str() {
            "on" | "true" | "yes" | "1" => Some(true),
            "off" | "false" | "no" | "0" => Some(false),
            _ => None,
        }
    }

    pub fn set_bool(&mut self, key: &str, on: bool) {
        self.set(key, if on { "on" } else { "off" });
    }

    pub fn get_i64(&self, key: &str) -> Option<i64> {
        self.get(key)?.trim().parse::<i64>().ok()
    }

    pub fn set_i64(&mut self, key: &str, value: i64) {
        self.set(key, &value.to_string());
    }

    /// Read the file. A missing file is a first run, not an error. A file that will not
    /// parse gives an empty state and keeps the reason, and the bytes are left alone: the
    /// next save overwrites them, and nothing here deletes what it could not read.
    pub fn load(path: &Path) -> Self {
        let text = match std::fs::read_to_string(path) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Self::default(),
            Err(e) => {
                return Self {
                    values: BTreeMap::new(),
                    load_error: Some(format!("{}: {}", path.display(), e)),
                }
            }
        };
        let parsed: serde_json::Value = match serde_json::from_str(&text) {
            Ok(v) => v,
            Err(e) => {
                return Self {
                    values: BTreeMap::new(),
                    load_error: Some(format!("{}: {}", path.display(), e)),
                }
            }
        };
        let Some(map) = parsed.as_object() else {
            return Self {
                values: BTreeMap::new(),
                load_error: Some(format!("{}: not an object of settings", path.display())),
            };
        };
        let mut values = BTreeMap::new();
        for (key, value) in map {
            // A value that is not a string is kept as it was written rather than dropped:
            // a number or a true in the file is someone's setting, not a reason to lose it.
            let text = match value.as_str() {
                Some(s) => s.to_string(),
                None => value.to_string(),
            };
            values.insert(key.clone(), text);
        }
        Self {
            values,
            load_error: None,
        }
    }

    /// Write the file in one step: the bytes go to a neighbour and are renamed over the
    /// old file, so a crash mid-write leaves the previous settings rather than half a file.
    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        if let Some(dir) = path.parent() {
            if !dir.as_os_str().is_empty() {
                std::fs::create_dir_all(dir)?;
            }
        }
        let mut out = String::from("{\n");
        for (i, (key, value)) in self.values.iter().enumerate() {
            if i > 0 {
                out.push_str(",\n");
            }
            out.push_str(&format!(
                "  {}: {}",
                serde_json::Value::String(key.clone()),
                serde_json::Value::String(value.clone())
            ));
        }
        out.push_str("\n}\n");
        let tmp = path.with_extension("tmp");
        {
            let mut f = std::fs::File::create(&tmp)?;
            f.write_all(out.as_bytes())?;
            f.sync_all()?;
        }
        std::fs::rename(&tmp, path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn dir(name: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!("oblak-ui-{}-{}", std::process::id(), name));
        let _ = std::fs::remove_dir_all(&p);
        p
    }

    // What is written comes back, including a key this version has never heard of: a newer
    // version's setting must survive an older version saving the file.
    #[test]
    fn values_round_trip_through_the_file() {
        let d = dir("round");
        let path = d.join("ui_state.json");
        let mut ui = UiState::new();
        ui.set("theme", "slack dark");
        ui.set_bool("presence in sidebar", true);
        ui.set_i64("history per channel", 200);
        ui.set("from a newer version", "kept");
        ui.save(&path).expect("save");
        let back = UiState::load(&path);
        assert!(back.load_error.is_none());
        assert_eq!(back.get("theme"), Some("slack dark"));
        assert_eq!(back.get_bool("presence in sidebar"), Some(true));
        assert_eq!(back.get_i64("history per channel"), Some(200));
        assert_eq!(back.get("from a newer version"), Some("kept"));
        assert_eq!(back.len(), 4);
    }

    // A missing file is a first run: empty, no complaint.
    #[test]
    fn a_missing_file_is_a_first_run() {
        let ui = UiState::load(&dir("missing").join("ui_state.json"));
        assert!(ui.is_empty());
        assert!(ui.load_error.is_none());
    }

    // A file that will not parse costs the values in it and nothing else, and says why.
    #[test]
    fn a_broken_file_loads_empty_and_says_so() {
        let d = dir("broken");
        std::fs::create_dir_all(&d).unwrap();
        let path = d.join("ui_state.json");
        std::fs::write(&path, "{ this is not json").unwrap();
        let ui = UiState::load(&path);
        assert!(ui.is_empty());
        assert!(ui.load_error.is_some(), "the reason is kept");
        // The bytes are still there: nothing deletes what it could not read.
        assert!(std::fs::read_to_string(&path).unwrap().contains("not json"));
    }

    // Values that are not strings are kept as they were written, and a setting that makes
    // no sense as a number or a switch reads as unknown rather than as a wrong answer.
    #[test]
    fn odd_values_are_kept_and_read_carefully() {
        let d = dir("odd");
        std::fs::create_dir_all(&d).unwrap();
        let path = d.join("ui_state.json");
        std::fs::write(&path, r#"{"history per channel": 200, "image previews": true, "density": "maybe", "thread pane width": "45%"}"#).unwrap();
        let ui = UiState::load(&path);
        assert_eq!(
            ui.get_i64("history per channel"),
            Some(200),
            "a number in the file is a number"
        );
        assert_eq!(
            ui.get_bool("image previews"),
            Some(true),
            "a true in the file is on"
        );
        assert_eq!(
            ui.get_bool("density"),
            None,
            "a word that is neither is unknown"
        );
        assert_eq!(
            ui.get_i64("thread pane width"),
            None,
            "45% is not a number of lines"
        );
    }

    // Saving makes the directory it needs, and the write does not leave the half-written
    // neighbour behind.
    #[test]
    fn save_makes_the_directory_and_leaves_no_neighbour() {
        let d = dir("mkdir");
        let path = d.join("nested").join("ui_state.json");
        let mut ui = UiState::new();
        ui.set("theme", "slack light");
        ui.save(&path).expect("save");
        assert!(path.exists());
        assert!(
            !path.with_extension("tmp").exists(),
            "the temporary file is gone"
        );
        assert_eq!(UiState::load(&path).get("theme"), Some("slack light"));
    }
}
