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

pub(crate) fn decode_candidates(encoded: &str) -> Vec<LuaCandidate> {
    let bytes = encoded.as_bytes();
    let mut result = Vec::new();
    let mut pos = 0usize;
    let read_value = |pos: &mut usize| -> Option<String> {
        if *pos >= bytes.len() || bytes[*pos] == b';' {
            return None;
        }
        let colon = bytes[*pos..].iter().position(|b| *b == b':')? + *pos;
        let length: usize = encoded.get(*pos..colon)?.parse().ok()?;
        let start = colon + 1;
        let end = start.checked_add(length)?;
        if end > bytes.len() {
            return None;
        }
        let value = String::from_utf8_lossy(&bytes[start..end]).to_string();
        *pos = end;
        Some(value)
    };
    let read_number = |pos: &mut usize, delimiter: u8| -> Option<String> {
        let rest = &bytes[*pos..];
        let offset = rest.iter().position(|b| *b == delimiter)?;
        let value = std::str::from_utf8(&rest[..offset]).ok()?.to_string();
        *pos += offset + 1;
        Some(value)
    };
    while pos < bytes.len() {
        if bytes[pos] == b';' {
            pos += 1;
            continue;
        }
        let Some(text) = read_value(&mut pos) else {
            break;
        };
        let Some(comment) = read_value(&mut pos) else {
            break;
        };
        let Some(kind) = read_value(&mut pos) else {
            break;
        };
        // 数值段前有一个 ':'（kind 与 start 之间的分隔由格式固定为 `:`）。
        if pos < bytes.len() && bytes[pos] == b':' {
            pos += 1;
        } else {
            break;
        }
        let Some(start) = read_number(&mut pos, b':') else {
            break;
        };
        let Some(end) = read_number(&mut pos, b':') else {
            break;
        };
        let Some(quality) = read_number(&mut pos, b';') else {
            break;
        };
        result.push(LuaCandidate {
            text,
            comment,
            kind,
            start: start.parse().unwrap_or(0),
            end: end.parse().unwrap_or(0),
            quality: quality.parse().unwrap_or(0.0),
        });
    }
    result
}

// ---------------------------------------------------------------------------
// W3.3：Rust 候选 → Lua 影子对象的 wire 编码。
//
// 每个候选是一串自定界的 token（`<byte_len>:<bytes>`），顺序：
//   class, type, start, end, quality, preedit[, 按 class 展开]
// 与 prelude.lua 的 `__xime_decode_candidate_at` 严格对应。
// ---------------------------------------------------------------------------

use engine::candidate::{
    Candidate, CandidatePtr, PhraseCandidate, PhraseEntry, SentenceCandidate, ShadowCandidate,
    UniquifiedCandidate,
};

fn push_token(out: &mut String, value: &str) {
    out.push_str(&value.len().to_string());
    out.push(':');
    out.push_str(value);
}

fn push_i64(out: &mut String, value: i64) {
    push_token(out, &value.to_string());
}

fn push_usize(out: &mut String, value: usize) {
    push_token(out, &value.to_string());
}

pub(crate) fn format_f64(value: f64) -> String {
    let mut text = format!("{}", value);
    if value.is_finite() && !text.contains(['.', 'e', 'E']) {
        text.push_str(".0");
    }
    text
}

fn push_f64(out: &mut String, value: f64) {
    push_token(out, &format_f64(value));
}

fn csv_i32(values: &[i32]) -> String {
    values
        .iter()
        .map(|value| value.to_string())
        .collect::<Vec<_>>()
        .join(",")
}

fn csv_usize(values: &[usize]) -> String {
    values
        .iter()
        .map(|value| value.to_string())
        .collect::<Vec<_>>()
        .join(",")
}

fn push_entry_tokens(out: &mut String, entry: &PhraseEntry) {
    push_token(out, &entry.text);
    push_token(out, &entry.comment);
    push_token(out, &entry.preedit);
    push_f64(out, entry.weight);
    push_i64(out, i64::from(entry.commit_count));
    push_token(out, &entry.custom_code);
    push_usize(out, entry.remaining_code_length);
    push_token(out, &csv_i32(&entry.code));
}

fn push_spans_tokens(out: &mut String, spans: &engine::spans::Spans) {
    let vertices = spans
        .vertices()
        .iter()
        .map(|vertex| vertex.to_string())
        .collect::<Vec<_>>()
        .join(",");
    push_token(out, &vertices);
}

fn push_candidate_prefix(out: &mut String, class: &str, candidate: &dyn Candidate) {
    push_token(out, class);
    push_token(out, candidate.candidate_type());
    push_usize(out, candidate.start());
    push_usize(out, candidate.end());
    push_f64(out, candidate.quality());
    push_token(out, &candidate.preedit());
}

fn encode_candidate_into(out: &mut String, candidate: &CandidatePtr) {
    let any = candidate.as_any();
    if let Some(sentence) = any.downcast_ref::<SentenceCandidate>() {
        push_candidate_prefix(out, "Sentence", candidate.as_ref());
        push_entry_tokens(out, sentence.entry());
        push_spans_tokens(out, &sentence.spans());
        push_token(out, &csv_usize(sentence.word_lengths()));
        push_usize(out, sentence.components().len());
        for component in sentence.components() {
            push_entry_tokens(out, component);
        }
        return;
    }
    if let Some(phrase) = any.downcast_ref::<PhraseCandidate>() {
        push_candidate_prefix(out, "Phrase", candidate.as_ref());
        push_entry_tokens(out, phrase.entry());
        push_spans_tokens(out, &PhraseCandidate::spans(phrase));
        return;
    }
    if let Some(shadow) = any.downcast_ref::<ShadowCandidate>() {
        push_candidate_prefix(out, "Shadow", candidate.as_ref());
        push_token(out, shadow.own_text());
        push_token(out, shadow.own_comment());
        push_token(out, if shadow.inherits_comment() { "1" } else { "0" });
        encode_candidate_into(out, shadow.item());
        return;
    }
    if let Some(unique) = any.downcast_ref::<UniquifiedCandidate>() {
        push_candidate_prefix(out, "Uniquified", candidate.as_ref());
        push_token(out, unique.own_text());
        push_token(out, unique.own_comment());
        push_usize(out, unique.items().len());
        for item in unique.items() {
            encode_candidate_into(out, item);
        }
        return;
    }
    push_candidate_prefix(out, "Simple", candidate.as_ref());
    push_token(out, candidate.text());
    push_token(out, &candidate.comment());
}

/// 把引擎候选编码成传给 Lua 的 wire 串（完整保留 Phrase/Sentence 字段）。
pub(crate) fn encode_candidate_blob(candidate: &CandidatePtr) -> String {
    let mut out = String::new();
    encode_candidate_into(&mut out, candidate);
    out
}

/// 兼容路径：`LuaCandidate`（测试/旧接口的扁平候选）→ Simple wire 串。
pub(crate) fn encode_lua_candidate_blob(item: &LuaCandidate) -> String {
    let mut out = String::new();
    push_token(&mut out, "Simple");
    push_token(
        &mut out,
        if item.kind.is_empty() {
            "Simple"
        } else {
            &item.kind
        },
    );
    push_i64(&mut out, item.start);
    push_i64(&mut out, item.end);
    push_f64(&mut out, item.quality);
    push_token(&mut out, "");
    push_token(&mut out, &item.text);
    push_token(&mut out, &item.comment);
    out
}
