//! 翻译器（候选生成器）。
//!
//! 只实现菜单/测试需要的基础类型：`Translation` trait、Unique/Fifo/Union/
//! Merged。Filter 相关的 Cache/Distinct/Prefetch 留到 P5。

use std::any::Any;
use std::collections::{HashSet, VecDeque};
use std::sync::{Arc, Mutex};

use crate::candidate::{CandidatePtr, UniquifiedCandidate, compare_candidates};

/// 候选生成器。
pub trait Translation: Send {
    fn next(&mut self) -> bool;
    fn peek(&mut self) -> Option<CandidatePtr>;
    fn exhausted(&self) -> bool;
    fn set_exhausted(&mut self, exhausted: bool);

    /// Uniquifier 的原地合并补丁：`(已供给下标, 合并后候选)`，
    /// 菜单侧据此写回旧槽（同 C++ 对 `candidates_` 的 `*previous` 替换）。默认空。
    fn take_replacements(&mut self) -> Vec<(usize, CandidatePtr)> {
        Vec::new()
    }

    /// 解包懒去重层：交还其下的源流（默认 None）。
    fn take_uniquified_source(&mut self) -> Option<Box<dyn Translation>> {
        None
    }

    /// 取出本流之下的全部翻译流（整链搬运用）；默认剥一层懒去重源流后递归。
    fn take_translations(&mut self) -> Vec<Box<dyn Translation>> {
        if let Some(mut source) = self.take_uniquified_source() {
            return source.take_translations();
        }
        Vec::new()
    }

    /// 动态类型查询（同 C++ `an<T>` downcast）；Menu 据此下探最内层 MergedTranslation。
    fn as_any_mut(&mut self) -> Option<&mut dyn Any> {
        None
    }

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
            // `next` 在弹走最后一个候选后会把队列标为 exhausted，但 peek 仍可
            // 重读——pull 的语义是"备好一批"，不能因为队列空了就提前收工。
            self.next();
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

    pub fn is_empty(&self) -> bool {
        self.candies.is_empty()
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

    fn take_replacements(&mut self) -> Vec<(usize, CandidatePtr)> {
        let mut replacements = Vec::new();
        for translation in &mut self.translations {
            replacements.extend(translation.take_replacements());
        }
        replacements
    }

    fn take_translations(&mut self) -> Vec<Box<dyn Translation>> {
        self.translations.drain(..).collect()
    }
}

/// 按 `compare` 轮转选择 translation（菜单用）。
///
/// `previous` 与 `Menu::candidates_` 共享同一份已供给候选列表（同 C++
/// `MergedTranslation(const CandidateList&)` 持有引用），比较时实时可见。
pub struct MergedTranslation {
    previous: Arc<Mutex<Vec<CandidatePtr>>>,
    translations: Vec<Box<dyn Translation>>,
    elected: usize,
    exhausted: bool,
}

impl MergedTranslation {
    pub fn new(previous: Arc<Mutex<Vec<CandidatePtr>>>) -> Self {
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
        let previous = match self.previous.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        let mut k = 0usize;
        while k < self.translations.len() {
            // 先剔除已耗尽的流（同 C++ `Translation::Merge` 的 exhausted 检查）。
            if self.translations[k].exhausted() {
                self.translations.remove(k);
                continue;
            }
            let cmp = {
                let (current, rest) = self.translations.split_at_mut(k + 1);
                let current = &mut current[k];
                let next = rest.first_mut().map(|b| b.as_mut() as &mut dyn Translation);
                current.compare(next, &previous)
            };
            if cmp <= 0 {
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
                // 同默认 pull：弹走最后一个后队列虽标记 exhausted，
                // 但"备好一批"的语义要求继续尝试下一条翻译流。
                self.next();
            }
            return;
        }
        let translation = &mut self.translations[0];
        translation.pull(out, count);
        if translation.exhausted() {
            // 只标 exhausted、不丢流：子流里可能还压着未写回的合并补丁
            // （同 C++ `candidates_` 原地替换，补丁随流丢弃菜单就写不回了）；
            // 死流由 `elect` 在下一次 `add` 时清理。
            self.exhausted = true;
        }
    }

    fn take_replacements(&mut self) -> Vec<(usize, CandidatePtr)> {
        let mut replacements = Vec::new();
        for translation in &mut self.translations {
            replacements.extend(translation.take_replacements());
        }
        replacements
    }

