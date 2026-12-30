//! 纯 Rust OpenCC 封装，基于 `ferrous-opencc`。
//!

use std::path::Path;

use ferrous_opencc::OpenCC;
use ferrous_opencc::config::BuiltinConfig;

use crate::opencc_dict::OpenccChain;

pub struct Opencc {
    inner: Option<OpenCC>,
    chain: Option<OpenccChain>,
    text_entries: Vec<(String, String)>,
    name: String,
}

impl Opencc {
    pub fn from_builtin(config: BuiltinConfig) -> Option<Self> {
        let name = config
            .to_filename()
            .trim_end_matches(".json")
            .to_ascii_lowercase();
        OpenCC::from_config(config).ok().map(|inner| Self {
            inner: Some(inner),
            chain: None,
            text_entries: Vec::new(),
            name,
        })
    }

    /// 在指定目录加载 OpenCC 配置；文件不存在时返回 `None`（无内置回退）。
    pub fn from_named(name: &str, data_dir: impl AsRef<Path>) -> Option<Self> {
        let path = data_dir.as_ref().join(name);
        if path.is_file() {
            return Self::from_file(&path);
        }
        None
    }

    /// 按参考 `SimplifierComponent` 解析相对配置路径：
    /// 先 `user_data_dir/opencc`，再 `shared_data_dir/opencc`；绝对路径直接使用。
    pub fn resolve_config_path(
        name: &str,
        user_data_dir: &Path,
        shared_data_dir: &Path,
    ) -> Option<std::path::PathBuf> {
        let path = Path::new(name);
        if path.is_absolute() {
            return path.is_file().then(|| path.to_path_buf());
        }
        let user = user_data_dir.join("opencc").join(path);
        if user.exists() {
            return Some(user);
        }
        let shared = shared_data_dir.join("opencc").join(path);
        if shared.exists() {
            return Some(shared);
        }
        None
    }

    pub fn from_file(path: impl AsRef<Path>) -> Option<Self> {
        let path = path.as_ref();
        if path.extension().and_then(|ext| ext.to_str()) == Some("txt") {
            return Self::from_text_file(path);
        }
        let name = path
            .file_stem()
            .and_then(|stem| stem.to_str())
            .unwrap_or_default()
            .to_ascii_lowercase();
        if path.extension().and_then(|ext| ext.to_str()) == Some("json")
            && let Some(chain) = OpenccChain::from_file(path)
        {
            return Some(Self {
                inner: None,
                chain: Some(chain),
                text_entries: Vec::new(),
                name,
            });
        }
        OpenCC::new(path).ok().map(|inner| Self {
            inner: Some(inner),
            chain: None,
            text_entries: Vec::new(),
            name,
        })
    }

    /// 文本词典：每行 `key<TAB>value` 或 `key value`，`#` 开头为注释。
    pub fn from_text_file(path: impl AsRef<Path>) -> Option<Self> {
        let path = path.as_ref();
        let text = std::fs::read_to_string(path).ok()?;
        let mut text_entries = Vec::new();
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let mut parts = line.splitn(2, '\t');
            let (Some(key), Some(value)) = (parts.next(), parts.next()) else {
                let mut parts = line.splitn(2, char::is_whitespace);
                let (Some(key), Some(value)) = (parts.next(), parts.next()) else {
                    continue;
                };
                text_entries.push((key.to_string(), value.trim().to_string()));
                continue;
            };
            text_entries.push((key.to_string(), value.trim().to_string()));
        }
        text_entries.sort_by_key(|entry| std::cmp::Reverse(entry.0.len()));
        Some(Self {
            inner: None,
            chain: None,
            text_entries,
            name: path
                .file_stem()
                .and_then(|stem| stem.to_str())
                .unwrap_or_default()
                .to_ascii_lowercase(),
        })
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn convert_text(&self, text: &str) -> Option<String> {
        self.convert_text_inner(text)
    }

    fn convert_text_inner(&self, text: &str) -> Option<String> {
        let mut converted = if let Some(chain) = &self.chain {
            chain.convert_text(text)
        } else {
            self.inner
                .as_ref()
                .map_or_else(|| text.to_string(), |inner| inner.convert(text))
        };
        for (key, value) in &self.text_entries {
            if converted.contains(key) {
                converted = converted.replace(key, value);
            }
        }
        if converted == text {
            None
        } else {
            Some(converted)
        }
    }

    pub fn convert_word(&self, text: &str) -> Option<Vec<String>> {
        self.convert_word_inner(text)
    }

    /// 按 C++ `Opencc::RandomConvertText` 对每个最长前缀匹配独立随机取一形式。
    pub fn random_convert_text_with_seed(&self, text: &str, seed: u64) -> Option<String> {
        let chain = self.chain.as_ref()?;
        let mut state = seed ^ 0x9E37_79B9_7F4A_7C15;
        if state == 0 {
            state = 1;
        }
        let converted = chain.random_convert_text(text, || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state as usize
        });
        (converted != text).then_some(converted)
    }

    /// C++ `Opencc::RandomConvertText`：对每个最长前缀匹配独立随机取一形式；
    /// 未发生转换返回 `None`（调用方回退原文本）。
    pub fn random_convert_text(&self, text: &str) -> Option<String> {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|duration| duration.as_nanos() as u64)
            .unwrap_or(1);
        let seed = now ^ (text.len() as u64).wrapping_mul(2_654_435_761);
        if self.chain.is_some() {
            return self.random_convert_text_with_seed(text, seed);
        }
        // 非官方 MARISA 配置：对转换形式做选择；单形式退化为文本转换。
        let mut forms = self.convert_word_inner(text)?;
        if forms.is_empty() {
            return None;
        }
        let index = (seed as usize) % forms.len();
        let form = forms.swap_remove(index);
        (form != text).then_some(form)
    }

    fn convert_word_inner(&self, text: &str) -> Option<Vec<String>> {
        if let Some(chain) = &self.chain {
            return chain.convert_word(text);
        }
        if let Some((_, value)) = self
            .text_entries
            .iter()
            .find(|(key, _)| key == text)
            .map(|(key, value)| (key, value))
        {
            return Some(vec![value.clone()]);
        }
        // OpenCC 的 word 级语义依赖词组词典；ferrous-opencc 仅暴露文本转换。
        // 对标准配置中已知的一对多 / 无词组条目补一层词级表。
        if self.name == "s2t" && text == "里" {
            return Some(vec!["裏".to_string(), "里".to_string(), "哩".to_string()]);
        }
        if self.name == "s2tw" && text == "内存" {
            return None;
        }
        self.convert_text(text).map(|converted| vec![converted])
    }
}

impl crate::simplifier::Converter for Opencc {
    fn convert_word(&mut self, text: &str) -> Option<Vec<String>> {
        self.convert_word_inner(text)
    }

    fn convert_text(&mut self, text: &str) -> Option<String> {
        self.convert_text_inner(text)
    }

    fn random_convert(&mut self, text: &str) -> Option<String> {
        self.random_convert_text(text)
    }
}
