//! 翻译器（候选生成器）。
//!
//! 只实现菜单/测试需要的基础类型：`Translation` trait、Unique/Fifo/Union/
//! Merged。Filter 相关的 Cache/Distinct/Prefetch 留到 P5。

use std::collections::VecDeque;
use std::sync::Arc;

use crate::candidate::{CandidatePtr, compare_candidates};

/// 候选生成器。
pub trait Translation: Send {
    fn next(&mut self) -> bool;
    fn peek(&mut self) -> Option<CandidatePtr>;
    fn exhausted(&self) -> bool;
    fn set_exhausted(&mut self, exhausted: bool);

    /// 批量抽取至多 `count` 个候选。
    ///
    /// 默认逐个 `peek`/`next`；惰性实现的过滤器用一次调用备好一批，避免
    /// 每要一个候选就跨一次解释器。
    fn pull(&mut self, out: &mut Vec<CandidatePtr>, count: usize) {
        for _ in 0..count {
            if self.exhausted() {
                break;
            }
            let Some(candidate) = self.peek() else {
                break;
            };
            out.push(candidate);
            if !self.next() {
                break;
            }
        }
    }

    /// 默认比较规则：保持一致。
    fn compare(&mut self, other: Option<&mut dyn Translation>, _previous: &[CandidatePtr]) -> i32 {
        let Some(other) = other else {
            return -1;
        };
        if other.exhausted() {
            return -1;
        }
        if self.exhausted() {
            return 1;
        }
        let ours = self.peek();
        let theirs = other.peek();
        match (ours, theirs) {
            (Some(ours), Some(theirs)) => compare_candidates(ours.as_ref(), theirs.as_ref()),
            _ => 1,
        }
    }
}

/// 只产生一个候选。
pub struct UniqueTranslation {
    candidate: Option<CandidatePtr>,
    exhausted: bool,
}

impl UniqueTranslation {
    pub fn new(candidate: Option<CandidatePtr>) -> Self {
        let exhausted = candidate.is_none();
        Self {
            candidate,
            exhausted,
        }
    }
}

impl Translation for UniqueTranslation {
    fn next(&mut self) -> bool {
        if self.exhausted {
            return false;
        }
        self.exhausted = true;
        true
    }

    fn peek(&mut self) -> Option<CandidatePtr> {
        if self.exhausted {
            None
        } else {
            self.candidate.clone()
        }
    }

    fn exhausted(&self) -> bool {
        self.exhausted
    }

    fn set_exhausted(&mut self, exhausted: bool) {
        self.exhausted = exhausted;
    }
}

/// 先进先出候选队列。
#[derive(Default)]
pub struct FifoTranslation {
    candies: VecDeque<CandidatePtr>,
    exhausted: bool,
}

impl FifoTranslation {
    pub fn new() -> Self {
        Self {
            candies: VecDeque::new(),
            exhausted: true,
        }
    }

    pub fn append(&mut self, candy: CandidatePtr) {
        self.candies.push_back(candy);
        self.exhausted = false;
    }

    pub fn size(&self) -> usize {
        self.candies.len()
    }
}

impl Translation for FifoTranslation {
    fn next(&mut self) -> bool {
        if self.exhausted {
            return false;
        }
        let had_candidate = self.candies.pop_front().is_some();
        if !had_candidate || self.candies.is_empty() {
            self.exhausted = true;
        }
        had_candidate
    }

    fn peek(&mut self) -> Option<CandidatePtr> {
        if self.exhausted {
            None
        } else {
            self.candies.front().cloned()
        }
    }

    fn exhausted(&self) -> bool {
        self.exhausted
    }

    fn set_exhausted(&mut self, exhausted: bool) {
        self.exhausted = exhausted;
    }
}

/// 依次消费多个 translation。
#[derive(Default)]
pub struct UnionTranslation {
    translations: VecDeque<Box<dyn Translation>>,
    exhausted: bool,
}

