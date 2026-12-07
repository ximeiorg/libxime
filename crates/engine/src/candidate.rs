//! 候选类型。
//!
//! 用 `an<Candidate>`（`shared_ptr`）表示候选；Rust 用
//! `Arc<dyn Candidate>`。`genuine()` 解包协议、Shadow/Uniquified 的
//! 单层语义与 保持一致。

use std::any::Any;
use std::collections::HashMap;
use std::sync::Arc;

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
}

impl ShadowCandidate {
    pub fn new(item: CandidatePtr, candidate_type: impl Into<String>) -> Self {
        Self {
            candidate_type: candidate_type.into(),
            text: String::new(),
            comment: String::new(),
            item,
            inherit_comment: true,
        }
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
}

impl Candidate for ShadowCandidate {
    fn candidate_type(&self) -> &str {
        &self.candidate_type
    }

    fn start(&self) -> usize {
        self.item.start()
    }

    fn end(&self) -> usize {
        self.item.end()
    }

    fn quality(&self) -> f64 {
        self.item.quality()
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
}

impl UniquifiedCandidate {
    pub fn new(item: CandidatePtr, candidate_type: impl Into<String>) -> Self {
        let mut result = Self {
            items: Vec::new(),
            candidate_type: candidate_type.into(),
            text: String::new(),
            comment: String::new(),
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

    pub fn from_items(items: Vec<CandidatePtr>, candidate_type: impl Into<String>) -> Self {
        Self {
            items,
            candidate_type: candidate_type.into(),
            text: String::new(),
            comment: String::new(),
        }
    }

    pub fn append(&mut self, item: CandidatePtr) {
        self.items.push(item);
    }

    pub fn items(&self) -> &[CandidatePtr] {
        &self.items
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
        self.items.first().map_or(0, |item| item.start())
    }

    fn end(&self) -> usize {
        self.items.first().map_or(0, |item| item.end())
    }

    fn quality(&self) -> f64 {
        self.items
            .iter()
            .map(|item| item.quality())
            .fold(0.0_f64, f64::max)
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
