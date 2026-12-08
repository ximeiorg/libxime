//! `Spelling` 与 `SpellingProperties`。

/// 拼写类型。顺序必须与 `SpellingType` 一致，因为
/// `SpellingProperties::compose`/`update` 依赖 `>` / `<` 比较。
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
#[repr(u8)]
pub enum SpellingType {
    #[default]
    Normal = 0,
    Fuzzy = 1,
    Abbreviation = 2,
    Completion = 3,
    Ambiguous = 4,
    Invalid = 5,
}

/// 拼写属性。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SpellingProperties {
    pub r#type: SpellingType,
    pub end_pos: usize,
    pub credibility: f64,
    pub tips: String,
    pub is_correction: bool,
}

impl SpellingProperties {
    /// 叠加运算规则产生的属性到当前拼写上。
    pub fn compose(&mut self, delta: &Self) {
        // 类型取最模糊者
        if delta.r#type > self.r#type {
            self.r#type = delta.r#type;
        }
        // 权重累加
        self.credibility += delta.credibility;
        // 纠错标记
        if delta.is_correction {
            self.is_correction = true;
        }
        if !delta.tips.is_empty() {
            self.tips = delta.tips.clone();
        }
    }

    /// 将另一个候选拼写的属性合并到当前记录。
    pub fn update(&mut self, other: &Self) {
        if self.r#type == other.r#type {
            self.is_correction = self.is_correction && other.is_correction;
        } else if other.r#type < self.r#type {
            self.r#type = other.r#type;
            self.is_correction = other.is_correction;
        }
        if other.credibility > self.credibility {
            self.credibility = other.credibility;
        }
        // 提示只对其中一个拼写来源有效，合并后清空。
        self.tips.clear();
    }
}

/// 一个拼写。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Spelling {
    pub str: String,
    pub properties: SpellingProperties,
    /// 这个拼写来自哪个音节（`-1` 表示未知）。
    ///
    /// 运算规则会派生新串（`derive`/`abbrev`），串本身不再是音节名；
    /// 棱柱要靠这个 id 把派生拼写映射回音节，否则缩写（`wq`）会被丢掉。
    pub syllable_id: i32,
}

impl Spelling {
    pub fn new(s: impl Into<String>) -> Self {
        Self {
            str: s.into(),
            properties: SpellingProperties::default(),
            syllable_id: -1,
        }
    }
}

impl From<&str> for Spelling {
    fn from(value: &str) -> Self {
        Self::new(value)
    }
}

impl From<String> for Spelling {
    fn from(value: String) -> Self {
        Self::new(value)
    }
}

// `Spelling::operator==` / `operator<` 只比较 `str`。
impl PartialEq<str> for Spelling {
    fn eq(&self, other: &str) -> bool {
        self.str == other
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compose_takes_more_fuzzy_type_and_accumulates_credibility() {
        let mut props = SpellingProperties::default();
        let delta = SpellingProperties {
            r#type: SpellingType::Abbreviation,
            credibility: -0.693,
            tips: "tip".into(),
            ..Default::default()
        };
        props.compose(&delta);
        assert_eq!(props.r#type, SpellingType::Abbreviation);
        assert!((props.credibility + 0.693).abs() < 1e-12);
        assert_eq!(props.tips, "tip");
    }

    #[test]
    fn update_prefers_more_normal_type_and_max_credibility() {
        let mut props = SpellingProperties {
            r#type: SpellingType::Fuzzy,
            credibility: -2.0,
            is_correction: true,
            tips: "x".into(),
            ..Default::default()
        };
        let other = SpellingProperties {
            r#type: SpellingType::Normal,
            credibility: -1.0,
            is_correction: false,
            ..Default::default()
        };
        props.update(&other);
        assert_eq!(props.r#type, SpellingType::Normal);
        assert!((props.credibility + 1.0).abs() < 1e-12);
        assert!(!props.is_correction);
        assert!(props.tips.is_empty());
    }
}
