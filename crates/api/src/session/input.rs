use super::Session;
use crate::types::USER_COMPLETION_LIMIT;
use crate::*;

impl Session {
    pub fn set_input(&mut self, input: &str) {
        self.page_no = 0;
        // 重建候选前先清空旧菜单，否则候选会跨输入累积。
        self.engine.context_mut().clear_menu();
        // 上一次输入挂起的 Lua 过滤协程一并释放。
        for runtime in &self.lua_runtimes {
            if let Ok(runtime) = runtime.lock() {
                runtime.clear_pending_filters();
            }
        }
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
        let translator_start = collected.len();
        // 引擎逐段翻译已产出段菜单时直接采用，不再走 Session 侧翻译器。
        if let Some(mut translation) = Self::take_last_segment_translation(&self.engine) {
            while let Some(candidate) = translation.peek() {
                collected.push(candidate);
                translation.next();
            }
        } else {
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
        }
        // 与 `ScriptTranslation::Evaluate` 一致：已有整段严格匹配码表词时不造句。
        let has_reliable_phrase = collected[translator_start..].iter().any(|candidate| {
            candidate.candidate_type() == "phrase"
                && candidate.start() == 0
                && candidate.end() == lookup_input.len()
        });
        let mut history_prefix = 0usize;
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
            history_prefix = history_candidates.len();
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
        // 与 `ScriptTranslation::Evaluate` 一致：整段严格匹配系统词或用户词时
        // 不生成句候选；句候选属于脚本翻译器，必须排在其前缀词条之前。
        let has_reliable_user_phrase = user_candidates
            .iter()
            .any(|candidate| candidate.end() == lookup_input.len());
        let raw_sentence = if has_reliable_phrase || has_reliable_user_phrase {
            None
        } else {
            self.sentence_candidate(lookup_input)
        };
        if let Some((text, _weight, preedit)) = raw_sentence {
            // C++ `Sentence` 的 quality_ 保持默认 0：`Extend` 只累加
            // entry weight，不设 quality。
            let sentence = std::sync::Arc::new(
                engine::candidate::SimpleCandidate::new("sentence", 0, lookup_input.len(), text)
                    .with_quality(0.0)
                    .with_preedit(preedit),
            );
            collected.insert(
                (translator_start + history_prefix).min(collected.len()),
                sentence,
            );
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
        let mut filtered = engine::translation::FifoTranslation::new();
        for candidate in collected {
            filtered.append(candidate);
        }
        if filtered.size() > 0 || !self.lua_filters.is_empty() {
            // 去重同 C++ 挂在 Menu 上的懒过滤：菜单拉多少就检查多少，
            // 深处重复不会把首页候选包成 uniquified。
            let mut translation: Box<dyn Translation> = if self.uniquifier {
                Box::new(engine::translation::UniquifiedTranslation::new(Box::new(
                    filtered,
                )))
            } else {
                Box::new(filtered)
            };
            for filter in &mut self.lua_filters {
                translation =
                    filter.apply_lazy_with_segments(translation, input, segmentation.segments());
            }
            // 同 C++ 菜单逐次翻译重建：先清旧候选，否则 add_translation
            // 会在复用的 context 菜单上累积出重复候选。
            self.engine.context_mut().clear_menu();
            let menu = self.engine.context_mut().ensure_menu();
            menu.add_translation(translation);
            // 菜单惰性拉取：先备好当前页，翻页时再继续推进过滤链。
            self.engine
                .context_mut()
                .ensure_menu()
                .prepare(self.page_size);
            // 过滤后没有候选就把空菜单清掉：留着它会让 `has_menu` 条件恒真，
            // 数字/减号这类「有候选才生效」的 key_binder 绑定会把按键吞掉。
            if self
                .engine
                .context_mut()
                .menu_mut()
                .is_some_and(|menu| menu.candidate_count() == 0)
            {
                self.engine.context_mut().clear_menu();
            }
        }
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
            // C++：select 信号嵌套 engine OnSelect → Commit(commit)+Clear(update)，
            // select 通知最后才到 oracle。
            self.engine.context_mut().notify_select();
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
        // 输入没变（标点同键换候选等）：引擎逐段翻译可能已产出段菜单，
        // 同步给 context 菜单（保留处理器移动过的高亮）。
        if self.engine.context().menu().is_none()
            && self
                .engine
                .context()
                .composition()
                .segments()
                .last()
                .and_then(|segment| segment.menu.as_ref())
                .is_some()
        {
            let highlighted = self.engine.context().highlighted_index();
            self.sync_segment_menu();
            if highlighted > 0 {
                self.engine.context_mut().highlight(highlighted);
            }
            return accepted;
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

    /// 把末段的段菜单同步到 context 菜单（整条翻译流原样搬运）。
    fn sync_segment_menu(&mut self) {
        let Some(translation) = Self::take_last_segment_translation(&self.engine) else {
            return;
        };
        // 同 set_input 路径：context 菜单上懒去重。
        let translation: Box<dyn Translation> = if self.uniquifier {
            Box::new(engine::translation::UniquifiedTranslation::new(translation))
        } else {
            translation
        };
        let menu = self.engine.context_mut().ensure_menu();
        menu.add_translation(translation);
        menu.prepare(self.page_size);
    }

    /// 把末段的段菜单整条搬运为 Fifo 翻译流；没有段菜单时返回 `None`。
    fn take_last_segment_translation(engine: &Engine) -> Option<Box<dyn Translation>> {
        engine
            .context()
            .composition()
            .segments()
            .last()
            .and_then(|segment| segment.menu.as_ref())
            .and_then(|cell| {
                let mut borrowed = cell.borrow_mut();
                let mut fifo = engine::translation::FifoTranslation::new();
                // has_more 已拉入菜单的候选在前。
                for candidate in borrowed.take_candidates() {
                    fifo.append(candidate);
                }
                let mut chain = borrowed.take_translations();
                // 同 C++ 懒分页口径：合并补丁只在菜单真拉到深处才写回，
                // 搬运流取引擎级 uniquifier 之下的源流，由消费菜单懒去重。
                for link in chain.iter_mut() {
                    if let Some(source) = link.take_uniquified_source() {
                        *link = source;
                    }
                }
                for mut link in chain {
                    while let Some(candidate) = link.peek() {
                        fifo.append(candidate);
                        link.next();
                    }
                }
                // 同 C++ `Menu::empty`：空菜单不搬运（兑底路径接管）。
                if fifo.is_empty() {
                    None
                } else {
                    Some(Box::new(fifo) as Box<dyn Translation>)
                }
            })
    }

    /// 处理 ChordComposer 等压入 Context 的合成键；对应
    /// `Engine::ProcessSyntheticKey` 的外层驱动。
    pub(crate) fn drain_synthetic_keys(&mut self) {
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
                    // 同主路径：select 通知最后到。
                    self.engine.context_mut().notify_select();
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
    pub(crate) fn on_unhandled_key(&mut self, key: &engine::key_event::KeyEvent) {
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

    /// `Speller` 的 auto_select / auto_select_pattern / auto_clear。
    pub(crate) fn maybe_auto_select(&mut self) -> bool {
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

    pub fn switch_schema(&mut self, schema_id: &str) {
        self.schema_id = schema_id.to_string();
        self.schema_name = schema_id.to_string();
    }
}
