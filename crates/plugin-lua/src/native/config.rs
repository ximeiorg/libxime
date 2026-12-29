//! C++ `Config` / `ConfigValue` / `ConfigList` / `ConfigMap` / `ConfigItem`
//! 的 Rust 后端（W3.4）。
//!
//! 以 arena + 节点 id 模拟 C++ `shared_ptr<ConfigItem>`：
//! - 节点 0 表示空指针（Lua nil）；列表/映射成员保存节点 id，`get_*` 返回
//!   的对象与树中节点同源（经句柄写入回流到配置）；
//! - `ConfigData::TraverseWrite` 的 copy-on-write 语义：路径写入沿途浅克隆
//!   容器（旧句柄留在旧节点上），缺失节点按下一个路径键决定容器类型；
//! - 路径语法对齐 `ConfigData::SplitPath` / `ResolveListIndex`（`@n`、
//!   `@next` / `@before n` / `@after n` / `@last`）；
//! - 标量取值对齐 `ConfigValue::GetBool/GetInt/GetDouble`（`0x`、`std::stoi`、
//!   `std::stod` 前缀解析、溢出失败等）；`SetDouble` 对齐 `std::to_string`
//!   （`%.6f`）；
//! - YAML 保存按 C++ `EmitYaml` + yaml-cpp emitter 的格式（缩进 2、
//!   depth>=3 转 flow、Literal / DoubleQuoted 规则、无末尾换行）。

use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex, OnceLock};

use config::ConfigValue as CfgValue;
use config::{ConfigItem as CfgItem, ConfigList as CfgList, ConfigMap as CfgMap};
use luna_core::runtime::value::Value;
use luna_core::vm::{LuaError, Vm};

use crate::convert::*;

/// 单个配置节点。`ConfigItem` 基类的 kNull 在 Lua 侧就是 nil（节点 id 0）。
#[derive(Clone, Debug)]
pub(crate) enum Node {
    Value(String),
    List(Vec<u64>),
    Map(BTreeMap<String, u64>),
}

impl Node {
    fn shallow_clone(&self) -> Node {
        self.clone()
    }
}

pub(crate) struct ConfigEntry {
    pub root: u64,
    pub file_path: String,
    /// 上次导出给引擎时的 store generation。
    pub synced_generation: u64,
    pub schema_bound: bool,
}

pub(crate) struct ConfigStore {
    /// 下标即节点 id；0 保留为空指针。
    nodes: Vec<Option<Node>>,
    next_config: u64,
    configs: BTreeMap<u64, ConfigEntry>,
    generation: u64,
}

impl ConfigStore {
    fn new() -> Self {
        Self {
            nodes: vec![None],
            next_config: 1,
            configs: BTreeMap::new(),
            generation: 0,
        }
    }

    fn alloc(&mut self, node: Node) -> u64 {
        let id = self.nodes.len() as u64;
        self.nodes.push(Some(node));
        id
    }

    fn touch(&mut self) {
        self.generation = self.generation.wrapping_add(1);
    }

    fn node(&self, id: u64) -> Option<&Node> {
        self.nodes.get(id as usize).and_then(|node| node.as_ref())
    }

    fn kind_name(&self, id: u64) -> &'static str {
        match self.node(id) {
            None => "kNull",
            Some(Node::Value(_)) => "kScalar",
            Some(Node::List(_)) => "kList",
            Some(Node::Map(_)) => "kMap",
        }
    }

    fn new_config(&mut self, root: u64, file_path: String, schema_bound: bool) -> u64 {
        let id = self.next_config;
        self.next_config += 1;
        self.configs.insert(
            id,
            ConfigEntry {
                root,
                file_path,
                synced_generation: self.generation,
                schema_bound,
            },
        );
        id
    }
}

/// 每个 `LuaRuntime` 独立持有配置 arena：Lua 侧的配置/节点 id 只在所属
/// 运行时内有效，运行时销毁即整份释放，避免节点数组随会话数永久增长。
fn config_stores() -> &'static Mutex<HashMap<u64, Arc<Mutex<ConfigStore>>>> {
    static REGISTRY: OnceLock<Mutex<HashMap<u64, Arc<Mutex<ConfigStore>>>>> = OnceLock::new();
    REGISTRY.get_or_init(|| Mutex::new(HashMap::new()))
}

pub(crate) fn config_store(runtime_id: u64) -> Arc<Mutex<ConfigStore>> {
    if let Ok(mut guard) = config_stores().lock() {
        if let Some(store) = guard.get(&runtime_id) {
            return Arc::clone(store);
        }
        let store = Arc::new(Mutex::new(ConfigStore::new()));
        guard.insert(runtime_id, Arc::clone(&store));
        return store;
    }
    Arc::new(Mutex::new(ConfigStore::new()))
}

pub(crate) fn release_runtime(runtime_id: u64) {
    if let Ok(mut guard) = config_stores().lock() {
        guard.remove(&runtime_id);
    }
}

// ---------------------------------------------------------------------------
// 路径与遍历
// ---------------------------------------------------------------------------

/// `ConfigData::SplitPath`：去掉前导 `/` 后按 `/` 切分（保留空段）。
fn split_path(path: &str) -> Vec<&str> {
    path.trim_start_matches('/').split('/').collect()
}

/// `ConfigData::IsListItemReference`：`@` 且第二字节为字母数字。
fn is_list_ref(key: &str) -> bool {
    let bytes = key.as_bytes();
    bytes.len() > 1 && bytes[0] == b'@' && bytes[1].is_ascii_alphanumeric()
}

fn list_index_will_insert(items_len: usize, key: &str) -> (usize, bool) {
    if !is_list_ref(key) {
        return (0, false);
    }
    let bytes = key.as_bytes();
    let mut cursor = 1usize;
    let mut index = 0usize;
    let mut will_insert = false;
    let rest = &bytes[cursor..];
    if rest.starts_with(b"next") {
        cursor += 4;
        index = items_len;
    } else if rest.starts_with(b"before") {
        cursor += 6;
        will_insert = true;
    } else if rest.starts_with(b"after") {
        cursor += 5;
        index += 1;
        will_insert = true;
    }
    if cursor < bytes.len() && bytes[cursor] == b' ' {
        cursor += 1;
    }
    let tail = &key[cursor.min(key.len())..];
    if tail.starts_with("last") {
        index += items_len;
        index = index.saturating_sub(1);
    } else {
        let digits: String = tail.chars().take_while(char::is_ascii_digit).collect();
        index += digits.parse::<usize>().unwrap_or(0);
    }
    (index, will_insert)
}

