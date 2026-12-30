//! Engine。
//!
//! 当前支持 `engine/processors` 列表、`when` 条件与 Processor 调用；
//! Segmentor/Translator/Filter 管道随后续测试补齐。

use std::collections::BTreeMap;
use std::sync::Arc;

use config::{Config, ConfigItem};

use crate::candidate::CandidatePtr;
use crate::condition::condition_matches;
use crate::context::Context;
use crate::filter::Filter;
use crate::key_event::KeyEvent;
use crate::menu::Menu;
use crate::processor::{ProcessResult, Processor};
use crate::schema::Schema;
use crate::segmentation::Segmentation;
use crate::segmentor::Segmentor;
use crate::translation::{Translation, UnionTranslation};
use crate::translator::Translator;

pub type ProcessorFactory = Arc<dyn Fn() -> Box<dyn Processor> + Send + Sync>;
pub type SegmentorFactory = Arc<dyn Fn() -> Box<dyn Segmentor> + Send + Sync>;
/// 无命名空间的兼容工厂：注册名是完整 prescription（可含 `@`）。
pub type TranslatorFactory = Arc<dyn Fn() -> Box<dyn Translator> + Send + Sync>;
/// 按 `klass` 注册，
/// 创建时把解析出的 namespace 交给工厂，工厂据此读取 `{namespace}/*` 配置。
pub type TranslatorTicketFactory = Arc<dyn Fn(&str) -> Box<dyn Translator> + Send + Sync>;
pub type FilterFactory = Arc<dyn Fn() -> Box<dyn Filter> + Send + Sync>;

struct ProcessorSpec {
    name: String,
    when: Option<ConfigItem>,
}

pub struct Engine {
    schema: Schema,
    context: Context,
    processor_factories: BTreeMap<String, ProcessorFactory>,
    processors: Vec<ProcessorSpec>,
    processor_instances: Vec<Option<Box<dyn Processor>>>,
    post_processors: Vec<ProcessorSpec>,
    post_processor_instances: Vec<Option<Box<dyn Processor>>>,
    segmentor_factories: BTreeMap<String, SegmentorFactory>,
    segmentors: Vec<ProcessorSpec>,
    segmentor_instances: Vec<Option<Box<dyn Segmentor>>>,
    translator_factories: BTreeMap<String, TranslatorFactory>,
    /// 按 `klass` 注册的 namespace-aware 工厂。
    translator_ticket_factories: BTreeMap<String, TranslatorTicketFactory>,
    translators: Vec<ProcessorSpec>,
    translator_instances: Vec<Option<Box<dyn Translator>>>,
    filter_factories: BTreeMap<String, FilterFactory>,
    filters: Vec<ProcessorSpec>,
    filter_instances: Vec<Option<Box<dyn Filter>>>,
    /// 已同步到组合的 Context `update_serial`。
    composed_update_serial: u64,
    /// 最近一次 `process_key` 是否重组过组合（光标导航等不改输入
    /// 的按键经 update 触发；Session 据此刷新 context 菜单镜像）。
    last_key_recomposed: bool,
    /// 最近一次 `compose` 是否新翻译过段（重建了段菜单；保留段的
    /// 懒链可能已被会话管线掏空，Session 据此判断镜像是否可信）。
    last_compose_retranslated: bool,
    /// 最近一次提交上屏的文本。
    last_committed: String,
    commit_serial: u64,
}

impl Default for Engine {
    fn default() -> Self {
        Self {
            schema: Schema::new(),
            context: Context::new(),
            processor_factories: BTreeMap::new(),
            processors: Vec::new(),
            processor_instances: Vec::new(),
            post_processors: Vec::new(),
            post_processor_instances: Vec::new(),
            segmentor_factories: BTreeMap::new(),
            segmentors: Vec::new(),
            segmentor_instances: Vec::new(),
            translator_factories: BTreeMap::new(),
            translator_ticket_factories: BTreeMap::new(),
            translators: Vec::new(),
            translator_instances: Vec::new(),
            filter_factories: BTreeMap::new(),
            filters: Vec::new(),
            filter_instances: Vec::new(),
            last_key_recomposed: false,
            last_compose_retranslated: false,
            composed_update_serial: 0,
            last_committed: String::new(),
            commit_serial: 0,
        }
    }
}

