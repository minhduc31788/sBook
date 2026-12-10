use core_qt::{QtEngine, QtOptions};
use core_scraper::{invoke_novel_fn, NovelPlugin};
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
pub fn translate_novel_text(dict_dir: String, text: String) -> Result<String, FfiError> {
    let engine = QtEngine::new();
    let _ = engine.load_shared_dir(&PathBuf::from(dict_dir));
    Ok(engine.translate(&text, None, &QtOptions::default()).text)
}

#[uniffi::export]
pub fn scrape_and_translate(
    ext_dir: String,
    dict_dir: String,
    plugin_name: String,
    fn_name: String,
    args_json: Vec<String>,
) -> Result<String, FfiError> {
    let plugin = NovelPlugin {
        id: None,
        name: plugin_name,
        version: 1,
        user_agent: None,
    };
    let raw = invoke_novel_fn(&PathBuf::from(ext_dir), &plugin, &fn_name, &args_json)
        .map_err(|e| FfiError::Failed { msg: e.to_string() })?;

    let engine = QtEngine::new();
    let _ = engine.load_shared_dir(&PathBuf::from(dict_dir));
    Ok(engine.translate(&raw, None, &QtOptions::default()).text)
}
