//! librime `ConfigItem` 的最小 Rust 模型。
//!
//! 对应 `src/rime/config/config_types.h`：
//! - [`ConfigItem`]：Null / Scalar / List / Map
//! - [`ConfigValue`]：Bool / Int / Double / String
//! - [`ConfigList`]、[`ConfigMap`]
//!
//! 当前只实现算法层需要的部分；YAML 解析、`__include`/`__patch`、
//! `ConfigData`/`ConfigItemRef` 在 P4 补齐。

use std::collections::BTreeMap;

pub mod compiler;
pub mod config;

pub use compiler::ConfigCompiler;
pub use config::{Config, ConfigError};

/// 配置标量值。
#[derive(Clone, Debug, PartialEq)]
pub enum ConfigValue {
    Bool(bool),
    Int(i64),
    Double(f64),
    String(String),
}

impl ConfigValue {
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Self::String(s) => Some(s),
            _ => None,
        }
    }

    pub fn as_bool(&self) -> Option<bool> {
        match self {
            Self::Bool(v) => Some(*v),
            Self::Int(v) => Some(*v != 0),
            Self::Double(v) => Some(*v != 0.0),
            Self::String(s) => match s.as_str() {
                "true" | "yes" | "on" | "1" => Some(true),
                "false" | "no" | "off" | "0" => Some(false),
                _ => None,
            },
        }
    }

    pub fn as_i64(&self) -> Option<i64> {
        match self {
            Self::Int(v) => Some(*v),
            Self::Bool(v) => Some(i64::from(*v)),
            Self::Double(v) => Some(*v as i64),
            Self::String(s) => parse_int(s),
        }
    }

    pub fn as_f64(&self) -> Option<f64> {
        match self {
            Self::Double(v) => Some(*v),
            Self::Int(v) => Some(*v as f64),
            Self::Bool(v) => Some(if *v { 1.0 } else { 0.0 }),
            Self::String(s) => s.parse().ok(),
        }
    }

    /// 与 C++ `ConfigValue::str()` 类似：把标量转成字符串。
    pub fn to_string_value(&self) -> String {
        match self {
            Self::Bool(true) => "true".to_string(),
            Self::Bool(false) => "false".to_string(),
            Self::Int(v) => v.to_string(),
            Self::Double(v) => v.to_string(),
            Self::String(s) => s.clone(),
        }
    }
}

/// 与 C++ `strtol(..., 0)` 对齐：支持十进制、0x 十六进制、前导 0 八进制。
fn parse_int(value: &str) -> Option<i64> {
    let value = value.trim();
    let (negative, body) = match value.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, value),
    };
    let (radix, digits) =
        if let Some(hex) = body.strip_prefix("0x").or_else(|| body.strip_prefix("0X")) {
            (16, hex)
        } else if let Some(oct) = body.strip_prefix("0o") {
            (8, oct)
        } else if body.len() > 1 && body.starts_with('0') {
            (8, &body[1..])
        } else {
            (10, body)
        };
    let magnitude = i64::from_str_radix(digits, radix).ok()?;
    Some(if negative { -magnitude } else { magnitude })
}

impl From<&str> for ConfigValue {
    fn from(value: &str) -> Self {
        Self::String(value.to_string())
    }
}

impl From<String> for ConfigValue {
    fn from(value: String) -> Self {
        Self::String(value)
    }
}

impl From<bool> for ConfigValue {
    fn from(value: bool) -> Self {
        Self::Bool(value)
    }
}

impl From<i32> for ConfigValue {
    fn from(value: i32) -> Self {
        Self::Int(i64::from(value))
    }
}

impl From<i64> for ConfigValue {
    fn from(value: i64) -> Self {
        Self::Int(value)
    }
}

impl From<f64> for ConfigValue {
    fn from(value: f64) -> Self {
        Self::Double(value)
    }
}

/// 配置节点。
#[derive(Clone, Debug, Default, PartialEq)]
pub enum ConfigItem {
    #[default]
    Null,
    Value(ConfigValue),
    List(ConfigList),
    Map(ConfigMap),
}

impl ConfigItem {
    pub fn as_value(&self) -> Option<&ConfigValue> {
        match self {
            Self::Value(v) => Some(v),
            _ => None,
        }
    }

    pub fn as_list(&self) -> Option<&ConfigList> {
        match self {
            Self::List(v) => Some(v),
            _ => None,
        }
    }

    pub fn as_list_mut(&mut self) -> Option<&mut ConfigList> {
        match self {
            Self::List(v) => Some(v),
            _ => None,
        }
    }

    pub fn as_map(&self) -> Option<&ConfigMap> {
        match self {
            Self::Map(v) => Some(v),
            _ => None,
        }
    }

    pub fn as_map_mut(&mut self) -> Option<&mut ConfigMap> {
        match self {
            Self::Map(v) => Some(v),
            _ => None,
        }
    }

    pub fn is_map(&self) -> bool {
        matches!(self, Self::Map(_))
    }

    pub fn is_null(&self) -> bool {
        matches!(self, Self::Null)
    }
}

