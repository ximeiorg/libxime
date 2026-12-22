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
        let strict_spelling = config
            .get_bool("translator/strict_spelling")
            .unwrap_or(false);
        // 词图不带补全边——悬尾借补全边会多消费一
        // 个音节，让本不该整串覆盖的句候选成立。
        let mut syllabifier = Syllabifier::with_options(&delimiters, false, strict_spelling, None);
        let mut graph = engine::syllable::SyllableGraph::default();
        if syllabifier.build_syllable_graph(input, prism, &mut graph) == 0 {
            return None;
        }
        dict::translator::retain_normal_spelling_edges(&mut graph);
        let graph = std::sync::Arc::new(graph);
        let max_homophones = self
            .translators
            .iter()
            .map(|translator| translator.max_homophones())
            .min()
            .unwrap_or(1)
            .max(1);
        let rules = dict::translator::parse_format_list(config, "translator/preedit_format");
        dict::translator::make_sentence_candidate(
            self.dictionaries.first()?,
            input,
            &graph,
            self.grammar
                .as_ref()
                .map(|grammar| &**grammar as &dyn engine::poet::Grammar),
            max_homophones,
            &rules,
            &delimiters,
            false,
        )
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

    pub(crate) fn disconnect_lua_notifiers(&mut self) {
        let ids = std::mem::take(&mut self.lua_notifier_ids);
        let context = self.engine.context_mut();
        for (kind, id) in ids {
            match kind {
                0 => context.disconnect_update(id),
                1 => context.disconnect_select(id),
                2 => context.disconnect_commit(id),
                3 => context.disconnect_delete(id),
                4 => context.disconnect_option(id),
                5 => context.disconnect_property(id),
                6 => context.disconnect_unhandled_key(id),
                _ => {}
            }
        }
    }

    /// 把各 LuaRuntime 的通知回调接到真实 Engine Context 通知器。
    pub(crate) fn attach_lua_notifiers(&mut self) {
        self.disconnect_lua_notifiers();
        for runtime in self.lua_runtimes.clone() {
            if let Ok(locked) = runtime.lock() {
                locked.mark_attached();
            }
            let suppressed = self.lua_update_suppressed.clone();
            let rt = runtime.clone();
            let id = self.engine.context_mut().connect_update(move |ctx| {
                if suppressed.load(std::sync::atomic::Ordering::Relaxed) {
                    return;
                }
                if let Ok(runtime) = rt.lock()
                    && !runtime.notifiers_suppressed()
                {
                    runtime.sync_context(ctx);
                    runtime.fire_update();
                }
            });
            self.lua_notifier_ids.push((0, id));
            let rt = runtime.clone();
            let id = self.engine.context_mut().connect_select(move |ctx| {
                if let Ok(runtime) = rt.lock()
                    && !runtime.notifiers_suppressed()
                {
                    runtime.sync_context(ctx);
                    runtime.fire_select();
                }
            });
            self.lua_notifier_ids.push((1, id));
            let rt = runtime.clone();
            let id = self.engine.context_mut().connect_commit(move |ctx| {
                if let Ok(runtime) = rt.lock()
                    && !runtime.notifiers_suppressed()
                {
                    let text = ctx
                        .commit_notify_text()
                        .map(str::to_string)
                        .unwrap_or_else(|| engine::composition::commit_text(ctx.composition()));
                    runtime.sync_context(ctx);
                    runtime.fire_commit(&text);
                }
            });
            self.lua_notifier_ids.push((2, id));
            let rt = runtime.clone();
            let id = self.engine.context_mut().connect_delete(move |ctx| {
                if let Ok(runtime) = rt.lock()
                    && !runtime.notifiers_suppressed()
                {
                    runtime.sync_context(ctx);
                    runtime.fire_delete();
                }
            });
            self.lua_notifier_ids.push((3, id));
            let rt = runtime.clone();
            let id = self
                .engine
                .context_mut()
                .connect_option(move |ctx, option| {
                    if let Ok(runtime) = rt.lock()
                        && !runtime.notifiers_suppressed()
                    {
                        runtime.sync_context(ctx);
                        runtime.fire_option(option);
                    }
                });
            self.lua_notifier_ids.push((4, id));
            let rt = runtime.clone();
            let id = self
                .engine
                .context_mut()
                .connect_property(move |ctx, property| {
                    if let Ok(runtime) = rt.lock()
                        && !runtime.notifiers_suppressed()
                    {
                        runtime.sync_context(ctx);
                        runtime.fire_property(property);
                    }
                });
            self.lua_notifier_ids.push((5, id));
            let rt = runtime.clone();
            let id = self
                .engine
                .context_mut()
                .connect_unhandled_key(move |ctx, key| {
                    if let Ok(runtime) = rt.lock()
                        && !runtime.notifiers_suppressed()
                    {
                        runtime.sync_context(ctx);
                        runtime.notify_unhandled_key(key.keycode(), key.modifier());
                    }
                });
            self.lua_notifier_ids.push((6, id));
        }
    }

    /// 应用 Lua 脚本/通知回调排队的 Context 写操作。
    pub(crate) fn drain_lua_writes(&mut self) {
        let runtimes = self.lua_runtimes.clone();
        for runtime in runtimes {
            let (ops, actions) = match runtime.lock() {
                Ok(locked) => (locked.take_context_ops(), locked.take_actions()),
                Err(_) => continue,
            };
            if ops.is_empty() && actions.is_empty() {
                continue;
            }
            if let Ok(locked) = runtime.lock() {
                locked.suppress_notifiers(true);
            }
            let composition_changed =
                crate::deploy::apply_context_ops(self.engine.context_mut(), ops);
            for (kind, value) in actions {
                let context = self.engine.context_mut();
                match kind.as_str() {
                    "select" => {
                        let index = value.parse::<usize>().unwrap_or(0);
                        context.select(index);
                    }
                    "confirm" => {
                        context.confirm_current_selection();
                    }
                    "delete" => {
                        context.delete_current_selection();
                    }
                    "commit" => {
                        let input = context.input().to_string();
                        if !input.is_empty() {
                            context.request_commit(input, "raw");
                        }
                    }
                    _ => {}
                }
            }
            if let Ok(locked) = runtime.lock() {
                locked.suppress_notifiers(false);
            }
            if composition_changed {
                self.engine.compose();
                let segment_menu_ready = self
                    .engine
                    .context()
                    .composition()
                    .segments()
                    .last()
                    .and_then(|segment| segment.menu.as_ref())
                    .is_some_and(|menu| !menu.borrow().empty());
                if segment_menu_ready {
                    self.engine.context_mut().clear_menu();
                    self.sync_segment_menu();
                }
            }
        }
    }

    pub(crate) fn run_lua_select(&mut self) {
        // 直连 engine select_notifier 已负责转发（旧调用点保留占位）。
    }

    /// 上下文更新时通知 Lua。
    pub(crate) fn run_lua_update(&mut self) {
        let context = self.engine.context();
        for runtime in &self.lua_runtimes {
            if let Ok(runtime) = runtime.lock() {
                // 通知前先同步完整 ctx，否则 Lua 看到的仍是上一轮输入/候选。
                runtime.sync_context(context);
                runtime.fire_update();
            }
        }
        self.sync_lua_schema_config();
        // Lua 插件（Dictionary/UserDictionary/Memory）写入的用户词条不直接
        // 同步落盘；交给会话的写线程/表模式统一持久化（对齐
        // `UserDictionary::UpdateEntry` 对 db 的即时写入语义）。
        if self
            .user_dict
            .as_ref()
            .is_some_and(|user_dict| user_dict.has_dirty())
        {
            self.persist_user_dict();
        }
    }

    /// 把 Lua 对 `env.engine.schema.config` 的写入回写引擎 schema 配置
    /// （W3.4：C++ 中 Lua 拿到的 `schema->config()` 与引擎是同一对象）。
    pub(crate) fn sync_lua_schema_config(&mut self) {
        let mut update = None;
        for runtime in &self.lua_runtimes {
            if let Ok(runtime) = runtime.lock()
                && let Some(config) = runtime.take_schema_config_update()
            {
                update = Some(config);
            }
        }
        if let Some(config) = update {
            *self.engine.schema_mut().config_mut() = config;
        }
    }

    /// 删除候选时通知 Lua。
    pub(crate) fn run_lua_delete(&mut self) {
        // 直连 engine delete_notifier 已负责转发（旧调用点保留占位）。
    }

    pub(crate) fn run_lua_memorize(&mut self, text: &str) {
        for runtime in &self.lua_runtimes {
            if let Ok(runtime) = runtime.lock() {
                runtime.run_memorize(text);
            }
        }
    }

    pub(crate) fn run_lua_memorize_with_entries(
        &mut self,
        text: &str,
        entries: &[engine::candidate::PhraseEntry],
    ) {
        for runtime in &self.lua_runtimes {
            if let Ok(runtime) = runtime.lock() {
                if entries.is_empty() {
                    runtime.run_memorize(text);
                } else {
                    runtime.run_memorize_with_entries(text, entries);
                }
            }
        }
    }

    pub(crate) fn refresh_prediction(&mut self) {
        if self.predictor.is_none() {
            return;
        }
        let has_predict_translator = self
            .engine
            .schema()
            .config()
            .get_list("engine/translators")
            .is_some_and(|list| {
                list.iter().any(|item| {
                    item.as_value()
                        .and_then(|value| value.as_str())
                        .is_some_and(|name| {
                            name == "predict_translator" || name.starts_with("predict_translator@")
                        })
                })
            });
        // `Predictor::OnContextUpdate`：`prediction` 开关关闭时不预测。
        // `Context::get_option` 未声明时默认 false；预测必须由 schema/客户端
        // 显式打开。
        let prediction_enabled = self.engine.context().get_option("prediction");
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
        if !has_predict_translator {
            // C++ Predictor 只在 Context 末尾追加 prediction/placeholder 段；
            // 没有 predict_translator 组件时该段无菜单候选。
            let end = self.engine.context().input().len();
            let mut segment = engine::segmentation::Segment::new(end, end);
            segment.status = engine::segmentation::SegmentStatus::Guess;
            segment.tags.insert("prediction".to_string());
            segment.tags.insert("placeholder".to_string());
            segment.menu = Some(std::cell::RefCell::new(engine::menu::Menu::new()));
            self.engine
                .context_mut()
                .composition_mut()
                .segments_mut()
                .push(segment);
            self.engine.context_mut().notify_update();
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
        let texts: Vec<String> = candidates
            .into_iter()
            .map(|candidate| candidate.text)
            .collect();
        let end = self.engine.context().input().len();
        let mut segment_menu = engine::menu::Menu::new();
        let mut segment_translation = engine::translation::FifoTranslation::new();
        let mut context_translation = engine::translation::FifoTranslation::new();
        for text in &texts {
            let candidate = std::sync::Arc::new(engine::candidate::SimpleCandidate::new(
                "prediction",
                end,
                end,
                text.clone(),
            ));
            segment_translation.append(candidate.clone());
            context_translation.append(candidate);
        }
        segment_menu.add_translation(Box::new(segment_translation));
        segment_menu.prepare(100);
        let mut segment = engine::segmentation::Segment::new(end, end);
        segment.status = engine::segmentation::SegmentStatus::Guess;
        segment.tags.insert("prediction".to_string());
        segment.tags.insert("placeholder".to_string());
        segment.menu = Some(std::cell::RefCell::new(segment_menu));
        self.engine
            .context_mut()
            .composition_mut()
            .segments_mut()
            .push(segment);
        let menu = self.engine.context_mut().ensure_menu();
        menu.add_translation(Box::new(context_translation));
        self.engine.context_mut().ensure_menu().prepare(100);
        self.engine.context_mut().notify_update();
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
            let mut segment_end = segment.end;
            if !segment.has_tag("phony") {
                if last {
                    if let Some(candidate) = &selected {
                        let preedit = candidate.preedit();
                        if preedit.is_empty() {
                            // 高亮候选无 preedit（历史/回声等）显示原输入，不用候选文本。
                            if let Some(slice) = input.get(segment.start..segment.end) {
                                text.push_str(slice);
                            }
                        } else {
                            segment_end = candidate.end();
                            if let Some((before, after)) = preedit.split_once('\t') {
                                text.push_str(before);
                                if caret == segment_end && segment_end == input.len() {
                                    text.push_str(after);
                                }
                            } else {
                                text.push_str(&preedit);
                            }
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
                    segment_end = candidate.end();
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
        let mut converter = gears::opencc::Opencc::from_named(config, data_dir.join("opencc"))
            .or_else(|| gears::opencc::Opencc::from_named(config, data_dir));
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
            // C++ `Simplifier` 用 `{ns}/option_name` 门控（缺省 `simplification`）；
            // `legacy` 是 Rust 侧旧接入路径的既有开关名，保留兼容。
            let gate = if option == "legacy" {
                "legacy".to_string()
            } else if simplifier_config.option_name.is_empty() {
                "simplification".to_string()
            } else {
                simplifier_config.option_name.clone()
            };
            self.simplifiers.push((
                gate,
                tags,
                gears::simplifier::Simplifier::new(converter).with_config(simplifier_config),
            ));
        }
    }

    pub fn attach_dictionary(&mut self, data_dir: &Path, name: &str) {
        self.translators.clear();
        self.dictionaries.clear();
        // 与 C++ `UnityTableEncoder::Load` 一致：仅启用编码器时从词典 yaml
        // 的 `encoder` 规则载入；换方案/换词典后旧编码器必须失效。
        self.table_encoder = if self.enable_encoder {
            dict::dictionary::load_encoder(&data_dir.join(format!("{name}.dict.yaml")))
        } else {
            None
        };
        self.add_dictionary(data_dir, name);
    }

    pub fn add_dictionary(&mut self, data_dir: &Path, name: &str) {
        let started = std::time::Instant::now();
        let _timing = std::env::var("XIME_DICT_TIMING").ok().map(|_| ());
        let table = artifact_path(data_dir, &format!("{name}.table.bin"));
        // prism 优先取 `translator/prism`，缺失时回退词典名（如 t9_pinyin
        // 方案覆盖成数字 prism）。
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
        // 引擎脚本翻译器经共享资源读同一份用户库（clone 共享内存状态）。
        self.resources.set_user_dict(&user_dict);
        self.user_dict = Some(user_dict);
        self.user_db_path = None;
        self.user_db = None;
    }

    pub fn attach_user_dict_with_path(
        &mut self,
        user_dict: dict::user_dictionary::UserDictionary,
        path: std::path::PathBuf,
    ) {
        self.resources.set_user_dict(&user_dict);
        self.user_dict = Some(user_dict);
        self.user_db_path = Some(path);
    }

    pub fn set_correction_taps(&mut self, taps: Vec<TapInfo>) {
        self.correction_taps = taps;
    }

    pub fn set_correction_enabled(&mut self, enabled: bool) {
        if let Some(correction) = &self.correction
            && let Ok(mut correction) = correction.lock()
        {
            correction.set_enabled(enabled);
        }
    }

    pub fn set_correction_channel_params(&mut self, sigma_x: f32, sigma_y: f32) {
        if let Some(correction) = &self.correction
            && let Ok(mut correction) = correction.lock()
        {
            correction.set_channel_params(sigma_x, sigma_y);
        }
    }
}
