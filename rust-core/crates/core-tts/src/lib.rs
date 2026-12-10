use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GoogleTtsConfig {
    pub user_agent: String,
    pub rpc_id: String,
    pub refresh_seconds: u64,
    pub max_chunk_chars: usize,
    pub preload_chunks: usize,
}

impl Default for GoogleTtsConfig {
    fn default() -> Self {
        Self {
            user_agent: "Mozilla/5.0 (iPhone; CPU iPhone OS 27_0 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/27.0 Mobile/15E148 Safari/604.1".to_string(),
            rpc_id: "jQ1olc".to_string(),
            refresh_seconds: 660,
            max_chunk_chars: 220,
            preload_chunks: 3,
        }
    }
}

pub fn ping_tts() -> String {
    "core-tts ready".to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_default_config() {
        let cfg = GoogleTtsConfig::default();
        assert_eq!(cfg.rpc_id, "jQ1olc");
        assert_eq!(cfg.preload_chunks, 3);
    }
}