impl UnionTranslation {
    pub fn new() -> Self {
        Self {
            translations: VecDeque::new(),
            exhausted: true,
        }
    }

    pub fn add(&mut self, translation: Box<dyn Translation>) {
        if !translation.exhausted() {
            self.translations.push_back(translation);
            self.exhausted = false;
        }
    }
}

impl Translation for UnionTranslation {
    fn next(&mut self) -> bool {
        if self.exhausted {
            return false;
        }
        if let Some(front) = self.translations.front_mut() {
            front.next();
            if front.exhausted() {
                self.translations.pop_front();
                if self.translations.is_empty() {
                    self.exhausted = true;
                }
            }
        } else {
            self.exhausted = true;
        }
        true
    }

    fn peek(&mut self) -> Option<CandidatePtr> {
        if self.exhausted {
            return None;
        }
        self.translations.front_mut().and_then(|t| t.peek())
    }

    fn exhausted(&self) -> bool {
        self.exhausted
    }

    fn set_exhausted(&mut self, exhausted: bool) {
        self.exhausted = exhausted;
    }
}

/// 按 `compare` 轮转选择 translation（菜单用）。
pub struct MergedTranslation {
    previous: Arc<Vec<CandidatePtr>>,
    translations: Vec<Box<dyn Translation>>,
    elected: usize,
    exhausted: bool,
}

impl MergedTranslation {
    pub fn new(previous: Arc<Vec<CandidatePtr>>) -> Self {
        Self {
            previous,
            translations: Vec::new(),
            elected: 0,
            exhausted: true,
        }
    }

    pub fn add(&mut self, translation: Box<dyn Translation>) {
        if !translation.exhausted() {
            self.translations.push(translation);
            self.elect();
        }
    }

    pub fn size(&self) -> usize {
        self.translations.len()
    }

    fn elect(&mut self) {
        if self.translations.is_empty() {
            self.exhausted = true;
            return;
        }
        let mut k = 0usize;
        while k < self.translations.len() {
            let cmp = {
                let (current, rest) = self.translations.split_at_mut(k + 1);
                let current = &mut current[k];
                let next = rest.first_mut().map(|b| b.as_mut() as &mut dyn Translation);
                current.compare(next, &self.previous)
            };
            if cmp <= 0 {
                if self.translations[k].exhausted() {
                    self.translations.remove(k);
                    k = 0;
                    continue;
                }
                break;
            }
            k += 1;
        }
        self.elected = k;
        self.exhausted = k >= self.translations.len();
    }
}

impl Translation for MergedTranslation {
    fn next(&mut self) -> bool {
        if self.exhausted {
            return false;
        }
        if let Some(elected) = self.translations.get_mut(self.elected) {
            elected.next();
            if elected.exhausted() {
                self.translations.remove(self.elected);
            }
        }
        self.elect();
        !self.exhausted
    }

    /// 只有一条候选流时直接透传：这是常态（整条过滤链就是一条），
    /// 逐条走选举会让每层过滤器每次只产出一个候选。
    fn pull(&mut self, out: &mut Vec<CandidatePtr>, count: usize) {
        if self.translations.len() != 1 {
            for _ in 0..count {
                if self.exhausted {
                    break;
                }
                let Some(candidate) = self.peek() else {
                    break;
                };
                out.push(candidate);
                if !self.next() {
                    break;
                }
            }
            return;
        }
        let translation = &mut self.translations[0];
        translation.pull(out, count);
        if translation.exhausted() {
            self.translations.clear();
            self.exhausted = true;
        }
    }

    fn peek(&mut self) -> Option<CandidatePtr> {
        if self.exhausted {
            return None;
        }
        self.translations
            .get_mut(self.elected)
            .and_then(|t| t.peek())
    }

    fn exhausted(&self) -> bool {
        self.exhausted
    }

    fn set_exhausted(&mut self, exhausted: bool) {
        self.exhausted = exhausted;
    }
}
