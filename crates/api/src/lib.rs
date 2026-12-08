//! 进程内 API 层。
//!
//! C ABI 与 JNI 导出仍需在此基础上补齐；当前提供可测试的 SessionManager。

use std::collections::BTreeMap;
use std::path::Path;

use std::collections::BTreeSet;

use algo::syllabifier::Syllabifier;
use dict::dictionary::{DictCompiler, Dictionary, collect_char_codes};
use dict::user_dictionary::UserDictionary;
use engine::engine::Engine;
use engine::translation::Translation;
use engine::translator::Translator;
use plugin_correction::scoring::{CorrectionConfig, TapInfo};
use plugin_correction::translator::CorrectionTranslator;
use plugin_octagram::{GramDb, Octagram};
use plugin_predict::PredictEngine;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct XimeContext {
    pub candidates: Vec<String>,
    pub candidate_comments: Vec<String>,
    pub candidate_preedits: Vec<String>,
    pub composition: String,
    /// 带提示符（tips / closing_tips）的组合串，供界面显示。
    pub preedit: String,
    pub committed_text: String,
    pub has_menu: bool,
    pub caret_pos: usize,
    pub highlighted_candidate: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub struct HistoryTranslatorConfig {
    pub input: String,
    pub size: usize,
    pub quality: f64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommitRecord {
    pub text: String,
    pub commit_type: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct XimeStatus {
    pub is_composing: bool,
    pub schema_id: String,
    pub schema_name: String,
}

pub struct Session {
    engine: Engine,
    schema_id: String,
    schema_name: String,
    last_committed: Option<String>,
    /// 每次上屏递增；调用方靠它区分「新的一次上屏」和「还没变的上屏结果」。
    commit_serial: u64,
    page_size: usize,
    page_no: usize,
    translators: Vec<dict::translator::ScriptTranslator>,
    dictionaries: Vec<std::sync::Arc<Dictionary>>,
    simplifiers: Vec<(
        String,
        Vec<String>,
        gears::simplifier::Simplifier<gears::opencc::Opencc>,
    )>,
    option_state: BTreeMap<String, bool>,
    reverse: Option<storage::reverse::ReverseDb>,
    user_dict: Option<dict::user_dictionary::UserDictionary>,
    user_dict_enabled: bool,
    user_db_path: Option<std::path::PathBuf>,
    /// 常开的 LevelDB 句柄 + 写线程投递队列。
    ///
    /// 参考实现是「库一直开着、上屏时写」。但这里的 LevelDB 是单线程实现，
    /// 合并（compaction）跑在写路径里，十万条的用户库一次写就可能阻塞几百毫秒。
    /// 所以写入仍然落到同一个库，只是改由写线程执行，按键不等 I/O。
    user_db: Option<UserDbWriter>,
    /// 用户词典用文本后端（`db_class: tabledb`）而不是 LevelDB。
    user_db_tabledb: bool,
    lua_translators: Vec<plugin_lua::LuaTranslator>,
    lua_filters: Vec<plugin_lua::LuaFilter>,
    lua_runtimes: Vec<std::sync::Arc<std::sync::Mutex<plugin_lua::LuaRuntime>>>,
    correction: Option<CorrectionTranslator>,
    correction_taps: Vec<TapInfo>,
    predictor: Option<PredictEngine>,
    grammar: Option<Octagram>,
    commit_history: Vec<CommitRecord>,
    last_commit_type: Option<String>,
    prediction_iteration: i32,
    syllable_spans: Vec<(usize, usize)>,
    learned_entries: Vec<dict::user_dictionary::DictEntry>,
    chord_enabled: bool,
    /// schema 配置了 `ascii_composer/switch_key` 时，释放键需要透传给 Engine。
    ascii_switch_enabled: bool,
    /// `engine/translators` 声明 `table_translator` 时，词典按编码语义查询。
    table_translator: bool,
    /// `engine/translators` 声明 `t9_date_translator` 时的日期快捷码配置。
    t9_date: Option<plugin_t9::date_translator::DateTranslatorConfig>,
    /// `engine/filters` 声明 `t9_filter` 时转换候选 preedit。
    t9_filter: bool,
    t9_display_original_preedit: bool,
    /// 反查翻译器；`reverse_lookup_translator@ns` 可以有多个实例。
    reverse_lookups: Vec<gears::reverse_lookup::ReverseLookup>,
    reverse_lookup_filter: Option<gears::reverse_lookup::ReverseLookupFilter>,
    charset_filter: bool,
    single_char_filter: bool,
    /// `engine/filters` 声明 `uniquifier` 时合并同文本候选。
    uniquifier: bool,
    history_translator: Option<HistoryTranslatorConfig>,
    echo_translator: bool,
    switch_translator: bool,
    schema_list_translator: bool,
    schema_list: Vec<(String, String)>,
    enable_encoder: bool,
    encode_commit_history: bool,
    max_encode_phrase_length: usize,
}

impl Session {
    fn syllable_spans_for(&self, input: &str) -> Vec<(usize, usize)> {
        let bytes = input.as_bytes();
        let mut spans = Vec::new();
        let mut pos = 0;
        while pos < bytes.len() {
            let mut best = 0;
            for dictionary in &self.dictionaries {
                for (length, _) in dictionary.prism().common_prefix_search(&bytes[pos..]) {
                    if length > 0 && (best == 0 || length < best) {
                        best = length;
                    }
                }
            }
            if best == 0 {
                break;
            }
            spans.push((pos, pos + best));
            pos += best;
        }
        spans
    }

    /// 把 Engine 当前 composition 复制成可传给 translator 的轻量 Segmentation。
    fn segmentation_snapshot(&self, input: &str) -> engine::segmentation::Segmentation {
        let mut segmentation = engine::segmentation::Segmentation::new();
        segmentation.reset(input);
        for segment in self.engine.context().composition().segments() {
            let mut copy = engine::segmentation::Segment::new(segment.start, segment.end);
            copy.tags = segment.tags.clone();
            segmentation.segments_mut().push(copy);
        }
        segmentation
    }

    fn sentence_candidate(&self, input: &str) -> Option<(String, f64)> {
        if self.dictionaries.is_empty() || input.len() < 2 {
            return None;
        }
        if !self
            .engine
            .schema()
            .config()
            .get_bool("translator/enable_sentence")
            .unwrap_or(true)
        {
            return None;
        }
        let prism = self.dictionaries.first()?.prism();
        let mut syllabifier = Syllabifier::with_options("", true, false, None);
        let mut graph = engine::syllable::SyllableGraph::default();
        if syllabifier.build_syllable_graph(input, prism, &mut graph) == 0 {
            return None;
        }
        let max_homophones = self
            .translators
            .iter()
            .map(|translator| translator.max_homophones())
            .min()
            .unwrap_or(1)
            .max(1);
        let mut word_graph = engine::poet::WordGraph::new();
        for start in 0..input.len() {
            if !graph.vertices.contains_key(&start) {
                continue;
            }
            for dictionary in &self.dictionaries {
                let Some(buckets) = dictionary.lookup(&graph, start, None) else {
                    continue;
                };
                for (end, entries) in buckets {
                    if end <= start as i32 {
                        continue;
                    }
                    let target = word_graph
                        .entry(start as i32)
                        .or_default()
                        .entry(end)
                        .or_default();
                    for entry in entries.into_iter().take(max_homophones) {
                        target.push(engine::poet::PoetEntry {
                            text: entry.text,
                            weight: entry.weight,
                        });
                    }
                }
            }
        }
        let poet = engine::poet::Poet::new();
        // 与参考实现一致：造句时排除「一条词覆盖整句」。
        let sentence = poet.make_sentence_with_options(
            &word_graph,
            input.len(),
            self.grammar
                .as_ref()
                .map(|grammar| grammar as &dyn engine::poet::Grammar),
            true,
        )?;
        // `Poet::MakeSentence` 默认 `exclude_single_word`：单字不生成句候选。
        if sentence.word_lengths.len() <= 1 {
            return None;
        }
        (!sentence.text.is_empty()).then_some((sentence.text, sentence.weight))
    }

    /// 造句时附带的前缀词条：编码是输入的真前缀，按从长到短排列。
    fn prefix_entries(&self, input: &str) -> Vec<engine::candidate::CandidatePtr> {
        let mut out = Vec::new();
        let max_homophones = self
            .translators
            .iter()
            .map(|translator| translator.max_homophones())
            .min()
            .unwrap_or(1)
            .max(1);
        let boundaries: Vec<usize> = input
            .char_indices()
            .map(|(index, _)| index)
            .chain(std::iter::once(input.len()))
            .collect();
        for &end in boundaries.iter().rev().skip(1) {
            for dictionary in &self.dictionaries {
                for entry in dictionary
                    .lookup_words(&input[..end], false)
                    .into_iter()
                    .take(max_homophones)
                {
                    let candidate: engine::candidate::CandidatePtr = std::sync::Arc::new(
                        engine::candidate::SimpleCandidate::new(
                            "table",
                            0,
                            end,
                            entry.text.clone(),
                        )
                        .with_quality(entry.weight.exp()),
                    );
                    out.push(candidate);
                }
            }
        }
        out
    }

    pub fn set_input(&mut self, input: &str) {
        self.page_no = 0;
        // 重建候选前先清空旧菜单，否则候选会跨输入累积。
        self.engine.context_mut().clear_menu();
        if !input.is_empty()
            && let Some(predictor) = &mut self.predictor
        {
            predictor.clear();
        }
        self.engine.set_input(input);
        self.syllable_spans = self.syllable_spans_for(input);
        self.engine
            .context_mut()
            .set_syllable_spans(self.syllable_spans.clone());
        let segments = self.segmentation();
        for runtime in &self.lua_runtimes {
            if let Ok(runtime) = runtime.lock() {
                runtime.set_engine_segments(&segments);
                runtime.set_engine_spans(&self.syllable_spans);
            }
        }
        let lookup_input = input.split_once('`').map_or(input, |(prefix, _)| prefix);
        let translator_input: String = if lookup_input.chars().any(|ch| ('1'..='5').contains(&ch)) {
            lookup_input
                .chars()
                .filter(|ch| !('1'..='5').contains(ch))
                .collect()
        } else {
            lookup_input.to_string()
        };
        let mut collected: Vec<engine::candidate::CandidatePtr> = Vec::new();
        let segmentation = self.segmentation_snapshot(input);
        let enabled_simplifiers: Vec<usize> = self
            .simplifiers
            .iter()
            .enumerate()
            .filter(|(_, (option, tags, _))| {
                if !self.option_state.get(option).copied().unwrap_or(false) {
                    return false;
                }
                if tags.is_empty() || segmentation.is_empty() {
                    return true;
                }
                segmentation.segments().iter().any(|segment| {
                    segment.has_any_tag_in(&tags.iter().map(String::as_str).collect::<Vec<_>>())
                })
            })
            .map(|(index, _)| index)
            .collect();
        if self.schema_list_translator && input.is_empty() && !self.schema_list.is_empty() {
            let mut schemas: Vec<engine::candidate::CandidatePtr> = Vec::new();
            for (id, name) in &self.schema_list {
                schemas.push(std::sync::Arc::new(
                    engine::candidate::SimpleCandidate::new("schema", 0, 0, name.clone())
                        .with_code(id.clone())
                        .with_comment(if *id == self.schema_id {
                            "✓".to_string()
                        } else {
                            String::new()
                        }),
                ));
            }
            schemas.append(&mut collected);
            collected = schemas;
        }
        if self.switch_translator {
            let config = self.engine.schema().config().clone();
            let mut switches: Vec<engine::candidate::CandidatePtr> = Vec::new();
            if let Some(list) = config.get_list("switches") {
                for item in list.iter() {
                    let Some(map) = item.as_map() else {
                        continue;
                    };
                    let Some(name) = map.get_value("name").map(|value| value.to_string_value())
                    else {
                        let options = map.get("options").and_then(config::ConfigItem::as_list);
                        if let Some(options) = options {
                            for option in options.iter() {
                                let Some(option) =
                                    option.as_value().map(|value| value.to_string_value())
                                else {
                                    continue;
                                };
                                let enabled = self.engine.context().get_option(&option);
                                switches.push(std::sync::Arc::new(
                                    engine::candidate::SimpleCandidate::new(
                                        "switch",
                                        0,
                                        0,
                                        option.clone(),
                                    )
                                    .with_code(option)
                                    .with_comment(if enabled { "✓" } else { "" }),
                                ));
                            }
                        }
                        continue;
                    };
                    let states = map
                        .get("states")
                        .and_then(config::ConfigItem::as_list)
                        .map(|states| {
                            states
                                .iter()
                                .filter_map(|item| {
                                    item.as_value().map(|value| value.to_string_value())
                                })
                                .collect::<Vec<_>>()
                        })
                        .unwrap_or_default();
                    let current = self.engine.context().get_option(&name);
                    let index = usize::from(current).min(states.len().saturating_sub(1));
                    let text = states.get(index).cloned().unwrap_or_else(|| name.clone());
                    let next = states.get(1 - index).cloned().unwrap_or_default();
                    switches.push(std::sync::Arc::new(
                        engine::candidate::SimpleCandidate::new("switch", 0, 0, text)
                            .with_code(name)
                            .with_comment(if next.is_empty() {
                                String::new()
                            } else {
                                format!("→ {next}")
                            }),
                    ));
                }
            }
            if !switches.is_empty() {
                switches.append(&mut collected);
                collected = switches;
            }
        }
        for translator in &mut self.translators {
            if let Some(mut translation) =
                Translator::translate(translator, &translator_input, &segmentation)
            {
                while let Some(candidate) = translation.peek() {
                    let mut forms = Vec::new();
                    if enabled_simplifiers.is_empty() {
                        forms.push(candidate.clone());
                    } else {
                        for index in &enabled_simplifiers {
                            let simplifier = &mut self.simplifiers[*index].2;
                            if !simplifier.convert(&candidate, &mut forms) {
                                forms.push(candidate.clone());
                            }
                        }
                    }
                    collected.extend(forms);
                    translation.next();
                }
            }
        }
        if let Some(history) = &self.history_translator
            && !history.input.is_empty()
            && history.input == lookup_input
        {
            let mut history_candidates: Vec<engine::candidate::CandidatePtr> = Vec::new();
            for record in self.commit_history.iter().rev() {
                if record.commit_type == "thru" {
                    continue;
                }
                history_candidates.push(std::sync::Arc::new(
                    engine::candidate::SimpleCandidate::new(
                        &record.commit_type,
                        0,
                        lookup_input.chars().count(),
                        record.text.clone(),
                    )
                    .with_quality(history.quality),
                ));
                if history_candidates.len() >= history.size {
                    break;
                }
            }
            history_candidates.append(&mut collected);
            collected = history_candidates;
        }
        let mut user_candidates: Vec<engine::candidate::CandidatePtr> = Vec::new();
        let mut user_completions: Vec<engine::candidate::CandidatePtr> = Vec::new();
        let user_dict_allowed = self
            .translators
            .iter()
            .all(|translator| !translator.user_dict_disabled_for(lookup_input));
        if self.user_dict_enabled
            && user_dict_allowed
            && !lookup_input.is_empty()
            && let Some(user_dict) = &mut self.user_dict
        {
            for entry in user_dict.lookup_words(lookup_input, false) {
                user_candidates.push(std::sync::Arc::new(
                    engine::candidate::SimpleCandidate::new(
                        "user_dict",
                        0,
                        lookup_input.len(),
                        entry.text.clone(),
                    )
                    .with_code(entry.custom_code.clone())
                    .with_quality(entry.weight.exp() + 0.5),
                ));
            }
            // 用户词补全：排在反查之后、码表补全之前，条数按首轮搜索上限截断。
            for entry in user_dict.lookup_words(lookup_input, true) {
                if entry.custom_code == lookup_input {
                    continue;
                }
                if user_completions.len() >= USER_COMPLETION_LIMIT {
                    break;
                }
                user_completions.push(std::sync::Arc::new(
                    engine::candidate::SimpleCandidate::new(
                        "user_dict",
                        0,
                        lookup_input.len(),
                        entry.text,
                    )
                    .with_code(entry.custom_code)
                    .with_quality(entry.weight.exp() + 0.5),
                ));
            }
        }
        let had_candidates = !collected.is_empty();
        if let Some((text, weight)) = self.sentence_candidate(lookup_input) {
            let sentence = std::sync::Arc::new(
                engine::candidate::SimpleCandidate::new("sentence", 0, lookup_input.len(), text)
                    .with_quality(weight),
            );
            collected.push(sentence);
            // 参考实现的句式翻译还带出「比输入短的前缀词条」，只在没有码表候选时才有。
            if !had_candidates {
                collected.extend(self.prefix_entries(lookup_input));
            }
        }
        if self
            .engine
            .schema()
            .config()
            .get_bool("translator/sentence_over_completion")
            .unwrap_or(false)
            && collected
                .first()
                .is_some_and(|candidate| candidate.candidate_type() == "completion")
            && let Some(index) = collected
                .iter()
                .position(|candidate| candidate.candidate_type() == "sentence")
        {
            let sentence = collected.remove(index);
            collected.insert(0, sentence);
        }
        for translator in &mut self.lua_translators {
            let segmentation = engine::segmentation::Segmentation::default();
            if let Some(mut translation) = translator.translate(input, &segmentation) {
                while let Some(candidate) = translation.peek() {
                    collected.push(candidate);
                    translation.next();
                }
            }
        }
        if let Some(correction) = &mut self.correction {
            let user_dict_disabled = self
                .translators
                .iter()
                .any(|translator| translator.user_dict_disabled_for(input));
            correction.set_user_dict_disabled(user_dict_disabled);
            correction.set_taps(self.correction_taps.clone());
            if let Some(mut translation) = correction.translate(input, &segmentation) {
                while let Some(candidate) = translation.peek() {
                    collected.push(candidate);
                    translation.next();
                }
            }
        }
        if let Some(config) = &self.t9_date
            && let Some(candidates) = plugin_t9::date_translator::query_now(config, input)
        {
            let insert_at = config.idx.saturating_sub(1).min(collected.len());
            for (offset, candidate) in candidates.into_iter().enumerate() {
                let cand = engine::candidate::SimpleCandidate::new(
                    candidate.kind,
                    0,
                    input.len(),
                    candidate.text,
                )
                .with_preedit(candidate.preedit);
                collected.insert(insert_at + offset, std::sync::Arc::new(cand));
            }
        }
        if !lookup_input.is_empty() {
            // 只有分段带反查标签时才反查：方案用 `abc_segmentor: extra_tags`
            // 决定哪些输入参与反查（五笔拼音方案靠它做五笔/拼音混输）。
            for reverse in &self.reverse_lookups {
                if !reverse.matches(segmentation.segments()) {
                    continue;
                }
                let reverse_candidates =
                    reverse.translate(lookup_input, 0, lookup_input.chars().count());
                // 反查候选排在系统精确候选之后、补全候选之前。
                let insert_at = collected
                    .iter()
                    .position(|candidate| {
                        matches!(candidate.candidate_type(), "completion" | "sentence")
                    })
                    .unwrap_or(collected.len());
                collected.splice(insert_at..insert_at, reverse_candidates);
            }
            // 用户词：精确词跟码表精确候选并列，码表已有精确命中时排在其后
            // （`PreferUserPhrase`）；补全词排在反查之后、码表补全之前。
            let has_user_words = !user_candidates.is_empty() || !user_completions.is_empty();
            if !user_candidates.is_empty() {
                let table_exact = collected
                    .iter()
                    .take_while(|candidate| candidate.genuine_type() == "table")
                    .count();
                collected.splice(table_exact..table_exact, user_candidates);
            }
            if !user_completions.is_empty() {
                let insert_at = collected
                    .iter()
                    .position(|candidate| {
                        matches!(candidate.genuine_type(), "completion" | "sentence")
                    })
                    .unwrap_or(collected.len());
                collected.splice(insert_at..insert_at, user_completions);
            }
            if has_user_words {
                // 用户词和码表里的同一条会各出一份，合并成一条再展示，
                // 否则学过的词上屏后候选列表会多出一个重复项。
                let mut seen = std::collections::BTreeSet::new();
                collected.retain(|candidate| seen.insert(candidate.text().to_string()));
            }
            if let Some(filter) = &self.reverse_lookup_filter {
                collected = filter.apply(collected);
            }
        }
        if self
            .engine
            .schema()
            .config()
            .get_bool("translator/contextual_suggestions")
            .unwrap_or(false)
            && let Some(grammar) = &self.grammar
        {
            let preceding = self.last_committed.clone().unwrap_or_default();
            collected = rerank_contextual(collected, grammar, &preceding);
        }
        if self.charset_filter && !self.engine.context().get_option("extended_charset") {
            collected = gears::charset_filter::filter_candidates(collected);
        }
        if self.single_char_filter {
            collected = gears::single_char_filter::reorder(collected);
        }
        if self.echo_translator && collected.is_empty() && !lookup_input.is_empty() {
            collected.push(std::sync::Arc::new(
                engine::candidate::SimpleCandidate::new(
                    "raw",
                    0,
                    lookup_input.chars().count(),
                    lookup_input.to_string(),
                )
                .with_quality(-100.0),
            ));
        }
        if self.t9_filter {
            collected = collected
                .into_iter()
                .map(|candidate| {
                    plugin_t9::filter_component::convert_candidate(
                        candidate,
                        self.t9_display_original_preedit,
                    )
                })
                .collect();
            let config = self.engine.schema().config();
            let promote_after = config
                .get_int("t9/single_char_promote_after")
                .unwrap_or(0)
                .max(0) as usize;
            if promote_after > 0 {
                let max_lift = config
                    .get_int("t9/single_char_promote_max")
                    .unwrap_or(0)
                    .max(0) as usize;
                let flags: Vec<bool> = collected
                    .iter()
                    .map(|candidate| candidate.text().chars().count() == 1)
                    .collect();
                let order = plugin_t9::filter::build_single_char_promotion_order(
                    &flags,
                    promote_after,
                    max_lift,
                );
                collected = order
                    .into_iter()
                    .filter_map(|index| collected.get(index).cloned())
                    .collect();
            }
        }
        // 只有方案声明 `uniquifier` 时才合并同文本候选。
        let mut filtered = engine::translation::FifoTranslation::new();
        let unique = if self.uniquifier {
            engine::candidate::uniquify_candidates(collected)
        } else {
            collected
        };
        for candidate in unique {
            filtered.append(candidate);
        }
        if filtered.size() > 0 || !self.lua_filters.is_empty() {
            let mut translation: Box<dyn Translation> = Box::new(filtered);
            for filter in &mut self.lua_filters {
                translation =
                    filter.apply_with_segments(translation, input, segmentation.segments());
            }
            let menu = self.engine.context_mut().ensure_menu();
            menu.add_translation(translation);
            self.engine.context_mut().ensure_menu().prepare(100);
        }
    }

    pub fn lookup(&mut self, input: &str) -> Vec<String> {
        let mut result = Vec::new();
        if let Some(user_dict) = &mut self.user_dict {
            result.extend(
                user_dict
                    .lookup_words(input, false)
                    .into_iter()
                    .map(|entry| entry.text),
            );
        }
        for translator in &mut self.translators {
            let segmentation = engine::segmentation::Segmentation::default();
            let Some(mut translation) = Translator::translate(translator, input, &segmentation)
            else {
                continue;
            };
            while let Some(candidate) = translation.peek() {
                result.push(candidate.text().to_string());
                translation.next();
            }
        }
        let mut seen = BTreeSet::new();
        result.retain(|text| seen.insert(text.clone()));
        result
    }

    fn clear_prediction(&mut self) {
        if let Some(predictor) = &mut self.predictor {
            predictor.clear();
        }
        self.prediction_iteration = 0;
        self.engine.context_mut().clear_menu();
    }

    fn push_commit_history(&mut self, text: &str, commit_type: &str) {
        if text.is_empty() {
            return;
        }
        self.commit_history.push(CommitRecord {
            text: text.to_string(),
            commit_type: commit_type.to_string(),
        });
        if self.commit_history.len() > 20 {
            self.commit_history.remove(0);
        }
        let texts: Vec<String> = self
            .commit_history
            .iter()
            .map(|record| record.text.clone())
            .collect();
        for runtime in &self.lua_runtimes {
            if let Ok(runtime) = runtime.lock() {
                runtime.set_commit_history(&texts);
            }
        }
    }

    fn run_lua_select(&mut self) {
        for runtime in &self.lua_runtimes {
            if let Ok(runtime) = runtime.lock() {
                runtime.fire_select();
            }
        }
    }

    fn run_lua_memorize(&mut self, text: &str) {
        for runtime in &self.lua_runtimes {
            if let Ok(runtime) = runtime.lock() {
                runtime.run_memorize(text);
                runtime.fire_commit(text);
            }
        }
    }

    fn refresh_prediction(&mut self) {
        if self.predictor.is_none() {
            return;
        }
        // `Predictor::OnContextUpdate`：`prediction` 开关关闭时不预测。
        // `Context::get_option` 未声明时默认 false；预测必须由 schema/客户端
        // 显式打开。
        let prediction_enabled = self
            .option_state
            .get("prediction")
            .copied()
            .unwrap_or(false);
        if !prediction_enabled {
            self.clear_prediction();
            self.prediction_iteration = 0;
            return;
        }
        // 标点/原始输入/直接上屏会截断预测链。
        if matches!(
            self.last_commit_type.as_deref(),
            Some("punct" | "raw" | "thru")
        ) {
            self.clear_prediction();
            self.prediction_iteration = 0;
            return;
        }
        let max_iterations = self
            .predictor
            .as_ref()
            .map_or(0, PredictEngine::max_iterations);
        if self.last_commit_type.as_deref() == Some("prediction") {
            self.prediction_iteration += 1;
            if max_iterations > 0 && self.prediction_iteration >= max_iterations {
                self.clear_prediction();
                self.prediction_iteration = 0;
                return;
            }
        }
        // `Predictor`：无上屏历史时用 `$` 查询句首预测。
        let text = self
            .last_committed
            .clone()
            .unwrap_or_else(|| "$".to_string());
        let Some(predictor) = &mut self.predictor else {
            return;
        };
        if !predictor.predict(&text) {
            self.clear_prediction();
            return;
        }
        let mut candidates = predictor.translate();
        if candidates.is_empty() {
            return;
        }
        if let Some(grammar) = &self.grammar
            && let Some(context) = &self.last_committed
        {
            candidates.sort_by(|left, right| {
                let left_score = grammar.query(context, &left.text, true);
                let right_score = grammar.query(context, &right.text, true);
                right_score
                    .partial_cmp(&left_score)
                    .unwrap_or(std::cmp::Ordering::Equal)
            });
        }
        let mut translation = engine::translation::FifoTranslation::new();
        let end = self.engine.context().input().chars().count();
        for candidate in candidates {
            translation.append(std::sync::Arc::new(
                engine::candidate::SimpleCandidate::new("prediction", end, end, candidate.text),
            ));
        }
        let menu = self.engine.context_mut().ensure_menu();
        menu.add_translation(Box::new(translation));
        self.engine.context_mut().ensure_menu().prepare(100);
    }

    pub fn segmentation(&self) -> Vec<(usize, usize, Vec<String>)> {
        self.engine
            .context()
            .composition()
            .segments()
            .iter()
            .map(|segment| {
                (
                    segment.start,
                    segment.end,
                    segment.tags.iter().cloned().collect(),
                )
            })
            .collect()
    }

    /// 组合串的显示文本：已选段用候选文本，未选定段用原始输入，末尾附提示符。
    fn preedit_text(&self) -> String {
        let input = self.engine.context().input().to_string();
        let caret = self.engine.context().caret_pos();
        let composition = self.engine.context().composition();
        let segments = composition.segments();
        if segments.is_empty() {
            return input;
        }
        let mut text = String::new();
        let mut end = 0usize;
        for (index, segment) in segments.iter().enumerate() {
            let last = index + 1 == segments.len();
            let selected = segment.menu.as_ref().and_then(|menu| {
                menu.try_borrow_mut()
                    .ok()
                    .and_then(|mut menu| menu.get_candidate_at(segment.selected_index))
            });
            let segment_end = selected
                .as_ref()
                .map_or(segment.end, |candidate| candidate.end());
            if !segment.has_tag("phony") {
                if last {
                    if let Some(candidate) = &selected {
                        let preedit = candidate.preedit();
                        if preedit.is_empty() {
                            text.push_str(candidate.text());
                        } else {
                            text.push_str(&preedit);
                        }
                    } else if let Some(slice) = input.get(segment.start..segment.end) {
                        text.push_str(slice);
                    }
                } else if let Some(candidate) = &selected {
                    text.push_str(candidate.text());
                } else if let Some(slice) = input.get(segment.start..segment.end) {
                    text.push_str(slice);
                }
            }
            end = segment_end;
        }
        if end < input.len() {
            text.push_str(&input[end..]);
        }
        if let Some(prompt) = segments.last().map(|segment| segment.prompt.as_str())
            && !prompt.is_empty()
        {
            let mut position = caret.min(text.len());
            while position > 0 && !text.is_char_boundary(position) {
                position -= 1;
            }
            text.insert_str(position, prompt);
        }
        text
    }

    pub fn set_correction_taps(&mut self, taps: Vec<TapInfo>) {
        self.correction_taps = taps;
    }

    pub fn set_correction_enabled(&mut self, enabled: bool) {
        if let Some(correction) = &mut self.correction {
            correction.set_enabled(enabled);
        }
    }

    pub fn set_correction_channel_params(&mut self, sigma_x: f32, sigma_y: f32) {
        if let Some(correction) = &mut self.correction {
            correction.set_channel_params(sigma_x, sigma_y);
        }
    }

    pub fn attach_user_dict(&mut self, user_dict: dict::user_dictionary::UserDictionary) {
        self.user_dict = Some(user_dict);
        self.user_db_path = None;
        self.user_db = None;
    }

    pub fn attach_user_dict_with_path(
        &mut self,
        user_dict: dict::user_dictionary::UserDictionary,
        path: std::path::PathBuf,
    ) {
        self.user_dict = Some(user_dict);
        self.user_db_path = Some(path);
    }

    /// 把改过的词条交给写线程（参考实现 `Memory::OnCommit` 的落点）。
    fn persist_user_dict(&mut self) {
        let Some(path) = self.user_db_path.clone() else {
            return;
        };
        let tabledb = self.user_db_tabledb;
        let Some(user_dict) = self.user_dict.as_ref() else {
            return;
        };
        if tabledb {
            sync_tabledb(user_dict, &path);
            return;
        }
        if self.user_db.is_none() {
            self.user_db = UserDbWriter::spawn(&path);
        }
        if let Some(writer) = self.user_db.as_mut() {
            writer.push(user_dict.take_dirty_entries());
        }
    }

    pub fn attach_reverse(&mut self, data_dir: &Path, name: &str) {
        let path = artifact_path(data_dir, &format!("{name}.reverse.bin"));
        self.reverse = storage::reverse::ReverseDb::load(path).ok();
    }

    pub fn lookup_text(&self, text: &str) -> Option<String> {
        self.reverse
            .as_ref()
            .and_then(|reverse| reverse.lookup(text))
    }

    pub fn attach_simplifier(&mut self, option: &str, data_dir: &Path, config: &str) {
        let mut converter = gears::opencc::Opencc::from_named(config, data_dir)
            .or_else(|| gears::opencc::Opencc::from_named(config, data_dir.join("opencc")));
        if converter.is_none() {
            let fallback = if config.contains("s2tw") {
                Some("s2tw.json")
            } else if config.contains("s2hk") {
                Some("s2hk.json")
            } else if config.contains("s2t") {
                Some("s2t.json")
            } else {
                None
            };
            if let Some(fallback) = fallback {
                converter = gears::opencc::Opencc::from_named(fallback, data_dir);
            }
        }
        if let Some(converter) = converter {
            let schema_config = self.engine.schema().config();
            let tags = schema_config
                .get_list(&format!("{option}/tags"))
                .map(|list| {
                    list.iter()
                        .filter_map(|item| item.as_value().map(|value| value.to_string_value()))
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default();
            let simplifier_config =
                gears::simplifier::SimplifierConfig::from_schema(schema_config, option);
            self.simplifiers.push((
                option.to_string(),
                tags,
                gears::simplifier::Simplifier::new(converter).with_config(simplifier_config),
            ));
        }
    }

    pub fn attach_dictionary(&mut self, data_dir: &Path, name: &str) {
        self.translators.clear();
        self.dictionaries.clear();
        self.add_dictionary(data_dir, name);
    }

    pub fn add_dictionary(&mut self, data_dir: &Path, name: &str) {
        let started = std::time::Instant::now();
        let _timing = std::env::var("XIME_DICT_TIMING").ok().map(|_| ());
        let table = artifact_path(data_dir, &format!("{name}.table.bin"));
        let prism = artifact_path(data_dir, &format!("{name}.prism.bin"));
        // 扩展包只提供额外的码表，prism 仍用主表的。
        let packs: Vec<std::path::PathBuf> = self
            .pack_names()
            .iter()
            .map(|pack| artifact_path(data_dir, &format!("{pack}.table.bin")))
            .filter(|path| path.is_file())
            .collect();
        let opened = if self.table_translator {
            dict::translator::ScriptTranslator::open_table_with_packs(&table, &prism, &packs)
        } else {
            dict::translator::ScriptTranslator::open_with_packs(&table, &prism, &packs)
        };
        if let Ok(translator) = opened {
            self.translators.push(translator);
        }

        // 共享字典：多个会话查同一本码表时只加载一次（见 dict::dictionary::open_shared）。
        if let Ok(dictionary) = dict::dictionary::open_shared_with_packs(&table, &prism, &packs) {
            self.dictionaries.push(dictionary);
        }
        if _timing.is_some() {
            eprintln!("[TIMING] add_dictionary({name}) {:?}", started.elapsed());
        }
    }

    /// `translator/packs`：与主码表共用音节表的扩展包名列表。
    fn pack_names(&self) -> Vec<String> {
        self.engine
            .schema()
            .config()
            .get_list("translator/packs")
            .map(|list| {
                list.iter()
                    .filter_map(|item| item.as_value().map(|value| value.to_string_value()))
                    .collect()
            })
            .unwrap_or_default()
    }

    pub fn add_candidate(&mut self, text: &str) {
        self.add_candidate_with_comment(text, "");
    }

    pub fn add_candidate_with_comment(&mut self, text: &str, comment: &str) {
        let candidate =
            engine::candidate::SimpleCandidate::new("xime", 0, 0, text).with_comment(comment);
        self.engine
            .context_mut()
            .ensure_menu()
            .add_candidate(std::sync::Arc::new(candidate));
    }

    pub fn delete_candidate_on_page(&mut self, index: usize) -> bool {
        let global = self
            .page_no
            .saturating_mul(self.page_size)
            .saturating_add(index);
        self.delete_candidate(global)
    }

    pub fn delete_candidate(&mut self, index: usize) -> bool {
        let candidate = self
            .engine
            .context_mut()
            .menu_mut()
            .and_then(|menu| menu.get_candidate_at(index));
        let Some(candidate) = candidate else {
            return false;
        };
        let text = candidate.text().to_string();
        let candidate_code = candidate.code().map(str::to_string);
        let candidate_type = candidate.candidate_type().to_string();
        if self.user_dict_enabled
            && let Some(user_dict) = &mut self.user_dict
            && candidate_type != "prediction"
            && candidate_type != "sentence"
            && let Some(code) = candidate_code.as_deref().filter(|code| !code.is_empty())
        {
            // Memory::Memorize 用候选自身的 DictEntry code，而不是当前输入。
            let entry = dict::user_dictionary::DictEntry {
                text: text.clone(),
                custom_code: code.to_string(),
                ..dict::user_dictionary::DictEntry::default()
            };
            user_dict.update_entry(&entry, -1);
            self.persist_user_dict();
        }
        self.engine
            .context_mut()
            .menu_mut()
            .is_some_and(|menu| menu.remove_candidate(index))
    }

    pub fn select_candidate_on_page(&mut self, index: usize) -> bool {
        let global = self
            .page_no
            .saturating_mul(self.page_size)
            .saturating_add(index);
        self.select_candidate(global)
    }

    /// `Memory::Memorize`：按键选词与 API 选词共用同一学习入口。
    /// 的 `encode_commit_history`。
    fn encode_commit_history(&mut self) {
        if !self.enable_encoder || !self.encode_commit_history {
            return;
        }
        let max_length = if self.max_encode_phrase_length == 0 {
            usize::MAX
        } else {
            self.max_encode_phrase_length
        };
        let records: Vec<CommitRecord> = self.commit_history.clone();
        let mut iter = records.iter().rev().peekable();
        if iter
            .peek()
            .is_some_and(|record| record.commit_type == "punct")
        {
            iter.next();
        }
        let mut phrase = String::new();
        for record in iter {
            if !matches!(
                record.commit_type.as_str(),
                "table" | "user_table" | "sentence" | "uniquified"
            ) {
                break;
            }
            if phrase.is_empty() {
                phrase = record.text.clone();
                continue;
            }
            phrase = format!("{}{}", record.text, phrase);
            if phrase.chars().count() > max_length {
                break;
            }
            let Some(reverse) = &self.reverse else {
                continue;
            };
            let Some(reverse_code) = reverse.lookup(&phrase) else {
                continue;
            };
            let entry = dict::user_dictionary::DictEntry {
                text: phrase.clone(),
                custom_code: reverse_code,
                ..dict::user_dictionary::DictEntry::default()
            };
            if let Some(user_dict) = &mut self.user_dict {
                user_dict.update_entry_with_prefix(&entry, 0, "\x7fenc\x1f");
            }
        }
    }

    fn learn_selected_entry(&mut self, text: &str, code: Option<&str>, candidate_type: &str) {
        if !self.user_dict_enabled || candidate_type == "prediction" || candidate_type == "sentence"
        {
            return;
        }
        if self.enable_encoder
            && text.chars().count() > 1
            && code.is_none()
            && let Some(reverse) = &self.reverse
            && let Some(reverse_code) = reverse.lookup(text)
        {
            let entry = dict::user_dictionary::DictEntry {
                text: text.to_string(),
                custom_code: reverse_code,
                ..dict::user_dictionary::DictEntry::default()
            };
            if let Some(user_dict) = &mut self.user_dict {
                user_dict.update_entry_with_prefix(&entry, 1, "\x7fenc\x1f");
            }
        }
        let Some(code) = code.filter(|code| !code.is_empty()) else {
            return;
        };
        let path = self.user_db_path.clone();
        let entry = dict::user_dictionary::DictEntry {
            text: text.to_string(),
            custom_code: code.to_string(),
            ..dict::user_dictionary::DictEntry::default()
        };
        let _ = path;
        if let Some(user_dict) = &mut self.user_dict {
            user_dict.update_entry(&entry, 1);
        }
        self.persist_user_dict();
        self.learned_entries.push(entry);
    }

    pub fn select_candidate(&mut self, index: usize) -> bool {
        let Some(candidate) = self
            .engine
            .context_mut()
            .menu_mut()
            .and_then(|menu| menu.get_candidate_at(index))
        else {
            return false;
        };
        let text = candidate.text().to_string();
        let candidate_code = candidate.code().map(str::to_string);
        let candidate_type = candidate.candidate_type().to_string();
        if candidate_type == "switch"
            && let Some(option) = candidate.code().map(str::to_string)
        {
            let enabled = self.engine.context().get_option(&option);
            self.engine.context_mut().set_option(&option, !enabled);
            self.option_state.insert(option, !enabled);
            self.page_no = 0;
            self.engine.set_input("");
            return true;
        }
        self.engine.context_mut().notify_select();
        self.learn_selected_entry(&text, candidate_code.as_deref(), &candidate_type);
        self.run_lua_select();
        let input = self.engine.context().input().to_string();
        let end = candidate.end().min(input.len());
        // `Context::Select` 只确认候选覆盖的段；补全/部分匹配候选
        // 选择后应保留剩余输入继续组合。
        let partial = end > 0 && end < input.len() && candidate_type != "prediction";
        let remainder = if partial {
            input.get(end..).map(str::to_string)
        } else {
            None
        };
        self.engine.set_input("");
        self.last_committed = Some(text.clone());
        self.last_commit_type = Some(candidate_type.clone());
        self.push_commit_history(&text, &candidate_type);
        self.run_lua_memorize(&text);
        if let Some(remainder) = remainder.filter(|remainder| !remainder.is_empty()) {
            self.set_input(&remainder);
        } else {
            self.refresh_prediction();
        }
        true
    }

    /// 处理 ChordComposer 等压入 Context 的合成键；对应
    /// `Engine::ProcessSyntheticKey` 的外层驱动。
    fn drain_synthetic_keys(&mut self) {
        let mut fallback = String::new();
        for _ in 0..64 {
            let keys = self.engine.context_mut().take_pending_synthetic_keys();
            if keys.is_empty() {
                break;
            }
            for (key, fallback_text) in keys {
                let before = self.engine.context().input().to_string();
                let accepted = self.engine.process_synthetic_key(&key);
                if let Some((text, commit_type)) = self.engine.context_mut().take_pending_commit() {
                    let code = self.engine.context_mut().take_pending_commit_code();
                    if !fallback.is_empty() {
                        self.commit_text_typed(&fallback, "raw");
                        fallback.clear();
                    }
                    self.learn_selected_entry(&text, code.as_deref(), &commit_type);
                    self.commit_text_typed(&text, &commit_type);
                    continue;
                }
                let after = self.engine.context().input().to_string();
                if after != before {
                    let caret = self.engine.context().caret_pos();
                    if !fallback.is_empty() {
                        self.commit_text_typed(&fallback, "raw");
                        fallback.clear();
                    }
                    self.set_input(&after);
                    self.engine.context_mut().set_caret_pos(caret);
                    let _ = self.maybe_auto_select();
                }
                if !accepted && let Some(text) = fallback_text {
                    fallback.push_str(&text);
                }
            }
        }
        if !fallback.is_empty() {
            self.commit_text_typed(&fallback, "raw");
        }
    }

    /// `Context::unhandled_key_notifier` 的 Memory 行为：
    /// 未处理的 BackSpace 撤销上一次学习；其他未处理键结束学习会话。
    fn on_unhandled_key(&mut self, key: &engine::key_event::KeyEvent) {
        const SHIFT_MASK: i32 = 1 << 0;
        const XK_BACKSPACE: u32 = 0xff08;
        if key.modifier() & !SHIFT_MASK != 0 {
            return;
        }
        if key.keycode() == XK_BACKSPACE {
            // Predictor 在 BackSpace 上清空预测（但通常返回 kNoop）。
            self.clear_prediction();
            self.prediction_iteration = 0;
            let reverting = !self.learned_entries.is_empty();
            if reverting {
                if let Some(user_dict) = &mut self.user_dict {
                    for entry in &self.learned_entries {
                        user_dict.update_entry(entry, -1);
                    }
                }
                self.persist_user_dict();
            }
        }
        self.learned_entries.clear();
    }

    pub fn get_context(&mut self) -> XimeContext {
        let has_menu = self.engine.context().has_menu();
        let composition = self.engine.context().input().to_string();
        let mut candidates = Vec::new();
        let mut candidate_comments = Vec::new();
        let mut candidate_preedits = Vec::new();
        if let Some(menu) = self.engine.context_mut().menu_mut() {
            let count = menu.candidate_count();
            for index in 0..count {
                if let Some(candidate) = menu.get_candidate_at(index) {
                    candidates.push(candidate.text().to_string());
                    candidate_comments.push(candidate.comment());
                    candidate_preedits.push(candidate.preedit());
                }
            }
        }
        XimeContext {
            candidates,
            candidate_comments,
            candidate_preedits,
            composition,
            preedit: self.preedit_text(),
            committed_text: self.last_committed.clone().unwrap_or_default(),
            has_menu,
            caret_pos: self.engine.context().caret_pos(),
            highlighted_candidate: self.engine.context().highlighted_index(),
        }
    }

    /// `Speller` 的 auto_select / auto_select_pattern / auto_clear。
    fn maybe_auto_select(&mut self) -> bool {
        // 每个按键都会走这里，配置只借用不 clone；先取值再改 context。
        let (max_code_length, auto_clear, auto_select, auto_select_pattern, delimiters) = {
            let config = self.engine.schema().config();
            (
                config
                    .get_int("speller/max_code_length")
                    .unwrap_or(0)
                    .max(0) as usize,
                config.get_string("speller/auto_clear").unwrap_or_default(),
                config.get_bool("speller/auto_select").unwrap_or(false),
                config
                    .get_string("speller/auto_select_pattern")
                    .unwrap_or_default(),
                config.get_string("speller/delimiter").unwrap_or_default(),
            )
        };
        let input_length = self.engine.context().input().chars().count();
        let candidate_count = self
            .engine
            .context()
            .menu()
            .map_or(0, engine::menu::Menu::candidate_count);
        if candidate_count == 0 {
            if !auto_clear.is_empty() && max_code_length > 0 && input_length >= max_code_length {
                self.set_input("");
                return true;
            }
            return false;
        }
        if !auto_select {
            return false;
        }
        // librime 的自动上屏由 auto_select 一项控制，唯一候选即上屏，没有单独的开关。
        let pattern = (!auto_select_pattern.is_empty())
            .then(|| regex::Regex::new(&auto_select_pattern).ok())
            .flatten();
        let input = self.engine.context().input().to_string();
        let input_length = input.chars().count();
        let Some(candidate) = self
            .engine
            .context_mut()
            .menu_mut()
            .and_then(|menu| menu.get_candidate_at(0))
        else {
            return false;
        };
        let candidate_length = candidate.end().saturating_sub(candidate.start());
        // 自动上屏只认「吃掉整个输入、不是补全/造句、输入里没有分隔符」的候选。
        // `phrase` 系（`completion`/`phrase`/`user_phrase`/`sentence`）一律不自动上屏。
        let tail: String = input.chars().skip(candidate.start()).collect();
        let auto_selectable = candidate.end() == input_length
            && !matches!(
                candidate.genuine_type(),
                "completion" | "phrase" | "user_phrase" | "sentence"
            )
            && !tail.chars().any(|ch| delimiters.contains(ch));
        if !auto_selectable {
            return false;
        }
        let reached_max = max_code_length > 0 && candidate_length >= max_code_length;
        let matches_input = match &pattern {
            Some(pattern) => {
                let code: String = input
                    .chars()
                    .skip(candidate.start())
                    .take(candidate_length)
                    .collect();
                pattern.is_match(&code)
            }
            // 没配 auto_select_pattern 时，必须到最长码才自动上屏。
            None => max_code_length == 0 || reached_max,
        };
        if candidate_count == 1 && matches_input {
            return self.select_candidate(0);
        }
        false
    }

    /// 标准按键管线：Lua processor 先行，随后交给 `Engine` 的 schema
    /// processor 链（ascii_composer/speller/punctuator/selector/navigator/
    /// express_editor），最后统一重建组合或执行上屏。
    pub fn process_key(&mut self, keycode: u32, modifier: i32) -> bool {
        const RELEASE_MASK: i32 = 1 << 30;
        let is_release = modifier & RELEASE_MASK != 0;
        if is_release && !self.chord_enabled && !self.ascii_switch_enabled {
            return false;
        }
        self.engine
            .context_mut()
            .set_page_start(self.page_no.saturating_mul(self.page_size));
        let before = self.engine.context().input().to_string();
        let key_event = engine::key_event::KeyEvent::new(keycode, modifier);
        let accepted = self.engine.process_key(&key_event);
        if let Some((text, commit_type)) = self.engine.context_mut().take_pending_commit() {
            let remainder = self.engine.context_mut().take_pending_commit_input();
            let code = self.engine.context_mut().take_pending_commit_code();
            self.learn_selected_entry(&text, code.as_deref(), &commit_type);
            self.commit_text_typed(&text, &commit_type);
            if let Some(remainder) = remainder.filter(|input| !input.is_empty()) {
                self.set_input(&remainder);
            }
            return true;
        }
        self.drain_synthetic_keys();
        if let Some(delta) = self.engine.context_mut().take_pending_page() {
            let moved = if delta < 0 {
                self.page_up()
            } else {
                self.page_down()
            };
            return moved || accepted;
        }
        let after = self.engine.context().input().to_string();
        if after != before {
            let caret = self.engine.context().caret_pos();
            self.set_input(&after);
            self.engine.context_mut().set_caret_pos(caret);
            let _ = self.maybe_auto_select();
            return true;
        }
        // CapsLock/组件直接改 option 时同步 Session 的选项缓存。
        let ascii_mode = self.engine.context().get_option("ascii_mode");
        self.option_state
            .insert("ascii_mode".to_string(), ascii_mode);
        if !accepted && !is_release {
            self.on_unhandled_key(&key_event);
        }
        accepted
    }

    /// 提交当前输入并清空组合。
    pub fn set_page_size(&mut self, page_size: usize) {
        self.page_size = page_size.max(1);
        self.page_no = 0;
    }

    pub fn page_down(&mut self) -> bool {
        if self.has_next_page() {
            self.page_no += 1;
            true
        } else {
            false
        }
    }

    pub fn page_up(&mut self) -> bool {
        if self.page_no > 0 {
            self.page_no -= 1;
            true
        } else {
            false
        }
    }

    pub fn has_next_page(&self) -> bool {
        let count = self
            .engine
            .context()
            .menu()
            .map_or(0, engine::menu::Menu::candidate_count);
        (self.page_no + 1) * self.page_size < count
    }

    pub fn has_prev_page(&self) -> bool {
        self.page_no > 0
    }

    pub fn switch_schema(&mut self, schema_id: &str) {
        self.schema_id = schema_id.to_string();
        self.schema_name = schema_id.to_string();
    }

    pub fn candidate_types(&mut self) -> Vec<String> {
        let mut types = Vec::new();
        if let Some(menu) = self.engine.context_mut().menu_mut() {
            let count = menu.candidate_count();
            for index in 0..count {
                if let Some(candidate) = menu.get_candidate_at(index) {
                    types.push(candidate.candidate_type().to_string());
                }
            }
        }
        types
    }

    pub fn commit_history(&self) -> &[CommitRecord] {
        &self.commit_history
    }

    pub fn commit_text(&mut self, text: &str) {
        self.commit_text_typed(text, "phrase");
    }

    /// 按 `CommitRecord.type` 记录上屏类型；预测器依赖它判断预测链。
    pub fn commit_text_typed(&mut self, text: &str, commit_type: &str) {
        self.page_no = 0;
        self.engine.set_input("");
        // 上屏即清空组合与候选，否则旧菜单会留到下一次输入里。
        self.engine.context_mut().clear_menu();
        self.last_committed = Some(text.to_string());
        self.commit_serial = self.commit_serial.wrapping_add(1);
        self.last_commit_type = Some(commit_type.to_string());
        self.engine.context_mut().notify_commit();
        self.push_commit_history(text, commit_type);
        self.encode_commit_history();
        self.run_lua_memorize(text);
        self.refresh_prediction();
    }

    pub fn commit(&mut self) -> Option<String> {
        let input = self.engine.context().input().to_string();
        if input.is_empty() {
            return None;
        }
        let text = input
            .split_once('`')
            .map_or(input.clone(), |(prefix, _)| prefix.to_string());
        self.page_no = 0;
        self.engine.set_input("");
        self.engine.context_mut().clear_menu();
        self.last_committed = Some(text.clone());
        self.commit_serial = self.commit_serial.wrapping_add(1);
        self.last_commit_type = Some("raw".to_string());
        self.push_commit_history(&text, "raw");
        self.run_lua_memorize(&text);
        self.refresh_prediction();
        Some(text)
    }

    pub fn page_candidate_pairs(&mut self) -> Vec<(String, String)> {
        let mut pairs = Vec::new();
        if let Some(page) = self
            .engine
            .context_mut()
            .menu_mut()
            .and_then(|menu| menu.create_page(self.page_size, self.page_no))
        {
            pairs.extend(
                page.candidates
                    .iter()
                    .map(|candidate| (candidate.text().to_string(), candidate.comment())),
            );
        }
        pairs
    }

    pub fn page_size(&self) -> usize {
        self.page_size
    }

    pub fn page_no(&self) -> usize {
        self.page_no
    }

    pub fn page_candidates(&mut self) -> Vec<String> {
        let mut texts = Vec::new();
        if let Some(page) = self
            .engine
            .context_mut()
            .menu_mut()
            .and_then(|menu| menu.create_page(self.page_size, self.page_no))
        {
            texts.extend(
                page.candidates
                    .iter()
                    .map(|candidate| candidate.text().to_string()),
            );
        }
        texts
    }

    pub fn get_status(&self) -> XimeStatus {
        XimeStatus {
            is_composing: !self.engine.context().input().is_empty(),
            schema_id: self.schema_id.clone(),
            schema_name: self.schema_name.clone(),
        }
    }
}

/// 编译产物格式版本。
///
/// 改动码表/棱柱的编译逻辑（词条取舍、权重、排序、编码展开）时**必须**加一，
/// 否则老用户的 `build/` 产物会一直被当成有效，候选和参考实现对不上。
pub const COMPILE_FORMAT: u32 = 4;

/// 记录 [`COMPILE_FORMAT`] 的文件名（放在 `build/` 下）。
pub const COMPILE_FORMAT_FILE: &str = ".libxime-format";

/// 现有产物是不是当前格式编出来的。
pub fn compile_format_matches(dir: &Path) -> bool {
    std::fs::read_to_string(dir.join("build").join(COMPILE_FORMAT_FILE))
        .ok()
        .and_then(|text| text.trim().parse::<u32>().ok())
        == Some(COMPILE_FORMAT)
}

/// 用户词典补全候选首轮取多少条（参考实现首轮搜索上限 10）。
const USER_COMPLETION_LIMIT: usize = 10;

/// 用户词典的写线程：独占一个常开的 LevelDB，按投递顺序落盘。
///
/// 主线程只做「取走脏词条 + 投递」，不等 I/O；LevelDB 是单线程实现，
/// 合并会阻塞写调用，放到这里就不会卡按键。
struct UserDbWriter {
    queue: std::sync::Arc<std::sync::Mutex<Vec<(String, String)>>>,
    stop: std::sync::Arc<std::sync::atomic::AtomicBool>,
    handle: Option<std::thread::JoinHandle<dict::user_db::LevelDbUserDb>>,
}

impl UserDbWriter {
    fn spawn(path: &std::path::Path) -> Option<Self> {
        let mut db = dict::user_db::LevelDbUserDb::new(path);
        if !db.open() {
            return None;
        }
        let queue = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let worker_queue = std::sync::Arc::clone(&queue);
        let worker_stop = std::sync::Arc::clone(&stop);
        let handle = std::thread::spawn(move || {
            loop {
                let batch: Vec<(String, String)> = {
                    let mut queue = worker_queue.lock().expect("user db queue");
                    std::mem::take(&mut *queue)
                };
                for (key, value) in batch {
                    db.update(&key, &value);
                }
                if worker_stop.load(std::sync::atomic::Ordering::SeqCst) {
                    // 收尾：把退出前又投递进来的写完再走。
                    let rest: Vec<(String, String)> = {
                        let mut queue = worker_queue.lock().expect("user db queue");
                        std::mem::take(&mut *queue)
                    };
                    if rest.is_empty() {
                        return db;
                    }
                    for (key, value) in rest {
                        db.update(&key, &value);
                    }
                    return db;
                }
                std::thread::sleep(std::time::Duration::from_millis(30));
            }
        });
        Some(Self {
            queue,
            stop,
            handle: Some(handle),
        })
    }

    fn push(&self, entries: Vec<(String, String)>) {
        if entries.is_empty() {
            return;
        }
        if let Ok(mut queue) = self.queue.lock() {
            queue.extend(entries);
        }
    }

    /// 等写线程把队列写完并退出，返回它持有的库（由调用方决定是否关闭）。
    fn shutdown(&mut self) -> Option<dict::user_db::LevelDbUserDb> {
        self.stop.store(true, std::sync::atomic::Ordering::SeqCst);
        self.handle.take().and_then(|handle| handle.join().ok())
    }
}

impl Drop for UserDbWriter {
    fn drop(&mut self) {
        // 会话被关掉时也要停线程并释放句柄，否则库一直被占着，
        // 外部（设置程序）打不开。
        if let Some(db) = self.shutdown() {
            drop(db);
        }
    }
}

/// 文本后端的写盘：`db_class: tabledb` 直接覆盖写 TSV 文件。
fn sync_tabledb(user_dict: &dict::user_dictionary::UserDictionary, path: &std::path::Path) -> bool {
    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .and_then(|name| name.strip_suffix(".userdb.txt"))
        .unwrap_or("user");
    let text = user_dict.export_tsv(name);
    std::fs::write(path, text).is_ok()
}

/// 把 `patch:` 节点应用到配置；`/+`、`+key` 追加，其余覆盖。
fn apply_config_patch(config: &mut config::Config, patch: &config::Config) {
    let Some(map) = patch.get_map("patch") else {
        return;
    };
    for (path, item) in map.iter() {
        let append_target = path.strip_suffix("/+").or_else(|| path.strip_prefix('+'));
        if let Some(target) = append_target {
            let mut list = config.get_list(target).cloned().unwrap_or_default();
            list.push(item.clone());
            config.set_item(target, config::ConfigItem::List(list));
        } else {
            config.set_item(path, item.clone());
        }
    }
}

/// 读取 `<name>.yaml` 并应用 `<name>.custom.yaml`，序列化为预设字符串。
fn patched_preset(dir: &Path, name: &str) -> Option<String> {
    let base = dir.join(format!("{name}.yaml"));
    if !base.is_file() {
        return None;
    }
    let mut config = config::Config::load_from_file(&base).ok()?;
    let custom = dir.join(format!("{name}.custom.yaml"));
    if let Ok(patch) = config::Config::load_from_file(&custom) {
        apply_config_patch(&mut config, &patch);
    }
    config.to_yaml_string().ok()
}

/// 方案自身没配 `ascii_composer/*` 时，回落到 `default` 预设。
///
/// 中英文切换（Shift/CapsLock）的按键样式通常写在 `default.custom.yaml` 里，
/// 方案文件不重复声明；不回落到预设就会出现「按 Shift 没反应」。
fn apply_default_preset_fallback(config: &mut config::Config, preset_yaml: Option<&str>) {
    const KEYS: [&str; 5] = [
        "ascii_composer/switch_key",
        "ascii_composer/bindings",
        "ascii_composer/good_old_caps_lock",
        "ascii_composer/inline_uppercase",
        "ascii_composer/inline_keypad",
    ];
    let Some(preset_yaml) = preset_yaml else {
        return;
    };
    let Ok(preset) = config::Config::from_yaml_str(preset_yaml) else {
        return;
    };
    for key in KEYS {
        if config.get_item(key).is_some() {
            continue;
        }
        if let Some(item) = preset.get_item(key) {
            config.set_item(key, item.clone());
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ConfigValue {
    String(String),
    Bool(bool),
}

/// 部署产物路径：`build/` 子目录优先（rime 的布局），退回数据目录本身。
fn artifact_path(dir: &Path, file: &str) -> std::path::PathBuf {
    storage::artifact_path(dir, file)
}

/// 读一份码表的音节表；扩展包要按它编译，音节 ID 才对得上主表 prism。
fn table_syllabary(table_path: &Path) -> Result<Vec<String>, std::io::Error> {
    let table = storage::Table::load(table_path)
        .map_err(|error| std::io::Error::other(error.to_string()))?;
    Ok((0..table.num_syllables())
        .map(|id| table.get_syllable_by_id(id as i32))
        .collect())
}

fn is_up_to_date(source: &Path, artifact: &Path) -> bool {
    let (Ok(source), Ok(artifact)) = (source.metadata(), artifact.metadata()) else {
        return false;
    };
    let (Ok(source), Ok(artifact)) = (source.modified(), artifact.modified()) else {
        return false;
    };
    artifact >= source
}

struct LuaPipelineProcessor {
    processor: plugin_lua::LuaProcessor,
}

impl engine::processor::Processor for LuaPipelineProcessor {
    fn process_key(
        &mut self,
        key: &engine::key_event::KeyEvent,
        context: &mut engine::context::Context,
        _config: &config::Config,
    ) -> engine::processor::ProcessResult {
        use engine::processor::ProcessResult;
        let input = context.input().to_string();
        let mut candidates = Vec::new();
        let mut types = Vec::new();
        if let Some(menu) = context.menu_mut() {
            for index in 0..menu.candidate_count() {
                if let Some(candidate) = menu.get_candidate_at(index) {
                    candidates.push(candidate.text().to_string());
                    types.push(candidate.candidate_type().to_string());
                }
            }
        }
        let (status, new_input, commit) = self.processor.process(
            key.keycode(),
            key.modifier(),
            &input,
            &candidates,
            &types,
            0,
        );
        for (kind, value) in self.processor.take_actions() {
            match kind.as_str() {
                "select" => {
                    let index = value.parse::<usize>().unwrap_or(0);
                    context.select_menu_candidate(index);
                }
                "confirm" => {
                    context.select_menu_candidate(0);
                }
                "delete" => {
                    let index = value.parse::<usize>().unwrap_or(0);
                    if let Some(menu) = context.menu_mut() {
                        menu.remove_candidate(index);
                    }
                }
                "commit" if !input.is_empty() => {
                    context.request_commit(input.clone(), "raw");
                }
                "commit" => {}
                _ => {}
            }
        }
        match status {
            0 => ProcessResult::Rejected,
            1 => {
                if let Some(text) = commit {
                    if let Some(new_input) = new_input {
                        context.request_commit_with_input(text, "phrase", new_input);
                    } else {
                        context.request_commit(text, "phrase");
                    }
                } else if let Some(new_input) = new_input {
                    context.set_input(&new_input);
                }
                ProcessResult::Accepted
            }
            _ => ProcessResult::Noop,
        }
    }
}

fn standard_engine() -> Engine {
    use std::sync::Arc;
    let mut engine = Engine::create();
    engine.register_processor(
        "ascii_composer",
        Arc::new(|| {
            Box::new(gears::AsciiComposer::default()) as Box<dyn engine::processor::Processor>
        }),
    );
    engine.register_processor(
        "speller",
        Arc::new(|| Box::new(gears::Speller) as Box<dyn engine::processor::Processor>),
    );
    engine.register_processor(
        "selector",
        Arc::new(|| Box::new(gears::Selector) as Box<dyn engine::processor::Processor>),
    );
    engine.register_processor(
        "navigator",
        Arc::new(|| Box::new(gears::Navigator) as Box<dyn engine::processor::Processor>),
    );
    engine.register_processor(
        "punctuator",
        Arc::new(|| {
            Box::new(gears::Punctuator::default()) as Box<dyn engine::processor::Processor>
        }),
    );
    engine.register_processor(
        "express_editor",
        Arc::new(|| {
            Box::new(gears::ExpressEditor::default()) as Box<dyn engine::processor::Processor>
        }),
    );
    for alias in ["fluid_editor", "fluency_editor"] {
        engine.register_processor(
            alias,
            Arc::new(|| {
                Box::new(gears::ExpressEditor::fluid()) as Box<dyn engine::processor::Processor>
            }),
        );
    }
    engine.register_processor(
        "recognizer",
        Arc::new(|| Box::new(gears::Recognizer) as Box<dyn engine::processor::Processor>),
    );
    engine.register_processor(
        "key_binder",
        Arc::new(|| Box::new(gears::KeyBinder) as Box<dyn engine::processor::Processor>),
    );
    engine.register_processor(
        "shape",
        Arc::new(|| {
            Box::new(gears::shape::ShapeProcessor) as Box<dyn engine::processor::Processor>
        }),
    );
    engine.apply_schema();
    engine
}

#[derive(Default)]
pub struct XimeApi {
    next_session_id: u64,
    sessions: BTreeMap<u64, Session>,
    user_dicts: BTreeMap<String, UserDictionary>,
    /// 已经装好（码表音节表 + `.userdb` 全量）的用户词典名。
    ///
    /// 用户词典常驻，打开一次即复用，切换方案时不再全量重读。
    loaded_user_dicts: BTreeSet<String>,
    user_config: BTreeMap<String, ConfigValue>,
    options: BTreeMap<String, bool>,
    data_dir: Option<std::path::PathBuf>,
    correction_freq_path: Option<std::path::PathBuf>,
    correction_channel_path: Option<std::path::PathBuf>,
}

impl XimeApi {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn create_session(&mut self) -> u64 {
        self.next_session_id += 1;
        let id = self.next_session_id;
        self.sessions.insert(
            id,
            Session {
                engine: standard_engine(),
                schema_id: String::new(),
                schema_name: String::new(),
                last_committed: None,
                commit_serial: 0,
                page_size: 5,
                page_no: 0,
                translators: Vec::new(),
                dictionaries: Vec::new(),
                simplifiers: Vec::new(),
                option_state: BTreeMap::new(),
                reverse: None,
                user_dict: None,
                user_dict_enabled: true,
                user_db_path: None,
                user_db: None,
                user_db_tabledb: false,
                lua_translators: Vec::new(),
                lua_filters: Vec::new(),
                lua_runtimes: Vec::new(),
                correction: None,
                correction_taps: Vec::new(),
                predictor: None,
                grammar: None,
                commit_history: Vec::new(),
                last_commit_type: None,
                prediction_iteration: 0,
                syllable_spans: Vec::new(),
                learned_entries: Vec::new(),
                chord_enabled: false,
                ascii_switch_enabled: false,
                table_translator: false,
                t9_date: None,
                t9_filter: false,
                t9_display_original_preedit: false,
                reverse_lookups: Vec::new(),
                reverse_lookup_filter: None,
                charset_filter: false,
                single_char_filter: false,
                uniquifier: false,
                history_translator: None,
                echo_translator: false,
                switch_translator: false,
                schema_list_translator: false,
                schema_list: Vec::new(),
                enable_encoder: false,
                encode_commit_history: false,
                max_encode_phrase_length: 0,
            },
        );
        // session options 默认全关；`set_option` 只作用于已存在的 session。
        id
    }

    pub fn destroy_session(&mut self, session_id: u64) -> bool {
        let Some(session) = self.sessions.remove(&session_id) else {
            return false;
        };
        for runtime in &session.lua_runtimes {
            if let Ok(runtime) = runtime.lock() {
                runtime.fini_all_components();
            }
        }
        true
    }

    pub fn session(&mut self, session_id: u64) -> Option<&mut Session> {
        self.sessions.get_mut(&session_id)
    }

    pub fn set_correction_model_paths(
        &mut self,
        freq: Option<std::path::PathBuf>,
        channel: Option<std::path::PathBuf>,
    ) {
        self.correction_freq_path = freq;
        self.correction_channel_path = channel;
    }

    pub fn set_correction_enabled(&mut self, session_id: u64, enabled: bool) -> bool {
        self.session(session_id).is_some_and(|session| {
            session.set_correction_enabled(enabled);
            true
        })
    }

    pub fn set_correction_channel_params(
        &mut self,
        session_id: u64,
        sigma_x: f32,
        sigma_y: f32,
    ) -> bool {
        self.session(session_id).is_some_and(|session| {
            session.set_correction_channel_params(sigma_x, sigma_y);
            true
        })
    }

    pub fn set_correction_taps(&mut self, session_id: u64, taps: Vec<TapInfo>) -> bool {
        self.session(session_id).is_some_and(|session| {
            session.set_correction_taps(taps);
            true
        })
    }

    pub fn set_input(&mut self, session_id: u64, input: &str) -> bool {
        let Some(session) = self.session(session_id) else {
            return false;
        };
        session.set_input(input);
        true
    }

    pub fn caret_pos(&mut self, session_id: u64) -> Option<usize> {
        self.session(session_id)
            .map(|session| session.engine.context().caret_pos())
    }

    pub fn set_caret_pos(&mut self, session_id: u64, caret_pos: usize) -> bool {
        let Some(session) = self.session(session_id) else {
            return false;
        };
        session.engine.context_mut().set_caret_pos(caret_pos);
        true
    }

    pub fn highlight_candidate(&mut self, session_id: u64, index: usize) -> bool {
        let Some(session) = self.session(session_id) else {
            return false;
        };
        session.engine.context_mut().highlight(index)
    }

    /// 返回开关当前状态的显示文案。
    pub fn state_label(&mut self, session_id: u64, option: &str, state: i32) -> Option<String> {
        let session = self.session(session_id)?;
        let list = session
            .engine
            .schema()
            .config()
            .get_list("switches")?
            .clone();
        for item in list.iter() {
            let Some(map) = item.as_map() else {
                continue;
            };
            let matches = map
                .get_value("name")
                .is_some_and(|value| value.to_string_value() == option)
                || map
                    .get("options")
                    .and_then(config::ConfigItem::as_list)
                    .is_some_and(|options| {
                        options.iter().any(|value| {
                            value
                                .as_value()
                                .is_some_and(|value| value.to_string_value() == option)
                        })
                    });
            if !matches {
                continue;
            }
            let states = map.get("states").and_then(config::ConfigItem::as_list)?;
            return states
                .iter()
                .nth(state.max(0) as usize)
                .and_then(|item| item.as_value())
                .map(|value| value.to_string_value())
                .or_else(|| Some(option.to_string()));
        }
        Some(option.to_string())
    }

    pub fn process_key(&mut self, session_id: u64, keycode: u32, modifier: i32) -> bool {
        let Some(session) = self.session(session_id) else {
            return false;
        };
        let accepted = session.process_key(keycode, modifier);
        // `key_binder` 的 `select:` 只会登记请求，切方案要在这里做（需要 &mut self）。
        let Some(target) = session.engine.context_mut().take_pending_schema_select() else {
            return accepted;
        };
        let target = if target == ".next" {
            let current = session
                .engine
                .schema()
                .config()
                .get_string("schema/schema_id")
                .unwrap_or_default();
            let list = &session.schema_list;
            let index = list.iter().position(|(id, _)| *id == current).unwrap_or(0);
            let next = list
                .get((index + 1) % list.len().max(1))
                .map(|(id, _)| id.clone());
            match next {
                Some(id) => id,
                None => return accepted,
            }
        } else {
            target
        };
        self.switch_schema(session_id, &target);
        true
    }

    /// 当前输入串。
    pub fn get_input(&mut self, session_id: u64) -> Option<String> {
        self.session(session_id)
            .map(|session| session.engine.context().input().to_string())
    }

    /// 当前方案 id。
    pub fn get_current_schema(&mut self, session_id: u64) -> Option<String> {
        self.session(session_id).and_then(|session| {
            session
                .engine
                .schema()
                .config()
                .get_string("schema/schema_id")
        })
    }

    pub fn add_candidate(&mut self, session_id: u64, text: &str) -> bool {
        self.session(session_id).is_some_and(|session| {
            session.add_candidate(text);
            true
        })
    }

    pub fn add_candidate_with_comment(
        &mut self,
        session_id: u64,
        text: &str,
        comment: &str,
    ) -> bool {
        self.session(session_id).is_some_and(|session| {
            session.add_candidate_with_comment(text, comment);
            true
        })
    }

    pub fn page_candidate_pairs(&mut self, session_id: u64) -> Vec<(String, String)> {
        self.session(session_id)
            .map(Session::page_candidate_pairs)
            .unwrap_or_default()
    }

    pub fn segmentation(&mut self, session_id: u64) -> Option<Vec<(usize, usize, Vec<String>)>> {
        self.session(session_id)
            .map(|session| session.segmentation())
    }

    pub fn candidate_types(&mut self, session_id: u64) -> Option<Vec<String>> {
        self.session(session_id).map(Session::candidate_types)
    }

    pub fn commit_history(&mut self, session_id: u64) -> Option<Vec<String>> {
        self.session(session_id).map(|session| {
            session
                .commit_history()
                .iter()
                .map(|record| record.text.clone())
                .collect()
        })
    }

    pub fn grammar_query(
        &mut self,
        session_id: u64,
        context: &str,
        word: &str,
        is_rear: bool,
    ) -> Option<f64> {
        self.session(session_id)
            .and_then(|session| session.grammar.as_ref())
            .map(|grammar| grammar.query(context, word, is_rear))
    }

    pub fn page_size(&mut self, session_id: u64) -> Option<usize> {
        self.session(session_id).map(|session| session.page_size())
    }

    pub fn page_no(&mut self, session_id: u64) -> Option<usize> {
        self.session(session_id).map(|session| session.page_no())
    }

    pub fn page_candidates(&mut self, session_id: u64) -> Vec<String> {
        self.session(session_id)
            .map(Session::page_candidates)
            .unwrap_or_default()
    }

    pub fn delete_candidate_on_page(&mut self, session_id: u64, index: usize) -> bool {
        self.session(session_id)
            .is_some_and(|session| session.delete_candidate_on_page(index))
    }

    pub fn delete_candidate(&mut self, session_id: u64, index: usize) -> bool {
        self.session(session_id)
            .is_some_and(|session| session.delete_candidate(index))
    }

    pub fn select_candidate_on_page(&mut self, session_id: u64, index: usize) -> bool {
        self.session(session_id)
            .is_some_and(|session| session.select_candidate_on_page(index))
    }

    /// 立刻把用户词典刷进 LevelDB（阻塞）。
    ///
    /// 正常情况下写盘由后台合并写手完成，按键不等 I/O；但「测试断言落盘结果」
    /// 和「进程退出前」需要确定性，所以留一个同步入口。
    pub fn flush_user_dict(&mut self, session_id: u64) -> bool {
        let Some(session) = self.session(session_id) else {
            return false;
        };
        if session.user_dict.is_none() || session.user_db_path.is_none() {
            return false;
        }
        session.persist_user_dict();
        // 写完就关库：这个入口的用途是「让别的进程/句柄能独占打开」，
        // 参考实现的 `UserDb::Close` 也是这个语义。下一次学习会重新开。
        if let Some(mut writer) = session.user_db.take() {
            writer.shutdown();
        }
        true
    }

    pub fn select_candidate(&mut self, session_id: u64, index: usize) -> bool {
        let schema = self.session(session_id).and_then(|session| {
            let candidate = session
                .engine
                .context_mut()
                .menu_mut()
                .and_then(|menu| menu.get_candidate_at(index))?;
            (candidate.candidate_type() == "schema")
                .then(|| candidate.code().map(str::to_string))
                .flatten()
        });
        if let Some(schema_id) = schema {
            return self.switch_schema(session_id, &schema_id);
        }
        self.session(session_id)
            .is_some_and(|session| session.select_candidate(index))
    }

    pub fn page_down(&mut self, session_id: u64) -> bool {
        self.session(session_id)
            .is_some_and(|session| session.page_down())
    }

    pub fn page_up(&mut self, session_id: u64) -> bool {
        self.session(session_id)
            .is_some_and(|session| session.page_up())
    }

    pub fn has_next_page(&mut self, session_id: u64) -> bool {
        self.session(session_id)
            .is_some_and(|session| session.has_next_page())
    }

    pub fn has_prev_page(&mut self, session_id: u64) -> bool {
        self.session(session_id)
            .is_some_and(|session| session.has_prev_page())
    }

    pub fn set_page_size(&mut self, session_id: u64, page_size: usize) -> bool {
        self.session(session_id).is_some_and(|session| {
            session.set_page_size(page_size);
            true
        })
    }

    pub fn set_data_dir(&mut self, dir: impl Into<std::path::PathBuf>) {
        self.data_dir = Some(dir.into());
    }

    /// `Engine::InitializeOptions`：按 schema `switches[].reset` 初始化选项。
    fn apply_schema_switches(session: &mut Session) {
        let Some(list) = session
            .engine
            .schema()
            .config()
            .get_list("switches")
            .cloned()
        else {
            return;
        };
        for item in list.iter() {
            let Some(map) = item.as_map() else {
                continue;
            };
            let reset = map
                .get_value("reset")
                .and_then(|value| value.to_string_value().parse::<i32>().ok())
                .filter(|value| *value >= 0);
            let Some(reset) = reset else {
                continue;
            };
            if let Some(name) = map.get_value("name").map(|value| value.to_string_value()) {
                let enabled = reset != 0;
                session.engine.context_mut().set_option(&name, enabled);
                session.option_state.insert(name, enabled);
            } else if let Some(options) = map.get("options").and_then(config::ConfigItem::as_list) {
                for (index, option) in options.iter().enumerate() {
                    let Some(name) = option.as_value().map(|value| value.to_string_value()) else {
                        continue;
                    };
                    let enabled = index as i32 == reset;
                    session.engine.context_mut().set_option(&name, enabled);
                    session.option_state.insert(name, enabled);
                }
            }
        }
    }

    pub fn switch_schema(&mut self, session_id: u64, schema_id: &str) -> bool {
        let schema_path = self.data_dir.as_ref().and_then(|dir| {
            let plain = dir.join(format!("{schema_id}.schema.yaml"));
            if plain.is_file() {
                return Some(plain);
            }
            let built = dir.join("build").join(format!("{schema_id}.schema.yaml"));
            built.is_file().then_some(built)
        });
        let loaded = schema_path
            .as_ref()
            .and_then(|path| Self::load_schema_config_cached(path).ok());
        let data_dir = self.data_dir.clone();
        let user_dict_name = loaded
            .as_ref()
            .and_then(|config| config.get_string("translator/dictionary"));
        let user_db_tabledb = loaded
            .as_ref()
            .and_then(|config| config.get_string("translator/db_class"))
            .is_some_and(|db_class| db_class == "tabledb");
        let user_dict = user_dict_name
            .as_ref()
            .map(|name| self.ensure_user_dict(name, data_dir.as_deref(), user_db_tabledb));
        let correction_user = user_dict.as_ref().map(UserDictionary::shared_clone);
        let correction_freq_path = self.correction_freq_path.clone();
        let correction_channel_path = self.correction_channel_path.clone();
        let schema_list: Vec<(String, String)> = data_dir.as_ref().map_or_else(Vec::new, |dir| {
            let mut list = Vec::new();
            if let Ok(entries) = std::fs::read_dir(dir) {
                for entry in entries.flatten() {
                    let path = entry.path();
                    let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
                        continue;
                    };
                    let Some(id) = name.strip_suffix(".schema.yaml") else {
                        continue;
                    };
                    let display = config::Config::load_from_file(&path)
                        .ok()
                        .and_then(|config| config.get_string("schema/name"))
                        .unwrap_or_else(|| id.to_string());
                    list.push((id.to_string(), display));
                }
            }
            list.sort();
            list
        });
        self.session(session_id).is_some_and(|session| {
            session.engine.context_mut().clear_unhandled_key_notifier();
            session.switch_schema(schema_id);
            session.schema_list = schema_list.clone();
            // 切换 schema 会重建 Engine/Context，选项回到默认关闭。
            session.engine.context_mut().clear_options();
            session.option_state.clear();
            if let Some(config) = loaded {
                let filters = config.get_list("engine/filters");
                session.t9_filter = filters.is_some_and(|list| {
                    list.iter().any(|item| {
                        item.as_value()
                            .and_then(|value| value.as_str())
                            .is_some_and(|name| name == "t9_filter")
                    })
                });
                session.t9_display_original_preedit = config
                    .get_bool("t9/isDisplayOriginalPreedit")
                    .unwrap_or(false);
                let translators = config.get_list("engine/translators");
                session.enable_encoder = config
                    .get_bool("translator/enable_encoder")
                    .unwrap_or(false);
                session.encode_commit_history = config
                    .get_bool("translator/encode_commit_history")
                    .unwrap_or(false);
                session.max_encode_phrase_length = config
                    .get_int("translator/max_phrase_length")
                    .unwrap_or(0)
                    .max(0) as usize;
                session.table_translator = translators.is_some_and(|list| {
                    list.iter().any(|item| {
                        item.as_value()
                            .and_then(|value| value.as_str())
                            .is_some_and(|name| name == "table_translator")
                    })
                });
                session.schema_list_translator = translators.is_some_and(|list| {
                    list.iter().any(|item| {
                        item.as_value()
                            .and_then(|value| value.as_str())
                            .is_some_and(|name| name == "schema_list_translator")
                    })
                });
                session.switch_translator = translators.is_some_and(|list| {
                    list.iter().any(|item| {
                        item.as_value()
                            .and_then(|value| value.as_str())
                            .is_some_and(|name| name == "switch_translator")
                    })
                });
                session.echo_translator = translators.is_some_and(|list| {
                    list.iter().any(|item| {
                        item.as_value()
                            .and_then(|value| value.as_str())
                            .is_some_and(|name| name == "echo_translator")
                    })
                });
                session.history_translator = translators
                    .is_some_and(|list| {
                        list.iter().any(|item| {
                            item.as_value()
                                .and_then(|value| value.as_str())
                                .is_some_and(|name| name == "history_translator")
                        })
                    })
                    .then(|| HistoryTranslatorConfig {
                        input: config.get_string("history/input").unwrap_or_default(),
                        size: config.get_int("history/size").unwrap_or(1).max(1) as usize,
                        quality: config
                            .get_double("history/initial_quality")
                            .unwrap_or(1000.0),
                    });
                session.t9_date = translators
                    .is_some_and(|list| {
                        list.iter().any(|item| {
                            item.as_value()
                                .and_then(|value| value.as_str())
                                .is_some_and(|name| name == "t9_date_translator")
                        })
                    })
                    .then(|| {
                        plugin_t9::date_translator::DateTranslatorConfig::from_config(&config)
                    });
                *session.engine.schema_mut().config_mut() = config;
                session.engine.apply_schema();
                // `reverse_lookup_translator` 与 `reverse_lookup_translator@ns`
                // 都算，后者配置在 `ns/*` 下。
                let reverse_namespaces: Vec<String> = session
                    .engine
                    .schema()
                    .config()
                    .get_list("engine/translators")
                    .map(|list| {
                        list.iter()
                            .filter_map(|item| {
                                let name = item.as_value()?.as_str()?;
                                if name == "reverse_lookup_translator" {
                                    Some("reverse_lookup".to_string())
                                } else {
                                    name.strip_prefix("reverse_lookup_translator@")
                                        .map(str::to_string)
                                }
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                let reverse_filter = session
                    .engine
                    .schema()
                    .config()
                    .get_list("engine/filters")
                    .and_then(|list| {
                        list.iter().find_map(|item| {
                            let name = item.as_value().and_then(|value| value.as_str())?;
                            if name == "reverse_lookup_filter" {
                                Some("reverse_lookup_filter".to_string())
                            } else {
                                name.strip_prefix("reverse_lookup_filter@")
                                    .map(str::to_string)
                            }
                        })
                    });
                // 切方案先清掉旧组件，避免上一个方案的反查器残留。
                session.reverse_lookups.clear();
                session.reverse_lookup_filter = None;
                if let Some(dir) = data_dir.as_ref() {
                    for namespace in &reverse_namespaces {
                        if let Some(reverse) =
                            gears::reverse_lookup::ReverseLookup::from_config_with_namespace(
                                session.engine.schema().config(),
                                dir,
                                namespace,
                            )
                        {
                            session.reverse_lookups.push(reverse);
                        }
                    }
                    if let Some(name_space) = &reverse_filter {
                        session.reverse_lookup_filter =
                            gears::reverse_lookup::ReverseLookupFilter::from_config(
                                session.engine.schema().config(),
                                dir,
                                name_space,
                            );
                    }
                }
                Self::apply_schema_switches(session);
                plugin_t9::processor::reset_shared_state();
                session.ascii_switch_enabled = session
                    .engine
                    .schema()
                    .config()
                    .get_map("ascii_composer/switch_key")
                    .is_some();
                if let Some(size) = session
                    .engine
                    .schema()
                    .config()
                    .get_int("menu/page_size")
                    .filter(|size| *size > 0)
                {
                    session.set_page_size(size as usize);
                }
                if let Some(dir) = &data_dir {
                    if let Some(dictionary) = session
                        .engine
                        .schema()
                        .config()
                        .get_string("translator/dictionary")
                    {
                        session.attach_dictionary(dir, &dictionary);
                        if let Some(dependencies) = session
                            .engine
                            .schema()
                            .config()
                            .get_list("schema/dependencies")
                        {
                            let names: Vec<String> = dependencies
                                .iter()
                                .filter_map(|item| {
                                    item.as_value()
                                        .and_then(|value| value.as_str())
                                        .map(str::to_string)
                                })
                                .collect();
                            for dependency in names {
                                session.add_dictionary(dir, &dependency);
                            }
                        }
                    }
                    if let Some(dictionary) = session
                        .engine
                        .schema()
                        .config()
                        .get_string("translator/dictionary")
                    {
                        session.attach_reverse(dir, &dictionary);
                    }
                    let translator_config = session.engine.schema().config().clone();
                    for translator in &mut session.translators {
                        translator.configure(&translator_config);
                    }
                    session.user_dict_enabled = translator_config
                        .get_bool("translator/enable_user_dict")
                        .unwrap_or(true);
                }
            }
            for runtime in &session.lua_runtimes {
                if let Ok(runtime) = runtime.lock() {
                    runtime.fini_all_components();
                }
            }
            session.lua_translators.clear();
            session.lua_filters.clear();
            session.lua_runtimes.clear();
            session.syllable_spans.clear();
            if let Some(dir) = &data_dir {
                let mut runtime: Option<std::sync::Arc<std::sync::Mutex<plugin_lua::LuaRuntime>>> =
                    None;
                let mut ensure_runtime = || {
                    runtime
                        .get_or_insert_with(|| {
                            let lua = plugin_lua::LuaRuntime::new();
                            lua.configure_search_paths(dir, dir);
                            std::sync::Arc::new(std::sync::Mutex::new(lua))
                        })
                        .clone()
                };
                let lua_config = session.engine.schema().config().clone();
                let lua_user_db_path = session.user_db_path.clone();
                let lua_dictionary = lua_config.get_string("translator/dictionary");
                let configure_runtime = |lua: &std::sync::Arc<
                    std::sync::Mutex<plugin_lua::LuaRuntime>,
                >| {
                    if let Ok(lua) = lua.lock() {
                        lua.set_schema_config(&lua_config);
                        if let Some(dictionary) = &lua_dictionary
                            && let Some(dir) = &data_dir
                        {
                            let table = artifact_path(dir, &format!("{dictionary}.table.bin"));
                            let prism = artifact_path(dir, &format!("{dictionary}.prism.bin"));
                            if let Ok(dict) = dict::dictionary::open_shared(&table, &prism) {
                                lua.set_dictionary(dict, correction_user.clone());
                                lua.set_data_dir(dir.clone());
                                if let Some(path) = &lua_user_db_path {
                                    lua.set_user_db_path(path.clone());
                                }
                            }
                        }
                        let mut reverse_names = std::collections::BTreeSet::new();
                        if let Some(dictionary) = &lua_dictionary {
                            reverse_names.insert(dictionary.clone());
                        }
                        if let Some(list) = lua_config.get_list("wanxiang_lookup/lookup") {
                            for item in list.iter() {
                                if let Some(name) = item.as_value().and_then(|value| value.as_str())
                                {
                                    reverse_names.insert(name.to_string());
                                }
                            }
                        }
                        if let Some(dir) = &data_dir {
                            for name in reverse_names {
                                let path = artifact_path(dir, &format!("{name}.reverse.bin"));
                                if let Ok(db) = storage::reverse::ReverseDb::load(&path) {
                                    lua.set_reverse_db(&name, db);
                                }
                            }
                        }
                    }
                };
                let segmentor_names: Vec<String> = session
                    .engine
                    .schema()
                    .config()
                    .get_list("engine/segmentors")
                    .map(|segmentors| {
                        segmentors
                            .iter()
                            .filter_map(|item| {
                                item.as_value()
                                    .and_then(|value| value.as_str())
                                    .map(str::to_string)
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                if segmentor_names.iter().any(|name| name == "abc_segmentor") {
                    let schema_config = session.engine.schema().config().clone();
                    session.engine.register_segmentor(
                        "abc_segmentor",
                        std::sync::Arc::new(move || {
                            Box::new(engine::segmentor::AbcSegmentor::from_config(&schema_config))
                        }),
                    );
                }
                if segmentor_names.iter().any(|name| name == "ascii_segmentor") {
                    session.engine.register_segmentor(
                        "ascii_segmentor",
                        std::sync::Arc::new(|| Box::new(engine::segmentor::AsciiSegmentor)),
                    );
                }
                if segmentor_names
                    .iter()
                    .any(|name| name == "fallback_segmentor")
                {
                    session.engine.register_segmentor(
                        "fallback_segmentor",
                        std::sync::Arc::new(|| Box::new(engine::segmentor::FallbackSegmentor)),
                    );
                }
                let affix_segmentors: Vec<String> = segmentor_names
                    .iter()
                    .filter(|name| {
                        *name == "affix_segmentor" || name.starts_with("affix_segmentor@")
                    })
                    .cloned()
                    .collect();
                for name in affix_segmentors {
                    let namespace = name
                        .strip_prefix("affix_segmentor@")
                        .unwrap_or("affix_segmentor")
                        .to_string();
                    let config = session.engine.schema().config().clone();
                    session.engine.register_segmentor(
                        name,
                        std::sync::Arc::new(move || {
                            Box::new(engine::segmentor::AffixSegmentor::from_config(
                                &config, &namespace,
                            ))
                        }),
                    );
                }
                if segmentor_names.iter().any(|name| name == "matcher") {
                    let schema_config = session.engine.schema().config().clone();
                    session.engine.register_segmentor(
                        "matcher",
                        std::sync::Arc::new(move || {
                            Box::new(gears::MatcherWithConfig::from_config(&schema_config))
                        }),
                    );
                }
                if segmentor_names.iter().any(|name| name == "punct_segmentor") {
                    let schema_config = session.engine.schema().config().clone();
                    session.engine.register_segmentor(
                        "punct_segmentor",
                        std::sync::Arc::new(move || {
                            Box::new(gears::PunctSegmentorWithConfig::from_config(&schema_config))
                        }),
                    );
                }
                let punct_translator = session
                    .engine
                    .schema()
                    .config()
                    .get_list("engine/translators")
                    .is_some_and(|list| {
                        list.iter().any(|item| {
                            item.as_value()
                                .and_then(|value| value.as_str())
                                .is_some_and(|name| name == "punct_translator")
                        })
                    });
                if punct_translator {
                    let schema_config = session.engine.schema().config().clone();
                    session.engine.register_translator(
                        "punct_translator",
                        std::sync::Arc::new(move || {
                            Box::new(gears::PunctTranslator::from_config(&schema_config))
                                as Box<dyn engine::translator::Translator>
                        }),
                    );
                }
                let lua_segmentors: Vec<String> = segmentor_names
                    .into_iter()
                    .filter(|name| name.starts_with("lua_segmentor@"))
                    .collect();
                for name in lua_segmentors {
                    let module = name
                        .strip_prefix("lua_segmentor@")
                        .unwrap_or_default()
                        .to_string();
                    let runtime = ensure_runtime();
                    configure_runtime(&runtime);
                    let factory_runtime = runtime.clone();
                    session.engine.register_segmentor(
                        name,
                        std::sync::Arc::new(move || {
                            Box::new(plugin_lua::LuaSegmentor::new(
                                factory_runtime.clone(),
                                module.clone(),
                            ))
                        }),
                    );
                }
                let processor_names: Vec<String> = session
                    .engine
                    .schema()
                    .config()
                    .get_list("engine/processors")
                    .map(|processors| {
                        processors
                            .iter()
                            .filter_map(|item| {
                                item.as_value()
                                    .and_then(|value| value.as_str())
                                    .map(str::to_string)
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                {
                    for name in &processor_names {
                        let Some(module) = name.strip_prefix("lua_processor@") else {
                            continue;
                        };
                        let name = name.to_string();
                        let module = module.to_string();
                        let runtime = ensure_runtime();
                        configure_runtime(&runtime);
                        if let Ok(runtime) = runtime.lock() {
                            runtime.init_component(&module);
                        }
                        let factory_runtime = runtime.clone();
                        let factory_module = module.clone();
                        session.engine.register_processor(
                            name,
                            std::sync::Arc::new(move || {
                                Box::new(LuaPipelineProcessor {
                                    processor: plugin_lua::LuaProcessor::initialized(
                                        factory_runtime.clone(),
                                        factory_module.clone(),
                                    ),
                                })
                            }),
                        );
                    }
                }
                if processor_names.iter().any(|name| name == "t9_processor") {
                    session.engine.register_processor(
                        "t9_processor",
                        std::sync::Arc::new(|| Box::new(plugin_t9::T9Processor::new())),
                    );
                }
                session.chord_enabled = processor_names
                    .iter()
                    .any(|name| name == "chord_composer" || name == "streaming_chord");
                if processor_names.iter().any(|name| name == "chord_composer") {
                    let config = session.engine.schema().config().clone();
                    session.engine.register_processor(
                        "chord_composer",
                        std::sync::Arc::new(move || {
                            if config.has_key("streaming_chord") {
                                Box::new(gears::StreamingChordProcessor::new())
                            } else {
                                Box::new(gears::ChordComposer::from_config(&config))
                            }
                        }),
                    );
                }
                let filter_names: Vec<String> = session
                    .engine
                    .schema()
                    .config()
                    .get_list("engine/filters")
                    .map(|filters| {
                        filters
                            .iter()
                            .filter_map(|item| {
                                item.as_value()
                                    .and_then(|value| value.as_str())
                                    .map(str::to_string)
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                // `cjk_minifier` 是同一过滤器在方案文档里的名字，`@` 后缀是实例名。
                session.charset_filter = filter_names.iter().any(|name| {
                    name == "charset_filter"
                        || name == "cjk_minifier"
                        || name.starts_with("charset_filter@")
                        || name.starts_with("cjk_minifier@")
                }) || session
                    .engine
                    .schema()
                    .config()
                    .get_bool("translator/enable_charset_filter")
                    .unwrap_or(false);
                session.single_char_filter =
                    filter_names.iter().any(|name| name == "single_char_filter");
                session.uniquifier = filter_names.iter().any(|name| name == "uniquifier");
                for name in filter_names {
                    if let Some(option) = name.strip_prefix("simplifier@") {
                        let key = format!("{option}/opencc_config");
                        let config =
                            session
                                .engine
                                .schema()
                                .config()
                                .get_string(&key)
                                .or_else(|| {
                                    session
                                        .engine
                                        .schema()
                                        .config()
                                        .get_map(option)
                                        .and_then(|map| map.get_value("opencc_config"))
                                        .and_then(|value| value.as_str())
                                        .map(str::to_string)
                                });
                        if let Some(config) = config {
                            session.attach_simplifier(option, dir, &config);
                        }
                        continue;
                    }
                    let Some(module) = name.strip_prefix("lua_filter@") else {
                        continue;
                    };
                    let runtime = ensure_runtime();
                    configure_runtime(&runtime);
                    let namespace = module
                        .trim_start_matches('*')
                        .split('@')
                        .next()
                        .unwrap_or(module);
                    let tags = session
                        .engine
                        .schema()
                        .config()
                        .get_list(&format!("{namespace}/tags"))
                        .or_else(|| {
                            session
                                .engine
                                .schema()
                                .config()
                                .get_list(&format!("{module}/tags"))
                        })
                        .map(|list| {
                            list.iter()
                                .filter_map(|item| {
                                    item.as_value().map(|value| value.to_string_value())
                                })
                                .collect::<Vec<_>>()
                        })
                        .unwrap_or_default();
                    session
                        .lua_filters
                        .push(plugin_lua::LuaFilter::new(runtime, module).with_tags(tags));
                }
                if session.simplifiers.is_empty()
                    && let Some(config) = session
                        .engine
                        .schema()
                        .config()
                        .get_string("simplifier/opencc_config")
                {
                    session.attach_simplifier("legacy", dir, &config);
                    session.option_state.insert("legacy".to_string(), true);
                }
                if let Some(translators) = session
                    .engine
                    .schema()
                    .config()
                    .get_list("engine/translators")
                {
                    for item in translators.iter() {
                        let Some(name) = item.as_value().and_then(|value| value.as_str()) else {
                            continue;
                        };
                        let Some(module) = name.strip_prefix("lua_translator@") else {
                            continue;
                        };
                        let runtime = ensure_runtime();
                        configure_runtime(&runtime);
                        session
                            .lua_translators
                            .push(plugin_lua::LuaTranslator::new(runtime, module));
                    }
                }
                if let Some(runtime) = runtime {
                    session.lua_runtimes.push(runtime);
                }
            }
            if let Some(dir) = &data_dir
                && let Some(dictionary) = session
                    .engine
                    .schema()
                    .config()
                    .get_string("translator/dictionary")
                && let Some(translators) = session
                    .engine
                    .schema()
                    .config()
                    .get_list("engine/translators")
                && translators.iter().any(|item| {
                    item.as_value()
                        .and_then(|value| value.as_str())
                        .is_some_and(|name| name == "correction_translator" || name == "correction")
                })
            {
                let table = artifact_path(dir, &format!("{dictionary}.table.bin"));
                let prism = artifact_path(dir, &format!("{dictionary}.prism.bin"));
                if let Ok(dict) = dict::dictionary::open_shared(&table, &prism) {
                    let config = session.engine.schema().config();
                    let patch_version = config.get_int("correction/patch_version").unwrap_or(0);
                    // 校正词典 patch_version < 2 时
                    // 旧 custom.yaml 的调参键一律忽略，只用插件内置默认值。
                    let legacy_tuning = patch_version < 2;
                    let tuned = |key: &str| {
                        legacy_tuning
                            && matches!(
                                key,
                                "lambda"
                                    | "margin"
                                    | "sigma_x"
                                    | "sigma_y"
                                    | "min_frac_empty"
                                    | "margin_empty"
                                    | "dead_end_len"
                                    | "min_frac_prefix"
                                    | "min_frac_word"
                                    | "dir_prior_h"
                                    | "dir_prior_d"
                                    | "dir_prior_v"
                                    | "use_mlp"
                            )
                    };
                    let get_f = |key: &str, default: f32| {
                        if tuned(key) {
                            default
                        } else {
                            config
                                .get_double(&format!("correction/{key}"))
                                .map_or(default, |value| value as f32)
                        }
                    };
                    let get_i = |key: &str, default: usize| {
                        if tuned(key) {
                            default
                        } else {
                            config
                                .get_int(&format!("correction/{key}"))
                                .map_or(default, |value| value.max(0) as usize)
                        }
                    };
                    let correction_config = CorrectionConfig {
                        enable: config.get_bool("correction/enable").unwrap_or(false),
                        lambda: get_f("lambda", 1.0),
                        margin: get_f("margin", 2.0),
                        max_candidates: get_i("max_candidates", 3),
                        min_code_length: get_i("min_code_length", 2),
                        sigma_x: get_f("sigma_x", 0.272),
                        sigma_y: get_f("sigma_y", 0.206),
                        dir_prior_h: get_f("dir_prior_h", 0.0),
                        dir_prior_d: get_f("dir_prior_d", -1.52),
                        dir_prior_v: get_f("dir_prior_v", -2.56),
                        min_frac_empty: get_f("min_frac_empty", 0.0),
                        margin_empty: get_f("margin_empty", 0.0),
                        dead_end_len: get_i("dead_end_len", 4),
                        min_frac_prefix: get_f("min_frac_prefix", 0.50),
                        min_frac_word: get_f("min_frac_word", 0.20),
                        use_mlp: if legacy_tuning {
                            false
                        } else {
                            config.get_bool("correction/use_mlp").unwrap_or(false)
                        },
                    };
                    let freq_path = config
                        .get_string("correction/freq_path")
                        .map(std::path::PathBuf::from)
                        .or_else(|| correction_freq_path.clone())
                        .unwrap_or_else(|| dir.join(format!("{dictionary}.freq.bin")));
                    let mut freq = plugin_correction::geometry::FreqTable::new();
                    freq.load(&freq_path);
                    let mut translator = CorrectionTranslator::new(
                        dict,
                        correction_user.clone(),
                        correction_config,
                        freq.loaded().then_some(freq),
                        dictionary,
                    );
                    let tags = config
                        .get_list("correction/tags")
                        .or_else(|| config.get_list("translator/tags"))
                        .map(|list| {
                            list.iter()
                                .filter_map(|item| {
                                    item.as_value().map(|value| value.to_string_value())
                                })
                                .collect::<Vec<_>>()
                        })
                        .unwrap_or_default();
                    translator.set_tags(tags);
                    let channel_path = config
                        .get_string("correction/channel_path")
                        .map(std::path::PathBuf::from)
                        .or_else(|| correction_channel_path.clone());
                    if let Some(channel_path) = channel_path {
                        let channel = plugin_correction::channel::ChannelModel::open(
                            channel_path.to_string_lossy().as_ref(),
                        );
                        translator = translator.with_channel(channel);
                    }
                    session.correction = Some(translator);
                }
            }
            let predictor_enabled = {
                let config = session.engine.schema().config();
                let has = |path: &str, name: &str| {
                    config.get_list(path).is_some_and(|list| {
                        list.iter().any(|item| {
                            item.as_value()
                                .and_then(|value| value.as_str())
                                .is_some_and(|value| value == name)
                        })
                    })
                };
                has("engine/processors", "predictor")
                    || has("engine/translators", "predict_translator")
            };
            if let Some(dir) = &data_dir
                && predictor_enabled
            {
                let db_name = session
                    .engine
                    .schema()
                    .config()
                    .get_string("predictor/db")
                    .unwrap_or_else(|| "predict.db".to_string());
                let max_iterations = session
                    .engine
                    .schema()
                    .config()
                    .get_int("predictor/max_iterations")
                    .unwrap_or(0) as i32;
                let max_candidates = session
                    .engine
                    .schema()
                    .config()
                    .get_int("predictor/max_candidates")
                    .unwrap_or(0) as i32;
                if let Ok(predictor) =
                    PredictEngine::from_path(dir.join(&db_name), max_iterations, max_candidates)
                {
                    session.predictor = Some(predictor);
                }
            }
            if let Some(dir) = &data_dir
                && let Some(language) = session
                    .engine
                    .schema()
                    .config()
                    .get_string("grammar/language")
            {
                let path = dir.join(format!("{language}.gram"));
                if let Ok(db) = GramDb::open(&path) {
                    session.grammar = Some(Octagram::from_config(
                        session.engine.schema().config(),
                        Some(db),
                    ));
                }
            }
            if let Some(user_dict) = user_dict {
                // 词典内容由 `ensure_user_dict` 一次性装好（常驻用户
                // 词典一致），这里只把句柄交给会话。
                session.user_db_tabledb = user_db_tabledb;
                let db_path = data_dir
                    .as_ref()
                    .zip(user_dict_name.as_ref())
                    .map(|(dir, name)| {
                        if user_db_tabledb {
                            dir.join(format!("{name}.userdb.txt"))
                        } else {
                            dir.join(format!("{name}.userdb"))
                        }
                    });
                match db_path {
                    Some(path) => session.attach_user_dict_with_path(user_dict, path),
                    None => session.attach_user_dict(user_dict),
                }
            }
            let runtimes = session.lua_runtimes.clone();
            for runtime in runtimes {
                session
                    .engine
                    .context_mut()
                    .connect_unhandled_key(move |_ctx, key| {
                        if let Ok(runtime) = runtime.lock() {
                            runtime.notify_unhandled_key(key.keycode(), key.modifier());
                        }
                    });
            }
            true
        })
    }

    pub fn lookup(&mut self, session_id: u64, input: &str) -> Vec<String> {
        self.session(session_id)
            .map(|session| session.lookup(input))
            .unwrap_or_default()
    }

    pub fn lookup_text(&mut self, session_id: u64, text: &str) -> Option<String> {
        self.session(session_id)
            .and_then(|session| session.lookup_text(text))
    }

    pub fn schema_string(&mut self, session_id: u64, key: &str) -> Option<String> {
        self.session(session_id)
            .and_then(|session| session.engine.schema().config().get_string(key))
    }

    pub fn commit_text_typed(&mut self, session_id: u64, text: &str, commit_type: &str) -> bool {
        let Some(session) = self.session(session_id) else {
            return false;
        };
        session.commit_text_typed(text, commit_type);
        true
    }

    pub fn commit_text(&mut self, session_id: u64, text: &str) -> bool {
        self.session(session_id).is_some_and(|session| {
            session.commit_text(text);
            true
        })
    }

    pub fn commit(&mut self, session_id: u64) -> Option<String> {
        self.session(session_id).and_then(Session::commit)
    }

    pub fn set_option(&mut self, name: &str, value: bool) {
        self.options.insert(name.to_string(), value);
        for session in self.sessions.values_mut() {
            session.option_state.insert(name.to_string(), value);
            // `Engine::OnOptionUpdate`：选项必须写入 Context，条件组件、
            // Lua `ctx:get_option` 与 ascii_mode 依赖它。
            session.engine.context_mut().set_option(name, value);
            for runtime in &session.lua_runtimes {
                if let Ok(runtime) = runtime.lock() {
                    runtime.fire_option(name);
                }
            }
            if name == "prediction" {
                session.refresh_prediction();
            }
        }
    }

    pub fn get_option(&self, name: &str) -> bool {
        // 有活动 session 时反映其 Context；无 session 时回退到全局默认。
        if let Some(session) = self.sessions.values().next() {
            return session.engine.context().get_option(name);
        }
        self.options.get(name).copied().unwrap_or(false)
    }

    pub fn set_user_config_string(&mut self, key: &str, value: &str) -> bool {
        self.user_config
            .insert(key.to_string(), ConfigValue::String(value.to_string()));
        true
    }

    pub fn get_user_config_string(&self, key: &str) -> Option<&str> {
        match self.user_config.get(key) {
            Some(ConfigValue::String(value)) => Some(value),
            _ => None,
        }
    }

    pub fn set_user_config_bool(&mut self, key: &str, value: bool) -> bool {
        self.user_config
            .insert(key.to_string(), ConfigValue::Bool(value));
        true
    }

    pub fn get_user_config_bool(&self, key: &str) -> Option<bool> {
        match self.user_config.get(key) {
            Some(ConfigValue::Bool(value)) => Some(*value),
            _ => None,
        }
    }

    /// 解析并缓存方案配置。
    ///
    /// 方案配置按文件签名（mtime + 长度）缓存，重新部署后自动失效。
    pub fn load_schema_config_cached(schema_path: &Path) -> std::io::Result<config::Config> {
        use std::sync::{Mutex, OnceLock};
        type ConfigCache =
            std::collections::HashMap<std::path::PathBuf, (u64, u64, config::Config)>;
        static CACHE: OnceLock<Mutex<ConfigCache>> = OnceLock::new();

        let signature = |path: &Path| -> Option<(u64, u64)> {
            let meta = std::fs::metadata(path).ok()?;
            let mtime = meta
                .modified()
                .ok()
                .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|delta| delta.as_secs())
                .unwrap_or(0);
            Some((mtime, meta.len()))
        };
        // 排查用：`XIME_NO_CONFIG_CACHE=1` 关掉缓存，排除缓存导致的陈旧配置。
        if std::env::var_os("XIME_NO_CONFIG_CACHE").is_some() {
            return Self::load_schema_config(schema_path);
        }
        let Some((mtime, len)) = signature(schema_path) else {
            // 文件都不在，交给原实现报错。
            return Self::load_schema_config(schema_path);
        };

        let cache = CACHE.get_or_init(|| Mutex::new(std::collections::HashMap::new()));
        {
            let cache = cache
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            if let Some((cached_mtime, cached_len, config)) = cache.get(schema_path)
                && (*cached_mtime, *cached_len) == (mtime, len)
            {
                return Ok(config.clone());
            }
        }
        let config = Self::load_schema_config(schema_path)?;
        let mut cache = cache
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        cache.insert(schema_path.to_path_buf(), (mtime, len, config.clone()));
        Ok(config)
    }

    pub fn load_schema_config(schema_path: &Path) -> std::io::Result<config::Config> {
        let file_name = schema_path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or_default();
        let stem = file_name
            .strip_suffix(".schema.yaml")
            .ok_or_else(|| std::io::Error::other("schema file name"))?;
        let dir = schema_path.parent().unwrap_or_else(|| Path::new("."));
        // `default.custom.yaml` 先应用到 `default` 预设，再供 schema `import_preset`。
        let default_preset = patched_preset(dir, "default");
        let loader_preset = default_preset.clone();
        let loader = move |resource: &str| {
            if resource == "default"
                && let Some(preset) = &loader_preset
            {
                return Some(preset.clone());
            }
            let plain = dir.join(format!("{resource}.yaml"));
            if plain.is_file() {
                return std::fs::read_to_string(plain).ok();
            }
            std::fs::read_to_string(dir.join(format!("{resource}.schema.yaml"))).ok()
        };
        let mut compiler = config::ConfigCompiler::new(&loader);
        let mut config = compiler
            .compile(stem)
            .map_err(|error| std::io::Error::other(error.to_string()))?;
        let custom = schema_path.with_file_name(format!("{stem}.custom.yaml"));
        if let Ok(patch) = config::Config::load_from_file(&custom) {
            apply_config_patch(&mut config, &patch);
        }
        apply_default_preset_fallback(&mut config, default_preset.as_deref());
        Ok(config)
    }

    /// 由已编译 table/prism 生成 `<name>.reverse.bin`。
    pub fn compile_reverse_dictionary(
        &self,
        name: &str,
        data_dir: impl AsRef<Path>,
    ) -> std::io::Result<bool> {
        let data_dir = data_dir.as_ref();
        let table_path = artifact_path(data_dir, &format!("{name}.table.bin"));
        let prism_path = artifact_path(data_dir, &format!("{name}.prism.bin"));
        if !table_path.is_file() || !prism_path.is_file() {
            return Ok(false);
        }
        let reverse_path = data_dir.join(format!("{name}.reverse.bin"));
        if is_up_to_date(&table_path, &reverse_path) {
            return Ok(true);
        }
        let dictionary = dict::dictionary::Dictionary::open(&table_path, &prism_path)?;
        let syllabary: Vec<String> = (0..dictionary.table().num_syllables())
            .map(|id| dictionary.table().get_syllable_by_id(id as i32))
            .collect();
        let dict_yaml = data_dir.join(format!("{name}.dict.yaml"));
        let id_by_syllable: BTreeMap<&str, i32> = syllabary
            .iter()
            .enumerate()
            .map(|(index, syllable)| (syllable.as_str(), index as i32))
            .collect();
        let mut entries = Vec::new();
        if dict_yaml.is_file() {
            for entry in dict::dictionary::collect_source_entries(&[&dict_yaml])? {
                let code: Vec<i32> = entry
                    .code
                    .iter()
                    .filter_map(|syllable| id_by_syllable.get(syllable.as_str()).copied())
                    .collect();
                if !code.is_empty() && code.len() == entry.code.len() {
                    entries.push(storage::reverse::ReverseCodeEntry::new(
                        entry.text,
                        code,
                        entry.weight,
                    ));
                }
            }
        }
        if entries.is_empty() {
            // 没有源词典时退回单音节表查询（预编译词典场景）。
            for id in 0..dictionary.table().num_syllables() {
                let mut accessor = dictionary.table().query_words(id as i32);
                while let Some(entry) = accessor.entry() {
                    let text = dictionary.table().get_entry_text(entry);
                    entries.push(storage::reverse::ReverseCodeEntry::new(
                        text,
                        vec![id as i32],
                        0.0,
                    ));
                    if !accessor.next() {
                        break;
                    }
                }
            }
        }
        let stems: BTreeMap<String, BTreeSet<String>> = if dict_yaml.is_file() {
            dict::dictionary::collect_stems(&[&dict_yaml])?
        } else {
            BTreeMap::new()
        };
        let dict_checksum = dictionary.table().dict_file_checksum();
        let reverse =
            storage::reverse::ReverseDb::build_codes(&syllabary, &entries, &stems, dict_checksum)
                .map_err(|error| std::io::Error::other(error.to_string()))?;
        reverse
            .save(data_dir.join(format!("{name}.reverse.bin")))
            .map_err(|error| std::io::Error::other(error.to_string()))?;
        Ok(true)
    }

    /// 编译 schema 声明的词典：读取 `translator/dictionary`，在 data_dir 中查找
    /// `<name>.dict.yaml` 并生成 table/prism。返回是否编译。
    pub fn deploy_schema(
        &self,
        schema_path: impl AsRef<Path>,
        data_dir: impl AsRef<Path>,
    ) -> std::io::Result<bool> {
        let schema_path = schema_path.as_ref();
        self.deploy_schema_with_checksum(schema_path, data_dir.as_ref(), schema_path)
    }

    /// `checksum_source` 是 `DictCompiler::Compile(schema_file)` 实际读取的
    /// 文件；deploy 时用 `build/<id>.schema.yaml`，单独调用时用源 schema。
    fn deploy_schema_with_checksum(
        &self,
        schema_path: &Path,
        data_dir: &Path,
        checksum_source: &Path,
    ) -> std::io::Result<bool> {
        let config = Self::load_schema_config(schema_path)?;
        let mut dictionaries = Vec::new();
        if let Some(dictionary) = config.get_string("translator/dictionary") {
            dictionaries.push(dictionary);
        }
        if let Some(dependencies) = config.get_list("schema/dependencies") {
            for item in dependencies.iter() {
                if let Some(name) = item.as_value().and_then(|value| value.as_str())
                    && !dictionaries.iter().any(|existing| existing == name)
                {
                    dictionaries.push(name.to_string());
                }
            }
        }
        let dict_paths: Vec<std::path::PathBuf> = dictionaries
            .iter()
            .map(|name| data_dir.join(format!("{name}.dict.yaml")))
            .filter(|path| path.is_file())
            .collect();
        let char_codes = collect_char_codes(&dict_paths)?;
        let mut compiled = false;
        for dictionary in dictionaries {
            let dict_yaml = data_dir.join(format!("{dictionary}.dict.yaml"));
            // 已编译产物可能在 `build/` 里，先看现成的再决定是否重编。
            let built_table = artifact_path(data_dir, &format!("{dictionary}.table.bin"));
            let built_prism = artifact_path(data_dir, &format!("{dictionary}.prism.bin"));
            let table = data_dir.join(format!("{dictionary}.table.bin"));
            let prism = data_dir.join(format!("{dictionary}.prism.bin"));
            if !dict_yaml.is_file() {
                if built_table.is_file() && built_prism.is_file() {
                    compiled = true;
                    continue;
                }
                return Err(std::io::Error::new(
                    std::io::ErrorKind::NotFound,
                    format!("missing dictionary: {dictionary}.dict.yaml"),
                ));
            }
            // prism 还依赖 schema 的 `speller/algebra`，schema 更新后必须重建。
            let default_custom = data_dir.join("default.custom.yaml");
            if is_up_to_date(&dict_yaml, &built_table)
                && is_up_to_date(&dict_yaml, &built_prism)
                && is_up_to_date(schema_path, &built_prism)
                && (!default_custom.is_file() || is_up_to_date(&default_custom, &built_prism))
            {
                compiled = true;
                continue;
            }
            // 依赖词典（`schema/dependencies`，例如五笔方案依赖拼音）必须用它
            // **自己的** schema 来编棱柱：棱柱的拼写规则来自 `speller/algebra`，
            // 用宿主方案的规则编出来，`wq`→`完全`（拼音首字母缩写）这类匹配就没了。
            // 参考实现的棱柱按词典名落地，谁编都只按该词典对应的方案。
            let own_schema = data_dir.join(format!("{dictionary}.schema.yaml"));
            let dict_config = if own_schema.is_file() && own_schema != schema_path {
                Self::load_schema_config(&own_schema).unwrap_or_else(|_| config.clone())
            } else {
                config.clone()
            };
            let dict_checksum_source = if own_schema.is_file() && own_schema != schema_path {
                own_schema.as_path()
            } else {
                checksum_source
            };
            let schema_checksum =
                dict::dictionary::checksum_file(dict_checksum_source).unwrap_or(0);
            DictCompiler::compile_with_schema_checksum(
                &[dict_yaml],
                &table,
                &prism,
                &char_codes,
                Some(&dict_config),
                schema_checksum,
            )?;
            compiled = true;
            let _ = self.compile_reverse_dictionary(&dictionary, data_dir);
        }
        // 词典扩展包：沿用主码表的音节表，只产出 `<pack>.table.bin`。
        if let Some(primary) = config.get_string("translator/dictionary") {
            let pack_names: Vec<String> = config
                .get_list("translator/packs")
                .map(|list| {
                    list.iter()
                        .filter_map(|item| item.as_value().map(|value| value.to_string_value()))
                        .collect()
                })
                .unwrap_or_default();
            if !pack_names.is_empty() {
                let primary_table = artifact_path(data_dir, &format!("{primary}.table.bin"));
                match table_syllabary(&primary_table) {
                    Ok(syllabary) => {
                        for pack in pack_names {
                            let pack_yaml = data_dir.join(format!("{pack}.dict.yaml"));
                            let pack_table = data_dir.join(format!("{pack}.table.bin"));
                            if !pack_yaml.is_file() || is_up_to_date(&pack_yaml, &pack_table) {
                                continue;
                            }
                            if let Err(error) = DictCompiler::compile_pack(
                                &[pack_yaml.as_path()],
                                &pack_table,
                                &syllabary,
                            ) {
                                eprintln!("[deploy] {pack}: 扩展包编译失败 {error}");
                            } else {
                                compiled = true;
                            }
                        }
                    }
                    Err(error) => eprintln!("[deploy] 扩展包跳过：{error}"),
                }
            }
        }
        Ok(compiled)
    }

    /// 校验一份 YAML 能否被配置层解析。
    pub fn validate_config_file(&self, path: impl AsRef<Path>) -> bool {
        config::Config::load_from_file(path).is_ok()
    }

    /// 最小部署：扫描 userDataDir 下的 `*.schema.yaml`，写出 manifest 与部署标记。
    pub fn deploy(&self, user_data_dir: impl AsRef<Path>) -> std::io::Result<usize> {
        let dir = user_data_dir.as_ref();
        std::fs::create_dir_all(dir)?;
        let build_dir = dir.join("build");
        std::fs::create_dir_all(&build_dir)?;

        // 编译产物格式版本不一致时先清掉旧产物：引擎升级改了编译逻辑后，
        // 旧的 `*.table.bin` 用 mtime 判断「还在有效期内」，会一直不重建，
        // 表现为「某些编码的候选和参考实现不一致」。
        let format_file = build_dir.join(COMPILE_FORMAT_FILE);
        let current = std::fs::read_to_string(&format_file)
            .ok()
            .and_then(|text| text.trim().parse::<u32>().ok());
        if current != Some(COMPILE_FORMAT) {
            if let Ok(entries) = std::fs::read_dir(&build_dir) {
                for entry in entries.flatten() {
                    let name = entry.file_name().to_string_lossy().to_string();
                    if name.ends_with(".table.bin")
                        || name.ends_with(".prism.bin")
                        || name.ends_with(".reverse.bin")
                    {
                        let _ = std::fs::remove_file(entry.path());
                    }
                }
            }
            let _ = std::fs::write(&format_file, format!("{COMPILE_FORMAT}\n"));
        }
        if let Some(default_yaml) = patched_preset(dir, "default") {
            std::fs::write(build_dir.join("default.yaml"), default_yaml)?;
        }
        let mut schemas = Vec::new();
        let mut errors = Vec::new();
        let mut warnings = Vec::new();
        if let Ok(entries) = std::fs::read_dir(dir) {
            for entry in entries.flatten() {
                let name = entry.file_name();
                let Some(name) = name.to_str() else {
                    continue;
                };
                if let Some(id) = name.strip_suffix(".schema.yaml") {
                    schemas.push(id.to_string());
                    if let Ok(config) = Self::load_schema_config(&entry.path()) {
                        for section in ["engine/filters", "engine/translators"] {
                            if let Some(list) = config.get_list(section) {
                                for item in list.iter() {
                                    if let Some(name) =
                                        item.as_value().and_then(|value| value.as_str())
                                        && name.contains("lua_")
                                    {
                                        warnings.push(format!("{id}: {section}: {name}"));
                                    }
                                }
                            }
                        }
                    }
                    let build_schema = build_dir.join(format!("{id}.schema.yaml"));
                    if let Ok(config) = Self::load_schema_config(&entry.path())
                        && let Ok(text) = config.to_yaml_string()
                    {
                        let _ = std::fs::write(&build_schema, text);
                    }
                    if let Err(error) =
                        self.deploy_schema_with_checksum(entry.path().as_path(), dir, &build_schema)
                    {
                        errors.push(format!("{id}: {error}"));
                    }
                }
            }
        }
        schemas.sort();
        // deploy 把编译产物放在 build/；同步复制一份，保持目录布局兼容。
        if let Ok(entries) = std::fs::read_dir(dir) {
            for entry in entries.flatten() {
                let name = entry.file_name();
                let Some(name) = name.to_str() else {
                    continue;
                };
                if [
                    ".table.bin",
                    ".prism.bin",
                    ".reverse.bin",
                    ".gram",
                    ".predict.db",
                ]
                .iter()
                .any(|suffix| name.ends_with(suffix))
                {
                    let _ = std::fs::copy(entry.path(), build_dir.join(name));
                }
            }
        }
        std::fs::write(dir.join("xime_deploy_manifest.txt"), schemas.join("\n"))?;
        if let Ok(entries) = std::fs::read_dir(dir) {
            for entry in entries.flatten() {
                let name = entry.file_name();
                let Some(name) = name.to_str() else {
                    continue;
                };
                if let Some(id) = name.strip_suffix(".table.bin")
                    && let Ok(table) = storage::table::Table::load(entry.path())
                    && table.num_entries() == 0
                {
                    warnings.push(format!("{id}: table 为空，自动注音可能缺少单字表"));
                }
            }
        }
        if !errors.is_empty() {
            std::fs::write(dir.join("xime_deploy_errors.txt"), errors.join("\n"))?;
        }
        if !warnings.is_empty() {
            std::fs::write(dir.join("xime_deploy_warnings.txt"), warnings.join("\n"))?;
        }
        std::fs::write(dir.join(".xime_deployed"), b"deployed")?;
        Ok(schemas.len())
    }

    pub fn save_user_config(&self, path: impl AsRef<Path>) -> std::io::Result<()> {
        let mut text = String::new();
        for (key, value) in &self.user_config {
            match value {
                ConfigValue::String(value) => {
                    text.push_str(&format!("{key}=s:{value}\n"));
                }
                ConfigValue::Bool(value) => {
                    text.push_str(&format!("{key}=b:{value}\n"));
                }
            }
        }
        std::fs::write(path, text)
    }

    pub fn load_user_config(&mut self, path: impl AsRef<Path>) -> std::io::Result<usize> {
        let text = std::fs::read_to_string(path)?;
        let mut loaded = 0;
        for line in text.lines() {
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            if let Some(value) = value.strip_prefix("s:") {
                self.set_user_config_string(key, value);
                loaded += 1;
            } else if let Some(value) = value.strip_prefix("b:")
                && let Ok(value) = value.parse::<bool>()
            {
                self.set_user_config_bool(key, value);
                loaded += 1;
            }
        }
        Ok(loaded)
    }

    pub fn user_dict(&mut self, name: &str) -> &mut UserDictionary {
        self.user_dicts.entry(name.to_string()).or_default()
    }

    pub fn sync_user_dict_to_leveldb(&mut self, name: &str, path: impl AsRef<Path>) -> bool {
        let mut db = dict::user_db::LevelDbUserDb::new(path.as_ref()).with_name(name);
        self.user_dict(name).sync_to_leveldb(&mut db)
    }

    pub fn load_user_dict_from_leveldb(&mut self, name: &str, path: impl AsRef<Path>) -> usize {
        let mut db = dict::user_db::LevelDbUserDb::new(path.as_ref()).with_name(name);
        self.user_dict(name).load_from_leveldb(&mut db)
    }

    /// 取（必要时装上）某本用户词典。
    ///
    /// 的 `Schema`/`UserDictionary` 常驻模型：音节表与 `.userdb`
    /// 只读一次，之后各会话 `shared_clone()` 共用；不再每次切方案重扫。
    fn ensure_user_dict(
        &mut self,
        name: &str,
        data_dir: Option<&Path>,
        tabledb: bool,
    ) -> UserDictionary {
        let loaded_key = format!("{name}\u{1}{tabledb}");
        let already_loaded = self.loaded_user_dicts.contains(&loaded_key);
        let entry = self.user_dicts.entry(name.to_string()).or_default();
        if already_loaded {
            return entry.shared_clone();
        }
        if let Some(dir) = data_dir {
            let table_path = artifact_path(dir, &format!("{name}.table.bin"));
            let prism_path = artifact_path(dir, &format!("{name}.prism.bin"));
            // 码表本身也走进程级共享（见 dict::dictionary::open_shared）。
            if let Ok(dictionary) = dict::dictionary::open_shared(&table_path, &prism_path) {
                let syllabary = (0..dictionary.table().num_syllables())
                    .map(|id| dictionary.table().get_syllable_by_id(id as i32))
                    .collect();
                entry.set_syllabary(syllabary);
            }
            if tabledb {
                let text_path = dir.join(format!("{name}.userdb.txt"));
                if let Ok(text) = std::fs::read_to_string(&text_path) {
                    entry.import_tsv(&text);
                }
            } else {
                let db_path = dir.join(format!("{name}.userdb"));
                if db_path.exists() {
                    let mut db = dict::user_db::LevelDbUserDb::new(&db_path);
                    entry.load_from_leveldb(&mut db);
                }
            }
        }
        self.loaded_user_dicts.insert(loaded_key);
        entry.shared_clone()
    }

    fn recover_user_dicts(&self, dir: &Path) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|ext| ext.to_str()) != Some("userdb") {
                continue;
            }
            let Some(name) = path.file_stem().and_then(|name| name.to_str()) else {
                continue;
            };
            let mut db = dict::user_db::LevelDbUserDb::new(&path).with_name(name);
            if !db.open() {
                let _ = db.remove();
                if !db.open() {
                    continue;
                }
            }
            let has_records = db
                .query_all()
                .iter()
                .any(|(key, _)| !key.starts_with('\u{1}') && !key.starts_with('/'));
            if has_records {
                continue;
            }
            let backup = dir
                .join("sync")
                .join("user_dict")
                .join(format!("{name}.userdb.txt"));
            let Ok(text) = std::fs::read_to_string(backup) else {
                continue;
            };
            let mut dict = dict::user_dictionary::UserDictionary::new();
            dict.import_tsv(&text);
            dict.sync_to_leveldb(&mut db);
        }
    }

    /// 的最小任务集。
    pub fn run_task(&mut self, name: &str) -> bool {
        let Some(dir) = self.data_dir.clone() else {
            return false;
        };
        match name {
            "prebuild" | "prebuild_all_schemas" => self.deploy(&dir).is_ok(),
            "user_dict_sync" => true,
            "user_dict_recovery" | "user_dict_upgrade" => {
                self.recover_user_dicts(&dir);
                true
            }
            "cleanup_trash" => {
                let trash = dir.join("trash");
                !trash.exists() || std::fs::remove_dir_all(trash).is_ok()
            }
            "clean_old_logs" => {
                let log_dir = dir.join("log");
                if !log_dir.exists() {
                    return true;
                }
                let Ok(entries) = std::fs::read_dir(log_dir) else {
                    return false;
                };
                for entry in entries.flatten() {
                    let path = entry.path();
                    if path.extension().and_then(|ext| ext.to_str()) == Some("log") {
                        let _ = std::fs::remove_file(path);
                    }
                }
                true
            }
            "backup_config_files" => {
                let backup = dir.join("backup_config");
                if std::fs::create_dir_all(&backup).is_err() {
                    return false;
                }
                let Ok(entries) = std::fs::read_dir(&dir) else {
                    return false;
                };
                for entry in entries.flatten() {
                    let path = entry.path();
                    if path.extension().and_then(|ext| ext.to_str()) == Some("yaml") {
                        let Some(file_name) = path.file_name() else {
                            continue;
                        };
                        let _ = std::fs::copy(&path, backup.join(file_name));
                    }
                }
                true
            }
            other => levers::Deployer::new(&dir).run_task(other),
        }
    }

    pub fn read_user_dict_text(&mut self, name: &str) -> String {
        self.user_dict(name).export_text()
    }

    pub fn import_user_dict_text(&mut self, name: &str, text: &str) -> usize {
        self.user_dict(name).import_text(text)
    }

    pub fn export_user_dict(
        &mut self,
        name: &str,
        path: impl AsRef<Path>,
    ) -> std::io::Result<usize> {
        let text = self.user_dict(name).export_tsv(name);
        let count = text
            .lines()
            .filter(|line| !line.is_empty() && !line.starts_with('#'))
            .count();
        std::fs::write(path, text)?;
        Ok(count)
    }

    pub fn import_user_dict_file(
        &mut self,
        name: &str,
        path: impl AsRef<Path>,
    ) -> std::io::Result<usize> {
        let text = std::fs::read_to_string(path)?;
        if text.starts_with("# Rime user dictionary")
            || text.lines().any(|line| line.starts_with("#@"))
        {
            Ok(self.user_dict(name).import_tsv(&text))
        } else {
            Ok(self.import_user_dict_text(name, &text))
        }
    }

    pub fn restore_user_dict_file(
        &mut self,
        name: &str,
        path: impl AsRef<Path>,
    ) -> std::io::Result<usize> {
        self.import_user_dict_file(name, path)
    }

    /// 当前输入串（不重建候选菜单）。
    ///
    /// 不重建候选，只取输入串；按键路径上频繁调用。
    pub fn input(&mut self, session_id: u64) -> Option<String> {
        self.session(session_id)
            .map(|session| session.engine.context().input().to_string())
    }

    /// 最近一次上屏文本（不重建候选菜单）。
    pub fn committed_text(&mut self, session_id: u64) -> Option<String> {
        self.session(session_id)
            .and_then(|session| session.last_committed.clone())
    }

    /// 上屏序号：每次上屏递增，调用方用它判断是否出现了新的上屏。
    pub fn commit_serial(&mut self, session_id: u64) -> Option<u64> {
        self.session(session_id)
            .map(|session| session.commit_serial)
    }

    pub fn get_context(&mut self, session_id: u64) -> Option<XimeContext> {
        self.session(session_id).map(Session::get_context)
    }

    pub fn get_status(&self, session_id: u64) -> Option<XimeStatus> {
        self.sessions.get(&session_id).map(Session::get_status)
    }
}

pub mod c_api;
pub mod c_api_table;

pub mod c_api_levers;

/// `ContextualTranslation` 的近似：按 (end,type) 分组，用 grammar 重排。
pub fn rerank_contextual(
    candidates: Vec<engine::candidate::CandidatePtr>,
    grammar: &dyn engine::poet::Grammar,
    preceding: &str,
) -> Vec<engine::candidate::CandidatePtr> {
    let mut result: Vec<engine::candidate::CandidatePtr> = Vec::new();
    let mut group: Vec<engine::candidate::CandidatePtr> = Vec::new();
    let mut group_key: Option<(usize, String)> = None;
    let flush = |group: &mut Vec<engine::candidate::CandidatePtr>,
                 result: &mut Vec<engine::candidate::CandidatePtr>| {
        if group.is_empty() {
            return;
        }
        group.sort_by(|left, right| {
            let left_score = grammar.query(preceding, left.text(), true);
            let right_score = grammar.query(preceding, right.text(), true);
            right_score
                .partial_cmp(&left_score)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        result.append(group);
    };
    for candidate in candidates {
        let key = (candidate.end(), candidate.candidate_type().to_string());
        if group_key.as_ref().is_some_and(|current| *current != key) {
            flush(&mut group, &mut result);
        }
        group_key = Some(key);
        group.push(candidate);
    }
    flush(&mut group, &mut result);
    result
}
