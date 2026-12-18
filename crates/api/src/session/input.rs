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
        let lookup_input = input.split_once('`').map_or(input, |(prefix, _)| prefix);
        let translator_input: String = if lookup_input.chars().any(|ch| ('1'..='5').contains(&ch)) {
            lookup_input
                .chars()
                .filter(|ch| !('1'..='5').contains(ch))
                .collect()
        } else {
            lookup_input.to_string()
        };
        // W1.7：纠错本体挂在引擎组件链上，taps 与用户词开关在翻译前注入
        // （引擎链实例经 Arc 借用同一本体）。
        if let Some(correction) = &self.correction {
            let user_dict_disabled = self
                .translators
                .iter()
                .any(|translator| translator.user_dict_disabled_for(input));
            if let Ok(mut correction) = correction.lock() {
                correction.set_user_dict_disabled(user_dict_disabled);
                correction.set_taps(self.correction_taps.clone());
            }
        }
        self.engine.set_input(input);
        self.syllable_spans = self.syllable_spans_for(input);
        self.engine
            .context_mut()
            .set_syllable_spans(self.syllable_spans.clone());
        // 把音节切分种子写入末段 `Segment.spans`（W1.1 数据模型）；真实
        // Phrase/Sentence 候选有自身 spans 时 `Context::spans` 会优先采用。
        let seed_spans = engine::spans::Spans::from_spans(&self.syllable_spans);
        if let Some(segment) = self.engine.context_mut().composition_mut().back_mut() {
            let (start, end) = (segment.start, segment.end);
            segment.spans = seed_spans;
            segment.spans.add_span(start, end);
        }
        let segments = self.segmentation();
        for runtime in &self.lua_runtimes {
            if let Ok(runtime) = runtime.lock() {
                runtime.set_engine_segments(&segments);
                runtime.set_engine_spans(&self.syllable_spans);
            }
        }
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
        let translator_start = collected.len();
        // 脚本翻译器走 `ScriptTranslation` 语义：系统词流延后，按终点与用户词、
        // 句候选交错合并（见下方 merge_script_candidates）。
        let script_mode = !self.table_translator
            && self
                .engine
                .schema()
                .config()
                .get_list("engine/translators")
                .is_some_and(|list| {
                    list.iter().any(|item| {
                        item.as_value()
                            .and_then(|value| value.as_str())
                            .is_some_and(|name| name == "script_translator")
                    })
                });
        let mut script_system: Vec<engine::candidate::CandidatePtr> = Vec::new();
        let mut script_insert_at: Option<usize> = None;
        // C++ `EchoTranslation`（UniqueTranslation）：有其他候选即压制；
        // 分类侧收集 `raw` 候选，链接搬运完后按此规则决定去留。
        let mut echo_pending: Vec<engine::candidate::CandidatePtr> = Vec::new();
        // 码表翻译器只有在主翻译器完全没有候选时才回退造句（同 C++
        // `TableTranslator::Query`：enable_sentence && !translation）。
        let mut has_translation_candidates = false;
        // W1.7：引擎组件链产出候选——末段段菜单优先（逐段翻译的并集流），
        // 没有时取整串兜底菜单（`install_context_menu_fallback` 产物）；
        // 脚本类候选延后与用户词、句候选交错，其余按链序保留。
        let engine_links = self.take_engine_translations();
        if engine_links.is_empty() {
            // 引擎链没有产出：回退 Session 侧影子翻译器。
            for translator in &mut self.translators {
                let is_script = !translator.is_table();
                if is_script && script_mode && script_insert_at.is_none() {
                    script_insert_at = Some(collected.len());
                }
                if let Some(mut translation) =
                    Translator::translate(translator, &translator_input, &segmentation)
                {
                    while let Some(candidate) = translation.peek() {
                        if is_script && script_mode {
                            script_system.push(candidate);
                        } else {
                            has_translation_candidates |= !is_script;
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
                        }
                        translation.next();
                    }
                }
            }
        } else {
            for mut link in engine_links {
                let mut scripts: Vec<engine::candidate::CandidatePtr> = Vec::new();
                let mut others: Vec<engine::candidate::CandidatePtr> = Vec::new();
                while let Some(candidate) = link.peek() {
                    // t9 过滤器给类型加 `'t9` 后缀，分类时剥掉。
                    let kind = candidate.genuine_type();
                    let kind = kind.strip_suffix("'t9").unwrap_or(kind);
                    // 脚本类候选才进合并组：带 code 的结构化候选；历史回填
                    // 的 SimpleCandidate 无 code，按链序留在 collected。
                    if script_mode
                        && (matches!(kind, "user_phrase" | "sentence")
                            || (candidate.code().is_some()
                                && matches!(kind, "phrase" | "completion")))
                    {
                        scripts.push(candidate);
                    } else if kind == "raw" {
                        echo_pending.push(candidate);
                    } else {
                        others.push(candidate);
                    }
                    link.next();
                }
                if script_mode {
                    if script_insert_at.is_none() && !scripts.is_empty() {
                        script_insert_at = Some(collected.len());
                    }
                    script_system.extend(scripts);
                } else {
                    has_translation_candidates |= self.table_translator && !others.is_empty();
                }
                collected.extend(others);
            }
        }
        if !echo_pending.is_empty()
            && collected.is_empty()
            && script_system.is_empty()
            && !lookup_input.is_empty()
        {
            collected.extend(echo_pending);
        }
        // 与 `ScriptTranslation::Evaluate` 一致：已有整段严格匹配码表词时不造句。
        let has_reliable_phrase = if script_mode {
            script_system.iter().any(|candidate| {
                candidate.candidate_type() == "phrase"
                    && candidate.start() == 0
                    && candidate.end() == lookup_input.len()
            })
        } else {
            collected[translator_start..].iter().any(|candidate| {
                candidate.candidate_type() == "phrase"
                    && candidate.start() == 0
                    && candidate.end() == lookup_input.len()
            })
        };
        let user_dict_allowed = self
            .translators
            .iter()
            .all(|translator| !translator.user_dict_disabled_for(lookup_input));
        let mut fallback_user_candidates: Vec<engine::candidate::CandidatePtr> = Vec::new();
        let mut fallback_user_completions: Vec<engine::candidate::CandidatePtr> = Vec::new();
        if script_mode {
            // W1.7：引擎组件链已产出合并流（系统词+用户词+句候选），这里只
            // 去重并做 opencc 转换。
            // 同 C++ `DistinctTranslation`：同一文本只保留先出现的候选。
            let mut seen = std::collections::BTreeSet::new();
            script_system.retain(|candidate| seen.insert(candidate.text().to_string()));
            let mut forms = Vec::new();
            for candidate in script_system {
                if enabled_simplifiers.is_empty() {
                    forms.push(candidate);
                } else {
                    let mut converted = Vec::new();
                    for index in &enabled_simplifiers {
                        let simplifier = &mut self.simplifiers[*index].2;
                        if !simplifier.convert(&candidate, &mut converted) {
                            converted.push(candidate.clone());
                        }
                    }
                    forms.extend(converted);
                }
            }
            let insert_at = script_insert_at
                .unwrap_or(collected.len())
                .min(collected.len());
            collected.splice(insert_at..insert_at, forms);
        } else {
            // 非脚本翻译器（码表翻译器 / 未装配脚本翻译器）保留原有用户词与句候选管线。
            if self.user_dict_enabled
                && user_dict_allowed
                && !lookup_input.is_empty()
                && let Some(user_dict) = &mut self.user_dict
            {
                for entry in user_dict.lookup_words(lookup_input, false) {
                    fallback_user_candidates.push(std::sync::Arc::new(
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
                for entry in user_dict.lookup_words(lookup_input, true) {
                    if entry.custom_code == lookup_input {
                        continue;
                    }
                    if fallback_user_completions.len() >= USER_COMPLETION_LIMIT {
                        break;
                    }
                    fallback_user_completions.push(std::sync::Arc::new(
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
            let has_reliable_user_phrase_old = fallback_user_candidates
                .iter()
                .any(|candidate| candidate.end() == lookup_input.len());
            // 同 C++：只有码表翻译器（`TableTranslator::Query` 的
            // `enable_sentence`）与脚本翻译器（Poet）会造句。方案里只有
            // `reverse_lookup_translator` 之类的其它翻译器时不造句。
            // 判据取引擎实际装配的翻译器：方案未声明 `engine` 段时引擎会补
            // 默认 `script_translator`（见 `Engine::apply_schema`）。
            let has_sentence_translator =
                self.table_translator || self.engine.has_translator_class("script_translator");
            let raw_sentence = if !has_sentence_translator
                || has_translation_candidates
                || has_reliable_phrase
                || has_reliable_user_phrase_old
            {
                None
            } else {
                self.sentence_candidate(lookup_input)
            };
            if let Some(sentence) = raw_sentence {
                let sentence: engine::candidate::CandidatePtr = std::sync::Arc::new(sentence);
                collected.insert(translator_start.min(collected.len()), sentence);
                // 参考实现的句式翻译还带出「比输入短的前缀词条」，只在没有码表候选时才有。
                if !has_translation_candidates {
                    collected.extend(self.prefix_entries(lookup_input));
                }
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
        if !lookup_input.is_empty() {
            // 反查候选由引擎级 `reverse_lookup_translator` 产出（同 C++
            // `ReverseLookupTranslator` 是 Translator），不再由 Session 手工
            // 插入——手工插入的候选会被引擎段菜单覆盖，且顺序与参考实现不符。
            // 用户词：精确词跟码表精确候选并列，码表已有精确命中时排在其后
            // （`PreferUserPhrase`）；补全词排在反查之后、码表补全之前。
            if !script_mode {
                let has_user_words =
                    !fallback_user_candidates.is_empty() || !fallback_user_completions.is_empty();
                if !fallback_user_candidates.is_empty() {
                    let table_exact = collected
                        .iter()
                        .take_while(|candidate| candidate.genuine_type() == "table")
                        .count();
                    collected.splice(
                        table_exact..table_exact,
                        std::mem::take(&mut fallback_user_candidates),
                    );
                }
                if !fallback_user_completions.is_empty() {
                    let insert_at = collected
                        .iter()
                        .position(|candidate| {
                            matches!(candidate.genuine_type(), "completion" | "sentence")
                        })
                        .unwrap_or(collected.len());
                    collected.splice(
                        insert_at..insert_at,
                        std::mem::take(&mut fallback_user_completions),
                    );
                }
                if has_user_words {
                    // 用户词和码表里的同一条会各出一份，合并成一条再展示，
                    // 否则学过的词上屏后候选列表会多出一个重复项。
                    let mut seen = std::collections::BTreeSet::new();
                    collected.retain(|candidate| seen.insert(candidate.text().to_string()));
                }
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
            collected = rerank_contextual(collected, grammar.as_ref(), &preceding);
        }
        if self.charset_filter && !self.engine.context().get_option("extended_charset") {
            collected = gears::charset_filter::filter_candidates(collected);
        }
        if self.single_char_filter {
            collected = gears::single_char_filter::reorder(collected);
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
            // 同 C++ `T9Filter` ctor：拼音九键（有 script_translator）默认开启
            // 单字提权（插入点第 5 个候选）；英文九键默认关闭。配置可覆盖。
            let has_script_translator = config.get_list("engine/translators").is_some_and(|list| {
                list.iter().any(|item| {
                    item.as_value()
                        .and_then(|value| value.as_str())
                        .is_some_and(|name| name == "script_translator")
                })
            });
            let configured = config
                .get_int("t9/single_char_promote_after")
                .map(|value| value.max(0) as usize);
            let promote_after = configured.unwrap_or(if has_script_translator { 5 } else { 0 });
            // 同 C++ `T9Filter::Apply` + `T9Translation::IsPromotableSingle`：
            // 默认提权只对纯数字输入生效。含分词键时首音节已收敛，Rust 候选
            // 的 start 均归一为 0，无法复现 C++ 的 start>0 排除，故不提权。
            // 显式配置 `single_char_promote_after` 时按配置生效（接口级调用
            // 不经过按键门控）。
            let digit_lead =
                !lookup_input.is_empty() && lookup_input.chars().all(|c| c.is_ascii_digit());
            let promote_after = if digit_lead || configured.is_some() {
                promote_after
            } else {
                0
            };
            if promote_after > 0 {
                let max_lift = config
                    .get_int("t9/single_char_promote_max")
                    .unwrap_or(0)
                    .max(0) as usize;
                collected = if configured.is_some() {
                    // 接口级显式配置：沿用非重叠提权（无 uniquifier 的测试方案
                    // 靠它避免首项重复）。
                    let flags: Vec<bool> = collected
                        .iter()
                        .map(|candidate| candidate.text().chars().count() == 1)
                        .collect();
                    let order = plugin_t9::filter::build_single_char_promotion_order(
                        &flags,
                        promote_after,
                        max_lift,
                    );
                    order
                        .into_iter()
                        .filter_map(|index| collected.get(index).cloned())
                        .collect()
                } else {
                    // C++ 默认提权：窗口首项与头部末项重叠，重复项由
                    // uniquifier 合并成 `uniquified` 候选。C++ 的
                    // `Menu::CreatePage` 会额外探测第 5 个之后的重复，而
                    // Rust 的 `menu.prepare(page_size)` 拉满即停；这里在进
                    // 菜单前主动合并一次，保证首页槽位语义一致。
                    let promoted = plugin_t9::filter_component::promote_single_chars_window(
                        collected,
                        promote_after,
                        max_lift,
                    );
                    // 仅纯数字输入做主动合并：含分词键时 C++ 的后缀窗口
                    // 不把重复暴露在首页（如 `64'6` 的第 5 个「吗」不合并）。
                    let all_digits = !lookup_input.is_empty()
                        && lookup_input.chars().all(|c| c.is_ascii_digit());
                    if self.uniquifier && all_digits {
                        engine::candidate::uniquify_candidates(promoted)
                    } else {
                        promoted
                    }
                };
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
        // 同 C++ `Context::update_notifier`：上下文更新后通知 Lua，
        // 让 `ctx.update_notifier` 监听者看到本轮最新组合与候选。
        self.run_lua_update();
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
        if let Some(index) = self.engine.context_mut().take_pending_select_index() {
            // 候选选择走 Engine 原生选择链路；清掉按键处理器留下的影子提交字段。
            let _ = self.engine.context_mut().take_pending_commit();
            let _ = self.engine.context_mut().take_pending_commit_input();
            let _ = self.engine.context_mut().take_pending_commit_code();
            let _ = self.engine.context_mut().take_pending_commit_select();
            let _ = self.engine.context_mut().take_pending_commit_silent();
            if self.select_candidate_from_key(index) {
                return true;
            }
            return accepted;
        }
        if let Some((text, commit_type)) = self.engine.context_mut().take_pending_commit() {
            let remainder = self.engine.context_mut().take_pending_commit_input();
            let code = self.engine.context_mut().take_pending_commit_code();
            let selected = self.engine.context_mut().take_pending_commit_select();
            let silent = self.engine.context_mut().take_pending_commit_silent();
            if silent {
                // C++ `Engine::CommitText`（AsciiComposer 上屏等）：直接落历史
                // + sink，无 commit/select 通知，无学习/编码/预测刷新。
                self.commit_engine_raw(&text);
            } else {
                self.learn_selected_entry(&text, code.as_deref(), &commit_type);
                self.commit_text_typed(&text, &commit_type);
                // 只有候选确认/选择（C++ `Context::ConfirmCurrentSelection`）才发
                // select；原始上屏（Return / 标点直出）只有 commit + update。
                if selected {
                    // C++：select 信号嵌套 engine OnSelect → Commit(commit)+Clear(update)，
                    // select 通知最后才到 oracle。
                    self.engine.context_mut().notify_select();
                }
            }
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

    /// W1.7：引擎组件链的翻译流——末段段菜单优先（逐段翻译的并集流），
    /// 没有时取整串兜底菜单（`install_context_menu_fallback` 产物）。
    fn take_engine_translations(&mut self) -> Vec<Box<dyn Translation>> {
        if let Some(links) = Self::take_last_segment_translations(&self.engine) {
            return links;
        }
        if let Some(menu) = self.engine.context_mut().menu_mut() {
            return Self::drain_menu_translations(menu);
        }
        Vec::new()
    }

    /// 把末段的段菜单整条搬运为逐链接翻译流；没有段菜单时返回 `None`。
    fn take_last_segment_translations(engine: &Engine) -> Option<Vec<Box<dyn Translation>>> {
        engine
            .context()
            .composition()
            .segments()
            .last()
            .and_then(|segment| segment.menu.as_ref())
            .and_then(|cell| {
                let mut borrowed = cell.borrow_mut();
                let links = Self::drain_menu_translations(&mut borrowed);
                if links.is_empty() { None } else { Some(links) }
            })
    }

    /// 搬运菜单：已备候选在前，其余翻译流链接按序在后；空链接不搬运
    /// （兜底路径接管）。
    fn drain_menu_translations(menu: &mut engine::menu::Menu) -> Vec<Box<dyn Translation>> {
        let mut links: Vec<Box<dyn Translation>> = Vec::new();
        // 同 C++ `Composition` 段菜单持久保留候选：只克隆已备候选，
        // 不掏空段菜单，非末段的 preedit 才能取到已选词（如 `ni.` 的 `你`）。
        let mut prepared = engine::translation::FifoTranslation::new();
        for index in 0..menu.candidate_count() {
            if let Some(candidate) = menu.candidate_at(index) {
                prepared.append(candidate);
            }
        }
        if prepared.size() > 0 {
            links.push(Box::new(prepared));
        }
        let mut chain = menu.take_translations();
        // 同 C++ 懒分页口径：合并补丁只在菜单真拉到深处才写回，
        // 搬运流取引擎级 uniquifier 之下的源流，由消费菜单懒去重。
        for link in chain.iter_mut() {
            if let Some(source) = link.take_uniquified_source() {
                *link = source;
            }
        }
        for mut link in chain {
            if link.peek().is_some() {
                links.push(link);
            }
        }
        links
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
                // 同 C++ `Composition` 段菜单持久保留候选：只克隆已备候选，
                // 不掏空段菜单，非末段的 preedit 才能取到已选词（如 `ni.` 的 `你`）。
                for index in 0..borrowed.candidate_count() {
                    if let Some(candidate) = borrowed.candidate_at(index) {
                        fifo.append(candidate);
                    }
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
                if let Some(index) = self.engine.context_mut().take_pending_select_index() {
                    let _ = self.engine.context_mut().take_pending_commit();
                    let _ = self.engine.context_mut().take_pending_commit_input();
                    let _ = self.engine.context_mut().take_pending_commit_code();
                    let _ = self.engine.context_mut().take_pending_commit_select();
                    let _ = self.engine.context_mut().take_pending_commit_silent();
                    if !fallback.is_empty() {
                        self.commit_text_typed(&fallback, "raw");
                        fallback.clear();
                    }
                    self.select_candidate_from_key(index);
                    continue;
                }
                if let Some((text, commit_type)) = self.engine.context_mut().take_pending_commit() {
                    let code = self.engine.context_mut().take_pending_commit_code();
                    let selected = self.engine.context_mut().take_pending_commit_select();
                    let _ = self.engine.context_mut().take_pending_commit_silent();
                    if !fallback.is_empty() {
                        self.commit_text_typed(&fallback, "raw");
                        fallback.clear();
                    }
                    self.learn_selected_entry(&text, code.as_deref(), &commit_type);
                    self.commit_text_typed(&text, &commit_type);
                    // 同主路径：仅候选确认/选择才补 select，且最后到。
                    if selected {
                        self.engine.context_mut().notify_select();
                    }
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
        const XK_RETURN: u32 = 0xff0d;
        // 同 C++ `CommitHistory::Push(const KeyEvent&)`：未处理键里无修饰的
        // BackSpace/Return 清空历史，可打印 ASCII 记一条 `thru`。
        if key.modifier() == 0 {
            let keycode = key.keycode();
            if keycode == XK_BACKSPACE || keycode == XK_RETURN {
                self.clear_commit_history();
            } else if (0x20..=0x7e).contains(&keycode)
                && let Some(ch) = char::from_u32(keycode)
            {
                self.push_commit_history(&ch.to_string(), "thru");
            }
        }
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
        let input_length = self.engine.context().input().len();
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
        let input_length = input.len();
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