impl Engine {
    pub fn create() -> Self {
        Self::default()
    }

    pub fn schema(&self) -> &Schema {
        &self.schema
    }

    pub fn schema_mut(&mut self) -> &mut Schema {
        &mut self.schema
    }

    pub fn context(&self) -> &Context {
        &self.context
    }

    pub fn context_mut(&mut self) -> &mut Context {
        &mut self.context
    }

    /// 同时借用真实上下文与方案配置，避免调用方为拆借用而整份克隆配置。
    pub fn with_context_and_config<R>(&mut self, f: impl FnOnce(&mut Context, &Config) -> R) -> R {
        f(&mut self.context, self.schema.config())
    }

    /// 引擎实际装配的翻译器里是否有指定类。
    ///
    /// 方案未声明 `engine` 段时引擎会补默认 `script_translator`（见
    /// `apply_schema`），宿主必须以引擎的实际装配为准，不能自己解析配置。
    pub fn has_translator_class(&self, klass: &str) -> bool {
        self.translators.iter().any(|spec| {
            let (name, _) = crate::ticket::prescription_parts(&spec.name, "translator");
            name == klass
        })
    }

    pub fn register_processor(&mut self, name: impl Into<String>, factory: ProcessorFactory) {
        self.processor_factories.insert(name.into(), factory);
    }

    pub fn register_segmentor(&mut self, name: impl Into<String>, factory: SegmentorFactory) {
        self.segmentor_factories.insert(name.into(), factory);
    }

    pub fn register_translator(&mut self, name: impl Into<String>, factory: TranslatorFactory) {
        self.translator_factories.insert(name.into(), factory);
    }

    /// 按 `klass` 注册 namespace-aware 工厂。
    /// 与 [`Engine::register_translator`] 并存：装配时优先匹配完整名，
    /// 未命中再按 `klass` 用本表并传入 namespace。
    pub fn register_translator_ticket(
        &mut self,
        klass: impl Into<String>,
        factory: TranslatorTicketFactory,
    ) {
        self.translator_ticket_factories
            .insert(klass.into(), factory);
    }

    /// 按 spec 解析 prescription 并创建 translator 实例。
    /// 优先按完整名查兼容工厂；否则按 `klass` 查 ticket 工厂并传 namespace。
    fn create_translator(&self, spec: &ProcessorSpec) -> Option<Box<dyn Translator>> {
        if let Some(factory) = self.translator_factories.get(&spec.name) {
            return Some(factory());
        }
        let (klass, name_space) = crate::ticket::prescription_parts(&spec.name, "translator");
        let factory = self.translator_ticket_factories.get(klass)?;
        Some(factory(name_space))
    }

    pub fn register_filter(&mut self, name: impl Into<String>, factory: FilterFactory) {
        self.filter_factories.insert(name.into(), factory);
    }

    fn read_specs(&self, path: &str) -> Vec<ProcessorSpec> {
        let Some(list) = self.schema.config().get_list(path) else {
            return Vec::new();
        };
        let mut specs = Vec::new();
        for item in list.iter() {
            if let Some(name) = item.as_value().and_then(|value| value.as_str()) {
                specs.push(ProcessorSpec {
                    name: name.to_string(),
                    when: None,
                });
                continue;
            }
            let Some(map) = item.as_map() else {
                continue;
            };
            let Some(name) = map.get_value("name").and_then(|v| v.as_str()) else {
                continue;
            };
            specs.push(ProcessorSpec {
                name: name.to_string(),
                when: map.get("when").cloned(),
            });
        }
        specs
    }

