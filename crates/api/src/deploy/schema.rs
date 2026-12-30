//! 切方案：按 `engine/translators`、`engine/filters` 装配整个引擎。

use crate::deploy::LuaPipelineProcessor;
use crate::*;

use super::XimeApi;
use crate::deploy::artifact_path;

impl XimeApi {
    pub fn switch_schema(&mut self, session_id: u64, schema_id: &str) -> bool {
        if schema_id == ".default" {
            let resolved = self
                .session(session_id)
                .and_then(|session| session.create_default_schema_id());
            if let Some(resolved) = resolved {
                return self.switch_schema(session_id, &resolved);
            }
        }
        let schema_path = self.data_dir.as_ref().and_then(|dir| {
            let plain = dir.join(format!("{schema_id}.schema.yaml"));
            if plain.is_file() {
                return Some(plain);
            }
            let built = dir.join("build").join(format!("{schema_id}.schema.yaml"));
            built.is_file().then_some(built)
        });
        let identity = self.identity.clone();
        let loaded = schema_path
            .as_ref()
            .and_then(|path| Self::load_schema_config_cached(path).ok());
        let data_dir = self.data_dir.clone();
        let shared_data_dir = self.shared_data_path();
        let sync_dir = self.deployer_sync_dir();
        let schema_name = match loaded.as_ref() {
            Some(config) => config
                .get_string("schema/name")
                .unwrap_or_else(|| schema_id.to_string()),
            None => format!("{schema_id}?"),
        };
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
        let page_size_override = self.schema_page_sizes.get(schema_id).copied();
        self.session(session_id).is_some_and(|session| {
            session.disconnect_lua_notifiers();
            session.engine.context_mut().clear_unhandled_key_notifier();
            session.switch_schema(schema_id, &schema_name);
            session.schema_list = schema_list.clone();
            // `schema_list_translator` 组件按当前方案 id 打 ✓，切方案时回写。
            if let Ok(mut current) = session.schema_list_current.lock() {
                *current = schema_id.to_string();
            }
            // `context_->Clear()` 清空
            // 输入与组合（并发一次 update 通知），随后 `ClearTransientOptions()`
            // 只清 `_` 前缀的临时选项——普通选项（如 `ascii_mode`）跨方案保留，
            // 再由 `InitializeOptions` 按 `switches[].reset` 回写并逐条发通知。
            session.engine.context_mut().clear();
            session.engine.context_mut().clear_transient_options();
            // 会话侧影子状态同步归零：候选菜单、页码、音节跨度与预测链都属
            // 于上一个方案（参考实现里这些由新组件实例接管）。
            session.page_no = 0;
            session.syllable_spans.clear();
            session.engine.context_mut().set_syllable_spans(Vec::new());
            session.prediction_iteration = 0;
            // 旧方案的语法模型不跨方案保留；失败/无模型时下面会换成空库实例。
            session.grammar = None;
            session.resources.clear_grammar();
            if let Some(predictor) = &mut session.predictor {
                predictor.clear();
            }
            if let Some(mut config) = loaded {
                if let Some(size) = page_size_override.filter(|size| *size > 0) {
                    config.set_int("menu/page_size", size as i64);
                }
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
                // C++ `TableTranslator` 成员默认：`encode_commit_history_ = true`、
                // `max_phrase_length_ = 5`（table_translator.h）。
                session.encode_commit_history = config
                    .get_bool("translator/encode_commit_history")
                    .unwrap_or(true);
                session.max_encode_phrase_length = config
                    .get_int("translator/max_phrase_length")
                    .unwrap_or(5)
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
                let reverse_namespaces: Vec<(String, String)> = session
                    .engine
                    .schema()
                    .config()
                    .get_list("engine/translators")
                    .map(|list| {
                        list.iter()
                            .filter_map(|item| {
                                let name = item.as_value()?.as_str()?;
                                if name == "reverse_lookup_translator" {
                                    Some((name.to_string(), "reverse_lookup".to_string()))
                                } else {
                                    name.strip_prefix("reverse_lookup_translator@")
                                        .map(|namespace| {
                                            (name.to_string(), namespace.to_string())
                                        })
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
                session.reverse_lookup_filter = None;
                if let Some(dir) = data_dir.as_ref() {
                    for (prescription, namespace) in &reverse_namespaces {
                        // 先探测能否装配（词典/反查库缺失时不注册，避免空翻译器
                        // 顶掉本该由其它翻译器提供的候选）。
                        let probe = gears::reverse_lookup::ReverseLookup::from_config_with_namespace(
                            session.engine.schema().config(),
                            dir,
                            namespace,
                        );
                        if probe.is_none() {
                            continue;
                        }
                        // W1.7：反查翻译器挂进引擎组件链（它本身就是
                        // Translator），逐段翻译时按段 tag 门控产出候选，
                        // 不再由 Session 手工插入。
                        let prescription = prescription.clone();
                        let namespace = namespace.clone();
                        let config = session.engine.schema().config().clone();
                        let dir = dir.clone();
                        session.engine.register_translator(
                            prescription,
                            std::sync::Arc::new(move || {
                                let lookup =
                                    gears::reverse_lookup::ReverseLookup::from_config_with_namespace(
                                        &config, &dir, &namespace,
                                    );
                                match lookup {
                                    Some(lookup) => Box::new(
                                        gears::reverse_lookup::ReverseLookupTranslator::new(
                                            lookup,
                                        ),
                                    ) as Box<dyn engine::translator::Translator>,
                                    None => Box::new(engine::translator::EmptyTranslator),
                                }
                            }),
                        );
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
                let size = session
                    .engine
                    .schema()
                    .config()
                    .get_int("menu/page_size")
                    .filter(|size| *size > 0)
                    .unwrap_or(5) as usize;
                session.set_page_size(size);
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
            session.disconnect_lua_notifiers();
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
                            lua.configure_search_paths(dir, &shared_data_dir);
                            lua.set_sync_dir(&sync_dir);
                            std::sync::Arc::new(std::sync::Mutex::new(lua))
                        })
                        .clone()
                };
                let lua_config = session.engine.schema().config().clone();
                let lua_dictionary = lua_config.get_string("translator/dictionary");
                let configure_runtime = |lua: &std::sync::Arc<
                    std::sync::Mutex<plugin_lua::LuaRuntime>,
                >| {
                    if let Ok(lua) = lua.lock() {
                        // 组件 init 期间对 ctx 属性/选项的写入要在切换完成后
                        // 回写到真实 Context（user_predict 依赖 session 属性）。
                        lua.mark_attached();
                        lua.set_sync_dir(&sync_dir);
                        lua.set_rime_api_identity(
                            &identity.distribution_name,
                            &identity.distribution_code_name,
                            &identity.distribution_version,
                            &identity.user_id,
                        );
                        lua.set_schema_config(&lua_config);
                        if let Some(dictionary) = &lua_dictionary
                            && let Some(dir) = &data_dir
                        {
                            let table = artifact_path(dir, &format!("{dictionary}.table.bin"));
                            let prism = artifact_path(dir, &format!("{dictionary}.prism.bin"));
                            if let Ok(dict) = dict::dictionary::open_shared(&table, &prism) {
                                let user_name = match dictionary.find('.') {
                                    Some(dot) if dot != 0 => dictionary[..dot].to_string(),
                                    _ => dictionary.clone(),
                                };
                                lua.set_dictionary_named(
                                    dict,
                                    dictionary.clone(),
                                    correction_user.clone(),
                                    user_name,
                                );
                                lua.set_data_dir(dir.clone());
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
                // 引擎级脚本/码表翻译器：`TranslateSegments` 逐段建菜单需要它
                // （Session 侧 `self.translators` 是影子管线，引擎看不到）。
                // 注册名跟随 schema 列表里出现的每个规范名：列表可能混排
                // t9_date_translator 等条目，只注册首个名字会漏掉 script_translator。
                let translator_names: Vec<(String, bool)> = session
                    .engine
                    .schema()
                    .config()
                    .get_list("engine/translators")
                    .map(|list| {
                        list.iter()
                            .filter_map(|item| {
                                let name = item
                                    .as_value()
                                    .and_then(|value| value.as_str())?;
                                match name {
                                    "script_translator" => Some((name.to_string(), false)),
                                    "table_translator" => Some((name.to_string(), true)),
                                    _ => None,
                                }
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                if !translator_names.is_empty()
                    && let (Some(dir), Some(dict_name)) =
                        (data_dir.as_deref(), user_dict_name.as_deref())
                {
                    let table = artifact_path(dir, &format!("{dict_name}.table.bin"));
                    // prism 优先取 `translator/prism`。
                    let prism_name = session
                        .engine
                        .schema()
                        .config()
                        .get_string("translator/prism")
                        .unwrap_or_else(|| dict_name.to_string());
                    let prism = artifact_path(dir, &format!("{prism_name}.prism.bin"));
                    let packs: Vec<std::path::PathBuf> = session
                        .pack_names()
                        .iter()
                        .map(|pack| artifact_path(dir, &format!("{pack}.table.bin")))
                        .filter(|path| path.is_file())
                        .collect();
                    let translator_config = session.engine.schema().config().clone();
                    let resources = std::sync::Arc::clone(&session.resources);
                    for (name, table_mode) in translator_names {
                        let table = table.clone();
                        let prism = prism.clone();
                        let packs = packs.clone();
                        let translator_config = translator_config.clone();
                        let resources = std::sync::Arc::clone(&resources);
                        session.engine.register_translator(
                            name,
                            std::sync::Arc::new(move || {
                                let opened = if table_mode {
                                    dict::translator::ScriptTranslator::open_table_with_packs(
                                        &table, &prism, &packs,
                                    )
                                } else {
                                    dict::translator::ScriptTranslator::open_with_packs(
                                        &table, &prism, &packs,
                                    )
                                };
                                let mut translator = match opened {
                                    Ok(translator) => translator,
                                    Err(_) => {
                                        return Box::new(engine::translator::EmptyTranslator)
                                            as Box<dyn engine::translator::Translator>;
                                    }
                                };
                                translator.configure(&translator_config);
                                translator.set_resources(std::sync::Arc::clone(&resources));
                                Box::new(translator) as Box<dyn engine::translator::Translator>
                            }),
                        );
                    }
                }
                // W2.1：按 `Ticket` 模型注册 namespace-aware 翻译器工厂。
                // 上面的完整名工厂服务无 `@` 的 prescription（零回退）；这里按
                // `klass` 注册一次，服务 `script_translator@ns` / `table_translator@ns`
                // 实例，工厂从 `{ns}/dictionary`、`{ns}/prism`、`{ns}/packs`
                // 独立读取配置，实现同一 klass 多实例各自装配。
                let ticket_prescriptions: Vec<String> = session
                    .engine
                    .schema()
                    .config()
                    .get_list("engine/translators")
                    .map(|list| {
                        list.iter()
                            .filter_map(|item| {
                                item.as_value().and_then(|value| value.as_str()).map(str::to_string)
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                let mut ticket_klasses: Vec<(String, bool)> = Vec::new();
                for name in &ticket_prescriptions {
                    let (klass, name_space) =
                        engine::ticket::prescription_parts(name, "translator");
                    if name_space != "translator"
                        && (klass == "script_translator" || klass == "table_translator")
                        && !ticket_klasses.iter().any(|(k, _)| k == klass)
                    {
                        ticket_klasses.push((klass.to_string(), klass == "table_translator"));
                    }
                }
                if let Some(dir) = data_dir.as_deref() {
                    for (klass, table_mode) in ticket_klasses {
                        let namespace_config = session.engine.schema().config().clone();
                        let dir = dir.to_path_buf();
                        let resources = std::sync::Arc::clone(&session.resources);
                        session.engine.register_translator_ticket(
                            klass,
                            std::sync::Arc::new(move |name_space: &str| {
                                let dict_name = namespace_config
                                    .get_string(&format!("{name_space}/dictionary"))
                                    .or_else(|| namespace_config.get_string("translator/dictionary"));
                                let prism_name = namespace_config
                                    .get_string(&format!("{name_space}/prism"))
                                    .or_else(|| dict_name.clone());
                                let packs: Vec<std::path::PathBuf> = namespace_config
                                    .get_list(&format!("{name_space}/packs"))
                                    .map(|list| {
                                        list.iter()
                                            .filter_map(|item| {
                                                item.as_value().and_then(|value| value.as_str())
                                            })
                                            .map(|pack| {
                                                artifact_path(&dir, &format!("{pack}.table.bin"))
                                            })
                                            .filter(|path| path.is_file())
                                            .collect()
                                    })
                                    .unwrap_or_default();
                                let opened = match (dict_name, prism_name) {
                                    (Some(dict), Some(prism)) => {
                                        let table = artifact_path(&dir, &format!("{dict}.table.bin"));
                                        let prism =
                                            artifact_path(&dir, &format!("{prism}.prism.bin"));
                                        if table_mode {
                                            dict::translator::ScriptTranslator::open_table_with_packs(
                                                &table, &prism, &packs,
                                            )
                                        } else {
                                            dict::translator::ScriptTranslator::open_with_packs(
                                                &table, &prism, &packs,
                                            )
                                        }
                                    }
                                    _ => Err(std::io::Error::new(
                                        std::io::ErrorKind::NotFound,
                                        "translator dictionary",
                                    )),
                                };
                                let mut translator = match opened {
                                    Ok(translator) => translator,
                                    Err(_) => {
                                        return Box::new(engine::translator::EmptyTranslator)
                                            as Box<dyn engine::translator::Translator>;
                                    }
                                };
                                translator.configure_with_namespace(&namespace_config, name_space);
                                translator.set_resources(std::sync::Arc::clone(&resources));
                                Box::new(translator) as Box<dyn engine::translator::Translator>
                            }),
                        );
                    }
                }
                // W1.7：方案列表/开关/日期快捷码翻译器挂进引擎组件链（按
                // `engine/translators` 声明装配），不再由 Session 手工拼装。
                if session.schema_list_translator {
                    let schema_list = session.schema_list.clone();
                    let current = std::sync::Arc::clone(&session.schema_list_current);
                    session.engine.register_translator(
                        "schema_list_translator",
                        std::sync::Arc::new(move || {
                            Box::new(
                                super::super::session::translators::SchemaListTranslator::new(
                                    schema_list.clone(),
                                    std::sync::Arc::clone(&current),
                                ),
                            ) as Box<dyn engine::translator::Translator>
                        }),
                    );
                }
                if session.switch_translator {
                    let schema_config = session.engine.schema().config().clone();
                    session.engine.register_translator(
                        "switch_translator",
                        std::sync::Arc::new(move || {
                            Box::new(super::super::session::translators::SwitchTranslator::new(
                                schema_config.clone(),
                            )) as Box<dyn engine::translator::Translator>
                        }),
                    );
                }
                if let Some(config) = session.t9_date.clone() {
                    session.engine.register_translator(
                        "t9_date_translator",
                        std::sync::Arc::new(move || {
                            Box::new(super::super::session::translators::T9DateTranslator::new(
                                config.clone(),
                            )) as Box<dyn engine::translator::Translator>
                        }),
                    );
                }
                // W1.7：echo/history 翻译器挂进引擎组件链（按
                // `engine/translators` 声明装配），不再由 Session 手工拼装。
                let translator_declarations: Vec<String> = session
                    .engine
                    .schema()
                    .config()
                    .get_list("engine/translators")
                    .map(|list| {
                        list.iter()
                            .filter_map(|item| {
                                item.as_value()
                                    .and_then(|value| value.as_str())
                                    .map(str::to_string)
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                for name in &translator_declarations {
                    if engine::ticket::prescription_parts(name, "translator").0 == "echo_translator"
                    {
                        session.engine.register_translator(
                            name.clone(),
                            std::sync::Arc::new(|| {
                                Box::new(super::super::session::translators::EchoAdapter)
                                    as Box<dyn engine::translator::Translator>
                            }),
                        );
                    }
                }
                for name in &translator_declarations {
                    if engine::ticket::prescription_parts(name, "translator").0
                        != "history_translator"
                    {
                        continue;
                    }
                    // 裸名 → namespace `history`；`history_translator@ns` → `{ns}/*`。
                    let prefix = name.rsplit_once('@').map_or("history", |(_, ns)| ns);
                    let schema_config = session.engine.schema().config().clone();
                    let history_config = HistoryTranslatorConfig {
                        input: schema_config
                            .get_string(&format!("{prefix}/input"))
                            .unwrap_or_default(),
                        size: schema_config
                            .get_int(&format!("{prefix}/size"))
                            .unwrap_or(1)
                            .max(1) as usize,
                        quality: schema_config
                            .get_double(&format!("{prefix}/initial_quality"))
                            .unwrap_or(1000.0),
                        tag: schema_config
                            .get_string(&format!("{prefix}/tag"))
                            .unwrap_or_else(|| "abc".to_string()),
                    };
                    session.engine.register_translator(
                        name.clone(),
                        std::sync::Arc::new(move || {
                            Box::new(super::super::session::translators::HistoryAdapter::new(
                                history_config.clone(),
                            )) as Box<dyn engine::translator::Translator>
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
                    let env_key = format!("segmentor:{name}");
                    if let Ok(runtime) = runtime.lock() {
                        runtime.init_component_keyed(&module, &env_key);
                    }
                    let factory_runtime = runtime.clone();
                    let factory_module = module.clone();
                    let factory_key = env_key.clone();
                    session.engine.register_segmentor(
                        name,
                        std::sync::Arc::new(move || {
                            Box::new(plugin_lua::LuaSegmentor::bound(
                                factory_runtime.clone(),
                                factory_module.clone(),
                                factory_key.clone(),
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
                        let env_key = format!("processor:{name}");
                        if let Ok(runtime) = runtime.lock() {
                            runtime.init_component_keyed(&module, &env_key);
                        }
                        let factory_runtime = runtime.clone();
                        let factory_module = module.clone();
                        let factory_key = env_key.clone();
                        session.engine.register_processor(
                            name,
                            std::sync::Arc::new(move || {
                                Box::new(LuaPipelineProcessor {
                                    processor: plugin_lua::LuaProcessor::bound(
                                        factory_runtime.clone(),
                                        factory_module.clone(),
                                        factory_key.clone(),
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
                // 引擎级 uniquifier：段菜单链上懒去重。
                if session.uniquifier {
                    session.engine.register_filter(
                        "uniquifier",
                        std::sync::Arc::new(|| {
                            Box::new(engine::filter::UniquifierFilter)
                                as Box<dyn engine::filter::Filter>
                        }),
                    );
                }
                // 引擎级 t9_filter：段菜单路径也要带 't9 类型后缀与
                // preedit 转换。
                if filter_names.iter().any(|name| name == "t9_filter") {
                    let schema_config = session.engine.schema().config();
                    let display_original = schema_config
                        .get_bool("t9/isDisplayOriginalPreedit")
                        .unwrap_or(false);
                    // 拼音九键（engine/translators 含 script_translator）
                    // 默认开启首音节单字提权，插入点第 5 个候选。
                    let has_script_translator = schema_config
                        .get_list("engine/translators")
                        .is_some_and(|translators| {
                            translators.iter().any(|item| {
                                item.as_value()
                                    .and_then(|value| value.as_str())
                                    .is_some_and(|name| name == "script_translator")
                            })
                        });
                    let promote_after = schema_config
                        .get_int("t9/single_char_promote_after")
                        .map(|value| value.max(0) as usize)
                        .unwrap_or(if has_script_translator { 5 } else { 0 });
                    // `single_char_promote_max` 未配置时默认提权约一页
                    // （menu/page_size，回退 10）；0 = 不限。
                    let promote_max = schema_config
                        .get_int("t9/single_char_promote_max")
                        .map(|value| value.max(0) as usize)
                        .unwrap_or_else(|| {
                            let page_size = schema_config.get_int("menu/page_size").unwrap_or(5);
                            if page_size > 0 {
                                page_size as usize
                            } else {
                                10
                            }
                        });
                    session.engine.register_filter(
                        "t9_filter",
                        std::sync::Arc::new(move || {
                            Box::new(plugin_t9::filter_component::T9EngineFilter::new(
                                display_original,
                                promote_after,
                                promote_max,
                            )) as Box<dyn engine::filter::Filter>
                        }),
                    );
                }
                for name in filter_names {
                    // charset 家族引擎组件：默认命名空间（空或 `filter`）过滤
                    // 扩展 CJK；`@实例名` 的其它命名空间透传（tags 仍按
                    // `{ns}/tags` 门控）。
                    if name == "charset_filter"
                        || name == "cjk_minifier"
                        || name.starts_with("charset_filter@")
                        || name.starts_with("cjk_minifier@")
                    {
                        let namespace = name
                            .split_once('@')
                            .map(|(_, namespace)| namespace.to_string())
                            .unwrap_or_else(|| "filter".to_string());
                        let tags = session
                            .engine
                            .schema()
                            .config()
                            .get_list(&format!("{namespace}/tags"))
                            .map(|list| {
                                list.iter()
                                    .filter_map(|item| {
                                        item.as_value()
                                            .map(|value| value.to_string_value())
                                    })
                                    .collect::<Vec<_>>()
                            })
                            .unwrap_or_default();
                        let filter_name = name.clone();
                        session.engine.register_filter(
                            filter_name,
                            std::sync::Arc::new(move || {
                                Box::new(engine::charset_filter::CharsetEngineFilter::new(
                                    namespace.to_string(),
                                    tags.clone(),
                                )) as Box<dyn engine::filter::Filter>
                            }),
                        );
                        continue;
                    }
                    // `single_char_filter` 引擎组件：表类单字候选提到最前。
                    if name == "single_char_filter" {
                        session.engine.register_filter(
                            "single_char_filter",
                            std::sync::Arc::new(|| {
                                Box::new(engine::filter::SingleCharFilter)
                                    as Box<dyn engine::filter::Filter>
                            }),
                        );
                        continue;
                    }
                    // `reverse_lookup_filter` 引擎组件：逐候选按需补反查注释；
                    // 裸名走 `reverse_lookup` 配置命名空间，`@实例名` 走该
                    // 命名空间（Session 影子字段保留给影子路径）。
                    if name == "reverse_lookup_filter" || name.starts_with("reverse_lookup_filter@")
                    {
                        let namespace = name
                            .split_once('@')
                            .map(|(_, namespace)| namespace.to_string())
                            .unwrap_or_else(|| "reverse_lookup".to_string());
                        let filter_name = name.clone();
                        let config = session.engine.schema().config().clone();
                        let dir = dir.clone();
                        session.engine.register_filter(
                            filter_name,
                            std::sync::Arc::new(move || {
                                let filter = gears::reverse_lookup::ReverseLookupFilter::from_config(
                                    &config,
                                    &dir,
                                    &namespace,
                                )
                                .map(std::sync::Arc::new);
                                Box::new(
                                    gears::reverse_lookup::ReverseLookupEngineFilter::new(filter),
                                ) as Box<dyn engine::filter::Filter>
                            }),
                        );
                        continue;
                    }
                    if name == "simplifier" || name.starts_with("simplifier@") {
                        // 裸名按参考 `Simplifier` 的 `filter`→`simplifier`
                        // 命名空间映射；`@ns` 读 `ns/*`。
                        let namespace = name
                            .split_once('@')
                            .map(|(_, ns)| ns.to_string())
                            .unwrap_or_else(|| "simplifier".to_string());
                        let config = session.engine.schema().config().clone();
                        let opencc_config = config
                            .get_string(&format!("{namespace}/opencc_config"))
                            .filter(|value| !value.is_empty())
                            .unwrap_or_else(|| "t2s.json".to_string());
                        let tags = config
                            .get_list(&format!("{namespace}/tags"))
                            .map(|list| {
                                list.iter()
                                    .filter_map(|item| {
                                        item.as_value().map(|value| value.to_string_value())
                                    })
                                    .collect::<Vec<_>>()
                            })
                            .unwrap_or_default();
                        if let Some(path) = gears::opencc::Opencc::resolve_config_path(
                            &opencc_config,
                            dir,
                            &shared_data_dir,
                        ) {
                            let filter_name = name.clone();
                            let filter_config = config;
                            let filter_namespace = namespace.clone();
                            session.engine.register_filter(
                                filter_name,
                                std::sync::Arc::new(move || {
                                    match gears::opencc::Opencc::from_file(&path) {
                                        Some(converter) => {
                                            let simplifier_config =
                                                gears::simplifier::SimplifierConfig::from_schema(
                                                    &filter_config,
                                                    &filter_namespace,
                                                );
                                            Box::new(
                                                gears::simplifier::SimplifierEngineFilter::new(
                                                    gears::simplifier::Simplifier::new(converter)
                                                        .with_config(simplifier_config),
                                                    tags.clone(),
                                                ),
                                            )
                                                as Box<dyn engine::filter::Filter>
                                        }
                                        None => Box::new(engine::filter::NoopFilter)
                                            as Box<dyn engine::filter::Filter>,
                                    }
                                }),
                            );
                            // 影子路径（无 engine/translators 的方案）仍从
                            // Session 侧转换链补装。
                            session.attach_simplifier(
                                &namespace,
                                dir,
                                &shared_data_dir,
                                &opencc_config,
                            );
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
                    let module = module.to_string();
                    let env_key = format!("filter:{name}");
                    if let Ok(runtime) = runtime.lock() {
                        runtime.init_component_keyed(&module, &env_key);
                    }
                    let has_engine_translators = session
                        .engine
                        .schema()
                        .config()
                        .get_list("engine/translators")
                        .is_some_and(|list| !list.is_empty());
                    if !has_engine_translators {
                        // 无 engine/translators 的简化方案才走 Session 影子过滤链；
                        // 否则只保留引擎组件实例，避免同一模块 init 两次。
                        session.lua_filters.push(
                            plugin_lua::LuaFilter::bound(
                                runtime.clone(),
                                module.clone(),
                                env_key.clone(),
                            )
                            .with_tags(tags.clone()),
                        );
                    }
                    // 引擎级 lua_filter：段菜单链懒包装（tags/tags_match
                    // 门控走 `applies_to_segment`）。
                    let filter_name = name.clone();
                    session.engine.register_filter(
                        filter_name,
                        std::sync::Arc::new(move || {
                            Box::new(
                                plugin_lua::LuaFilter::bound(
                                    runtime.clone(),
                                    module.clone(),
                                    env_key.clone(),
                                )
                                .with_tags(tags.clone()),
                            ) as Box<dyn engine::filter::Filter>
                        }),
                    );
                }
                if let Some(translators) = session
                    .engine
                    .schema()
                    .config()
                    .get_list("engine/translators")
                {
                    let lua_modules: Vec<(String, String)> = translators
                        .iter()
                        .filter_map(|item| {
                            let name = item.as_value()?.as_str()?;
                            let module = name.strip_prefix("lua_translator@")?;
                            Some((name.to_string(), module.to_string()))
                        })
                        .collect();
                    for (name, module) in lua_modules {
                        let runtime = ensure_runtime();
                        configure_runtime(&runtime);
                        let env_key = format!("translator:{name}");
                        if let Ok(runtime) = runtime.lock() {
                            runtime.init_component_keyed(&module, &env_key);
                        }
                        let factory_key = env_key.clone();
                        // W1.7：`lua_translator@*module` 挂进引擎组件链（按
                        // prescription 全名注册），不再由 Session 手工翻译。
                        session.engine.register_translator(
                            name.to_string(),
                            std::sync::Arc::new(move || {
                                Box::new(plugin_lua::LuaTranslator::bound(
                                    runtime.clone(),
                                    module.clone(),
                                    factory_key.clone(),
                                )) as Box<dyn engine::translator::Translator>
                            }),
                        );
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
                    item.as_value().and_then(|value| value.as_str()).is_some_and(|name| {
                        matches!(
                            engine::ticket::prescription_parts(name, "translator").0,
                            "correction_translator" | "correction"
                        )
                    })
                })
            {
                // 声明的全部纠错处方名（含 `@ns` 实例）都注册同一本体。
                let correction_names: Vec<String> = translators
                    .iter()
                    .filter_map(|item| {
                        item.as_value()
                            .and_then(|value| value.as_str())
                            .filter(|name| {
                                matches!(
                                    engine::ticket::prescription_parts(name, "translator").0,
                                    "correction_translator" | "correction"
                                )
                            })
                            .map(str::to_string)
                    })
                    .collect();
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
                    // W1.7：纠错挂进引擎组件链；本体经 `Arc<Mutex<..>>` 由
                    // Session 共享（宿主侧供 taps 与通道参数）。
                    let correction =
                        std::sync::Arc::new(std::sync::Mutex::new(translator));
                    for correction_name in correction_names {
                        let shared = std::sync::Arc::clone(&correction);
                        session.engine.register_translator(
                            correction_name,
                            std::sync::Arc::new(move || {
                                Box::new(super::super::session::translators::CorrectionAdapter::new(
                                    std::sync::Arc::clone(&shared),
                                )) as Box<dyn engine::translator::Translator>
                            }),
                        );
                    }
                    session.correction = Some(correction);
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
            // 参考实现加载了 octagram 模块后每个方案的 Poet 都持有 Grammar
            // 实例（无语言配置或模型打开失败时 db 为空，Query 返回默认惩罚）。
            {
                let config = session.engine.schema().config();
                let db = config
                    .get_string("grammar/language")
                    .and_then(|language| {
                        let name = format!("{language}.gram");
                        let user_path = data_dir.as_ref().map(|dir| dir.join(&name));
                        user_path
                            .filter(|path| path.is_file())
                            .or_else(|| {
                                let path = shared_data_dir.join(&name);
                                path.is_file().then_some(path)
                            })
                    })
                    .and_then(|path| GramDb::open_shared(path).ok());
                let grammar = std::sync::Arc::new(Octagram::from_config(config, db));
                session.resources.set_grammar(grammar.clone());
                session.grammar = Some(grammar);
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
            session.attach_lua_notifiers();
            if let Some(dir) = &data_dir {
                session.bind_switcher_data_dir(dir);
            }
            // C++ `Engine::ApplySchema` 末尾 `Switcher::SetActiveSchema`：
            // 记录上次方案与访问时间并落盘 `user.yaml`。
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|duration| duration.as_secs() as i64)
                .unwrap_or(0);
            session
                .user_config
                .set_string("var/previously_selected_schema", schema_id);
            session
                .user_config
                .set_int(&format!("var/schema_access_time/{schema_id}"), now);
            session.user_config.save();
            session.drain_lua_writes();
            true
        })
    }

    /// `Engine::InitializeOptions`：按 schema `switches[].reset` 初始化选项。
    pub(crate) fn apply_schema_switches(session: &mut Session) {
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
            } else if let Some(options) = map.get("options").and_then(config::ConfigItem::as_list) {
                for (index, option) in options.iter().enumerate() {
                    let Some(name) = option.as_value().map(|value| value.to_string_value()) else {
                        continue;
                    };
                    let enabled = index as i32 == reset;
                    session.engine.context_mut().set_option(&name, enabled);
                }
            }
        }
    }
}
