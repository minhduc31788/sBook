use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::Path;
use std::sync::{Arc, RwLock};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum DictSource {
    Name,
    VietPhrase,
    PhienAm,
    PrivateName,
    PrivateVietPhrase,
    Literal,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct QtSegment {
    pub src_start: u32,
    pub src_len: u32,
    pub trans_start: u32,
    pub trans_len: u32,
    pub src_text: String,
    pub trans_text: String,
    pub source: DictSource,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QtResult {
    pub text: String,
    pub segments: Vec<QtSegment>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QtOptions {
    pub name_before_vp: bool,
    pub private_before_public: bool,
    pub max_phrase_len: usize,
    pub prefer_longer_vp: bool,
    pub capitalize_sentence: bool,
}

impl Default for QtOptions {
    fn default() -> Self {
        Self {
            name_before_vp: true,
            private_before_public: true,
            max_phrase_len: 12,
            prefer_longer_vp: true,
            capitalize_sentence: true,
        }
    }
}

#[derive(Default)]
struct DictLayer {
    name: HashMap<String, String>,
    viet_phrase: HashMap<String, Vec<String>>,
    phien_am: HashMap<char, String>,
}

#[derive(Clone)]
pub struct QtEngine {
    shared: Arc<RwLock<DictLayer>>,
    private_books: Arc<RwLock<HashMap<String, (HashMap<String, String>, HashMap<String, Vec<String>>)>>>,
}

impl Default for QtEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl QtEngine {
    pub fn new() -> Self {
        Self {
            shared: Arc::new(RwLock::new(DictLayer::default())),
            private_books: Arc::new(RwLock::new(HashMap::new())),
        }
    }

    pub fn load_shared_dir(&self, dict_dir: &Path) -> anyhow::Result<()> {
        let mut layer = DictLayer::default();

        let name_path = dict_dir.join("Name.txt");
        if name_path.exists() {
            let raw = fs::read_to_string(name_path)?;
            parse_kv_lines(&raw, |k, v| {
                if let Some(first) = v.split('/').next() {
                    let clean = first.trim();
                    if !clean.is_empty() {
                        layer.name.insert(trad_to_simp(k), clean.to_string());
                    }
                }
            });
        }

        let vp_path = dict_dir.join("VietPhrase.txt");
        if vp_path.exists() {
            let raw = fs::read_to_string(vp_path)?;
            parse_kv_lines(&raw, |k, v| {
                let mut meanings = Vec::new();
                for part in v.split('/') {
                    let clean = part.trim();
                    if !clean.is_empty() {
                        meanings.push(clean.to_string());
                    }
                }
                if !meanings.is_empty() {
                    layer.viet_phrase.insert(trad_to_simp(k), meanings);
                }
            });
        }

        let pa_path = dict_dir.join("PhienAm.txt");
        if pa_path.exists() {
            let raw = fs::read_to_string(pa_path)?;
            parse_kv_lines(&raw, |k, v| {
                let simp = trad_to_simp(k);
                let mut chars = simp.chars();
                if let (Some(ch), None) = (chars.next(), chars.next()) {
                    if let Some(first) = v.split('/').next() {
                        let clean = first.trim();
                        if !clean.is_empty() {
                            layer.phien_am.insert(ch, clean.to_string());
                        }
                    }
                }
            });
        }

        if let Ok(mut guard) = self.shared.write() {
            *guard = layer;
        }
        Ok(())
    }

    pub fn upsert_shared_entry(&self, is_name: bool, src: &str, value: &str) {
        let key = trad_to_simp(src.trim());
        if key.is_empty() {
            return;
        }
        if let Ok(mut guard) = self.shared.write() {
            if is_name {
                guard.name.insert(key, value.trim().to_string());
            } else {
                let meanings: Vec<String> = value
                    .split('/')
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
                    .collect();
                if !meanings.is_empty() {
                    guard.viet_phrase.insert(key, meanings);
                }
            }
        }
    }

    pub fn upsert_private_entry(&self, book_id: &str, is_name: bool, src: &str, value: &str) {
        let key = trad_to_simp(src.trim());
        if key.is_empty() {
            return;
        }
        if let Ok(mut guard) = self.private_books.write() {
            let entry = guard.entry(book_id.to_string()).or_default();
            if is_name {
                entry.0.insert(key, value.trim().to_string());
            } else {
                let meanings: Vec<String> = value
                    .split('/')
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
                    .collect();
                if !meanings.is_empty() {
                    entry.1.insert(key, meanings);
                }
            }
        }
    }

    pub fn lookup_candidates(&self, book_id: Option<&str>, src: &str) -> Vec<(DictSource, String)> {
        let key = trad_to_simp(src.trim());
        let mut out = Vec::new();
        if let Some(bid) = book_id {
            if let Ok(priv_guard) = self.private_books.read() {
                if let Some((p_name, p_vp)) = priv_guard.get(bid) {
                    if let Some(v) = p_name.get(&key) {
                        out.push((DictSource::PrivateName, v.clone()));
                    }
                    if let Some(list) = p_vp.get(&key) {
                        for item in list {
                            out.push((DictSource::PrivateVietPhrase, item.clone()));
                        }
                    }
                }
            }
        }
        if let Ok(shared_guard) = self.shared.read() {
            if let Some(v) = shared_guard.name.get(&key) {
                out.push((DictSource::Name, v.clone()));
            }
            if let Some(list) = shared_guard.viet_phrase.get(&key) {
                for item in list {
                    out.push((DictSource::VietPhrase, item.clone()));
                }
            }
        }
        out
    }

    pub fn translate(&self, input: &str, book_id: Option<&str>, opts: &QtOptions) -> QtResult {
        let normalized = trad_to_simp(input);
        let chars: Vec<char> = normalized.chars().collect();
        let mut output = String::with_capacity(normalized.len() * 2);
        let mut segments = Vec::new();
        let mut idx = 0usize;
        let mut need_cap = opts.capitalize_sentence;

        let shared = self.shared.read().unwrap();
        let priv_guard = self.private_books.read().unwrap();
        let priv_book = book_id.and_then(|id| priv_guard.get(id));

        while idx < chars.len() {
            let ch = chars[idx];
            if !is_cjk(ch) {
                let src_start = idx as u32;
                let trans_start = output.chars().count() as u32;
                let mut literal = String::new();
                while idx < chars.len() && !is_cjk(chars[idx]) {
                    let c = chars[idx];
                    literal.push(c);
                    if matches!(c, '.' | '!' | '?' | '\n') {
                        need_cap = opts.capitalize_sentence;
                    }
                    idx += 1;
                }
                output.push_str(&literal);
                let len = literal.chars().count() as u32;
                segments.push(QtSegment {
                    src_start,
                    src_len: len,
                    trans_start,
                    trans_len: len,
                    src_text: literal.clone(),
                    trans_text: literal,
                    source: DictSource::Literal,
                });
                continue;
            }

            let max_end = (idx + opts.max_phrase_len.max(1)).min(chars.len());
            let mut matched: Option<(usize, String, DictSource)> = None;

            for end in (idx + 1..=max_end).rev() {
                if !chars[idx..end].iter().all(|c| is_cjk(*c)) {
                    continue;
                }
                let slice: String = chars[idx..end].iter().collect();
                if let Some((val, src)) = resolve_slice(&slice, &shared, priv_book, opts) {
                    matched = Some((end - idx, val, src));
                    break;
                }
            }

            let (step_chars, mut trans_word, source) = match matched {
                Some(m) => m,
                None => {
                    let pa = shared
                        .phien_am
                        .get(&ch)
                        .cloned()
                        .unwrap_or_else(|| ch.to_string());
                    (1, pa, DictSource::PhienAm)
                }
            };

            if need_cap && matches!(source, DictSource::VietPhrase | DictSource::PrivateVietPhrase | DictSource::PhienAm) {
                trans_word = capitalize_first(&trans_word);
            }
            need_cap = false;

            if !output.is_empty() && !output.ends_with([' ', '\n', '\t', '“', '"', '(', '[']) {
                output.push(' ');
            }

            let src_text: String = chars[idx..idx + step_chars].iter().collect();
            let trans_start = output.chars().count() as u32;
            output.push_str(&trans_word);
            let trans_len = trans_word.chars().count() as u32;

            segments.push(QtSegment {
                src_start: idx as u32,
                src_len: step_chars as u32,
                trans_start,
                trans_len,
                src_text,
                trans_text: trans_word,
                source,
            });

            idx += step_chars;
        }

        QtResult {
            text: output,
            segments,
        }
    }
}

fn resolve_slice(
    slice: &str,
    shared: &DictLayer,
    priv_book: Option<&(HashMap<String, String>, HashMap<String, Vec<String>>)>,
    opts: &QtOptions,
) -> Option<(String, DictSource)> {
    let check_private = || -> Option<(String, DictSource)> {
        let (p_name, p_vp) = priv_book?;
        if opts.name_before_vp {
            if let Some(v) = p_name.get(slice) {
                return Some((v.clone(), DictSource::PrivateName));
            }
            if let Some(list) = p_vp.get(slice) {
                return Some((pick_vp(list, opts.prefer_longer_vp), DictSource::PrivateVietPhrase));
            }
        } else {
            if let Some(list) = p_vp.get(slice) {
                return Some((pick_vp(list, opts.prefer_longer_vp), DictSource::PrivateVietPhrase));
            }
            if let Some(v) = p_name.get(slice) {
                return Some((v.clone(), DictSource::PrivateName));
            }
        }
        None
    };

    let check_public = || -> Option<(String, DictSource)> {
        if opts.name_before_vp {
            if let Some(v) = shared.name.get(slice) {
                return Some((v.clone(), DictSource::Name));
            }
            if let Some(list) = shared.viet_phrase.get(slice) {
                return Some((pick_vp(list, opts.prefer_longer_vp), DictSource::VietPhrase));
            }
        } else {
            if let Some(list) = shared.viet_phrase.get(slice) {
                return Some((pick_vp(list, opts.prefer_longer_vp), DictSource::VietPhrase));
            }
            if let Some(v) = shared.name.get(slice) {
                return Some((v.clone(), DictSource::Name));
            }
        }
        None
    };

    if opts.private_before_public {
        check_private().or_else(check_public)
    } else {
        check_public().or_else(check_private)
    }
}

fn pick_vp(list: &[String], prefer_longer: bool) -> String {
    if !prefer_longer {
        return list[0].clone();
    }
    list.iter()
        .max_by_key(|s| s.chars().count())
        .cloned()
        .unwrap_or_else(|| list[0].clone())
}

fn parse_kv_lines<F: FnMut(&str, &str)>(raw: &str, mut f: F) {
    for line in raw.lines() {
        let trimmed = line.trim().trim_start_matches('\u{feff}');
        if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with("//") {
            continue;
        }
        if let Some((k, v)) = trimmed.split_once('=') {
            let key = k.trim();
            if !key.is_empty() {
                f(key, v.trim());
            }
        }
    }
}

fn is_cjk(c: char) -> bool {
    matches!(c as u32,
        0x4E00..=0x9FFF
        | 0x3400..=0x4DBF
        | 0x20000..=0x2A6DF
        | 0xF900..=0xFAFF
    )
}

fn capitalize_first(s: &str) -> String {
    let mut chars = s.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
        None => String::new(),
    }
}

pub fn trad_to_simp(input: &str) -> String {
    input
        .chars()
        .map(|c| match c {
            '書' => '书',
            '說' => '说',
            '話' => '话',
            '語' => '语',
            '劍' => '剑',
            '仙' => '仙',
            '界' => '界',
            '無' => '无',
            '敵' => '敌',
            '萬' => '万',
            '古' => '古',
            '風' => '风',
            '雲' => '云',
            '龍' => '龙',
            '鳳' => '凤',
            '門' => '门',
            '開' => '开',
            '關' => '关',
            '長' => '长',
            '見' => '见',
            '觀' => '观',
            '氣' => '气',
            '靈' => '灵',
            '聖' => '圣',
            '神' => '神',
            '魔' => '魔',
            '道' => '道',
            '修' => '修',
            '煉' => '炼',
            '丹' => '丹',
            '藥' => '药',
            '寶' => '宝',
            '物' => '物',
            '時' => '时',
            '間' => '间',
            '來' => '来',
            '去' => '去',
            '過' => '过',
            '進' => '进',
            '退' => '退',
            '戰' => '战',
            '鬥' => '斗',
            '殺' => '杀',
            '死' => '死',
            '生' => '生',
            '活' => '活',
            '這' => '这',
            '個' => '个',
            '們' => '们',
            '為' => '为',
            '什' => '什',
            '麼' => '么',
            '沒' => '没',
            '有' => '有',
            '對' => '对',
            '錯' => '错',
            '學' => '学',
            '會' => '会',
            '國' => '国',
            '家' => '家',
            '愛' => '爱',
            '情' => '情',
            '心' => '心',
            '意' => '意',
            '聽' => '听',
            '看' => '看',
            '讀' => '读',
            '寫' => '写',
            '章' => '章',
            '節' => '节',
            other => other,
        })
        .collect()
}

pub fn ping_qt() -> String {
    "core-qt ready".to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_qt_translate_and_live_edit() {
        let engine = QtEngine::new();
        engine.upsert_shared_entry(true, "林动", "Lâm Động");
        engine.upsert_shared_entry(false, "修炼", "tu luyện/rèn luyện");
        engine.upsert_shared_entry(false, "说", "nói");

        let res = engine.translate("“林動修炼！”他说。", None, &QtOptions::default());
        assert!(res.text.contains("Lâm Động"));
        assert!(res.text.contains("tu luyện"));
        assert!(res.segments.iter().any(|s| s.source == DictSource::Name));

        // Sửa trực tiếp từ điển riêng cho đầu sách
        engine.upsert_private_entry("book_1", true, "林动", "Lâm Động Ca");
        let res2 = engine.translate("林动修炼", Some("book_1"), &QtOptions::default());
        assert!(res2.text.starts_with("Lâm Động Ca"));
    }
}