//! Context。

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::time::Instant;

use crate::candidate::{SimpleCandidate, phrase_spans};
use crate::key_event::KeyEvent;
use crate::menu::Menu;
use crate::segmentation::{Segment, SegmentStatus, Segmentation};
use crate::spans::Spans;
use crate::translation::FifoTranslation;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CommitRecord {
    pub text: String,
    pub commit_type: String,
}

#[derive(Clone, Debug, Default)]
pub struct ChordState {
    pub pending_keycode: Option<u32>,
    pub pending_mapped: String,
    pub pending_native: String,
    pub pending_time: Option<Instant>,
    pub last_input_time: Option<Instant>,
}

type UnhandledKeyCallback = Box<dyn Fn(&Context, &KeyEvent) + Send>;
type UpdateCallback = Box<dyn Fn(&Context) + Send>;
type SimpleCallback = Box<dyn Fn(&Context) + Send>;
type NamedCallback = Box<dyn Fn(&Context, &str) + Send>;

#[derive(Default)]
struct SimpleNotifier {
    next_id: u64,
    callbacks: Vec<(u64, SimpleCallback)>,
}

impl SimpleNotifier {
    fn connect(&mut self, callback: SimpleCallback) -> u64 {
        self.next_id += 1;
        let id = self.next_id;
        self.callbacks.push((id, callback));
        id
    }

    fn disconnect(&mut self, id: u64) {
        self.callbacks.retain(|(callback_id, _)| *callback_id != id);
    }
}

#[derive(Default)]
struct NamedNotifier {
    next_id: u64,
    callbacks: Vec<(u64, NamedCallback)>,
}

impl NamedNotifier {
    fn connect(&mut self, callback: NamedCallback) -> u64 {
        self.next_id += 1;
        let id = self.next_id;
        self.callbacks.push((id, callback));
        id
    }

    fn disconnect(&mut self, id: u64) {
        self.callbacks.retain(|(callback_id, _)| *callback_id != id);
    }
}

#[derive(Default)]
struct UpdateNotifier {
    next_id: u64,
    callbacks: Vec<(u64, UpdateCallback)>,
}

impl UpdateNotifier {
    fn connect(&mut self, callback: UpdateCallback) -> u64 {
        self.next_id += 1;
        let id = self.next_id;
        self.callbacks.push((id, callback));
        id
    }

    fn disconnect(&mut self, id: u64) {
        self.callbacks.retain(|(callback_id, _)| *callback_id != id);
    }
}

#[derive(Default)]
struct KeyEventNotifier {
    next_id: u64,
    callbacks: Vec<(u64, UnhandledKeyCallback)>,
}

impl KeyEventNotifier {
    fn connect(&mut self, callback: UnhandledKeyCallback) -> u64 {
        self.next_id += 1;
        let id = self.next_id;
        self.callbacks.push((id, callback));
        id
    }

    fn disconnect(&mut self, id: u64) {
        self.callbacks.retain(|(callback_id, _)| *callback_id != id);
    }
}

#[derive(Default)]
pub struct Context {
    options: BTreeSet<String>,
    properties: BTreeMap<String, String>,
    input: String,
    caret_pos: usize,
    highlighted_index: usize,
    syllable_spans: Vec<(usize, usize)>,
    composition: Segmentation,
    menu: Option<Menu>,
    commit_history: Vec<CommitRecord>,
    chord: ChordState,
    /// 组合纪元：非追加式输入变化或选项变化时递增。
    composition_epoch: u64,
    /// Processor 请求 API 层上屏的文本与类型。
    pending_commit: Option<(String, String)>,
    pending_commit_input: Option<String>,
    /// 选中候选对应的词条编码；仅 `select_menu_candidate` 写入，用于上屏时学习。
    pending_commit_code: Option<String>,
    /// 本次提交是否来自「确认/选择候选」；只有它才会触发 select 通知，
    /// 原始上屏（Return / 标点直出等）对应参考实现的 `Context::Commit` 路径，不发 select。
    pending_commit_select: bool,
    /// 本次提交是否静默：直接落历史 + sink，不经 `Context::Commit`，
    /// 不发 commit/select 通知，也不学习/编码/刷新预测。
    pending_commit_silent: bool,
    pending_commit_composition: bool,
    pending_script_commit: bool,
    pending_sink_text: Option<String>,
    pending_delete_candidate: bool,
    pending_digit_separator_forward: bool,
    /// Processor 请求走 Engine 原生选择的候选下标；由 `select_menu_candidate` 写入。
    pending_select_index: Option<usize>,
    /// Processor 请求确认当前选择（select 通知效果）；由 Engine 在按键
    /// 收尾时执行 `OnSelect`。
    pending_confirm_selection: bool,
    /// Processor 请求的翻页动作：-1 上一页，1 下一页。
    pending_page: Option<i32>,
    pending_schema_select: Option<String>,
    /// 当前候选页的全局起始索引；由 API 层在按键前写入。
    page_start: usize,
    unhandled_key_notifier: KeyEventNotifier,
    update_notifier: UpdateNotifier,
    /// 每次 `notify_update` 递增；Engine 用它判断是否需要原生 `Compose`。
    update_serial: u64,
    /// 暂缓派发 update 监听者（输入变更后的组合/Lua 写入先完成再通知）。
    update_defer_depth: usize,
    pending_update_notifications: usize,
    select_notifier: SimpleNotifier,
    /// 每次 `notify_select` 递增（C++ `select_notifier` 的序号镜像，供
    /// `Navigator` 这类在构造时无法连接通知器的组件做 `OnSelect` 失效判断）。
    select_serial: u64,
    commit_notifier: SimpleNotifier,
    /// commit 通知期间供 Lua 读取的本次提交文本（对应 C++ Context 持有组合时的
    /// `GetCommitText()`；API 直接上屏路径在调用 notify_commit 前写入）。
    commit_notify_text: Option<String>,
    delete_notifier: SimpleNotifier,
    abort_notifier: SimpleNotifier,
    option_notifier: NamedNotifier,
    property_notifier: NamedNotifier,
    pending_synthetic_keys: Vec<(KeyEvent, Option<String>)>,
    synthetic_key: bool,
    /// 临时西文（inline ascii）轨道标记：C++ `AsciiComposer::is_inline_ascii_`。
    /// 放在 Context 上以复刻 C++ `OnContextUpdate` 回调的时序（更新通知期间
    /// 输入清空即退出临时西文并复位选项，且 option 通知先于该 update 记录）。
    inline_ascii_active: bool,
    /// 选中/确认候选后要补设的选项（C++ 在确认提交后同步 `set_option`）。
    pending_options_after_select: Vec<(String, bool)>,
    /// 待延后发出的未处理键（选中/确认候选结算拉在 engine 返回之后，
    /// 需保持 C++ 中「处理器内通知先于 unhandled_key」的顺序）。
    pending_unhandled_key: Option<KeyEvent>,
    /// `Speller::AutoSelectAtMaxCodeLength` 已在本键前置阶段触发自动上屏：
    /// C++ 同一 `if/else if` 会跳过本键的 `auto_clear: max_length/manual`
    /// 前置清理（该判断在处理器内，跨 Session 前置检查传一次性标记）。
    auto_selected_at_max_code: bool,
    /// 标点键 `PushInput`/重转后待重组完成的后续判定（C++ 在处理器内同步
    /// Compose 后立刻执行 `punctuation_is_translated` 分支）。
    pending_punctuator_key: Option<String>,
    /// 数字分隔符 `ConvertDigitSeparator` 已推入输入、待重组后判定
    /// `punct_number` 段是否翻译成功（值表示是否为 `commit` 模式）。
    pending_punctuator_digit_separator: Option<bool>,
    /// `PairPunct` 每个标点定义的交替奇偶（C++ `map<ConfigItem, int> oddness_`），
    /// 键为「形状 + 按键」。
    punct_pair_oddness: BTreeMap<String, i32>,
    /// 后处理器直接 sink 的提交文本（C++ `ShapeProcessor` 的 `engine_->sink()`）：
    /// 不发通知、不写提交历史、不清输入，仅追加到本键最终 `get_commit` 输出。
    pending_append_commit: String,
}