/// `ConfigData::Traverse`（只读）。
fn traverse(store: &ConfigStore, root: u64, node_path: &str) -> u64 {
    if node_path.is_empty() || node_path == "/" {
        return root;
    }
    if root == 0 {
        return 0;
    }
    let mut current = root;
    for key in split_path(node_path) {
        let is_list = is_list_ref(key);
        match store.node(current) {
            Some(Node::List(items)) if is_list => {
                let (index, _) = list_index_will_insert(items.len(), key);
                current = items.get(index).copied().unwrap_or(0);
            }
            Some(Node::Map(map)) if !is_list => {
                current = map.get(key).copied().unwrap_or(0);
            }
            _ => return 0,
        }
        if current == 0 {
            return 0;
        }
    }
    current
}

fn container_for(next: &str) -> Node {
    if is_list_ref(next) {
        Node::List(Vec::new())
    } else {
        Node::Map(BTreeMap::new())
    }
}

/// `TraverseCopyOnWrite` + `SetItem`：写路径并克隆沿途容器。
///
/// 返回新的容器节点 id；类型冲突等失败返回 None（调用方保持旧树不变）。
fn write_container(
    store: &mut ConfigStore,
    current: u64,
    parts: &[&str],
    item: u64,
) -> Option<u64> {
    let first = *parts.first()?;
    let expect_list = is_list_ref(first);
    let cloned = match current {
        0 => container_for(first),
        id => match store.node(id) {
            Some(node)
                if (expect_list && matches!(node, Node::List(_)))
                    || (!expect_list && matches!(node, Node::Map(_))) =>
            {
                node.shallow_clone()
            }
            _ => return None,
        },
    };
    let container_id = store.alloc(cloned);
    let (index, child) = {
        let node = store.node(container_id)?;
        match node {
            Node::List(items) => {
                let (index, will_insert) = list_index_will_insert(items.len(), first);
                (index, (will_insert, items.get(index).copied().unwrap_or(0)))
            }
            Node::Map(map) => (0, (false, map.get(first).copied().unwrap_or(0))),
            _ => return None,
        }
    };
    let (will_insert, child) = child;
    // 列表的 `@before/@after` 先在克隆容器上插入占位。
    if will_insert
        && expect_list
        && let Some(Some(Node::List(items))) = store.nodes.get_mut(container_id as usize)
    {
        let position = index.min(items.len());
        items.insert(position, 0);
    }
    if parts.len() == 1 {
        match store.nodes.get_mut(container_id as usize) {
            Some(Some(Node::List(items))) => {
                if index >= items.len() {
                    items.resize(index + 1, 0);
                }
                items[index] = item;
                Some(container_id)
            }
            Some(Some(Node::Map(map))) => {
                map.insert(first.to_string(), item);
                Some(container_id)
            }
            _ => None,
        }
    } else {
        let new_child = write_container(store, child, &parts[1..], item)?;
        match store.nodes.get_mut(container_id as usize) {
            Some(Some(Node::List(items))) => {
                if index >= items.len() {
                    items.resize(index + 1, 0);
                }
                items[index] = new_child;
                Some(container_id)
            }
            Some(Some(Node::Map(map))) => {
                map.insert(first.to_string(), new_child);
                Some(container_id)
            }
            _ => None,
        }
    }
}

/// `ConfigData::TraverseWrite`：成功时替换根并递增 generation。
fn traverse_write(store: &mut ConfigStore, root: &mut u64, path: &str, item: u64) -> bool {
    if path.is_empty() || path == "/" {
        *root = item;
        store.touch();
        return true;
    }
    let parts = split_path(path);
    if parts.is_empty() {
        *root = item;
        store.touch();
        return true;
    }
    match write_container(store, *root, &parts, item) {
        Some(new_root) => {
            *root = new_root;
            store.touch();
            true
        }
        None => false,
    }
}

// ---------------------------------------------------------------------------
// 标量语义（ConfigValue）
// ---------------------------------------------------------------------------

fn scalar_text(store: &ConfigStore, id: u64) -> Option<String> {
    match store.node(id) {
        Some(Node::Value(text)) => Some(text.clone()),
        _ => None,
    }
}

/// `ConfigValue::GetBool`：只认大小写不敏感的 `true` / `false`。
fn scalar_bool(text: &str) -> Option<bool> {
    if text.is_empty() {
        return None;
    }
    if text.eq_ignore_ascii_case("true") {
        Some(true)
    } else if text.eq_ignore_ascii_case("false") {
        Some(false)
    } else {
        None
    }
}

/// `std::stoi`：跳过前导空白、可选符号、十进制前缀；越界或无数字失败。
fn cpp_stoi(text: &str) -> Option<i32> {
    let bytes = text.as_bytes();
    let mut pos = 0usize;
    while pos < bytes.len() && bytes[pos].is_ascii_whitespace() {
        pos += 1;
    }
    let mut negative = false;
    if pos < bytes.len() && (bytes[pos] == b'+' || bytes[pos] == b'-') {
        negative = bytes[pos] == b'-';
        pos += 1;
    }
    let start = pos;
    while pos < bytes.len() && bytes[pos].is_ascii_digit() {
        pos += 1;
    }
    if pos == start {
        return None;
    }
    let magnitude: i64 = text[start..pos].parse().ok()?;
    let value = if negative { -magnitude } else { magnitude };
    if value < i64::from(i32::MIN) || value > i64::from(i32::MAX) {
        return None;
    }
    Some(value as i32)
}

/// `ConfigValue::GetInt`：先按 `0x` 十六进制全串解析（`strtoul(..., 16)`），
/// 失败回退 `std::stoi`；十六进制结果按 C++ `static_cast<int>` 截断。
fn scalar_int(text: &str) -> Option<i32> {
    if text.is_empty() {
        return None;
    }
    if let Some(rest) = text.strip_prefix("0x")
        && !rest.is_empty()
        && rest.bytes().all(|b| b.is_ascii_hexdigit())
    {
        let parsed = u64::from_str_radix(rest, 16).unwrap_or(u64::MAX);
        return Some((parsed as u32) as i32);
    }
    cpp_stoi(text)
}

