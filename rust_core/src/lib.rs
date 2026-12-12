pub mod dictionary;
pub mod engine;
pub mod library;
pub mod models;
pub mod scraper;
pub mod tts;

pub use dictionary::{sanitize_keyword, DictionaryTier, MultiTierDictionary};
pub use engine::{AppEngine, CommentTabState, DetailTabState, EngineSnapshot, ReadingSessionState};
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
use std::sync::Mutex;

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

#[no_mangle]
pub unsafe extern "C" fn sbook_free_string(ptr: *mut c_char) {
    if !ptr.is_null() {
        drop(CString::from_raw(ptr));
    }
}

#[no_mangle]
pub unsafe extern "C" fn sbook_engine_new(data_dir_ptr: *const c_char) -> *mut Mutex<AppEngine> {
    let Ok(dir) = read_c_str(data_dir_ptr) else {
        return std::ptr::null_mut();
    };
    Box::into_raw(Box::new(Mutex::new(AppEngine::new(dir))))
}

#[no_mangle]
pub unsafe extern "C" fn sbook_engine_free(engine_ptr: *mut Mutex<AppEngine>) {
    if !engine_ptr.is_null() {
        drop(Box::from_raw(engine_ptr));
    }
}

#[no_mangle]
pub unsafe extern "C" fn sbook_engine_dispatch(
    engine_ptr: *mut Mutex<AppEngine>,
    action_ptr: *const c_char,
    payload_json_ptr: *const c_char,
) -> *mut c_char {
    if engine_ptr.is_null() {
        return err_json("Engine pointer is null");
    }
    let (action, payload) = match (read_c_str(action_ptr), read_c_str(payload_json_ptr)) {
        (Ok(a), Ok(p)) => (a, p),
        _ => return err_json("Invalid arguments"),
    };
    let Ok(mut engine) = (*engine_ptr).lock() else {
        return err_json("Engine lock poisoned");
    };

    let result = match action.as_str() {
        "snapshot" => Ok(()),
        "load_plugin" => {
            let plugin_id = extract_field(&payload, "plugin_id").unwrap_or(payload);
            engine.load_plugin(&plugin_id)
        }
        "set_translation_mode" => {
            let mode_str = extract_field(&payload, "mode").unwrap_or(payload);
            let mode = match mode_str.as_str() {
                "vi" | "vietnamese" => TranslationMode::Vi,
                "han_viet" | "hanviet" => TranslationMode::HanViet,
                _ => TranslationMode::Original,
            };
            engine.set_translation_mode(mode)
        }
        "fetch_home" => {
            let q: HomeQuery = serde_json::from_str(&payload).unwrap_or_default();
            engine.fetch_home(q)
        }
        "load_more_home" => engine.load_more_home().map(|_| ()),
        "fetch_search" => {
            let q: SearchQuery = serde_json::from_str(&payload).unwrap_or_default();
            engine.fetch_search(q)
        }
        "load_more_search" => engine.load_more_search().map(|_| ()),
        "open_detail" => {
            let url = extract_field(&payload, "url").unwrap_or(payload);
            engine.open_detail(&url)
        }
        "open_toc_tab" => engine.open_toc_tab(),
        "load_more_toc" => engine.load_more_toc().map(|_| ()),
        "open_comment_tab" => engine.open_comment_tab(),
        "load_more_comments" => engine.load_more_comments().map(|_| ()),
        "open_chapter" => {
            let book_url = extract_field(&payload, "book_url").unwrap_or_default();
            let chapter_url = extract_field(&payload, "chapter_url").unwrap_or_default();
            let chapter_id = extract_field(&payload, "chapter_id").unwrap_or_default();
            let chapter_title = extract_field(&payload, "chapter_title").unwrap_or_default();
            engine.open_chapter(&book_url, &chapter_url, &chapter_id, &chapter_title)
        }
        "on_chapter_reach_end" => engine.on_chapter_reach_end().map(|_| ()),
        "on_tts_segment_completed" => engine.on_tts_segment_completed().map(|_| ()),
        "update_session" => match serde_json::from_str::<PluginSession>(&payload) {
            Ok(s) => engine.update_session(s),
            Err(e) => Err(format!("Invalid session JSON: {e}")),
        },
        _ => Err(format!("Unknown action: {action}")),
    };

    match result {
        Ok(()) => ok_json(engine.snapshot()),
        Err(e) => err_json(e),
    }
}

fn extract_field(raw_json: &str, key: &str) -> Option<String> {
    serde_json::from_str::<serde_json::Value>(raw_json)
        .ok()
        .and_then(|v| v.get(key).and_then(|item| item.as_str()).map(|s| s.to_string()))
}
