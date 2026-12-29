use super::Session;
use crate::types::USER_COMPLETION_LIMIT;
use crate::*;

fn speller_candidate_auto_selectable(candidate: &engine::candidate::CandidatePtr) -> bool {
    let genuine = engine::candidate::get_genuine_candidate(Some(candidate));
    genuine.as_ref().is_some_and(|genuine| {
        genuine
            .as_any()
            .downcast_ref::<engine::candidate::SimpleCandidate>()
            .is_some()
            || (genuine
                .as_any()
                .downcast_ref::<engine::candidate::PhraseCandidate>()
                .is_some()
                && matches!(candidate.candidate_type(), "table" | "user_table"))
    })
}

impl Session {
    pub fn set_input(&mut self, input: &str) {
        self.page_no = 0;
        // 重建候选前先清空旧菜单，否则候选会跨输入累积。
        self.engine.context_mut().clear_menu();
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
        self.lua_update_suppressed
            .store(true, std::sync::atomic::Ordering::Relaxed);
        let input_changed = self.engine.context_mut().set_input_deferred(input);
        self.engine.compose();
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
        for runtime in &self.lua_runtimes {
            if let Ok(runtime) = runtime.lock() {
                // W3.3：带上段 status 与当前真实分段（对齐 C++ 活 ctx）。
                runtime.set_engine_composition(self.engine.context().composition());
                runtime.set_engine_spans(&self.syllable_spans);
                // 引擎翻译期间建的 filter 协程同步的还是上一轮分段；
                // 段标签更新后重新同步 ctx，filter 函数才能看到本轮段。
                runtime.update_context(input);
            }
        }
        let mut collected: Vec<engine::candidate::CandidatePtr> = Vec::new();
        let segmentation = self.segmentation_snapshot(input);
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
        // 有其他候选即压制；分类侧收集 `raw` 候选，链接搬运完后按此规则
        // 决定去留。
        let mut echo_pending: Vec<engine::candidate::CandidatePtr> = Vec::new();
        let engine_t9_filter = self
            .engine
            .schema()
            .config()
            .get_list("engine/filters")
            .is_some_and(|list| {
                list.iter().any(|item| {
                    item.as_value()
                        .and_then(|value| value.as_str())
                        .is_some_and(|name| name == "t9_filter")
                })
            });
        // 码表翻译器只有在主翻译器完全没有候选时才回退造句
        // （enable_sentence && !translation）。
        let mut has_translation_candidates = false;
        // W1.7：引擎组件链产出候选——末段段菜单优先（逐段翻译的并集流），
        // 没有时取整串兜底菜单（`install_context_menu_fallback` 产物）；
        // 脚本类候选延后与用户词、句候选交错，其余按链序保留。
        let has_selected_prefix_raw_tail = {
            let segments = self.engine.context().composition().segments();
            segments
                .last()
                .is_some_and(|segment| segment.has_tag("raw") || segment.start == segment.end)
                && segments.len() > 1
                && segments.iter().take(segments.len() - 1).any(|segment| {
                    segment.has_tag("abc") && segment.get_selected_candidate().is_some()
                })
        };
        let engine_links = if has_selected_prefix_raw_tail {
            // FluidEditor AddToInput 保留已选段并追加 raw 尾段时，C++ 末段
            // raw 无候选，context 菜单为空，preedit 显示已选文本+raw 字符。
            self.engine.context_mut().clear_menu();
            Vec::new()
        } else {
            self.take_engine_translations()
        };
        // 影子路径判据：引擎组件链没有产出（下面搬运时 `engine_links` 被移走）。
        // 方案显式声明了 `engine/translators` 时以引擎链为准（无候选即空），
        // 只有未声明引擎翻译器的方案才回退 Session 影子翻译器。
        let has_engine_translators = self
            .engine
            .schema()
            .config()
            .get_list("engine/translators")
            .is_some_and(|list| !list.is_empty());
        let shadow_path = engine_links.is_empty() && !has_engine_translators;
        // 引擎路径由 `engine/filters` 的 simplifier 组件转换；Session 侧
        // 只在影子路径补装转换，避免重复展开。
        let enabled_simplifiers: Vec<usize> = if shadow_path {
            self.simplifiers
                .iter()
                .enumerate()
                .filter(|(_, (option, tags, _))| {
                    if !self.engine.context().get_option(option) {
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
                .collect()
        } else {
            Vec::new()
        };
        if shadow_path {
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
                while let Some(candidate) = link.peek() {
                    // t9 过滤器给类型加 `'t9` 后缀，分类时剥掉。
                    let kind = candidate.genuine_type();
                    let kind = kind.strip_suffix("'t9").unwrap_or(kind);
                    // 引擎菜单已按 `MergedTranslation` 排序并经唯一化链：
                    // 保持其候选顺序，只挑出 echo 的 raw 延后决定去留。
                    if kind == "raw" {
                        echo_pending.push(candidate);
                    } else if script_mode
                        && (matches!(kind, "user_phrase" | "sentence")
                            || (candidate.code().is_some()
                                && matches!(kind, "phrase" | "completion")))
                    {
                        if enabled_simplifiers.is_empty() {
                            collected.push(candidate);
                        } else {
                            let mut forms = Vec::new();
                            for index in &enabled_simplifiers {
                                let simplifier = &mut self.simplifiers[*index].2;
                                if !simplifier.convert(&candidate, &mut forms) {
                                    forms.push(candidate.clone());
                                }
                            }
                            collected.extend(forms);
                        }
                    } else {
                        has_translation_candidates |= self.table_translator;
                        collected.push(candidate);
                    }
                    link.next();
                }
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
        let has_reliable_phrase = if shadow_path && script_mode {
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
            // 同一文本只保留先出现的候选；T9 的重复来自提权窗口重叠，
            // 交给最终菜单的惰性 uniquifier 合并（不能在此提前丢弃）。
            if !engine_t9_filter {
                let mut seen = std::collections::BTreeSet::new();
                script_system.retain(|candidate| seen.insert(candidate.text().to_string()));
            }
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
        } else if shadow_path {
            // 影子路径（引擎链无产出）：Session 级用户词与句候选兜底——
            // 无 `engine` 段的方案直接透传，这层是 Rust 影子语义；声明了
            // 引擎链的方案用户词已并入翻译流，不再走这里。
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
            // 只有码表翻译器（`TableTranslator::Query` 的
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
        // W1.7 increment 5：filters 已迁引擎组件链（段菜单装配时挂入）；
        // 引擎链接有产出时候选已过滤，Session 影子 filter 只在影子路径
        //（引擎链无产出）补装。
        if !lookup_input.is_empty() {
            // 反查候选由引擎级 `reverse_lookup_translator` 产出（它本身就是
            // Translator），不再由 Session 手工插入——手工插入的候选会被
            // 引擎段菜单覆盖，且顺序与参考实现不符。
            // 用户词由码表翻译流的 `uter_` 侧并入（`TableTranslation` 的
            // `PreferUserPhrase` 交错），同文本重复由 `DistinctTranslation` 收敛。
            if shadow_path && let Some(filter) = &self.reverse_lookup_filter {
                collected = filter.apply(collected);
            }
        }
        // 引擎路径已由 ContextualTranslation 加权，影子路径在这里补装。
        if shadow_path
            && self
                .engine
                .schema()
                .config()
                .get_bool("translator/contextual_suggestions")
                .unwrap_or(false)
            && let Some(grammar) = &self.grammar
        {
            // C++ `GetPrecedingText`（start=0 影子口径）：提交历史末条。
            let preceding = self
                .engine
                .context()
                .commit_history()
                .last()
                .map(|record| record.text.clone())
                .unwrap_or_default();
            collected =
                rerank_contextual(collected, grammar.as_ref(), &preceding, lookup_input.len());
        }
        if shadow_path
            && self.charset_filter
            && !self.engine.context().get_option("extended_charset")
        {
            collected = gears::charset_filter::filter_candidates(collected);
        }
        if shadow_path && self.single_char_filter {
            collected = gears::single_char_filter::reorder(collected);
        }
        if shadow_path && self.t9_filter {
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
            // 拼音九键（有 script_translator）默认开启单字提权（插入点第 5
            // 个候选）；英文九键默认关闭。配置可覆盖。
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
            // 默认提权只对纯数字输入生效。含分词键时首音节已收敛，候选的
            // start 均归一为 0，无法复现 start>0 排除，故不提权。显式配置
            // `single_char_promote_after` 时按配置生效（接口级调用不经过
            // 按键门控）。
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
                        .map(plugin_t9::filter_component::is_promotable_single)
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
                    // 默认提权：窗口首项与头部末项重叠，重复项由 uniquifier
                    // 合并成 `uniquified` 候选。菜单翻页会额外探测第 5 个之后
                    // 的重复，而 `menu.prepare(page_size)` 拉满即停；这里在
                    // 进菜单前主动合并一次，保证首页槽位语义一致。
                    let promoted = plugin_t9::filter_component::promote_single_chars_window(
                        collected,
                        promote_after,
                        max_lift,
                    );
                    // 仅纯数字输入做主动合并：含分词键时后缀窗口不把重复
                    // 暴露在首页（如 `64'6` 的第 5 个「吗」不合并）。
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
        if filtered.size() > 0 || (shadow_path && !self.lua_filters.is_empty()) {
            // 去重是挂在 Menu 上的懒过滤：菜单拉多少就检查多少，深处重复
            // 不会把首页候选包成 uniquified。
            // 引擎路径的 uniquifier 已在 filters 链中先于 simplifier 执行；
            // Session 再做 opencc 展开后不能再次合并，否则不同繁体原文
            // 简体化后的同形候选会被错误压成一条。
            let has_engine_simplifier = self
                .engine
                .schema()
                .config()
                .get_list("engine/filters")
                .is_some_and(|list| {
                    list.iter().any(|item| {
                        item.as_value()
                            .and_then(|value| value.as_str())
                            .is_some_and(|name| {
                                name == "simplifier" || name.starts_with("simplifier@")
                            })
                    })
                });
            let final_uniquifier = self.uniquifier && (shadow_path || !has_engine_simplifier);
            let mut translation: Box<dyn Translation> = if final_uniquifier {
                Box::new(engine::translation::UniquifiedTranslation::new(Box::new(
                    filtered,
                )))
            } else {
                Box::new(filtered)
            };
            // lua filter 链：引擎路径已在段菜单装配（带真实段门控），
            // 影子路径在这里补装。
            if shadow_path {
                for filter in &mut self.lua_filters {
                    translation = filter.apply_lazy_with_segments(
                        translation,
                        input,
                        segmentation.segments(),
                    );
                }
            }
            // 菜单逐次翻译重建：先清旧候选，否则 add_translation 会在复用
            // 的 context 菜单上累积出重复候选。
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
        // 翻译/菜单期间 Lua 现场写入（如 property）先落真实 Context 并通知，
        // 最后再发 update，对齐参考 Engine 回调顺序。
        self.drain_lua_writes();
        self.run_lua_update();
        self.drain_lua_writes();
        if input_changed {
            self.engine.context_mut().notify_update();
            self.engine.mark_composed_update_serial();
        }
        self.lua_update_suppressed
            .store(false, std::sync::atomic::Ordering::Relaxed);
    }

    /// 丢弃处理器留下的挂起提交请求（候选选择走原生链路时）。
    fn discard_pending_commit(&mut self) {
        let context = self.engine.context_mut();
        let _ = context.take_pending_commit();
        let _ = context.take_pending_commit_input();
        let _ = context.take_pending_commit_code();
        let _ = context.take_pending_commit_select();
        let _ = context.take_pending_commit_silent();
    }

    /// 结算 Context 中挂起的提交请求：普通提交学习后上屏并视来源补发
    /// select；静默提交只落历史与 sink；带余段输入时继续组合。
    fn settle_pending_commit(&mut self) -> bool {
        let context = self.engine.context_mut();
        let Some((text, commit_type)) = context.take_pending_commit() else {
            return false;
        };
        let remainder = context.take_pending_commit_input();
        let code = context.take_pending_commit_code();
        let selected = context.take_pending_commit_select();
        let silent = context.take_pending_commit_silent();
        if silent {
            // 直接落历史的提交（AsciiComposer 上屏等）：历史 + sink，
            // 无 commit/select 通知，无学习/编码/预测刷新。
            self.commit_engine_raw(&text);
        } else {
            self.learn_selected_entry(&text, code.as_deref(), &commit_type, None);
            self.commit_text_typed(&text, &commit_type);
            // 只有候选确认/选择才发 select；原始上屏（Return / 标点直出）
            // 只有 commit + update。
            if selected {
                // select 信号嵌套 OnSelect → Commit(commit)+Clear(update)，
                // select 通知最后才到。
                self.engine.context_mut().notify_select();
            }
        }
        if let Some(remainder) = remainder.filter(|input| !input.is_empty()) {
            self.set_input(&remainder);
        }
        true
    }

    /// 标准按键管线：Lua processor 先行，随后交给 `Engine` 的 schema
    /// processor 链（ascii_composer/speller/punctuator/selector/navigator/
    /// express_editor），最后统一重建组合或执行上屏。
    pub fn process_key(&mut self, keycode: u32, modifier: i32) -> bool {
        // C++ `ConcreteEngine` 把 Switcher 常驻在处理器链最前（`processors_[0]`），
        // 热键唤出/激活态按键都由它先消费。
        let switcher_key = engine::key_event::KeyEvent::new(keycode, modifier);
        if self.process_switcher_key(&switcher_key) {
            return true;
        }
        const RELEASE_MASK: i32 = 1 << 30;
        let is_release = modifier & RELEASE_MASK != 0;
        if is_release && !self.chord_enabled && !self.ascii_switch_enabled {
            return false;
        }
        let prediction_placeholder = self
            .engine
            .context()
            .composition()
            .segments()
            .last()
            .is_some_and(|segment| segment.has_tag("prediction"));
        if prediction_placeholder && !is_release {
            if matches!(keycode, 0xff08 | 0xff1b) {
                self.clear_prediction();
                self.engine.context_mut().clear();
                return true;
            }
            let prediction_menu_empty = self
                .engine
                .context()
                .composition()
                .segments()
                .last()
                .and_then(|segment| segment.menu.as_ref())
                .is_none_or(|menu| menu.borrow().candidate_count() == 0);
            if prediction_menu_empty && keycode == 0x20 && modifier == 0 {
                self.engine.context_mut().notify_commit();
                self.engine.context_mut().clear();
                self.engine.context_mut().push_commit_record("raw", "");
                self.last_committed = Some(String::new());
                self.commit_serial = self.commit_serial.wrapping_add(1);
                self.last_commit_type = Some("raw".to_string());
                self.run_lua_memorize("");
                self.clear_prediction();
                return true;
            }
            if prediction_menu_empty
                && (u32::from(b'1')..=u32::from(b'9')).contains(&keycode)
                && modifier == 0
            {
                return true;
            }
        }
        // C++ `Speller::AutoSelectAtMaxCodeLength`：写入下一个首字母前，
        // 先确认已达最长码且整串覆盖输入的 table/Simple 候选。
        if !is_release
            && modifier & engine::key_table::CONTROL_MASK == 0
            && modifier & engine::key_table::ALT_MASK == 0
            && modifier & engine::key_table::SUPER_MASK == 0
            && (0x20..0x7f).contains(&keycode)
        {
            let max_code_length = self
                .engine
                .schema()
                .config()
                .get_int("speller/max_code_length")
                .unwrap_or(0);
            if max_code_length > 0
                && let Some(ch) = char::from_u32(keycode)
            {
                let config = self.engine.schema().config();
                let use_space = config.get_bool("speller/use_space").unwrap_or(false);
                let alphabet = config.get_string("speller/alphabet").unwrap_or_default();
                let initials = config
                    .get_string("speller/initials")
                    .filter(|initials| !initials.is_empty())
                    .unwrap_or_else(|| alphabet.clone());
                let delimiters = config.get_string("speller/delimiter").unwrap_or_default();
                let valid_key = !(ch == ' '
                    && (!use_space || modifier & engine::key_table::SHIFT_MASK != 0))
                    && (ch == ' ' || alphabet.contains(ch) || delimiters.contains(ch));
                if valid_key && initials.contains(ch) {
                    let input = self.engine.context().input().to_string();
                    let index = self.engine.context().highlighted_index();
                    let candidate = self
                        .engine
                        .context_mut()
                        .menu_mut()
                        .and_then(|menu| menu.get_candidate_at(index));
                    if let Some(candidate) = candidate
                        && candidate.end() == input.len()
                        && candidate.end().saturating_sub(candidate.start()) as i64
                            >= max_code_length
                    {
                        let auto_selectable = speller_candidate_auto_selectable(&candidate);
                        let has_delimiter = input
                            .get(candidate.start()..)
                            .is_some_and(|tail| tail.chars().any(|ch| delimiters.contains(ch)));
                        if auto_selectable && !has_delimiter {
                            let _ = self.select_candidate(index);
                            // C++ `Speller::ProcessKeyEvent` 同一 `if/else if` 跳过
                            // 本键的 `auto_clear: max_length/manual` 前置清理。
                            self.engine
                                .context_mut()
                                .set_auto_selected_at_max_code(true);
                        }
                    }
                }
            }
        }
        // C++ `AutoSelectPreviousMatch` 只在未设 `max_code_length` 且未设
        // `auto_select_pattern` 时生效；最长码/正则模式下不回溯上屏前次候选。
        let config = self.engine.schema().config();
        let previous_match_enabled = config.get_bool("speller/auto_select").unwrap_or(false)
            && config.get_int("speller/max_code_length").unwrap_or(0) <= 0
            && config
                .get_string("speller/auto_select_pattern")
                .unwrap_or_default()
                .is_empty();
        let previous_auto_select_candidate =
            if previous_match_enabled && self.engine.context().has_menu() {
                let index = self.engine.context().highlighted_index();
                self.engine
                    .context_mut()
                    .menu_mut()
                    .and_then(|menu| menu.get_candidate_at(index))
            } else {
                None
            };
        self.engine
            .context_mut()
            .set_page_start(self.page_no.saturating_mul(self.page_size));
        let before = self.engine.context().input().to_string();
        let key_event = engine::key_event::KeyEvent::new(keycode, modifier);
        self.engine.context_mut().begin_defer_updates();
        let accepted = self.engine.process_key(&key_event);
        // 组合期间 Lua 翻译/过滤写入的 property 等先落真实 Context 并通知，
        // 再补发本键暂存的 update（对齐参考 Engine 回调顺序）。
        self.drain_lua_writes();
        self.engine.context_mut().end_defer_updates();
        self.engine.context_mut().take_auto_selected_at_max_code();
        let appended_commit = self.engine.context_mut().take_pending_append_commit();
        let has_appended_commit = !appended_commit.is_empty();
        if has_appended_commit {
            // 后处理器（`ShapeProcessor`）直接 sink 全角文本：消费按键（不再发
            // unhandled_key），输出追加到本键已有的提交之后。
            self.pending_commit_suffix.push_str(&appended_commit);
            // 若处理器留下待结算的整串提交（DirectCommit），C++ 先在处理器内
            // 提交并记提交历史、之后才记未处理键 `thru`，这里延到提交之后。
            if !self.engine.context().has_pending_commit_composition() {
                self.record_unhandled_key_history(&key_event);
            }
        }
        let punctuator_digit = self
            .engine
            .context_mut()
            .take_pending_punctuator_digit_separator();
        let punctuator_key = self.engine.context_mut().take_pending_punctuator_key();
        if let Some(text) = self.engine.context_mut().take_pending_sink_text() {
            self.append_commit_buffer(&text);
            self.append_commit_buffer(&appended_commit);
            self.last_committed = Some(text);
            self.last_commit_type = Some("raw".to_string());
            self.engine.context_mut().clear();
            self.refresh_prediction();
            return true;
        }
        if self.engine.context_mut().take_pending_delete_candidate() {
            let index = self.engine.context().highlighted_index();
            let candidate = self
                .engine
                .context_mut()
                .menu_mut()
                .and_then(|menu| menu.get_candidate_at(index));
            if let Some(candidate) = candidate {
                self.engine.context_mut().notify_update();
                let text = candidate.text().to_string();
                let candidate_code = candidate.code().map(str::to_string);
                let candidate_type = candidate.candidate_type().to_string();
                if self.user_dict_enabled
                    && let Some(user_dict) = &mut self.user_dict
                    && candidate_type != "prediction"
                    && candidate_type != "sentence"
                    && let Some(code) = candidate_code.as_deref().filter(|code| !code.is_empty())
                {
                    let entry = dict::user_dictionary::DictEntry {
                        text,
                        custom_code: code.to_string(),
                        ..dict::user_dictionary::DictEntry::default()
                    };
                    user_dict.update_entry(&entry, -1);
                    self.persist_user_dict();
                }
                self.engine.context_mut().notify_delete();
                self.run_lua_delete();
            }
            self.append_commit_buffer(&appended_commit);
            return true;
        }
        if self.engine.context_mut().take_pending_script_commit() {
            let script =
                engine::composition::script_text(self.engine.context().composition(), true);
            self.append_commit_buffer(&script);
            self.append_commit_buffer(&appended_commit);
            self.last_committed = Some(script);
            self.last_commit_type = Some("raw".to_string());
            self.engine.context_mut().clear();
            self.refresh_prediction();
            return true;
        }
        if self.engine.context_mut().take_pending_commit_composition() {
            let snapshot = self.composition_learning_snapshot();
            if self.engine.commit_composition() {
                self.finish_engine_commit(&snapshot);
                self.append_commit_buffer(&appended_commit);
                if has_appended_commit {
                    self.record_unhandled_key_history(&key_event);
                }
                if !accepted {
                    self.engine.context_mut().notify_unhandled_key(&key_event);
                    self.on_unhandled_key(&key_event);
                    return false;
                }
                return true;
            }
        }
        if let Some(index) = self.engine.context_mut().take_pending_select_index() {
            // 候选选择走 Engine 原生选择链路；丢弃处理器留下的提交请求。
            self.discard_pending_commit();
            let selected = self.select_candidate_from_key(index);
            self.append_commit_buffer(&appended_commit);
            // 确认选择后补设选项（如 `AsciiComposer` `commit_text` 切回西文）。
            let options = self.engine.context_mut().take_options_after_select();
            for (name, value) in options {
                self.engine.context_mut().set_option(&name, value);
            }
            // 延后的 unhandled_key：C++ 中候选确认通知先于按键未处理通知。
            if let Some(deferred) = self.engine.context_mut().take_pending_unhandled_key() {
                self.engine.context_mut().notify_unhandled_key(&deferred);
                if !is_release {
                    self.on_unhandled_key(&deferred);
                }
            }
            if selected {
                return true;
            }
            return accepted;
        }
        if self.settle_pending_commit() {
            self.append_commit_buffer(&appended_commit);
            return true;
        }
        self.drain_synthetic_keys();
        if let Some(delta) = self.engine.context_mut().take_pending_page() {
            let moved = if delta < 0 {
                self.page_up()
            } else {
                self.page_down()
            };
            self.append_commit_buffer(&appended_commit);
            return moved || accepted;
        }
        let after = self.engine.context().input().to_string();
        if after != before {
            let caret = self.engine.context().caret_pos();
            self.set_input(&after);
            self.engine.context_mut().set_caret_pos(caret);
            let _ = self
                .engine
                .context_mut()
                .take_pending_digit_separator_forward();
            // 标点处理器 `PushInput`/数字分隔符推入后的动作判定（C++ 在同步
            // Compose 之后执行；这里等 Session 重建完组合与菜单再判定）。
            if let Some(commit) = punctuator_digit {
                let action =
                    gears::punctuator_digit_separator_action(self.engine.context_mut(), commit);
                self.apply_punctuator_action(action);
                self.append_commit_buffer(&appended_commit);
                return true;
            }
            if let Some(key) = punctuator_key {
                let config = self.engine.schema().config().clone();
                let action =
                    gears::punctuator_post_action(self.engine.context_mut(), &config, &key);
                self.apply_punctuator_action(action);
                self.append_commit_buffer(&appended_commit);
                return true;
            }
            if let Some(previous) = previous_auto_select_candidate
                && after.len() > previous.end()
                && self
                    .engine
                    .context()
                    .menu()
                    .is_none_or(|menu| menu.candidate_count() == 0)
            {
                let delimiters = self
                    .engine
                    .schema()
                    .config()
                    .get_string("speller/delimiter")
                    .unwrap_or_default();
                let converted = after.get(..previous.end()).unwrap_or_default();
                let has_delimiter = converted
                    .get(previous.start()..)
                    .is_some_and(|tail| tail.chars().any(|ch| delimiters.contains(ch)));
                if speller_candidate_auto_selectable(&previous) && !has_delimiter {
                    let text = previous.text().to_string();
                    let code = previous.code().map(str::to_string);
                    let candidate_type = previous.candidate_type().to_string();
                    let rest = after.get(previous.end()..).unwrap_or_default().to_string();
                    self.engine.context_mut().notify_select();
                    self.engine.context_mut().notify_update();
                    self.finish_selected_candidate(
                        &text,
                        code.as_deref(),
                        &candidate_type,
                        true,
                        None,
                    );
                    self.engine.context_mut().push_commit_record("raw", "");
                    self.engine.context_mut().notify_commit();
                    self.engine.context_mut().notify_update();
                    self.set_input(&rest);
                    self.append_commit_buffer(&appended_commit);
                    return true;
                }
                // `FindEarlierMatch`：上一个候选不可整串自动上屏时，逐字符
                // 缩短输入，查找更早的可自动上屏 table/Simple 候选；命中提交
                // 后余串无菜单时递归继续拆分（见 `find_earlier_match`）。
                let _ = self.find_earlier_match(previous.start(), previous.end(), &delimiters);
            }
            let _ = self.maybe_auto_select();
            self.append_commit_buffer(&appended_commit);
            return true;
        }
        // 输入没变（标点同键换候选、光标导航重组等）：段菜单比 context 菜单
        // 镜像新或镜像为空时，以段菜单为准重建（保留处理器移动过的高亮）；
        // C++ `RimeGetContext` 直接读末段段菜单。重建还要求本轮重组确实
        // 新翻译过段且内容与镜像有差——保留段的懒链可能已被会话管线掏空，
        // 照搬反而会把镜像写坏。
        if punctuator_digit.is_some() || punctuator_key.is_some() {
            if let Some(commit) = punctuator_digit {
                let action =
                    gears::punctuator_digit_separator_action(self.engine.context_mut(), commit);
                self.apply_punctuator_action(action);
            }
            if let Some(key) = punctuator_key {
                let config = self.engine.schema().config().clone();
                let action =
                    gears::punctuator_post_action(self.engine.context_mut(), &config, &key);
                self.apply_punctuator_action(action);
            }
        }
        let segment_menu_ready = self
            .engine
            .context()
            .composition()
            .segments()
            .last()
            .and_then(|segment| segment.menu.as_ref())
            .is_some();
        let mirror_stale = segment_menu_ready
            && self.engine.last_key_recomposed()
            && self.engine.last_compose_retranslated()
            && segment_menu_diverges(&self.engine);
        if segment_menu_ready && (self.engine.context().menu().is_none() || mirror_stale) {
            let highlighted = self.engine.context().highlighted_index();
            self.engine.context_mut().clear_menu();
            self.sync_segment_menu();
            if highlighted > 0 {
                self.engine.context_mut().highlight(highlighted);
            }
            self.append_commit_buffer(&appended_commit);
            return accepted;
        }
        if !accepted && !is_release {
            self.on_unhandled_key(&key_event);
        }
        self.append_commit_buffer(&appended_commit);
        accepted
    }

    /// 对齐 C++ `Speller::FindEarlierMatch(ctx, start, end)`：从 `end-1`
    /// 向 `start+1` 逐字节缩短当前输入，每段都 `set_input` 重建菜单；命中
    /// 可整串自动上屏的候选即提交，随后若余串仍无菜单，则按其组合当前段
    /// 的起止递归继续拆分（一次按键可提交多段）。C++ 在 `_auto_commit` 下
    /// 提交后把局部 `end` 归零，递归条件为 `next_start == end`（即 0），
    /// 这里以 `next_start == 0` 对应。
    ///
    /// `delimiters` 为 `speller/delimiter`；返回是否至少提交过一次。
    fn find_earlier_match(&mut self, start: usize, mut end: usize, delimiters: &str) -> bool {
        if end <= start + 1 {
            return false;
        }
        let input = self.engine.context().input().to_string();
        while end > start + 1 {
            end -= 1;
            let Some(converted) = input.get(..end) else {
                continue;
            };
            // C++ `ctx->set_input(converted)`：清组合 + 写输入 + 重组，发一次 update。
            self.set_input(converted);
            if self
                .engine
                .context()
                .menu()
                .is_none_or(|menu| menu.candidate_count() == 0)
            {
                break;
            }
            let index = self.engine.context().highlighted_index();
            let Some(candidate) = self
                .engine
                .context_mut()
                .menu_mut()
                .and_then(|menu| menu.get_candidate_at(index))
            else {
                break;
            };
            let has_delimiter = converted
                .get(candidate.start()..)
                .is_some_and(|tail| tail.chars().any(|ch| delimiters.contains(ch)));
            if candidate.end() != end
                || has_delimiter
                || !speller_candidate_auto_selectable(&candidate)
            {
                continue;
            }
            let rest = input.get(end..).unwrap_or_default().to_string();
            let selected_text = candidate.text().to_string();
            let selected_type = candidate.candidate_type().to_string();
            if !self.engine.commit_composition() {
                continue;
            }
            // C++ 的 commit 缓冲在一次按键内累积：递归再提交时把文本追加到
            // 已提交文本之后（如 `ni` 提「你」+ `h` 提「哈」→「你哈」）。
            let display_text = self.format_commit_text(&selected_text);
            self.append_commit_buffer(&display_text);
            match self.last_committed.as_mut() {
                Some(committed) => committed.push_str(&display_text),
                None => self.last_committed = Some(display_text),
            }
            self.last_commit_type = Some(selected_type);
            // C++ 在提交后 `ctx->set_input(rest)`，余串若无菜单则递归拆分。
            self.set_input(&rest);
            let no_menu = self
                .engine
                .context()
                .menu()
                .is_none_or(|menu| menu.candidate_count() == 0);
            let (next_start, next_end) = {
                let composition = self.engine.context().composition();
                (
                    composition.get_current_start_position(),
                    composition.get_current_end_position(),
                )
            };
            if no_menu && next_start == 0 {
                let _ = self.find_earlier_match(next_start, next_end, delimiters);
            }
            return true;
        }
        // C++ 循环未命中时 `ctx->set_input(input)` 恢复整串。
        self.set_input(&input);
        false
    }

    /// 把末段的段菜单同步到 context 菜单（整条翻译流原样搬运）。
    pub(super) fn sync_segment_menu(&mut self) {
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
}

/// 末段段菜单的已备候选与 context 菜单镜像是否有差（按文本/注释/preedit
/// 逐位比较）；没有镜像视为有差。
fn segment_menu_diverges(engine: &Engine) -> bool {
    let context = engine.context();
    let Some(seg_menu) = context
        .composition()
        .segments()
        .last()
        .and_then(|segment| segment.menu.as_ref())
    else {
        return false;
    };
    let Some(context_menu) = context.menu() else {
        return true;
    };
    let seg_count = seg_menu.borrow().candidate_count();
    if seg_count != context_menu.candidate_count() {
        return true;
    }
    (0..seg_count).any(|index| {
        match (
            seg_menu.borrow().candidate_at(index),
            context_menu.candidate_at(index),
        ) {
            (Some(left), Some(right)) => {
                left.text() != right.text()
                    || left.comment() != right.comment()
                    || left.preedit() != right.preedit()
            }
            _ => true,
        }
    })
}

impl Session {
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
        let t9_filter = engine
            .schema()
            .config()
            .get_list("engine/filters")
            .is_some_and(|list| {
                list.iter().any(|item| {
                    item.as_value()
                        .and_then(|value| value.as_str())
                        .is_some_and(|name| name == "t9_filter")
                })
            });
        engine
            .context()
            .composition()
            .segments()
            .last()
            .and_then(|segment| segment.menu.as_ref())
            .and_then(|cell| {
                let mut borrowed = cell.borrow_mut();
                if t9_filter {
                    // T9：保持惰性链，避免 all_candidates 把深处重复提前合并。
                    let mut links: Vec<Box<dyn Translation>> = Vec::new();
                    let mut prepared = engine::translation::FifoTranslation::new();
                    for index in 0..borrowed.candidate_count() {
                        if let Some(candidate) = borrowed.candidate_at(index) {
                            prepared.append(candidate);
                        }
                    }
                    if prepared.size() > 0 {
                        links.push(Box::new(prepared) as Box<dyn Translation>);
                    }
                    let mut chain = borrowed.take_translations();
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
                    return (!links.is_empty()).then_some(links);
                }
                let candidates = borrowed.all_candidates();
                if candidates.is_empty() {
                    return None;
                }
                let mut fifo = engine::translation::FifoTranslation::new();
                for candidate in candidates {
                    fifo.append(candidate);
                }
                Some(vec![Box::new(fifo) as Box<dyn Translation>])
            })
    }

    /// 搬运菜单：已备候选在前，其余翻译流链接按序在后；空链接不搬运
    /// （兜底路径接管）。
    fn drain_menu_translations(menu: &mut engine::menu::Menu) -> Vec<Box<dyn Translation>> {
        let mut links: Vec<Box<dyn Translation>> = Vec::new();
        // 段菜单持久保留候选：只克隆已备候选，不掏空段菜单，非末段的
        // preedit 才能取到已选词（如 `ni.` 的 `你`）。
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
        // 懒分页：合并补丁只在菜单真拉到深处才写回，搬运流取引擎级
        // uniquifier 之下的源流，由消费菜单懒去重。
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
                // 段菜单持久保留候选：只克隆已备候选，不掏空段菜单，非末段的
                // preedit 才能取到已选词（如 `ni.` 的 `你`）。
                for index in 0..borrowed.candidate_count() {
                    if let Some(candidate) = borrowed.candidate_at(index) {
                        fifo.append(candidate);
                    }
                }
                let mut chain = borrowed.take_translations();
                // 懒分页：合并补丁只在菜单真拉到深处才写回，搬运流取引擎级
                // uniquifier 之下的源流，由消费菜单懒去重。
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
                // 空菜单不搬运（兑底路径接管）。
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
                    self.discard_pending_commit();
                    if !fallback.is_empty() {
                        self.commit_text_typed(&fallback, "raw");
                        fallback.clear();
                    }
                    self.select_candidate_from_key(index);
                    continue;
                }
                if !fallback.is_empty() && self.engine.context().has_pending_commit() {
                    self.commit_text_typed(&fallback, "raw");
                    fallback.clear();
                }
                if self.settle_pending_commit() {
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
    /// C++ `CommitHistory::Push(KeyEvent)`：无修饰 BackSpace/Return 清空历史，
    /// 可打印 ASCII 记 `thru`。
    pub(crate) fn record_unhandled_key_history(&mut self, key: &engine::key_event::KeyEvent) {
        const XK_BACKSPACE: u32 = 0xff08;
        const XK_RETURN: u32 = 0xff0d;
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
    }

    pub(crate) fn on_unhandled_key(&mut self, key: &engine::key_event::KeyEvent) {
        const SHIFT_MASK: i32 = 1 << 0;
        const XK_BACKSPACE: u32 = 0xff08;
        self.record_unhandled_key_history(key);
        if key.modifier() & !SHIFT_MASK != 0 {
            return;
        }
        if key.keycode() == XK_BACKSPACE {
            // Predictor 在 BackSpace 上清空预测（但通常返回 kNoop）。
            self.clear_prediction();
            self.prediction_iteration = 0;
            let learned = std::mem::take(&mut self.learned_entries);
            self.revert_user_dict_transaction(&learned);
        }
        if let Some(user_dict) = &mut self.user_dict {
            user_dict.commit_pending_transaction();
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
        let candidate_count = self
            .engine
            .context()
            .menu()
            .map_or(0, engine::menu::Menu::candidate_count);
        if candidate_count == 0 {
            if auto_clear == "auto" {
                self.set_input("");
                return true;
            }
            return false;
        }
        if !auto_select {
            return false;
        }
        // C++ `AutoSelectUniqueCandidate`：`seg.menu->Prepare(2) == 1` 才属于
        // 唯一候选（不能被当前页只备了 1 条所骗）。
        let unique_candidate = self
            .engine
            .context_mut()
            .menu_mut()
            .is_some_and(|menu| menu.prepare(2) == 1);
        // 自动上屏由 auto_select 一项控制，唯一候选即上屏，没有单独的开关。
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
        let tail = input.get(candidate.start()..).unwrap_or_default();
        let auto_selectable = candidate.end() == input_length
            && speller_candidate_auto_selectable(&candidate)
            && !tail.chars().any(|ch| delimiters.contains(ch));
        if !auto_selectable {
            return false;
        }
        let reached_max = max_code_length > 0 && candidate_length >= max_code_length;
        let matches_input = match &pattern {
            Some(pattern) => {
                // 同 C++ `input.substr(cand->start(), cand->end())`（第二个参数是长度），
                // 且 boost::regex_match 要求整串匹配。
                let start = candidate.start().min(input.len());
                let end = start.saturating_add(candidate.end()).min(input.len());
                let code = String::from_utf8_lossy(&input.as_bytes()[start..end]);
                pattern
                    .find(&code)
                    .is_some_and(|found| found.start() == 0 && found.end() == code.len())
            }
            // 没配 auto_select_pattern 时，必须到最长码才自动上屏。
            None => max_code_length == 0 || reached_max,
        };
        if unique_candidate && matches_input {
            return self.select_candidate(0);
        }
        false
    }

    pub fn switch_schema(&mut self, schema_id: &str, schema_name: &str) {
        self.schema_id = schema_id.to_string();
        self.schema_name = schema_name.to_string();
    }
}
