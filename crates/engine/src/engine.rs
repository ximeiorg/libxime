//! Engine。
//!
//! 当前支持 `engine/processors` 列表、`when` 条件与 Processor 调用；
//! Segmentor/Translator/Filter 管道随后续测试补齐。

use std::collections::BTreeMap;
use std::sync::Arc;

use config::ConfigItem;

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
pub type TranslatorFactory = Arc<dyn Fn() -> Box<dyn Translator> + Send + Sync>;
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
    translators: Vec<ProcessorSpec>,
    translator_instances: Vec<Option<Box<dyn Translator>>>,
    filter_factories: BTreeMap<String, FilterFactory>,
    filters: Vec<ProcessorSpec>,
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
            translators: Vec::new(),
            translator_instances: Vec::new(),
            filter_factories: BTreeMap::new(),
            filters: Vec::new(),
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

    pub fn register_processor(&mut self, name: impl Into<String>, factory: ProcessorFactory) {
        self.processor_factories.insert(name.into(), factory);
    }

    pub fn register_segmentor(&mut self, name: impl Into<String>, factory: SegmentorFactory) {
        self.segmentor_factories.insert(name.into(), factory);
    }

    pub fn register_translator(&mut self, name: impl Into<String>, factory: TranslatorFactory) {
        self.translator_factories.insert(name.into(), factory);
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
        self.processors = self.read_specs("engine/processors");
        if self.processors.is_empty() {
            // 无 schema 的简单会话使用标准链；显式声明的列表严格按声明执行。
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
        self.processor_instances.clear();
        self.processor_instances
            .resize_with(self.processors.len(), || None);
        self.post_processors = self.read_specs("engine/post_processors");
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
    }

    /// 设置输入并运行启用的 Segmentor。
    pub fn set_input(&mut self, input: impl Into<String>) {
        let prof = std::env::var_os("XIME_PROFILE").is_some();
        let t_all = std::time::Instant::now();
        self.context.set_input(input);
        let mut segmentation = Segmentation::new();
        segmentation.reset(self.context.input());
        // `ConcreteEngine::CalculateSegmentation` 的多轮循环。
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
                let segmentor = self.segmentor_instances[index]
                    .as_mut()
                    .expect("segmentor instance");
                if !segmentor.proceed(&mut segmentation, &self.context) {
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
        let t_seg = t_all.elapsed();
        let input = self.context.input().to_string();
        let mut translations: Vec<Box<dyn Translation>> = Vec::new();
        for (index, spec) in self.translators.iter().enumerate() {
            if !condition_matches(spec.when.as_ref(), &self.context) {
                continue;
            }
            let Some(factory) = self.translator_factories.get(&spec.name) else {
                continue;
            };
            if self.translator_instances[index].is_none() {
                self.translator_instances[index] = Some(factory());
            }
            let translator = self.translator_instances[index]
                .as_mut()
                .expect("translator instance");
            if let Some(translation) = translator.translate_in(&input, &segmentation, &self.context)
            {
                translations.push(translation);
            }
        }
        if prof {
            eprintln!(
                "[engine] seg={:.3}ms translators={:.3}ms",
                t_seg.as_secs_f64() * 1000.0,
                t_all.elapsed().as_secs_f64() * 1000.0 - t_seg.as_secs_f64() * 1000.0
            );
        }
        self.context.set_composition(segmentation);
        let translation: Option<Box<dyn Translation>> = match translations.len() {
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
        if let Some(current) = translation {
            let mut candidates: Vec<CandidatePtr> = Vec::new();
            let mut current = current;
            for spec in &self.filters {
                if !condition_matches(spec.when.as_ref(), &self.context) {
                    continue;
                }
                let Some(factory) = self.filter_factories.get(&spec.name) else {
                    continue;
                };
                let mut filter = factory();
                current = filter.apply(current, &mut candidates);
            }
            let mut menu = Menu::new();
            menu.add_translation(current);
            if menu.prepare(1) > 0 {
                self.context.set_menu(Some(menu));
            } else {
                self.context.set_menu(None);
            }
        } else {
            self.context.set_menu(None);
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
            let result = processor_instances[index]
                .as_mut()
                .expect("processor instance")
                .process_key(key, context, config);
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
            let result = post_processor_instances[index]
                .as_mut()
                .expect("processor instance")
                .process_key(key, context, config);
            match result {
                ProcessResult::Rejected => break,
                ProcessResult::Accepted => return true,
                ProcessResult::Noop => {}
            }
        }
        context.notify_unhandled_key(key);
        false
    }
}
