pub mod dictionary;
pub mod library;
pub mod models;
pub mod scraper;
pub mod tts;

pub use dictionary::{sanitize_keyword, DictionaryTier, MultiTierDictionary};
pub use library::LibraryManager;
pub use models::*;
pub use scraper::{FetchedResponse, PluginScraper};
pub use tts::{
    build_cache_key, build_google_tts_payload, build_segments, cache_file_path,
    split_vietnamese_paragraphs, TtsConfig, TtsSegment,
};
