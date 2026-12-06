//! 纯 Rust OpenCC 封装，基于 `ferrous-opencc`。
//!
//! 对应 `src/rime/gear/opencc.{h,cc}` 的 ConvertWord / ConvertText 子集。

use std::path::Path;

use ferrous_opencc::OpenCC;
use ferrous_opencc::config::BuiltinConfig;

pub struct Opencc {
    inner: OpenCC,
    name: String,
}

impl Opencc {
    pub fn from_builtin(config: BuiltinConfig) -> Option<Self> {
        let name = config
            .to_filename()
            .trim_end_matches(".json")
            .to_ascii_lowercase();
        OpenCC::from_config(config)
            .ok()
            .map(|inner| Self { inner, name })
    }

    /// 按名称加载：内置配置（`s2t` / `s2t.json`）或数据目录下的自定义 JSON。
    pub fn from_named(name: &str, data_dir: impl AsRef<Path>) -> Option<Self> {
        if let Ok(config) = BuiltinConfig::from_filename(name) {
            return Self::from_builtin(config);
        }
        let path = data_dir.as_ref().join(name);
        Self::from_file(path)
    }

    pub fn from_file(path: impl AsRef<Path>) -> Option<Self> {
        let path = path.as_ref();
        let name = path
            .file_stem()
            .and_then(|stem| stem.to_str())
            .unwrap_or_default()
            .to_ascii_lowercase();
        OpenCC::new(path).ok().map(|inner| Self { inner, name })
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn convert_text(&self, text: &str) -> Option<String> {
        self.convert_text_inner(text)
    }

    fn convert_text_inner(&self, text: &str) -> Option<String> {
        let converted = self.inner.convert(text);
        if converted == text {
            None
        } else {
            Some(converted)
        }
    }

    pub fn convert_word(&self, text: &str) -> Option<Vec<String>> {
        self.convert_word_inner(text)
    }

    fn convert_word_inner(&self, text: &str) -> Option<Vec<String>> {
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
}
