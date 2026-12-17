use super::Session;
use crate::deploy::artifact_path;
use crate::*;

impl Session {
    pub(crate) fn syllable_spans_for(&self, input: &str) -> Vec<(usize, usize)> {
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
    pub(crate) fn segmentation_snapshot(&self, input: &str) -> engine::segmentation::Segmentation {
        let mut segmentation = engine::segmentation::Segmentation::new();
        segmentation.reset(input);
        for segment in self.engine.context().composition().segments() {
            let mut copy = engine::segmentation::Segment::new(segment.start, segment.end);
            copy.tags = segment.tags.clone();
            segmentation.segments_mut().push(copy);
        }
        segmentation
    }

    pub(crate) fn sentence_candidate(
        &self,
        input: &str,
    ) -> Option<engine::candidate::SentenceCandidate> {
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
        let config = self.engine.schema().config();
        let delimiters = config.get_string("speller/delimiter").unwrap_or_default();
        let enable_completion = config
            .get_bool("translator/enable_completion")
            .unwrap_or(true);
        let strict_spelling = config
            .get_bool("translator/strict_spelling")
            .unwrap_or(false);
        let mut syllabifier =
            Syllabifier::with_options(&delimiters, enable_completion, strict_spelling, None);
        let mut graph = engine::syllable::SyllableGraph::default();
        if syllabifier.build_syllable_graph(input, prism, &mut graph) == 0 {
            return None;
        }
        let graph = std::sync::Arc::new(graph);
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
                        let phrase_entry = engine::candidate::PhraseEntry::from(&entry);
                        target.push(phrase_entry);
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
        if sentence.text.is_empty() {
            return None;
        }
        let preedit = self.sentence_preedit(input, &graph, &sentence.word_lengths);
        let mut candidate = engine::candidate::SentenceCandidate::new();
        let mut end = 0usize;
        for (component, length) in sentence.components.iter().zip(&sentence.word_lengths) {
            end += *length;
            candidate.extend(component.clone(), end, sentence.weight);
        }
        candidate.set_quality(0.0);
        candidate.set_preedit(preedit);
        candidate.set_syllabifier(std::sync::Arc::new(
            engine::candidate::GraphSyllabifier::new(graph, 0),
        ));
        Some(candidate)
    }

    /// 同 C++ `GetPreeditString`：沿图路径切音节切片，音节间补分隔符。
    fn sentence_preedit(
        &self,
        input: &str,
        graph: &engine::syllable::SyllableGraph,
        lengths: &[usize],
    ) -> String {
        let delimiters = self
            .engine
            .schema()
            .config()
            .get_string("speller/delimiter")
            .unwrap_or_default();
        let delimiter = delimiters.chars().next().unwrap_or(' ');
        let rules = dict::translator::parse_format_list(
            self.engine.schema().config(),
            "translator/preedit_format",
        );
        let mut out = String::new();
        let mut pos = 0usize;
        for &len in lengths {
            let span_end = (pos + len).min(input.len());
            while pos < span_end {
                let Some(edges) = graph.edges.get(&pos) else {
                    break;
                };
                let Some((next, _)) = edges.iter().rev().find(|&(end, _)| *end <= span_end) else {
                    break;
                };
                if !out.is_empty()
                    && !out
                        .chars()
                        .last()
                        .is_some_and(|last| delimiters.contains(last))
                {
                    out.push(delimiter);
                }
                out.push_str(&input[pos..*next]);
                pos = *next;
            }
            pos = span_end;
        }
        dict::translator::apply_format(&rules, &out)
    }

    /// 造句时附带的前缀词条：编码是输入的真前缀，按从长到短排列。
    pub(crate) fn prefix_entries(&self, input: &str) -> Vec<engine::candidate::CandidatePtr> {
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

    pub(crate) fn clear_prediction(&mut self) {
        if let Some(predictor) = &mut self.predictor {
            predictor.clear();
        }
        self.prediction_iteration = 0;
        self.engine.context_mut().clear_menu();
    }

    pub(crate) fn run_lua_select(&mut self) {
        for runtime in &self.lua_runtimes {
            if let Ok(runtime) = runtime.lock() {
                runtime.fire_select();
            }
        }
    }

    pub(crate) fn run_lua_memorize(&mut self, text: &str) {
        for runtime in &self.lua_runtimes {
            if let Ok(runtime) = runtime.lock() {
                runtime.run_memorize(text);
                runtime.fire_commit(text);
            }
        }
    }

    pub(crate) fn refresh_prediction(&mut self) {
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
    pub(crate) fn preedit_text(&mut self) -> String {
        let input = self.engine.context().input().to_string();
        let caret = self.engine.context().caret_pos();
        // 标点段的候选挂在组合区菜单上（段本身不带菜单）：取选中项作为显示文本，
        // 与参考实现一致——按 `>` 时组合串显示的是 `》`，而不是原始按键。
        let punct_selected = {
            let highlighted = self.engine.context().highlighted_index();
            self.engine
                .context_mut()
                .menu_mut()
                .and_then(|menu| menu.get_candidate_at(highlighted))
                .filter(|candidate| candidate.genuine_type() == "punct")
                .map(|candidate| candidate.text().to_string())
        };
        // 末段选中项：以 context 菜单为准（句候选在会话层拼装，只进
        // context 菜单，段菜单是裸脚本流）；循环内不再借 context。
        let highlighted = self.engine.context().highlighted_index();
        let context_selected = if self
            .engine
            .context()
            .composition()
            .segments()
            .last()
            .is_some_and(|segment| !segment.has_tag("phony"))
        {
            self.engine.context_mut().menu_mut().and_then(|menu| {
                let index = if highlighted < menu.candidate_count() {
                    highlighted
                } else {
                    0
                };
                menu.get_candidate_at(index)
            })
        } else {
            None
        };
        let composition = self.engine.context().composition();
        let segments = composition.segments();
        if segments.is_empty() {
            return input;
        }
        let mut text = String::new();
        let mut end = 0usize;
        for (index, segment) in segments.iter().enumerate() {
            let last = index + 1 == segments.len();
            let selected = if last {
                context_selected.clone()
            } else {
                segment.menu.as_ref().and_then(|menu| {
                    menu.try_borrow_mut()
                        .ok()
                        .and_then(|mut menu| menu.get_candidate_at(segment.selected_index))
                })
            };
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
                    } else if segment.has_tag("punct")
                        && segment.end == segment.start + 1
                        && let Some(selected) = &punct_selected
                    {
                        text.push_str(selected);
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

    pub fn lookup_text(&self, text: &str) -> Option<String> {
        self.reverse
            .as_ref()
            .and_then(|reverse| reverse.lookup(text))
    }

    pub fn attach_reverse(&mut self, data_dir: &Path, name: &str) {
        let path = artifact_path(data_dir, &format!("{name}.reverse.bin"));
        self.reverse = storage::reverse::ReverseDb::load(path).ok();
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
        // 同 C++ DictionaryComponent：prism 优先取 `translator/prism`，
        // 缺失时回退词典名（如 t9_pinyin 方案覆盖成数字 prism）。
        let prism_name = self
            .engine
            .schema()
            .config()
            .get_string("translator/prism")
            .unwrap_or_else(|| name.to_string());
        let prism = artifact_path(data_dir, &format!("{prism_name}.prism.bin"));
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
}
