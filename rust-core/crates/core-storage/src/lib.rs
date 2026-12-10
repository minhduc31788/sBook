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
    fs::read_to_string(root.join("shelf.json"))
        .ok()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default()
}

pub fn save_shelf(root: &Path, shelf: &BookShelf) -> anyhow::Result<()> {
    ensure_dirs(root)?;
    fs::write(root.join("shelf.json"), serde_json::to_string(shelf)?)?;
    Ok(())
}

pub fn upsert_book(shelf: &mut BookShelf, book: SavedBook) {
    if let Some(existing) = shelf.books.iter_mut().find(|b| b.id == book.id) {
        *existing = book;
        return;
    }
    shelf.books.push(book);
}

pub fn remove_book(shelf: &mut BookShelf, book_id: &str) {
    shelf.books.retain(|b| b.id != book_id);
}
