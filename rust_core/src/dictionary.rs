use aho_corasick::{AhoCorasick, AhoCorasickBuilder, MatchKind};
use std::collections::HashMap;
use std::fs;
use std::io;
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum DictionaryTier {
    ProperName = 0,
    ProperMain = 1,
    Name = 2,
    Main = 3,
    Mean = 4,
}

impl DictionaryTier {
    pub const ALL: [DictionaryTier; 5] = [
        DictionaryTier::ProperName,
        DictionaryTier::ProperMain,
        DictionaryTier::Name,
        DictionaryTier::Main,
        DictionaryTier::Mean,
    ];

    pub fn file_name(self) -> &'static str {
        match self {
            DictionaryTier::ProperName => "proper_name.tsv",
            DictionaryTier::ProperMain => "proper_main.tsv",
            DictionaryTier::Name => "name.tsv",
            DictionaryTier::Main => "main.tsv",
            DictionaryTier::Mean => "mean.tsv",
        }
    }
}

pub fn sanitize_keyword(raw: &str) -> String {
    raw.chars()
        .filter(|&c| {
            let u = c as u32;
            let is_variation_selector =
                (0xFE00..=0xFE0F).contains(&u) || (0xE0100..=0xE01EF).contains(&u);
            let is_zwj = u == 0x200D;
            let is_emoji_block = (0x1F300..=0x1FAFF).contains(&u)
                || (0x2600..=0x27BF).contains(&u)
                || (0x1F1E6..=0x1F1FF).contains(&u);
            !is_variation_selector && !is_zwj && !is_emoji_block
        })
        .collect::<String>()
        .trim()
        .to_string()
}

struct TierBucket {
    entries: HashMap<String, String>,
    patterns: Vec<String>,
    replacements: Vec<String>,
    automaton: Option<AhoCorasick>,
}

impl TierBucket {
    fn new() -> Self {
        Self {
            entries: HashMap::new(),
            patterns: Vec::new(),
            replacements: Vec::new(),
            automaton: None,
        }
    }

    fn upsert(&mut self, raw_source: &str, target: &str) -> bool {
        let key = sanitize_keyword(raw_source);
        if key.is_empty() {
            return false;
        }
        self.entries.insert(key, target.to_string());
        self.rebuild();
        true
    }

    fn remove(&mut self, raw_source: &str) -> bool {
        let key = sanitize_keyword(raw_source);
        let removed = self.entries.remove(&key).is_some();
        if removed {
            self.rebuild();
        }
        removed
    }

    fn load_str(&mut self, content: &str) {
        self.entries.clear();
        for line in content.lines() {
            let trimmed_line = line.trim_end_matches('\r');
            if trimmed_line.is_empty() || trimmed_line.starts_with('#') {
                continue;
            }
            if let Some((raw_src, raw_dst)) = trimmed_line.split_once('\t') {
                let key = sanitize_keyword(raw_src);
                if !key.is_empty() {
                    self.entries.insert(key, raw_dst.to_string());
                }
            }
        }
        self.rebuild();
    }

    fn save_tsv<P: AsRef<Path>>(&self, path: P) -> io::Result<()> {
        let mut keys: Vec<&String> = self.entries.keys().collect();
        keys.sort();
        let mut out = String::new();
        for k in keys {
            if let Some(v) = self.entries.get(k) {
                out.push_str(k);
                out.push('\t');
                out.push_str(v);
                out.push('\n');
            }
        }
        fs::write(path, out)
    }

    fn rebuild(&mut self) {
        self.patterns.clear();
        self.replacements.clear();
        for (src, dst) in &self.entries {
            self.patterns.push(src.clone());
            self.replacements.push(dst.clone());
        }
        if self.patterns.is_empty() {
            self.automaton = None;
            return;
        }
        self.automaton = AhoCorasickBuilder::new()
            .match_kind(MatchKind::LeftmostLongest)
            .build(&self.patterns)
            .ok();
    }
}

pub struct MultiTierDictionary {
    tiers: [TierBucket; 5],
}

impl Default for MultiTierDictionary {
    fn default() -> Self {
        Self::new()
    }
}

impl MultiTierDictionary {
    pub fn new() -> Self {
        Self {
            tiers: [
                TierBucket::new(),
                TierBucket::new(),
                TierBucket::new(),
                TierBucket::new(),
                TierBucket::new(),
            ],
        }
    }

    fn bucket(&self, tier: DictionaryTier) -> &TierBucket {
        &self.tiers[tier as usize]
    }

    fn bucket_mut(&mut self, tier: DictionaryTier) -> &mut TierBucket {
        &mut self.tiers[tier as usize]
    }

    pub fn upsert(&mut self, tier: DictionaryTier, raw_source: &str, target: &str) -> bool {
        self.bucket_mut(tier).upsert(raw_source, target)
    }

    pub fn remove(&mut self, tier: DictionaryTier, raw_source: &str) -> bool {
        self.bucket_mut(tier).remove(raw_source)
    }

    pub fn load_tier_from_str(&mut self, tier: DictionaryTier, content: &str) {
        self.bucket_mut(tier).load_str(content);
    }

    pub fn load_from_dir<P: AsRef<Path>>(&mut self, dir: P) {
        let base = dir.as_ref();
        for tier in DictionaryTier::ALL {
            let file_path = base.join(tier.file_name());
            if let Ok(content) = fs::read_to_string(&file_path) {
                self.bucket_mut(tier).load_str(&content);
            }
        }
    }

    pub fn save_tier_to_dir<P: AsRef<Path>>(&self, tier: DictionaryTier, dir: P) -> io::Result<()> {
        let file_path = dir.as_ref().join(tier.file_name());
        self.bucket(tier).save_tsv(file_path)
    }

    pub fn save_all_to_dir<P: AsRef<Path>>(&self, dir: P) -> io::Result<()> {
        fs::create_dir_all(dir.as_ref())?;
        for tier in DictionaryTier::ALL {
            self.save_tier_to_dir(tier, dir.as_ref())?;
        }
        Ok(())
    }

    pub fn translate_tier(&self, tier: DictionaryTier, text: &str) -> String {
        let bucket = self.bucket(tier);
        let Some(ac) = &bucket.automaton else {
            return text.to_string();
        };
        let mut out = String::with_capacity(text.len());
        let mut last_end = 0;
        for mat in ac.find_iter(text) {
            if mat.start() >= last_end {
                out.push_str(&text[last_end..mat.start()]);
                let idx = mat.pattern().as_usize();
                out.push_str(&bucket.replacements[idx]);
                last_end = mat.end();
            }
        }
        if last_end < text.len() {
            out.push_str(&text[last_end..]);
        }
        out
    }

    pub fn translate_han_viet(&self, text: &str) -> String {
        self.translate_tier(DictionaryTier::Mean, text)
    }

    pub fn translate(&self, text: &str) -> String {
        let mut current = text.to_string();
        for tier in DictionaryTier::ALL {
            current = self.translate_tier(tier, &current);
        }
        current
    }
}
