//! `__include` / `__patch` / `__append` / `__merge` 的 eager 编译器。
//!
//! 语义参考既有实现：
//! - `__include` 解析本地/外部引用，再把同一 map 里的字面量按 merge-tree 覆盖上去；
//! - `__patch` 支持字符串引用、字面量 map、patch list；
//! - `__append`、`__merge`、`/+`、`/=`、`@next/@last/@before/@after/@N`。
//!
//! 未实现依赖图/优先级/插件的惰性求值，采用 eager 递归；
//! 循环引用目前 best-effort 返回未编译节点。

use std::collections::HashMap;
use std::fmt;

use crate::config::{Config, ConfigError};
use crate::{ConfigItem, ConfigList, ConfigMap, ConfigValue};

type ResourceId = String;

pub type ResourceLoader<'a> = dyn Fn(&str) -> Option<String> + 'a;

pub struct ConfigCompiler<'a> {
    loader: &'a ResourceLoader<'a>,
    raw: HashMap<ResourceId, Config>,
    compiled: HashMap<(ResourceId, String), ConfigItem>,
    active: Vec<(ResourceId, String)>,
    /// 非可选引用解析失败等硬错误；`compile` 结束时统一报出。
    errors: Vec<String>,
    /// 正在编译 `__patch` / `__merge` 的载荷：那里的键是路径而不是字面量。
    path_keys: bool,
}

impl fmt::Debug for ConfigCompiler<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ConfigCompiler")
            .field("resources", &self.raw.keys().collect::<Vec<_>>())
            .finish()
    }
}

impl<'a> ConfigCompiler<'a> {
    pub fn new(loader: &'a ResourceLoader<'a>) -> Self {
        Self {
            loader,
            raw: HashMap::new(),
            compiled: HashMap::new(),
            active: Vec::new(),
            errors: Vec::new(),
            path_keys: false,
        }
    }

    pub fn compile(&mut self, resource_id: &str) -> Result<Config, ConfigError> {
        let item = self
            .compile_path(resource_id, "")
            .ok_or_else(|| ConfigError::Yaml(format!("resource not found: {resource_id}")))?;
        if let Some(error) = self.errors.first() {
            return Err(ConfigError::Yaml(error.clone()));
        }
        Ok(Config::from_root(item))
    }

    /// 编译方案配置：`menu`、`navigator`、`selector` 三段以 `default` 为基底。
    ///
    /// 参考实现在编译 `.schema` 资源时统一把这三段 include 进来，方案自己写的
    /// 字面量再盖在基底上（`menu/page_size` 就是这么来的）。
    pub fn compile_schema(&mut self, resource_id: &str) -> Result<Config, ConfigError> {
        let mut config = self.compile(resource_id)?;
        for section in ["menu", "navigator", "selector"] {
            let Some(mut base) =
                self.resolve_reference(resource_id, &format!("default:/{section}"))
            else {
                continue;
            };
            if let Some(current) = config.get_item(section) {
                overlay_tree(&mut base, current);
            }
            config.set_item(section, base);
        }
        Ok(config)
    }

    /// 编译普通配置并应用 `<name>.custom` 的 `patch` 节点。
    pub fn compile_patched(
        &mut self,
        resource_id: &str,
        patch_resource: &str,
    ) -> Result<Config, ConfigError> {
        let mut config = self.compile(resource_id)?;
        self.apply_patch_resource(&mut config, patch_resource);
        Ok(config)
    }

    /// 编译方案配置并应用 `<name>.custom` 的 `patch` 节点。
    pub fn compile_schema_patched(
        &mut self,
        resource_id: &str,
        patch_resource: &str,
    ) -> Result<Config, ConfigError> {
        let mut config = self.compile_schema(resource_id)?;
        self.apply_patch_resource(&mut config, patch_resource);
        Ok(config)
    }

