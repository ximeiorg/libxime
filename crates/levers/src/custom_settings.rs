//! 最小 `RimeCustomSettings`，对应 levers API 的 bool 定制入口。

use std::collections::BTreeMap;

pub struct CustomSettings {
    app_name: String,
    schema_id: String,
    bools: BTreeMap<String, bool>,
    ints: BTreeMap<String, i64>,
    strings: BTreeMap<String, String>,
    lists: BTreeMap<String, Vec<String>>,
}

impl CustomSettings {
    pub fn new(app_name: impl Into<String>, schema_id: impl Into<String>) -> Option<Self> {
        let app_name = app_name.into();
        let schema_id = schema_id.into();
        if app_name.is_empty() {
            return None;
        }
        Some(Self {
            app_name,
            schema_id,
            bools: BTreeMap::new(),
            ints: BTreeMap::new(),
            strings: BTreeMap::new(),
            lists: BTreeMap::new(),
        })
    }

    pub fn customize_bool(&mut self, key: &str, value: bool) -> bool {
        if key.is_empty() {
            return false;
        }
        self.bools.insert(key.to_string(), value);
        true
    }

    pub fn get_bool(&self, key: &str) -> Option<bool> {
        self.bools.get(key).copied()
    }

    pub fn customize_int(&mut self, key: &str, value: i64) -> bool {
        if key.is_empty() {
            return false;
        }
        self.ints.insert(key.to_string(), value);
        true
    }

    pub fn get_int(&self, key: &str) -> Option<i64> {
        self.ints.get(key).copied()
    }

    pub fn customize_string(&mut self, key: &str, value: impl Into<String>) -> bool {
        if key.is_empty() {
            return false;
        }
        self.strings.insert(key.to_string(), value.into());
        true
    }

    pub fn get_string(&self, key: &str) -> Option<&str> {
        self.strings.get(key).map(String::as_str)
    }

    pub fn customize_list(&mut self, key: &str, value: Vec<String>) -> bool {
        if key.is_empty() {
            return false;
        }
        self.lists.insert(key.to_string(), value);
        true
    }

    pub fn get_list(&self, key: &str) -> Option<&[String]> {
        self.lists.get(key).map(Vec::as_slice)
    }

    pub fn app_name(&self) -> &str {
        &self.app_name
    }

    pub fn schema_id(&self) -> &str {
        &self.schema_id
    }

    pub fn destroy(self) {}
}
