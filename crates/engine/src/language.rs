//! 对应 `src/rime/language.{h,cc}`。

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Language {
    name: String,
}

impl Language {
    pub fn new(name: impl Into<String>) -> Self {
        Self { name: name.into() }
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    /// 从配置名提取语言组件，如 `luna_pinyin.extra` → `luna_pinyin`。
    pub fn get_language_component(name: &str) -> String {
        match name.split_once('.') {
            Some((component, _)) if !component.is_empty() => component.to_string(),
            _ => name.to_string(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn language_component() {
        assert_eq!(
            Language::get_language_component("luna_pinyin.extra"),
            "luna_pinyin"
        );
        assert_eq!(
            Language::get_language_component("luna_pinyin"),
            "luna_pinyin"
        );
        assert_eq!(Language::get_language_component(".extra"), ".extra");
    }
}
