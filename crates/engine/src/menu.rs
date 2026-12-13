//! 候选菜单/分页。

use std::sync::Arc;

use crate::candidate::CandidatePtr;
use crate::translation::{MergedTranslation, Translation};

/// 一页候选。
#[derive(Clone, Default)]
pub struct Page {
    pub page_size: usize,
    pub page_no: usize,
    pub is_last_page: bool,
    pub candidates: Vec<CandidatePtr>,
}

/// 候选菜单。
pub struct Menu {
    candidates: Vec<CandidatePtr>,
    merged: MergedTranslation,
}

impl Default for Menu {
    fn default() -> Self {
        Self::new()
    }
}

impl Menu {
    pub fn new() -> Self {
        let merged = MergedTranslation::new(Arc::new(Vec::new()));
        Self {
            candidates: Vec::new(),
            merged,
        }
    }

    pub fn add_translation(&mut self, translation: Box<dyn Translation>) {
        self.merged.add(translation);
    }

    /// 预先取出 `requested` 个候选；返回当前候选数。
    pub fn prepare(&mut self, requested: usize) -> usize {
        while self.candidates.len() < requested && !self.merged.exhausted() {
            let before = self.candidates.len();
            // 一次批量请求，整条过滤链每层只跨一次解释器。
            self.merged.pull(&mut self.candidates, requested - before);
            if self.candidates.len() == before {
                break;
            }
        }
        self.candidates.len()
    }

    pub fn create_page(&mut self, page_size: usize, page_no: usize) -> Option<Page> {
        let start_pos = page_size.checked_mul(page_no)?;
        let mut end_pos = start_pos.checked_add(page_size)?;
        if end_pos > self.candidates.len() {
            if self.merged.exhausted() {
                end_pos = self.candidates.len();
            } else {
                end_pos = self.prepare(end_pos);
            }
            if start_pos >= end_pos {
                return None;
            }
            end_pos = (start_pos + page_size).min(end_pos);
        }
        let is_last_page = self.merged.exhausted() && end_pos == self.candidates.len();
        Some(Page {
            page_size,
            page_no,
            is_last_page,
            candidates: self.candidates[start_pos..end_pos].to_vec(),
        })
    }

    /// 外部注入候选（T9/插件等）。
    pub fn add_candidate(&mut self, candidate: CandidatePtr) {
        self.candidates.push(candidate);
    }

    pub fn get_candidate_at(&mut self, index: usize) -> Option<CandidatePtr> {
        if index >= self.candidates.len() && index + 1 > self.prepare(index + 1) {
            return None;
        }
        self.candidates.get(index).cloned()
    }

    pub fn remove_candidate(&mut self, index: usize) -> bool {
        if index < self.candidates.len() {
            self.candidates.remove(index);
            true
        } else {
            false
        }
    }

    pub fn candidate_count(&self) -> usize {
        self.candidates.len()
    }

    pub fn empty(&self) -> bool {
        self.candidates.is_empty() && self.merged.exhausted()
    }
}