/// 去掉符号后的十六进制浮点扫描（`0x1.8p1` 等）。
fn parse_hex_float(bytes: &[u8], start: usize) -> Option<(f64, usize)> {
    let mut pos = start + 2;
    let mut mantissa = 0.0f64;
    let mut digits = 0usize;
    let mut fraction_digits = 0i32;
    while pos < bytes.len() {
        match (bytes[pos] as char).to_digit(16) {
            Some(digit) => {
                mantissa = mantissa * 16.0 + digit as f64;
                digits += 1;
                pos += 1;
            }
            None => break,
        }
    }
    if pos < bytes.len() && bytes[pos] == b'.' {
        pos += 1;
        let mut frac_any = false;
        while pos < bytes.len() {
            match (bytes[pos] as char).to_digit(16) {
                Some(digit) => {
                    mantissa = mantissa * 16.0 + digit as f64;
                    fraction_digits += 1;
                    digits += 1;
                    frac_any = true;
                    pos += 1;
                }
                None => break,
            }
        }
        if digits == 0 && !frac_any {
            return None;
        }
    }
    if digits == 0 {
        return None;
    }
    let mut exponent = 0i32;
    if pos < bytes.len() && (bytes[pos] == b'p' || bytes[pos] == b'P') {
        let mark = pos;
        pos += 1;
        let mut negative = false;
        if pos < bytes.len() && (bytes[pos] == b'+' || bytes[pos] == b'-') {
            negative = bytes[pos] == b'-';
            pos += 1;
        }
        let exp_start = pos;
        let mut value = 0i32;
        while pos < bytes.len() && bytes[pos].is_ascii_digit() {
            value = value
                .saturating_mul(10)
                .saturating_add(i32::from(bytes[pos] - b'0'));
            pos += 1;
        }
        if pos == exp_start {
            // `p` 后无指数：strtod 不消费 p。
            pos = mark;
            exponent = 0;
        } else {
            exponent = if negative { -value } else { value };
        }
    }
    let binary_exp = exponent - 4 * fraction_digits;
    let value = mantissa * 2.0f64.powi(binary_exp);
    Some((value, pos))
}

/// `std::stod`：前缀解析（空白、符号、十进制 / 十六进制浮点、inf/nan），
/// 溢出为无穷时 C++ 抛 out_of_range（返回失败）。
fn scalar_double(text: &str) -> Option<f64> {
    if text.is_empty() {
        return None;
    }
    let bytes = text.as_bytes();
    let mut pos = 0usize;
    while pos < bytes.len() && bytes[pos].is_ascii_whitespace() {
        pos += 1;
    }
    let sign_pos = pos;
    let mut negative = false;
    if pos < bytes.len() && (bytes[pos] == b'+' || bytes[pos] == b'-') {
        negative = bytes[pos] == b'-';
        pos += 1;
    }
    let rest = &text[pos..];
    let lower = rest.to_ascii_lowercase();
    if lower.starts_with("infinity") {
        return Some(if negative {
            f64::NEG_INFINITY
        } else {
            f64::INFINITY
        });
    }
    if lower.starts_with("inf") {
        return Some(if negative {
            f64::NEG_INFINITY
        } else {
            f64::INFINITY
        });
    }
    if lower.starts_with("nan") {
        let value = if negative { -f64::NAN } else { f64::NAN };
        return Some(value);
    }
    if (rest.starts_with("0x") || rest.starts_with("0X"))
        && let Some((mut value, _end)) = parse_hex_float(bytes, pos)
    {
        if negative {
            value = -value;
        }
        if value.is_infinite() {
            // 十六进制浮点溢出同样按 stod 失败处理。
            return None;
        }
        return Some(value);
        // 如 `0x` 这类不是合法十六进制浮点：回退十进制前缀（消费 `0`）。
    }
    // 十进制前缀扫描（切片含符号，保证 `-0` → `-0.0`）。
    let start = sign_pos;
    let mut digit_count = 0usize;
    while pos < bytes.len() && bytes[pos].is_ascii_digit() {
        pos += 1;
        digit_count += 1;
    }
    if pos < bytes.len() && bytes[pos] == b'.' {
        pos += 1;
        while pos < bytes.len() && bytes[pos].is_ascii_digit() {
            pos += 1;
            digit_count += 1;
        }
    }
    if digit_count == 0 {
        return None;
    }
    let mut end = pos;
    if pos < bytes.len() && (bytes[pos] == b'e' || bytes[pos] == b'E') {
        let mut exp_pos = pos + 1;
        if exp_pos < bytes.len() && (bytes[exp_pos] == b'+' || bytes[exp_pos] == b'-') {
            exp_pos += 1;
        }
        let exp_start = exp_pos;
        while exp_pos < bytes.len() && bytes[exp_pos].is_ascii_digit() {
            exp_pos += 1;
        }
        if exp_pos > exp_start {
            end = exp_pos;
        }
    }
    let slice = &text[start..end];
    let value: f64 = slice.parse().ok()?;
    if value.is_infinite() {
        // strtod 溢出设置 ERANGE → std::stod 抛 out_of_range。
        return None;
    }
    Some(value)
}

/// `std::to_string(double)`（printf `%f`，6 位小数）。
fn cpp_to_string_double(value: f64) -> String {
    if value.is_nan() {
        return "nan".to_string();
    }
    if value.is_infinite() {
        return if value.is_sign_negative() {
            "-inf".to_string()
        } else {
            "inf".to_string()
        };
    }
    format!("{:.6}", value)
}

fn make_value(value: &CfgValue) -> Node {
    Node::Value(value.to_string_value())
}

// ---------------------------------------------------------------------------
// 导入 / 导出 config::Config 与 YAML
// ---------------------------------------------------------------------------

fn import_item(store: &mut ConfigStore, item: &CfgItem) -> u64 {
    match item {
        CfgItem::Null => 0,
        CfgItem::Value(value) => {
            let node = make_value(value);
            store.alloc(node)
        }
        CfgItem::List(list) => {
            let items: Vec<u64> = list.iter().map(|item| import_item(store, item)).collect();
            store.alloc(Node::List(items))
        }
        CfgItem::Map(map) => {
            let mut out = BTreeMap::new();
            for (key, value) in map.iter() {
                out.insert(key.clone(), import_item(store, value));
            }
            store.alloc(Node::Map(out))
        }
    }
}