impl Context {
    pub fn new() -> Self {
        Self {
            composition_epoch: 1,
            ..Self::default()
        }
    }

    pub fn connect_update(&mut self, callback: impl Fn(&Context) + Send + 'static) -> u64 {
        self.update_notifier.connect(Box::new(callback))
    }

    pub fn disconnect_update(&mut self, id: u64) {
        self.update_notifier.disconnect(id);
    }

    pub fn notify_update(&mut self) {
        // 复刻 `AsciiComposer::OnContextUpdate`：临时西文态下输入被清空
        // （如 Escape 取消组合）时退出临时西文并关掉 `ascii_mode`。该回调在
        // C++ 中先于宿主侧 update 监听者执行，因此选项通知先于本次 update 记录。
        if self.inline_ascii_active && self.input.is_empty() {
            self.inline_ascii_active = false;
            self.set_option_without_refresh("ascii_mode", false);
        }
        self.update_serial = self.update_serial.wrapping_add(1);
        if self.update_defer_depth > 0 {
            self.pending_update_notifications += 1;
            return;
        }
        self.run_update_notifiers();
    }

    fn run_update_notifiers(&mut self) {
        let notifier = std::mem::take(&mut self.update_notifier);
        for (_, callback) in &notifier.callbacks {
            callback(self);
        }
        self.update_notifier = notifier;
    }

    /// 暂缓 update 监听者派发（按键处理期间组合/Lua 现场写入完成后再发）。
    pub fn begin_defer_updates(&mut self) {
        self.update_defer_depth += 1;
    }

    pub fn end_defer_updates(&mut self) {
        self.update_defer_depth = self.update_defer_depth.saturating_sub(1);
        if self.update_defer_depth == 0 {
            let pending = std::mem::take(&mut self.pending_update_notifications);
            for _ in 0..pending {
                self.run_update_notifiers();
            }
        }
    }

    /// 非 property 通知前先补发暂存的 update，保持「输入更新在前」的宿主可见顺序。
    fn flush_deferred_updates(&mut self) {
        if self.update_defer_depth > 0 {
            let pending = std::mem::take(&mut self.pending_update_notifications);
            for _ in 0..pending {
                self.run_update_notifiers();
            }
        }
    }

    /// 组合更新计数：每次 `notify_update` 递增。
    pub fn update_serial(&self) -> u64 {
        self.update_serial
    }

    pub fn clear_update_notifier(&mut self) {
        self.update_notifier.callbacks.clear();
    }

    pub fn connect_select(&mut self, callback: impl Fn(&Context) + Send + 'static) -> u64 {
        self.select_notifier.connect(Box::new(callback))
    }

    pub fn disconnect_select(&mut self, id: u64) {
        self.select_notifier.disconnect(id);
    }

    pub fn notify_select(&mut self) {
        self.flush_deferred_updates();
        self.select_serial = self.select_serial.wrapping_add(1);
        let notifier = std::mem::take(&mut self.select_notifier);
        for (_, callback) in &notifier.callbacks {
            callback(self);
        }
        self.select_notifier = notifier;
    }

    pub fn select_serial(&self) -> u64 {
        self.select_serial
    }

    pub fn connect_commit(&mut self, callback: impl Fn(&Context) + Send + 'static) -> u64 {
        self.commit_notifier.connect(Box::new(callback))
    }

    pub fn disconnect_commit(&mut self, id: u64) {
        self.commit_notifier.disconnect(id);
    }

    pub fn set_commit_notify_text(&mut self, text: impl Into<String>) {
        self.commit_notify_text = Some(text.into());
    }

    pub fn commit_notify_text(&self) -> Option<&str> {
        self.commit_notify_text.as_deref()
    }

    pub fn notify_commit(&mut self) {
        self.flush_deferred_updates();
        let notifier = std::mem::take(&mut self.commit_notifier);
        for (_, callback) in &notifier.callbacks {
            callback(self);
        }
        self.commit_notifier = notifier;
        self.commit_notify_text = None;
    }

