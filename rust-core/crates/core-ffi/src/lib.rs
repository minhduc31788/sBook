use std::path::PathBuf;

uniffi::setup_scaffolding!();

#[derive(Debug, uniffi::Record)]
pub struct EngineStatus {
    pub scraper: String,
    pub qt: String,
    pub tts: String,
}

#[uniffi::export]
pub fn init_runtime(documents_path: String) -> Result<EngineStatus, BridgeError> {
    let doc_dir = PathBuf::from(&documents_path);
    core_storage::ensure_user_dirs(&doc_dir)
        .map_err(|e| BridgeError::IoError { msg: e.to_string() })?;
    let _ = core_storage::append_log(&doc_dir, "INFO", "Rust runtime initialized");

    Ok(EngineStatus {
        scraper: core_scraper::ping_scraper(),
        qt: core_qt::ping_qt(),
        tts: core_tts::ping_tts(),
    })
}

#[derive(Debug, thiserror::Error, uniffi::Error)]
pub enum BridgeError {
    #[error("I/O error: {msg}")]
    IoError { msg: String },
}