fn export_item(store: &ConfigStore, id: u64, depth: usize) -> CfgItem {
    if depth > 256 {
        return CfgItem::Null;
    }
    match store.node(id) {
        None => CfgItem::Null,
        Some(Node::Value(text)) => CfgItem::Value(CfgValue::String(text.clone())),
        Some(Node::List(items)) => {
            let list: Vec<CfgItem> = items
                .iter()
                .map(|&child| export_item(store, child, depth + 1))
                .collect();
            CfgItem::List(CfgList::from(list))
        }
        Some(Node::Map(map)) => {
            let mut out = CfgMap::new();
            for (key, &child) in map {
                out.insert(key.clone(), export_item(store, child, depth + 1));
            }
            CfgItem::Map(out)
        }
    }
}

pub(crate) fn export_config(store: &ConfigStore, id: u64) -> Option<config::Config> {
    let entry = store.configs.get(&id)?;
    let item = export_item(store, entry.root, 0);
    Some(config::Config::from_root_item(item))
}

/// 把引擎 `Config` 导入 arena 并登记（`schema_bound` 标记用于回写引擎）。
pub(crate) fn import_config(runtime_id: u64, config: &config::Config, schema_bound: bool) -> u64 {
    let handle = config_store(runtime_id);
    if let Ok(mut store) = handle.lock() {
        let root = import_item(&mut store, config.root());
        store.new_config(root, String::new(), schema_bound)
    } else {
        0
    }
}

/// 新建一个空配置（根为空指针），供 `Schema()` 加载失败时返回空 Config。
pub(crate) fn new_detached_config(runtime_id: u64) -> u64 {
    let handle = config_store(runtime_id);
    match handle.lock() {
        Ok(mut store) => store.new_config(0, String::new(), false),
        Err(_) => 0,
    }
}

/// 取出并清空给引擎的回写快照（自上次导出后有写入才返回 Some）。
pub(crate) fn take_schema_update(runtime_id: u64, id: u64) -> Option<config::Config> {
    let handle = config_store(runtime_id);
    let mut store = handle.lock().ok()?;
    let entry = store.configs.get(&id)?;
    if !entry.schema_bound || entry.synced_generation == store.generation {
        return None;
    }
    let exported = export_config(&store, id)?;
    let generation = store.generation;
    if let Some(entry) = store.configs.get_mut(&id) {
        entry.synced_generation = generation;
    }
    Some(exported)
}

/// 当前配置快照（测试/诊断用）。
pub(crate) fn snapshot_config(runtime_id: u64, id: u64) -> Option<config::Config> {
    let handle = config_store(runtime_id);
    let store = handle.lock().ok()?;
    export_config(&store, id)
}

// ---------------------------------------------------------------------------
// YAML 输出（对齐 C++ EmitYaml + yaml-cpp emitter）
// ---------------------------------------------------------------------------

fn scalar_needs_double_quotes(text: &str) -> bool {
    text.is_empty()
        || !text
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || ch == '_' || ch == '.')
}

fn quote_double(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for ch in text.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            other => out.push(other),
        }
    }
    out.push('"');
    out
}

/// 单行标量文本（不含换行时）；返回 (文本, 是否 literal)。
fn scalar_text_node(store: &ConfigStore, id: u64) -> Option<String> {
    match store.node(id) {
        Some(Node::Value(text)) => Some(text.clone()),
        _ => None,
    }
}

fn scalar_inline(store: &ConfigStore, id: u64) -> String {
    match store.node(id) {
        Some(Node::Value(text)) => {
            if scalar_needs_double_quotes(text) {
                quote_double(text)
            } else {
                text.clone()
            }
        }
        _ => "\"\"".to_string(),
    }
}

fn scalar_literal_lines(text: &str, indent: usize, out: &mut String) {
    let spaces = " ".repeat(indent);
    let mut parts = text.split('\n').peekable();
    while let Some(line) = parts.next() {
        if line.is_empty() {
            out.push('\n');
        } else {
            out.push_str(&spaces);
            out.push_str(line);
            out.push('\n');
        }
        let _ = &mut parts;
    }
}

fn is_scalar(store: &ConfigStore, id: u64) -> bool {
    matches!(store.node(id), Some(Node::Value(_)))
}

fn is_multiline_scalar(store: &ConfigStore, id: u64) -> bool {
    matches!(store.node(id), Some(Node::Value(text)) if text.contains('\n') || text.contains('\r'))
}

fn quoted_key(key: &str) -> String {
    if scalar_needs_double_quotes(key) {
        quote_double(key)
    } else {
        key.to_string()
    }
}

fn flow_map(store: &ConfigStore, map: &BTreeMap<String, u64>, depth: usize) -> String {
    let parts: Vec<String> = map
        .iter()
        .filter(|(_, child)| **child != 0)
        .map(|(key, &child)| {
            format!(
                "{}: {}",
                quoted_key(key),
                flow_node_fixed(store, child, depth + 1)
            )
        })
        .collect();
    format!("{{{}}}", parts.join(", "))
}

fn flow_node_fixed(store: &ConfigStore, id: u64, depth: usize) -> String {
    if depth > 256 {
        return "\"\"".to_string();
    }
    match store.node(id) {
        None => "\"\"".to_string(),
        Some(Node::Value(text)) => {
            if text.contains('\n') || text.contains('\r') || scalar_needs_double_quotes(text) {
                quote_double(text)
            } else {
                text.clone()
            }
        }
        Some(Node::List(items)) => {
            let parts: Vec<String> = items
                .iter()
                .map(|&child| flow_node_fixed(store, child, depth + 1))
                .collect();
            format!("[{}]", parts.join(", "))
        }
        Some(Node::Map(map)) => flow_map(store, map, depth),
    }
}

fn is_empty_container(store: &ConfigStore, id: u64) -> bool {
    match store.node(id) {
        Some(Node::List(items)) => items.is_empty(),
        Some(Node::Map(map)) => map.values().all(|&child| child == 0),
        _ => false,
    }
}