    /// 重新读取 schema config 的 `engine/processors` 与 `engine/segmentors`。
    pub fn apply_schema(&mut self) {
        // 只按 `engine/*` 声明
        // 创建组件；声明缺失即为空链。标准链仅用于无 schema 的简单会话。
        let has_schema_engine = self.schema.config().has_key("engine");
        self.processors = self.read_specs("engine/processors");
        if !has_schema_engine {
            self.processors = [
                "ascii_composer",
                "recognizer",
                "key_binder",
                "speller",
                "punctuator",
                "selector",
                "navigator",
                "express_editor",
            ]
            .into_iter()
            .map(|name| ProcessorSpec {
                name: name.to_string(),
                when: None,
            })
            .collect();
        }
        // 组件实例化时写入 `_auto_commit`：`express_editor` 为真、
        // `fluid_editor`/`fluency_editor` 为假。方案未声明编辑器组件时
        // 保持未设置。
        let mut auto_commit = None;
        for spec in &self.processors {
            match spec.name.split('@').next().unwrap_or(&spec.name) {
                "express_editor" => auto_commit = Some(true),
                "fluid_editor" | "fluency_editor" => auto_commit = Some(false),
                _ => {}
            }
        }
        if let Some(value) = auto_commit {
            self.context.set_option("_auto_commit", value);
        }
        self.processor_instances.clear();
        self.processor_instances
            .resize_with(self.processors.len(), || None);
        // C++ `ConcreteEngine::InitializeComponents` 恒定创建 `shape_processor`
        // 作为后处理器（不读取 schema 的 `engine/post_processors`）。
        self.post_processors = vec![ProcessorSpec {
            name: "shape".to_string(),
            when: None,
        }];
        self.post_processor_instances.clear();
        self.post_processor_instances
            .resize_with(self.post_processors.len(), || None);
        self.segmentors = self.read_specs("engine/segmentors");
        // 组件实例与参考实现一致：方案确定后只创建一次，按键不再重建。
        self.segmentor_instances.clear();
        self.segmentor_instances
            .resize_with(self.segmentors.len(), || None);
        self.translators = self.read_specs("engine/translators");
        self.translator_instances.clear();
        self.translator_instances
            .resize_with(self.translators.len(), || None);
        self.filters = self.read_specs("engine/filters");
        // Filter 实例是持久组件，方案确定后只创建一次。
        self.filter_instances.clear();
        self.filter_instances
            .resize_with(self.filters.len(), || None);
        // 无 schema 翻译器声明的简单会话使用标准 script_translator（同
        // `ConcreteEngine` 的默认组件组）。
        if self.translators.is_empty() && !has_schema_engine {
            self.translators = vec![ProcessorSpec {
                name: "script_translator".to_string(),
                when: None,
            }];
            self.translator_instances.clear();
            self.translator_instances
                .resize_with(self.translators.len(), || None);
        }
    }

    /// 设置输入并立即运行原生组合生命周期。
    pub fn set_input(&mut self, input: impl Into<String>) {
        self.context.set_input(input);
        self.compose();
    }

    /// 原生组合生命周期入口：`Compose → CalculateSegmentation → TranslateSegments`。
    ///
    /// 保留同前缀的已有段（含菜单与选中状态）；caret 落在已确认位置且后面
    /// 仍有输入时，多翻译 caret 后的一段；只为未翻译段建菜单。
    pub fn compose(&mut self) {
        let input = self.context.input().to_string();
        let caret_pos = self.context.caret_pos();
        self.last_compose_retranslated = false;
        // 保留旧组合的段（`ConcreteEngine::CalculateSegmentation` 复用
        // `composition()` 而非新建 Segmentation）。
        let mut segmentation = std::mem::take(&mut self.context.composition_inner());
        // 已确认段复用旧组合；caret 不在末尾
        // 且恰好落在已确认位置时，多翻译 caret 后的一段。
        let active_input = if caret_pos < input.len() {
            input.get(..caret_pos).unwrap_or(&input).to_string()
        } else {
            input.clone()
        };
        segmentation.reset(&active_input);
        if caret_pos < input.len() && caret_pos == segmentation.get_confirmed_position() {
            segmentation.reset(&input);
        }
        self.calculate_segmentation(&mut segmentation);
        self.translate_segments(&mut segmentation);
        // 段菜单写回组合（写回后再 set_composition，避免 Segmentation 换身）。
        self.context.set_composition(segmentation);
        self.install_context_menu_fallback();
        self.composed_update_serial = self.context.update_serial();
    }

