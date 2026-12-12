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

use serde::Serialize;
use std::ffi::{CStr, CString};
use std::os::raw::c_char;
use std::path::Path;
use std::sync::{Mutex, OnceLock};

struct AppState {
    dict: MultiTierDictionary,
    dict_dir: Option<String>,
}

static STATE: OnceLock<Mutex<AppState>> = OnceLock::new();

fn global_state() -> &'static Mutex<AppState> {
    STATE.get_or_init(|| {
        Mutex::new(AppState {
            dict: MultiTierDictionary::new(),
            dict_dir: None,
        })
    })
}

#[derive(Serialize)]
struct FfiResponse<T: Serialize> {
    ok: bool,
    data: Option<T>,
    error: Option<String>,
}

fn ok_json<T: Serialize>(data: T) -> *mut c_char {
    let payload = FfiResponse {
        ok: true,
        data: Some(data),
        error: None,
    };
    let text = serde_json::to_string(&payload)
        .unwrap_or_else(|_| "{\"ok\":false,\"error\":\"Serialize error\"}".to_string());
    CString::new(text).unwrap_or_default().into_raw()
}

fn err_json(msg: impl Into<String>) -> *mut c_char {
    let payload: FfiResponse<()> = FfiResponse {
        ok: false,
        data: None,
        error: Some(msg.into()),
    };
    let text = serde_json::to_string(&payload)
        .unwrap_or_else(|_| "{\"ok\":false,\"error\":\"Unknown error\"}".to_string());
    CString::new(text).unwrap_or_default().into_raw()
}

unsafe fn read_c_str(ptr: *const c_char) -> Result<String, String> {
    if ptr.is_null() {
        return Err("Null pointer argument".to_string());
    }
    CStr::from_ptr(ptr)
        .to_str()
        .map(|s| s.to_string())
        .map_err(|e| format!("Invalid UTF-8 string: {e}"))
}

fn parse_tier(tier_id: &str) -> Option<DictionaryTier> {
    match tier_id.trim() {
        "ProperName" | "proper_name" => Some(DictionaryTier::ProperName),
        "ProperMain" | "proper_main" => Some(DictionaryTier::ProperMain),
        "Name" | "name" => Some(DictionaryTier::Name),
        "Main" | "main" => Some(DictionaryTier::Main),
        "Mean" | "mean" => Some(DictionaryTier::Mean),
        _ => None,
    }
}

#[no_mangle]
pub unsafe extern "C" fn sbook_free_string(ptr: *mut c_char) {
    if !ptr.is_null() {
        drop(CString::from_raw(ptr));
    }
}

#[no_mangle]
pub unsafe extern "C" fn sbook_dict_load_dir(dir_ptr: *const c_char) -> *mut c_char {
    let dir = match read_c_str(dir_ptr) {
        Ok(v) => v,
        Err(e) => return err_json(e),
    };
    let Ok(mut state) = global_state().lock() else {
        return err_json("State lock poisoned");
    };
    state.dict.load_from_dir(Path::new(&dir));
    state.dict_dir = Some(dir);
    ok_json(true)
}

#[no_mangle]
pub unsafe extern "C" fn sbook_dict_upsert(
    tier_ptr: *const c_char,
    source_ptr: *const c_char,
    target_ptr: *const c_char,
) -> *mut c_char {
    let (tier_raw, source, target) = match (
        read_c_str(tier_ptr),
        read_c_str(source_ptr),
        read_c_str(target_ptr),
    ) {
        (Ok(t), Ok(s), Ok(d)) => (t, s, d),
        _ => return err_json("Invalid arguments"),
    };
    let Some(tier) = parse_tier(&tier_raw) else {
        return err_json("Invalid dictionary tier");
    };
    let Ok(mut state) = global_state().lock() else {
        return err_json("State lock poisoned");
    };
    let inserted = state.dict.upsert(tier, &source, &target);
    if inserted {
        if let Some(dir) = &state.dict_dir {
            if let Err(e) = state.dict.save_tier_to_dir(tier, Path::new(dir)) {
                return err_json(format!("Failed to save dictionary tier: {e}"));
            }
        }
    }
    ok_json(inserted)
}

#[no_mangle]
pub unsafe extern "C" fn sbook_dict_translate(text_ptr: *const c_char) -> *mut c_char {
    let text = match read_c_str(text_ptr) {
        Ok(v) => v,
        Err(e) => return err_json(e),
    };
    let Ok(state) = global_state().lock() else {
        return err_json("State lock poisoned");
    };
    ok_json(state.dict.translate(&text))
}

