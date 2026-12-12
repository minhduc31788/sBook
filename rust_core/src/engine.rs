use crate::dictionary::{DictionaryTier, MultiTierDictionary};
use crate::library::LibraryManager;
use crate::models::{
    BookDetail, ChapterItem, ChapterPage, CommentNode, HomeConfig, HomeQuery, LibraryBook,
    PagedBooks, PagedComments, PagedToc, PluginMeta, PluginSession, SearchConfig, SearchQuery,
    TocVolume, TranslationMode,
};
use crate::scraper::PluginScraper;
use crate::tts::{build_segments, TtsConfig, TtsSegment};
use serde::Serialize;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize)]
pub struct DetailTabState {
    pub loaded: bool,
    pub is_loading: bool,
    pub next_page: Option<String>,
    pub volumes: Vec<TocVolume>,
    pub chapters: Vec<ChapterItem>,
}

impl Default for DetailTabState {
    fn default() -> Self {
        Self {
            loaded: false,
            is_loading: false,
            next_page: None,
            volumes: Vec::new(),
            chapters: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct CommentTabState {
    pub loaded: bool,
    pub is_loading: bool,
    pub next_page: Option<String>,
    pub items: Vec<CommentNode>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ReadingSessionState {
    pub book_url: String,
    pub current_chapter_url: String,
    pub chapter: ChapterPage,
    pub tts_segments: Vec<TtsSegment>,
    pub current_tts_index: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct EngineSnapshot {
    pub plugin_meta: PluginMeta,
    pub translation_allowed: bool,
    pub translation_mode: TranslationMode,
    pub home_config: HomeConfig,
    pub home_query: HomeQuery,
    pub home_result: PagedBooks,
    pub search_config: SearchConfig,
    pub search_query: SearchQuery,
    pub search_result: PagedBooks,
    pub detail: Option<BookDetail>,
    pub toc_state: DetailTabState,
    pub comment_state: CommentTabState,
    pub reading: Option<ReadingSessionState>,
    pub library: Vec<LibraryBook>,
    pub last_error: Option<String>,
}

pub struct AppEngine {
    data_dir: PathBuf,
    dict: MultiTierDictionary,
    library: LibraryManager,
    scraper: Option<PluginScraper>,
    plugin_meta: PluginMeta,
    translation_mode: TranslationMode,
    home_config: HomeConfig,
    home_query: HomeQuery,
    home_result: PagedBooks,
    search_config: SearchConfig,
    search_query: SearchQuery,
    search_result: PagedBooks,
    detail: Option<BookDetail>,
    toc_state: DetailTabState,
    comment_state: CommentTabState,
    reading: Option<ReadingSessionState>,
    tts_config: TtsConfig,
    last_error: Option<String>,
}

impl AppEngine {
    pub fn new<P: AsRef<Path>>(data_dir: P) -> Self {
        let root = data_dir.as_ref().to_path_buf();
        let mut dict = MultiTierDictionary::new();
        dict.load_from_dir(root.join("dictionary"));

        let library = LibraryManager::load(root.join("library.json"));

        Self {
            data_dir: root,
            dict,
            library,
            scraper: None,
            plugin_meta: PluginMeta::default(),
            translation_mode: TranslationMode::Original,
            home_config: HomeConfig::default(),
            home_query: HomeQuery {
                page: "1".to_string(),
                ..HomeQuery::default()
            },
            home_result: PagedBooks::default(),
            search_config: SearchConfig::default(),
            search_query: SearchQuery {
                page: "1".to_string(),
                ..SearchQuery::default()
            },
            search_result: PagedBooks::default(),
            detail: None,
            toc_state: DetailTabState::default(),
            comment_state: CommentTabState::default(),
            reading: None,
            tts_config: TtsConfig::default(),
            last_error: None,
        }
    }

    pub fn load_plugin(&mut self, plugin_id: &str) -> Result<(), String> {
        let plugin_dir = self.data_dir.join("plugins").join(plugin_id);
        let scraper = PluginScraper::from_plugin_dir(plugin_id, &plugin_dir)?;
        let mut meta = scraper.meta();
        if meta.id.is_empty() {
            meta.id = plugin_id.to_string();
        }
        if meta.name.is_empty() {
            meta.name = plugin_id.to_string();
        }

        let translation_allowed = meta.supports_translation();
        if !translation_allowed {
            self.translation_mode = TranslationMode::Original;
        }

        self.home_config = scraper.home_config();
        self.search_config = scraper.search_config();
        self.plugin_meta = meta;
        self.scraper = Some(scraper);

        self.home_query = HomeQuery {
            tab_id: self.home_config.tabs.first().map(|t| t.id.clone()).unwrap_or_default(),
            tab_url: self.home_config.tabs.first().map(|t| t.url.clone()).unwrap_or_default(),
            filter_id: String::new(),
            genre_id: String::new(),
            page: "1".to_string(),
        };
        self.home_result = PagedBooks::default();
        self.search_result = PagedBooks::default();
        self.detail = None;
        self.toc_state = DetailTabState::default();
        self.comment_state = CommentTabState::default();
        self.last_error = None;

        Ok(())
    }

    pub fn set_translation_mode(&mut self, mode: TranslationMode) -> Result<(), String> {
        if mode != TranslationMode::Original && !self.plugin_meta.supports_translation() {
            return Err("Translation is only available for zh-CN plugins".to_string());
        }
        self.translation_mode = mode;
        Ok(())
    }

    pub fn upsert_dictionary(&mut self, tier: DictionaryTier, source: &str, target: &str) -> bool {
        let ok = self.dict.upsert(tier, source, target);
        if ok {
            let _ = self.dict.save_tier_to_dir(tier, self.data_dir.join("dictionary"));
        }
        ok
    }

    pub fn update_session(&mut self, session: PluginSession) -> Result<(), String> {
        let Some(scraper) = &mut self.scraper else {
            return Err("No active plugin".to_string());
        };
        let dir = self.data_dir.join("plugins").join(&self.plugin_meta.id);
        scraper.update_session(session, Some(dir))
    }

    pub fn fetch_home(&mut self, query: HomeQuery) -> Result<(), String> {
        let Some(scraper) = &self.scraper else {
            return Err("No active plugin".to_string());
        };
        self.home_query = query.clone();
        let mut paged = scraper.home(&query)?;
        paged.items = paged.items.into_iter().map(|b| self.apply_book_translation(b)).collect();
        self.home_result = paged;
        Ok(())
    }

    pub fn load_more_home(&mut self) -> Result<bool, String> {
        let Some(next_page) = self.home_result.next_page.clone() else {
            return Ok(false);
        };
        if next_page.trim().is_empty() {
            return Ok(false);
        }
        let Some(scraper) = &self.scraper else {
            return Err("No active plugin".to_string());
        };
        let mut q = self.home_query.clone();
        q.page = next_page;
        let mut paged = scraper.home(&q)?;
        let mut new_items: Vec<_> = paged
            .items
            .into_iter()
            .map(|b| self.apply_book_translation(b))
            .collect();
        self.home_result.items.append(&mut new_items);
        self.home_result.next_page = paged.next_page;
        self.home_query = q;
        Ok(true)
    }

    pub fn fetch_search(&mut self, query: SearchQuery) -> Result<(), String> {
        let Some(scraper) = &self.scraper else {
            return Err("No active plugin".to_string());
        };
        self.search_query = query.clone();
        let mut paged = scraper.search(&query)?;
        paged.items = paged.items.into_iter().map(|b| self.apply_book_translation(b)).collect();
        self.search_result = paged;
        Ok(())
    }

    pub fn load_more_search(&mut self) -> Result<bool, String> {
        let Some(next_page) = self.search_result.next_page.clone() else {
            return Ok(false);
        };
        if next_page.trim().is_empty() {
            return Ok(false);
        }
        let Some(scraper) = &self.scraper else {
            return Err("No active plugin".to_string());
        };
        let mut q = self.search_query.clone();
        q.page = next_page;
        let mut paged = scraper.search(&q)?;
        let mut new_items: Vec<_> = paged
            .items
            .into_iter()
            .map(|b| self.apply_book_translation(b))
            .collect();
        self.search_result.items.append(&mut new_items);
        self.search_result.next_page = paged.next_page;
        self.search_query = q;
        Ok(true)
    }

    pub fn open_detail(&mut self, url: &str) -> Result<(), String> {
        let Some(scraper) = &self.scraper else {
            return Err("No active plugin".to_string());
        };
        let detail = scraper.detail(url)?;
        self.detail = Some(self.apply_detail_translation(detail));
        self.toc_state = DetailTabState::default();
        self.comment_state = CommentTabState::default();
        Ok(())
    }

    pub fn open_toc_tab(&mut self) -> Result<(), String> {
        if self.toc_state.loaded || self.toc_state.is_loading {
            return Ok(());
        }
        let Some(book_url) = self.detail.as_ref().map(|d| d.url.clone()) else {
            return Err("No book detail loaded".to_string());
        };
        let Some(scraper) = &self.scraper else {
            return Err("No active plugin".to_string());
        };
        self.toc_state.is_loading = true;
        let res = scraper.toc(&book_url, None);
        self.toc_state.is_loading = false;
        let paged: PagedToc = res?;
        self.apply_toc_page(paged, false);
        self.toc_state.loaded = true;
        Ok(())
    }

    pub fn load_more_toc(&mut self) -> Result<bool, String> {
        if !self.toc_state.loaded || self.toc_state.is_loading {
            return Ok(false);
        }
        let Some(next_page) = self.toc_state.next_page.clone() else {
            return Ok(false);
        };
        if next_page.trim().is_empty() {
            return Ok(false);
        }
        let Some(book_url) = self.detail.as_ref().map(|d| d.url.clone()) else {
            return Err("No book detail loaded".to_string());
        };
        let Some(scraper) = &self.scraper else {
            return Err("No active plugin".to_string());
        };
        self.toc_state.is_loading = true;
        let res = scraper.toc(&book_url, Some(next_page));
        self.toc_state.is_loading = false;
        let paged = res?;
        self.apply_toc_page(paged, true);
        Ok(true)
    }

    pub fn open_comment_tab(&mut self) -> Result<(), String> {
        if self.comment_state.loaded || self.comment_state.is_loading {
            return Ok(());
        }
        let Some(book_url) = self.detail.as_ref().map(|d| d.url.clone()) else {
            return Err("No book detail loaded".to_string());
        };
        let Some(scraper) = &self.scraper else {
            return Err("No active plugin".to_string());
        };
        self.comment_state.is_loading = true;
        let res = scraper.comment(&book_url, None);
        self.comment_state.is_loading = false;
        let paged: PagedComments = res?;
        let mut items: Vec<_> = paged
            .items
            .into_iter()
            .map(|c| self.apply_comment_translation(c))
            .collect();
        if !self.comment_state.items.is_empty() {
            self.comment_state.items.append(&mut items);
        } else {
            self.comment_state.items = items;
        }
        self.comment_state.next_page = paged.next_page;
        self.comment_state.loaded = true;
        Ok(())
    }

    pub fn load_more_comments(&mut self) -> Result<bool, String> {
        if !self.comment_state.loaded || self.comment_state.is_loading {
            return Ok(false);
        }
        let Some(next_page) = self.comment_state.next_page.clone() else {
            return Ok(false);
        };
        if next_page.trim().is_empty() {
            return Ok(false);
        }
        let Some(book_url) = self.detail.as_ref().map(|d| d.url.clone()) else {
            return Err("No book detail loaded".to_string());
        };
        let Some(scraper) = &self.scraper else {
            return Err("No active plugin".to_string());
        };
        self.comment_state.is_loading = true;
        let res = scraper.comment(&book_url, Some(next_page));
        self.comment_state.is_loading = false;
        let paged = res?;
        let mut items: Vec<_> = paged
            .items
            .into_iter()
            .map(|c| self.apply_comment_translation(c))
            .collect();
        self.comment_state.items.append(&mut items);
        self.comment_state.next_page = paged.next_page;
        Ok(true)
    }

    pub fn open_chapter(&mut self, book_url: &str, chapter_url: &str, chapter_id: &str, chapter_title: &str) -> Result<(), String> {
        let Some(scraper) = &self.scraper else {
            return Err("No active plugin".to_string());
        };
        let raw_chap = scraper.chap(chapter_url)?;
        let translated_chap = self.apply_chapter_translation(raw_chap);
        let segments = build_segments(&self.tts_config, &translated_chap.content);

        if let Some(detail) = &self.detail {
            let _ = self.library.upsert_book(LibraryBook {
                plugin_id: self.plugin_meta.id.clone(),
                book_id: detail.id.clone(),
                title: detail.title.clone(),
                author: detail.author.clone(),
                cover_url: detail.cover_url.clone(),
                book_url: detail.url.clone(),
                last_chapter_id: Some(chapter_id.to_string()),
                last_chapter_title: Some(translated_chap.title.clone()),
                last_read_at: 0,
            });
        } else if !chapter_title.is_empty() {
            let _ = self.library.update_progress(
                &self.plugin_meta.id,
                book_url,
                chapter_id,
                &translated_chap.title,
            );
        }

        self.reading = Some(ReadingSessionState {
            book_url: book_url.to_string(),
            current_chapter_url: chapter_url.to_string(),
            chapter: translated_chap,
            tts_segments: segments,
            current_tts_index: 0,
        });
        Ok(())
    }

    pub fn advance_chapter_from_toc(&mut self) -> Result<bool, String> {
        let Some(reading) = &self.reading else {
            return Ok(false);
        };
        let ordered = self.collect_readable_toc_items();
        let Some(pos) = ordered
            .iter()
            .position(|item| item.url == reading.current_chapter_url)
        else {
            return Ok(false);
        };
        let Some(next_item) = ordered.get(pos + 1) else {
            return Ok(false);
        };
        let book_url = reading.book_url.clone();
        let next_url = next_item.url.clone();
        let next_id = next_item.id.clone();
        let next_title = next_item.title.clone();
        self.open_chapter(&book_url, &next_url, &next_id, &next_title)?;
        Ok(true)
    }

    pub fn on_chapter_reach_end(&mut self) -> Result<bool, String> {
        self.advance_chapter_from_toc()
    }

    pub fn on_tts_segment_completed(&mut self) -> Result<bool, String> {
        let Some(reading) = &mut self.reading else {
            return Ok(false);
        };
        if reading.current_tts_index + 1 < reading.tts_segments.len() {
            reading.current_tts_index += 1;
            return Ok(true);
        }
        self.advance_chapter_from_toc()
    }

    fn collect_readable_toc_items(&self) -> Vec<ChapterItem> {
        let mut items = Vec::new();
        if !self.toc_state.volumes.is_empty() {
            for vol in &self.toc_state.volumes {
                if let Some(ref u) = vol.url {
                    if !u.trim().is_empty() {
                        items.push(ChapterItem {
                            id: vol.id.clone(),
                            title: vol.title.clone(),
                            url: u.clone(),
                            index: items.len(),
                        });
                    }
                }
                for ch in &vol.chapters {
                    items.push(ch.clone());
                }
            }
        }
        for ch in &self.toc_state.chapters {
            items.push(ch.clone());
        }
        items
    }

    fn apply_toc_page(&mut self, paged: PagedToc, append: bool) {
        let mut vols: Vec<TocVolume> = paged
            .volumes
            .into_iter()
            .map(|v| TocVolume {
                id: v.id,
                title: self.translate_text(&v.title),
                url: v.url,
                chapters: v
                    .chapters
                    .into_iter()
                    .map(|c| ChapterItem {
                        id: c.id,
                        title: self.translate_text(&c.title),
                        url: c.url,
                        index: c.index,
                    })
                    .collect(),
            })
            .collect();

        let mut chaps: Vec<ChapterItem> = paged
            .chapters
            .into_iter()
            .map(|c| ChapterItem {
                id: c.id,
                title: self.translate_text(&c.title),
                url: c.url,
                index: c.index,
            })
            .collect();

        if append {
            self.toc_state.volumes.append(&mut vols);
            self.toc_state.chapters.append(&mut chaps);
        } else {
            self.toc_state.volumes = vols;
            self.toc_state.chapters = chaps;
        }
        self.toc_state.next_page = paged.next_page;
    }

    fn translate_text(&self, raw: &str) -> String {
        if !self.plugin_meta.supports_translation() {
            return raw.to_string();
        }
        match self.translation_mode {
            TranslationMode::Original => raw.to_string(),
            TranslationMode::Vi => self.dict.translate(raw),
            TranslationMode::HanViet => self.dict.translate_han_viet(raw),
        }
    }

    fn apply_book_translation(&self, mut b: crate::models::BookSummary) -> crate::models::BookSummary {
        b.title = self.translate_text(&b.title);
        b.author = self.translate_text(&b.author);
        b.summary = self.translate_text(&b.summary);
        b
    }

    fn apply_detail_translation(&self, mut d: BookDetail) -> BookDetail {
        d.title = self.translate_text(&d.title);
        d.author = self.translate_text(&d.author);
        d.description = self.translate_text(&d.description);
        d.status = self.translate_text(&d.status);
        d
    }

    fn apply_comment_translation(&self, mut c: CommentNode) -> CommentNode {
        c.author = self.translate_text(&c.author);
        c.content = self.translate_text(&c.content);
        c.replies = c
            .replies
            .into_iter()
            .map(|r| self.apply_comment_translation(r))
            .collect();
        c
    }

    fn apply_chapter_translation(&self, mut chap: ChapterPage) -> ChapterPage {
        chap.title = self.translate_text(&chap.title);
        chap.content = self.translate_text(&chap.content);
        chap
    }

    pub fn snapshot(&self) -> EngineSnapshot {
        EngineSnapshot {
            plugin_meta: self.plugin_meta.clone(),
            translation_allowed: self.plugin_meta.supports_translation(),
            translation_mode: self.translation_mode,
            home_config: self.home_config.clone(),
            home_query: self.home_query.clone(),
            home_result: self.home_result.clone(),
            search_config: self.search_config.clone(),
            search_query: self.search_query.clone(),
            search_result: self.search_result.clone(),
            detail: self.detail.clone(),
            toc_state: self.toc_state.clone(),
            comment_state: self.comment_state.clone(),
            reading: self.reading.clone(),
            library: self.library.books().to_vec(),
            last_error: self.last_error.clone(),
        }
    }
}
