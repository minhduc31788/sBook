use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SavedBook {
    pub id: String,
    pub title: String,
    pub cover_url: String,
    pub chapter_url: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct BookShelf {
    pub books: Vec<SavedBook>,
}

pub fn ensure_dirs(root: &Path) -> std::io::Result<()> {
    fs::create_dir_all(root.join("extensions"))?;
    fs::create_dir_all(root.join("dicts"))?;
    Ok(())
}

pub fn load_shelf(root: &Path) -> BookShelf {
    let path = root.join("shelf.json");
    fs::read_to_string(path)
        .ok()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default()
}

pub fn save_shelf(root: &Path, shelf: &BookShelf) -> anyhow::Result<()> {
    ensure_dirs(root)?;
    let path = root.join("shelf.json");
    let json = serde_json::to_string_pretty(shelf)?;
    fs::write(path, json)?;
    Ok(())
}