#[no_mangle]
pub unsafe extern "C" fn sbook_plugin_call(
    plugin_id_ptr: *const c_char,
    plugin_dir_ptr: *const c_char,
    action_ptr: *const c_char,
    payload_json_ptr: *const c_char,
) -> *mut c_char {
    let (plugin_id, plugin_dir, action, payload_raw) = match (
        read_c_str(plugin_id_ptr),
        read_c_str(plugin_dir_ptr),
        read_c_str(action_ptr),
        read_c_str(payload_json_ptr),
    ) {
        (Ok(a), Ok(b), Ok(c), Ok(d)) => (a, b, c, d),
        _ => return err_json("Invalid plugin arguments"),
    };

    let mut scraper = match PluginScraper::from_plugin_dir(&plugin_id, Path::new(&plugin_dir)) {
        Ok(s) => s,
        Err(e) => return err_json(e),
    };

    match action.as_str() {
        "home_config" => match scraper.home_config() {
            Ok(v) => ok_json(v),
            Err(e) => err_json(e),
        },
        "home" => {
            let query: HomeQuery = serde_json::from_str(&payload_raw).unwrap_or_default();
            match scraper.home(&query) {
                Ok(v) => ok_json(v),
                Err(e) => err_json(e),
            }
        }
        "search_config" => match scraper.search_config() {
            Ok(v) => ok_json(v),
            Err(e) => err_json(e),
        },
        "search" => {
            let query: SearchQuery = serde_json::from_str(&payload_raw).unwrap_or_default();
            match scraper.search(&query) {
                Ok(v) => ok_json(v),
                Err(e) => err_json(e),
            }
        }
        "detail" => {
            let url = extract_field(&payload_raw, "url").unwrap_or(payload_raw);
            match scraper.detail(&url) {
                Ok(v) => ok_json(v),
                Err(e) => err_json(e),
            }
        }
        "toc" => {
            let url = extract_field(&payload_raw, "url").unwrap_or(payload_raw);
            match scraper.toc(&url) {
                Ok(v) => ok_json(v),
                Err(e) => err_json(e),
            }
        }
        "comment" => {
            let url = extract_field(&payload_raw, "url").unwrap_or_default();
            let page = extract_field(&payload_raw, "page");
            match scraper.comment(&url, page) {
                Ok(v) => ok_json(v),
                Err(e) => err_json(e),
            }
        }
        "chap" => {
            let url = extract_field(&payload_raw, "url").unwrap_or(payload_raw);
            match scraper.chap(&url) {
                Ok(v) => ok_json(v),
                Err(e) => err_json(e),
            }
        }
        "update_session" => {
            let session: PluginSession = match serde_json::from_str(&payload_raw) {
                Ok(s) => s,
                Err(e) => return err_json(format!("Invalid session JSON: {e}")),
            };
            match scraper.update_session(session, Some(Path::new(&plugin_dir))) {
                Ok(()) => ok_json(true),
                Err(e) => err_json(e),
            }
        }
        _ => err_json(format!("Unknown plugin action: {action}")),
    }
}

#[no_mangle]
pub unsafe extern "C" fn sbook_library_call(
    storage_path_ptr: *const c_char,
    action_ptr: *const c_char,
    payload_json_ptr: *const c_char,
) -> *mut c_char {
    let (storage_path, action, payload_raw) = match (
        read_c_str(storage_path_ptr),
        read_c_str(action_ptr),
        read_c_str(payload_json_ptr),
    ) {
        (Ok(a), Ok(b), Ok(c)) => (a, b, c),
        _ => return err_json("Invalid library arguments"),
    };

    let mut manager = LibraryManager::load(Path::new(&storage_path));
    match action.as_str() {
        "list" => ok_json(manager.books()),
        "upsert" => {
            let book: LibraryBook = match serde_json::from_str(&payload_raw) {
                Ok(b) => b,
                Err(e) => return err_json(format!("Invalid LibraryBook JSON: {e}")),
            };
            match manager.upsert_book(book) {
                Ok(()) => ok_json(true),
                Err(e) => err_json(format!("Library save error: {e}")),
            }
        }
        "remove" => {
            let plugin_id = extract_field(&payload_raw, "plugin_id").unwrap_or_default();
            let book_id = extract_field(&payload_raw, "book_id").unwrap_or_default();
            match manager.remove_book(&plugin_id, &book_id) {
                Ok(removed) => ok_json(removed),
                Err(e) => err_json(format!("Library remove error: {e}")),
            }
        }
        "progress" => {
            let plugin_id = extract_field(&payload_raw, "plugin_id").unwrap_or_default();
            let book_id = extract_field(&payload_raw, "book_id").unwrap_or_default();
            let chapter_id = extract_field(&payload_raw, "chapter_id").unwrap_or_default();
            let chapter_title = extract_field(&payload_raw, "chapter_title").unwrap_or_default();
            match manager.update_progress(&plugin_id, &book_id, &chapter_id, &chapter_title) {
                Ok(updated) => ok_json(updated),
                Err(e) => err_json(format!("Progress update error: {e}")),
            }
        }
        _ => err_json(format!("Unknown library action: {action}")),
    }
}

#[no_mangle]
pub unsafe extern "C" fn sbook_tts_segments(
    config_json_ptr: *const c_char,
    text_ptr: *const c_char,
) -> *mut c_char {
    let (config_raw, text) = match (read_c_str(config_json_ptr), read_c_str(text_ptr)) {
        (Ok(c), Ok(t)) => (c, t),
        _ => return err_json("Invalid TTS arguments"),
    };
    let config: TtsConfig = serde_json::from_str(&config_raw).unwrap_or_default();
    let segments = build_segments(&config, &text);
    ok_json(segments)
}

fn extract_field(raw_json: &str, key: &str) -> Option<String> {
    serde_json::from_str::<serde_json::Value>(raw_json)
        .ok()
        .and_then(|v| v.get(key).and_then(|item| item.as_str()).map(|s| s.to_string()))
}