    pub fn connect_delete(&mut self, callback: impl Fn(&Context) + Send + 'static) -> u64 {
        self.delete_notifier.connect(Box::new(callback))
    }

    pub fn disconnect_delete(&mut self, id: u64) {
        self.delete_notifier.disconnect(id);
    }

    pub fn notify_delete(&mut self) {
        self.flush_deferred_updates();
        let notifier = std::mem::take(&mut self.delete_notifier);
        for (_, callback) in &notifier.callbacks {
            callback(self);
        }
        self.delete_notifier = notifier;
    }

    pub fn connect_abort(&mut self, callback: impl Fn(&Context) + Send + 'static) -> u64 {
        self.abort_notifier.connect(Box::new(callback))
    }

    pub fn disconnect_abort(&mut self, id: u64) {
        self.abort_notifier.disconnect(id);
    }

    pub fn notify_abort(&mut self) {
        self.flush_deferred_updates();
        let notifier = std::mem::take(&mut self.abort_notifier);
        for (_, callback) in &notifier.callbacks {
            callback(self);
        }
        self.abort_notifier = notifier;
    }

    pub fn connect_option(&mut self, callback: impl Fn(&Context, &str) + Send + 'static) -> u64 {
        self.option_notifier.connect(Box::new(callback))
    }

    pub fn disconnect_option(&mut self, id: u64) {
        self.option_notifier.disconnect(id);
    }

    pub fn notify_option(&mut self, option: &str) {
        self.flush_deferred_updates();
        let notifier = std::mem::take(&mut self.option_notifier);
        for (_, callback) in &notifier.callbacks {
            callback(self, option);
        }
        self.option_notifier = notifier;
    }

    pub fn connect_property(&mut self, callback: impl Fn(&Context, &str) + Send + 'static) -> u64 {
        self.property_notifier.connect(Box::new(callback))
    }

    pub fn disconnect_property(&mut self, id: u64) {
        self.property_notifier.disconnect(id);
    }

    pub fn notify_property(&mut self, property: &str) {
        let notifier = std::mem::take(&mut self.property_notifier);
        for (_, callback) in &notifier.callbacks {
            callback(self, property);
        }
        self.property_notifier = notifier;
    }

    pub fn set_synthetic_key(&mut self, synthetic: bool) {
        self.synthetic_key = synthetic;
    }

    pub fn is_synthetic_key(&self) -> bool {
        self.synthetic_key
    }

    pub fn push_synthetic_key(&mut self, key: KeyEvent, fallback_text: Option<String>) {
        self.pending_synthetic_keys.push((key, fallback_text));
    }

    pub fn take_pending_synthetic_keys(&mut self) -> Vec<(KeyEvent, Option<String>)> {
        std::mem::take(&mut self.pending_synthetic_keys)
    }

    pub fn set_option(&mut self, option: &str, value: bool) {
        self.bump_composition_epoch();
        if value {
            self.options.insert(option.to_string());
        } else {
            self.options.remove(option);
        }
        // 不做值比较，每次写入都发 option 通知
        // （`Engine::OnOptionUpdate` 也无条件刷新未确认段）。切方案时
        // `InitializeOptions` 按 `switches[].reset` 回写选项，即使值没变也要
        // 让宿主/Lua 看到通知序列。
        if self.is_composing() {
            self.refresh_non_confirmed_composition();
        }
        self.notify_option(option);
    }

    pub fn get_option(&self, option: &str) -> bool {
        self.options.contains(option)
    }

    /// 与 [`Context::set_option`] 相同的选项记录与通知口径，但不刷新未确认段。
    /// Switcher 自有 Context 用：C++ 的未确认段刷新由 `ConcreteEngine` 对附加
    /// 引擎的 context 发起，独立 Switcher Context 设 `_fold_options` 不会触发。
    pub fn set_option_without_refresh(&mut self, option: &str, value: bool) {
        self.bump_composition_epoch();
        if value {
            self.options.insert(option.to_string());
        } else {
            self.options.remove(option);
        }
        self.notify_option(option);
    }

    pub fn set_property(&mut self, name: &str, value: &str) {
        self.properties.insert(name.to_string(), value.to_string());
        self.notify_property(name);
    }

    pub fn get_property(&self, name: &str) -> String {
        self.properties.get(name).cloned().unwrap_or_default()
    }

    pub fn properties(&self) -> &BTreeMap<String, String> {
        &self.properties
    }

    /// 显式设置过的选项名集合。
    pub fn option_names(&self) -> &BTreeSet<String> {
        &self.options
    }

    /// 只清理 `_` 开头的局部选项与属性。
    pub fn clear_transient_options(&mut self) {
        self.options.retain(|name| !name.starts_with('_'));
        self.properties.retain(|name, _| !name.starts_with('_'));
    }

    fn bump_composition_epoch(&mut self) {
        self.composition_epoch += 1;
    }

    pub fn composition_epoch(&self) -> u64 {
        self.composition_epoch
    }

    pub fn connect_unhandled_key(
        &mut self,
        callback: impl Fn(&Context, &KeyEvent) + Send + 'static,
    ) -> u64 {
        self.unhandled_key_notifier.connect(Box::new(callback))
    }

    pub fn disconnect_unhandled_key(&mut self, id: u64) {
        self.unhandled_key_notifier.disconnect(id);
    }

    pub fn clear_unhandled_key_notifier(&mut self) {
        self.unhandled_key_notifier.callbacks.clear();
    }

    pub fn notify_unhandled_key(&mut self, key: &KeyEvent) {
        self.flush_deferred_updates();
        let notifier = std::mem::take(&mut self.unhandled_key_notifier);
        for (_, callback) in &notifier.callbacks {
            callback(self, key);
        }
        self.unhandled_key_notifier = notifier;
    }

    /// 清空所有会话选项；切换 schema 时Engine。
    pub fn clear_options(&mut self) {
        self.options.clear();
    }

    pub fn set_input(&mut self, input: impl Into<String>) {
        let changed = self.set_input_deferred(input);
        if changed {
            self.notify_update();
        }
    }