/// 配置列表，对应 `ConfigList`。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ConfigList {
    items: Vec<ConfigItem>,
}

impl ConfigList {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn append(&mut self, item: impl Into<ConfigItem>) -> bool {
        self.items.push(item.into());
        true
    }

    pub fn push(&mut self, item: impl Into<ConfigItem>) {
        self.items.push(item.into());
    }

    pub fn get(&self, index: usize) -> Option<&ConfigItem> {
        self.items.get(index)
    }

    pub fn get_mut(&mut self, index: usize) -> Option<&mut ConfigItem> {
        self.items.get_mut(index)
    }

    pub fn get_value_at(&self, index: usize) -> Option<&ConfigValue> {
        self.items.get(index)?.as_value()
    }

    /// 对应 C++ `ConfigList::SetAt`：越界时先扩容。
    pub fn set(&mut self, index: usize, item: ConfigItem) -> bool {
        if index >= self.items.len() {
            self.items.resize_with(index + 1, ConfigItem::default);
        }
        self.items[index] = item;
        true
    }

    /// 对应 C++ `ConfigList::Insert`：越界时先补空。
    pub fn insert(&mut self, index: usize, item: ConfigItem) -> bool {
        if index > self.items.len() {
            self.items.resize_with(index, ConfigItem::default);
        }
        self.items.insert(index, item);
        true
    }

    pub fn clear(&mut self) {
        self.items.clear();
    }

    pub fn size(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    pub fn iter(&self) -> impl Iterator<Item = &ConfigItem> {
        self.items.iter()
    }
}

impl From<Vec<ConfigItem>> for ConfigList {
    fn from(items: Vec<ConfigItem>) -> Self {
        Self { items }
    }
}

impl From<Vec<ConfigValue>> for ConfigList {
    fn from(values: Vec<ConfigValue>) -> Self {
        Self {
            items: values.into_iter().map(ConfigItem::Value).collect(),
        }
    }
}

impl From<ConfigMap> for ConfigItem {
    fn from(value: ConfigMap) -> Self {
        Self::Map(value)
    }
}

impl From<ConfigList> for ConfigItem {
    fn from(value: ConfigList) -> Self {
        Self::List(value)
    }
}

impl From<ConfigValue> for ConfigItem {
    fn from(value: ConfigValue) -> Self {
        Self::Value(value)
    }
}

impl From<&str> for ConfigItem {
    fn from(value: &str) -> Self {
        Self::Value(ConfigValue::String(value.to_string()))
    }
}

impl From<String> for ConfigItem {
    fn from(value: String) -> Self {
        Self::Value(ConfigValue::String(value))
    }
}

/// 配置映射，对应 `ConfigMap`。
///
/// C++ 侧是 `std::map`（有序），这里用 `BTreeMap` 保持一致。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ConfigMap {
    map: BTreeMap<String, ConfigItem>,
}

impl ConfigMap {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn insert(&mut self, key: impl Into<String>, item: impl Into<ConfigItem>) -> bool {
        self.map.insert(key.into(), item.into());
        true
    }

    pub fn get(&self, key: &str) -> Option<&ConfigItem> {
        self.map.get(key)
    }

    pub fn get_mut(&mut self, key: &str) -> Option<&mut ConfigItem> {
        self.map.get_mut(key)
    }

    pub fn get_value(&self, key: &str) -> Option<&ConfigValue> {
        self.map.get(key)?.as_value()
    }

    pub fn has_key(&self, key: &str) -> bool {
        self.map.contains_key(key)
    }

    pub fn len(&self) -> usize {
        self.map.len()
    }

    pub fn is_empty(&self) -> bool {
        self.map.is_empty()
    }

    pub fn iter(&self) -> impl Iterator<Item = (&String, &ConfigItem)> {
        self.map.iter()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn list_get_value_at() {
        let list = ConfigList::from(vec![
            ConfigValue::String("xlit/a/b/".into()),
            ConfigValue::String("erase/^x$/".into()),
        ]);
        assert_eq!(list.size(), 2);
        assert_eq!(
            list.get_value_at(0).and_then(ConfigValue::as_str),
            Some("xlit/a/b/")
        );
        assert!(list.get_value_at(1).is_some());
        assert!(list.get_value_at(2).is_none());
    }

    #[test]
    fn null_item_is_default() {
        assert!(ConfigItem::default().is_null());
    }

    #[test]
    fn scalar_coercions() {
        assert_eq!(ConfigValue::from("1").as_i64(), Some(1));
        assert_eq!(ConfigValue::from(2.5).as_i64(), Some(2));
        assert_eq!(ConfigValue::from("on").as_bool(), Some(true));
        assert_eq!(ConfigValue::from(3).to_string_value(), "3");
    }

    #[test]
    fn map_is_ordered() {
        let mut map = ConfigMap::new();
        map.insert("b", ConfigValue::from(2));
        map.insert("a", ConfigValue::from(1));
        let keys: Vec<_> = map.iter().map(|(k, _)| k.as_str()).collect();
        assert_eq!(keys, vec!["a", "b"]);
    }
}
