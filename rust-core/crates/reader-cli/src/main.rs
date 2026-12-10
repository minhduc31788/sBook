use std::path::PathBuf;

fn main() -> anyhow::Result<()> {
    let base = PathBuf::from("./.sbook-dev-data");
    core_storage::ensure_user_dirs(&base)?;
    core_storage::append_log(&base, "INFO", "reader-cli smoke check")?;

    println!("{}", core_scraper::ping_scraper());
    println!("{}", core_qt::ping_qt());
    println!("{}", core_tts::ping_tts());
    println!("Folders ready at: {}", base.display());
    Ok(())
}