    /// 写入输入但延后 update 通知，返回输入是否变化。
    /// 供 `Session` 在组合/翻译（Lua 现场写入属性等）完成后再发 update，
    /// 对齐参考实现 Engine 的 update 回调先于宿主通知者的顺序。
    pub fn set_input_deferred(&mut self, input: impl Into<String>) -> bool {
        let input = input.into();
        // 严格追加不算合成失效。
        if input.len() <= self.input.len() || !input.starts_with(self.input.as_str()) {
            self.bump_composition_epoch();
        }
        // 真正变化才通知；Session 重建时回写同值不重复触发。
        let changed = input != self.input;
        if changed {
            self.input = input;
        }
        self.caret_pos = self.input.len();
        changed
    }

    /// 与 C++ `Context::set_input` 同口径：无论值是否变化都发一次 update。
    /// `AsciiComposer` 的临时西文切换依赖这次通知触发重组。
    pub fn set_input_forced(&mut self, input: impl Into<String>) {
        let input = input.into();
        if input.len() <= self.input.len() || !input.starts_with(self.input.as_str()) {
            self.bump_composition_epoch();
        }
        self.input = input;
        self.caret_pos = self.input.len();
        self.notify_update();
    }

    pub fn input(&self) -> &str {
        &self.input
    }

    pub fn input_mut(&mut self) -> &mut String {
        &mut self.input
    }

    pub fn caret_pos(&self) -> usize {
        self.caret_pos
    }

    pub fn set_caret_pos(&mut self, caret_pos: usize) {
        // 位置按 UTF-8 字节计；为保持 Rust
        // 字符串边界安全，落在多字节字符内部时退到字符起点。
        let mut pos = caret_pos.min(self.input.len());
        while pos > 0 && !self.input.is_char_boundary(pos) {
            pos -= 1;
        }
        self.caret_pos = pos;
    }

    pub fn is_composing(&self) -> bool {
        !self.input.is_empty() || !self.composition.is_empty()
    }

    /// `Context::GetPreedit`：组合串、光标与选区的字节位置（soft_cursor 提示符）。
    pub fn get_preedit(&self) -> crate::composition::Preedit {
        let caret = if self.get_option("soft_cursor") {
            "\u{2038}"
        } else {
            ""
        };
        self.composition
            .get_preedit(&self.input, self.caret_pos, caret)
    }

    /// `Context::GetCommitText`：当前组合的提交预览（`dumb` 选项屏蔽）。
    pub fn get_commit_text(&self) -> String {
        if self.get_option("dumb") {
            String::new()
        } else {
            self.composition.get_commit_text()
        }
    }

    /// `Context::GetCandidatePreview`：当前输入按段拆成选中前/选中/选中后。
    pub fn get_candidate_preview(&self) -> crate::composition::CandidatePreview {
        self.composition.get_candidate_preview(&self.input)
    }

    pub fn get_selected_candidate(&self) -> Option<crate::candidate::CandidatePtr> {
        self.composition
            .back()
            .and_then(|segment| segment.get_selected_candidate())
    }

    pub fn highlighted_index(&self) -> usize {
        self.highlighted_index
    }

    /// 当前输入的音节边界（UTF-8 字节位置），供编辑器按音节跳转。
    pub fn set_syllable_spans(&mut self, spans: Vec<(usize, usize)>) {
        self.syllable_spans = spans;
    }

    pub fn syllable_spans(&self) -> &[(usize, usize)] {
        &self.syllable_spans
    }

    /// 当前组合的音节切分点，同 lua `CompositionReg::spans`：逐段取真实
    /// Phrase/Sentence 候选的 spans 与段起止；没有段时退到 Context 级菜单
    /// 当前高亮候选，再退回旧的 `syllable_spans` 兼容数据。
    pub fn spans(&self) -> Spans {
        let mut spans = Spans::new();
        let mut has_phrase_spans = false;
        for segment in self.composition.segments() {
            let mut segment_spans = Spans::new();
            if let Some(candidate) = segment.get_selected_candidate()
                && let Some(candidate_spans) = phrase_spans(Some(&candidate))
            {
                has_phrase_spans = true;
                segment_spans.add_spans(&candidate_spans);
            }
            if segment_spans.is_empty() {
                segment_spans.add_spans(&segment.spans);
            }
            segment_spans.add_span(segment.start, segment.end);
            spans.add_spans(&segment_spans);
        }
        if !has_phrase_spans
            && let Some(candidate) = self
                .menu
                .as_ref()
                .and_then(|menu| menu.candidate_at(self.highlighted_index))
            && let Some(candidate_spans) = phrase_spans(Some(&candidate))
        {
            has_phrase_spans = true;
            spans.add_spans(&candidate_spans);
        }
        if spans.is_empty() || (!has_phrase_spans && spans.count() <= 1) {
            for &(start, end) in &self.syllable_spans {
                spans.add_span(start, end);
            }
        }
        spans
    }

    /// 准备候选并返回当前可用候选数：优先 Context 菜单镜像（Session 搬运后
    /// 承载完整惰性翻译链），否则用末段段菜单（引擎直连路径）。
    pub fn prepare_menu(&mut self, requested: usize) -> usize {
        if let Some(menu) = self.menu.as_mut() {
            return menu.prepare(requested);
        }
        let Some(cell) = self
            .composition
            .segments()
            .last()
            .and_then(|segment| segment.menu.as_ref())
        else {
            return 0;
        };
        let mut menu = cell.borrow_mut();
        menu.prepare(requested)
    }

    /// 高亮候选（C++ `Context::Highlight`）：按末段菜单 `Prepare(index+1)`
    /// 取候选数并钳位；下标未变化不发 update。
    pub fn highlight(&mut self, index: usize) -> bool {
        let count = self.prepare_menu(index + 1);
        if count == 0 {
            return false;
        }
        let new_index = index.min(count - 1);
        let previous_index = self
            .composition
            .segments()
            .last()
            .map_or(self.highlighted_index, |segment| segment.selected_index);
        self.highlighted_index = new_index;
        if previous_index == new_index {
            return false;
        }
        if let Some(segment) = self.composition.segments_mut().last_mut() {
            segment.selected_index = new_index;
        }
        self.notify_update();
        true
    }