    /// 多轮计算分词，直到所有段分完。
    pub fn calculate_segmentation(&mut self, segmentation: &mut Segmentation) {
        // 多轮循环：未分完的段持续交给 segmentor。
        while !segmentation.has_finished_segmentation() {
            let start_pos = segmentation.get_current_start_position();
            for (index, spec) in self.segmentors.iter().enumerate() {
                if !condition_matches(spec.when.as_ref(), &self.context) {
                    continue;
                }
                let Some(factory) = self.segmentor_factories.get(&spec.name) else {
                    continue;
                };
                if self.segmentor_instances[index].is_none() {
                    self.segmentor_instances[index] = Some(factory());
                }
                let Some(segmentor) = self.segmentor_instances[index].as_mut() else {
                    continue;
                };
                if !segmentor.proceed(segmentation, &self.context) {
                    break;
                }
            }
            if start_pos == segmentation.get_current_end_position() {
                break;
            }
            if start_pos >= self.context.caret_pos() {
                break;
            }
            if !segmentation.has_finished_segmentation() {
                segmentation.forward();
            }
        }
        if segmentation
            .back()
            .is_some_and(|segment| !segment.has_tag("placeholder"))
        {
            segmentation.trim();
        }
        if segmentation
            .back()
            .is_some_and(|segment| segment.status >= crate::segmentation::SegmentStatus::Selected)
        {
            segmentation.forward();
        }
    }

    /// 按段惰性翻译，
    /// 只为尚未翻译（`status < Guess`）的段建菜单并挂 filter。
    pub fn translate_segments(&mut self, segmentation: &mut Segmentation) {
        let input = self.context.input().to_string();
        // 逐段建菜单，filter 懒挂入。
        for index in 0..segmentation.len() {
            if segmentation.segments()[index].status >= crate::segmentation::SegmentStatus::Guess {
                continue;
            }
            let segment_input = input
                .get(segmentation.segments()[index].start..segmentation.segments()[index].end)
                .unwrap_or("")
                .to_string();
            let mut menu = Menu::new();
            for (t_index, spec) in self.translators.iter().enumerate() {
                if !condition_matches(spec.when.as_ref(), &self.context) {
                    continue;
                }
                if self.translator_instances[t_index].is_none() {
                    self.translator_instances[t_index] = self.create_translator(spec);
                }
                let Some(translator) = self.translator_instances[t_index].as_mut() else {
                    continue;
                };
                let translation =
                    translator.translate_in(&segment_input, segmentation, &self.context);
                if let Some(prompt) = translator.take_prompt()
                    && let Some(segment) = segmentation.segments_mut().get_mut(index)
                {
                    segment.prompt = prompt;
                }
                if let Some(translation) = translation
                    && !translation.exhausted()
                {
                    // 非空翻译才挂入菜单。
                    menu.add_translation(translation);
                }
            }
            for (f_index, spec) in self.filters.iter().enumerate() {
                if !condition_matches(spec.when.as_ref(), &self.context) {
                    continue;
                }
                let Some(factory) = self.filter_factories.get(&spec.name) else {
                    continue;
                };
                if self.filter_instances[f_index].is_none() {
                    self.filter_instances[f_index] = Some(factory());
                }
                let Some(filter) = self.filter_instances[f_index].as_mut() else {
                    continue;
                };
                if filter.applies_to_segment(&segmentation.segments()[index]) {
                    menu.add_filter(filter.as_mut(), &input, &self.context);
                }
            }
            if let Some(segment) = segmentation.segments_mut().get_mut(index) {
                segment.status = crate::segmentation::SegmentStatus::Guess;
                segment.menu = Some(std::cell::RefCell::new(menu));
                segment.selected_index = 0;
                self.last_compose_retranslated = true;
            }
        }
    }

