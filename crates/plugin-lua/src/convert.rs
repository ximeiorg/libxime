use std::sync::Arc;

use engine::candidate::{
    Candidate, CandidatePtr, PhraseCandidate, PhraseEntry, SentenceCandidate, ShadowCandidate,
    SimpleCandidate, UniquifiedCandidate,
};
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

// ---------------------------------------------------------------------------
// W3.3：Rust 候选 → Lua 影子对象的 wire 编码。
//
// 每个候选是一串自定界的 token（`<byte_len>:<bytes>`），顺序：
//   class, type, start, end, quality, preedit[, 按 class 展开]
// 与 prelude.lua 的 `__xime_decode_candidate_at` 严格对应。
// ---------------------------------------------------------------------------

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
    push_f64(out, entry.quality_len);
    push_i64(out, i64::from(entry.commit_count));
    push_token(out, &entry.custom_code);
    push_usize(out, entry.remaining_code_length);
    push_usize(out, entry.matching_code_size);
    push_token(out, &csv_i32(&entry.code));
}

fn push_optional_code(out: &mut String, code: Option<&str>) {
    push_token(out, if code.is_some() { "1" } else { "0" });
    push_token(out, code.unwrap_or(""));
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
        push_optional_code(out, candidate.code());
        return;
    }
    if let Some(phrase) = any.downcast_ref::<PhraseCandidate>() {
        push_candidate_prefix(out, "Phrase", candidate.as_ref());
        push_entry_tokens(out, phrase.entry());
        push_spans_tokens(out, &PhraseCandidate::spans(phrase));
        push_optional_code(out, candidate.code());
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
    push_optional_code(out, candidate.code());
}

/// 把引擎候选编码成传给 Lua 的 wire 串（完整保留 Phrase/Sentence 字段）。
pub(crate) fn encode_candidate_blob(candidate: &CandidatePtr) -> String {
    let mut out = String::new();
    encode_candidate_into(&mut out, candidate);
    out
}

/// 词条 wire 串（CommitEntry elements 等）。
pub(crate) fn encode_entry_blob(entry: &PhraseEntry) -> String {
    let mut out = String::new();
    push_entry_tokens(&mut out, entry);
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
    push_optional_code(&mut out, None);
    out
}

// ---------------------------------------------------------------------------
// Lua → Rust wire 解码：与 prelude.lua `__xime_encode_candidate_wire` 对应。
// ---------------------------------------------------------------------------