    /// 仅移动高亮并同步末段选中下标，不发 update（处理器的纯视觉切换）。
    pub fn highlight_silent(&mut self, index: usize) -> bool {
        let count = self.prepare_menu(index + 1);
        if count == 0 {
            return false;
        }
        let index = index.min(count - 1);
        self.highlighted_index = index;
        if let Some(segment) = self.composition.segments_mut().last_mut() {
            segment.selected_index = index;
        }
        true
    }

    /// 直接改写会话高亮下标（不钳位、不发通知）。处理器已按段菜单自行
    /// 选定候选下标时同步镜像用。
    pub fn set_highlighted_index(&mut self, index: usize) {
        self.highlighted_index = index;
    }

    pub fn append_input(&mut self, text: &str) {
        self.push_input(text);
    }

    pub fn push_input(&mut self, text: &str) {
        let index = self.char_boundary_floor(self.caret_pos);
        self.input.insert_str(index, text);
        self.caret_pos = index + text.len();
        self.bump_composition_epoch();
        self.notify_update();
    }

    pub fn pop_input(&mut self, count: usize) -> bool {
        if self.caret_pos < count {
            return false;
        }
        let start = self.caret_pos - count;
        let end = self.caret_pos;
        if !self.input.is_char_boundary(start) || !self.input.is_char_boundary(end) {
            return false;
        }
        self.input.replace_range(start..end, "");
        self.caret_pos = start;
        self.bump_composition_epoch();
        self.notify_update();
        true
    }

    /// 删除光标之后的 `count` 个字节。
    pub fn delete_input(&mut self, count: usize) -> bool {
        let start = self.caret_pos;
        let end = self.caret_pos + count;
        if end > self.input.len() {
            return false;
        }
        if !self.input.is_char_boundary(start) || !self.input.is_char_boundary(end) {
            return false;
        }
        self.input.replace_range(start..end, "");
        self.bump_composition_epoch();
        self.notify_update();
        true
    }

    fn char_boundary_floor(&self, pos: usize) -> usize {
        let mut pos = pos.min(self.input.len());
        while pos > 0 && !self.input.is_char_boundary(pos) {
            pos -= 1;
        }
        pos
    }

    /// 清空输入与组合。
    pub fn clear(&mut self) {
        self.input.clear();
        self.caret_pos = 0;
        self.composition = Segmentation::default();
        // 组合清空后段与其菜单一并消失，会话级
        // 候选菜单（末段菜单的镜像）也要清掉，否则切方案后仍留着旧候选。
        self.menu = None;
        self.pending_select_index = None;
        self.highlighted_index = 0;
        self.pending_confirm_selection = false;
        self.bump_composition_epoch();
        self.notify_update();
    }

    pub fn abort_composition(&mut self) {
        self.clear();
        self.notify_abort();
    }

    /// 选中组合末段候选并更新状态（不通知）。
    ///
    /// 会话侧候选挂在 Context 菜单（段菜单只是引擎翻译的中间产物）；
    /// 指针落在 Context 菜单上时把它装入末段菜单，让原生 `Close/Confirm`
    /// 与提交历史看到同一份候选。
    pub fn set_selected_candidate(&mut self, index: usize) -> bool {
        self.set_selected_candidate_mode(index, false)
    }

    /// 按键选词语义（旧会话路径）：候选视为覆盖整串输入，随后由原生
    /// `OnSelect` 直接确认上屏（不保留部分选择的余段）。
    pub fn set_selected_candidate_covering_input(&mut self, index: usize) -> bool {
        self.set_selected_candidate_mode(index, true)
    }

    fn set_selected_candidate_mode(&mut self, index: usize, cover_input: bool) -> bool {
        let has_context_candidate = self
            .menu
            .as_mut()
            .and_then(|menu| menu.get_candidate_at(index))
            .is_some();
        if has_context_candidate {
            if !self.install_context_selection_menu(index, cover_input) {
                return false;
            }
        } else {
            let has_segment_candidate = self
                .composition
                .back()
                .and_then(|segment| segment.menu.as_ref())
                .is_some_and(|menu| menu.borrow_mut().get_candidate_at(index).is_some());
            if !has_segment_candidate {
                return false;
            }
        }
        if let Some(segment) = self.composition.back_mut() {
            segment.selected_index = index;
            segment.status = SegmentStatus::Selected;
            segment.refresh_spans();
        }
        self.highlighted_index = index;
        true
    }

    /// 把 Context 菜单的前 `index + 1` 个候选装入末段菜单（不存在组合时按整串
    /// 输入建立末段）。已有组合段保留其起止/状态，交由 `OnSelect` 截断与确认。
    fn install_context_selection_menu(&mut self, index: usize, cover_input: bool) -> bool {
        let input_len = self.input.len();
        let Some(context_menu) = self.menu.as_mut() else {
            return false;
        };
        let mut fifo = FifoTranslation::new();
        for current in 0..=index {
            let Some(candidate) = context_menu.get_candidate_at(current) else {
                return false;
            };
            // 宿主注入的候选默认 start/end 均为 0；装入组合段时按整串输入
            // 归一，避免 `Close/Commit` 把零长候选当成部分选择。
            let normalize = cover_input || (candidate.start() == candidate.end() && input_len > 0);
            if normalize {
                let mut normalized = SimpleCandidate::new(
                    candidate.candidate_type(),
                    if cover_input { 0 } else { candidate.start() },
                    input_len,
                    candidate.text(),
                );
                normalized.quality = candidate.quality();
                normalized.comment = candidate.comment();
                normalized.preedit = candidate.preedit();
                normalized.code = candidate.code().map(str::to_string);
                fifo.append(Arc::new(normalized));
            } else {
                fifo.append(candidate);
            }
        }
        let mut menu = Menu::new();
        menu.add_translation(Box::new(fifo));
        if menu.prepare(index + 1) <= index {
            return false;
        }
        if cover_input || self.composition.is_empty() {
            let mut composition = Segmentation::new();
            composition.reset(&self.input);
            let mut segment = Segment::new(0, input_len);
            segment.status = SegmentStatus::Guess;
            composition.segments_mut().push(segment);
            self.composition = composition;
        }
        let Some(segment) = self.composition.back_mut() else {
            return false;
        };
        segment.menu = Some(std::cell::RefCell::new(menu));
        true
    }

