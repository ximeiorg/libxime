//! Octagram grammar plugin.
//!
//! Reads `Rime::Grammar/1.0` mapped files and scores collocations used by
//! the poet/grammar layer.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock, Weak};
use std::time::SystemTime;

use storage::darts::{Darts, DartsBuilder};
use storage::mapped_file::MappedFile;

pub mod encoding {
    /// Encode the UTF-8 slice `[begin, end)` into the grammar key alphabet.
    pub fn encode(text: &str) -> Vec<u8> {
        let mut out = Vec::new();
        for ch in text.chars() {
            let mut u = ch as u32;
            if u < 0x80 {
                if u == 0 {
                    out.push(0xE0);
                } else {
                    out.push(u as u8);
                }
            } else if (0x4000..0xA000).contains(&u) {
                if (u & 0xFF) == 0 {
                    out.push(0xE1);
                    out.push(((u >> 8) + 0x40) as u8);
                } else {
                    out.push(((u >> 8) + 0x40) as u8);
                    out.push((u & 0xFF) as u8);
                }
            } else {
                // D-003：参考 fork 在第二个循环里漏了 `u <<= 7`，多字节字符
                // 会重复写同一个 7 位组；按原样复刻以保证现有 `.gram` 命中。
                let mut bits = 32;
                while bits > 0 && (u & 0xFE00_0000) == 0 {
                    bits -= 7;
                    u <<= 7;
                }
                let mut bytes_to_encode = (bits + 6) / 7;
                out.push((0xE0 | bytes_to_encode) as u8);
                while bytes_to_encode > 0 {
                    bytes_to_encode -= 1;
                    out.push((((u >> 25) & 0x7F) | 0x80) as u8);
                }
            }
        }
        out
    }

    /// Advance one encoded Unicode scalar.
    pub fn next_unicode(bytes: &[u8], pos: usize) -> usize {
        if pos >= bytes.len() {
            return pos;
        }
        let b = bytes[pos];
        if b & 0x80 == 0 {
            pos + 1
        } else if b & 0xF0 == 0xE0 {
            pos + usize::from(b & 0x0F) + 1
        } else {
            pos + 2
        }
    }