    /// 同步上下文更新驱动的重组：
    /// Processor 修改输入、清空组合或选项变化（`Context::set_option` 已按
    /// `OnOptionUpdate` 清掉未确认段）后，收尾执行一次原生组合。
    pub fn sync_composition(&mut self) -> bool {
        if self.context.update_serial() != self.composed_update_serial {
            self.compose();
            return true;
        }
        false
    }

    /// 宿主在宿主路径补发 update 后同步组合序号，避免下一键误触发重组合。
    pub fn mark_composed_update_serial(&mut self) {
        self.composed_update_serial = self.context.update_serial();
    }

    /// 最近一次 `process_key` 是否重组过组合。
    pub fn last_key_recomposed(&self) -> bool {
        self.last_key_recomposed
    }

    /// 最近一次 `compose` 是否新翻译过段（重建了段菜单）。
    pub fn last_compose_retranslated(&self) -> bool {
        self.last_compose_retranslated
    }

    /// 原生选择语义：`Context::Select` 状态 + `ConcreteEngine::OnSelect`
    /// （`Close → Confirm/Forward → Commit/Compose`）。
    pub fn select(&mut self, index: usize) -> bool {
        if !self.context.set_selected_candidate(index) {
            return false;
        }
        self.on_select();
        self.context.notify_select();
        self.sync_composition();
        true
    }

    /// `select` 的延后 select 通知版本：会话在提交收尾/预测刷新之后补发
    /// `notify_select`（C++ 通知顺序 `commit → update → update → select`）。
    pub fn select_deferred(&mut self, index: usize) -> bool {
        if !self.context.set_selected_candidate(index) {
            return false;
        }
        self.on_select();
        self.sync_composition();
        true
    }

    /// 按键选词走原生提交：候选按整串输入确认（保持旧键盘路径直接上屏）。
    pub fn select_covering_input(&mut self, index: usize) -> bool {
        if !self.select_covering_input_deferred(index) {
            return false;
        }
        self.context.notify_select();
        true
    }

    /// `select_covering_input` 的延后 select 通知版本：调用方在完成
    /// 预测刷新/学习收尾后自行 `notify_select`。
    pub fn select_covering_input_deferred(&mut self, index: usize) -> bool {
        if !self.context.set_selected_candidate_covering_input(index) {
            return false;
        }
        self.on_select();
        self.sync_composition();
        true
    }

    /// 原生确认语义：`Context::ConfirmCurrentSelection` + `OnSelect`。
    pub fn confirm_current_selection(&mut self) -> bool {
        if !self.context.mark_confirmed_selection() {
            return false;
        }
        self.on_select();
        self.context.notify_select();
        self.sync_composition();
        true
    }

    /// 截断部分候选、确认/前移分段，
    /// 到末尾按 `_auto_commit` 直接提交或继续留空段，否则推进 caret 并重组。
    fn on_select(&mut self) {
        let input_len = self.context.input().len();
        let end = {
            let Some(segment) = self.context.composition_mut().back_mut() else {
                return;
            };
            segment.close();
            let end = segment.end;
            if end == input_len {
                segment.status = crate::segmentation::SegmentStatus::Confirmed;
            }
            end
        };
        if end == input_len {
            if self.context.get_option("_auto_commit") {
                self.commit_composition();
            } else {
                self.context.composition_mut().forward();
            }
            return;
        }
        let reached_caret_pos = end >= self.context.caret_pos();
        self.context.composition_mut().forward();
        if reached_caret_pos {
            // C++ `Context::set_caret_pos` 无条件发 update（触发 `OnContextUpdate`
            // 重组）；此处位置必已变化，通知在 select 通知之前。
            self.context.set_caret_pos(input_len);
            self.context.notify_update();
        }
        self.compose();
    }

