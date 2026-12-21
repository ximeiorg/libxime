//! `Config` 的只读实现。
//!
//! 当前支持：
//! - YAML -> `ConfigItem`
//! - `/` 路径导航（map 键、list 数字下标）
//! - `GetBool/GetInt/GetDouble/GetString/GetList/GetMap/IsNull`
//!
//! TODO（P4）：`__include`/`__patch`、`ConfigData`/`ConfigItemRef`、写回 YAML。

use std::fmt;
use std::fs;
use std::path::Path;

use serde_json::{Map, Value};

use crate::{ConfigItem, ConfigList, ConfigMap, ConfigValue};

#[derive(Debug)]
pub enum ConfigError {
    Io(std::io::Error),
    Yaml(String),
    Empty,
}

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(e) => write!(f, "config io error: {e}"),
            Self::Yaml(e) => write!(f, "config yaml error: {e}"),
            Self::Empty => write!(f, "config yaml is empty"),
        }
    }
}

impl std::error::Error for ConfigError {}

impl From<std::io::Error> for ConfigError {
    fn from(value: std::io::Error) -> Self {
        Self::Io(value)
    }
}

/// 配置树。
#[derive(Clone, Debug, PartialEq)]
pub struct Config {
    root: ConfigItem,
    modified: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self::new()
    }
}

impl Config {
    pub fn new() -> Self {
        Self {
            root: ConfigItem::Map(ConfigMap::new()),
            modified: false,
        }
    }

    pub fn from_yaml_str(yaml: &str) -> Result<Self, ConfigError> {
        let value: Value =
            serde_saphyr::from_str(yaml).map_err(|e| ConfigError::Yaml(e.to_string()))?;
        Ok(Self {
            root: convert_json(&value),
            modified: false,
        })
    }

    pub fn load_from_file(path: impl AsRef<Path>) -> Result<Self, ConfigError> {
        let text = fs::read_to_string(path)?;
        Self::from_yaml_str(&text)
    }

    pub fn root(&self) -> &ConfigItem {
        &self.root
    }

    pub(crate) fn from_root(root: ConfigItem) -> Self {
        Self {
            root,
            modified: false,
        }
    }

    /// 用给定根节点构造 Config（W3.4 Lua Config 对象回写引擎时用；
    /// 根可以是 `ConfigItem::Null`，对齐 C++ `ConfigData::root` 空指针）。
    pub fn from_root_item(root: ConfigItem) -> Self {
        Self::from_root(root)
    }

    pub fn modified(&self) -> bool {
        self.modified
    }

    pub fn clear_item(&mut self, path: &str) -> bool {
        let result = self.set_item(path, ConfigItem::Null);
        if result {
            self.modified = true;
        }
        result
    }

    pub fn get_item(&self, path: &str) -> Option<&ConfigItem> {
        let mut node = &self.root;
        for part in path.split('/').filter(|p| !p.is_empty()) {
            node = match node {
                ConfigItem::Map(map) => map.get(part)?,
                ConfigItem::List(list) => {
                    let index = if is_list_item_reference(part) {
                        list_index(list, part).0
                    } else {
                        part.parse().ok()?
                    };
                    list.get(index)?
                }
                _ => return None,
            };
        }
        Some(node)
    }

    pub fn get_value(&self, path: &str) -> Option<&ConfigValue> {
        self.get_item(path)?.as_value()
    }

    pub fn get_bool(&self, path: &str) -> Option<bool> {
        self.get_value(path)?.as_bool()
    }

    pub fn get_int(&self, path: &str) -> Option<i64> {
        self.get_value(path)?.as_i64()
    }

    pub fn get_double(&self, path: &str) -> Option<f64> {
        self.get_value(path)?.as_f64()
    }

    pub fn get_string(&self, path: &str) -> Option<String> {
        self.get_value(path).map(ConfigValue::to_string_value)
    }

    pub fn get_list(&self, path: &str) -> Option<&ConfigList> {
        self.get_item(path)?.as_list()
    }

