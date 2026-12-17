//! Context。

use std::collections::BTreeSet;
use std::time::Instant;

use crate::key_event::KeyEvent;
use crate::menu::Menu;
use crate::segmentation::Segmentation;

#[derive(Clone, Debug)]
pub struct CommitRecord {
    pub text: String,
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
    input: String,
    caret_pos: usize,
    highlighted_index: usize,
    syllable_spans: Vec<(usize, usize)>,
    composition: Segmentation,
    menu: Option<Menu>,
    commit_history: Vec<CommitRecord>,
    chord: ChordState,
    /// Processor 请求 API 层上屏的文本与类型。
    pending_commit: Option<(String, String)>,
    pending_commit_input: Option<String>,
    /// 选中候选对应的词条编码；仅 `select_menu_candidate` 写入，用于上屏时学习。
    pending_commit_code: Option<String>,
    /// Processor 请求的翻页动作：-1 上一页，1 下一页。
    pending_page: Option<i32>,
    pending_schema_select: Option<String>,
    /// 当前候选页的全局起始索引；由 API 层在按键前写入。
    page_start: usize,
    unhandled_key_notifier: KeyEventNotifier,
    update_notifier: UpdateNotifier,
    select_notifier: SimpleNotifier,
    commit_notifier: SimpleNotifier,
    delete_notifier: SimpleNotifier,
    abort_notifier: SimpleNotifier,
    option_notifier: NamedNotifier,
    pending_synthetic_keys: Vec<(KeyEvent, Option<String>)>,
    synthetic_key: bool,
}

impl Context {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn connect_update(&mut self, callback: impl Fn(&Context) + Send + 'static) -> u64 {
        self.update_notifier.connect(Box::new(callback))
    }

    pub fn disconnect_update(&mut self, id: u64) {
        self.update_notifier.disconnect(id);
    }

    pub fn notify_update(&mut self) {
        let notifier = std::mem::take(&mut self.update_notifier);
        for (_, callback) in &notifier.callbacks {
            callback(self);
        }
        self.update_notifier = notifier;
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
        let notifier = std::mem::take(&mut self.select_notifier);
        for (_, callback) in &notifier.callbacks {
            callback(self);
        }
        self.select_notifier = notifier;
    }

    pub fn connect_commit(&mut self, callback: impl Fn(&Context) + Send + 'static) -> u64 {
        self.commit_notifier.connect(Box::new(callback))
    }

    pub fn disconnect_commit(&mut self, id: u64) {
        self.commit_notifier.disconnect(id);
    }

    pub fn notify_commit(&mut self) {
        let notifier = std::mem::take(&mut self.commit_notifier);
        for (_, callback) in &notifier.callbacks {
            callback(self);
        }
        self.commit_notifier = notifier;
    }

    pub fn connect_delete(&mut self, callback: impl Fn(&Context) + Send + 'static) -> u64 {
        self.delete_notifier.connect(Box::new(callback))
    }

    pub fn disconnect_delete(&mut self, id: u64) {
        self.delete_notifier.disconnect(id);
    }

    pub fn notify_delete(&mut self) {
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
        let notifier = std::mem::take(&mut self.option_notifier);
        for (_, callback) in &notifier.callbacks {
            callback(self, option);
        }
        self.option_notifier = notifier;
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
        let previous = self.options.contains(option);
        if value {
            self.options.insert(option.to_string());
        } else {
            self.options.remove(option);
        }
        if previous != value {
            self.notify_option(option);
        }
    }

    pub fn get_option(&self, option: &str) -> bool {
        self.options.contains(option)
    }

    /// 显式设置过的选项名集合（与 C++ `Context::options()` 同口径）。
    pub fn option_names(&self) -> &BTreeSet<String> {
        &self.options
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
        let input = input.into();
        // 同 C++ `PushInput`/`Clear` 口径：真正变化才通知；Session 重建时
        // 回写同值不重复触发。
        if input != self.input {
            self.input = input;
            self.caret_pos = self.input.chars().count();
            self.notify_update();
        }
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
        // C++ `Context::set_caret_pos` 不单独通知；caret 变化跟随
        // push/pop/delete 的更新。
        self.caret_pos = caret_pos.min(self.input.chars().count());
    }

