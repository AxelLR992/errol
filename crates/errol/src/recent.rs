//! Recently opened diagrams, shown on the welcome screen and in File ▸ Open recent.
//!
//! Stored as JSON in the user's configuration folder:
//! `$XDG_CONFIG_HOME/errol/recent.json` (or `~/.config/errol`) on Linux,
//! `%APPDATA%\errol` on Windows and `~/Library/Application Support/errol` on macOS.

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

/// How many diagrams the list keeps.
pub const MAX_RECENT: usize = 12;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RecentFile {
    pub path: PathBuf,
    /// Diagram name when it was last opened or saved.
    pub name: String,
    /// Seconds since the Unix epoch.
    pub opened: u64,
}

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct RecentFiles {
    pub files: Vec<RecentFile>,
    /// Where the list is saved; `None` keeps it in memory only.
    #[serde(skip)]
    store: Option<PathBuf>,
}

/// Folder holding the app settings (`name` is the app folder: `errol`).
fn config_dir_named(name: &str) -> Option<PathBuf> {
    let env = |k: &str| std::env::var_os(k).filter(|v| !v.is_empty()).map(PathBuf::from);
    let base = if cfg!(target_os = "windows") {
        env("APPDATA")
    } else if cfg!(target_os = "macos") {
        env("HOME").map(|h| h.join("Library/Application Support"))
    } else {
        env("XDG_CONFIG_HOME").or_else(|| env("HOME").map(|h| h.join(".config")))
    };
    base.map(|b| b.join(name))
}

fn config_dir() -> Option<PathBuf> {
    config_dir_named("errol")
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

impl RecentFiles {
    /// Loads the list from the configuration folder (empty if missing or unreadable).
    pub fn load() -> RecentFiles {
        let Some(store) = config_dir().map(|d| d.join("recent.json")) else {
            return RecentFiles::default();
        };
        // Before the project was named Errol, the list lived in a `pdd` folder.
        let legacy = config_dir_named("pdd").map(|d| d.join("recent.json"));
        let mut r: RecentFiles = std::fs::read_to_string(&store)
            .ok()
            .or_else(|| legacy.and_then(|l| std::fs::read_to_string(l).ok()))
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        r.store = Some(store);
        r
    }

    fn save(&self) {
        let Some(store) = &self.store else { return };
        if let Some(dir) = store.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Ok(json) = serde_json::to_string_pretty(self) {
            // Best effort: a missing recent list is not worth an error dialog.
            let _ = errol_core::io::write_atomic(store, json.as_bytes());
        }
    }

    /// Moves (or adds) `path` to the top of the list.
    pub fn touch(&mut self, path: &Path, name: &str) {
        let path = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
        self.files.retain(|f| f.path != path);
        self.files.insert(0, RecentFile { path, name: name.to_string(), opened: now() });
        self.files.truncate(MAX_RECENT);
        self.save();
    }

    pub fn remove(&mut self, path: &Path) {
        self.files.retain(|f| f.path != path);
        self.save();
    }

    pub fn clear(&mut self) {
        self.files.clear();
        self.save();
    }
}

/// "5 minutes ago", "yesterday", "12 days ago"…
pub fn ago(secs: u64) -> String {
    let d = now().saturating_sub(secs);
    let plural = |n: u64, unit: &str| format!("{n} {unit}{} ago", if n == 1 { "" } else { "s" });
    match d {
        0..60 => "just now".into(),
        60..3600 => plural(d / 60, "minute"),
        3600..86400 => plural(d / 3600, "hour"),
        86400..172800 => "yesterday".into(),
        172800..2592000 => plural(d / 86400, "day"),
        2592000..31536000 => plural(d / 2592000, "month"),
        _ => plural(d / 31536000, "year"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn touch_moves_to_top_and_caps() {
        let mut r = RecentFiles::default(); // no store: nothing is written
        for i in 0..MAX_RECENT + 3 {
            r.touch(Path::new(&format!("/nonexistent/d{i}.errol.json")), "x");
        }
        assert_eq!(r.files.len(), MAX_RECENT);
        r.touch(Path::new("/nonexistent/d5.errol.json"), "renamed");
        assert_eq!(r.files[0].path, Path::new("/nonexistent/d5.errol.json"));
        assert_eq!(r.files[0].name, "renamed");
        assert_eq!(r.files.iter().filter(|f| f.path.ends_with("d5.errol.json")).count(), 1);
        r.remove(Path::new("/nonexistent/d5.errol.json"));
        assert!(r.files.iter().all(|f| !f.path.ends_with("d5.errol.json")));
    }

    #[test]
    fn ago_text() {
        assert_eq!(ago(now()), "just now");
        assert_eq!(ago(now() - 120), "2 minutes ago");
        assert_eq!(ago(now() - 3600), "1 hour ago");
        assert_eq!(ago(now() - 90000), "yesterday");
        assert_eq!(ago(now() - 5 * 86400), "5 days ago");
    }
}
