use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BookmarkItem {
    pub book_id: String,
    pub ext_id: String,
    pub title: String,
    pub author: String,
    pub cover: String,
    pub last_chapter_title: String,
    pub last_chapter_input: String,
    pub updated_at: u64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AppStateFile {
    pub bookmarks: Vec<BookmarkItem>,
    pub extension_configs: HashMap<String, HashMap<String, serde_json::Value>>,
}

pub fn ensure_user_dirs(documents_dir: &Path) -> std::io::Result<()> {
    fs::create_dir_all(documents_dir.join("Extensions"))?;
    fs::create_dir_all(documents_dir.join("Dictionaries"))?;
    fs::create_dir_all(documents_dir.join("Config"))?;
    fs::create_dir_all(documents_dir.join("logs"))?;
    Ok(())
}

pub fn load_state(documents_dir: &Path) -> AppStateFile {
    let path = documents_dir.join("Config/state.json");
    fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

pub fn save_state(documents_dir: &Path, state: &AppStateFile) -> anyhow::Result<()> {
    ensure_user_dirs(documents_dir)?;
    let path = documents_dir.join("Config/state.json");
    let tmp = documents_dir.join("Config/state.json.tmp");
    let json = serde_json::to_string_pretty(state)?;
    fs::write(&tmp, json)?;
    fs::rename(tmp, path)?;
    Ok(())
}

pub fn append_log(documents_dir: &Path, level: &str, message: &str) -> std::io::Result<()> {
    let log_dir = documents_dir.join("logs");
    fs::create_dir_all(&log_dir)?;
    let log_path: PathBuf = log_dir.join("app.log");

    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);

    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(log_path)?;
    writeln!(file, "[{ts}] [{level}] {message}")?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_state_roundtrip() {
        let base = std::env::temp_dir().join("sbook_test_state");
        let _ = fs::remove_dir_all(&base);
        let mut st = AppStateFile::default();
        st.bookmarks.push(BookmarkItem {
            book_id: "b1".to_string(),
            ext_id: "ext1".to_string(),
            title: "Truyện Thử Nghiệm".to_string(),
            author: "Tác Giả".to_string(),
            cover: String::new(),
            last_chapter_title: "Chương 1".to_string(),
            last_chapter_input: "c1".to_string(),
            updated_at: 100,
        });
        save_state(&base, &st).unwrap();
        let loaded = load_state(&base);
        assert_eq!(loaded.bookmarks.len(), 1);
        assert_eq!(loaded.bookmarks[0].title, "Truyện Thử Nghiệm");
        let _ = fs::remove_dir_all(&base);
    }
}