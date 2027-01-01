use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

static GERMAN: AtomicBool = AtomicBool::new(false);

/// Text in the chosen language.
pub fn t(de: &'static str, en: &'static str) -> &'static str {
    if GERMAN.load(Relaxed) { de } else { en }
}

/// A search from the history or a stored one.
#[derive(Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Saved {
    pub title: String,
    pub roots: String,
    pub query: findcraft::query::Query,
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub roots: String,
    /// English is the default.
    pub german: bool,
    pub check_updates: bool,
    /// "light" (default), "dark" or "system" (like Windows).
    pub mode: String,
    /// Id of the colour theme.
    pub colors: String,
    pub name_regex: bool,
    pub name_case: bool,
    pub name_word: bool,
    pub full_path: bool,
    pub content_regex: bool,
    pub content_case: bool,
    pub content_word: bool,
    pub binary: bool,
    pub skip_noise: bool,
    pub hide_hidden: bool,
    pub in_zip: bool,
    pub no_docs: bool,
    /// The preview below the hits was closed.
    pub no_preview: bool,
    /// Height of the preview, 0 = automatic.
    pub preview_height: f32,
    /// Width of the folder column, 0 = automatic.
    pub folder_width: f32,
    /// The bars in the side bar compare sizes, not numbers of files.
    pub by_size: bool,
    pub recent: Vec<Saved>,
    pub stored: Vec<Saved>,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            roots: std::env::var("USERPROFILE").unwrap_or_else(|_| "C:\\".into()),
            german: false,
            check_updates: true,
            mode: crate::palette::DEFAULT_MODE.id().into(),
            colors: crate::palette::DEFAULT_ID.into(),
            name_regex: false,
            name_case: false,
            name_word: false,
            full_path: false,
            content_regex: false,
            content_case: false,
            content_word: false,
            binary: false,
            skip_noise: false,
            hide_hidden: false,
            in_zip: false,
            no_docs: false,
            no_preview: false,
            preview_height: 0.0,
            folder_width: 0.0,
            by_size: false,
            recent: vec![],
            stored: vec![],
        }
    }
}

fn file() -> PathBuf {
    std::env::var_os("APPDATA").map_or_else(std::env::temp_dir, PathBuf::from).join("FindCraft").join("settings.json")
}

impl Settings {
    pub fn load() -> Self {
        let mut s: Settings = std::fs::read(file()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        if s.colors == "apple" {
            s.colors = "arctic".into(); // id of version 0.2.3
        }
        if s.colors == "github" {
            s.colors = "harbor".into(); // id of version 0.2.8
        }
        s.apply();
        s
    }
    pub fn apply(&self) {
        GERMAN.store(self.german, Relaxed);
    }
    pub fn save(&self) {
        let f = file();
        if let (Some(d), Ok(b)) = (f.parent(), serde_json::to_vec_pretty(self)) {
            let _ = std::fs::create_dir_all(d);
            let _ = std::fs::write(f, b);
        }
    }
}