    /// 对已编译配置应用 `patch_resource:/patch`（缺失时视为无补丁）。
    ///
    /// 直接读取 patch 原始节点，避免把 `+path` / `path/+` 这类路径键
    /// 在普通 map 编译阶段当成字面量改写。
    pub fn apply_patch_resource(&mut self, config: &mut Config, patch_resource: &str) {
        if !self.ensure_raw(patch_resource) {
            return;
        }
        let Some(patch) = self.raw_path(patch_resource, "patch") else {
            return;
        };
        let mut root = config.root().clone();
        self.apply_patch(&mut root, &patch, patch_resource);
        *config = Config::from_root(root);
    }

    /// 直接应用已解析的 `patch:` 节点内容（调用方持有）。
    pub fn apply_patch_item(&mut self, config: &mut Config, patch_root: &ConfigItem) {
        let Some(patch) = patch_root
            .as_map()
            .and_then(|map| map.get("patch"))
            .cloned()
        else {
            return;
        };
        let mut root = config.root().clone();
        self.apply_patch(&mut root, &patch, "");
        *config = Config::from_root(root);
    }

    fn ensure_raw(&mut self, resource_id: &str) -> bool {
        if self.raw.contains_key(resource_id) {
            return true;
        }
        let Some(text) = (self.loader)(resource_id) else {
            return false;
        };
        let Ok(config) = Config::from_yaml_str(&text) else {
            return false;
        };
        self.raw.insert(resource_id.to_string(), config);
        true
    }

    fn raw_root(&self, resource_id: &str) -> Option<ConfigItem> {
        self.raw.get(resource_id).map(|c| c.root().clone())
    }

    fn compile_path(&mut self, resource_id: &str, path: &str) -> Option<ConfigItem> {
        let path = path.trim_start_matches('/').to_string();
        if !self.ensure_raw(resource_id) {
            return None;
        }
        let key = (resource_id.to_string(), path.clone());
        if let Some(item) = self.compiled.get(&key) {
            return Some(item.clone());
        }
        if self.active.contains(&key) {
            return self.raw_path(resource_id, &path);
        }

        self.active.push(key.clone());
        let result = if path.is_empty() {
            self.raw_root(resource_id)
                .map(|raw| self.compile_item(&raw, resource_id, ""))
        } else if let Some(raw) = self.raw_path(resource_id, &path)
            && !matches!(&raw, ConfigItem::Map(map) if map.has_key("__include") || map.has_key("__patch"))
        {
            Some(self.compile_item(&raw, resource_id, &path))
        } else {
            let (head, rest) = path.split_once('/').unwrap_or((path.as_str(), ""));
            let head_item = self
                .raw_root(resource_id)
                .and_then(|raw| raw.as_map().and_then(|m| m.get(head)).cloned());
            head_item.map(|item| {
                let compiled = self.compile_item(&item, resource_id, head);
                if rest.is_empty() {
                    compiled
                } else {
                    get_path(&compiled, rest).unwrap_or(ConfigItem::Null)
                }
            })
        };
        self.active.pop();
        if let Some(item) = &result {
            self.compiled.insert(key, item.clone());
        }
        result
    }

    fn raw_path(&self, resource_id: &str, path: &str) -> Option<ConfigItem> {
        let root = self.raw_root(resource_id)?;
        if path.is_empty() {
            Some(root)
        } else {
            get_path(&root, path)
        }
    }

    fn compile_item(&mut self, item: &ConfigItem, resource_id: &str, path: &str) -> ConfigItem {
        match item {
            ConfigItem::Map(map) => self.compile_map(map, resource_id, path),
            ConfigItem::List(list) => {
                let items: Vec<ConfigItem> = list
                    .iter()
                    .enumerate()
                    .map(|(i, child)| {
                        self.compile_item(child, resource_id, &format!("{path}/@{i}"))
                    })
                    .collect();
                ConfigItem::List(ConfigList::from(items))
            }
            other => other.clone(),
        }
    }