    pub fn get_map(&self, path: &str) -> Option<&ConfigMap> {
        self.get_item(path)?.as_map()
    }

    pub fn get_list_mut(&mut self, path: &str) -> Option<&mut ConfigList> {
        self.modified = true;
        match self.get_item_mut(path)? {
            ConfigItem::List(list) => Some(list),
            _ => None,
        }
    }

    pub fn get_item_mut(&mut self, path: &str) -> Option<&mut ConfigItem> {
        let parts: Vec<&str> = path.split('/').filter(|p| !p.is_empty()).collect();
        let mut node = &mut self.root;
        for part in parts {
            node = match node {
                ConfigItem::Map(map) => map.get_mut(part)?,
                ConfigItem::List(list) => {
                    let index = if is_list_item_reference(part) {
                        list_index(list, part).0
                    } else {
                        part.parse().ok()?
                    };
                    list.get_mut(index)?
                }
                _ => return None,
            };
        }
        Some(node)
    }

    /// 对应 `ConfigData::TraverseWrite`：写入/创建路径，失败返回 `false`。
    pub fn set_item(&mut self, path: &str, item: ConfigItem) -> bool {
        self.modified = true;
        let parts: Vec<&str> = path.split('/').filter(|p| !p.is_empty()).collect();
        if parts.is_empty() {
            self.root = item;
            self.modified = true;
            return true;
        }
        set_in(&mut self.root, &parts, item)
    }

    pub fn set_string(&mut self, path: &str, value: &str) -> bool {
        self.set_item(
            path,
            ConfigItem::Value(ConfigValue::String(value.to_string())),
        )
    }

    pub fn set_int(&mut self, path: &str, value: i64) -> bool {
        self.set_item(path, ConfigItem::Value(ConfigValue::Int(value)))
    }

    pub fn set_bool(&mut self, path: &str, value: bool) -> bool {
        self.set_item(path, ConfigItem::Value(ConfigValue::Bool(value)))
    }

    pub fn to_yaml_string(&self) -> Result<String, ConfigError> {
        let value = to_json(&self.root);
        serde_saphyr::to_string(&value).map_err(|e| ConfigError::Yaml(e.to_string()))
    }

    pub fn save_to_file(&self, path: impl AsRef<Path>) -> Result<(), ConfigError> {
        let text = self.to_yaml_string()?;
        fs::write(path, text)?;
        Ok(())
    }

    pub fn is_list(&self, path: &str) -> bool {
        self.get_item(path)
            .is_some_and(|item| item.as_list().is_some())
    }

    pub fn is_map(&self, path: &str) -> bool {
        self.get_item(path)
            .is_some_and(|item| item.as_map().is_some())
    }

    pub fn get_list_size(&self, path: &str) -> usize {
        self.get_list(path).map_or(0, ConfigList::size)
    }

    /// 保持一致：缺失或 Null 都视为 null。
    pub fn has_key(&self, path: &str) -> bool {
        self.get_item(path).is_some()
    }

    pub fn is_value(&self, path: &str) -> bool {
        self.get_item(path)
            .is_some_and(|item| item.as_value().is_some())
    }

    pub fn is_null(&self, path: &str) -> bool {
        self.get_item(path).is_none_or(ConfigItem::is_null)
    }
}

fn convert_json(node: &Value) -> ConfigItem {
    match node {
        Value::Null => ConfigItem::Null,
        // `ConvertFromYaml` 把所有标量都当字符串保存。
        Value::Bool(value) => ConfigItem::Value(ConfigValue::String(value.to_string())),
        Value::Number(value) => ConfigItem::Value(ConfigValue::String(value.to_string())),
        Value::String(value) => ConfigItem::Value(ConfigValue::String(value.clone())),
        Value::Array(items) => {
            let list: Vec<ConfigItem> = items.iter().map(convert_json).collect();
            ConfigItem::List(ConfigList::from(list))
        }
        Value::Object(object) => {
            let mut map = ConfigMap::new();
            for (key, value) in object {
                map.insert(key.clone(), convert_json(value));
            }
            ConfigItem::Map(map)
        }
    }
}

