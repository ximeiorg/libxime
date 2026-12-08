//! MARISA 字符串表。
//!
//! 用纯 Rust 的 `rsmarisa` 读写与 MARISA 兼容的镜像。

use std::io;

use rsmarisa::grimoire::io::{Reader, Writer};
use rsmarisa::{Agent, Keyset, Trie};

pub const INVALID_STRING_ID: u32 = u32::MAX;

#[derive(Debug)]
pub enum StringTableError {
    Io(io::Error),
    InvalidId(u32),
}

impl std::fmt::Display for StringTableError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Io(error) => write!(f, "string table I/O error: {error}"),
            Self::InvalidId(id) => write!(f, "invalid string id: {id}"),
        }
    }
}

impl std::error::Error for StringTableError {}

impl From<io::Error> for StringTableError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

/// 只读字符串表；`read` 会把镜像复制到对齐的 owned 存储，因此可安全处理
/// `MappedFile` 中未对齐的旧镜像。
pub struct StringTable {
    trie: Trie,
    /// `id -> 文本` 缓存。
    ///
    /// 取文本要走 trie 的 `reverse_lookup`（按 id 还原 key），单次是微秒级，
    /// 但一次查询要还原几十上百条，累计就是每键十几毫秒。同一个 id 的文本
    /// 不变，缓存住即可；上限防止长跑把内存撑大。
    cache: std::sync::Mutex<std::collections::HashMap<u32, std::sync::Arc<str>>>,
}

impl StringTable {
    /// 从 MARISA 镜像构造。
    pub fn from_image(image: &[u8]) -> Result<Self, StringTableError> {
        let mut reader = Reader::from_bytes(image);
        let mut trie = Trie::new();
        trie.read(&mut reader)?;
        Ok(Self {
            trie,
            cache: std::sync::Mutex::new(std::collections::HashMap::new()),
        })
    }

    pub fn has_key(&self, key: &str) -> bool {
        let mut agent = Agent::new();
        agent.set_query_str(key);
        self.trie.lookup(&mut agent)
    }

    pub fn lookup(&self, key: &str) -> u32 {
        let mut agent = Agent::new();
        agent.set_query_str(key);
        if self.trie.lookup(&mut agent) {
            agent.key().id() as u32
        } else {
            INVALID_STRING_ID
        }
    }

    pub fn common_prefix_match(&self, query: &str) -> Vec<u32> {
        let mut agent = Agent::new();
        agent.set_query_str(query);
        let mut result = Vec::new();
        while self.trie.common_prefix_search(&mut agent) {
            result.push(agent.key().id() as u32);
        }
        result
    }

    pub fn predict(&self, query: &str) -> Vec<u32> {
        let mut agent = Agent::new();
        agent.set_query_str(query);
        let mut result = Vec::new();
        while self.trie.predictive_search(&mut agent) {
            result.push(agent.key().id() as u32);
        }
        result
    }

    pub fn get_string(&self, string_id: u32) -> Result<String, StringTableError> {
        const CACHE_LIMIT: usize = 20_000;
        if let Ok(cache) = self.cache.lock()
            && let Some(text) = cache.get(&string_id)
        {
            return Ok(text.to_string());
        }
        let mut agent = Agent::new();
        agent.set_query_id(string_id as usize);
        self.trie.reverse_lookup(&mut agent);
        let bytes = agent.key().as_bytes();
        let text = String::from_utf8(bytes.to_vec())
            .map_err(|_| StringTableError::InvalidId(string_id))?;
        if let Ok(mut cache) = self.cache.lock()
            && cache.len() < CACHE_LIMIT
        {
            cache.insert(string_id, std::sync::Arc::from(text.as_str()));
        }
        Ok(text)
    }

    pub fn num_keys(&self) -> usize {
        self.trie.num_keys()
    }

    pub fn binary_size(&self) -> usize {
        self.trie.io_size()
    }

    /// 把当前 trie 序列化成 MARISA 镜像。
    pub fn image(&self) -> Vec<u8> {
        let mut writer = Writer::from_vec(Vec::new());
        self.trie
            .write(&mut writer)
            .expect("in-memory writer should accept trie");
        writer.into_inner().expect("in-memory writer")
    }
}

/// 构建字符串表，对应 `StringTableBuilder`。
#[derive(Default)]
pub struct StringTableBuilder {
    keys: Vec<(Vec<u8>, f32)>,
    trie: Option<Trie>,
}

impl StringTableBuilder {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn add(&mut self, key: &str, weight: f64) {
        self.keys.push((key.as_bytes().to_vec(), weight as f32));
    }

    pub fn clear(&mut self) {
        self.keys.clear();
        self.trie = None;
    }

    /// 构建并返回每个输入 key 对应的 string id。
    pub fn build(&mut self) -> Vec<u32> {
        let mut keyset = Keyset::new();
        for (key, weight) in &self.keys {
            keyset
                .push_back_bytes(key, *weight)
                .expect("in-memory keyset should accept bytes");
        }
        let mut trie = Trie::new();
        trie.build(&mut keyset, 0);
        let ids = (0..self.keys.len())
            .map(|i| keyset.get(i).id() as u32)
            .collect();
        self.trie = Some(trie);
        ids
    }

    pub fn dump(&self) -> Vec<u8> {
        let trie = self.trie.as_ref().expect("build() must be called first");
        let mut writer = Writer::from_vec(Vec::new());
        trie.write(&mut writer)
            .expect("in-memory writer should accept trie");
        writer.into_inner().expect("in-memory writer")
    }

    pub fn binary_size(&self) -> usize {
        self.trie.as_ref().map_or(0, |trie| trie.io_size())
    }
}
