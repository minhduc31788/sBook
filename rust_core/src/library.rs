use crate::models::LibraryBook;
use serde::{Deserialize, Serialize};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
struct LibraryStore {
    books: Vec<LibraryBook>,
}

pub struct LibraryManager {
    storage_path: PathBuf,
    books: Vec<LibraryBook>,
}

impl LibraryManager {
    pub fn load<P: AsRef<Path>>(storage_path: P) -> Self {
        let path = storage_path.as_ref().to_path_buf();
        let books = fs::read_to_string(&path)
            .ok()
            .and_then(|raw| serde_json::from_str::<LibraryStore>(&raw).ok())
            .map(|store| store.books)
            .unwrap_or_default();

        Self {
            storage_path: path,
            books,
        }
    }

    pub fn books(&self) -> &[LibraryBook] {
        &self.books
    }

    pub fn contains(&self, plugin_id: &str, book_id: &str) -> bool {
        self.books
            .iter()
            .any(|b| b.plugin_id == plugin_id && b.book_id == book_id)
    }

    pub fn upsert_book(&mut self, mut book: LibraryBook) -> io::Result<()> {
        if book.last_read_at == 0 {
            book.last_read_at = now_unix_seconds();
        }
        if let Some(existing) = self
            .books
            .iter_mut()
            .find(|b| b.plugin_id == book.plugin_id && b.book_id == book.book_id)
        {
            if book.title.is_empty() {
                book.title = existing.title.clone();
            }
            if book.author.is_empty() {
                book.author = existing.author.clone();
            }
            if book.cover_url.is_empty() {
                book.cover_url = existing.cover_url.clone();
            }
            if book.book_url.is_empty() {
                book.book_url = existing.book_url.clone();
            }
            if book.last_chapter_id.is_none() {
                book.last_chapter_id = existing.last_chapter_id.clone();
            }
            if book.last_chapter_title.is_none() {
                book.last_chapter_title = existing.last_chapter_title.clone();
            }
            *existing = book;
        } else {
            self.books.push(book);
        }
        self.sort_by_recent();
        self.save()
    }

    pub fn remove_book(&mut self, plugin_id: &str, book_id: &str) -> io::Result<bool> {
        let before = self.books.len();
        self.books
            .retain(|b| !(b.plugin_id == plugin_id && b.book_id == book_id));
        let changed = self.books.len() != before;
        if changed {
            self.save()?;
        }
        Ok(changed)
    }

    pub fn update_progress(
        &mut self,
        plugin_id: &str,
        book_id: &str,
        chapter_id: &str,
        chapter_title: &str,
    ) -> io::Result<bool> {
        let ts = now_unix_seconds();
        let Some(book) = self
            .books
            .iter_mut()
            .find(|b| b.plugin_id == plugin_id && b.book_id == book_id)
        else {
            return Ok(false);
        };

        book.last_chapter_id = Some(chapter_id.to_string());
        book.last_chapter_title = Some(chapter_title.to_string());
        book.last_read_at = ts;
        self.sort_by_recent();
        self.save()?;
        Ok(true)
    }

    fn sort_by_recent(&mut self) {
        self.books.sort_by(|a, b| b.last_read_at.cmp(&a.last_read_at));
    }

    pub fn save(&self) -> io::Result<()> {
        if let Some(parent) = self.storage_path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent)?;
            }
        }
        let store = LibraryStore {
            books: self.books.clone(),
        };
        let json = serde_json::to_string_pretty(&store)
            .map_err(|e| io::Error::new(io::ErrorKind::Other, e))?;
        fs::write(&self.storage_path, json)
    }
}

fn now_unix_seconds() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}