    fn take_translations(&mut self) -> Vec<Box<dyn Translation>> {
        std::mem::take(&mut self.translations)
    }

    fn as_any_mut(&mut self) -> Option<&mut dyn Any> {
        Some(self)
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

/// 缓存当前候选，同 C++ `CacheTranslation`：`Peek` 只读取源流一次，
/// `Next` 推进源流并丢弃缓存。
pub struct CacheTranslation {
    source: Box<dyn Translation>,
    cache: Option<CandidatePtr>,
    exhausted: bool,
}

impl CacheTranslation {
    pub fn new(source: Box<dyn Translation>) -> Self {
        let exhausted = source.exhausted();
        Self {
            source,
            cache: None,
            exhausted,
        }
    }
}

impl Translation for CacheTranslation {
    fn next(&mut self) -> bool {
        if self.exhausted {
            return false;
        }
        self.cache = None;
        self.source.next();
        if self.source.exhausted() {
            self.exhausted = true;
        }
        true
    }

    fn peek(&mut self) -> Option<CandidatePtr> {
        if self.exhausted {
            return None;
        }
        if self.cache.is_none() {
            self.cache = self.source.peek();
        }
        self.cache.clone()
    }

    fn exhausted(&self) -> bool {
        self.exhausted
    }

    fn set_exhausted(&mut self, exhausted: bool) {
        self.exhausted = exhausted;
        if exhausted {
            self.source.set_exhausted(true);
        }
    }
}

/// 跳过同文本候选，同 C++ `DistinctTranslation`：只保留首次出现的文本。
pub struct DistinctTranslation {
    source: Box<dyn Translation>,
    cache: Option<CandidatePtr>,
    candidate_set: HashSet<String>,
    exhausted: bool,
}

impl DistinctTranslation {
    pub fn new(source: Box<dyn Translation>) -> Self {
        let exhausted = source.exhausted();
        Self {
            source,
            cache: None,
            candidate_set: HashSet::new(),
            exhausted,
        }
    }
}

impl Translation for DistinctTranslation {
    fn next(&mut self) -> bool {
        if self.exhausted {
            return false;
        }
        let Some(current) = self.peek() else {
            self.exhausted = true;
            return false;
        };
        self.candidate_set.insert(current.text().to_string());
        loop {
            self.cache = None;
            self.source.next();
            if self.source.exhausted() {
                self.exhausted = true;
            }
            if self.exhausted {
                break;
            }
            let Some(next) = self.peek() else {
                self.exhausted = true;
                break;
            };
            if !self.candidate_set.contains(next.text()) {
                break;
            }
        }
        true
    }

    fn peek(&mut self) -> Option<CandidatePtr> {
        if self.exhausted {
            return None;
        }
        if self.cache.is_none() {
            self.cache = self.source.peek();
        }
        self.cache.clone()
    }

    fn exhausted(&self) -> bool {
        self.exhausted
    }

    fn set_exhausted(&mut self, exhausted: bool) {
        self.exhausted = exhausted;
        if exhausted {
            self.source.set_exhausted(true);
        }
    }
}

type ReplenishFn = Box<dyn FnMut(&mut VecDeque<CandidatePtr>) -> bool + Send>;

/// 预取翻译，同 C++ `PrefetchTranslation`：`Replenish` 填充本地队列后，
/// 先消费队列再向源流要候选。
pub struct PrefetchTranslation {
    source: Box<dyn Translation>,
    cache: VecDeque<CandidatePtr>,
    exhausted: bool,
    replenish: Option<ReplenishFn>,
}

impl PrefetchTranslation {
    pub fn new(source: Box<dyn Translation>) -> Self {
        let exhausted = source.exhausted();
        Self {
            source,
            cache: VecDeque::new(),
            exhausted,
            replenish: None,
        }
    }

    pub fn with_replenisher(
        source: Box<dyn Translation>,
        replenish: impl FnMut(&mut VecDeque<CandidatePtr>) -> bool + Send + 'static,
    ) -> Self {
        let exhausted = source.exhausted();
        Self {
            source,
            cache: VecDeque::new(),
            exhausted,
            replenish: Some(Box::new(replenish)),
        }
    }

    fn replenish(&mut self) -> bool {
        let Some(replenish) = self.replenish.as_mut() else {
            return false;
        };
        replenish(&mut self.cache)
    }
}

impl Translation for PrefetchTranslation {
    fn next(&mut self) -> bool {
        if self.exhausted {
            return false;
        }
        if !self.cache.is_empty() {
            self.cache.pop_front();
        } else {
            self.source.next();
        }
        if self.cache.is_empty() && self.source.exhausted() {
            self.exhausted = true;
        }
        true
    }

    fn peek(&mut self) -> Option<CandidatePtr> {
        if self.exhausted {
            return None;
        }
        if !self.cache.is_empty() || self.replenish() {
            self.cache.front().cloned()
        } else {
            self.source.peek()
        }
    }

    fn exhausted(&self) -> bool {
        self.exhausted
    }

    fn set_exhausted(&mut self, exhausted: bool) {
        self.exhausted = exhausted;
        if exhausted {
            self.source.set_exhausted(true);
        }
    }
}

/// 懒去重过滤，同 C++ `UniquifiedTranslation`（CacheTranslation + Uniquify）：
/// 菜单拉到的窗口里，重复文本被吸收进前一个候选（C++ 原地包成
/// `UniquifiedCandidate`），遇到第一个不重复即停。`provided` 对应 C++
/// `Menu::candidates_` 的文本集合。
pub struct UniquifiedTranslation {
    source: Box<dyn Translation>,
    cache: Option<CandidatePtr>,
    /// 已供给候选（同 C++ `Menu::candidates_`），下标即菜单槽位。
    provided: Vec<CandidatePtr>,
    /// 待菜单写回的合并补丁。
    pending: Vec<(usize, CandidatePtr)>,
}

impl UniquifiedTranslation {
    pub fn new(source: Box<dyn Translation>) -> Self {
        let mut result = Self {
            source,
            cache: None,
            provided: Vec::new(),
            pending: Vec::new(),
        };
        result.uniquify();
        result
    }

    /// 同 C++ `Uniquify`：填缓存；文本已供给过则合并进前一个同文本候选
    /// （原地包成 `UniquifiedCandidate`）并消费重复，直到第一个不重复。
    fn uniquify(&mut self) {
        loop {
            if self.cache.is_none() {
                self.cache = self.source.peek();
                if self.cache.is_none() {
                    return;
                }
            }
            let text = self
                .cache
                .as_ref()
                .map(|candidate| candidate.text().to_string())
                .unwrap_or_default();
            let Some(index) = self.provided.iter().position(|c| c.text() == text) else {
                if let Some(candidate) = self.cache.take() {
                    self.provided.push(candidate);
                }
                return;
            };
            let Some(duplicate) = self.cache.take() else {
                return;
            };
            let merged = Self::merge(self.provided[index].clone(), duplicate);
            self.provided[index] = merged.clone();
            self.pending.push((index, merged));
            self.source.next();
            self.cache = None;
        }
    }

    /// 同 C++：重复候选 Append 进前一个同文本候选；二次合并从 items 重建。
    fn merge(previous: CandidatePtr, duplicate: CandidatePtr) -> CandidatePtr {
        let mut items: Vec<CandidatePtr> = Vec::new();
        if let Some(uniquified) = previous.as_any().downcast_ref::<UniquifiedCandidate>() {
            items.extend(uniquified.items().iter().cloned());
        } else {
            items.push(previous);
        }
        items.push(duplicate);
        let mut merged = UniquifiedCandidate::new(items[0].clone(), "uniquified");
        for item in items.iter().skip(1) {
            merged.append(item.clone());
        }
        std::sync::Arc::new(merged)
    }
}

impl Translation for UniquifiedTranslation {
    fn next(&mut self) -> bool {
        self.source.next();
        self.cache = None;
        self.uniquify();
        !self.exhausted()
    }

    fn peek(&mut self) -> Option<CandidatePtr> {
        // 同 `CacheTranslation::Peek`：只填缓存，不做重复检查。
        if self.cache.is_none() && !self.source.exhausted() {
            self.cache = self.source.peek();
        }
        self.cache.clone()
    }

    fn exhausted(&self) -> bool {
        self.cache.is_none() && self.source.exhausted()
    }

    fn set_exhausted(&mut self, exhausted: bool) {
        if exhausted {
            self.source.set_exhausted(true);
        }
    }

    fn take_replacements(&mut self) -> Vec<(usize, CandidatePtr)> {
        std::mem::take(&mut self.pending)
    }

    fn take_uniquified_source(&mut self) -> Option<Box<dyn Translation>> {
        Some(std::mem::replace(
            &mut self.source,
            Box::new(UniqueTranslation::new(None)),
        ))
    }
}
