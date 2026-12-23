//! 候选类型。
//!
//! 用 `an<Candidate>`（`shared_ptr`）表示候选；Rust 用
//! `Arc<dyn Candidate>`。`genuine()` 解包协议、Shadow/Uniquified 的
//! 单层语义与 保持一致。

use std::any::Any;
use std::collections::HashMap;
use std::sync::Arc;

use crate::spans::Spans;
use crate::syllable::SyllableGraph;

pub type CandidatePtr = Arc<dyn Candidate>;

/// 候选基类。
pub trait Candidate: Any + Send + Sync {
    fn candidate_type(&self) -> &str;
    /// 最内层候选的类型：`uniquified` 之类只是包装，自动上屏要看真实类型。
    fn genuine_type(&self) -> &str {
        self.candidate_type()
    }
    fn start(&self) -> usize;
    fn end(&self) -> usize;
    fn quality(&self) -> f64;
    fn text(&self) -> &str;

    fn comment(&self) -> String {
        String::new()
    }

    fn preedit(&self) -> String {
        String::new()
    }

    /// 候选条目的完整编码（音节串，空格分隔）；用户词典学习时使用。
    fn code(&self) -> Option<&str> {
        None
    }

    /// 装饰型包装的解包协议；非包装类返回 `None`。
    fn genuine(&self) -> Option<CandidatePtr> {
        None
    }

    /// 供 `Arc<dyn Candidate>` 向下转型。
    fn as_any(&self) -> &dyn Any;

    /// 候选覆盖的音节切分点；非 Phrase 候选退化为 `[start, end]` 一段
    /// （同 lua `CandidateReg::spans`）。Phrase/Sentence 返回自身音节 spans。
    fn spans(&self) -> Spans {
        let mut spans = Spans::new();
        spans.add_span(self.start(), self.end());
        spans
    }
}

/// 最常用的候选实现。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SimpleCandidate {
    pub candidate_type: String,
    pub start: usize,
    pub end: usize,
    pub quality: f64,
    pub text: String,
    pub comment: String,
    pub preedit: String,
    pub code: Option<String>,
}

impl SimpleCandidate {
    pub fn new(
        candidate_type: impl Into<String>,
        start: usize,
        end: usize,
        text: impl Into<String>,
    ) -> Self {
        Self {
            candidate_type: candidate_type.into(),
            start,
            end,
            quality: 0.0,
            text: text.into(),
            comment: String::new(),
            preedit: String::new(),
            code: None,
        }
    }

    pub fn with_comment(mut self, comment: impl Into<String>) -> Self {
        self.comment = comment.into();
        self
    }

    pub fn with_preedit(mut self, preedit: impl Into<String>) -> Self {
        self.preedit = preedit.into();
        self
    }

    pub fn with_quality(mut self, quality: f64) -> Self {
        self.quality = quality;
        self
    }

    pub fn with_code(mut self, code: impl Into<String>) -> Self {
        self.code = Some(code.into());
        self
    }
}

impl Candidate for SimpleCandidate {
    fn candidate_type(&self) -> &str {
        &self.candidate_type
    }

    fn start(&self) -> usize {
        self.start
    }

    fn end(&self) -> usize {
        self.end
    }

    fn quality(&self) -> f64 {
        self.quality
    }

    fn text(&self) -> &str {
        &self.text
    }

    fn comment(&self) -> String {
        self.comment.clone()
    }

    fn preedit(&self) -> String {
        self.preedit.clone()
    }