    fn compile_map(&mut self, map: &ConfigMap, resource_id: &str, path: &str) -> ConfigItem {
        let mut include: Option<String> = None;
        // `import_preset` 是「基底」：方案自己的 `__include` 要覆盖它。
        let mut preset: Option<String> = None;
        let mut patches: Vec<ConfigItem> = Vec::new();
        let mut appends: Vec<ConfigItem> = Vec::new();
        let mut merges: Vec<ConfigItem> = Vec::new();
        let mut literals: Vec<(String, ConfigItem)> = Vec::new();

        for (key, value) in map.iter() {
            match key.as_str() {
                "__include" => {
                    if let Some(ConfigValue::String(s)) = value.as_value() {
                        include = Some(s.clone());
                    }
                }
                "__patch" => patches.push(value.clone()),
                "__append" => appends.push(value.clone()),
                "__merge" => merges.push(value.clone()),
                "import_preset" => {
                    if let Some(ConfigValue::String(name)) = value.as_value()
                        && !path.is_empty()
                    {
                        preset = Some(format!("{name}:/{path}"));
                    }
                }
                _ => literals.push((key.clone(), value.clone())),
            }
        }

        let has_include = include.is_some() || preset.is_some();
        // 基底是预设，`__include` 的内容盖在它上面（参考实现里方案显式 include
        // 的那份才是最终意图：`symbols:/punctuator` 要压过预设的 punctuator）。
        let base_reference = preset.clone().or(include.clone());
        let mut base = match base_reference {
            Some(reference) => match self.resolve_reference(resource_id, &reference) {
                Some(item) => item,
                None => {
                    // 只有以 `?` 结尾的引用允许缺失。
                    if !split_optional(&reference).1 {
                        let (resource, path) =
                            split_reference(resource_id, reference.trim_end_matches('?'));
                        self.errors
                            .push(format!("无法解析引用：{resource}:/{path}"));
                    }
                    ConfigItem::Map(ConfigMap::new())
                }
            },
            None => ConfigItem::Map(ConfigMap::new()),
        };

        // 预设作基底，`__include` 的内容递归盖上去：方案里显式 include 的那份
        // （如 `symbols:/punctuator`）要压过预设的同名组件。
        if let (Some(_), Some(reference)) = (preset.as_ref(), include.as_ref())
            && let Some(overlay) = self.resolve_reference(resource_id, reference)
        {
            overlay_tree(&mut base, &overlay);
        }

        for (key, raw) in literals {
            // 节点上的字面量键不是路径：标点表里的 `/`、`=`、`$` 这些单字符键，
            // 以及 `punctuator/symbols` 的 `/fh`、`/1` 这类分类键，一旦按 `/`
            // 拆路径就会被写坏（`/1` 变成 `1`，按数字键会冒出一堆符号候选）。
            if key.starts_with('/') || key.chars().count() == 1 {
                let compiled = self.compile_item(&raw, resource_id, &format!("{path}/{key}"));
                merge_literal(&mut base, &key, compiled);
            } else if has_include {
                // include 的字面量是覆盖 tree；保留 directive map 供 merge 解读。
                self.edit_node(&mut base, &key, &raw, true, resource_id);
            } else {
                let compiled = self.compile_item(&raw, resource_id, &format!("{path}/{key}"));
                self.edit_node(&mut base, &key, &compiled, true, resource_id);
            }
        }
        for raw in appends {
            let compiled = self.compile_item(&raw, resource_id, &format!("{path}/__append"));
            append_value(&mut base, &compiled);
        }
        for raw in merges {
            // `__merge` 的内容要按指令在原节点上解读，不能先单独编译，
            // 否则里面的 `__append` 会先作用到空节点上。
            let saved_path_keys = self.path_keys;
            self.path_keys = true;
            self.merge_map(&mut base, &raw, resource_id);
            self.path_keys = saved_path_keys;
        }
        for patch in patches {
            self.apply_patch(&mut base, &patch, resource_id);
        }
        base
    }

