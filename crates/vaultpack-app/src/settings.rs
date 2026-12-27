use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// How many archives the Restore page lists.
const RECENT_MAX: usize = 8;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Settings {
    /// Folder of the last archive saved; the save dialog opens there. Versions before 1.4 kept
    /// a fixed output folder under the name `out_dir`.
    #[serde(default, alias = "out_dir")]
    pub last_dir: String,
    pub level: i32,
    pub theme: i32,
    pub language: i32,
    pub policy: i32,
    /// Look for a new version at start. Missing in settings files from before it existed.
    #[serde(default = "yes")]
    pub auto_update: bool,
    /// Archives made or opened lately, newest first.
    #[serde(default)]
    pub recent: Vec<String>,
}

impl Settings {
    /// Puts an archive at the top of the recent list, once.
    pub fn remember(&mut self, archive: &Path) {
        let p = archive.to_string_lossy().to_string();
        self.recent.retain(|r| !r.eq_ignore_ascii_case(&p));
        self.recent.insert(0, p);
        self.recent.truncate(RECENT_MAX);
    }
}

fn yes() -> bool {
    true
}

impl Default for Settings {
    fn default() -> Self {
        Settings { last_dir: String::new(), level: 1, theme: 0, language: 0, policy: 0, auto_update: true, recent: Vec::new() }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Profile {
    pub items: Vec<String>,
    pub excludes: String,
    pub browsers: bool,
    pub wifi: bool,
    pub programs: bool,
    pub level: i32,
}

pub fn data_dir() -> PathBuf {
    let base = std::env::var("APPDATA").map(PathBuf::from).unwrap_or_else(|_| std::env::temp_dir());
    let dir = base.join("Vaultpack");
    let _ = std::fs::create_dir_all(&dir);
    dir
}

pub fn load() -> Settings {
    std::fs::read(data_dir().join("settings.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

pub fn save(s: &Settings) {
    if let Ok(b) = serde_json::to_vec_pretty(s) {
        let _ = std::fs::write(data_dir().join("settings.json"), b);
    }
}