    /// 提交组合：按段写入提交历史、记录上屏文本、发 commit 通知后清空组合。
    pub fn commit_composition(&mut self) -> bool {
        if !self.context.is_composing() {
            return false;
        }
        let input = self.context.input().to_string();
        let mut records: Vec<(String, String)> = Vec::new();
        let mut last_index: Option<usize> = None;
        let mut end = 0usize;
        for segment in self.context.composition().segments() {
            if let Some(candidate) = segment.get_selected_candidate() {
                let candidate_type = candidate.candidate_type();
                if let Some(index) = last_index.filter(|&index| records[index].0 == candidate_type)
                {
                    records[index].1.push_str(candidate.text());
                } else {
                    records.push((candidate_type.to_string(), candidate.text().to_string()));
                    last_index = Some(records.len() - 1);
                }
                if segment.status >= crate::segmentation::SegmentStatus::Confirmed {
                    last_index = None;
                }
                end = candidate.end();
            } else {
                let text = input
                    .get(segment.start..segment.end)
                    .unwrap_or("")
                    .to_string();
                records.push(("raw".to_string(), text));
                end = segment.end;
            }
        }
        if input.len() > end {
            records.push((
                "raw".to_string(),
                input.get(end..).unwrap_or("").to_string(),
            ));
        }
        for (commit_type, text) in records {
            self.context.push_commit_record(commit_type, text);
        }
        self.last_committed = if self.context.get_option("dumb") {
            String::new()
        } else {
            let text = crate::composition::commit_text(self.context.composition());
            // C++ `Engine::OnCommit`: `FormatText`（全角形态转换）作用于上屏文本，
            // 提交历史保持原始文本。
            if self.context.get_option("full_shape") {
                crate::composition::format_full_shape(&text)
            } else {
                text
            }
        };
        self.commit_serial = self.commit_serial.wrapping_add(1);
        self.context
            .set_commit_notify_text(self.last_committed.clone());
        self.context.notify_commit();
        self.context.clear();
        self.composed_update_serial = self.context.update_serial();
        true
    }

    /// 最近一次提交文本。
    pub fn committed_text(&self) -> &str {
        &self.last_committed
    }

    pub fn commit_serial(&self) -> u64 {
        self.commit_serial
    }

    /// Session 影子管线兑底：末段菜单无候选时走整串翻译建 context 菜单
    /// （同 `set_input` 路径口径）；段菜单有候选时由 Session 侧
    /// `take_last_segment_translation` 搬运。
    fn install_context_menu_fallback(&mut self) {
        let input = self.context.input().to_string();
        let segment_menu_ready = self
            .context
            .composition()
            .segments()
            .last()
            .and_then(|segment| segment.menu.as_ref())
            .is_some_and(|cell| cell.borrow_mut().has_more());
        if segment_menu_ready {
            return;
        }
        let mut translations: Vec<Box<dyn Translation>> = Vec::new();
        for (index, spec) in self.translators.iter().enumerate() {
            if !condition_matches(spec.when.as_ref(), &self.context) {
                continue;
            }
            if self.translator_instances[index].is_none() {
                self.translator_instances[index] = self.create_translator(spec);
            }
            let Some(translator) = self.translator_instances[index].as_mut() else {
                continue;
            };
            if let Some(translation) =
                translator.translate_in(&input, self.context.composition(), &self.context)
            {
                translations.push(translation);
            }
        }
        let legacy_translation: Option<Box<dyn Translation>> = match translations.len() {
            0 => None,
            1 => translations.pop(),
            _ => {
                let mut union = UnionTranslation::new();
                for translation in translations {
                    union.add(translation);
                }
                Some(Box::new(union))
            }
        };
        let legacy_installed = match legacy_translation {
            Some(translation) => {
                let mut candidates: Vec<CandidatePtr> = Vec::new();
                let mut current = translation;
                for (f_index, spec) in self.filters.iter().enumerate() {
                    if !condition_matches(spec.when.as_ref(), &self.context) {
                        continue;
                    }
                    let Some(factory) = self.filter_factories.get(&spec.name) else {
                        continue;
                    };
                    if self.filter_instances[f_index].is_none() {
                        self.filter_instances[f_index] = Some(factory());
                    }
                    let Some(filter) = self.filter_instances[f_index].as_mut() else {
                        continue;
                    };
                    current =
                        filter.apply_with_context(current, &mut candidates, &input, &self.context);
                }
                let mut menu = Menu::new();
                menu.add_translation(current);
                if menu.prepare(1) > 0 {
                    self.context.set_menu(Some(menu));
                    true
                } else {
                    false
                }
            }
            None => false,
        };
        if !legacy_installed {
            self.context.clear_menu();
        }
    }