    fn resolve_reference(&mut self, current: &str, qualified: &str) -> Option<ConfigItem> {
        let (body, optional) = split_optional(qualified);
        let (resource_id, local_path) = split_reference(current, body);
        let item = self.compile_path(&resource_id, &local_path);
        if item.is_none() && !optional {
            return None;
        }
        item
    }

    fn resolve_raw_reference(&mut self, current: &str, qualified: &str) -> Option<ConfigItem> {
        let (body, _optional) = split_optional(qualified);
        let (resource_id, local_path) = split_reference(current, body);
        if !self.ensure_raw(&resource_id) {
            return None;
        }
        self.raw_path(&resource_id, &local_path)
    }

    fn edit_node(
        &mut self,
        target: &mut ConfigItem,
        key: &str,
        value: &ConfigItem,
        merge_tree: bool,
        resource_id: &str,
    ) {
        if key == "__append" {
            append_value(target, value);
            return;
        }
        if key == "__merge" {
            self.merge_map(target, value, resource_id);
            return;
        }
        let (path, appending, merging_op) = if let Some(path) = key.strip_prefix('+') {
            (path, true, false)
        } else if let Some(path) = key.strip_suffix("/+") {
            (path, true, false)
        } else if let Some(path) = key.strip_suffix("/=") {
            (path, false, true)
        } else {
            (key, false, false)
        };

        let Some(slot) = slot_mut(target, path) else {
            return;
        };
        if appending {
            // `/+` 对 list 是追加元素，对 map 是合并字段。
            if slot.is_map() && value.is_map() {
                self.merge_map(slot, value, resource_id);
            } else {
                append_value(slot, value);
            }
        } else if merging_op {
            // `/=` 是「用给定值替换目标节点」。
            *slot = value.clone();
        } else if merge_tree && value.is_null() {
            // merge_tree 下 null 是 no-op
        } else if merge_tree && value.is_map() {
            self.merge_map(slot, value, resource_id);
        } else {
            *slot = value.clone();
        }
    }

    fn merge_map(&mut self, target: &mut ConfigItem, value: &ConfigItem, resource_id: &str) {
        let Some(map) = value.as_map() else {
            return;
        };
        // 1. 先合并 __include
        if let Some(included) = map.get("__include")
            && let Some(ConfigValue::String(reference)) = included.as_value()
            && let Some(included) = self.resolve_reference(resource_id, reference)
        {
            // 只有编译指令的节点可以被列表整体替换，例如：
            //   node:
            //     __include: some_list
            //     __patch: ...
            // 有其他数据键时仍按 map 合并（merge-tree）。
            let directives_only = map.iter().all(|(key, _)| key.starts_with("__"));
            if directives_only && matches!(included, ConfigItem::List(_)) {
                *target = included;
            } else {
                self.merge_map(target, &included, resource_id);
            }
        }
        // 2. 字面量（先写入/覆盖）
        for (key, child) in map.iter() {
            if key.starts_with("__") {
                continue;
            }
            // 键里带 `/` 但当前不是 `__merge`/`__patch` 载荷时，它是**字面量键**
            // （标点表里的 `/`、符号表的 `/fh`），按路径拆会把映射写坏。
            if key.contains('/') && !self.path_keys {
                let compiled =
                    self.compile_item(child, resource_id, &format!("{resource_id}/{key}"));
                merge_literal(target, key, compiled);
            } else {
                self.edit_node(target, key, child, true, resource_id);
            }
        }
        // 3. __append / __merge
        for directive in ["__append", "__merge"] {
            if let Some(child) = map.get(directive) {
                if directive == "__append" {
                    append_value(target, child);
                } else {
                    self.merge_map(target, child, resource_id);
                }
            }
        }
        // 4. __patch 最后应用
        if let Some(patch) = map.get("__patch") {
            self.apply_patch(target, patch, resource_id);
        }
    }

