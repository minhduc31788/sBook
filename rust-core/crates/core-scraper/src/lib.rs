use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum ExtensionType {
    Novel,
    Comic,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PluginManifest {
    pub id: Option<String>,
    pub name: String,
    pub version: u32,
    #[serde(rename = "type")]
    pub ext_type: ExtensionType,
    pub locale: Option<String>,
}

pub fn ping_scraper() -> String {
    "core-scraper ready".to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_ping_scraper() {
        assert_eq!(ping_scraper(), "core-scraper ready");
    }
}