    /// 选中组合末段候选。
    pub fn select(&mut self, index: usize) -> bool {
        if !self.set_selected_candidate_mode(index, false) {
            return false;
        }
        self.notify_select();
        true
    }

    /// 删除候选（通知 Memory 等监听者）。
    pub fn delete_candidate(&mut self, index: usize) -> bool {
        let Some(segment) = self.composition.back() else {
            return false;
        };
        if segment.get_candidate_at(index).is_none() {
            return false;
        }
        if let Some(segment) = self.composition.back_mut() {
            segment.selected_index = index;
            segment.refresh_spans();
        }
        self.highlighted_index = index;
        self.notify_delete();
        true
    }

    pub fn delete_current_selection(&mut self) -> bool {
        let index = self
            .composition
            .back()
            .map_or(0, |segment| segment.selected_index);
        self.delete_candidate(index)
    }

    /// 确认当前选中的状态部分（不通知）。
    pub fn mark_confirmed_selection(&mut self) -> bool {
        let Some(segment) = self.composition.back_mut() else {
            return false;
        };
        segment.status = crate::segmentation::SegmentStatus::Selected;
        if segment.get_selected_candidate().is_none() && segment.end == segment.start {
            return false;
        }
        segment.refresh_spans();
        true
    }

    /// 确认当前选中候选。
    pub fn confirm_current_selection(&mut self) -> bool {
        if !self.mark_confirmed_selection() {
            return false;
        }
        self.notify_select();
        true
    }

    /// 编辑输入前标记之前的选中段。
    pub fn begin_editing(&mut self) {
        let segments = self.composition.segments_mut();
        for segment in segments.iter_mut().rev() {
            if segment.status > crate::segmentation::SegmentStatus::Selected {
                return;
            }
            if segment.status == crate::segmentation::SegmentStatus::Selected {
                segment.tags.insert("selected_before_editing".to_string());
                return;
            }
        }
    }

    pub fn reopen_previous_segment(&mut self) -> bool {
        if self.composition.trim() {
            let caret_pos = self.caret_pos;
            if let Some(segment) = self.composition.back_mut()
                && segment.status >= crate::segmentation::SegmentStatus::Selected
            {
                segment.reopen(caret_pos);
            }
            self.notify_update();
            return true;
        }
        false
    }

    pub fn clear_previous_segment(&mut self) -> bool {
        let Some(segment) = self.composition.back() else {
            return false;
        };
        let where_ = segment.start;
        if where_ >= self.input.len() {
            return false;
        }
        let mut pos = where_.min(self.input.len());
        while pos > 0 && !self.input.is_char_boundary(pos) {
            pos -= 1;
        }
        let input = self.input[..pos].to_string();
        self.set_input(input);
        true
    }

    pub fn reopen_previous_selection(&mut self) -> bool {
        // 从尾部向前找第一个选中段；遇到已确认段或编辑前选中段即失败。
        let mut target = None;
        for (i, segment) in self.composition.segments().iter().enumerate().rev() {
            if segment.status > crate::segmentation::SegmentStatus::Selected {
                return false;
            }
            if segment.status == crate::segmentation::SegmentStatus::Selected {
                if segment.has_tag("selected_before_editing") {
                    return false;
                }
                target = Some(i);
                break;
            }
        }
        let Some(target) = target else {
            return false;
        };
        while self.composition.len() > target + 1 {
            self.composition.pop_back();
        }
        let caret_pos = self.caret_pos;
        if let Some(segment) = self.composition.back_mut() {
            segment.reopen(caret_pos);
        }
        self.notify_update();
        true
    }

    pub fn clear_non_confirmed_composition(&mut self) -> bool {
        let mut reverted = false;
        while self
            .composition
            .back()
            .is_some_and(|segment| segment.status < crate::segmentation::SegmentStatus::Selected)
        {
            self.composition.pop_back();
            reverted = true;
        }
        if reverted {
            self.composition.forward();
        }
        reverted
    }

    pub fn refresh_non_confirmed_composition(&mut self) -> bool {
        if self.clear_non_confirmed_composition() {
            self.notify_update();
            return true;
        }
        false
    }

    pub fn request_commit(&mut self, text: impl Into<String>, commit_type: &str) {
        self.pending_commit = Some((text.into(), commit_type.to_string()));
        self.pending_commit_code = None;
        self.pending_commit_select = false;
        self.pending_commit_silent = false;
    }

    /// 确认选中候选后的提交请求（补 `select` 通知）。
    pub fn request_commit_selected(&mut self, text: impl Into<String>, commit_type: &str) {
        self.request_commit(text, commit_type);
        self.pending_commit_select = true;
    }

    pub fn request_commit_composition(&mut self) {
        self.pending_commit_composition = true;
    }

    pub fn take_pending_commit_composition(&mut self) -> bool {
        std::mem::take(&mut self.pending_commit_composition)
    }

    pub fn has_pending_commit_composition(&self) -> bool {
        self.pending_commit_composition
    }

    pub fn request_script_commit(&mut self) {
        self.pending_script_commit = true;
    }

    pub fn take_pending_script_commit(&mut self) -> bool {
        std::mem::take(&mut self.pending_script_commit)
    }

    pub fn request_sink_text(&mut self, text: impl Into<String>) {
        self.pending_sink_text = Some(text.into());
    }

    pub fn take_pending_sink_text(&mut self) -> Option<String> {
        self.pending_sink_text.take()
    }

    pub fn request_delete_candidate(&mut self) {
        self.pending_delete_candidate = true;
    }

    pub fn take_pending_delete_candidate(&mut self) -> bool {
        std::mem::take(&mut self.pending_delete_candidate)
    }