    fn apply_patch(&mut self, target: &mut ConfigItem, patch: &ConfigItem, resource_id: &str) {
        let saved_path_keys = self.path_keys;
        self.path_keys = true;
        self.apply_patch_inner(target, patch, resource_id);
        self.path_keys = saved_path_keys;
    }

    fn apply_patch_inner(
        &mut self,
        target: &mut ConfigItem,
        patch: &ConfigItem,
        resource_id: &str,
    ) {
        match patch {
            ConfigItem::List(list) => {
                for child in list.iter() {
                    self.apply_patch(target, child, resource_id);
                }
            }
            ConfigItem::Map(map) => {
                for (key, value) in map.iter() {
                    if key == "__append" {
                        let compiled = self.compile_item(
                            value,
                            resource_id,
                            &format!("{resource_id}/__append"),
                        );
                        append_value(target, &compiled);
                    } else if key == "__merge" {
                        let compiled = self.compile_item(
                            value,
                            resource_id,
                            &format!("{resource_id}/__merge"),
                        );
                        self.merge_map(target, &compiled, resource_id);
                    } else {
                        self.edit_node(target, key, value, false, resource_id);
                    }
                }
            }
            ConfigItem::Value(ConfigValue::String(reference)) => {
                if let Some(resolved) = self.resolve_raw_reference(resource_id, reference)
                    && let ConfigItem::Map(map) = resolved
                {
                    for (key, value) in map.iter() {
                        self.edit_node(target, key, value, false, resource_id);
                    }
                }
            }
            _ => {}
        }
    }
}

fn split_optional(qualified: &str) -> (&str, bool) {
    match qualified.strip_suffix('?') {
        Some(body) => (body, true),
        None => (qualified, false),
    }
}

fn split_reference<'a>(current: &'a str, body: &'a str) -> (String, String) {
    let (resource, path) = match body.find(':') {
        Some(0) => (current.to_string(), &body[1..]),
        Some(pos) => (body[..pos].to_string(), &body[pos + 1..]),
        None => (current.to_string(), body),
    };
    // 文档允许省略 `.yaml` 扩展名，两种写法都要能定位到同一个资源。
    let resource = resource
        .strip_suffix(".yaml")
        .unwrap_or(&resource)
        .to_string();
    (resource, path.trim_start_matches('/').to_string())
}

fn get_path(item: &ConfigItem, path: &str) -> Option<ConfigItem> {
    let mut node = item;
    for part in path.split('/').filter(|p| !p.is_empty()) {
        node = match node {
            ConfigItem::Map(map) => map.get(part)?,
            ConfigItem::List(list) => {
                let index = if is_list_ref(part) {
                    list_index(list, part).0
                } else {
                    part.parse().ok()?
                };
                list.get(index)?
            }
            _ => return None,
        };
    }
    Some(node.clone())
}

fn is_list_ref(key: &str) -> bool {
    let bytes = key.as_bytes();
    bytes.len() > 1 && bytes[0] == b'@' && bytes[1].is_ascii_alphanumeric()
}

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

fn container_for(next: &str) -> ConfigItem {
    if is_list_ref(next) {
        ConfigItem::List(ConfigList::new())
    } else {
        ConfigItem::Map(ConfigMap::new())
    }
}

/// 把 `source` 递归盖到 `target` 上：映射逐键合并，其余类型整体替换。
fn overlay_tree(target: &mut ConfigItem, source: &ConfigItem) {
    match (target, source) {
        (ConfigItem::Map(existing), ConfigItem::Map(incoming)) => {
            for (key, value) in incoming.iter() {
                match existing.get_mut(key) {
                    Some(slot) => overlay_tree(slot, value),
                    None => {
                        existing.insert(key.clone(), value.clone());
                    }
                }
            }
        }
        (slot, value) => *slot = value.clone(),
    }
}

