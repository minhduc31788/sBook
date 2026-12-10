use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::Path;
use std::sync::{Arc, RwLock};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum DictKind {
    Name,
    Main,
    Mean,
    PrivateName,
    PrivateMain,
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
    pub kind: DictKind,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QtResult {
    pub text: String,
    pub segments: Vec<QtSegment>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QtOptions {
    pub name_before_main: bool,
    pub private_before_public: bool,
    pub max_phrase_len: usize,
    pub prefer_longer_main: bool,
}

impl Default for QtOptions {
    fn default() -> Self {
        Self {
            name_before_main: true,
            private_before_public: true,
            max_phrase_len: 12,
            prefer_longer_main: true,
        }
    }
}

#[derive(Default)]
struct DictTable {
    name: HashMap<String, String>,
    main: HashMap<String, Vec<String>>,
    mean: HashMap<char, String>,
}

#[derive(Clone, Default)]
pub struct QtEngine {
    shared: Arc<RwLock<DictTable>>,
    private_books: Arc<RwLock<HashMap<String, (HashMap<String, String>, HashMap<String, Vec<String>>)>>>,
}

impl QtEngine {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn load_shared_dir(&self, dict_dir: &Path) -> anyhow::Result<()> {
        let mut table = DictTable::default();

        if let Ok(raw) = fs::read_to_string(dict_dir.join("name.txt")) {
            parse_kv(&raw, |k, v| {
                if let Some(first) = v.split('/').next().map(str::trim).filter(|s| !s.is_empty()) {
                    table.name.insert(k.to_string(), first.to_string());
                }
            });
        }

        if let Ok(raw) = fs::read_to_string(dict_dir.join("main.txt")) {
            parse_kv(&raw, |k, v| {
                let mut list = Vec::new();
                for part in v.split('/') {
                    let clean = part.trim();
                    if !clean.is_empty() {
                        list.push(clean.to_string());
                    }
                }
                if !list.is_empty() {
                    table.main.insert(k.to_string(), list);
                }
            });
        }

        if let Ok(raw) = fs::read_to_string(dict_dir.join("mean.txt")) {
            parse_kv(&raw, |k, v| {
                let mut chars = k.chars();
                if let (Some(ch), None) = (chars.next(), chars.next()) {
                    if let Some(first) = v.split('/').next().map(str::trim).filter(|s| !s.is_empty()) {
                        table.mean.insert(ch, first.to_string());
                    }
                }
            });
        }

        if let Ok(mut guard) = self.shared.write() {
            *guard = table;
        }
        Ok(())
    }

    pub fn set_shared(&self, kind: DictKind, key: &str, val: &str) {
        let k = key.trim();
        let v = val.trim();
        if k.is_empty() || v.is_empty() {
            return;
        }
        if let Ok(mut guard) = self.shared.write() {
            match kind {
                DictKind::Name => {
                    guard.name.insert(k.to_string(), v.to_string());
                }
                DictKind::Main => {
                    let mut items = Vec::new();
                    for part in v.split('/') {
                        let clean = part.trim();
                        if !clean.is_empty() {
                            items.push(clean.to_string());
                        }
                    }
                    if !items.is_empty() {
                        guard.main.insert(k.to_string(), items);
                    }
                }
                DictKind::Mean => {
                    let mut chars = k.chars();
                    if let (Some(ch), None) = (chars.next(), chars.next()) {
                        guard.mean.insert(ch, v.to_string());
                    }
                }
                _ => {}
            }
        }
    }

    pub fn save_shared_entry(
        &self,
        dict_dir: &Path,
        kind: DictKind,
        key: &str,
        val: &str,
    ) -> anyhow::Result<()> {
        let k = key.trim();
        let v = val.trim();
        if k.is_empty() || v.is_empty() {
            return Ok(());
        }
        self.set_shared(kind, k, v);

        let file_name = match kind {
            DictKind::Name => "name.txt",
            DictKind::Main => "main.txt",
            DictKind::Mean => "mean.txt",
            _ => return Ok(()),
        };

        fs::create_dir_all(dict_dir)?;
        let path = dict_dir.join(file_name);
        let mut content = fs::read_to_string(&path).unwrap_or_default();
        if !content.is_empty() && !content.ends_with('\n') {
            content.push('\n');
        }
        content.push_str(&format!("{k}={v}\n"));
        fs::write(path, content)?;
        Ok(())
    }

    pub fn set_private(&self, book_id: &str, is_name: bool, key: &str, val: &str) {
        let k = key.trim();
        let v = val.trim();
        if k.is_empty() || v.is_empty() {
            return;
        }
        if let Ok(mut guard) = self.private_books.write() {
            let entry = guard.entry(book_id.to_string()).or_default();
            if is_name {
                entry.0.insert(k.to_string(), v.to_string());
            } else {
                let mut items = Vec::new();
                for part in v.split('/') {
                    let clean = part.trim();
                    if !clean.is_empty() {
                        items.push(clean.to_string());
                    }
                }
                if !items.is_empty() {
                    entry.1.insert(k.to_string(), items);
                }
            }
        }
    }

    pub fn translate(&self, text: &str, book_id: Option<&str>, opts: &QtOptions) -> QtResult {
        let chars: Vec<char> = text.chars().collect();
        let mut out = String::with_capacity(text.len() * 2);
        let mut segments = Vec::new();
        let mut i = 0usize;

        let shared = self.shared.read().unwrap();
        let priv_map = self.private_books.read().unwrap();
        let priv_book = book_id.and_then(|id| priv_map.get(id));

        while i < chars.len() {
            if !is_cjk(chars[i]) {
                let src_start = i as u32;
                let trans_start = out.chars().count() as u32;
                let mut buf = String::new();
                while i < chars.len() && !is_cjk(chars[i]) {
                    buf.push(chars[i]);
                    i += 1;
                }
                out.push_str(&buf);
                let len = buf.chars().count() as u32;
                segments.push(QtSegment {
                    src_start,
                    src_len: len,
                    trans_start,
                    trans_len: len,
                    src_text: buf.clone(),
                    trans_text: buf,
                    kind: DictKind::Literal,
                });
                continue;
            }

            let max_end = (i + opts.max_phrase_len.max(1)).min(chars.len());
            let mut matched: Option<(usize, String, DictKind)> = None;

            for end in (i + 1..=max_end).rev() {
                if !chars[i..end].iter().all(|c| is_cjk(*c)) {
                    continue;
                }
                let slice: String = chars[i..end].iter().collect();
                if let Some((val, kind)) = lookup_slice(&slice, &shared, priv_book, opts) {
                    matched = Some((end - i, val, kind));
                    break;
                }
            }

            let (step, word, kind) = match matched {
                Some(m) => m,
                None => {
                    let ch = chars[i];
                    let m_val = shared
                        .mean
                        .get(&ch)
                        .cloned()
                        .unwrap_or_else(|| ch.to_string());
                    (1, m_val, DictKind::Mean)
                }
            };

            if !out.is_empty() && !out.ends_with([' ', '\n', '\t']) {
                out.push(' ');
            }

            let src_text: String = chars[i..i + step].iter().collect();
            let trans_start = out.chars().count() as u32;
            out.push_str(&word);
            let trans_len = word.chars().count() as u32;

            segments.push(QtSegment {
                src_start: i as u32,
                src_len: step as u32,
                trans_start,
                trans_len,
                src_text,
                trans_text: word,
                kind,
            });

            i += step;
        }

        QtResult { text: out, segments }
    }
}

fn lookup_slice(
    slice: &str,
    shared: &DictTable,
    priv_book: Option<&(HashMap<String, String>, HashMap<String, Vec<String>>)>,
    opts: &QtOptions,
) -> Option<(String, DictKind)> {
    let from_priv = || -> Option<(String, DictKind)> {
        let (p_name, p_main) = priv_book?;
        if opts.name_before_main {
            if let Some(v) = p_name.get(slice) {
                return Some((v.clone(), DictKind::PrivateName));
            }
            if let Some(list) = p_main.get(slice) {
                return Some((pick_main(list, opts.prefer_longer_main), DictKind::PrivateMain));
            }
        } else {
            if let Some(list) = p_main.get(slice) {
                return Some((pick_main(list, opts.prefer_longer_main), DictKind::PrivateMain));
            }
            if let Some(v) = p_name.get(slice) {
                return Some((v.clone(), DictKind::PrivateName));
            }
        }
        None
    };

    let from_pub = || -> Option<(String, DictKind)> {
        if opts.name_before_main {
            if let Some(v) = shared.name.get(slice) {
                return Some((v.clone(), DictKind::Name));
            }
            if let Some(list) = shared.main.get(slice) {
                return Some((pick_main(list, opts.prefer_longer_main), DictKind::Main));
            }
        } else {
            if let Some(list) = shared.main.get(slice) {
                return Some((pick_main(list, opts.prefer_longer_main), DictKind::Main));
            }
            if let Some(v) = shared.name.get(slice) {
                return Some((v.clone(), DictKind::Name));
            }
        }
        None
    };

    if opts.private_before_public {
        from_priv().or_else(from_pub)
    } else {
        from_pub().or_else(from_priv)
    }
}

fn pick_main(list: &[String], prefer_longer: bool) -> String {
    if !prefer_longer {
        return list[0].clone();
    }
    let mut best = list[0].clone();
    let mut best_len = best.chars().count();
    for item in list {
        let len = item.chars().count();
        if len > best_len {
            best = item.clone();
            best_len = len;
        }
    }
    best
}

fn parse_kv<F: FnMut(&str, &str)>(raw: &str, mut f: F) {
    for line in raw.lines() {
        let t = line.trim().trim_start_matches('\u{feff}');
        if t.is_empty() || t.starts_with('#') || t.starts_with("//") {
            continue;
        }
        if let Some((k, v)) = t.split_once('=') {
            if !k.trim().is_empty() {
                f(k.trim(), v.trim());
            }
        }
    }
}

fn is_cjk(c: char) -> bool {
    matches!(c as u32, 0x4E00..=0x9FFF | 0x3400..=0x4DBF | 0x20000..=0x2A6DF | 0xF900..=0xFAFF)
}