    pub fn highlighted_index(&self) -> usize {
        self.highlighted_index
    }

    /// 当前输入的音节边界（字符下标），供编辑器按音节跳转。
    pub fn set_syllable_spans(&mut self, spans: Vec<(usize, usize)>) {
        self.syllable_spans = spans;
    }

    pub fn syllable_spans(&self) -> &[(usize, usize)] {
        &self.syllable_spans
    }

    /// 高亮候选；越界时钳到最后一个候选。
    pub fn highlight(&mut self, index: usize) -> bool {
        let count = self.menu.as_ref().map_or(0, Menu::candidate_count);
        if count == 0 {
            return false;
        }
        let index = index.min(count - 1);
        if index == self.highlighted_index {
            return false;
        }
        self.highlighted_index = index;
        self.notify_update();
        true
    }

    fn byte_index(&self, char_pos: usize) -> usize {
        self.input
            .char_indices()
            .nth(char_pos)
            .map_or(self.input.len(), |(index, _)| index)
    }

    pub fn append_input(&mut self, text: &str) {
        self.push_input(text);
    }

    pub fn push_input(&mut self, text: &str) {
        let index = self.byte_index(self.caret_pos);
        self.input.insert_str(index, text);
        self.caret_pos += text.chars().count();
        self.notify_update();
    }

    pub fn pop_input(&mut self, count: usize) -> bool {
        if self.caret_pos < count {
            return false;
        }
        let start = self.byte_index(self.caret_pos - count);
        let end = self.byte_index(self.caret_pos);
        self.input.replace_range(start..end, "");
        self.caret_pos -= count;
        self.notify_update();
        true
    }

    /// 删除光标之后的 `count` 个字符。
    pub fn delete_input(&mut self, count: usize) -> bool {
        let length = self.input.chars().count();
        if self.caret_pos + count > length {
            return false;
        }
        let start = self.byte_index(self.caret_pos);
        let end = self.byte_index(self.caret_pos + count);
        self.input.replace_range(start..end, "");
        self.notify_update();
        true
    }

    pub fn request_commit(&mut self, text: impl Into<String>, commit_type: &str) {
        self.pending_commit = Some((text.into(), commit_type.to_string()));
        self.pending_commit_code = None;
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
    }

    pub fn take_pending_commit(&mut self) -> Option<(String, String)> {
        self.pending_commit.take()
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
        true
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

    pub fn commit(&mut self, text: impl Into<String>) {
        self.commit_history.push(CommitRecord { text: text.into() });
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
        self.menu.is_some()
    }

    pub fn menu(&self) -> Option<&Menu> {
        self.menu.as_ref()
    }

    pub fn ensure_menu(&mut self) -> &mut Menu {
        self.menu.get_or_insert_with(Menu::new)
    }

    pub fn clear_menu(&mut self) {
        self.menu = None;
        // 菜单清空后“当前选中”也随之失效。下一次输入是一段新的组合，参考实现
        // 里选中项来自新组合段、默认是第一个候选；不归零的话，上一次用方向键
        // 选到第几个，下一次输入的首次候选就还是第几个。
        self.highlighted_index = 0;
    }

    pub fn menu_mut(&mut self) -> Option<&mut Menu> {
        self.menu.as_mut()
    }

    pub(crate) fn set_composition(&mut self, composition: Segmentation) {
        // C++ 侧组合由 Engine 原地改写，不发 update 通知。
        self.composition = composition;
    }

    /// 取出组合供 Engine 复用（保留已确认段与段上菜单）。
    pub(crate) fn composition_inner(&mut self) -> Segmentation {
        std::mem::take(&mut self.composition)
    }

    pub(crate) fn set_menu(&mut self, menu: Option<Menu>) {
        self.menu = menu;
    }
}