/// 块模式写出一个节点（其内容从当前行起始位置开始；用于根节点或
/// `key:\n` / `-\n` 之后的独立块）。`indent` 为当前块缩进。
fn emit_block_node(store: &ConfigStore, id: u64, depth: usize, indent: usize, out: &mut String) {
    match store.node(id) {
        None => {}
        Some(Node::Value(text)) => {
            if text.contains('\n') || text.contains('\r') {
                out.push_str("|\n");
                scalar_literal_lines(text, indent + 2, out);
            } else {
                out.push_str(&scalar_inline(store, id));
                out.push('\n');
            }
        }
        Some(Node::List(items)) => emit_block_list(store, items, depth, indent, out),
        Some(Node::Map(map)) => emit_block_map(store, map, depth, indent, out),
    }
}

fn emit_map_value(store: &ConfigStore, child: u64, depth: usize, indent: usize, out: &mut String) {
    if child == 0 {
        out.push_str(" \"\"\n");
        return;
    }
    let child_depth = depth + 1;
    if is_scalar(store, child) {
        if is_multiline_scalar(store, child) {
            out.push_str(" |\n");
            if let Some(text) = scalar_text_node(store, child) {
                scalar_literal_lines(&text, indent + 2, out);
            }
        } else {
            out.push(' ');
            out.push_str(&scalar_inline(store, child));
            out.push('\n');
        }
        return;
    }
    if child_depth >= 3 {
        out.push(' ');
        out.push_str(&flow_node_fixed(store, child, child_depth));
        out.push('\n');
        return;
    }
    if is_empty_container(store, child) {
        out.push('\n');
        out.push_str(&" ".repeat(indent + 2));
        out.push_str(if matches!(store.node(child), Some(Node::List(_))) {
            "[]"
        } else {
            "{}"
        });
        out.push('\n');
        return;
    }
    out.push('\n');
    emit_block_node(store, child, child_depth, indent + 2, out);
}

fn emit_block_map(
    store: &ConfigStore,
    map: &BTreeMap<String, u64>,
    depth: usize,
    indent: usize,
    out: &mut String,
) {
    let spaces = " ".repeat(indent);
    for (key, &child) in map {
        if child == 0 {
            continue;
        }
        out.push_str(&spaces);
        if key.contains('\n') || key.contains('\r') {
            out.push_str("| ");
            out.push_str(&quoted_key(key));
            out.push(':');
        } else {
            out.push_str(&quoted_key(key));
            out.push(':');
        }
        emit_map_value(store, child, depth, indent, out);
    }
}

/// `- ` 之后的 map 项：首个键与 `- ` 同行，其余键缩进到 `indent + 2`。
fn emit_sequence_map(
    store: &ConfigStore,
    map: &BTreeMap<String, u64>,
    depth: usize,
    indent: usize,
    out: &mut String,
) {
    let key_spaces = " ".repeat(indent + 2);
    let mut first = true;
    for (key, &child) in map {
        if child == 0 {
            continue;
        }
        if first {
            first = false;
        } else {
            out.push_str(&key_spaces);
        }
        out.push_str(&quoted_key(key));
        out.push(':');
        emit_map_value(store, child, depth, indent + 2, out);
    }
    if first {
        out.push_str("{}\n");
    }
}

fn emit_block_list(
    store: &ConfigStore,
    items: &[u64],
    depth: usize,
    indent: usize,
    out: &mut String,
) {
    let spaces = " ".repeat(indent);
    for &child in items {
        out.push_str(&spaces);
        out.push('-');
        if child == 0 {
            out.push_str(" \"\"\n");
            continue;
        }
        let child_depth = depth + 1;
        if is_scalar(store, child) {
            if is_multiline_scalar(store, child) {
                out.push_str(" |\n");
                if let Some(text) = scalar_text_node(store, child) {
                    scalar_literal_lines(&text, indent + 4, out);
                }
            } else {
                out.push(' ');
                out.push_str(&scalar_inline(store, child));
                out.push('\n');
            }
            continue;
        }
        if child_depth >= 3 {
            out.push(' ');
            out.push_str(&flow_node_fixed(store, child, child_depth));
            out.push('\n');
            continue;
        }
        match store.node(child) {
            Some(Node::Map(map)) => {
                out.push(' ');
                emit_sequence_map(store, map, child_depth, indent, out);
            }
            Some(Node::List(inner)) => {
                if inner.is_empty() {
                    out.push_str(" []\n");
                } else {
                    out.push('\n');
                    emit_block_list(store, inner, child_depth, indent + 2, out);
                }
            }
            _ => out.push_str(" \"\"\n"),
        }
    }
}

fn emit_yaml(store: &ConfigStore, id: u64) -> String {
    let mut out = String::new();
    if id == 0 {
        return out;
    }
    emit_block_node(store, id, 0, 0, &mut out);
    // yaml-cpp emitter 不在文档末尾追加换行（换行只出现在行间）。
    if out.ends_with('\n') {
        out.pop();
    }
    out
}

// ---------------------------------------------------------------------------
// 文件读写
// ---------------------------------------------------------------------------

fn yaml_effectively_empty(text: &str) -> bool {
    text.lines().all(|line| {
        let trimmed = line.trim();
        trimmed.is_empty() || trimmed.starts_with('#') || trimmed == "---" || trimmed == "..."
    })
}

fn load_config_from_file(store: &mut ConfigStore, id: u64, path: &str) -> bool {
    let Some(entry) = store.configs.get_mut(&id) else {
        return false;
    };
    entry.file_path = path.to_string();
    entry.root = 0;
    let Ok(text) = std::fs::read_to_string(path) else {
        return false;
    };
    let parsed = match config::Config::from_yaml_str(&text) {
        Ok(config) => Some(config),
        // yaml-cpp 对空文件 / 仅注释 / 仅文档标记的文件按空文档加载：成功且根为空。
        Err(_) if yaml_effectively_empty(&text) => {
            Some(config::Config::from_root_item(CfgItem::Null))
        }
        Err(_) => None,
    };
    let Some(config) = parsed else {
        return false;
    };
    let root = import_item(store, config.root());
    if let Some(entry) = store.configs.get_mut(&id) {
        entry.root = root;
    }
    true
}

