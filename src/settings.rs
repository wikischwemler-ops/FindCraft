use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

static ENGLISH: AtomicBool = AtomicBool::new(false);

/// Text in the chosen language.
pub fn t(de: &'static str, en: &'static str) -> &'static str {
    if ENGLISH.load(Relaxed) { en } else { de }
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub roots: String,
    pub english: bool,
    pub check_updates: bool,
    pub name_regex: bool,
    pub name_case: bool,
    pub full_path: bool,
    pub content_regex: bool,
    pub content_case: bool,
    pub binary: bool,
    pub skip_noise: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            roots: std::env::var("USERPROFILE").unwrap_or_else(|_| "C:\\".into()),
            english: false,
            check_updates: true,
            name_regex: false,
            name_case: false,
            full_path: false,
            content_regex: false,
            content_case: false,
            binary: false,
            skip_noise: false,
        }
    }
}

fn file() -> PathBuf {
    std::env::var_os("APPDATA").map_or_else(std::env::temp_dir, PathBuf::from).join("FindCraft").join("settings.json")
}

impl Settings {
    pub fn load() -> Self {
        let s: Settings = std::fs::read(file()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        s.apply();
        s
    }
    pub fn apply(&self) {
        ENGLISH.store(self.english, Relaxed);
    }
    pub fn save(&self) {
        let f = file();
        if let (Some(d), Ok(b)) = (f.parent(), serde_json::to_vec_pretty(self)) {
            let _ = std::fs::create_dir_all(d);
            let _ = std::fs::write(f, b);
        }
    }
}
