//! `Projection` / `Script`。

use std::collections::BTreeMap;

use config::{ConfigList, ConfigValue};

use crate::calculus::{Calculation, Calculus};
use crate::spelling::{Spelling, SpellingProperties};

/// 拼写脚本：音节 -> 可能拼写列表。
///
/// `map<string, vector<Spelling>>`；这里用 `BTreeMap` 保持有序。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Script {
    map: BTreeMap<String, Vec<Spelling>>,
}

impl Script {
    pub fn new() -> Self {
        Self::default()
    }

    /// 添加一个原始音节；已存在返回 `false`。
    pub fn add_syllable(&mut self, syllable: &str) -> bool {
        if self.map.contains_key(syllable) {
            return false;
        }
        self.map
            .insert(syllable.to_string(), vec![Spelling::new(syllable)]);
        true
    }

    /// 把 `source` 中的拼写合并到键 `s`，并叠加 `delta` 属性。
    pub fn merge(&mut self, s: &str, delta: &SpellingProperties, source: &[Spelling]) {
        let target = self.map.entry(s.to_string()).or_default();
        for x in source {
            let mut y = x.clone();
            y.properties.compose(delta);
            if let Some(pos) = target.iter().position(|e| e.str == x.str) {
                target[pos].properties.update(&y.properties);
            } else {
                target.push(y);
            }
        }
    }

    pub fn len(&self) -> usize {
        self.map.len()
    }

    pub fn is_empty(&self) -> bool {
        self.map.is_empty()
    }

    /// 按音节名取到它的拼写列表（可变），用于回填音节 id。
    pub fn get_mut(&mut self, key: &str) -> Option<&mut Vec<Spelling>> {
        self.map.get_mut(key)
    }

    pub fn get(&self, key: &str) -> Option<&Vec<Spelling>> {
        self.map.get(key)
    }

    pub fn contains_key(&self, key: &str) -> bool {
        self.map.contains_key(key)
    }

    pub fn iter(&self) -> impl Iterator<Item = (&String, &Vec<Spelling>)> {
        self.map.iter()
    }
}

/// 一组按顺序执行的拼写运算。
#[derive(Default)]
pub struct Projection {
    calculations: Vec<Box<dyn Calculation>>,
}

impl Projection {
    pub fn new() -> Self {
        Self::default()
    }

    /// 从 `ConfigList` 载入公式；保持一致，任一公式失败则整体失败并清空。
    pub fn load(&mut self, settings: &ConfigList) -> bool {
        let mut calculations = Vec::with_capacity(settings.size());
        let calculus = Calculus::new();
        for i in 0..settings.size() {
            let Some(value) = settings.get_value_at(i) else {
                self.calculations.clear();
                return false;
            };
            let Some(formula) = value.as_str() else {
                self.calculations.clear();
                return false;
            };
            let Some(calc) = calculus.parse(formula) else {
                self.calculations.clear();
                return false;
            };
            calculations.push(calc);
        }
        self.calculations = calculations;
        true
    }

    /// 对单个字符串依次应用所有运算。
    pub fn apply_str(&mut self, value: &mut String) -> bool {
        if value.is_empty() {
            return false;
        }
        let mut spelling = Spelling::new(value.as_str());
        let mut modified = false;
        for calc in &mut self.calculations {
            if calc.apply(&mut spelling) {
                modified = true;
            }
        }
        if modified {
            *value = spelling.str;
        }
        modified
    }

    /// 对整个 `Script` 依次应用所有运算。
    pub fn apply_script(&mut self, value: &mut Script) -> bool {
        if value.is_empty() {
            return false;
        }
        let mut modified = false;
        for calc in &mut self.calculations {
            let mut temp = Script::new();
            let snapshot = std::mem::take(value);
            for (key, spellings) in snapshot.iter() {
                let mut spelling = Spelling::new(key.as_str());
                let applied = calc.apply(&mut spelling);
                if applied {
                    modified = true;
                    if !calc.deletion() {
                        temp.merge(key, &SpellingProperties::default(), spellings);
                    }
                    if calc.addition() && !spelling.str.is_empty() {
                        temp.merge(&spelling.str, &spelling.properties, spellings);
                    }
                } else {
                    temp.merge(key, &SpellingProperties::default(), spellings);
                }
            }
            *value = temp;
        }
        modified
    }
}

/// 便捷函数：把字符串公式列表转成 `ConfigList`。
pub fn formulae<'a>(items: impl IntoIterator<Item = &'a str>) -> ConfigList {
    let values: Vec<ConfigValue> = items
        .into_iter()
        .map(|s| ConfigValue::String(s.to_string()))
        .collect();
    ConfigList::from(values)
}