    pub fn process_key(&mut self, key: &KeyEvent) -> bool {
        self.process_key_impl(key, false)
    }

    /// 内部合成键。
    pub fn process_synthetic_key(&mut self, key: &KeyEvent) -> bool {
        self.process_key_impl(key, true)
    }

    fn process_key_impl(&mut self, key: &KeyEvent, synthetic: bool) -> bool {
        self.context.set_synthetic_key(synthetic);
        let result = self.process_key_inner(key);
        self.context.set_synthetic_key(false);
        // Processor 请求的确认选择走原生 `ConfirmCurrentSelection → OnSelect`。
        if self.context.take_pending_confirm_selection() {
            self.confirm_current_selection();
        }
        // 处理器改过输入/组合或选项后收尾重组。
        self.last_key_recomposed = self.sync_composition();
        result
    }

    fn process_key_inner(&mut self, key: &KeyEvent) -> bool {
        // 按引用传配置，不要每个按键都 clone 整份方案配置。
        // 拆开字段借用，让「读配置 + 改 context」能同时成立。
        let Engine {
            processors,
            processor_instances,
            processor_factories,
            post_processors,
            post_processor_instances,
            context,
            schema,
            ..
        } = self;
        let config = schema.config();
        for index in 0..processors.len() {
            let spec = &processors[index];
            if !condition_matches(spec.when.as_ref(), context) {
                continue;
            }
            if processor_instances[index].is_none() {
                let Some(factory) = processor_factories.get(&spec.name) else {
                    continue;
                };
                processor_instances[index] = Some(factory());
            }
            let Some(processor) = processor_instances[index].as_mut() else {
                continue;
            };
            let result = processor.process_key(key, context, config);
            match result {
                // 只跳出 processor 链，仍会跑 post_processors 并通知未处理键。
                ProcessResult::Rejected => break,
                ProcessResult::Accepted => return true,
                ProcessResult::Noop => {}
            }
        }
        for index in 0..post_processors.len() {
            let spec = &post_processors[index];
            if !condition_matches(spec.when.as_ref(), context) {
                continue;
            }
            if post_processor_instances[index].is_none() {
                let Some(factory) = processor_factories.get(&spec.name) else {
                    continue;
                };
                post_processor_instances[index] = Some(factory());
            }
            let Some(processor) = post_processor_instances[index].as_mut() else {
                continue;
            };
            let result = processor.process_key(key, context, config);
            match result {
                ProcessResult::Rejected => break,
                ProcessResult::Accepted => return true,
                ProcessResult::Noop => {}
            }
        }
        if !context.has_pending_commit_composition() {
            // `pending_select_index` 的候选选择/确认由 Session 在按键返回后
            // 结算（会发 commit/update/select 通知）；C++ 中这些通知发生在
            // 处理器内部、早于 ProcessKey 末尾的 unhandled_key，因此延后补发。
            if context.has_pending_select_index() {
                context.defer_unhandled_key(key);
            } else {
                context.notify_unhandled_key(key);
            }
        }
        false
    }
}