/// 按字面量键写入：键里的 `/` 不拆路径；两侧都是映射时递归合并（覆盖语义）。
fn merge_literal(target: &mut ConfigItem, key: &str, value: ConfigItem) {
    let ConfigItem::Map(map) = target else {
        *target = match value {
            ConfigItem::Map(inner) => {
                let mut fresh = ConfigMap::new();
                fresh.insert(key.to_string(), ConfigItem::Map(inner));
                ConfigItem::Map(fresh)
            }
            other => other,
        };
        return;
    };
    match (map.get_mut(key), value) {
        (Some(ConfigItem::Map(existing)), ConfigItem::Map(incoming)) => {
            for (k, v) in incoming.iter() {
                match existing.get_mut(k) {
                    Some(ConfigItem::Map(child)) => match v.clone() {
                        ConfigItem::Map(next) => {
                            for (nk, nv) in next.iter() {
                                child.insert(nk.clone(), nv.clone());
                            }
                        }
                        other => {
                            existing.insert(k.clone(), other);
                        }
                    },
                    _ => {
                        existing.insert(k.clone(), v.clone());
                    }
                }
            }
        }
        (_, value) => {
            map.insert(key.to_string(), value);
        }
    }
}

fn slot_mut<'a>(mut node: &'a mut ConfigItem, path: &str) -> Option<&'a mut ConfigItem> {
    if path.is_empty() {
        return Some(node);
    }
    let mut parts = path.split('/').filter(|p| !p.is_empty()).peekable();
    while let Some(part) = parts.next() {
        if is_list_ref(part) {
            let list = match node {
                ConfigItem::List(list) => list,
                ConfigItem::Null => {
                    *node = ConfigItem::List(ConfigList::new());
                    node.as_list_mut()?
                }
                _ => return None,
            };
            let (index, will_insert) = list_index(list, part);
            if will_insert {
                list.insert(index, ConfigItem::Null);
            }
            if list.get(index).is_none() {
                list.set(index, ConfigItem::Null);
            }
            let child = list.get_mut(index)?;
            if let Some(next) = parts.peek()
                && child.is_null()
            {
                *child = container_for(next);
            }
            node = child;
        } else {
            let map = match node {
                ConfigItem::Map(map) => map,
                ConfigItem::Null => {
                    *node = ConfigItem::Map(ConfigMap::new());
                    node.as_map_mut()?
                }
                _ => return None,
            };
            if !map.has_key(part) {
                let next = parts.peek().copied().unwrap_or("");
                map.insert(part, container_for(next));
            }
            node = map.get_mut(part)?;
            if let Some(next) = parts.peek()
                && node.is_null()
            {
                *node = container_for(next);
            }
        }
    }
    Some(node)
}

fn append_value(target: &mut ConfigItem, value: &ConfigItem) -> bool {
    if let ConfigItem::List(list) = target
        && let ConfigItem::Value(_) = value
    {
        list.push(value.clone());
        return true;
    }
    match value {
        ConfigItem::Value(ConfigValue::String(extra)) => {
            if let ConfigItem::Value(ConfigValue::String(existing)) = target {
                existing.push_str(extra);
                return true;
            }
            false
        }
        ConfigItem::List(source) => {
            if !matches!(target, ConfigItem::List(_)) {
                let empty_map = matches!(target, ConfigItem::Map(map) if map.is_empty());
                if target.is_null() || empty_map {
                    *target = ConfigItem::List(ConfigList::new());
                } else {
                    return false;
                }
            }
            if let ConfigItem::List(list) = target {
                for item in source.iter() {
                    list.push(item.clone());
                }
                return true;
            }
            false
        }
        ConfigItem::Value(other) => {
            if let ConfigItem::Value(ConfigValue::String(existing)) = target {
                existing.push_str(&other.to_string_value());
                return true;
            }
            false
        }
        _ => false,
    }
}
