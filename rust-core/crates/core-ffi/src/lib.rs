use core_qt::{QtEngine, QtOptions};
use core_scraper::{invoke_novel_fn, NovelPlugin};
use core_storage::{load_shelf, save_shelf, upsert_book, SavedBook};
use std::path::PathBuf;

uniffi::setup_scaffolding!();

#[derive(Debug, thiserror::Error, uniffi::Error)]
pub enum FfiError {
    #[error("{msg}")]
    Failed { msg: String },
}

#[uniffi::export]
pub fn init_sbook_dirs(root_path: String) -> Result<(), FfiError> {
    core_storage::ensure_dirs(&PathBuf::from(root_path))
        .map_err(|e| FfiError::Failed { msg: e.to_string() })
}

#[uniffi::export]
pub fn scrape_novel_fn(
    ext_dir: String,
    plugin_name: String,
    fn_name: String,
    args_json: Vec<String>,
) -> Result<String, FfiError> {
    invoke_novel_fn(
        &PathBuf::from(ext_dir),
        &NovelPlugin {
            id: None,
            name: plugin_name,
            version: 1,
            user_agent: None,
        },
        &fn_name,
        &args_json,
    )
    .map_err(|e| FfiError::Failed { msg: e.to_string() })
}

#[uniffi::export]
pub fn translate_novel_text(dict_dir: String, text: String) -> Result<String, FfiError> {
    let engine = QtEngine::new();
    let _ = engine.load_shared_dir(&PathBuf::from(dict_dir));
    Ok(engine.translate(&text, None, &QtOptions::default()).text)
}

#[uniffi::export]
pub fn add_book_to_shelf(
    root_path: String,
    id: String,
    title: String,
    cover_url: String,
    chapter_url: String,
) -> Result<(), FfiError> {
    let root = PathBuf::from(root_path);
    let mut shelf = load_shelf(&root);
    upsert_book(
        &mut shelf,
        SavedBook {
            id,
            title,
            cover_url,
            chapter_url,
        },
    );
    save_shelf(&root, &shelf).map_err(|e| FfiError::Failed { msg: e.to_string() })
}