    pub fn request_digit_separator_forward(&mut self) {
        self.pending_digit_separator_forward = true;
    }

    pub fn take_pending_digit_separator_forward(&mut self) -> bool {
        std::mem::take(&mut self.pending_digit_separator_forward)
    }

    pub fn request_commit_with_input(
        &mut self,
        text: impl Into<String>,
        commit_type: &str,
        input: impl Into<String>,
    ) {
        self.pending_commit = Some((text.into(), commit_type.to_string()));
        self.pending_commit_input = Some(input.into());
        self.pending_commit_code = None;
        self.pending_commit_select = false;
        self.pending_commit_silent = false;
    }

    /// 静默提交请求（`AsciiComposer` 上屏等）。
    pub fn request_commit_silent(&mut self, text: impl Into<String>) {
        self.pending_commit = Some((text.into(), "raw".to_string()));
        self.pending_commit_input = None;
        self.pending_commit_code = None;
        self.pending_commit_select = false;
        self.pending_commit_silent = true;
    }

    pub fn take_pending_commit(&mut self) -> Option<(String, String)> {
        self.pending_commit.take()
    }

    pub fn has_pending_commit(&self) -> bool {
        self.pending_commit.is_some()
    }

    /// 取走本次提交的来源标记；`true` 表示应当补发 select 通知。
    pub fn take_pending_commit_select(&mut self) -> bool {
        std::mem::take(&mut self.pending_commit_select)
    }

    /// 取走本次提交是否 `Engine::CommitText` 静默口径的标记。
    pub fn take_pending_commit_silent(&mut self) -> bool {
        std::mem::take(&mut self.pending_commit_silent)
    }

    pub fn take_pending_commit_input(&mut self) -> Option<String> {
        self.pending_commit_input.take()
    }

    pub fn take_pending_commit_code(&mut self) -> Option<String> {
        self.pending_commit_code.take()
    }

    pub fn set_page_start(&mut self, page_start: usize) {
        self.page_start = page_start;
    }

    pub fn page_start(&self) -> usize {
        self.page_start
    }

    pub fn request_page(&mut self, delta: i32) {
        self.pending_page = Some(delta);
    }

    /// 请求切到指定方案（`select: .next` 表示方案列表里的下一个）。
    pub fn request_schema_select(&mut self, name: &str) {
        self.pending_schema_select = Some(name.to_string());
    }

    pub fn take_pending_schema_select(&mut self) -> Option<String> {
        self.pending_schema_select.take()
    }

    pub fn take_pending_page(&mut self) -> Option<i32> {
        self.pending_page.take()
    }

    /// 选中 Context 菜单中的候选；返回是否成功。
    pub fn select_menu_candidate(&mut self, index: usize) -> bool {
        let Some(candidate) = self
            .menu
            .as_mut()
            .and_then(|menu| menu.get_candidate_at(index))
        else {
            return false;
        };
        let text = candidate.text().to_string();
        let commit_type = candidate.candidate_type().to_string();
        let code = candidate.code().map(str::to_string);
        self.request_commit(text, &commit_type);
        self.pending_commit_code = code;
        self.pending_commit_select = true;
        self.pending_select_index = Some(index);
        true
    }

    /// 取走按键请求的候选选择下标（Session 收尾走 Engine 原生选择）。
    pub fn take_pending_select_index(&mut self) -> Option<usize> {
        self.pending_select_index.take()
    }

    pub fn has_pending_select_index(&self) -> bool {
        self.pending_select_index.is_some()
    }

    /// 临时西文轨道标记（`AsciiComposer::is_inline_ascii_` 的镜像）。
    pub fn set_inline_ascii_active(&mut self, active: bool) {
        self.inline_ascii_active = active;
    }

    pub fn inline_ascii_active(&self) -> bool {
        self.inline_ascii_active
    }

    /// 选中/确认候选结算之后补设的选项（C++ 在确认后同步 `set_option`）。
    pub fn request_option_after_select(&mut self, option: &str, value: bool) {
        self.pending_options_after_select
            .push((option.to_string(), value));
    }

    pub fn take_options_after_select(&mut self) -> Vec<(String, bool)> {
        std::mem::take(&mut self.pending_options_after_select)
    }

    /// 延后发出未处理键通知（见 `pending_unhandled_key`）。
    pub fn defer_unhandled_key(&mut self, key: &KeyEvent) {
        self.pending_unhandled_key = Some(*key);
    }

    pub fn take_pending_unhandled_key(&mut self) -> Option<KeyEvent> {
        self.pending_unhandled_key.take()
    }

    /// 标记 / 取走「本键已由 `AutoSelectAtMaxCodeLength` 自动上屏」一次性标记。
    pub fn set_auto_selected_at_max_code(&mut self, value: bool) {
        self.auto_selected_at_max_code = value;
    }

    pub fn take_auto_selected_at_max_code(&mut self) -> bool {
        std::mem::take(&mut self.auto_selected_at_max_code)
    }

    /// 标点处理器 `PushInput`/重转后的待执行判定。
    pub fn set_pending_punctuator_key(&mut self, key: &str) {
        self.pending_punctuator_key = Some(key.to_string());
    }

    pub fn take_pending_punctuator_key(&mut self) -> Option<String> {
        self.pending_punctuator_key.take()
    }

    /// 数字分隔符推入后待执行判定（`commit` 模式标记）。
    pub fn set_pending_punctuator_digit_separator(&mut self, commit: bool) {
        self.pending_punctuator_digit_separator = Some(commit);
    }

    pub fn take_pending_punctuator_digit_separator(&mut self) -> Option<bool> {
        self.pending_punctuator_digit_separator.take()
    }

    /// 追加后处理器直接 sink 的提交文本（见 `pending_append_commit`）。
    pub fn append_pending_append_commit(&mut self, text: &str) {
        self.pending_append_commit.push_str(text);
    }

    pub fn take_pending_append_commit(&mut self) -> String {
        std::mem::take(&mut self.pending_append_commit)
    }

