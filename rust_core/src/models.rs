use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct HomeOption {
    pub id: String,
    pub label: String,
    #[serde(default)]
    pub url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct HomeConfig {
    #[serde(default)]
    pub tabs: Vec<HomeOption>,
    #[serde(default)]
    pub filters: Vec<HomeOption>,
    #[serde(default)]
    pub genres: Vec<HomeOption>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct HomeQuery {
    pub tab_id: String,
    pub tab_url: String,
    pub filter_id: String,
    pub genre_id: String,
    pub page: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct SearchFilterOption {
    pub id: String,
    pub label: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct SearchConfig {
    #[serde(default)]
    pub search_by: Vec<SearchFilterOption>,
    #[serde(default)]
    pub genres: Vec<SearchFilterOption>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct SearchQuery {
    pub query: String,
    pub search_by: String,
    pub genre_id: String,
    pub page: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct BookSummary {
    pub id: String,
    pub title: String,
    pub author: String,
    pub cover_url: String,
    pub summary: String,
    pub url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PagedBooks {
    pub items: Vec<BookSummary>,
    pub next_page: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ChapterItem {
    pub id: String,
    pub title: String,
    pub url: String,
    pub index: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CommentNode {
    pub id: String,
    pub author: String,
    pub content: String,
    pub created_at: String,
    pub replies: Vec<CommentNode>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct BookDetail {
    pub id: String,
    pub title: String,
    pub author: String,
    pub cover_url: String,
    pub description: String,
    pub status: String,
    pub url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ChapterPage {
    pub title: String,
    pub content: String,
    pub prev_url: Option<String>,
    pub next_url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct LibraryBook {
    pub plugin_id: String,
    pub book_id: String,
    pub title: String,
    pub author: String,
    pub cover_url: String,
    pub book_url: String,
    pub last_chapter_id: Option<String>,
    pub last_chapter_title: Option<String>,
    pub last_read_at: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct PluginSession {
    pub user_agent: String,
    pub cookies: String,
    pub bearer_token: String,
}