    /// Number of encoded Unicode scalars in `bytes[..len]`.
    pub fn unicode_length(bytes: &[u8], len: usize) -> usize {
        let mut count = 0;
        let mut pos = 0;
        while pos < len && pos < bytes.len() {
            pos = next_unicode(bytes, pos);
            count += 1;
        }
        count
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Match {
    pub length: usize,
    pub value: i32,
}

#[derive(Default)]
pub struct GramDb {
    darts: Option<Darts>,
    mapped: Option<MappedFile>,
}

/// 负值（未登录）固定为 -1，而不是按比例缩小。
pub fn scale_value(value: i32) -> f64 {
    if value >= 0 {
        f64::from(value) / GramDb::VALUE_SCALE
    } else {
        -1.0
    }
}

impl GramDb {
    pub const VALUE_SCALE: f64 = 10_000.0;
    pub const MAX_RESULTS: usize = 8;

    pub fn open(path: impl AsRef<Path>) -> std::io::Result<Self> {
        let mapped = MappedFile::open(path)?;
        let darts = {
            let bytes = mapped.as_slice();
            if bytes.len() < 44 {
                return Err(std::io::Error::other("gram db too small"));
            }
            let format = c_string(&bytes[..32]);
            if !format.starts_with("Rime::Grammar/") {
                return Err(std::io::Error::other("invalid grammar metadata"));
            }
            let size = u32::from_le_bytes([bytes[36], bytes[37], bytes[38], bytes[39]]) as usize;
            let offset = i32::from_le_bytes([bytes[40], bytes[41], bytes[42], bytes[43]]);
            if offset <= 0 {
                return Err(std::io::Error::other("missing double-array image"));
            }
            let start = (40_usize)
                .checked_add(offset as usize)
                .ok_or_else(|| std::io::Error::other("bad double-array offset"))?;
            let end = start
                .checked_add(size * 4)
                .ok_or_else(|| std::io::Error::other("bad double-array size"))?;
            Darts::from_bytes(
                bytes
                    .get(start..end)
                    .ok_or_else(|| std::io::Error::other("double-array out of range"))?,
            )
            .map_err(|error| std::io::Error::other(error.to_string()))?
        };
        Ok(Self {
            darts: Some(darts),
            mapped: Some(mapped),
        })
    }

    /// 按 (路径, 大小, 修改时间) 在进程内共享只读实例；无强引用时自动释放。
    pub fn open_shared(path: impl AsRef<Path>) -> std::io::Result<Arc<Self>> {
        type CacheKey = (PathBuf, u64, Option<SystemTime>);
        static CACHE: OnceLock<Mutex<HashMap<CacheKey, Weak<GramDb>>>> = OnceLock::new();
        let path = path.as_ref().to_path_buf();
        let metadata = std::fs::metadata(&path)?;
        let key = (path.clone(), metadata.len(), metadata.modified().ok());
        let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
        if let Ok(mut map) = cache.lock() {
            map.retain(|_, weak| weak.strong_count() > 0);
            if let Some(existing) = map.get(&key).and_then(Weak::upgrade) {
                return Ok(existing);
            }
        }
        let db = Arc::new(Self::open(&path)?);
        if let Ok(mut map) = cache.lock() {
            map.insert(key, Arc::downgrade(&db));
        }
        Ok(db)
    }

    pub fn is_loaded(&self) -> bool {
        self.darts.is_some()
    }

    pub fn lookup(&self, context: &[u8], word: &[u8]) -> Vec<Match> {
        let Some(darts) = &self.darts else {
            return Vec::new();
        };
        let mut key = Vec::with_capacity(context.len() + word.len());
        key.extend_from_slice(context);
        key.extend_from_slice(word);
        darts
            .common_prefix_search(&key)
            .into_iter()
            .filter(|(length, _)| *length > context.len())
            .take(Self::MAX_RESULTS)
            .map(|(length, value)| Match {
                length: length - context.len(),
                value,
            })
            .collect()
    }

    pub fn bytes(&self) -> &[u8] {
        self.mapped.as_ref().map_or(&[], |mapped| mapped.as_slice())
    }
}

fn c_string(bytes: &[u8]) -> String {
    let end = bytes.iter().position(|b| *b == 0).unwrap_or(bytes.len());
    String::from_utf8_lossy(&bytes[..end]).to_string()
}

#[derive(Clone, Debug)]
pub struct GrammarConfig {
    pub collocation_max_length: i32,
    pub collocation_min_length: i32,
    pub collocation_penalty: f64,
    pub non_collocation_penalty: f64,
    pub weak_collocation_penalty: f64,
    pub rear_penalty: f64,
}

impl Default for GrammarConfig {
    fn default() -> Self {
        Self {
            collocation_max_length: 4,
            collocation_min_length: 3,
            collocation_penalty: -12.0,
            non_collocation_penalty: -12.0,
            weak_collocation_penalty: -24.0,
            rear_penalty: -18.0,
        }
    }
}

impl GrammarConfig {
    pub fn from_config(config: &config::Config) -> Self {
        let mut out = Self::default();
        if let Some(value) = config.get_int("grammar/collocation_max_length") {
            out.collocation_max_length = value as i32;
        }
        if let Some(value) = config.get_int("grammar/collocation_min_length") {
            out.collocation_min_length = value as i32;
        }
        if let Some(value) = config.get_double("grammar/collocation_penalty") {
            out.collocation_penalty = value;
        }
        if let Some(value) = config.get_double("grammar/non_collocation_penalty") {
            out.non_collocation_penalty = value;
        }
        if let Some(value) = config.get_double("grammar/weak_collocation_penalty") {
            out.weak_collocation_penalty = value;
        }
        if let Some(value) = config.get_double("grammar/rear_penalty") {
            out.rear_penalty = value;
        }
        out
    }
}

pub struct Octagram {
    config: GrammarConfig,
    db: Option<Arc<GramDb>>,
}

impl engine::poet::Grammar for Octagram {
    fn query(&self, context: &str, word: &str, is_rear: bool) -> f64 {
        Octagram::query(self, context, word, is_rear)
    }
}

impl Octagram {
    pub fn new(config: GrammarConfig, db: Option<Arc<GramDb>>) -> Self {
        Self { config, db }
    }

    pub fn from_config(config: &config::Config, db: Option<Arc<GramDb>>) -> Self {
        Self::new(GrammarConfig::from_config(config), db)
    }

    fn last_n_unicode(text: &str, max: usize) -> (&str, usize) {
        let chars: Vec<(usize, char)> = text.char_indices().collect();
        let start = chars.len().saturating_sub(max);
        let byte = chars.get(start).map_or(text.len(), |(index, _)| *index);
        (&text[byte..], chars.len() - start)
    }

    fn first_n_unicode(text: &str, max: usize) -> (&str, usize) {
        let end = text
            .char_indices()
            .nth(max)
            .map_or(text.len(), |(index, _)| index);
        (&text[..end], text[..end].chars().count())
    }

    pub fn query(&self, context: &str, word: &str, is_rear: bool) -> f64 {
        let Some(db) = &self.db else {
            return self.config.non_collocation_penalty;
        };
        if context.is_empty() {
            return self.config.non_collocation_penalty;
        }
        let mut result = self.config.non_collocation_penalty;
        let n = (8usize).min((self.config.collocation_max_length - 1).max(0) as usize);
        let (context_suffix, context_len) = Self::last_n_unicode(context, n);
        let context_query = encoding::encode(context_suffix);
        let (word_prefix, word_len) = Self::first_n_unicode(word, n);
        let word_query = encoding::encode(word_prefix);
        // Iterate suffix starts; the encoded context is a concatenation of
        // encoded scalars, so advance by encoded scalar.
        let mut start = 0;
        let mut remaining = context_len;
        while remaining > 0 && start < context_query.len() {
            let matches = db.lookup(&context_query[start..], &word_query);
            for item in matches {
                let match_len = encoding::unicode_length(&word_query, item.length);
                let whole = start == 0 && item.length == word_query.len();
                let collocation_len = remaining as i32 + match_len as i32;
                let penalty = if collocation_len >= self.config.collocation_min_length || whole {
                    self.config.collocation_penalty
                } else {
                    self.config.weak_collocation_penalty
                };
                result = result.max(scale_value(item.value) + penalty);
            }
            start = encoding::next_unicode(&context_query, start);
            remaining -= 1;
        }
        if is_rear {
            let word_chars = word.chars().count();
            let rear = db.lookup(&word_query, b"$");
            if word_chars == word_len
                && let Some(item) = rear.first()
            {
                result = result.max(scale_value(item.value) + self.config.rear_penalty);
            }
        }
        result
    }
}

/// 构建 `Rime::Grammar/1.0` 镜像。
pub struct GramDbBuilder;

impl GramDbBuilder {
    /// `data` 的 key 必须是 `grammar::encode` 后的字节串。
    pub fn build(data: &[(Vec<u8>, f64)]) -> std::io::Result<Vec<u8>> {
        let mut sorted = data.to_vec();
        sorted.sort_by(|a, b| a.0.cmp(&b.0));
        let entries: Vec<(Vec<u8>, i32)> = sorted
            .iter()
            .map(|(key, weight)| {
                let value = if *weight > 0.0 {
                    (weight.ln() * GramDb::VALUE_SCALE) as i32
                } else {
                    0
                };
                (key.clone(), value.max(0))
            })
            .collect();
        let image = DartsBuilder::build(&entries)
            .map_err(|error| std::io::Error::other(error.to_string()))?;
        let array_start = (44 + 7) & !7;
        let mut bytes = vec![0u8; array_start];
        bytes[.."Rime::Grammar/1.0".len()].copy_from_slice(b"Rime::Grammar/1.0");
        bytes[36..40].copy_from_slice(&((image.len() / 4) as u32).to_le_bytes());
        bytes[40..44].copy_from_slice(&((array_start as i32) - 40).to_le_bytes());
        bytes.extend_from_slice(&image);
        Ok(bytes)
    }

    /// 便捷入口：key 是原始文本，内部按 `grammar::encode` 编码。
    pub fn build_text(data: &[(String, f64)]) -> std::io::Result<Vec<u8>> {
        let encoded: Vec<(Vec<u8>, f64)> = data
            .iter()
            .map(|(text, weight)| (encoding::encode(text), *weight))
            .collect();
        Self::build(&encoded)
    }

    pub fn save(path: impl AsRef<Path>, data: &[(String, f64)]) -> std::io::Result<()> {
        std::fs::write(path, Self::build_text(data)?)
    }
}