    /// 取并翻转某个成对定义当前的奇偶值（C++ `PairPunct` 的 `oddness_`）。
    pub fn bump_punct_pair_oddness(&mut self, key: &str) -> i32 {
        let oddness = self.punct_pair_oddness.entry(key.to_string()).or_insert(0);
        let current = *oddness;
        *oddness = 1 - current;
        current
    }

    /// Processor 请求确认当前选择。
    pub fn request_confirm_selection(&mut self) {
        self.pending_confirm_selection = true;
    }

    /// 取走确认请求；由 Engine 在按键处理收尾时执行原生 `OnSelect`。
    pub fn take_pending_confirm_selection(&mut self) -> bool {
        std::mem::take(&mut self.pending_confirm_selection)
    }

    pub fn first_menu_candidate_text(&mut self) -> Option<String> {
        self.menu
            .as_mut()
            .and_then(|menu| menu.get_candidate_at(0))
            .map(|candidate| candidate.text().to_string())
    }

    pub fn commit_history(&self) -> &[CommitRecord] {
        &self.commit_history
    }

    /// 保留最多 20 条。
    pub fn push_commit_record(&mut self, commit_type: impl Into<String>, text: impl Into<String>) {
        self.commit_history.push(CommitRecord {
            text: text.into(),
            commit_type: commit_type.into(),
        });
        if self.commit_history.len() > 20 {
            self.commit_history.remove(0);
        }
    }

    /// 未处理 BackSpace/Return 时清空。
    pub fn clear_commit_history(&mut self) {
        self.commit_history.clear();
    }

    pub fn commit(&mut self, text: impl Into<String>) {
        self.push_commit_record("raw", text);
    }

    pub fn chord(&self) -> &ChordState {
        &self.chord
    }

    pub fn chord_mut(&mut self) -> &mut ChordState {
        &mut self.chord
    }

    pub fn composition_mut(&mut self) -> &mut Segmentation {
        &mut self.composition
    }

    pub fn clear_chord_prompt(&mut self) {
        self.composition
            .segments_mut()
            .retain(|segment| !segment.has_tag("chord_prompt"));
    }

    pub fn push_chord_prompt(&mut self, prompt: &str) {
        self.clear_chord_prompt();
        let mut segment = crate::segmentation::Segment::new(0, 0);
        segment.prompt = prompt.to_string();
        segment.tags.insert("chord_prompt".to_string());
        self.composition.segments_mut().push(segment);
    }

    pub fn composition(&self) -> &Segmentation {
        &self.composition
    }

    pub fn has_menu(&self) -> bool {
        if self.menu.is_some() {
            return true;
        }
        // 组合末段带非空菜单也算有候选
        // （引擎逐段翻译路径的段菜单）。
        self.composition
            .segments()
            .last()
            .and_then(|segment| segment.menu.as_ref())
            .is_some_and(|cell| !cell.borrow().empty())
    }

    pub fn menu(&self) -> Option<&Menu> {
        self.menu.as_ref()
    }

    pub fn ensure_menu(&mut self) -> &mut Menu {
        self.menu.get_or_insert_with(Menu::new)
    }

    pub fn clear_menu(&mut self) {
        self.menu = None;
        self.pending_select_index = None;
        // 菜单清空后“当前选中”也随之失效。下一次输入是一段新的组合，参考实现
        // 里选中项来自新组合段、默认是第一个候选；不归零的话，上一次用方向键
        // 选到第几个，下一次输入的首次候选就还是第几个。
        self.highlighted_index = 0;
    }

    pub fn menu_mut(&mut self) -> Option<&mut Menu> {
        self.menu.as_mut()
    }

    pub(crate) fn set_composition(&mut self, composition: Segmentation) {
        // 组合由 Engine 原地改写，不发 update 通知。
        self.composition = composition;
    }

    /// 取出组合供 Engine 复用（保留已确认段与段上菜单）。
    pub(crate) fn composition_inner(&mut self) -> Segmentation {
        std::mem::take(&mut self.composition)
    }

    pub(crate) fn set_menu(&mut self, menu: Option<Menu>) {
        self.menu = menu;
    }

    fn switcher_menu_from(candidates: &[crate::candidate::CandidatePtr]) -> Menu {
        let mut menu = Menu::new();
        let mut translation = FifoTranslation::new();
        for candidate in candidates {
            translation.append(candidate.clone());
        }
        menu.add_translation(Box::new(translation));
        menu
    }

    /// 方案切换器（Switcher）专用：把组合重置为单个 `0..0` 提示段，
    /// 并把候选同时装入上下文菜单与段菜单（对齐 C++ `Switcher::RefreshMenu`
    /// 与 `Context::GetPreedit` 的口径）。
    pub fn set_switcher_prompt(
        &mut self,
        prompt: &str,
        candidates: Vec<crate::candidate::CandidatePtr>,
    ) {
        self.input.clear();
        self.caret_pos = 0;
        self.highlighted_index = 0;
        self.pending_select_index = None;
        let mut segment = Segment::new(0, 0);
        segment.prompt = prompt.to_string();
        segment.menu = Some(std::cell::RefCell::new(Self::switcher_menu_from(
            &candidates,
        )));
        let mut composition = Segmentation::default();
        composition.segments_mut().push(segment);
        self.composition = composition;
        self.menu = Some(Self::switcher_menu_from(&candidates));
    }

    /// 方案切换器：仅替换候选（保留末段的选中下标/标签/提示，对齐
    /// C++ `Switcher::RefreshMenu` 在已有组合段上的行为）。
    pub fn replace_switcher_menu(&mut self, candidates: Vec<crate::candidate::CandidatePtr>) {
        self.menu = Some(Self::switcher_menu_from(&candidates));
        if let Some(segment) = self.composition.segments_mut().last_mut() {
            segment.menu = Some(std::cell::RefCell::new(Self::switcher_menu_from(
                &candidates,
            )));
        }
    }

    /// 方案切换器：直接设置末段选中下标（同 C++ `Context::Select` 的选中口径）。
    pub fn set_segment_selected_index(&mut self, index: usize) -> bool {
        let Some(segment) = self.composition.segments_mut().last_mut() else {
            return false;
        };
        segment.selected_index = index;
        true
    }
}
