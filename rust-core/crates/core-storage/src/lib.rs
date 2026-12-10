use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

pub fn ensure_user_dirs(documents_dir: &Path) -> std::io::Result<()> {
    fs::create_dir_all(documents_dir.join("Extensions"))?;
    fs::create_dir_all(documents_dir.join("Dictionaries"))?;
    fs::create_dir_all(documents_dir.join("Config"))?;
    fs::create_dir_all(documents_dir.join("logs"))?;
    Ok(())
}

pub fn append_log(documents_dir: &Path, level: &str, message: &str) -> std::io::Result<()> {
    let log_dir = documents_dir.join("logs");
    fs::create_dir_all(&log_dir)?;
    let log_path: PathBuf = log_dir.join("app.log");

    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);

    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(log_path)?;
    writeln!(file, "[{ts}] [{level}] {message}")?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_ensure_and_log() {
        let base = std::env::temp_dir().join("sbook_test_storage");
        let _ = fs::remove_dir_all(&base);
        ensure_user_dirs(&base).unwrap();
        append_log(&base, "INFO", "init ok").unwrap();
        let content = fs::read_to_string(base.join("logs/app.log")).unwrap();
        assert!(content.contains("init ok"));
        let _ = fs::remove_dir_all(&base);
    }
}