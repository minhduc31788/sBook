use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum DictSource {
    Name,
    VietPhrase,
    PhienAm,
    PrivateName,
    PrivateVietPhrase,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QtSegment {
    pub src_start: u32,
    pub src_len: u32,
    pub trans_start: u32,
    pub trans_len: u32,
    pub source: DictSource,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QtResult {
    pub text: String,
    pub segments: Vec<QtSegment>,
}

pub fn ping_qt() -> String {
    "core-qt ready".to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_ping_qt() {
        assert_eq!(ping_qt(), "core-qt ready");
    }
}