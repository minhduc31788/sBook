use serde::{Deserialize, Serialize};
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TtsConfig {
    pub language_code: String,
    pub voice_name: String,
    pub speaking_rate: f64,
    pub max_chunk_chars: usize,
}

impl Default for TtsConfig {
    fn default() -> Self {
        Self {
            language_code: "vi-VN".to_string(),
            voice_name: "vi-VN-Standard-A".to_string(),
            speaking_rate: 1.0,
            max_chunk_chars: 280,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct TtsSegment {
    pub index: usize,
    pub text: String,
    pub cache_key: String,
}

pub fn split_vietnamese_paragraphs(text: &str, max_chunk_chars: usize) -> Vec<String> {
    let limit = max_chunk_chars.max(60);
    let mut chunks = Vec::new();
    let mut current = String::new();

    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            if !current.is_empty() {
                chunks.push(current.trim().to_string());
                current.clear();
            }
            continue;
        }

        for sentence in split_sentences_vn(trimmed) {
            let s = sentence.trim();
            if s.is_empty() {
                continue;
            }
            if s.chars().count() > limit {
                if !current.is_empty() {
                    chunks.push(current.trim().to_string());
                    current.clear();
                }
                chunks.extend(split_long_clause(s, limit));
                continue;
            }

            let sep_len = if current.is_empty() { 0 } else { 1 };
            let next_len = current.chars().count() + sep_len + s.chars().count();
            if next_len > limit && !current.is_empty() {
                chunks.push(current.trim().to_string());
                current.clear();
            }
            if !current.is_empty() {
                current.push(' ');
            }
            current.push_str(s);
        }
    }

    if !current.trim().is_empty() {
        chunks.push(current.trim().to_string());
    }

    chunks
}

fn split_sentences_vn(input: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let mut buf = String::new();

    for c in input.chars() {
        buf.push(c);
        if matches!(c, '.' | '!' | '?' | '…' | ';') {
            parts.push(buf.clone());
            buf.clear();
        }
    }

    if !buf.trim().is_empty() {
        parts.push(buf);
    }

    parts
}

fn split_long_clause(clause: &str, limit: usize) -> Vec<String> {
    let mut out = Vec::new();
    let mut buf = String::new();

    for word in clause.split_whitespace() {
        let w_len = word.chars().count();
        let sep = if buf.is_empty() { 0 } else { 1 };
        if buf.chars().count() + sep + w_len > limit && !buf.is_empty() {
            out.push(buf.trim().to_string());
            buf.clear();
        }
        if !buf.is_empty() {
            buf.push(' ');
        }
        buf.push_str(word);
    }

    if !buf.trim().is_empty() {
        out.push(buf.trim().to_string());
    }

    out
}

pub fn build_cache_key(config: &TtsConfig, text: &str) -> String {
    let mut hasher = DefaultHasher::new();
    config.language_code.hash(&mut hasher);
    config.voice_name.hash(&mut hasher);
    config.speaking_rate.to_bits().hash(&mut hasher);
    text.trim().hash(&mut hasher);
    format!("tts_{:016x}", hasher.finish())
}

pub fn cache_file_path<P: AsRef<Path>>(cache_dir: P, cache_key: &str, ext: &str) -> PathBuf {
    let clean_ext = ext.trim_start_matches('.');
    cache_dir
        .as_ref()
        .join(format!("{cache_key}.{clean_ext}"))
}

pub fn build_segments(config: &TtsConfig, text: &str) -> Vec<TtsSegment> {
    split_vietnamese_paragraphs(text, config.max_chunk_chars)
        .into_iter()
        .enumerate()
        .map(|(index, seg_text)| {
            let cache_key = build_cache_key(config, &seg_text);
            TtsSegment {
                index,
                text: seg_text,
                cache_key,
            }
        })
        .collect()
}

pub fn build_google_tts_payload(config: &TtsConfig, text: &str) -> serde_json::Value {
    serde_json::json!({
        "input": {
            "text": text
        },
        "voice": {
            "languageCode": config.language_code,
            "name": config.voice_name
        },
        "audioConfig": {
            "audioEncoding": "MP3",
            "speakingRate": config.speaking_rate
        }
    })
}
