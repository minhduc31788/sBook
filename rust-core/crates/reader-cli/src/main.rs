use core_qt::{QtEngine, QtOptions};
use core_tts::{split_vietnamese_sentences, GoogleTtsConfig};
use std::path::PathBuf;

fn main() -> anyhow::Result<()> {
    let base = PathBuf::from("./.sbook-dev-data");
    core_storage::ensure_user_dirs(&base)?;
    let tts_cfg = GoogleTtsConfig::load_or_init(&base.join("Config"));

    let qt = QtEngine::new();
    qt.load_shared_dir(&base.join("Dictionaries"))?;
    let sample = qt.translate("林动修炼", None, &QtOptions::default());
    let sentences = split_vietnamese_sentences(&sample.text, tts_cfg.max_chunk_chars);

    println!("QT output: {}", sample.text);
    println!("TTS chunks: {:?}", sentences);
    Ok(())
}