fn save_config_to_file(store: &mut ConfigStore, id: u64, path: &str) -> bool {
    let Some(root) = store.configs.get_mut(&id).map(|entry| {
        entry.file_path = path.to_string();
        entry.root
    }) else {
        return false;
    };
    if path.is_empty() {
        return false;
    }
    let output = emit_yaml(store, root);
    std::fs::write(path, output).is_ok()
}

// ---------------------------------------------------------------------------
// Native 入口：所有 Config/ConfigItem/ConfigValue/ConfigList/ConfigMap
// 方法经 `__xime_config_call(method, id, arg2, arg3)` 分派。
// ---------------------------------------------------------------------------

fn arg_text(value: &Value) -> Option<String> {
    match value {
        Value::Str(text) => Some(String::from_utf8_lossy(text.as_bytes()).to_string()),
        Value::Int(number) => Some(number.to_string()),
        Value::Float(number) => Some(number.to_string()),
        Value::Bool(flag) => Some(flag.to_string()),
        _ => None,
    }
}

fn arg_i64(value: &Value) -> Option<i64> {
    match value {
        Value::Int(number) => Some(*number),
        Value::Float(number) => Some(*number as i64),
        _ => None,
    }
}

fn arg_f64(value: &Value) -> Option<f64> {
    match value {
        Value::Float(number) => Some(*number),
        Value::Int(number) => Some(*number as f64),
        _ => None,
    }
}

