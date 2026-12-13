use luna_core::runtime::value::Value;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct LuaCandidate {
    pub text: String,
    pub comment: String,
    pub kind: String,
    pub start: i64,
    pub end: i64,
    pub quality: f64,
}

impl LuaCandidate {
    pub fn new(text: impl Into<String>) -> Self {
        let text = text.into();
        let end = text.chars().count() as i64;
        Self {
            text,
            kind: "Simple".to_string(),
            end,
            ..Self::default()
        }
    }
}

pub(crate) fn lua_bytes(value: &Value) -> Option<String> {
    match value {
        Value::Str(text) => Some(String::from_utf8_lossy(text.as_bytes()).to_string()),
        _ => None,
    }
}

pub(crate) fn lua_literal(item: &config::ConfigItem) -> String {
    match item {
        config::ConfigItem::Null => "nil".to_string(),
        config::ConfigItem::Value(value) => match value {
            config::ConfigValue::Bool(value) => value.to_string(),
            config::ConfigValue::Int(value) => value.to_string(),
            config::ConfigValue::Double(value) => value.to_string(),
            config::ConfigValue::String(value) => format!("{:?}", value),
        },
        config::ConfigItem::List(list) => format!(
            "{{{}}}",
            list.iter().map(lua_literal).collect::<Vec<_>>().join(",")
        ),
        config::ConfigItem::Map(map) => format!(
            "{{{}}}",
            map.iter()
                .map(|(key, value)| format!("[{:?}]={}", key, lua_literal(value)))
                .collect::<Vec<_>>()
                .join(",")
        ),
    }
}

pub(crate) fn config_item_to_lua(item: &config::ConfigItem) -> String {
    use config::{ConfigItem, ConfigValue};
    match item {
        ConfigItem::Null => "nil".to_string(),
        ConfigItem::Value(ConfigValue::Bool(value)) => value.to_string(),
        ConfigItem::Value(ConfigValue::Int(value)) => value.to_string(),
        ConfigItem::Value(ConfigValue::Double(value)) => value.to_string(),
        ConfigItem::Value(ConfigValue::String(value)) => lua_string(value),
        ConfigItem::List(list) => {
            let items = list.iter().map(config_item_to_lua).collect::<Vec<_>>();
            format!("{{{}}}", items.join(","))
        }
        ConfigItem::Map(map) => {
            let items = map
                .iter()
                .map(|(key, item)| format!("[{}]={}", lua_string(key), config_item_to_lua(item)))
                .collect::<Vec<_>>();
            format!("{{{}}}", items.join(","))
        }
    }
}

pub(crate) fn value_text(value: &Value) -> Option<String> {
    match value {
        Value::Str(text) => Some(String::from_utf8_lossy(text.as_bytes()).to_string()),
        Value::Int(number) => Some(number.to_string()),
        Value::Float(number) => Some(number.to_string()),
        Value::Bool(flag) => Some(flag.to_string()),
        _ => None,
    }
}

pub(crate) fn lua_string(text: &str) -> String {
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

/// 把一批候选拼成 Lua 表字面量。
pub(crate) fn candidates_to_lua(input: &[LuaCandidate]) -> String {
    input
        .iter()
        .map(|candidate| {
            format!(
                "{{text={},comment={},type={},start={},_end={},quality={}}}",
                lua_string(&candidate.text),
                lua_string(&candidate.comment),
                lua_string(&candidate.kind),
                candidate.start,
                candidate.end,
                candidate.quality
            )
        })
        .collect::<Vec<_>>()
        .join(",")
}

pub(crate) fn decode_candidates(encoded: &str) -> Vec<LuaCandidate> {
    let mut result = Vec::new();
    for record in encoded.split(';') {
        if record.is_empty() {
            continue;
        }
        let mut rest = record;
        let read = |rest: &mut &str| -> Option<String> {
            let (length, tail) = rest.split_once(':')?;
            let length: usize = length.parse().ok()?;
            if tail.len() < length {
                return None;
            }
            let (value, tail) = tail.split_at(length);
            *rest = tail;
            Some(value.to_string())
        };
        let Some(text) = read(&mut rest) else {
            continue;
        };
        let Some(comment) = read(&mut rest) else {
            continue;
        };
        let Some(kind) = read(&mut rest) else {
            continue;
        };
        let Some(numbers) = rest.strip_prefix(':') else {
            continue;
        };
        let parts: Vec<&str> = numbers.split(':').collect();
        if parts.len() != 3 {
            continue;
        }
        let start = parts[0].parse().unwrap_or(0);
        let end = parts[1].parse().unwrap_or(0);
        let quality = parts[2].parse().unwrap_or(0.0);
        result.push(LuaCandidate {
            text,
            comment,
            kind,
            start,
            end,
            quality,
        });
    }
    result
}