fn to_json(item: &ConfigItem) -> Value {
    match item {
        ConfigItem::Null => Value::Null,
        ConfigItem::Value(value) => match value {
            ConfigValue::String(value) => Value::String(value.clone()),
            ConfigValue::Bool(value) => Value::Bool(*value),
            ConfigValue::Int(value) => Value::Number((*value).into()),
            ConfigValue::Double(value) => serde_json::Number::from_f64(*value)
                .map(Value::Number)
                .unwrap_or_else(|| Value::String(value.to_string())),
        },
        ConfigItem::List(list) => Value::Array(list.iter().map(to_json).collect()),
        ConfigItem::Map(map) => {
            let mut object = Map::new();
            for (key, value) in map.iter() {
                if value.is_null() {
                    continue;
                }
                object.insert(key.clone(), to_json(value));
            }
            Value::Object(object)
        }
    }
}

fn is_list_item_reference(key: &str) -> bool {
    let bytes = key.as_bytes();
    bytes.len() > 1 && bytes[0] == b'@' && bytes[1].is_ascii_alphanumeric()
}

fn is_container(item: &ConfigItem) -> bool {
    matches!(item, ConfigItem::List(_) | ConfigItem::Map(_))
}

fn container_for(next: &str) -> ConfigItem {
    if is_list_item_reference(next) {
        ConfigItem::List(ConfigList::new())
    } else {
        ConfigItem::Map(ConfigMap::new())
    }
}

/// 对应 `ConfigData::ResolveListIndex` 的索引计算部分。
///
/// 返回 `(index, will_insert)`；`@before`/`@after` 需要先插入占位。
fn list_index(list: &ConfigList, key: &str) -> (usize, bool) {
    let mut cursor = 1usize;
    let mut index = 0usize;
    let mut will_insert = false;
    let rest = &key[1..];
    if rest.starts_with("next") {
        cursor += 4;
        index = list.size();
    } else if rest.starts_with("before") {
        cursor += 6;
        will_insert = true;
    } else if rest.starts_with("after") {
        cursor += 5;
        index += 1;
        will_insert = true;
    }
    if cursor < key.len() && key.as_bytes()[cursor] == b' ' {
        cursor += 1;
    }
    if key[cursor..].starts_with("last") {
        index += list.size();
        if index != 0 {
            index = index.saturating_sub(1);
        }
    } else {
        let digits: String = key[cursor..]
            .chars()
            .take_while(char::is_ascii_digit)
            .collect();
        index += digits.parse().unwrap_or(0);
    }
    (index, will_insert)
}

fn resolve_list_index(list: &mut ConfigList, key: &str, insert: bool) -> usize {
    let (index, will_insert) = list_index(list, key);
    if will_insert && insert {
        list.insert(index, ConfigItem::Null);
    }
    index
}

fn set_in(node: &mut ConfigItem, parts: &[&str], item: ConfigItem) -> bool {
    let part = parts[0];
    if is_list_item_reference(part) {
        let ConfigItem::List(list) = node else {
            return false;
        };
        let index = resolve_list_index(list, part, true);
        if parts.len() == 1 {
            return list.set(index, item);
        }
        if list.get(index).is_none() {
            list.set(index, ConfigItem::Null);
        }
        let Some(child) = list.get_mut(index) else {
            return false;
        };
        if child.is_null() {
            *child = container_for(parts[1]);
        }
        if !is_container(child) {
            return false;
        }
        return set_in(child, &parts[1..], item);
    }

    let ConfigItem::Map(map) = node else {
        return false;
    };
    if parts.len() == 1 {
        return map.insert(part, item);
    }
    if !map.has_key(part) {
        map.insert(part, container_for(parts[1]));
    }
    let Some(child) = map.get_mut(part) else {
        return false;
    };
    if child.is_null() {
        *child = container_for(parts[1]);
    }
    if !is_container(child) {
        return false;
    }
    set_in(child, &parts[1..], item)
}