pub(crate) fn native_config_call(vm: &mut Vm, fs: u32, nargs: u32) -> Result<u32, LuaError> {
    let method = lua_bytes(&vm.nat_arg(fs, nargs, 0)).unwrap_or_default();
    let id = match vm.nat_arg(fs, nargs, 1) {
        Value::Int(value) if value > 0 => value as u64,
        _ => 0,
    };
    let a2 = vm.nat_arg(fs, nargs, 2);
    let a3 = vm.nat_arg(fs, nargs, 3);
    let store = config_store(vm.host_id());
    let result: Value = match method.as_str() {
        // ---- 构造 ----
        "config_new" => {
            let path = arg_text(&a2);
            let mut store = match store.lock() {
                Ok(store) => store,
                Err(_) => return Ok(vm.nat_return(fs, &[Value::Int(0)])),
            };
            let id = store.new_config(0, String::new(), false);
            if let Some(path) = path {
                let _ = load_config_from_file(&mut store, id, &path);
            }
            Value::Int(id as i64)
        }
        "value_new" => {
            let text = arg_text(&a2).unwrap_or_default();
            match store.lock() {
                Ok(mut store) => Value::Int(store.alloc(Node::Value(text)) as i64),
                Err(_) => Value::Int(0),
            }
        }
        "list_new" => match store.lock() {
            Ok(mut store) => Value::Int(store.alloc(Node::List(Vec::new())) as i64),
            Err(_) => Value::Int(0),
        },
        "map_new" => match store.lock() {
            Ok(mut store) => Value::Int(store.alloc(Node::Map(BTreeMap::new())) as i64),
            Err(_) => Value::Int(0),
        },
        // ---- Config 文件 ----
        "load_from_file" => {
            let path = arg_text(&a2).unwrap_or_default();
            match store.lock() {
                Ok(mut store) => Value::Bool(load_config_from_file(&mut store, id, &path)),
                Err(_) => Value::Bool(false),
            }
        }
        "save_to_file" => {
            let path = arg_text(&a2).unwrap_or_default();
            match store.lock() {
                Ok(mut store) => Value::Bool(save_config_to_file(&mut store, id, &path)),
                Err(_) => Value::Bool(false),
            }
        }
        // ---- Config 类型判断（C++ `!p || p->type() == type`：缺失也是 true）----
        "is_null" | "is_value" | "is_list" | "is_map" => {
            let path = arg_text(&a2).unwrap_or_default();
            let desired = match method.as_str() {
                "is_null" => "kNull",
                "is_value" => "kScalar",
                "is_list" => "kList",
                _ => "kMap",
            };
            let result = match store.lock() {
                Ok(store) => match store.configs.get(&id) {
                    Some(entry) => {
                        let node = traverse(&store, entry.root, &path);
                        node == 0 || store.kind_name(node) == desired
                    }
                    None => false,
                },
                Err(_) => false,
            };
            Value::Bool(result)
        }
        // ---- Config 读取 ----
        "get_string" => {
            let path = arg_text(&a2).unwrap_or_default();
            let text = store.lock().ok().and_then(|store| {
                let entry = store.configs.get(&id)?;
                let node = traverse(&store, entry.root, &path);
                scalar_text(&store, node)
            });
            match text {
                Some(text) => Value::Str(vm.heap.intern(text.as_bytes())),
                None => Value::Nil,
            }
        }
        "get_bool" => {
            let path = arg_text(&a2).unwrap_or_default();
            let value = store.lock().ok().and_then(|store| {
                let entry = store.configs.get(&id)?;
                let node = traverse(&store, entry.root, &path);
                scalar_text(&store, node).and_then(|text| scalar_bool(&text))
            });
            value.map_or(Value::Nil, Value::Bool)
        }
        "get_int" => {
            let path = arg_text(&a2).unwrap_or_default();
            let value = store.lock().ok().and_then(|store| {
                let entry = store.configs.get(&id)?;
                let node = traverse(&store, entry.root, &path);
                scalar_text(&store, node).and_then(|text| scalar_int(&text))
            });
            value.map_or(Value::Nil, |value| Value::Int(i64::from(value)))
        }
        "get_double" => {
            let path = arg_text(&a2).unwrap_or_default();
            let value = store.lock().ok().and_then(|store| {
                let entry = store.configs.get(&id)?;
                let node = traverse(&store, entry.root, &path);
                scalar_text(&store, node).and_then(|text| scalar_double(&text))
            });
            value.map_or(Value::Nil, Value::Float)
        }
        "get_item" | "get_value" | "get_list" | "get_map" => {
            let path = arg_text(&a2).unwrap_or_default();
            let node = store.lock().ok().and_then(|store| {
                let entry = store.configs.get(&id)?;
                let node = traverse(&store, entry.root, &path);
                if node == 0 {
                    return None;
                }
                let wanted = match method.as_str() {
                    "get_item" => None,
                    "get_value" => Some("kScalar"),
                    "get_list" => Some("kList"),
                    _ => Some("kMap"),
                };
                match wanted {
                    Some(kind) if store.kind_name(node) != kind => None,
                    _ => Some(node),
                }
            });
            node.map_or(Value::Nil, |node| Value::Int(node as i64))
        }
        "get_list_size" => {
            let path = arg_text(&a2).unwrap_or_default();
            let size = store.lock().ok().map_or(0, |store| {
                let Some(entry) = store.configs.get(&id) else {
                    return 0;
                };
                let node = traverse(&store, entry.root, &path);
                match store.node(node) {
                    Some(Node::List(items)) => items.len(),
                    _ => 0,
                }
            });
            Value::Int(size as i64)
        }
        // ---- Config 写入 ----
        "set_string" | "set_bool" | "set_int" | "set_double" => {
            let path = arg_text(&a2).unwrap_or_default();
            let node = match method.as_str() {
                "set_string" => Node::Value(arg_text(&a3).unwrap_or_default()),
                "set_bool" => {
                    let flag = matches!(a3, Value::Bool(true));
                    Node::Value(if flag { "true" } else { "false" }.to_string())
                }
                "set_int" => {
                    let value = arg_i64(&a3).unwrap_or(0) as i32;
                    Node::Value(value.to_string())
                }
                _ => {
                    let value = arg_f64(&a3).unwrap_or(0.0);
                    Node::Value(cpp_to_string_double(value))
                }
            };
            let ok = match store.lock() {
                Ok(mut store) => {
                    let item = store.alloc(node);
                    match store.configs.get(&id).map(|entry| entry.root) {
                        Some(root) => {
                            let mut new_root = root;
                            let ok = traverse_write(&mut store, &mut new_root, &path, item);
                            if ok && let Some(entry) = store.configs.get_mut(&id) {
                                entry.root = new_root;
                            }
                            ok
                        }
                        None => false,
                    }
                }
                Err(_) => false,
            };
            Value::Bool(ok)
        }
        "set_item" => {
            let path = arg_text(&a2).unwrap_or_default();
            let child = arg_i64(&a3).unwrap_or(0);
            let ok = if child > 0 {
                match store.lock() {
                    Ok(mut store) => match store.configs.get(&id).map(|entry| entry.root) {
                        Some(root) => {
                            let mut new_root = root;
                            let ok = traverse_write(&mut store, &mut new_root, &path, child as u64);
                            if ok && let Some(entry) = store.configs.get_mut(&id) {
                                entry.root = new_root;
                            }
                            ok
                        }
                        None => false,
                    },
                    Err(_) => false,
                }
            } else {
                false
            };
            Value::Bool(ok)
        }
        // ---- 节点通用 ----
        "node_type" => {
            let name = match store.lock() {
                Ok(store) => store.kind_name(id),
                Err(_) => "kNull",
            };
            Value::Str(vm.heap.intern(name.as_bytes()))
        }
        "node_empty" => {
            let empty = store.lock().ok().is_some_and(|store| match store.node(id) {
                None => true,
                Some(Node::Value(text)) => text.is_empty(),
                Some(Node::List(items)) => items.is_empty(),
                Some(Node::Map(map)) => map.values().all(|&child| child == 0),
            });
            Value::Bool(empty)
        }
        "node_as" => {
            let wanted = match arg_text(&a2).as_deref() {
                Some("value") => "kScalar",
                Some("list") => "kList",
                Some("map") => "kMap",
                _ => "",
            };
            let ok = store
                .lock()
                .ok()
                .is_some_and(|store| store.kind_name(id) == wanted);
            if ok {
                Value::Int(id as i64)
            } else {
                Value::Nil
            }
        }
        // ---- ConfigValue ----
        "value_get_string" => {
            let text = store
                .lock()
                .ok()
                .and_then(|store| scalar_text(&store, id))
                .unwrap_or_default();
            Value::Str(vm.heap.intern(text.as_bytes()))
        }
        "value_get_bool" => {
            let value = store
                .lock()
                .ok()
                .and_then(|store| scalar_text(&store, id))
                .and_then(|text| scalar_bool(&text));
            value.map_or(Value::Nil, Value::Bool)
        }
        "value_get_int" => {
            let value = store
                .lock()
                .ok()
                .and_then(|store| scalar_text(&store, id))
                .and_then(|text| scalar_int(&text));
            value.map_or(Value::Nil, |value| Value::Int(i64::from(value)))
        }
        "value_get_double" => {
            let value = store
                .lock()
                .ok()
                .and_then(|store| scalar_text(&store, id))
                .and_then(|text| scalar_double(&text));
            value.map_or(Value::Nil, Value::Float)
        }
        "value_set_string" | "value_set_bool" | "value_set_int" | "value_set_double" => {
            let text = match method.as_str() {
                "value_set_string" => arg_text(&a2).unwrap_or_default(),
                "value_set_bool" => {
                    if matches!(a2, Value::Bool(true)) {
                        "true".to_string()
                    } else {
                        "false".to_string()
                    }
                }
                "value_set_int" => (arg_i64(&a2).unwrap_or(0) as i32).to_string(),
                _ => cpp_to_string_double(arg_f64(&a2).unwrap_or(0.0)),
            };
            let ok = match store.lock() {
                Ok(mut store) => {
                    let mutated = match store.nodes.get_mut(id as usize) {
                        Some(Some(Node::Value(slot))) => {
                            *slot = text;
                            true
                        }
                        _ => false,
                    };
                    if mutated {
                        store.touch();
                    }
                    mutated
                }
                Err(_) => false,
            };
            Value::Bool(ok)
        }
        // ---- ConfigList ----
        "list_size" => {
            let size = store.lock().ok().map_or(0, |store| match store.node(id) {
                Some(Node::List(items)) => items.len(),
                _ => 0,
            });
            Value::Int(size as i64)
        }
        "list_get_at" | "list_get_value_at" => {
            let index = arg_i64(&a2).unwrap_or(-1);
            let node = if index < 0 {
                0
            } else {
                store.lock().ok().map_or(0, |store| {
                    let item = match store.node(id) {
                        Some(Node::List(items)) => items.get(index as usize).copied().unwrap_or(0),
                        _ => 0,
                    };
                    if method == "list_get_value_at" && store.kind_name(item) != "kScalar" {
                        0
                    } else {
                        item
                    }
                })
            };
            if node == 0 {
                Value::Nil
            } else {
                Value::Int(node as i64)
            }
        }
        "list_set_at" => {
            let index = arg_i64(&a2).unwrap_or(-1);
            let child = arg_i64(&a3).unwrap_or(0);
            let ok = if index < 0 || child <= 0 {
                false
            } else {
                match store.lock() {
                    Ok(mut store) => {
                        let mutated = match store.nodes.get_mut(id as usize) {
                            Some(Some(Node::List(items))) => {
                                let index = index as usize;
                                if index > 1_000_000 {
                                    false
                                } else {
                                    if index >= items.len() {
                                        items.resize(index + 1, 0);
                                    }
                                    items[index] = child as u64;
                                    true
                                }
                            }
                            _ => false,
                        };
                        if mutated {
                            store.touch();
                        }
                        mutated
                    }
                    Err(_) => false,
                }
            };
            Value::Bool(ok)
        }
        "list_insert" => {
            let index = arg_i64(&a2).unwrap_or(-1);
            let child = arg_i64(&a3).unwrap_or(0);
            let ok = if index < 0 || child <= 0 {
                false
            } else {
                match store.lock() {
                    Ok(mut store) => {
                        let mutated = match store.nodes.get_mut(id as usize) {
                            Some(Some(Node::List(items))) => {
                                let index = index as usize;
                                if index > 1_000_000 {
                                    false
                                } else {
                                    if index > items.len() {
                                        items.resize(index, 0);
                                    }
                                    items.insert(index, child as u64);
                                    true
                                }
                            }
                            _ => false,
                        };
                        if mutated {
                            store.touch();
                        }
                        mutated
                    }
                    Err(_) => false,
                }
            };
            Value::Bool(ok)
        }
        "list_append" => {
            let child = arg_i64(&a2).unwrap_or(0);
            let ok = if child <= 0 {
                false
            } else {
                match store.lock() {
                    Ok(mut store) => {
                        let mutated = match store.nodes.get_mut(id as usize) {
                            Some(Some(Node::List(items))) => {
                                items.push(child as u64);
                                true
                            }
                            _ => false,
                        };
                        if mutated {
                            store.touch();
                        }
                        mutated
                    }
                    Err(_) => false,
                }
            };
            Value::Bool(ok)
        }
        "list_clear" => {
            let ok = match store.lock() {
                Ok(mut store) => {
                    let mutated = match store.nodes.get_mut(id as usize) {
                        Some(Some(Node::List(items))) => {
                            items.clear();
                            true
                        }
                        _ => false,
                    };
                    if mutated {
                        store.touch();
                    }
                    mutated
                }
                Err(_) => false,
            };
            Value::Bool(ok)
        }
        "list_resize" => {
            let size = arg_i64(&a2).unwrap_or(-1);
            let ok = if !(0..=1_000_000).contains(&size) {
                false
            } else {
                match store.lock() {
                    Ok(mut store) => {
                        let mutated = match store.nodes.get_mut(id as usize) {
                            Some(Some(Node::List(items))) => {
                                items.resize(size as usize, 0);
                                true
                            }
                            _ => false,
                        };
                        if mutated {
                            store.touch();
                        }
                        mutated
                    }
                    Err(_) => false,
                }
            };
            Value::Bool(ok)
        }
        // ---- ConfigMap ----
        "map_size" => {
            let size = store.lock().ok().map_or(0, |store| match store.node(id) {
                Some(Node::Map(map)) => map.len(),
                _ => 0,
            });
            Value::Int(size as i64)
        }
        "map_empty" => {
            let empty = store.lock().ok().is_some_and(|store| match store.node(id) {
                Some(Node::Map(map)) => map.values().all(|&child| child == 0),
                _ => true,
            });
            Value::Bool(empty)
        }
        "map_set" => {
            let key = arg_text(&a2).unwrap_or_default();
            let child = arg_i64(&a3).unwrap_or(0);
            let ok = if child <= 0 {
                false
            } else {
                match store.lock() {
                    Ok(mut store) => {
                        let mutated = match store.nodes.get_mut(id as usize) {
                            Some(Some(Node::Map(map))) => {
                                map.insert(key, child as u64);
                                true
                            }
                            _ => false,
                        };
                        if mutated {
                            store.touch();
                        }
                        mutated
                    }
                    Err(_) => false,
                }
            };
            Value::Bool(ok)
        }
        "map_get" | "map_get_value" => {
            let key = arg_text(&a2).unwrap_or_default();
            let node = store.lock().ok().map_or(0, |store| {
                let item = match store.node(id) {
                    Some(Node::Map(map)) => map.get(&key).copied().unwrap_or(0),
                    _ => 0,
                };
                if method == "map_get_value" && store.kind_name(item) != "kScalar" {
                    0
                } else {
                    item
                }
            });
            if node == 0 {
                Value::Nil
            } else {
                Value::Int(node as i64)
            }
        }
        "map_has_key" => {
            let key = arg_text(&a2).unwrap_or_default();
            let has = store.lock().ok().is_some_and(|store| match store.node(id) {
                Some(Node::Map(map)) => map.get(&key).is_some_and(|&child| child != 0),
                _ => false,
            });
            Value::Bool(has)
        }
        "map_clear" => {
            let ok = match store.lock() {
                Ok(mut store) => {
                    let mutated = match store.nodes.get_mut(id as usize) {
                        Some(Some(Node::Map(map))) => {
                            map.clear();
                            true
                        }
                        _ => false,
                    };
                    if mutated {
                        store.touch();
                    }
                    mutated
                }
                Err(_) => false,
            };
            Value::Bool(ok)
        }
        "map_keys" => {
            let keys: Vec<String> =
                store
                    .lock()
                    .ok()
                    .map_or_else(Vec::new, |store| match store.node(id) {
                        Some(Node::Map(map)) => map.keys().cloned().collect(),
                        _ => Vec::new(),
                    });
            let mut builder = vm.new_table();
            for (index, key) in keys.iter().enumerate() {
                builder = builder.try_with(index as i64 + 1, key.as_str())?;
            }
            Value::Table(builder.build())
        }
        _ => Value::Nil,
    };
    Ok(vm.nat_return(fs, &[result]))
}

#[cfg(test)]
pub(crate) fn runtime_store_count() -> usize {
    config_stores().lock().map(|guard| guard.len()).unwrap_or(0)
}
