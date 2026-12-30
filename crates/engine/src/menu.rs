//! 候选菜单/分页。

use std::sync::{Arc, Mutex};

use crate::candidate::CandidatePtr;
use crate::context::Context;
use crate::filter::Filter;
use crate::translation::{MergedTranslation, Translation, UnionTranslation};

/// 一页候选。
#[derive(Clone, Default)]
pub struct Page {
    pub page_size: usize,
    pub page_no: usize,
    pub is_last_page: bool,
    pub candidates: Vec<CandidatePtr>,
}

/// 候选菜单：`result` 是 `merged → filter…` 链，
/// filter 经 `add_filter` 懒挂入，直接写 `candidates`。
pub struct Menu {
    candidates: Vec<CandidatePtr>,
    /// 与 `MergedTranslation` 共享的已供给候选列表。
    previous: Arc<Mutex<Vec<CandidatePtr>>>,
    result: Box<dyn Translation>,
}

impl Default for Menu {
    fn default() -> Self {
        Self::new()
    }
}

impl Menu {
    pub fn new() -> Self {
        let previous = Arc::new(Mutex::new(Vec::new()));
        Self {
            candidates: Vec::new(),
            result: Box::new(MergedTranslation::new(Arc::clone(&previous))),
            previous,
        }
    }

    fn lock_previous(&self) -> std::sync::MutexGuard<'_, Vec<CandidatePtr>> {
        match self.previous.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        }
    }

    /// 进最内层 merged 流。
    pub fn add_translation(&mut self, translation: Box<dyn Translation>) {
        if let Some(merged) = self
            .result
            .as_mut()
            .as_any_mut()
            .and_then(|any| any.downcast_mut::<MergedTranslation>())
        {
            merged.add(translation);
        } else {
            // AddFilter 之后才 AddTranslation：链下不去，用 union 流把
            // 整条链和新流包在一起，语义等价。
            let current = std::mem::replace(&mut self.result, Box::new(UnionTranslation::new()));
            let mut union = UnionTranslation::new();
            union.add(current);
            union.add(translation);
            self.result = Box::new(union);
        }
    }

    /// filter 包住最外层流，候选原地写回。
    pub fn add_filter(&mut self, filter: &mut dyn Filter, input: &str, context: &Context) {
        let current = std::mem::replace(&mut self.result, Box::new(UnionTranslation::new()));
        self.result = filter.apply_with_context(current, &mut self.candidates, input, context);
    }

    /// 取出菜单内全部翻译流（搬运链整体转移用）。
    ///
    /// 剥掉懒去重层后：最内层是 merged 则取子流（惰性搬运）；
    /// 否则（T9 等叶子流）交还整条链，消费方 peek/next 排干。
    /// `prepare` 逐个 peek+next，已拉前缀不会重复供给。
    pub fn take_translations(&mut self) -> Vec<Box<dyn Translation>> {
        let mut current = std::mem::replace(&mut self.result, Box::new(UnionTranslation::new()));
        while let Some(source) = current.take_uniquified_source() {
            current = source;
        }
        if current
            .as_any_mut()
            .and_then(|any| any.downcast_mut::<MergedTranslation>())
            .is_some()
        {
            current.take_translations()
        } else {
            vec![current]
        }
    }

    /// 取出已拉入菜单的候选（搬运整体转移用）。
    pub fn take_candidates(&mut self) -> Vec<CandidatePtr> {
        self.lock_previous().clear();
        std::mem::take(&mut self.candidates)
    }

    /// 逐个 Peek 入槽再 Next。
    pub fn prepare(&mut self, requested: usize) -> usize {
        while self.candidates.len() < requested && !self.result.exhausted() {
            if let Some(candidate) = self.result.peek() {
                self.lock_previous().push(candidate.clone());
                self.candidates.push(candidate);
            }
            self.result.next();
        }
        self.apply_replacements();
        self.candidates.len()
    }

    /// 写回合并补丁：菜单原地替换旧槽。
    fn apply_replacements(&mut self) {
        let drained: Vec<(usize, CandidatePtr)> = self.result.take_replacements();
        for (index, candidate) in drained {
            if index < self.candidates.len() {
                self.candidates[index] = candidate;
            }
        }
        let mut previous = self.lock_previous();
        for (index, candidate) in self.candidates.iter().enumerate() {
            if index < previous.len() {
                previous[index] = candidate.clone();
            } else {
                previous.push(candidate.clone());
            }
        }
        previous.truncate(self.candidates.len());
    }

    /// 探测菜单是否还有候选（拉一个确认，不整页预取）。
    pub fn has_more(&mut self) -> bool {
        if self.candidates.is_empty() && !self.result.exhausted() {
            self.prepare(1);
        }
        !self.candidates.is_empty() || !self.result.exhausted()
    }

    /// 把 merged 剩余候选全部备好。
    pub fn prepare_all(&mut self) -> usize {
        let before = self.candidates.len();
        self.prepare(usize::MAX);
        self.candidates.len() - before
    }

    /// 只拉一个候选确认菜单非空。
    pub fn prepare_one(&mut self) -> bool {
        self.prepare(1) > 0
    }

    pub fn create_page(&mut self, page_size: usize, page_no: usize) -> Option<Page> {
        let start_pos = page_size.checked_mul(page_no)?;
        let mut end_pos = start_pos.checked_add(page_size)?;
        if end_pos > self.candidates.len() {
            if self.result.exhausted() {
                end_pos = self.candidates.len();
            } else {
                end_pos = self.prepare(end_pos);
            }
            if start_pos >= end_pos {
                return None;
            }
            end_pos = (start_pos + page_size).min(end_pos);
        }
        let is_last_page = self.result.exhausted() && end_pos == self.candidates.len();
        Some(Page {
            page_size,
            page_no,
            is_last_page,
            candidates: self.candidates[start_pos..end_pos].to_vec(),
        })
    }

    /// 外部注入候选（T9/插件等）。
    pub fn add_candidate(&mut self, candidate: CandidatePtr) {
        self.lock_previous().push(candidate.clone());
        self.candidates.push(candidate);
    }

    /// 拉齐整条翻译链后的候选只读视图（不克隆整张候选表）。
    pub fn all_candidates_slice(&mut self) -> &[CandidatePtr] {
        self.prepare_all();
        &self.candidates
    }

    /// 拉齐整条翻译链后的候选快照（已应用 uniquifier 合并补丁，保留菜单本身）。
    pub fn all_candidates(&mut self) -> Vec<CandidatePtr> {
        self.all_candidates_slice().to_vec()
    }

    /// 已备候选的只读视图（不触发懒加载、不克隆）。
    pub fn candidates_slice(&self) -> &[CandidatePtr] {
        &self.candidates
    }

    pub fn get_candidate_at(&mut self, index: usize) -> Option<CandidatePtr> {
        if index >= self.candidates.len() && index + 1 > self.prepare(index + 1) {
            return None;
        }
        self.candidates.get(index).cloned()
    }

    /// 只读查看已准备好的候选，不触发懒加载。
    pub fn candidate_at(&self, index: usize) -> Option<CandidatePtr> {
        self.candidates.get(index).cloned()
    }

    pub fn remove_candidate(&mut self, index: usize) -> bool {
        if index < self.candidates.len() {
            self.candidates.remove(index);
            let mut previous = self.lock_previous();
            if index < previous.len() {
                previous.remove(index);
            }
            true
        } else {
            false
        }
    }

    pub fn candidate_count(&self) -> usize {
        self.candidates.len()
    }

    pub fn empty(&self) -> bool {
        self.candidates.is_empty() && self.result.exhausted()
    }
}