struct WireReader<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> WireReader<'a> {
    fn new(text: &'a str) -> Self {
        Self {
            bytes: text.as_bytes(),
            pos: 0,
        }
    }

    fn token(&mut self) -> Option<String> {
        let colon = self.bytes[self.pos..]
            .iter()
            .position(|byte| *byte == b':')?
            + self.pos;
        let length: usize = std::str::from_utf8(&self.bytes[self.pos..colon])
            .ok()?
            .parse()
            .ok()?;
        let start = colon + 1;
        let end = start.checked_add(length)?;
        if end > self.bytes.len() {
            return None;
        }
        let value = String::from_utf8_lossy(&self.bytes[start..end]).to_string();
        self.pos = end;
        Some(value)
    }

    fn done(&self) -> bool {
        self.pos >= self.bytes.len()
    }

    fn usize(&mut self) -> Option<usize> {
        self.token()?.parse().ok()
    }

    fn i32(&mut self) -> Option<i32> {
        self.token()?.parse().ok()
    }

    fn f64(&mut self) -> Option<f64> {
        self.token()?.parse().ok()
    }

    fn optional_code(&mut self) -> Option<Option<String>> {
        let present = self.token()?;
        let code = self.token()?;
        Some(if present == "1" { Some(code) } else { None })
    }

    fn entry(&mut self) -> Option<PhraseEntry> {
        let text = self.token()?;
        let comment = self.token()?;
        let preedit = self.token()?;
        let weight = self.f64()?;
        let quality_len = self.f64()?;
        let commit_count = self.i32()?;
        let custom_code = self.token()?;
        let remaining_code_length = self.usize()?;
        let matching_code_size = self.usize()?;
        let code_csv = self.token()?;
        let code = code_csv
            .split(',')
            .filter(|part| !part.is_empty())
            .map(|part| part.parse::<i32>().ok())
            .collect::<Option<Vec<_>>>()?;
        Some(PhraseEntry {
            text,
            comment,
            preedit,
            code,
            custom_code,
            weight,
            quality_len,
            commit_count,
            remaining_code_length,
            matching_code_size,
        })
    }

    fn spans(&mut self) -> Option<engine::spans::Spans> {
        let csv = self.token()?;
        let mut vertices = Vec::new();
        for part in csv.split(',').filter(|part| !part.is_empty()) {
            vertices.push(part.parse::<usize>().ok()?);
        }
        Some(engine::spans::Spans::from_vertices(vertices))
    }

    fn candidate(&mut self) -> Option<CandidatePtr> {
        let class = self.token()?;
        let candidate_type = self.token()?;
        let start = self.usize()?;
        let end = self.usize()?;
        let quality = self.f64()?;
        let preedit = self.token()?;
        match class.as_str() {
            "Sentence" => {
                let entry = self.entry()?;
                let spans = self.spans()?;
                let lengths_csv = self.token()?;
                let mut word_lengths = Vec::new();
                for part in lengths_csv.split(',').filter(|part| !part.is_empty()) {
                    word_lengths.push(part.parse::<usize>().ok()?);
                }
                let count = self.usize()?;
                let mut components = Vec::with_capacity(count);
                for _ in 0..count {
                    components.push(self.entry()?);
                }
                let code_string = self.optional_code()?;
                Some(Arc::new(SentenceCandidate::restore(
                    candidate_type,
                    start,
                    end,
                    quality,
                    entry,
                    components,
                    word_lengths,
                    code_string,
                    spans,
                )))
            }
            "Phrase" => {
                let entry = self.entry()?;
                let spans = self.spans()?;
                let code_string = self.optional_code()?;
                let mut phrase =
                    PhraseCandidate::new(candidate_type, start, end, entry).with_quality(quality);
                if let Some(code) = code_string {
                    phrase = phrase.with_code_string(code);
                }
                if !spans.vertices().is_empty() {
                    phrase = phrase.with_syllabifier(Arc::new(
                        engine::candidate::StaticSpansSyllabifier::new(spans),
                    ));
                }
                Some(Arc::new(phrase))
            }
            "Shadow" => {
                let own_text = self.token()?;
                let own_comment = self.token()?;
                let inherit = self.token()? != "0";
                let item = self.candidate()?;
                Some(Arc::new(
                    ShadowCandidate::new(item, candidate_type)
                        .with_text(own_text)
                        .with_comment(own_comment)
                        .inherit_comment(inherit)
                        .with_bounds(start, end, quality),
                ))
            }
            "Uniquified" => {
                let own_text = self.token()?;
                let own_comment = self.token()?;
                let count = self.usize()?;
                let mut items = Vec::with_capacity(count);
                for _ in 0..count {
                    items.push(self.candidate()?);
                }
                Some(Arc::new(
                    UniquifiedCandidate::from_items(items, candidate_type)
                        .with_text(own_text)
                        .with_comment(own_comment)
                        .with_bounds(start, end, quality),
                ))
            }
            _ => {
                let text = self.token()?;
                let comment = self.token()?;
                let code_string = self.optional_code()?;
                let mut simple = SimpleCandidate::new(candidate_type, start, end, text)
                    .with_comment(comment)
                    .with_preedit(preedit)
                    .with_quality(quality);
                if let Some(code) = code_string {
                    simple = simple.with_code(code);
                }
                Some(Arc::new(simple))
            }
        }
    }
}

/// 解析一条或多条首尾相接的候选 wire 串。
pub(crate) fn decode_candidate_stream(encoded: &str) -> Vec<CandidatePtr> {
    let mut reader = WireReader::new(encoded);
    let mut result = Vec::new();
    while !reader.done() {
        match reader.candidate() {
            Some(candidate) => result.push(candidate),
            None => break,
        }
    }
    result
}

/// 解析单个候选 wire 串。
pub(crate) fn decode_candidate_blob(encoded: &str) -> Option<CandidatePtr> {
    WireReader::new(encoded).candidate()
}