    fn code(&self) -> Option<&str> {
        self.code.as_deref()
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// 覆盖显示文本/注释，但保留底层 item 的候选（简化/过滤等）。
#[derive(Clone)]
pub struct ShadowCandidate {
    item: CandidatePtr,
    candidate_type: String,
    text: String,
    comment: String,
    inherit_comment: bool,
    start: usize,
    end: usize,
    quality: f64,
}

impl ShadowCandidate {
    pub fn new(item: CandidatePtr, candidate_type: impl Into<String>) -> Self {
        let (start, end, quality) = (item.start(), item.end(), item.quality());
        Self {
            candidate_type: candidate_type.into(),
            text: String::new(),
            comment: String::new(),
            start,
            end,
            quality,
            item,
            inherit_comment: true,
        }
    }

    pub fn with_bounds(mut self, start: usize, end: usize, quality: f64) -> Self {
        self.start = start;
        self.end = end;
        self.quality = quality;
        self
    }

    pub fn with_text(mut self, text: impl Into<String>) -> Self {
        self.text = text.into();
        self
    }

    pub fn with_comment(mut self, comment: impl Into<String>) -> Self {
        self.comment = comment.into();
        self
    }

    pub fn inherit_comment(mut self, inherit: bool) -> Self {
        self.inherit_comment = inherit;
        self
    }

    pub fn item(&self) -> &CandidatePtr {
        &self.item
    }

    pub fn own_text(&self) -> &str {
        &self.text
    }

    pub fn own_comment(&self) -> &str {
        &self.comment
    }

    pub fn inherits_comment(&self) -> bool {
        self.inherit_comment
    }

    /// 替换内层候选，保留外层类型/文本/注释/继承设置。
    pub fn with_item(&self, item: CandidatePtr) -> Self {
        let (start, end, quality) = (item.start(), item.end(), item.quality());
        Self {
            item,
            candidate_type: self.candidate_type.clone(),
            text: self.text.clone(),
            comment: self.comment.clone(),
            inherit_comment: self.inherit_comment,
            start,
            end,
            quality,
        }
    }
}

impl Candidate for ShadowCandidate {
    fn candidate_type(&self) -> &str {
        &self.candidate_type
    }

    fn start(&self) -> usize {
        self.start
    }

    fn end(&self) -> usize {
        self.end
    }

    fn quality(&self) -> f64 {
        self.quality
    }

    fn text(&self) -> &str {
        if self.text.is_empty() {
            self.item.text()
        } else {
            &self.text
        }
    }

    fn comment(&self) -> String {
        if self.inherit_comment && self.comment.is_empty() {
            self.item.comment()
        } else {
            self.comment.clone()
        }
    }

    fn preedit(&self) -> String {
        self.item.preedit()
    }

    fn code(&self) -> Option<&str> {
        self.item.code()
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// 合并多个同文本候选（uniquifier）。
#[derive(Clone)]
pub struct UniquifiedCandidate {
    items: Vec<CandidatePtr>,
    candidate_type: String,
    text: String,
    comment: String,
    start: usize,
    end: usize,
    quality: f64,
}

impl UniquifiedCandidate {
    pub fn new(item: CandidatePtr, candidate_type: impl Into<String>) -> Self {
        let (start, end, quality) = (item.start(), item.end(), item.quality());
        let mut result = Self {
            items: Vec::new(),
            candidate_type: candidate_type.into(),
            text: String::new(),
            comment: String::new(),
            start,
            end,
            quality,
        };
        result.append(item);
        result
    }

    pub fn with_text(mut self, text: impl Into<String>) -> Self {
        self.text = text.into();
        self
    }

    pub fn with_comment(mut self, comment: impl Into<String>) -> Self {
        self.comment = comment.into();
        self
    }

    pub fn with_bounds(mut self, start: usize, end: usize, quality: f64) -> Self {
        self.start = start;
        self.end = end;
        self.quality = quality;
        self
    }

    pub fn from_items(items: Vec<CandidatePtr>, candidate_type: impl Into<String>) -> Self {
        let first = items.first();
        Self {
            start: first.map_or(0, |item| item.start()),
            end: first.map_or(0, |item| item.end()),
            quality: items
                .iter()
                .map(|item| item.quality())
                .fold(0.0_f64, f64::max),
            items,
            candidate_type: candidate_type.into(),
            text: String::new(),
            comment: String::new(),
        }
    }

    pub fn append(&mut self, item: CandidatePtr) {
        if self.quality < item.quality() {
            self.quality = item.quality();
        }
        self.items.push(item);
    }

    pub fn items(&self) -> &[CandidatePtr] {
        &self.items
    }

    pub fn own_text(&self) -> &str {
        &self.text
    }

    pub fn own_comment(&self) -> &str {
        &self.comment
    }

    /// 替换指定位置的成员，保留其余成员与外层字段。
    pub fn with_replaced_item(&self, index: usize, item: CandidatePtr) -> Self {
        let mut next = self.clone();
        if let Some(slot) = next.items.get_mut(index) {
            *slot = item;
        }
        next
    }
}

impl Candidate for UniquifiedCandidate {
    fn candidate_type(&self) -> &str {
        &self.candidate_type
    }

    fn genuine_type(&self) -> &str {
        self.items
            .first()
            .map_or(self.candidate_type.as_str(), |item| item.genuine_type())
    }

    fn start(&self) -> usize {
        self.start
    }

    fn end(&self) -> usize {
        self.end
    }

    fn quality(&self) -> f64 {
        self.quality
    }

    fn text(&self) -> &str {
        if self.text.is_empty() {
            self.items.first().map_or("", |item| item.text())
        } else {
            &self.text
        }
    }

    fn comment(&self) -> String {
        if self.comment.is_empty() {
            self.items
                .first()
                .map_or_else(String::new, |item| item.comment())
        } else {
            self.comment.clone()
        }
    }

    fn preedit(&self) -> String {
        self.items
            .first()
            .map_or_else(String::new, |item| item.preedit())
    }

    fn code(&self) -> Option<&str> {
        self.items.first().and_then(|item| item.code())
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// 结构化词条。
///
/// Phrase/Sentence 候选都持有一份；`code` 是音节 id 序列，
/// `matching_code_size` 标记实际匹配的音节数（预测匹配时小于完整编码）。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PhraseEntry {
    pub text: String,
    pub comment: String,
    pub preedit: String,
    pub code: Vec<i32>,
    pub custom_code: String,
    pub weight: f64,
    pub quality_len: f64,
    pub commit_count: i32,
    pub remaining_code_length: usize,
    pub matching_code_size: usize,
}

impl PhraseEntry {
    /// 精确匹配：未标记或全部音节命中。
    pub fn is_exact_match(&self) -> bool {
        self.matching_code_size == 0 || self.matching_code_size == self.code.len()
    }

    /// 预测匹配：命中数大于 0 且小于完整编码。
    pub fn is_predictive_match(&self) -> bool {
        self.matching_code_size != 0 && self.matching_code_size < self.code.len()
    }

    /// 未标记时视为完整编码。
    pub fn matching_code_size(&self) -> usize {
        if self.matching_code_size != 0 {
            self.matching_code_size
        } else {
            self.code.len()
        }
    }

    pub fn matching_code(&self) -> &[i32] {
        let size = self.matching_code_size().min(self.code.len());
        &self.code[..size]
    }
}

/// 音节切分器看到的 Phrase 信息（只需 start/end/code/word_lengths）。
pub struct PhraseSyllabifyView<'a> {
    pub start: usize,
    pub end: usize,
    pub code: &'a [i32],
    pub word_lengths: &'a [usize],
}

/// 计算 Phrase/Sentence 音节切分点。
pub trait PhraseSyllabifier: Send + Sync {
    fn syllabify(&self, phrase: PhraseSyllabifyView<'_>) -> Spans;
}

/// 沿音节图与候选 `code` 走唯一路径，
/// 收集音节边界顶点。`origin` 是段起点在整段输入中的字节偏移。
pub struct GraphSyllabifier {
    graph: Arc<SyllableGraph>,
    origin: usize,
}

impl GraphSyllabifier {
    pub fn new(graph: Arc<SyllableGraph>, origin: usize) -> Self {
        Self { graph, origin }
    }

    fn syllabify_dfs(
        &self,
        code: &[i32],
        depth: usize,
        current_pos: usize,
        target_pos: usize,
        vertices: &mut Vec<usize>,
    ) -> bool {
        if depth == code.len() {
            return current_pos == target_pos;
        }
        let Some(ends) = self.graph.edges.get(&current_pos) else {
            return false;
        };
        // favor longer spellings
        for (&end_pos, spellings) in ends.iter().rev() {
            if end_pos > target_pos {
                continue;
            }
            if !spellings.contains_key(&code[depth]) {
                continue;
            }
            vertices.push(self.origin + end_pos);
            if self.syllabify_dfs(code, depth + 1, end_pos, target_pos, vertices) {
                return true;
            }
            vertices.pop();
        }
        false
    }
}

impl PhraseSyllabifier for GraphSyllabifier {
    fn syllabify(&self, phrase: PhraseSyllabifyView<'_>) -> Spans {
        let start = phrase.start.saturating_sub(self.origin);
        let target = phrase.end.saturating_sub(self.origin);
        let mut vertices = vec![self.origin];
        if self.syllabify_dfs(phrase.code, 0, start, target, &mut vertices) {
            Spans::from_vertices(vertices)
        } else {
            Spans::new()
        }
    }
}

/// 按 `word_lengths` 累加出切分点。
#[derive(Clone, Copy, Debug, Default)]
pub struct SentenceSyllabifier;

impl PhraseSyllabifier for SentenceSyllabifier {
    fn syllabify(&self, phrase: PhraseSyllabifyView<'_>) -> Spans {
        let mut result = Spans::new();
        let mut stop = phrase.start;
        result.add_vertex(stop);
        for length in phrase.word_lengths {
            stop += *length;
            result.add_vertex(stop);
        }
        result
    }
}

/// 固定 spans 的 syllabifier：用户词等已经从音节图得到路径顶点时直接沿用。
#[derive(Clone, Debug, Default)]
pub struct StaticSpansSyllabifier {
    spans: Spans,
}

impl StaticSpansSyllabifier {
    pub fn new(spans: Spans) -> Self {
        Self { spans }
    }
}

impl PhraseSyllabifier for StaticSpansSyllabifier {
    fn syllabify(&self, _phrase: PhraseSyllabifyView<'_>) -> Spans {
        self.spans.clone()
    }
}

/// Phrase 候选。
#[derive(Clone)]
pub struct PhraseCandidate {
    entry: PhraseEntry,
    candidate_type: String,
    start: usize,
    end: usize,
    quality: f64,
    /// 供 `Candidate::code` 返回的字符串编码（解码后的音节串，空格分隔）。
    code_string: Option<String>,
    syllabifier: Option<Arc<dyn PhraseSyllabifier>>,
}

impl PhraseCandidate {
    pub fn new(
        candidate_type: impl Into<String>,
        start: usize,
        end: usize,
        entry: PhraseEntry,
    ) -> Self {
        Self {
            entry,
            candidate_type: candidate_type.into(),
            start,
            end,
            quality: 0.0,
            code_string: None,
            syllabifier: None,
        }
    }

    pub fn with_quality(mut self, quality: f64) -> Self {
        self.quality = quality;
        self
    }

    pub fn with_comment(mut self, comment: impl Into<String>) -> Self {
        self.entry.comment = comment.into();
        self
    }

    pub fn with_preedit(mut self, preedit: impl Into<String>) -> Self {
        self.entry.preedit = preedit.into();
        self
    }

    pub fn with_code_string(mut self, code: impl Into<String>) -> Self {
        self.code_string = Some(code.into());
        self
    }

    pub fn with_syllabifier(mut self, syllabifier: Arc<dyn PhraseSyllabifier>) -> Self {
        self.syllabifier = Some(syllabifier);
        self
    }

    pub fn entry(&self) -> &PhraseEntry {
        &self.entry
    }

    pub fn entry_mut(&mut self) -> &mut PhraseEntry {
        &mut self.entry
    }

    pub fn weight(&self) -> f64 {
        self.entry.weight
    }

    pub fn set_weight(&mut self, weight: f64) {
        self.entry.weight = weight;
    }

    pub fn set_comment(&mut self, comment: impl Into<String>) {
        self.entry.comment = comment.into();
    }

    pub fn set_preedit(&mut self, preedit: impl Into<String>) {
        self.entry.preedit = preedit.into();
    }

    pub fn set_quality(&mut self, quality: f64) {
        self.quality = quality;
    }

    pub fn set_syllabifier(&mut self, syllabifier: Arc<dyn PhraseSyllabifier>) {
        self.syllabifier = Some(syllabifier);
    }

    pub fn code_ids(&self) -> &[i32] {
        &self.entry.code
    }

    pub fn matching_code_size(&self) -> usize {
        self.entry.matching_code_size()
    }

    pub fn is_exact_match(&self) -> bool {
        self.entry.is_exact_match()
    }

    pub fn is_predictive_match(&self) -> bool {
        self.entry.is_predictive_match()
    }

    pub fn matching_code(&self) -> &[i32] {
        self.entry.matching_code()
    }

    /// 未挂 syllabifier 时返回空 spans。
    pub fn spans(&self) -> Spans {
        match &self.syllabifier {
            Some(syllabifier) => syllabifier.syllabify(PhraseSyllabifyView {
                start: self.start,
                end: self.end,
                code: &self.entry.code,
                word_lengths: &[],
            }),
            None => Spans::new(),
        }
    }
}

impl Candidate for PhraseCandidate {
    fn candidate_type(&self) -> &str {
        &self.candidate_type
    }

    fn start(&self) -> usize {
        self.start
    }

    fn end(&self) -> usize {
        self.end
    }

    fn quality(&self) -> f64 {
        self.quality
    }

    fn text(&self) -> &str {
        &self.entry.text
    }

    fn comment(&self) -> String {
        self.entry.comment.clone()
    }

    fn preedit(&self) -> String {
        self.entry.preedit.clone()
    }

    fn code(&self) -> Option<&str> {
        self.code_string.as_deref()
    }

    fn as_any(&self) -> &dyn Any {
        self
    }

    fn spans(&self) -> Spans {
        PhraseCandidate::spans(self)
    }
}

/// Sentence 候选，`Phrase` 的扩展，额外记录组成词条与
/// 各词占用的输入长度；`extend` 同步累加文本与编码，`offset` 平移起止。
#[derive(Clone, Default)]
pub struct SentenceCandidate {
    entry: PhraseEntry,
    candidate_type: String,
    start: usize,
    end: usize,
    quality: f64,
    components: Vec<PhraseEntry>,
    word_lengths: Vec<usize>,
    code_string: Option<String>,
    syllabifier: Option<Arc<dyn PhraseSyllabifier>>,
}

impl SentenceCandidate {
    pub fn new() -> Self {
        Self::default()
    }

    /// 从 wire/Lua 还原完整句候选。
    #[allow(clippy::too_many_arguments)]
    pub fn restore(
        candidate_type: impl Into<String>,
        start: usize,
        end: usize,
        quality: f64,
        entry: PhraseEntry,
        components: Vec<PhraseEntry>,
        word_lengths: Vec<usize>,
        code_string: Option<String>,
        spans: Spans,
    ) -> Self {
        let mut result = Self {
            entry,
            candidate_type: candidate_type.into(),
            start,
            end,
            quality,
            components,
            word_lengths,
            code_string,
            syllabifier: None,
        };
        if !spans.vertices().is_empty() {
            result.syllabifier = Some(Arc::new(StaticSpansSyllabifier::new(spans)));
        }
        result
    }

    /// 句尾追加另一个词条。
    pub fn extend(&mut self, another: PhraseEntry, end_pos: usize, new_weight: f64) {
        self.entry.weight = new_weight;
        self.entry.text.push_str(&another.text);
        self.entry.code.extend(another.code.iter().copied());
        self.components.push(another);
        self.word_lengths.push(end_pos.saturating_sub(self.end));
        self.end = end_pos;
    }

    /// 平移句子的 start/end。
    pub fn offset(&mut self, offset: usize) {
        self.start += offset;
        self.end += offset;
    }

    pub fn empty(&self) -> bool {
        self.components.is_empty()
    }

    pub fn size(&self) -> usize {
        self.components.len()
    }

    pub fn components(&self) -> &[PhraseEntry] {
        &self.components
    }

    pub fn word_lengths(&self) -> &[usize] {
        &self.word_lengths
    }

    pub fn entry(&self) -> &PhraseEntry {
        &self.entry
    }

    pub fn entry_mut(&mut self) -> &mut PhraseEntry {
        &mut self.entry
    }

    pub fn weight(&self) -> f64 {
        self.entry.weight
    }

    pub fn set_weight(&mut self, weight: f64) {
        self.entry.weight = weight;
    }

    pub fn set_comment(&mut self, comment: impl Into<String>) {
        self.entry.comment = comment.into();
    }

    pub fn set_preedit(&mut self, preedit: impl Into<String>) {
        self.entry.preedit = preedit.into();
    }

    pub fn set_quality(&mut self, quality: f64) {
        self.quality = quality;
    }

    pub fn set_syllabifier(&mut self, syllabifier: Arc<dyn PhraseSyllabifier>) {
        self.syllabifier = Some(syllabifier);
    }

    pub fn set_code_string(&mut self, code: impl Into<String>) {
        self.code_string = Some(code.into());
    }

    pub fn spans(&self) -> Spans {
        match &self.syllabifier {
            Some(syllabifier) => syllabifier.syllabify(PhraseSyllabifyView {
                start: self.start,
                end: self.end,
                code: &self.entry.code,
                word_lengths: &self.word_lengths,
            }),
            None => Spans::new(),
        }
    }
}

impl Candidate for SentenceCandidate {
    fn candidate_type(&self) -> &str {
        if self.candidate_type.is_empty() {
            "sentence"
        } else {
            &self.candidate_type
        }
    }

    fn start(&self) -> usize {
        self.start
    }

    fn end(&self) -> usize {
        self.end
    }

    fn quality(&self) -> f64 {
        self.quality
    }

    fn text(&self) -> &str {
        &self.entry.text
    }

    fn comment(&self) -> String {
        self.entry.comment.clone()
    }

    fn preedit(&self) -> String {
        self.entry.preedit.clone()
    }

    fn code(&self) -> Option<&str> {
        self.code_string.as_deref()
    }

    fn as_any(&self) -> &dyn Any {
        self
    }

    fn spans(&self) -> Spans {
        SentenceCandidate::spans(self)
    }
}

/// 取真实 Phrase/Sentence 候选的音节 spans；非 Phrase 候选返回 `None`
/// （同 lua `CandidateReg::spans` 对非 Phrase 的处理分界）。
pub fn phrase_spans(candidate: Option<&CandidatePtr>) -> Option<Spans> {
    let genuine = get_genuine_candidate(candidate)?;
    if let Some(phrase) = genuine.as_any().downcast_ref::<PhraseCandidate>() {
        return Some(phrase.spans());
    }
    if let Some(sentence) = genuine.as_any().downcast_ref::<SentenceCandidate>() {
        return Some(sentence.spans());
    }
    None
}

fn unpack_shadow(cand: &CandidatePtr) -> CandidatePtr {
    let mut current = cand.clone();
    while let Some(shadow) = current.as_any().downcast_ref::<ShadowCandidate>() {
        current = shadow.item().clone();
    }
    current
}

fn unwrap_genuine_protocol(cand: CandidatePtr) -> CandidatePtr {
    let mut result = cand;
    // 不设上限；这里加一个循环保护，避免坏掉的脚本造成死循环。
    for _ in 0..64 {
        let Some(next) = result.genuine() else {
            break;
        };
        result = next;
    }
    result
}

/// 对应 `Candidate::GetGenuineCandidate`。
pub fn get_genuine_candidate(cand: Option<&CandidatePtr>) -> Option<CandidatePtr> {
    let cand = cand?;
    let inner = cand
        .as_any()
        .downcast_ref::<UniquifiedCandidate>()
        .and_then(|unique| unique.items().first())
        .unwrap_or(cand);
    Some(unwrap_genuine_protocol(unpack_shadow(inner)))
}

/// 对应 `Candidate::GetGenuineCandidates`；空候选时返回一个 `None`。
pub fn get_genuine_candidates(cand: Option<&CandidatePtr>) -> Vec<Option<CandidatePtr>> {
    let Some(cand) = cand else {
        return vec![None];
    };
    if let Some(unique) = cand.as_any().downcast_ref::<UniquifiedCandidate>() {
        unique
            .items()
            .iter()
            .map(|item| Some(unwrap_genuine_protocol(unpack_shadow(item))))
            .collect()
    } else {
        vec![Some(unwrap_genuine_protocol(unpack_shadow(cand)))]
    }
}

/// 对应 `Candidate::compare`：起点小者优先、长者优先、quality 高者优先。
pub fn compare_candidates(a: &dyn Candidate, b: &dyn Candidate) -> i32 {
    let k = a.start() as i64 - b.start() as i64;
    if k != 0 {
        return k.signum() as i32;
    }
    let k = a.end() as i64 - b.end() as i64;
    if k != 0 {
        return (-k).signum() as i32;
    }
    let qdiff = a.quality() - b.quality();
    if qdiff > 0.0 {
        -1
    } else if qdiff < 0.0 {
        1
    } else {
        0
    }
}

/// 同文本候选合并为 `UniquifiedCandidate`，
/// 保留首次出现的位置与类型，后续候选追加到其 items。
/// 按候选文本去重，重复的合并成一个 `UniquifiedCandidate`。
///
/// 用哈希表去重，避免两两比较的 O(n²)；候选上万条时这一处会直接卡住主线程。
pub fn uniquify_candidates(candidates: Vec<CandidatePtr>) -> Vec<CandidatePtr> {
    let mut result: Vec<CandidatePtr> = Vec::new();
    let mut positions: HashMap<String, usize> = HashMap::new();
    for candidate in candidates {
        let text = candidate.text().to_string();
        if let Some(&position) = positions.get(&text) {
            let existing = result[position].clone();
            let mut items = existing
                .as_any()
                .downcast_ref::<UniquifiedCandidate>()
                .map(|unique| unique.items().to_vec())
                .unwrap_or_else(|| vec![existing]);
            items.push(candidate);
            result[position] = Arc::new(UniquifiedCandidate::from_items(items, "uniquified"));
        } else {
            positions.insert(text, result.len());
            result.push(candidate);
        }
    }
    result
}
