use anyhow::{anyhow, Context};
use base64::Engine;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;
use std::sync::Mutex;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GoogleTtsConfig {
    pub user_agent: String,
    pub rpc_id: String,
    pub refresh_seconds: u64,
    pub max_chunk_chars: usize,
    pub preload_chunks: usize,
    pub language_code: String,
}

impl Default for GoogleTtsConfig {
    fn default() -> Self {
        Self {
            user_agent: "Mozilla/5.0 (iPhone; CPU iPhone OS 27_0 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/27.0 Mobile/15E148 Safari/604.1".to_string(),
            rpc_id: "jQ1olc".to_string(),
            refresh_seconds: 660,
            max_chunk_chars: 220,
            preload_chunks: 3,
            language_code: "vi-VN".to_string(),
        }
    }
}

impl GoogleTtsConfig {
    pub fn load_or_init(config_dir: &Path) -> Self {
        let path = config_dir.join("google_tts.json");
        if let Ok(raw) = fs::read_to_string(&path) {
            if let Ok(parsed) = serde_json::from_str::<GoogleTtsConfig>(&raw) {
                return parsed;
            }
        }
        let def = Self::default();
        if let Ok(pretty) = serde_json::to_string_pretty(&def) {
            let _ = fs::create_dir_all(config_dir);
            let _ = fs::write(path, pretty);
        }
        def
    }
}

struct CachedToken {
    f_sid: String,
    bl: String,
    fetched_at: Instant,
}

pub struct GoogleTtsClient {
    http: reqwest::Client,
    token: Mutex<Option<CachedToken>>,
}

impl Default for GoogleTtsClient {
    fn default() -> Self {
        Self::new()
    }
}

impl GoogleTtsClient {
    pub fn new() -> Self {
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(15))
            .build()
            .unwrap_or_else(|_| reqwest::Client::new());
        Self {
            http,
            token: Mutex::new(None),
        }
    }

    async fn ensure_tokens(&self, cfg: &GoogleTtsConfig) -> anyhow::Result<(String, String)> {
        if let Ok(guard) = self.token.lock() {
            if let Some(cached) = guard.as_ref() {
                if cached.fetched_at.elapsed().as_secs() < cfg.refresh_seconds {
                    return Ok((cached.f_sid.clone(), cached.bl.clone()));
                }
            }
        }

        let html = self
            .http
            .get("https://translate.google.com/")
            .header("User-Agent", &cfg.user_agent)
            .send()
            .await?
            .text()
            .await?;

        let f_sid = extract_between(&html, "\"FdrFJe\":\"", "\"").unwrap_or_default();
        let bl = extract_between(&html, "\"cfb2h\":\"", "\"")
            .unwrap_or_else(|| "boq_translate-webserver_20261201.00_p0".to_string());

        if let Ok(mut guard) = self.token.lock() {
            *guard = Some(CachedToken {
                f_sid: f_sid.clone(),
                bl: bl.clone(),
                fetched_at: Instant::now(),
            });
        }

        Ok((f_sid, bl))
    }

    pub async fn synthesize_mp3(&self, text: &str, cfg: &GoogleTtsConfig) -> anyhow::Result<Vec<u8>> {
        let clean = text.trim();
        if clean.is_empty() {
            return Ok(Vec::new());
        }

        let (f_sid, bl) = self.ensure_tokens(cfg).await?;
        let url = format!(
            "https://translate.google.com/_/TranslateWebserverUi/data/batchexecute?rpcids={}&f.sid={}&bl={}&hl=vi&soc-app=1&soc-platform=1&soc-device=1&rt=c",
            urlencoding::encode(&cfg.rpc_id),
            urlencoding::encode(&f_sid),
            urlencoding::encode(&bl),
        );

        let inner_payload = serde_json::json!([clean, cfg.language_code, serde_json::Value::Null, "null"]).to_string();
        let outer_payload = serde_json::json!([[[cfg.rpc_id, inner_payload, serde_json::Value::Null, "generic"]]]).to_string();
        let form_body = format!("f.req={}", urlencoding::encode(&outer_payload));

        let resp_text = self
            .http
            .post(&url)
            .header("User-Agent", &cfg.user_agent)
            .header("Content-Type", "application/x-www-form-urlencoded;charset=UTF-8")
            .body(form_body)
            .send()
            .await?
            .text()
            .await?;

        let b64 = extract_audio_base64(&resp_text)
            .context("Google TTS response did not contain audio payload")?;
        let audio = base64::engine::general_purpose::STANDARD
            .decode(b64.as_bytes())
            .map_err(|e| anyhow!("Base64 audio decode error: {e}"))?;
        Ok(audio)
    }
}

pub fn split_vietnamese_sentences(text: &str, max_chars: usize) -> Vec<String> {
    let limit = max_chars.max(40);
    let mut chunks = Vec::new();
    let mut current = String::new();

    for raw_line in text.lines() {
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }
        for ch in line.chars() {
            current.push(ch);
            let is_sentence_end = matches!(ch, '.' | '!' | '?' | ';' | '…');
            let is_soft_break = matches!(ch, ',' | ':') && current.chars().count() >= limit / 2;

            if is_sentence_end || is_soft_break || current.chars().count() >= limit {
                let piece = current.trim().to_string();
                if !piece.is_empty() {
                    chunks.push(piece);
                }
                current.clear();
            }
        }
        let rem = current.trim().to_string();
        if !rem.is_empty() {
            chunks.push(rem);
            current.clear();
        }
    }

    chunks
}

fn extract_between(haystack: &str, start: &str, end: &str) -> Option<String> {
    let s_idx = haystack.find(start)? + start.len();
    let rest = &haystack[s_idx..];
    let e_idx = rest.find(end)?;
    Some(rest[..e_idx].to_string())
}

fn extract_audio_base64(resp: &str) -> Option<String> {
    for line in resp.lines() {
        let trimmed = line.trim();
        if !trimmed.starts_with('[') {
            continue;
        }
        if let Ok(val) = serde_json::from_str::<serde_json::Value>(trimmed) {
            if let Some(inner_str) = val.pointer("/0/2").and_then(|v| v.as_str()) {
                if let Ok(inner_val) = serde_json::from_str::<serde_json::Value>(inner_str) {
                    if let Some(b64) = inner_val.pointer("/0").and_then(|v| v.as_str()) {
                        if !b64.is_empty() {
                            return Some(b64.to_string());
                        }
                    }
                }
            }
        }
    }
    None
}

pub fn ping_tts() -> String {
    "core-tts ready".to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_sentence_splitting() {
        let sample = "Chương 1: Khởi đầu mới. Trời hôm nay rất đẹp! Bạn đã sẵn sàng chưa?";
        let parts = split_vietnamese_sentences(sample, 100);
        assert_eq!(parts.len(), 3);
        assert_eq!(parts[0], "Chương 1: Khởi đầu mới.");
    }
}