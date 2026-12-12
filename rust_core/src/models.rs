use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct PluginMeta {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub location: String,
}

impl PluginMeta {
    pub fn supports_translation(&self) -> bool {
        self.location.trim().eq_ignore_ascii_case("zh-cn")
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum TranslationMode {
    Original,
    Vi,
    HanViet,
}

impl Default for TranslationMode {
    fn default() -> Self {
        Self::Original
    }
}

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
    #[serde(default)]
    pub tab_id: String,
    #[serde(default)]
    pub tab_url: String,
    #[serde(default)]
    pub filter_id: String,
    #[serde(default)]
    pub genre_id: String,
    #[serde(default)]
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
    #[serde(default)]
    pub query: String,
    #[serde(default)]
    pub search_by: String,
    #[serde(default)]
    pub genre_id: String,
    #[serde(default)]
    pub page: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct BookSummary {
    pub id: String,
    pub title: String,
    pub author: String,
    pub cover_url: String,
    pub summary: String,
    pub url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct PagedBooks {
    pub items: Vec<BookSummary>,
    pub next_page: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct ChapterItem {
    pub id: String,
    pub title: String,
    pub url: String,
    pub index: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct TocVolume {
    #[serde(default)]
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub chapters: Vec<ChapterItem>,
}

impl TocVolume {
    pub fn has_url(&self) -> bool {
        self.url
            .as_deref()
            .map(|u| !u.trim().is_empty())
            .unwrap_or(false)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct PagedToc {
    #[serde(default)]
    pub volumes: Vec<TocVolume>,
    #[serde(default)]
    pub chapters: Vec<ChapterItem>,
    pub next_page: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct CommentNode {
    pub id: String,
    pub author: String,
    pub content: String,
    pub created_at: String,
    #[serde(default)]
    pub replies: Vec<CommentNode>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct PagedComments {
    pub items: Vec<CommentNode>,
    pub next_page: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct BookDetail {
    pub id: String,
    pub title: String,
    pub author: String,
    pub cover_url: String,
    pub description: String,
    pub status: String,
    pub url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct ChapterPage {
    pub title: String,
    pub content: String,
    pub prev_url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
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
    #[serde(default)]
    pub user_agent: String,
    #[serde(default)]
    pub cookies: String,
    #[serde(default)]
    pub bearer_token: String,
}
