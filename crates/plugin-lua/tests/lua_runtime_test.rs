use engine::candidate::Candidate as _;
use engine::filter::Filter;
use plugin_lua::{LuaCandidate, LuaRuntime};

fn lua_memory_fixture(tag: &str) -> LuaRuntime {
    let dir = std::env::temp_dir().join(format!("xime-lua-mem-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let dict_yaml = dir.join("test.dict.yaml");
    std::fs::write(
        &dict_yaml,
        "---\nname: test\nversion: \"1\"\nsort: original\n...\n\
         你\tni\t10\n尼\tnini\t5\n你\tnini\t8\n你好\tni hao\t9\n",
    )
    .unwrap();
    let table = dir.join("test.table.bin");
    let prism = dir.join("test.prism.bin");
    dict::dictionary::DictCompiler::compile(&[&dict_yaml], &table, &prism).unwrap();
    let dictionary = dict::dictionary::Dictionary::open(&table, &prism).unwrap();
    let syllabary = (0..dictionary.table().num_syllables())
        .map(|id| dictionary.table().get_syllable_by_id(id as i32))
        .collect();
    let mut user = dict::user_dictionary::UserDictionary::new();
    user.set_syllabary(syllabary);
    user.load();
    let lua = LuaRuntime::new();
    let config = config::Config::from_yaml_str(
        "schema:\n  schema_id: xime\ntranslator:\n  dictionary: test\n",
    )
    .unwrap();
    lua.set_schema_config(&config);
    lua.set_dictionary_named(std::sync::Arc::new(dictionary), "test", Some(user), "test");
    let _ = std::fs::remove_dir_all(&dir);
    lua
}

#[test]
fn runs_lua_54_stdlib() {
    let lua = LuaRuntime::new();
    let text = lua
        .eval_text(
            r#"
            local t = { "a", "b" }
            return table.concat(t, ",") .. ":" .. string.gsub("a-b", "-", "_")
            "#,
        )
        .unwrap();
    assert_eq!(text, "a,b:a_b");
}

#[test]
fn supports_require_and_coroutines() {
    let dir = std::env::temp_dir().join(format!("xime-lua-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("greet.lua"),
        "return { name = 'xime', hello = function() return 'hi' end }",
    )
    .unwrap();
    // Lua 字符串里的 Windows 反斜杠路径会被当作转义符，统一成正斜杠。
    let dir_text = dir.display().to_string().replace('\\', "/");
    let script = format!(
        "package.path = '{}' .. '/?.lua;' .. package.path\n\
         local greet = require('greet')\n\
         local co = coroutine.create(function(a) coroutine.yield(a + 1); return a + 2 end)\n\
         local _, value = coroutine.resume(co, 41)\n\
         return greet.hello() .. ':' .. greet.name .. ':' .. tostring(value)",
        dir_text
    );
    let lua = LuaRuntime::new();
    assert_eq!(lua.eval_text(&script).unwrap(), "hi:xime:42");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn runs_lua_filter_with_yield() {
    let dir = std::env::temp_dir().join(format!("xime-lua-filter-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("test_filter.lua"),
        r#"
local M = {}
function M.func(input, env)
  for cand in input:iter() do
    cand.text = cand.text .. "!"
    cand.comment = (cand.comment or "") .. "+"
    yield(cand)
  end
end
return M
"#,
    )
    .unwrap();
    let lua = LuaRuntime::new();
    lua.add_package_path(&dir.to_string_lossy());
    let input = vec![LuaCandidate::new("你")];
    let output = lua.run_filter("test_filter", &input, "ni").unwrap();
    assert_eq!(output.len(), 1);
    assert_eq!(output[0].text, "你!");
    assert_eq!(output[0].comment, "+");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn lua_filter_component_rewrites_translation() {
    use engine::candidate::SimpleCandidate;
    use engine::translation::FifoTranslation;
    use std::sync::{Arc, Mutex};

    let dir = std::env::temp_dir().join(format!("xime-lua-component-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("rewrite.lua"),
        r#"
local M = {}
function M.func(input, env)
  for cand in input:iter() do
    cand.text = cand.text .. "?"
    yield(cand)
  end
end
return M
"#,
    )
    .unwrap();
    let runtime = LuaRuntime::new();
    runtime.add_package_path(&dir.to_string_lossy());
    let mut filter = plugin_lua::LuaFilter::new(Arc::new(Mutex::new(runtime)), "rewrite");
    let mut source = FifoTranslation::new();
    source.append(Arc::new(SimpleCandidate::new("Simple", 0, 2, "你好")));
    let mut filtered = filter.apply(Box::new(source), &mut Vec::new());
    let candidate = filtered.peek().expect("candidate");
    assert_eq!(candidate.text(), "你好?");
    assert!(filtered.next());
    assert!(filtered.peek().is_none());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn lua_processor_module_returns_status() {
    let dir = std::env::temp_dir().join(format!("xime-lua-proc-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("guard.lua"),
        "local M={} function M.func(key,env) if key.keycode==120 then return 0 end return 2 end return M",
    )
    .unwrap();
    let lua = LuaRuntime::new();
    lua.add_package_path(&dir.to_string_lossy());
    assert_eq!(lua.run_processor("guard", 120, 0, "").0, 0);
    assert_eq!(lua.run_processor("guard", 110, 0, "").0, 2);
    std::fs::write(
        dir.join("mutate.lua"),
        "local M={} function M.func(key,env) env.engine.context.input='ab' return 1 end return M",
    )
    .unwrap();
    let (status, input) = lua.run_processor("mutate", 120, 0, "a");
    assert_eq!(status, 1);
    assert_eq!(input.as_deref(), Some("ab"));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
#[ignore]
fn wanxiang_super_filter_smoke() {
    let root = std::env::var("WANXIANG_LUA").expect("WANXIANG_LUA");
    let root = std::path::PathBuf::from(root);
    let lua = LuaRuntime::new();
    lua.configure_search_paths(&root, &root);
    lua.init_component("wanxiang/super_filter");
    let input = vec![LuaCandidate::new("你")];
    match lua.run_filter("wanxiang/super_filter", &input, "ni") {
        Ok(output) => println!("filter output={output:?}"),
        Err(error) => panic!("lua filter error: {}", lua.error_text(&error)),
    }
    lua.init_component("wanxiang/super_lookup");
    match lua.run_translator("wanxiang/super_lookup", "ni") {
        Some(output) => println!("translator output={output:?}"),
        None => println!("translator output=none"),
    }
}

#[test]
fn lua_projection_applies_algebra() {
    let lua = LuaRuntime::new();
    let text = lua
        .eval_text(
            r#"
            local p = Projection()
            assert(p:load({ "xlit/abc/ABC/" }))
            return p:apply("abc")
            "#,
        )
        .unwrap();
    assert_eq!(text, "ABC");
}

#[test]
fn memory_memorize_callback_runs_on_commit() {
    let lua = LuaRuntime::new();
    lua.eval(
        r#"
        local mem = Memory(nil, nil)
        mem:memorize(function(entry)
          __xime_last_memorized = entry:get()[1].text
          __xime_commit_entry_has_text = entry.text == nil
        end)
        "#,
    )
    .unwrap();
    lua.run_memorize("你好");
    assert_eq!(
        lua.eval_text("return __xime_last_memorized").unwrap(),
        "你好"
    );
    assert_eq!(
        lua.eval_text("return tostring(__xime_commit_entry_has_text)")
            .unwrap(),
        "true"
    );
}

#[test]
fn reverse_lookup_returns_empty_without_database() {
    let lua = LuaRuntime::new();
    let value = lua
        .eval_text(
            r#"
            local db = ReverseLookup("missing")
            assert(db == nil)
            local direct = ReverseDb("missing.reverse.bin")
            return direct:lookup("你")
            "#,
        )
        .unwrap();
    assert_eq!(value, "");
}

#[test]
fn memory_exposes_user_dictionary_facade() {
    let lua = lua_memory_fixture("user-facade");
    let value = lua
        .eval_text(
            r#"
            local mem = Memory(nil, { config = __xime_config })
            local ud = mem.user_dict
            return tostring(ud.loaded) .. ":" .. ud.name
            "#,
        )
        .unwrap();
    assert_eq!(value, "true:test");
}

#[test]
fn spans_accumulate_vertices() {
    let lua = LuaRuntime::new();
    let value = lua
        .eval_text(
            r#"
            local spans = Spans()
            spans:add_span(0, 2)
            spans:add_span(2, 4)
            return spans.count .. "|" .. table.concat(spans.vertices, ",")
            "#,
        )
        .unwrap();
    assert_eq!(value, "2|0,2,4");
}

#[test]
fn component_translator_without_dictionary_returns_nil() {
    let lua = LuaRuntime::new();
    let value = match lua.eval_text(
        r#"
        local tr = Component.Translator(nil, "test", "script_translator")
        return tostring(tr:query("ni", { start = 0, _end = 2 }))
        "#,
    ) {
        Ok(value) => value,
        Err(error) => panic!("lua error: {}", lua.error_text(&error)),
    };
    assert_eq!(value, "nil");
}

#[test]
fn key_event_parses_modifiers_and_named_keys() {
    let lua = LuaRuntime::new();
    let value = lua
        .eval_text(
            r#"
            local ctrl_a = KeyEvent("Control+a")
            local space = KeyEvent("space")
            return tostring(ctrl_a:ctrl()) .. ":" .. ctrl_a.keycode .. ":" ..
              space.keycode .. ":" .. ctrl_a:repr()
            "#,
        )
        .unwrap();
    assert_eq!(value, "true:97:32:Control+a");
}

#[test]
fn memory_exposes_dictionary_facade() {
    let lua = lua_memory_fixture("dict-facade");
    let value = lua
        .eval_text(
            r#"
            local mem = Memory(nil, { config = __xime_config })
            local it = mem.dict:lookup_words("ni", false, 10)
            local other = Memory(nil, { config = __xime_config }, "other")
            return mem.lang_name .. ":" .. mem.dict.name .. ":" .. tostring(mem.dict.loaded)
              .. ":" .. tostring(it.size) .. ":" .. tostring(other.dict) .. ":" .. other.lang_name
            "#,
        )
        .unwrap();
    assert_eq!(value, "test:test:true:1:nil:");
}

#[test]
fn memory_respects_enable_user_dict() {
    let lua = lua_memory_fixture("user-off");
    let config = config::Config::from_yaml_str(
        "schema:\n  schema_id: xime\ntranslator:\n  dictionary: test\n  enable_user_dict: false\n",
    )
    .unwrap();
    lua.set_schema_config(&config);
    let value = lua
        .eval_text(
            r#"
            local mem = Memory(nil, { config = __xime_config })
            return tostring(mem.user_dict) .. ":" .. tostring(mem:user_lookup("x", false))
              .. ":" .. tostring(mem.dict ~= nil) .. ":" .. mem.lang_name
            "#,
        )
        .unwrap();
    assert_eq!(value, "nil:false:true:test");
}

#[test]
fn memory_dictionary_iterator_and_decode_match_cpp() {
    let lua = lua_memory_fixture("dict-iter");
    let value = lua
        .eval_text(
            r#"
            local mem = Memory(nil, { config = __xime_config })
            local it = mem.dict:lookup_words("ni", false, 10)
            local count = 0
            local text = ""
            local syllable = ""
            local partial_len = -1
            local fields = ""
            for entry in it:iter() do
              count = count + 1
              text = entry.text
              fields = entry.custom_code .. "/" .. tostring(entry.commit_count) .. "/" ..
                tostring(entry.remaining_code_length) .. "/" .. entry.comment
              syllable = table.concat(mem:decode(entry.code), ",")
              local bad = Code()
              bad:push(tonumber(entry.code:print()))
              bad:push(99999)
              partial_len = #mem:decode(bad)
            end
            local predictive = mem:dict_lookup("nini", true, 100)
            local ptexts = {}
            for entry in mem:iter_dict() do ptexts[#ptexts + 1] = entry.text end
            table.sort(ptexts)
            local iter2 = mem:dictiter_lookup("ni", false, 10)
            local ecount = 0
            for _ in iter2:iter() do ecount = ecount + 1 end
            local missing = mem:dict_lookup("missing", false, 10)
            return table.concat({
              tostring(count), text, syllable, tostring(partial_len), fields,
              tostring(it.size), tostring(it.exhausted),
              tostring(predictive), table.concat(ptexts, ","),
              tostring(iter2.size), tostring(iter2.exhausted), tostring(ecount),
              tostring(missing), tostring(#mem:decode(Code())),
            }, "|")
            "#,
        )
        .unwrap();
    assert_eq!(value, "1|你|ni|1|/0/0/|1|true|true|你,尼|1|true|1|false|0");
}

#[test]
fn memory_user_lookup_update_and_transactions() {
    let lua = lua_memory_fixture("user-ops");
    let value = lua
        .eval_text(
            r#"
            local mem = Memory(nil, { config = __xime_config })
            local updated = mem:update_userdict({ text = "新", code = "xin" }, 1, "")
            local tick1 = mem.user_dict.tick
            local wrong = mem.user_dict:update_entry(
              { text = "旧", custom_code = "jiu" }, 1, "", "other")
            local right = mem.user_dict:update_entry(
              { text = "旧", custom_code = "jiu" }, 1, "", "test")
            local found = mem:user_lookup("xin", false)
            local names = {}
            for entry in mem:iter_user() do
              names[#names + 1] = entry.text .. "/" .. entry.custom_code .. "/" ..
                tostring(entry.commit_count)
            end
            local wrong_lang = mem:update_entry(
              { text = "错", custom_code = "cuo" }, 1, "", "other")
            local right_lang = mem:update_entry(
              { text = "对", custom_code = "dui" }, 1, "", "test")
            local prefix_exact = mem:user_lookup("x", false)
            mem:update_userdict({ text = "你好", custom_code = "ni hao" }, 1, "")
            local ut = mem.user_dict:lookup_words("ni", false, 0)
            local ut_texts = {}
            for entry in ut:iter() do ut_texts[#ut_texts + 1] = entry.text end
            table.sort(ut_texts)
            mem:start_session()
            mem:update_userdict({ text = "回滚", custom_code = "hg" }, 1, "")
            local during = mem:user_lookup("hg", false)
            local discarded = mem:discard_session()
            local after = mem:user_lookup("hg", false)
            mem:start_session()
            mem:update_userdict({ text = "提交", custom_code = "tj" }, 1, "")
            local finished = mem:finish_session()
            local kept = mem:user_lookup("tj", false)
            local del = mem:update_userdict({ text = "新", custom_code = "xin" }, -1, "")
            local gone = mem:user_lookup("xin", false)
            return table.concat({
              tostring(updated), tostring(tick1), tostring(wrong), tostring(right),
              tostring(found), table.concat(names, ","), tostring(wrong_lang),
              tostring(right_lang), tostring(prefix_exact), table.concat(ut_texts, ","),
              tostring(ut.size), tostring(ut.exhausted),
              tostring(during), tostring(discarded), tostring(after),
              tostring(finished), tostring(kept), tostring(del), tostring(gone),
            }, "|")
            "#,
        )
        .unwrap();
    assert_eq!(
        value,
        "true|1|false|true|true|新/xin /1|false|true|false|你好|1|true|true|true|false|true|true|true|false"
    );
}

#[test]
fn memory_update_candidate_and_memorize_commit_entry() {
    let lua = lua_memory_fixture("candidate-memorize");
    let value = lua
        .eval_text(
            r#"
            local mem = Memory(nil, { config = __xime_config })
            local phrase = Phrase(mem, "phrase", 0, 2, { text = "词组", custom_code = "cizu" })
            local ok = mem:update_candidate(phrase, 1)
            local wrong_phrase = Phrase({ lang_name = "other" }, "phrase", 0, 2,
              { text = "错组", custom_code = "cuozu" })
            local bad = mem:update_candidate(wrong_phrase, 1)
            local simple = Candidate("simple", 0, 2, "简单", "")
            local simple_ok = mem:update_candidate(simple, 1)
            local found = mem:user_lookup("cizu", false)
            local texts = {}
            for entry in mem:iter_user() do texts[#texts + 1] = entry.text end
            local calls = 0
            __xime_calls = 0
            __xime_last_text = ""
            __xime_commit_update = nil
            __xime_commit_update_entry = nil
            mem:memorize(function(commit)
              __xime_calls = __xime_calls + 1
              __xime_last_text = "old"
            end)
            mem:memorize(function(commit)
              __xime_calls = __xime_calls + 1
              __xime_last_text = commit:get()[1].text
              __xime_commit_update = tostring(commit:update(1))
              __xime_commit_update_entry = tostring(
                commit:update_entry({ text = "词", custom_code = "ci" }, 1, ""))
            end)
            return table.concat({
              tostring(ok), tostring(bad), tostring(simple_ok), tostring(found),
              table.concat(texts, ","),
            }, "|")
            "#,
        )
        .unwrap();
    assert_eq!(value, "true|false|false|true|词组");
    lua.run_memorize("你好");
    assert_eq!(
        lua.eval_text(
            r#"
            return table.concat({
              tostring(__xime_calls), __xime_last_text, __xime_commit_update,
              __xime_commit_update_entry,
              tostring(Memory and true),
            }, "|")
            "#
        )
        .unwrap(),
        "1|你好|true|true|true"
    );
    let user = lua
        .eval_text(
            r#"
            local mem = Memory(nil, { config = __xime_config })
            return tostring(mem:user_lookup("ci", false))
            "#,
        )
        .unwrap();
    assert_eq!(user, "true");
}

#[test]
fn memory_rejects_userdict_update_without_code() {
    let lua = LuaRuntime::new();
    assert_eq!(
        lua.eval_text(
            r#"
            local mem = Memory(nil, nil)
            return tostring(mem:update_userdict({ text = "新" }, 1, ""))
            "#,
        )
        .unwrap(),
        "false"
    );
}

#[test]
fn unhandled_key_notifier_reaches_lua_callbacks() {
    let lua = LuaRuntime::new();
    lua.eval(
        r#"
        local env = __xime_make_env("ni")
        env.engine.context.unhandled_key_notifier:connect(function(ctx, key)
          __xime_test_key = key.keycode
          __xime_test_input = ctx.input
          __xime_test_count = (__xime_test_count or 0) + 1
        end)
        __xime_make_env("hao")
        "#,
    )
    .unwrap();
    lua.notify_unhandled_key(0xff08, 0);
    assert_eq!(
        lua.eval_text(
            "return tostring(__xime_test_key) .. ':' .. __xime_test_input .. ':' .. tostring(__xime_test_count)"
        )
        .unwrap(),
        "65288:hao:1"
    );
}

#[test]
fn global_component_from_rime_lua_without_star() {
    let lua = LuaRuntime::new();
    lua.eval_text(
        r#"
        global_suffix = {
          filter = function(input, env)
            for cand in input:iter() do
              cand.text = cand.text .. "~"
              yield(cand)
            end
          end,
        }
        return true
        "#,
    )
    .unwrap();
    lua.init_component("global_suffix");
    let output = lua
        .run_filter("global_suffix", &[LuaCandidate::new("好")], "hao")
        .unwrap();
    assert_eq!(output.len(), 1);
    assert_eq!(output[0].text, "好~");
}

#[test]
fn lua_filter_tags_match_controls_application() {
    use engine::candidate::SimpleCandidate;
    use engine::segmentation::Segment;
    use engine::translation::FifoTranslation;
    use plugin_lua::LuaFilter;
    use std::sync::Arc;

    let dir = std::env::temp_dir().join(format!("xime-lua-tags-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("tagged_filter.lua"),
        r#"
local M = {}
function M.tags_match(segment)
  return segment.tags["abc"] == true
end
function M.func(input, env)
  for cand in input:iter() do
    cand.text = cand.text .. "!"
    yield(cand)
  end
end
return M
"#,
    )
    .unwrap();
    let runtime = Arc::new(std::sync::Mutex::new(LuaRuntime::new()));
    runtime
        .lock()
        .unwrap()
        .add_package_path(&dir.to_string_lossy());
    let mut filter = LuaFilter::new(runtime, "tagged_filter");

    let make_translation = || {
        let mut translation = FifoTranslation::new();
        translation.append(Arc::new(SimpleCandidate::new("phrase", 0, 2, "你")));
        Box::new(translation) as Box<dyn engine::translation::Translation>
    };
    let mut segment = Segment::new(0, 2);
    segment.tags.insert("def".to_string());
    let mut untouched = filter.apply_with_segments(make_translation(), "ni", &[segment]);
    assert_eq!(untouched.peek().unwrap().text(), "你");

    let mut segment = Segment::new(0, 2);
    segment.tags.insert("abc".to_string());
    let mut changed = filter.apply_with_segments(make_translation(), "ni", &[segment]);
    assert_eq!(changed.peek().unwrap().text(), "你!");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn lua_select_and_option_notifiers_fire() {
    let lua = LuaRuntime::new();
    lua.eval_text(
        r#"
        local env = __xime_make_env("")
        __xime_notifier_count = 0
        env.engine.context.select_notifier:connect(function(ctx)
          __xime_notifier_count = __xime_notifier_count + 1
        end)
        env.engine.context.option_update_notifier:connect(function(ctx, option)
          __xime_notifier_count = __xime_notifier_count + 10
        end)
        env.engine.context.update_notifier:connect(function(ctx)
          __xime_notifier_count = __xime_notifier_count + 100
        end)
        return true
        "#,
    )
    .unwrap();
    lua.fire_select();
    lua.fire_option("ascii_mode");
    lua.fire_update();
    assert_eq!(
        lua.eval_text("return tostring(__xime_notifier_count)")
            .unwrap(),
        "111"
    );
}

#[test]
fn lua_property_and_delete_notifiers_fire() {
    let lua = LuaRuntime::new();
    lua.eval_text(
        r#"
        local env = __xime_make_env("")
        __xime_property_log = ""
        __xime_delete_count = 0
        env.engine.context.property_update_notifier:connect(function(ctx, name)
          __xime_property_log = __xime_property_log .. name .. ";"
        end)
        env.engine.context.delete_notifier:connect(function(ctx)
          __xime_delete_count = __xime_delete_count + 1
        end)
        return true
        "#,
    )
    .unwrap();
    lua.fire_property("customer");
    lua.fire_delete();
    assert_eq!(
        lua.eval_text("return tostring(__xime_property_log)")
            .unwrap(),
        "customer;"
    );
    assert_eq!(
        lua.eval_text("return tostring(__xime_delete_count)")
            .unwrap(),
        "1"
    );
}

#[test]
fn lua_update_notifier_sees_synced_context() {
    let lua = LuaRuntime::new();
    lua.eval_text(
        r#"
        local env = __xime_make_env("ni")
        __xime_seen_input = ""
        env.engine.context.update_notifier:connect(function(ctx)
          __xime_seen_input = ctx.input
        end)
        return true
        "#,
    )
    .unwrap();
    // 宿主在通知前同步输入：Lua 侧看到的应是新值而不是旧值。
    lua.update_context("nihao");
    lua.fire_update();
    assert_eq!(
        lua.eval_text("return tostring(__xime_seen_input)").unwrap(),
        "nihao"
    );
}

#[test]
fn lua_ctx_actions_are_queued_and_drained() {
    let lua = LuaRuntime::new();
    lua.eval_text(
        r#"
        local env = __xime_make_env("ni")
        env.engine.context:select(2)
        env.engine.context:delete_current_selection()
        env.engine.context:confirm_current_selection()
        env.engine.context:commit()
        return true
        "#,
    )
    .unwrap();
    let actions = lua.take_actions();
    assert_eq!(
        actions
            .iter()
            .map(|(kind, _)| kind.as_str())
            .collect::<Vec<_>>(),
        vec!["select", "delete", "confirm", "commit"]
    );
    assert_eq!(actions[0].1, "2");
    assert!(lua.take_actions().is_empty());
}

#[test]
fn lua_candidate_genuine_and_sentence_semantics() {
    let lua = LuaRuntime::new();
    lua.eval_text(
        r#"
        local original = Candidate("Simple", 0, 1, "你", "")
        local shadow = ShadowCandidate(original, "Shadow", "您", "")
        __xime_genuine_text = shadow:get_genuine().text
        __xime_shadow_genuine = shadow:get_genuine() == original
        __xime_shadow_type = shadow:get_dynamic_type()
        -- C++：to_sentence 是 dynamic_cast<Sentence>，普通 SimpleCandidate
        -- 即使 type 字符串是 "sentence" 也返回 nil。
        local sentence = Candidate("sentence", 0, 2, "你好", "")
        __xime_simple_sentence = sentence:to_sentence() == nil
        local made = __xime_make_sentence("sentence", 0, 2, { text = "你好" },
          { { text = "你" }, { text = "好" } }, { 1, 1 }, { 0, 1, 2 }, "test")
        local view = made:toCandidate()
        __xime_made_sentence = tostring(view:to_sentence() == made)
          .. ":" .. view:get_dynamic_type()
          .. ":" .. tostring(view:to_phrase() ~= nil)
        return true
        "#,
    )
    .unwrap();
    assert_eq!(lua.eval_text("return __xime_genuine_text").unwrap(), "你");
    assert_eq!(
        lua.eval_text("return tostring(__xime_shadow_genuine)")
            .unwrap(),
        "true"
    );
    assert_eq!(
        lua.eval_text("return __xime_shadow_type").unwrap(),
        "Shadow"
    );
    assert_eq!(
        lua.eval_text("return tostring(__xime_simple_sentence)")
            .unwrap(),
        "true"
    );
    assert_eq!(
        lua.eval_text("return __xime_made_sentence").unwrap(),
        "true:Sentence:true"
    );
}

#[test]
fn lua_menu_selected_candidate_and_empty() {
    let lua = LuaRuntime::new();
    lua.eval_text(
        r#"
        __xime_context_candidates = { "你", "尼" }
        __xime_context_candidate_types = { "table", "table" }
        __xime_selected_index = 1
        local env = __xime_make_env("ni")
        __xime_menu_text = env.engine.context.menu:get_selected_candidate().text
        __xime_menu_empty = env.engine.context.menu:empty()
        return true
        "#,
    )
    .unwrap();
    assert_eq!(lua.eval_text("return __xime_menu_text").unwrap(), "尼");
    assert_eq!(
        lua.eval_text("return tostring(__xime_menu_empty)").unwrap(),
        "false"
    );
}

// W3.1：os.date/os.time 走 libc 本地时区（PUC `loslib.c` 语义）。期望值由
// 测试自身经 libc 独立计算，不假设机器时区。
mod libc_expect {
    use core::ffi::{c_char, c_int, c_long};

    #[repr(C)]
    pub struct CTm {
        pub sec: c_int,
        pub min: c_int,
        pub hour: c_int,
        pub mday: c_int,
        pub mon: c_int,
        pub year: c_int,
        pub wday: c_int,
        pub yday: c_int,
        pub isdst: c_int,
        pub gmtoff: c_long,
        pub zone: *const c_char,
    }

    unsafe extern "C" {
        pub fn localtime_r(timep: *const i64, result: *mut CTm) -> *mut CTm;
        pub fn mktime(tm: *mut CTm) -> i64;
    }

    pub fn local_date(t: i64) -> String {
        let mut out: CTm = unsafe { std::mem::zeroed() };
        let r = unsafe { localtime_r(&t, &mut out) };
        assert!(!r.is_null(), "localtime_r failed");
        format!(
            "{:04}-{:02}-{:02}",
            out.year as i64 + 1900,
            out.mon + 1,
            out.mday
        )
    }

    pub fn local_mktime(year: i64, mon0: i64, mday: i64, hour: i64, min: i64, sec: i64) -> i64 {
        let mut out: CTm = unsafe { std::mem::zeroed() };
        out.year = (year - 1900) as c_int;
        out.mon = mon0 as c_int;
        out.mday = mday as c_int;
        out.hour = hour as c_int;
        out.min = min as c_int;
        out.sec = sec as c_int;
        out.isdst = -1;
        let r = unsafe { mktime(&mut out) };
        assert!(r != -1, "mktime failed");
        r
    }
}

#[test]
fn os_date_formats_local_time() {
    let lua = LuaRuntime::new();
    let expected = libc_expect::local_date(72_000);
    let local = lua.eval_text("return os.date('%Y-%m-%d', 72000)").unwrap();
    assert_eq!(local, expected);
    // `!` 前缀保持 UTC
    let utc = lua.eval_text("return os.date('!%Y-%m-%d', 72000)").unwrap();
    assert!(utc.starts_with("1970-01-0"));
}

#[test]
fn os_time_uses_libc_mktime_and_round_trips() {
    let lua = LuaRuntime::new();
    let expected = libc_expect::local_mktime(2020, 5, 15, 12, 34, 0);
    let got = lua
        .eval_text("return os.time({year=2020, month=6, day=15, hour=12, min=34})")
        .unwrap();
    assert_eq!(got.parse::<i64>().unwrap(), expected);
    // localtime ↔ mktime 往返一致
    let text = lua
        .eval_text(
            "local t = os.time({year=2020, month=6, day=15, hour=12, min=34})
             return os.date('%Y-%m-%d %H:%M', t)",
        )
        .unwrap();
    assert_eq!(text, "2020-06-15 12:34");
}

// W3.1：`rime_api` 默认值对齐 C++ `Deployer` 构造（deployer.cc：sync_dir=
// "sync"、user_id="unknown"、distribution_* 空；版本 = librime 1.18.0）。
#[test]
fn rime_api_defaults_match_cpp_deployer() {
    let lua = LuaRuntime::new();
    let text = lua
        .eval_text(
            r#"
            return rime_api.get_rime_version() .. "|" ..
                   rime_api.get_sync_dir() .. "|" ..
                   rime_api.get_user_id() .. "|" ..
                   rime_api.get_distribution_name() .. "|" ..
                   rime_api.get_distribution_code_name() .. "|" ..
                   rime_api.get_distribution_version()
            "#,
        )
        .unwrap();
    assert_eq!(text, "1.18.0|sync|unknown|||");
    // 目录未注入时为空串；注入后可见。
    assert_eq!(
        lua.eval_text("return rime_api.get_user_data_dir()")
            .unwrap(),
        ""
    );
    let dir = std::env::temp_dir().join("xime-rime-api-dir");
    let _ = std::fs::create_dir_all(&dir);
    lua.configure_search_paths(&dir, &dir);
    assert_eq!(
        lua.eval_text(
            "return rime_api.get_user_data_dir() .. '#' .. rime_api.get_shared_data_dir()"
        )
        .unwrap(),
        format!("{}#{}", dir.display(), dir.display())
    );
    lua.set_sync_dir("/tmp/xime-sync");
    assert_eq!(
        lua.eval_text("return rime_api.get_sync_dir()").unwrap(),
        "/tmp/xime-sync"
    );
}

// W3.1：get_time_ms 是单调钟（C++ steady_clock），两次调用不回退。
#[test]
fn get_time_ms_is_monotonic() {
    let lua = LuaRuntime::new();
    let first = lua
        .eval_text("return rime_api.get_time_ms()")
        .unwrap()
        .parse::<i64>()
        .unwrap();
    let second = lua
        .eval_text("return rime_api.get_time_ms()")
        .unwrap()
        .parse::<i64>()
        .unwrap();
    assert!(
        second >= first,
        "get_time_ms moved backwards: {first} > {second}"
    );
}

// W3.1：rime_api.regex_match/search/replace 对齐 C++ `RimeApiReg`
// 的 boost::regex 语义（match 整串、search 返回全部捕获组、
// replace 全局替换 + format_all 格式串）。
#[test]
fn rime_api_regex_functions_match_boost_semantics() {
    let lua = LuaRuntime::new();
    // match：整串命中
    let cases = [
        ("return rime_api.regex_match('abc', 'b')", "false"),
        ("return rime_api.regex_match('abc', 'a.c')", "true"),
        ("return rime_api.regex_match('ab', 'a|b')", "false"),
        ("return rime_api.regex_match('a', 'a|b')", "true"),
    ];
    for (script, expected) in cases {
        assert_eq!(lua.eval_text(script).unwrap(), expected, "case: {script}");
    }
    // search：返回全部捕获组（含整组），未参与组为空串；失败 nil
    let out = lua
        .eval_text(
            r#"
            local r = rime_api.regex_search('hello 123 world', '\\d+')
            if r == nil then return 'nil' end
            return table.concat(r, ',')
            "#,
        )
        .unwrap();
    assert_eq!(out, "123");
    let out = lua
        .eval_text(
            r#"
            local r = rime_api.regex_search('ab', '(a)(b)?')
            if r == nil then return 'nil' end
            return table.concat(r, ',')
            "#,
        )
        .unwrap();
    assert_eq!(out, "ab,a,b");
    let out = lua
        .eval_text(
            r#"
            local r = rime_api.regex_search('a', '(a)(b)?')
            if r == nil then return 'nil' end
            return table.concat(r, ',')
            "#,
        )
        .unwrap();
    assert_eq!(out, "a,a,");
    let out = lua
        .eval_text(r#"return tostring(rime_api.regex_search('abc', '\\d+'))"#)
        .unwrap();
    assert_eq!(out, "nil");
    // replace：全局替换；format_all 的 $&/$`/$'/$$
    let out = lua
        .eval_text(r#"return rime_api.regex_replace('a1b2', '\\d', 'x')"#)
        .unwrap();
    assert_eq!(out, "axbx");
    let out = lua
        .eval_text("return rime_api.regex_replace('aXb', 'X', '[$&]')")
        .unwrap();
    assert_eq!(out, "a[X]b");
    // $` = 匹配前缀、$' = 匹配后缀、$$ = 字面 $；匹配本身被替换，
    // 前后缀保留 → "a" + "a|b|$" + "b"。
    let out = lua
        .eval_text("return rime_api.regex_replace('aXb', 'X', \"$`|$'|$$\")")
        .unwrap();
    assert_eq!(out, "aa|b|$b");
}

// W3.1：log.info/warning/error 调用不抛错（C++ LogReg）。
#[test]
fn log_functions_accept_strings() {
    let lua = LuaRuntime::new();
    let text = lua
        .eval_text(
            r#"
            log.info('hello')
            log.warning(42)
            log.error(nil)
            return 'ok'
            "#,
        )
        .unwrap();
    assert_eq!(text, "ok");
}

// W3.1：package.path 前缀含 `?/init.lua` 形式，user 目录优先于 shared。
#[test]
fn configure_search_paths_supports_init_lua_and_user_priority() {
    let root = std::env::temp_dir().join(format!(
        "xime-lua-paths-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let user = root.join("user");
    let shared = root.join("shared");
    std::fs::create_dir_all(user.join("lua").join("mymod")).unwrap();
    std::fs::create_dir_all(shared.join("lua")).unwrap();
    // user 目录的 init.lua 包形式
    std::fs::write(
        user.join("lua").join("mymod").join("init.lua"),
        "return { source = 'user' }",
    )
    .unwrap();
    // shared 目录同名 `?.lua` 模块（不同文件形式）
    std::fs::write(
        shared.join("lua").join("mymod.lua"),
        "return { source = 'shared' }",
    )
    .unwrap();
    let lua = LuaRuntime::new();
    lua.configure_search_paths(&user, &shared);
    let text = lua.eval_text("return require('mymod').source").unwrap();
    assert_eq!(text, "user");
    let _ = std::fs::remove_dir_all(&root);
}

// W3.1：rime.lua 报错记录但不中止（C++ LOG(ERROR) 后继续运行）。
#[test]
fn broken_rime_lua_does_not_abort_runtime() {
    let root = std::env::temp_dir().join(format!(
        "xime-lua-broken-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(root.join("rime.lua"), "this is not valid lua").unwrap();
    let lua = LuaRuntime::new();
    lua.configure_search_paths(&root, &root);
    // VM 依旧可用
    assert_eq!(lua.eval_text("return 1 + 1").unwrap(), "2");
    let _ = std::fs::remove_dir_all(&root);
}

// W3.2：KeyEvent 谓词与位掩码对齐 C++ `key_table.h`（X11）：
// Shift=1、Lock(caps)=2、Control=4、Alt=8、Super=1<<26、Release=1<<30。
#[test]
fn key_event_predicates_match_cpp_masks() {
    let lua = LuaRuntime::new();
    let text = lua
        .eval_text(
            r#"
            local k = KeyEvent('Shift+Lock+Control+Alt+Super+Release+less')
            return tostring(k:shift()) .. tostring(k:caps()) .. tostring(k:ctrl())
              .. tostring(k:alt()) .. tostring(k:super()) .. tostring(k:release())
              .. '|' .. k.keycode
            "#,
        )
        .unwrap();
    // less = 0x3c
    assert_eq!(text, "truetruetruetruetruetrue|60");
    // 无修饰键全 false；modifier 缺省 0
    let text = lua
        .eval_text(
            r#"
            local k = KeyEvent('a')
            local all = k:shift() or k:caps() or k:ctrl() or k:alt() or k:super() or k:release()
            return tostring(all) .. '|' .. tostring(k.modifier == 0)
            "#,
        )
        .unwrap();
    assert_eq!(text, "false|true");
}

// W3.2：KeyEvent repr 对齐 C++ `KeyEvent::repr()`（修饰名循环 +
// 键名表 + hex fallback + `(unknown)`）。
#[test]
fn key_event_repr_matches_cpp_semantics() {
    let lua = LuaRuntime::new();
    let cases = [
        ("return KeyEvent('Control+a'):repr()", "Control+a"),
        (
            "return KeyEvent('Shift+Release+less'):repr()",
            "Shift+Release+less",
        ),
        ("return KeyEvent(0xfffe, 0):repr()", "0xfffe"),
        // 4 位（≤0xffff）与 6 位（≤0xffffff）hex 两档
        ("return KeyEvent(0x10fffe, 0):repr()", "0x10fffe"),
        ("return KeyEvent(0x10000000, 0):repr()", "(unknown)"),
        ("return KeyEvent(''):repr()", "0x0000"),
    ];
    for (script, expected) in cases {
        assert_eq!(lua.eval_text(script).unwrap(), expected, "case: {script}");
    }
}

// W3.2：KeyEvent 字符串解析对齐 C++ `Parse`（单字符→自身、多字符
// 组合→修饰名查表+keysym 查表、未知键→(0,0)）。
#[test]
fn key_event_parse_matches_cpp_semantics() {
    let lua = LuaRuntime::new();
    let cases = [
        // 单字符：keycode = 字符本身
        ("return KeyEvent('a').keycode", "97"),
        // 修饰名 + 键名（数字键名 "1"）
        (
            "return KeyEvent('Control+1').keycode .. '|' .. KeyEvent('Control+1').modifier",
            "49|4",
        ),
        // 未知名修饰 → 失败 (0,0)
        (
            "return KeyEvent('Wrong+x').keycode .. '|' .. KeyEvent('Wrong+x').modifier",
            "0|0",
        ),
        // 未知键名 → 失败 (0,0)
        ("return KeyEvent('Control+abracadabra').keycode", "0"),
        // 数字构造原样
        ("return KeyEvent(0xff0d, 0).keycode", "65293"),
        // eq / lt
        (
            "return tostring(KeyEvent('Control+a'):eq(KeyEvent('Control+a'))) .. tostring(KeyEvent('a'):lt(KeyEvent('b')))",
            "truetrue",
        ),
    ];
    for (script, expected) in cases {
        assert_eq!(lua.eval_text(script).unwrap(), expected, "case: {script}");
    }
}

// W3.2：KeySequence 对齐 C++ `KeySequenceReg`（repr 往返、parse 失败
// 清空、toKeyEvent 返回 KeyEvent 数组）。
#[test]
fn key_sequence_round_trip_matches_cpp() {
    let lua = LuaRuntime::new();
    // "abc" 直排 + 组合键 {...} + 单字符；repr 往返
    let text = lua
        .eval_text(
            r#"
            local seq = KeySequence("abc{Control+a}!")
            return seq:repr()
            "#,
        )
        .unwrap();
    assert_eq!(text, "abc{Control+a}!");
    // toKeyEvent：数组长度与元素谓词
    let text = lua
        .eval_text(
            r#"
            local seq = KeySequence("a{Control+a}")
            local keys = seq:toKeyEvent()
            return #keys .. '|' .. keys[1].keycode .. '|' .. tostring(keys[2]:ctrl())
            "#,
        )
        .unwrap();
    assert_eq!(text, "2|97|true");
    // parse 失败：repr 中未配对大括号 → 清空
    let text = lua
        .eval_text(
            r#"
            local seq = KeySequence("ab{Control")
            return #seq
            "#,
        )
        .unwrap();
    assert_eq!(text, "0");
    // parse 方法成功重填
    let text = lua
        .eval_text(
            r#"
            local seq = KeySequence("ab{Control")
            local ok = seq:parse("xy{Shift+b}")
            return tostring(ok) .. '|' .. #seq .. '|' .. seq:repr()
            "#,
        )
        .unwrap();
    assert_eq!(text, "true|3|xy{Shift+b}");
}

// W3.3：Context 输入编辑方法对齐 C++ `PushInput/PopInput/DeleteInput`。
#[test]
fn context_push_pop_delete_input_match_cpp() {
    let lua = LuaRuntime::new();
    let text = lua
        .eval_text(
            r#"
            local env = __xime_make_env("ni")
            local ctx = env.engine.context
            -- caret 在末尾："ni" + "hao" → "nihao"
            local pushed = ctx:push_input("hao")
            -- caret 移到中间（模拟编辑）
            ctx.caret_pos = 2
            local popped = ctx:pop_input(2)
            local after_pop = ctx.input
            local deleted = ctx:delete_input(3)
            local failed_pop = ctx:pop_input(9)
            return tostring(pushed) .. "|" .. tostring(popped) .. "|" .. after_pop
              .. "|" .. tostring(deleted) .. "|" .. ctx.input .. "|" .. tostring(failed_pop)
            "#,
        )
        .unwrap();
    // "nihao"(0: n i h a o)，caret=2 → pop 2 → 删 "ni" → "hao"（caret=0）→ delete 3 → ""
    assert_eq!(text, "true|true|hao|true||false");
}

// W3.3：Context 脚本串/组合态/属性对齐 C++。
#[test]
fn context_script_text_and_composing_state() {
    let lua = LuaRuntime::new();
    let text = lua
        .eval_text(
            r#"
            local env = __xime_make_env("nihao")
            local ctx = env.engine.context
            __xime_update_context(env, "nihao")
            return ctx:get_script_text() .. "|" .. tostring(ctx:is_composing())
              .. "|" .. ctx.caret_pos
            "#,
        )
        .unwrap();
    assert_eq!(text, "nihao|true|5");
    // is_composing：空 input 但有段 → true（C++ `!input_.empty() || !composition_.empty()`）
    let text = lua
        .eval_text(
            r#"
            local env = __xime_make_env("")
            local ctx = env.engine.context
            local before = ctx:is_composing()
            ctx.composition.segments = {}
            return tostring(before) .. "|" .. tostring(ctx:is_composing())
            "#,
        )
        .unwrap();
    assert_eq!(text, "true|false");
}

// W3.3：Context 选中/高亮/确认/提交语义与返回值对齐 C++。
#[test]
fn context_selection_methods_match_cpp() {
    let lua = LuaRuntime::new();
    let text = lua
        .eval_text(
            r#"
            local env = __xime_make_env("ni")
            local ctx = env.engine.context
            __xime_context_candidates = { "你", "泥", "拟" }
            -- select 0 基；越界返回 false
            local ok0 = ctx:select(0)
            local ok2 = ctx:select(2)
            local out_of_range = ctx:select(5)
            local seg = ctx.composition.segments[1]
            local status = seg.status
            local highlighted_prev = ctx.highlighted_index
            local changed = ctx:highlight(1)
            local unchanged = ctx:highlight(1)
            local confirmed = ctx:confirm_current_selection()
            local deleted = ctx:delete_current_selection()
            local committed = ctx:commit()
            return tostring(ok0) .. tostring(ok2) .. tostring(out_of_range)
              .. "|" .. status .. "|" .. tostring(changed) .. tostring(unchanged)
              .. "|" .. tostring(confirmed) .. tostring(deleted) .. tostring(committed)
            "#,
        )
        .unwrap();
    assert_eq!(text, "truetruefalse|kSelected|truefalse|truetruetrue");
}

// W3.3：Context 前段操作（confirm/reopen/clear previous）对齐 C++。
#[test]
fn context_previous_segment_methods_match_cpp() {
    let lua = LuaRuntime::new();
    let text = lua
        .eval_text(
            r#"
            local env = __xime_make_env("nihao")
            local ctx = env.engine.context
            local segs = ctx.composition.segments
            segs[1] = { start = 0, _end = 2, status = "kGuess", tags = Set() }
            segs[2] = { start = 2, _end = 5, status = "kSelected", tags = Set() }
            -- 无 kSelected 前段时 reopen 处理尾段自己
            local cleared = ctx:clear_previous_segment()
            local input_after = ctx.input
            return tostring(cleared) .. "|" .. input_after
            "#,
        )
        .unwrap();
    // clear_previous_segment：input 截断到 back 段起点（2）→ "ni"
    assert_eq!(text, "true|ni");
    let text = lua
        .eval_text(
            r#"
            local env = __xime_make_env("nihao")
            local ctx = env.engine.context
            local segs = ctx.composition.segments
            segs[1] = { start = 0, _end = 2, status = "kSelected", tags = Set() }
            segs[2] = { start = 2, _end = 5, status = "kSelected", tags = Set() }
            -- confirm_previous_selection 打 kSelectedBeforeEditing 标记
            local r1 = ctx:confirm_previous_selection()
            -- reopen_previous_selection 遇到已编辑标记 → false
            local r2 = ctx:reopen_previous_selection()
            -- 尾段 reopen（kSelected → kGuess）
            local r3 = ctx:reopen_previous_segment()
            return tostring(r1) .. tostring(r2) .. tostring(r3) .. "|" .. segs[2].status
            "#,
        )
        .unwrap();
    assert_eq!(text, "falsefalsetrue|kGuess");
}

// W3.3：Context 临时选项与 commit_history 属性对齐 C++。
#[test]
fn context_transient_options_and_commit_history() {
    let lua = LuaRuntime::new();
    let text = lua
        .eval_text(
            r#"
            local env = __xime_make_env("ni")
            local ctx = env.engine.context
            ctx:set_option("ascii_mode", true)
            ctx:set_option("_transient_a", true)
            ctx:set_property("_transient_p", "1")
            ctx:set_property("keep", "2")
            ctx:clear_transient_options()
            local opts = tostring(ctx:get_option("ascii_mode")) .. "," .. tostring(ctx:get_option("_transient_a"))
            local keep = ctx:get_property("keep")
            local gone = ctx:get_property("_transient_p") == ""
            -- commit_history 属性：push/back/to_table/size/latest_text/clear/pop_back
            __xime_commit_history = { "旧词" }
            local history = ctx.commit_history
            history:push("raw", "新词")
            local back = history:back()
            local latest = history:latest_text()
            local size = history.size
            local records = history:to_table()
            history:pop_back()
            local after_pop = history:latest_text()
            history:clear()
            return opts .. "|" .. tostring(keep) .. tostring(gone) .. "|" .. back.type .. ":" .. back.text
              .. "|" .. latest .. "|" .. size .. "|" .. #records .. "|" .. after_pop .. "|" .. tostring(history:empty())
            "#,
        )
        .unwrap();
    assert_eq!(text, "true,false|2true|raw:新词|新词|2|2|旧词|true");
}

// W3.3：Engine 方法/属性对齐 C++ `EngineReg`。
#[test]
fn engine_methods_and_properties_match_cpp() {
    let lua = LuaRuntime::new();
    let text = lua
        .eval_text(
            r#"
            local env = __xime_make_env("ni")
            local engine = env.engine
            local before = engine.active_engine
            local key = KeyEvent("a")
            local processed = engine:process_key(key)
            -- compose：清空段并通知
            local fired = 0
            engine.context.update_notifier.connect = engine.context.update_notifier.connect
            engine:compose()
            local segs_after = #engine.context.composition.segments
            -- apply_schema：替换 schema 对象
            engine:apply_schema({ get_id = function() return "new_schema" end })
            local schema_id = engine.schema:get_id()
            return tostring(before) .. "|" .. tostring(processed) .. "|" .. segs_after .. "|" .. schema_id
            "#,
        )
        .unwrap();
    assert_eq!(text, "nil|false|0|new_schema");
}

// W3.3：Segment 对齐 C++ `SegmentReg`（segmentation.h）：构造默认 kVoid、
// start/_start 同义、clear 不清区间、reopen 的 partial 恢复、close 无菜单
// 无操作、active_text 字节切片。
#[test]
fn segment_methods_match_cpp() {
    let lua = LuaRuntime::new();
    let text = lua
        .eval_text(
            r#"
            local s = Segment(2, 5)
            return s.status .. "|" .. s.start .. "|" .. s._start .. "|" .. s._end
              .. "|" .. s.length
            "#,
        )
        .unwrap();
    assert_eq!(text, "kVoid|2|2|5|3");
    // start / _start 同义；length 是独立字段（C++ Segment 语义）
    let text = lua
        .eval_text(
            r#"
            local s = Segment(2, 5)
            s.start = 1
            local a = s._start .. "," .. s.length
            s._start = 2
            return a .. "|" .. s.start
            "#,
        )
        .unwrap();
    assert_eq!(text, "1,3|2");
    // clear：status/tags/menu/selected_index/prompt 归位，start/end/length 保留
    let text = lua
        .eval_text(
            r#"
            local s = Segment(2, 5)
            s.status = "kSelected"
            s.prompt = "p"
            s.selected_index = 7
            s.tags = Set({ "partial" })
            s:clear()
            return s.status .. "|" .. tostring(s.tags["partial"]) .. "|" .. s.prompt
              .. "|" .. tostring(s.selected_index) .. "|" .. s.start .. "|" .. s._end
              .. "|" .. s.length
            "#,
        )
        .unwrap();
    assert_eq!(text, "kVoid|nil||0|2|5|3");
    // has_tag / active_text（字节偏移，UTF-8 按字节与 C++ std::string 一致）
    let text = lua
        .eval_text(
            r#"
            local s = Segment(1, 4)
            s.tags = Set({ "abc" })
            return tostring(s:has_tag("abc")) .. tostring(s:has_tag("x"))
              .. "|" .. s:active_text("abcdef") .. "|" .. s:active_text("ab")
            "#,
        )
        .unwrap();
    assert_eq!(text, "truefalse|bcd|b");
    // close：无 menu（无选中候选）不改动
    let text = lua
        .eval_text(
            r#"
            local s = Segment(0, 5)
            s.status = "kSelected"
            s:close()
            return s._end .. "|" .. s.status .. "|" .. tostring(s.tags["partial"])
            "#,
        )
        .unwrap();
    assert_eq!(text, "5|kSelected|nil");
    // reopen：kSelected 且 original_end_pos(=start+length)==caret → 恢复
    // partial 并回 kGuess；不等 → kVoid；< kSelected 返回 false。
    let text = lua
        .eval_text(
            r#"
            local s = Segment(2, 5)
            s.length = 3
            s._end = 4
            s.tags = Set({ "partial" })
            s.status = "kSelected"
            local ok = s:reopen(5)
            local out = tostring(ok) .. "|" .. s._end .. "|" .. s.status
              .. "|" .. tostring(s.tags["partial"])
            s.status = "kConfirmed"
            local ok2 = s:reopen(4)
            out = out .. "|" .. tostring(ok2) .. "," .. s.status
            s.status = "kVoid"
            local ok3 = s:reopen(5)
            out = out .. "|" .. tostring(ok3) .. "," .. s.status
            return out
            "#,
        )
        .unwrap();
    assert_eq!(text, "true|5|kGuess|nil|true,kVoid|false,kVoid");
}

// W3.3：Segmentation 对齐 C++ `SegmentationReg`/`Segmentation`：
// AddSegment 三条规则（左对齐 / 长覆盖短 / 等长合 tags）、Forward/Trim、
// confirmed position、reset_length、reset_input 保留前缀已确认段、get_at
// 0 基含负索引。
#[test]
fn segmentation_methods_match_cpp() {
    let lua = LuaRuntime::new();
    // 左对齐约束 + 长覆盖短 + 等长合 tags
    let text = lua
        .eval_text(
            r#"
            local seg = __xime_make_segmentation("nihao")
            local rejected = seg:add_segment(Segment(1, 3))
            local ok1 = seg:add_segment(Segment(0, 2))
            local back = seg:back()
            local shorter = seg:add_segment(Segment(0, 1))
            local still = seg:back()._end
            local longer = seg:add_segment(Segment(0, 3))
            local grown = seg:back()._end
            -- 等长合并 tags
            seg:back().tags = Set({ "a" })
            local other = Segment(0, 3)
            other.tags = Set({ "b" })
            seg:add_segment(other)
            local back2 = seg:back()
            return tostring(rejected) .. tostring(ok1) .. "|" .. back._start .. "," .. back._end
              .. "|" .. tostring(shorter) .. "," .. tostring(still)
              .. "|" .. tostring(longer) .. "," .. tostring(grown)
              .. "|" .. tostring(back2:has_tag("a")) .. tostring(back2:has_tag("b"))
            "#,
        )
        .unwrap();
    assert_eq!(text, "falsetrue|0,2|true,2|true,3|truetrue");
    // forward / trim / 位置查询 / 结束判定
    let text = lua
        .eval_text(
            r#"
            local seg = __xime_make_segmentation("nihao")
            local f0 = seg:forward() -- 空 segmentation：false
            seg:add_segment(Segment(0, 2))
            local start1, end1, len1 = seg:get_current_start_position(),
              seg:get_current_end_position(), seg:get_current_segment_length()
            local f1 = seg:forward()
            local start2, end2, len2 = seg:get_current_start_position(),
              seg:get_current_end_position(), seg:get_current_segment_length()
            local done_empty = seg:has_finished_segmentation()
            local trimmed = seg:trim()
            local size_after = seg.size
            local done = seg:has_finished_segmentation()
            return tostring(f0) .. "|" .. start1 .. "," .. end1 .. "," .. len1
              .. "|" .. tostring(f1) .. "|" .. start2 .. "," .. end2 .. "," .. len2
              .. "|" .. tostring(done_empty) .. tostring(trimmed) .. "|" .. size_after
              .. "|" .. tostring(done)
            "#,
        )
        .unwrap();
    assert_eq!(text, "false|0,2,2|true|2,2,0|falsetrue|1|false");
    // get_confirmed_position / reset_length / get_at / get_segments
    let text = lua
        .eval_text(
            r#"
            local seg = __xime_make_segmentation("nihao")
            seg:add_segment(Segment(0, 2))
            seg:forward()
            seg:add_segment(Segment(2, 5))
            seg.segments[1].status = "kSelected"
            local confirmed = seg:get_confirmed_position()
            local at0 = seg:get_at(0)
            local at_last = seg:get_at(-1)
            local out = confirmed .. "|" .. at0._end .. "|" .. at_last._start .. "," .. at_last._end
              .. "|" .. tostring(seg:get_at(9) == nil)
            local list = seg:get_segments()
            out = out .. "|" .. #list .. "|" .. list[2]._start
            seg:reset_length(9) -- >= size：不变
            local s1 = seg.size
            seg:reset_length(1)
            out = out .. "|" .. s1 .. "->" .. seg.size .. "|" .. seg:get_at(-1)._start .. "," .. seg:get_at(-1)._end
            return out
            "#,
        )
        .unwrap();
    assert_eq!(text, "2|2|2,5|true|2|2|2->1|0,2");
    // reset_input：diff 位置之前保留、变更段舍弃并 forward 空段；input 属性
    // 赋值走 reset_input。
    let text = lua
        .eval_text(
            r#"
            local seg = __xime_make_segmentation("nihao")
            seg:add_segment(Segment(0, 2))
            seg:forward()
            seg:add_segment(Segment(2, 5))
            seg.segments[1].status = "kSelected"
            seg:reset_input("nihe")
            local back = seg:back()
            local out = seg.input .. "|" .. seg.size .. "|" .. back._start .. "," .. back._end
              .. "|" .. seg.segments[1].status .. "|" .. seg:get_confirmed_position()
            seg.input = "ni"
            out = out .. "|" .. seg.input .. "|" .. seg.size .. "|" .. seg:get_current_end_position()
            return out
            "#,
        )
        .unwrap();
    // "nihao"→"nihe" diff=3：pop (2,5)，forward 出 (2,2)；confirmed=2
    // 再设 input="ni" diff=2：段 (2,2) end=2 不大于 2 保留，段数仍 2
    assert_eq!(text, "nihe|2|2,2|kSelected|2|ni|2|2");
    // 旧夹具简写 add_segment(start, end, tags) 仍可用
    let text = lua
        .eval_text(
            r#"
            local seg = __xime_make_segmentation("ab")
            seg:add_segment(0, 1, { "abc" })
            seg:add_segment(1, 2, { "xyz" })
            return seg.size .. "|" .. tostring(seg:get_at(0):has_tag("abc"))
              .. "|" .. tostring(seg:get_at(1):has_tag("xyz"))
            "#,
        )
        .unwrap();
    assert_eq!(text, "2|true|true");
}

// W3.3：Composition 对齐 C++ `CompositionReg`：值拷贝 push_back、末尾空段
// 退格判定 has_finished_composition、get_prompt、toSegmentation、spans。
#[test]
fn composition_methods_match_cpp() {
    let lua = LuaRuntime::new();
    let text = lua
        .eval_text(
            r#"
            local comp = __xime_new_composition("nihao")
            local empty0 = comp:empty()
            local back_nil = comp:back() == nil
            local s = Segment(0, 2)
            comp:push_back(s)
            s._end = 9 -- 值语义：改原段不影响入队副本
            local first = comp:back()
            local out = tostring(empty0) .. tostring(back_nil) .. "|" .. first._end
              .. "|" .. tostring(comp:empty())
            -- has_finished_composition：kGuess false；kSelected true
            first.status = "kGuess"
            local f1 = comp:has_finished_composition()
            first.status = "kSelected"
            local f2 = comp:has_finished_composition()
            -- 追加尾空段：退一格看前面的段
            comp:push_back(Segment(2, 2))
            local f3 = comp:has_finished_composition()
            -- pop_back 后回到单段
            comp:pop_back()
            local f4 = comp:has_finished_composition()
            out = out .. "|" .. tostring(f1) .. tostring(f2) .. tostring(f3) .. tostring(f4)
            -- get_prompt / toSegmentation
            comp:push_back(Segment(2, 5))
            comp:back().prompt = "提示"
            local same = comp:toSegmentation() == comp
            out = out .. "|" .. comp:get_prompt() .. "|" .. tostring(same)
            -- spans：两段 (0,2),(2,5) → count 2，首尾顶点
            local spans = comp:spans()
            out = out .. "|" .. spans.count .. "|" .. table.concat(spans.vertices, ",")
            -- 空 composition 的 prompt 与 has_finished_composition
            local empty_comp = __xime_new_composition("")
            out = out .. "|" .. empty_comp:get_prompt() .. "|"
              .. tostring(empty_comp:has_finished_composition())
            return out
            "#,
        )
        .unwrap();
    assert_eq!(
        text,
        "truetrue|2|false|falsetruetruetrue|提示|true|2|0,2,5||false"
    );
}

// W3.3：Spans 对齐 C++ `SpansReg`（translator_commons.h）：count/vertices/
// _start/_end 是属性；add_span/add_vertex 升序去重；vertices setter 清空后
// 重建（忽略负数）；previous_stop/next_stop 找不到返回传入位置；count_between
// 统计开区间 (start, end]；clear 清空。
#[test]
fn spans_properties_and_methods_match_cpp() {
    let lua = LuaRuntime::new();
    // 空对象属性
    let text = lua
        .eval_text(
            r#"
            local s = Spans()
            return s.count .. "|" .. s._start .. "|" .. s._end .. "|" .. #s.vertices
            "#,
        )
        .unwrap();
    assert_eq!(text, "0|0|0|0");
    // 升序去重：add_vertex/add_span
    let text = lua
        .eval_text(
            r#"
            local s = Spans()
            s:add_vertex(2)
            s:add_vertex(0)
            s:add_vertex(2)
            s:add_span(5, 3)
            return s.count .. "|" .. s._start .. "|" .. s._end
              .. "|" .. table.concat(s.vertices, ",")
            "#,
        )
        .unwrap();
    assert_eq!(text, "3|0|5|0,2,3,5");
    // vertices setter：清空重建、忽略负数、排序去重
    let text = lua
        .eval_text(
            r#"
            local s = Spans()
            s:add_span(0, 9)
            s.vertices = { 4, 1, 1, -2 }
            local out = s.count .. "|" .. table.concat(s.vertices, ",")
            local ok = pcall(function() s.vertices = "bad" end)
            out = out .. "|" .. tostring(ok) .. "|" .. table.concat(s.vertices, ",")
            return out
            "#,
        )
        .unwrap();
    assert_eq!(text, "1|1,4|false|1,4");
    // vertices getter 是副本：改返回值不影响对象
    let text = lua
        .eval_text(
            r#"
            local s = Spans()
            s:add_span(0, 2)
            local copy = s.vertices
            copy[1] = 99
            return s.vertices[1]
            "#,
        )
        .unwrap();
    assert_eq!(text, "0");
    // previous_stop / next_stop / has_vertex / count_between
    let text = lua
        .eval_text(
            r#"
            local s = Spans()
            s:add_span(0, 2)
            s:add_vertex(5)
            return s:previous_stop(5) .. "," .. s:previous_stop(3) .. ","
              .. s:previous_stop(0) .. "," .. s:previous_stop(9)
              .. "|" .. s:next_stop(0) .. "," .. s:next_stop(2) .. ","
              .. s:next_stop(5) .. "," .. s:next_stop(9)
              .. "|" .. tostring(s:has_vertex(2)) .. tostring(s:has_vertex(3)) .. tostring(s:has_vertex(0))
              .. "|" .. s:count_between(0, 5) .. "," .. s:count_between(2, 5) .. ","
              .. s:count_between(0, 2) .. "," .. s:count_between(5, 9) .. "," .. s:count_between(0, 9)
            "#,
        )
        .unwrap();
    assert_eq!(text, "2,2,0,5|2,5,5,9|truefalsetrue|2,1,1,0,2");
    // add_spans / clear
    let text = lua
        .eval_text(
            r#"
            local a = Spans()
            a:add_span(0, 5)
            local b = Spans()
            b:add_span(2, 4)
            a:add_spans(b)
            local out = table.concat(a.vertices, ",") .. "|" .. a.count
            a:clear()
            return out .. "|" .. a.count .. "|" .. #a.vertices .. "|" .. a._start .. "," .. a._end
            "#,
        )
        .unwrap();
    assert_eq!(text, "0,2,4,5|3|0|0|0,0");
}

// W3.3：Candidate / Shadow / Uniquified 视图语义对齐 C++ `CandidateReg`。
#[test]
fn candidate_views_and_shadow_semantics_match_cpp() {
    let lua = LuaRuntime::new();
    let value = lua
        .eval_text(
            r#"
            local c = Candidate("tag", 1, 3, "文字", "注释")
            c.preedit = "pre"
            c.quality = 2.5
            local sp = c:spans()
            local base = {
              c:get_dynamic_type(), c.type, c.start, c._start, c._end, c.quality,
              c.text, c.comment, "[" .. c.preedit .. "]",
              c:get_genuine().text, #c:get_genuines(), c:get_genuines()[1].text,
              tostring(c:to_phrase() == nil), tostring(c:to_sentence() == nil),
              sp.count, sp._start, sp._end, table.concat(sp.vertices, ","),
            }
            -- Shadow：继承原文/原评/原 preedit；setters 对 Shadow 无效；
            -- 第 5 个参数 inherit_comment 在 C++ 绑定里被忽略（恒 true）。
            local orig = Candidate("t", 2, 5, "原文", "原评")
            orig.preedit = "原pre"
            local sh = ShadowCandidate(orig, "sh")
            local shadow = { sh:get_dynamic_type(), sh.type, sh.start, sh._start, sh._end, sh.quality,
              sh.text, sh.comment, sh.preedit }
            sh.text = "改"; sh.comment = "改评"; sh.preedit = "改pre"
            shadow[#shadow + 1] = sh.text
            shadow[#shadow + 1] = sh.comment
            shadow[#shadow + 1] = sh.preedit
            local sh2 = ShadowCandidate(orig, "sh2", "新文", "", false)
            shadow[#shadow + 1] = "[" .. sh2.text .. "]"
            shadow[#shadow + 1] = "[" .. sh2.comment .. "]"
            local sh3 = ShadowCandidate(orig, "sh3", "", "新评")
            shadow[#shadow + 1] = "[" .. sh3.comment .. "]"
            local sh4 = ShadowCandidate(sh, "sh4")
            shadow[#shadow + 1] = sh4.text .. ":" .. sh4.comment .. ":" .. sh4:get_genuine().text
            shadow[#shadow + 1] = tostring(sh:to_phrase() == nil) .. ":" .. tostring(sh:to_sentence() == nil)
            local shsp = sh:spans()
            shadow[#shadow + 1] = shsp.count .. ":" .. shsp._start .. ":" .. shsp._end .. ":" .. table.concat(shsp.vertices, ",")
            local via = orig:to_shadow_candidate("ms", "mtext", "mcom")
            local via_default = orig:to_shadow_candidate("ms2")
            shadow[#shadow + 1] = via.type .. ":" .. via.text .. ":" .. via.comment
              .. ":[" .. via_default.text .. "]:[" .. via_default.comment .. "]"
            -- Uniquified：首项回退、append 更新 quality、setters 无效。
            local a = Candidate("t", 1, 3, "甲", "评甲"); a.quality = 1; a.preedit = "pa"
            local b = Candidate("t", 0, 2, "乙", "评乙"); b.quality = 3; b.preedit = "pb"
            local u = UniquifiedCandidate(a, "uni")
            local uni = { u:get_dynamic_type(), u.type, u.start, u._end, u.quality, u.text, u.comment, u.preedit }
            uni[#uni + 1] = tostring(u:append(b))
            uni[#uni + 1] = u.quality
            uni[#uni + 1] = #u:get_genuines()
            uni[#uni + 1] = u:get_genuines()[2].text .. ":" .. u:get_genuines()[2].comment
            uni[#uni + 1] = tostring(a:append(b))
            u.text = "自己"; u.comment = "自评"; u.preedit = "pp"
            uni[#uni + 1] = u.text .. ":" .. u.comment .. ":" .. u.preedit
            uni[#uni + 1] = tostring(u:to_phrase() == nil) .. ":" .. tostring(u:to_sentence() == nil)
            local usp = u:spans()
            uni[#uni + 1] = usp.count .. ":" .. usp._start .. ":" .. usp._end .. ":" .. table.concat(usp.vertices, ",")
            local mu = a:to_uniquified_candidate("mu2", "ut", "uc")
            uni[#uni + 1] = mu.type .. ":" .. mu.text .. ":" .. mu.comment .. ":" .. mu.preedit .. ":" .. #mu:get_genuines()
            return table.concat(base, "|") .. ";" .. table.concat(shadow, "|") .. ";" .. table.concat(uni, "|")
            "#,
        )
        .unwrap();
    assert_eq!(
        value,
        "Simple|tag|1|1|3|2.5|文字|注释|[pre]|文字|1|文字|true|true|1|1|3|1,3;\
Shadow|sh|2|2|5|0.0|原文|原评|原pre|原文|原评|原pre|[新文]|[原评]|[新评]|原文:原评:原文|true:true|1:2:5:2,5|ms:mtext:mcom:[原文]:[原评];\
Uniquified|uni|1|3|1.0|甲|评甲|pa|true|3.0|2|乙:评乙|false|甲:评甲:pa|true:true|1:1:3:1,3|mu2:ut:uc:pa:1"
    );
}

// W3.3：Code / DictEntry / Phrase / Sentence 对象对齐 C++。
#[test]
fn dictentry_phrase_sentence_objects_match_cpp() {
    let lua = LuaRuntime::new();
    let value = lua
        .eval_text(
            r#"
            local c0 = Code(); c0:push(7); c0:push(8)
            local e = DictEntry()
            e.text = "词"; e.comment = "评"; e.preedit = "pre"; e.weight = 2.5
            e.commit_count = 3; e.custom_code = "cc"; e.remaining_code_length = 4
            local code = e.code; code:push(10); code:push(20); e.code = code
            local copy = e.code; copy:push(30)
            local e2 = DictEntry(e)
            e2.text = "乙"; e2.comment = "评2"; e2.weight = 9
            local c2 = e2.code; c2:push(3); e2.code = c2
            local entry = table.concat({ e.text, e2.text, e.comment, e2.comment, e.weight, e2.weight,
              e.code:print(), e2.code:print(), copy:print(), e.commit_count, e.custom_code,
              e.remaining_code_length, e.preedit }, "|")
            local mem = { lang_name = "test" }
            local p = Phrase(mem, "phrase", 1, 4, e)
            local pc = p:toCandidate()
            local sp = pc:spans()
            local psp = p:spans()
            local phrase = table.concat({ p.type, p.start, p._start, p._end, p.quality, p.text, p.comment,
              p.preedit, p.weight, p.code:print(), p.entry.text, p.lang_name,
              pc:get_dynamic_type(), pc.type, pc.start, pc._end,
              sp.count, sp._start, sp._end, psp.count, tostring(pc:to_phrase() ~= nil),
              tostring(pc:to_sentence() == nil) }, "|")
            p.comment = "评2"; p.preedit = "pre2"; p.weight = 4.5
            p.type = "t2"; p.start = 2; p._end = 6; p._start = 3; p.quality = 7.5
            pc.comment = "评3"
            local shared = table.concat({ e.comment, p.comment, pc.comment, e.preedit, p.preedit,
              e.weight, p.weight, p.start, p._start, p._end, p.type, p.quality }, "|")
            pc.text = "x"; p.text = "y"
            local code_live = p.code; code_live:push(99)
            local live = e.text .. "|" .. p.text .. "|" .. p.code:print() .. "|" .. p.entry.code:print()
            -- Sentence（内部工厂，对应引擎候选 wire 解码产物）。
            local s = __xime_make_sentence("sentence", 0, 11,
              { text = "你好世界", weight = -52.0, code = { 16, 21 } },
              { { text = "你好", weight = -14.0, code = { 16 } },
                { text = "世界", weight = -14.0, code = { 21 } } },
              { 5, 6 }, { 0, 5, 11 }, "test")
            local sv = s:toCandidate()
            local wl = s.word_lengths; wl[1] = 99
            local comps = s.entrys
            local comps0 = comps[1].text .. ":" .. comps[2].text .. ":" .. comps[1].code:print()
            comps[1].text = "改"
            local sentence = table.concat({ s.type, s.start, s._end, s.text, s.weight, s.entry.text,
              s.entry.code:print(), table.concat(s.word_lengths, ","), s.entrys_size, tostring(s.entrys_empty),
              comps0, s.entrys[1].text, s.lang_name, sv:get_dynamic_type(),
              tostring(sv:to_sentence() ~= nil), tostring(sv:to_phrase() ~= nil) }, "|")
            local ssp = sv:spans()
            sentence = sentence .. "|" .. ssp.count .. ":" .. table.concat(ssp.vertices, ",")
            return c0:print() .. ";" .. entry .. ";" .. phrase .. ";" .. shared .. ";" .. live .. ";" .. sentence
            "#,
        )
        .unwrap();
    assert_eq!(
        value,
        "7,8;\
词|乙|评|评2|2.5|9.0|10,20|10,20,3|10,20,30|3|cc|4|pre;\
phrase|1|1|4|0.0|词|评|pre|2.5|10,20|词|test|Phrase|phrase|1|4|0|0|0|0|true|true;\
评3|评3|评3|pre2|pre2|4.5|4.5|3|3|6|t2|7.5;\
词|词|10,20,99|10,20,99;\
sentence|0|11|你好世界|-52.0|你好世界|16,21|5,6|2|false|你好:世界:16|你好|test|Sentence|true|true|2:0,5,11"
    );
}

// W3.3：Translation(func, ...) 与 Menu 对齐 C++ `TranslationReg` / `MenuReg`。
#[test]
fn translation_and_menu_semantics_match_cpp() {
    let lua = LuaRuntime::new();
    let value = lua
        .eval_text(
            r#"
            local t = Translation(function(s, k)
              for i = 1, k do
                yield(Candidate("arg", 0, 1, s .. i, "c" .. i))
              end
            end, "x", 3)
            local first = tostring(t.exhausted)
            local items = {}
            for c in t:iter() do items[#items + 1] = c.text .. ":" .. c.type .. ":" .. c.comment end
            local after = tostring(t.exhausted)
            local extra = t:iter()()
            local t1 = Translation(function()
              yield(Candidate("a", 0, 2, "甲", "1"))
              yield(Candidate("a", 0, 2, "丙", "3"))
            end)
            local t2 = Translation(function()
              yield(Candidate("b", 1, 3, "乙", "2"))
              yield(Candidate("b", 1, 3, "丁", "4"))
            end)
            local m = Menu()
            local log = {}
            log[#log + 1] = tostring(m:empty()) .. ":" .. m:candidate_count() .. ":" .. tostring(m:get_candidate_at(0) == nil)
            m:add_translation(t1)
            m:add_translation(t2)
            log[#log + 1] = m:candidate_count() .. ":" .. tostring(m:empty())
            log[#log + 1] = m:prepare(1) .. ":" .. m:candidate_count() .. ":" .. m:get_candidate_at(0).text
            log[#log + 1] = m:get_candidate_at(1).text .. ":" .. m:candidate_count()
            log[#log + 1] = m:prepare(10) .. ":" .. m:candidate_count()
            local all = {}
            for i = 0, m:candidate_count() - 1 do
              local c = m:get_candidate_at(i)
              all[#all + 1] = c.text .. ":" .. c.type
            end
            log[#log + 1] = table.concat(all, ",") .. ":" .. tostring(m:empty())
            return table.concat({ first, table.concat(items, ","), after, tostring(extra) }, "|")
              .. ";" .. table.concat(log, "|")
            "#,
        )
        .unwrap();
    assert_eq!(
        value,
        "false|x1:arg:c1,x2:arg:c2,x3:arg:c3|true|nil;\
true:0:true|0:false|1:1:甲|丙:2|4:4|甲:a,丙:a,乙:b,丁:b:false"
    );
}

// W3.3：Rust 候选经 wire 传入 Lua filter 后保留 Phrase/Sentence 真实字段。
#[test]
fn filter_receives_phrase_and_sentence_candidate_fields() {
    use engine::candidate::{
        PhraseCandidate, PhraseEntry, SentenceCandidate, StaticSpansSyllabifier,
    };
    use engine::spans::Spans;
    use engine::translation::FifoTranslation;
    use std::sync::{Arc, Mutex};

    let dir = std::env::temp_dir().join(format!("xime-lua-obj-probe-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("inspect.lua"),
        r#"
local M = {}
function M.func(input, env)
  for c in input:iter() do
    local parts = { c:get_dynamic_type(), c.text, c.comment, c.preedit,
      tostring(c:to_sentence() ~= nil), tostring(c:to_phrase() ~= nil) }
    local p = c:to_phrase()
    if p then
      parts[#parts + 1] = p.weight .. ":" .. p.code:print() .. ":" .. p.lang_name .. ":" .. p.entry.text
    end
    local s = c:to_sentence()
    if s then
      parts[#parts + 1] = table.concat(s.word_lengths, ",") .. ":" .. s.entrys_size
        .. ":" .. s.entrys[1].text .. ":" .. s.entrys[2].code:print()
    end
    local sp = c:spans()
    parts[#parts + 1] = sp.count .. ":" .. table.concat(sp.vertices, ",")
    yield(Candidate("probe", 0, #c.text, table.concat(parts, "|"), "objf"))
  end
end
return M
"#,
    )
    .unwrap();
    let runtime = LuaRuntime::new();
    runtime.add_package_path(&dir.to_string_lossy());
    runtime.eval("__xime_language_name = 'test'").unwrap();
    let mut filter = plugin_lua::LuaFilter::new(Arc::new(Mutex::new(runtime)), "inspect");

    let mut translation = FifoTranslation::new();
    let phrase = PhraseCandidate::new(
        "phrase",
        0,
        5,
        PhraseEntry {
            text: "你好".to_string(),
            weight: -14.5,
            code: vec![16],
            ..PhraseEntry::default()
        },
    )
    .with_syllabifier(Arc::new(StaticSpansSyllabifier::new(Spans::from_spans(&[
        (0, 5),
    ]))));
    translation.append(Arc::new(phrase));
    let mut sentence = SentenceCandidate::new();
    sentence.extend(
        PhraseEntry {
            text: "你好".to_string(),
            weight: -14.5,
            code: vec![16],
            ..PhraseEntry::default()
        },
        5,
        -52.0,
    );
    sentence.extend(
        PhraseEntry {
            text: "世界".to_string(),
            weight: -14.5,
            code: vec![21],
            ..PhraseEntry::default()
        },
        11,
        -52.0,
    );
    sentence.set_syllabifier(Arc::new(StaticSpansSyllabifier::new(Spans::from_spans(&[
        (0, 11),
        (5, 11),
    ]))));
    translation.append(Arc::new(sentence));

    let mut output = filter.apply_with_segments(Box::new(translation), "nihao shijie", &[]);
    let mut texts = Vec::new();
    while let Some(candidate) = output.peek() {
        texts.push(candidate.text().to_string());
        if !output.next() {
            break;
        }
    }
    assert_eq!(texts.len(), 2);
    assert_eq!(
        texts[0],
        "Phrase|你好|||false|true|-14.5:16:test:你好|1:0,5"
    );
    assert_eq!(
        texts[1],
        "Sentence|你好世界|||true|true|-52.0:16,21:test:你好世界|5,6:2:你好:21|2:0,5,11"
    );
    let _ = std::fs::remove_dir_all(dir);
}

// W3.4：ConfigValue 对象语义对齐 C++ `ConfigValue`（文本存储、stoi/stod 前缀
// 解析、0x 十六进制、SetDouble %.6f、value/type/element 属性）。
#[test]
fn config_value_semantics_match_cpp() {
    let lua = LuaRuntime::new();
    let value = lua
        .eval_text(
            r##"
            local function J(...)
              local n = select("#", ...)
              local parts = {}
              for i = 1, n do parts[i] = tostring((select(i, ...))) end
              return table.concat(parts, "|")
            end
            local function vs(v)
              return J(tostring(v.value), tostring(v:get_string()), tostring(v:get_bool()),
                tostring(v:get_int()), tostring(v:get_double()), v.type)
            end
            local out = {}
            local vals = {"", "true", "TRUE", "false", " 42abc", "0x1f", "0X1f", "0x1fzz",
              "-12", "+7", "1.5xyz", "1e3", "abc", true, false, 12, 1.5}
            for _, x in ipairs(vals) do out[#out + 1] = vs(ConfigValue(x)) end
            out[#out + 1] = vs(ConfigValue())
            out[#out + 1] = vs(ConfigValue(nil))
            out[#out + 1] = vs(ConfigValue({}))
            return "vals|" .. table.concat(out, "|")
            "##,
        )
        .unwrap();
    assert_eq!(
        value,
        "vals|||nil|nil|nil|kScalar|true|true|true|nil|nil|kScalar|TRUE|TRUE|true|nil|nil|kScalar|false|false|false|nil|nil|kScalar| 42abc| 42abc|nil|42|42.0|kScalar|0x1f|0x1f|nil|31|31.0|kScalar|0X1f|0X1f|nil|0|31.0|kScalar|0x1fzz|0x1fzz|nil|0|31.0|kScalar|-12|-12|nil|-12|-12.0|kScalar|+7|+7|nil|7|7.0|kScalar|1.5xyz|1.5xyz|nil|1|1.5|kScalar|1e3|1e3|nil|1|1000.0|kScalar|abc|abc|nil|nil|nil|kScalar|true|true|true|nil|nil|kScalar|false|false|false|nil|nil|kScalar|12|12|nil|12|12.0|kScalar|1.5|1.5|nil|1|1.5|kScalar|||nil|nil|nil|kScalar|||nil|nil|nil|kScalar|||nil|nil|nil|kScalar"
    );

    let edge = lua
        .eval_text(
            r##"
            local function J(...)
              local n = select("#", ...)
              local parts = {}
              for i = 1, n do parts[i] = tostring((select(i, ...))) end
              return table.concat(parts, "|")
            end
            local function vs(v)
              return J(tostring(v.value), tostring(v:get_bool()), tostring(v:get_int()),
                tostring(v:get_double()))
            end
            local out = {}
            local vals = {"2147483648", "0xFFFFFFFF", "0x", "0x10", " -3 ", "1e999",
              "0x1.8p1", "inf", "  ", "12.999", "-0", "0b101"}
            for _, x in ipairs(vals) do out[#out + 1] = vs(ConfigValue(x)) end
            return J("edge", table.unpack(out))
            "##,
        )
        .unwrap();
    assert_eq!(
        edge,
        "edge|2147483648|nil|nil|2147483648.0|0xFFFFFFFF|nil|-1|4294967295.0|0x|nil|0|0.0|0x10|nil|16|16.0| -3 |nil|-3|-3.0|1e999|nil|1|nil|0x1.8p1|nil|0|3.0|inf|nil|nil|inf|  |nil|nil|nil|12.999|nil|12|12.999|-0|nil|0|-0.0|0b101|nil|0|0.0"
    );

    let setter = lua
        .eval_text(
            r##"
            local function J(...)
              local n = select("#", ...)
              local parts = {}
              for i = 1, n do parts[i] = tostring((select(i, ...))) end
              return table.concat(parts, "|")
            end
            local function safe(fn)
              local ok, r = pcall(fn)
              if ok then return tostring(r) end
              return "ERR"
            end
            local v = ConfigValue()
            local parts = {}
            local function add(label, x) parts[#parts + 1] = label .. "=" .. tostring(x) end
            add("sb", v:set_bool(true)); add("b", v.value)
            add("sb2", v:set_bool(false)); add("b2", v.value)
            add("si", v:set_int(-7)); add("i", v.value)
            add("sd", v:set_double(2.5)); add("d", v.value)
            add("sd2", v:set_double(4.0)); add("d2", v.value)
            add("sd3", v:set_double(0.25)); add("d3", v.value)
            add("ss", v:set_string(" hi ")); add("s", "[" .. v.value .. "]")
            v.value = "9"; add("vs", v.value); add("vsg", v:get_int())
            add("vsb", safe(function() v.value = true; return v.value end))
            local e = v.element
            add("el", e.type); add("elv", tostring(e.value)); add("elgv", e:get_value() == v)
            return J("set", table.unpack(parts))
            "##,
        )
        .unwrap();
    assert_eq!(
        setter,
        "set|sb=true|b=true|sb2=true|b2=false|si=true|i=-7|sd=true|d=2.500000|sd2=true|d2=4.000000|sd3=true|d3=0.250000|ss=true|s=[ hi ]|vs=9|vsg=9|vsb=ERR|el=kScalar|elv=nil|elgv=false"
    );
}

// W3.4：ConfigList / ConfigMap 操作对齐 C++ `ConfigListReg`/`ConfigMapReg`
// （静态类型视图、element 共享、越界/负索引、keys 排序、类型检查）。
#[test]
fn config_list_and_map_semantics_match_cpp() {
    let lua = LuaRuntime::new();
    let value = lua
        .eval_text(
            r##"
            local function J(...)
              local n = select("#", ...)
              local parts = {}
              for i = 1, n do parts[i] = tostring((select(i, ...))) end
              return table.concat(parts, "|")
            end
            local function safe(fn)
              local ok, r = pcall(fn)
              if ok then return tostring(r) end
              return "ERR"
            end
            local l = ConfigList()
            local parts = {}
            local function add(label, ...) parts[#parts + 1] = label .. "=" .. J(...) end
            add("type", l.type); add("size", l.size); add("empty", l:empty())
            local v1 = ConfigValue("a"); local v2 = ConfigValue("b")
            add("app_raw", safe(function() return l:append(v1) end))
            add("app_el", safe(function() return l:append(v1.element) end))
            add("size2", l.size)
            add("ins_el", safe(function() return l:insert(0, v2.element) end))
            add("at0", l:get_at(0):get_value().value); add("at1", l:get_at(1):get_value().value)
            add("vat1", l:get_value_at(1).value)
            add("oob", tostring(l:get_at(99)) .. "," .. tostring(l:get_value_at(99)))
            add("neg", tostring(l:get_at(-1)) .. "," .. tostring(l:get_value_at(-1)))
            add("i0type", l:get_at(0).type); add("i0empty", l:get_at(0).empty)
            add("gobj", l:get_at(0):get_obj().type); add("gval", l:get_at(0):get_value().value)
            add("setat", l:set_at(4, v2.element)); add("size5", l.size)
            add("hole", tostring(l:get_at(2)) .. "," .. tostring(l:get_value_at(4).value))
            add("resize", l:resize(2)); add("size3", l.size)
            add("clear", l:clear()); add("size4", l.size); add("empty2", l:empty())
            add("el", l.element.type)
            local l2 = ConfigList(); local inner = ConfigList()
            l2:append(inner.element)
            local got = l2:get_at(0):get_list()
            got:append(ConfigValue("z").element)
            add("alias", l2:get_at(0):get_list().size)
            add("l2at", l2:get_at(0):get_list():get_value_at(0) == nil)
            local list_out = J("list", table.unpack(parts))

            local m = ConfigMap()
            parts = {}
            add("type", m.type); add("size", m.size); add("empty", m:empty())
            add("keys0", "[" .. table.concat(m:keys(), ",") .. "]")
            local vb = ConfigValue("2"); local va = ConfigValue("1")
            add("set_raw", safe(function() return m:set("b", vb) end))
            add("set_b", safe(function() return m:set("b", vb.element) end))
            add("set_a", safe(function() return m:set("a", va.element) end))
            add("size2", m.size); add("empty2", m:empty())
            add("keys", "[" .. table.concat(m:keys(), ",") .. "]")
            add("has", tostring(m:has_key("a")) .. "," .. tostring(m:has_key("z")))
            add("get_missing", tostring(m:get("z")) .. "," .. tostring(m:get_value("z")))
            local ga = m:get("a")
            add("get_a", ga.type, tostring(ga.value), ga:get_value().value, m:get_value("a").value)
            add("get_a_obj", ga:get_obj().type)
            vb:set_string("22")
            add("alias", m:get("a").value, m:get("b"):get_value().value)
            add("set_nil", safe(function() return m:set("z", nil) end), tostring(m:get("z")),
              tostring(m:has_key("z")), m.size)
            add("clr", m:clear()); add("size3", m.size); add("empty3", m:empty())
            local m2 = ConfigMap(); local list2 = ConfigList()
            m2:set("k", list2.element)
            m2:get("k"):get_list():append(ConfigValue("q").element)
            add("alias2", m2:get("k"):get_list().size, m2:get("k"):get_obj().size)
            add("el", m.element.type)
            return list_out .. ";" .. J("map", table.unpack(parts))
            "##,
        )
        .unwrap();
    assert_eq!(
        value,
        "list|type=kList|size=0|empty=true|app_raw=ERR|app_el=true|size2=1|ins_el=true|at0=b|at1=a|vat1=a|oob=nil,nil|neg=nil,nil|i0type=kScalar|i0empty=false|gobj=kScalar|gval=b|setat=true|size5=5|hole=nil,b|resize=true|size3=2|clear=true|size4=0|empty2=true|el=kList|alias=1|l2at=false;\
map|type=kMap|size=0|empty=true|keys0=[]|set_raw=ERR|set_b=true|set_a=true|size2=2|empty2=false|keys=[a,b]|has=true,false|get_missing=nil,nil|get_a=kScalar|nil|1|1|get_a_obj=kScalar|alias=nil|22|set_nil=ERR|nil|false|2|clr=true|size3=0|empty3=true|alias2=1|1|el=kMap"
    );
}

// W3.4：Config 路径读写（`/@n`、`@next`、`@before`、`@after`、`@last`）、
// copy-on-write、类型判断与 `set_*` 冲突语义对齐 C++ `ConfigData`。
#[test]
fn config_paths_and_copy_on_write_match_cpp() {
    let lua = LuaRuntime::new();
    let value = lua
        .eval_text(
            r##"
            local function J(...)
              local n = select("#", ...)
              local parts = {}
              for i = 1, n do parts[i] = tostring((select(i, ...))) end
              return table.concat(parts, "|")
            end
            local function safe(fn)
              local ok, r = pcall(fn)
              if ok then return tostring(r) end
              return "ERR"
            end
            local c = Config()
            local parts = {}
            local function add(label, ...) parts[#parts + 1] = label .. "=" .. J(...) end
            add("sab", c:set_string("a/b", "x"))
            add("sai", c:set_int("a/i", -7))
            add("sad", c:set_double("a/d", 2.5))
            add("sat", c:set_bool("a/t", true))
            add("sf", c:set_bool("a/f", false))
            add("read", c:get_string("a/b"), c:get_int("a/i"), c:get_double("a/d"),
              c:get_bool("a/t"), c:get_bool("a/f"), tostring(c:get_int("a/d")),
              tostring(c:get_bool("a/b")))
            add("types", c:is_map("a"), c:is_value("a/b"), c:is_list("a/i"), c:is_null("a/b"))
            add("conflict", c:set_string("a/b/c", "y"), tostring(c:get_string("a/b")))
            add("setv", c:set_value("a/v", ConfigValue("vv")))
            add("setv_err", safe(function() return c:set_value("a/v2", ConfigValue("vv").element) end))
            add("seti", c:set_item("a/it", ConfigValue("ii").element))
            local l = ConfigList(); l:append(ConfigValue("0").element); l:append(ConfigValue("1").element)
            add("setl", c:set_list("a/l", l))
            local m = ConfigMap(); m:set("k", ConfigValue("mv").element)
            add("setm", c:set_map("a/m", m))
            add("listread", c:get_list_size("a/l"), c:get_string("a/l/@0"), c:get_string("a/l/@1"),
              c:is_list("a/l"), c:is_map("a/m"), c:get_string("a/m/k"),
              c:get_string("a/it"), tostring(c:get_list("a/m")))
            add("l0", c:set_int("a/l/@0", 5))
            add("lnext", c:set_string("a/l/@next", "end"))
            add("lbef", c:set_string("a/l/@before 1", "bef"))
            add("laft", c:set_string("a/l/@after 0", "aft"))
            add("llast", c:set_string("a/l/@last", "last"))
            add("lafterlast", c:set_string("a/l/@after last", "alast"))
            add("items", c:get_list_size("a/l"), c:get_string("a/l/@0"), c:get_string("a/l/@1"),
              c:get_string("a/l/@2"), c:get_string("a/l/@3"), c:get_string("a/l/@4"),
              c:get_string("a/l/@5"), c:get_string("a/l/@6"))
            -- 已有列表句柄 vs 路径写：C++ COW 让旧句柄留在旧节点上。
            local lh = c:get_list("a/l")
            c:set_string("a/l/@0", "changed")
            add("cow", lh:get_value_at(0).value, c:get_string("a/l/@0"))
            lh:append(ConfigValue("tail").element)
            add("direct", c:get_list("a/l").size, c:get_list_size("a/l"),
              tostring(c:get_string("a/l/@next")), tostring(c:get_string("a/l/@6")))
            local c2 = Config()
            add("root", c2:set_item("", ConfigValue("rootval").element), c2:get_string(""))
            local c3 = Config()
            add("newlist", c3:set_string("arr/@0", "zero"), c3:is_list("arr"), c3:get_string("arr/@0"))
            local c4 = Config()
            add("newlist2", c4:set_string("arr/@next", "n"), c4:is_list("arr"), c4:get_string("arr/@0"))
            local c5 = Config()
            add("deep", c5:set_string("x/y/z/@0/a", "deep"), c5:is_map("x/y/z"),
              c5:is_list("x/y/z/@0"), c5:get_string("x/y/z/@0/a"))
            return J("cfg", table.unpack(parts))
            "##,
        )
        .unwrap();
    assert_eq!(
        value,
        "cfg|sab=true|sai=true|sad=true|sat=true|sf=true|read=x|-7|2.5|true|false|2|nil|types=true|true|false|false|conflict=false|x|setv=true|setv_err=ERR|seti=true|setl=true|setm=true|listread=2|0|1|true|true|mv|ii|nil|l0=true|lnext=true|lbef=true|laft=true|llast=true|lafterlast=true|items=6|5|aft|bef|1|last|alast|nil|cow=5|changed|direct=6|6|nil|nil|root=true|rootval|newlist=true|true|zero|newlist2=true|true|n|deep=true|false|false|deep"
    );
}

// W3.4：Config 文件加载/保存（对齐 C++ EmitYaml 输出格式、空文件/注释文件
// 按空文档加载）与 `schema.config` 写回引擎快照。
#[test]
fn config_files_and_engine_write_back_match_cpp() {
    let lua = LuaRuntime::new();
    let dir = std::env::temp_dir().join(format!("xime-config-rs-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let save = dir.join("save.yaml");
    let deep = dir.join("deep.yaml");
    let one = dir.join("one.yaml");
    let blank = dir.join("blank.yaml");
    let comment = dir.join("comment.yaml");
    let missing = dir.join("missing.yaml");
    let save_s = save.to_string_lossy().into_owned();
    let deep_s = deep.to_string_lossy().into_owned();
    let one_s = one.to_string_lossy().into_owned();
    let blank_s = blank.to_string_lossy().into_owned();
    let comment_s = comment.to_string_lossy().into_owned();
    let missing_s = missing.to_string_lossy().into_owned();
    std::fs::write(&blank, "").unwrap();
    std::fs::write(&comment, "# hi\n").unwrap();
    let script = format!(
        r##"
        local function J(...)
          local n = select("#", ...)
          local parts = {{}}
          for i = 1, n do parts[i] = tostring((select(i, ...))) end
          return table.concat(parts, "|")
        end
        local c = Config()
        c:set_string("schema/schema_id", "t")
        c:set_int("menu/page_size", 7)
        c:set_bool("flag", true)
        local l = ConfigList()
        l:append(ConfigValue("a").element); l:append(ConfigValue("b c").element)
        c:set_list("items", l)
        local m = ConfigMap(); m:set("k1", ConfigValue("v1").element); m:set("k2", ConfigValue("true").element)
        c:set_map("nested", m)
        c:set_string("multi", "line1\nline2")
        c:set_string("quoted", "a: b")
        local cdeep = Config()
        cdeep:set_string("a/b/c/d", "1")
        cdeep:set_string("a/b/e/@0", "x")
        local save1 = c:save_to_file("{save_s}")
        local save2 = cdeep:save_to_file("{deep_s}")
        local c2 = Config("{save_s}")
        local load = table.concat({{ tostring(save1), tostring(save2), c2:get_string("schema/schema_id"),
          c2:get_int("menu/page_size"), tostring(c2:get_bool("flag")), c2:get_string("items/@0"),
          c2:get_string("items/@1"), c2:get_string("nested/k1"), c2:get_string("multi"),
          c2:get_string("quoted"), c2:get_list_size("items") }}, "|")
        local c3 = Config()
        local load2 = table.concat({{ tostring(c3:load_from_file("{save_s}")),
          c3:get_int("menu/page_size"), tostring(c3:load_from_file("{missing_s}")),
          tostring(c3:get_int("menu/page_size")), tostring(c3:is_null("")) }}, "|")
        local c4 = Config("{missing_s}")
        local bad = tostring(c4:is_null("")) .. "|" .. tostring(c4:get_string("a"))
        local c5 = Config(); c5:set_string("only", "one")
        local save3 = c5:save_to_file("{one_s}")
        local b1 = Config(); local ba = b1:load_from_file("{blank_s}")
        local b2 = Config(); local bb = b2:load_from_file("{comment_s}")
        local b3 = Config("{blank_s}")
        local b4 = Config(); b4:set_string("x", "1"); b4:load_from_file("{blank_s}")
        local blank_out = table.concat({{ tostring(ba), tostring(b1:is_null("")), tostring(bb), tostring(b2:is_null("")),
          tostring(b3:is_null("")), tostring(b3:get_string("x")), tostring(b4:is_null("")),
          tostring(b4:get_string("x")) }}, "|")
        return "load|" .. load .. ";load2|" .. load2 .. ";bad|" .. bad
          .. ";save3|" .. tostring(save3) .. ";blank|" .. blank_out
        "##,
    );
    let value = lua
        .eval_text(&script)
        .unwrap_or_else(|error| panic!("lua error: {}", lua.error_text(&error)));
    assert_eq!(
        value,
        "load|true|true|t|7|true|a|b c|v1|line1\nline2\n|a: b|2;\
load2|true|7|false|nil|true;\
bad|true|nil;\
save3|true;\
blank|true|true|true|true|true|nil|true|nil"
    );
    assert_eq!(
        std::fs::read_to_string(&save).unwrap(),
        "flag: true\nitems:\n  - a\n  - \"b c\"\nmenu:\n  page_size: 7\nmulti: |\n  line1\n  line2\nnested:\n  k1: v1\n  k2: true\nquoted: \"a: b\"\nschema:\n  schema_id: t"
    );
    assert_eq!(
        std::fs::read_to_string(&deep).unwrap(),
        "a:\n  b:\n    c: {d: 1}\n    e: [x]"
    );
    assert_eq!(std::fs::read_to_string(&one).unwrap(), "only: one");
    assert_eq!(std::fs::read_to_string(&blank).unwrap(), "");
    let _ = std::fs::remove_dir_all(&dir);

    // schema.config 写回快照：只有写入后才返回 Some，取走后清空。
    let config = config::Config::from_yaml_str(
        "schema:\n  schema_id: t\nmenu:\n  page_size: 7\ntest:\n  suffix: \"~\"\n",
    )
    .unwrap();
    let lua = LuaRuntime::new();
    lua.set_schema_config(&config);
    assert_eq!(
        lua.eval_text("return __xime_config:get_string('test/suffix')")
            .unwrap(),
        "~"
    );
    assert_eq!(
        lua.eval_text("return __xime_config:get_int('menu/page_size')")
            .unwrap(),
        "7"
    );
    assert!(lua.take_schema_config_update().is_none());
    lua.eval(
        "__xime_config:set_string('test/suffix', '!'); __xime_config:set_int('menu/page_size', 9)",
    )
    .unwrap();
    let updated = lua.take_schema_config_update().unwrap();
    assert_eq!(updated.get_string("test/suffix").as_deref(), Some("!"));
    assert_eq!(updated.get_int("menu/page_size"), Some(9));
    assert!(lua.take_schema_config_update().is_none());
    lua.eval("__xime_config:set_item('', ConfigValue('root').element)")
        .unwrap();
    let updated = lua.take_schema_config_update().unwrap();
    assert_eq!(updated.get_string("").as_deref(), Some("root"));
}

// W3.6：ReverseDb / ReverseLookup 走真实部署路径（user 优先、shared 回退），
// lookup_stems 查询 `\x1fstem` 键；ReverseLookup 加载失败返回 nil 而
// ReverseDb 仍返回对象（lookup 恒空串）。
#[test]
fn reverse_db_and_lookup_match_cpp_paths() {
    let root = std::env::temp_dir().join(format!("xime-lua-w36-reverse-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let user = root.join("user");
    let shared = root.join("shared");
    std::fs::create_dir_all(&user).unwrap();
    std::fs::create_dir_all(&shared).unwrap();
    let syllabary = vec!["ni".to_string(), "hao".to_string(), "zhuang".to_string()];
    let entries = vec![
        storage::reverse::ReverseEntry::new("你", 0, 1.0),
        storage::reverse::ReverseEntry::new("好", 1, 1.0),
        storage::reverse::ReverseEntry::new("庄", 2, 1.0),
    ];
    let mut stems = std::collections::BTreeMap::new();
    stems.insert(
        "你好".to_string(),
        ["ni", "hao"]
            .iter()
            .map(|part| part.to_string())
            .collect::<std::collections::BTreeSet<_>>(),
    );
    let db = storage::reverse::ReverseDb::build(&syllabary, &entries, &stems, 0).unwrap();
    db.save(user.join("alpha.reverse.bin")).unwrap();
    db.save(shared.join("beta.reverse.bin")).unwrap();

    let lua = LuaRuntime::new();
    lua.configure_search_paths(&user, &shared);
    let value = lua
        .eval_text(
            r#"
            local rl = ReverseLookup("alpha")
            local rls = ReverseLookup("beta")
            local missing = ReverseLookup("gamma")
            local direct_shared = ReverseDb("beta.reverse.bin")
            local direct_missing = ReverseDb("nope.reverse.bin")
            return table.concat({
              tostring(rl ~= nil), tostring(rls ~= nil), tostring(missing == nil),
              rl:lookup("你"), rl:lookup("无"), rl:lookup_stems("你好"),
              rls:lookup("好"), rls:lookup_stems("无"),
              tostring(direct_shared ~= nil), direct_shared:lookup("好"),
              tostring(direct_missing ~= nil), direct_missing:lookup("你"),
              direct_missing:lookup_stems("你"),
            }, "|")
            "#,
        )
        .unwrap();
    assert_eq!(value, "true|true|true|ni||hao ni|hao||true|hao|true||");
    let _ = std::fs::remove_dir_all(&root);
}

fn copy_opencc_fixtures(target: &std::path::Path) {
    std::fs::create_dir_all(target).unwrap();
    let source =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tools/oracle-fixtures/opencc");
    for entry in std::fs::read_dir(source).unwrap() {
        let entry = entry.unwrap();
        if entry.path().is_file() {
            std::fs::copy(entry.path(), target.join(entry.file_name())).unwrap();
        }
    }
}

// W3.6：Opencc 仅按 `user_data_dir/opencc` → `shared_data_dir/opencc`
// 加载（失败 nil，不回退内置配置）；convert_text 未变化返回原串；
// convert_word 返回数组或 nil；random_convert_text 返回随机形式。
#[test]
fn opencc_global_matches_cpp_paths_and_methods() {
    let root = std::env::temp_dir().join(format!("xime-lua-w36-opencc-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let user = root.join("user");
    let shared = root.join("shared");
    std::fs::create_dir_all(&user).unwrap();
    copy_opencc_fixtures(&shared.join("opencc"));

    let lua = LuaRuntime::new();
    lua.configure_search_paths(&user, &shared);
    let value = lua
        .eval_text(
            r#"
            local cc = Opencc("s2t.json")
            local alias = OpenCC("s2t.json")
            local missing = Opencc("missing.json")
            local converted = cc:convert("汉语")
            local unchanged = cc:convert_text("abc")
            local forms = cc:convert_word("汉")
            local no_forms = cc:convert_word("zzz")
            local random = cc:random_convert_text("汉语")
            return table.concat({
              tostring(cc ~= nil), tostring(alias ~= nil), tostring(missing == nil),
              converted, unchanged,
              tostring(type(forms) == "table"), forms and tostring(#forms) or "nil",
              forms and forms[1] or "",
              tostring(no_forms == nil), random,
            }, "|")
            "#,
        )
        .unwrap();
    assert_eq!(value, "true|true|true|漢語|abc|true|1|漢|true|漢語");
    let _ = std::fs::remove_dir_all(&root);
}

// W3.6：Regex 非法 pattern 记录并抛错；find 为 regex_search 首匹配文本，
// is_match 为 regex_match 整串语义。
#[test]
fn regex_global_matches_boost_semantics_and_errors() {
    let lua = LuaRuntime::new();
    let value = lua
        .eval_text(
            r#"
            local r = Regex("[a-z]+")
            local full = Regex("a+")
            local ok, err = pcall(Regex, "[")
            return table.concat({
              r:find("123abc456"), r:match("xxb"),
              tostring(full:is_match("aaa")), tostring(full:is_match("baa")),
              tostring(full:find("123") == nil),
              tostring(ok), tostring(err ~= nil),
            }, "|")
            "#,
        )
        .unwrap();
    assert_eq!(value, "abc|xxb|true|false|true|false|true");
}

// W3.6：LevelDb UserDb 真实生命周期：构造未加载、open/close、元数据、
// disable/enable 只改标志、query("\1") 元数据键去前缀、持久化与删除。
#[test]
fn userdb_lifecycle_matches_cpp_semantics() {
    let root = std::env::temp_dir().join(format!("xime-lua-w36-userdb-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let lua = LuaRuntime::new();
    lua.configure_search_paths(&root, &root);
    let value = lua
        .eval_text(
            r#"
            local missing_name = pcall(UserDb, nil, "userdb")
            local missing_class = pcall(UserDb, "x")
            local unknown = UserDb("x", "no_such_class")
            local db = UserDb("ledger", "userdb")
            local before = table.concat({
              tostring(db ~= nil), db.name, tostring(db:loaded()), tostring(db._loaded),
              tostring(db.read_only), tostring(db.disabled),
              db.file_name:sub(-#".userdb"),
            }, ",")
            local open_first = db:open()
            local open_again = db:open()
            local update = db:update("k", "v")
            local fetch = db:fetch("k")
            local meta = {}
            for k, v in db:query("\1"):iter() do
              meta[#meta + 1] = k .. "=" .. v
            end
            table.sort(meta)
            local meta_text = table.concat(meta, ",")
            local disabled_ret = db:disable()
            local disabled_text = tostring(disabled_ret) .. ":" .. tostring(db.disabled)
            local update_disabled = db:update("k2", "v2")
            db:enable()
            local close = db:close()
            local after_close = db:loaded()
            local closed_update = db:update("k", "x")
            local reopen = db:open()
            local persisted = db:fetch("k")
            local erase = db:erase("k")
            local erased_missing = db:fetch("k") == nil
            local close2 = db:close()
            return table.concat({
              tostring(missing_name), tostring(missing_class), tostring(unknown == nil),
              before, tostring(open_first), tostring(open_again), tostring(update), fetch,
              meta_text, disabled_text, tostring(update_disabled), tostring(close),
              tostring(after_close), tostring(closed_update), tostring(reopen), persisted,
              tostring(erase), tostring(erased_missing), tostring(close2),
            }, "|")
            "#,
        )
        .unwrap();
    assert_eq!(
        value,
        "false|false|true|true,ledger,false,false,false,false,.userdb|true|false|true|v|\
/db_name=ledger,/db_type=userdb,/rime_version=1.18.0|nil:true|true|true|false|false|true|v|\
true|true|true"
    );

    // 只读打开：读取成功但 update 拒绝；缺失库只读打开失败，且 C++ 中
    // read_only 置 true 后保持；随后 open 恢复并创建。
    let readonly = lua
        .eval_text(
            r#"
            local db = LevelDb("ledger")
            local open = db:open_read_only()
            local ro = db.read_only
            local update = db:update("k", "changed")
            local fetch = db:fetch("k2")
            local close = db:close()
            local ro_closed = db.read_only
            local absent = LevelDb("absent_db")
            local absent_open = absent:open_read_only()
            local absent_ro = absent.read_only
            local absent_loaded = absent:loaded()
            local absent_close = absent:close()
            local absent_create = absent:open()
            local absent_update = absent:update("a", "b")
            local absent_close2 = absent:close()
            return table.concat({
              tostring(open), tostring(ro), tostring(update), fetch, tostring(close),
              tostring(ro_closed), tostring(absent_open), tostring(absent_ro),
              tostring(absent_loaded), tostring(absent_close), tostring(absent_create),
              tostring(absent_update), tostring(absent_close2),
            }, "|")
            "#,
        )
        .unwrap();
    assert_eq!(
        readonly,
        "true|true|false|v2|true|false|false|true|false|false|true|true|true"
    );
    let _ = std::fs::remove_dir_all(&root);
}

// W3.6：TableDb / plain_userdb 文本格式、加载时补 code 尾空格怪癖、
// DbAccessor 的 reset/jump/iter（iter 返回 next_func + self）。
// 同时验证 user 路径缺失时回退 shared 路径。
#[test]
fn tabledb_plain_userdb_format_matches_cpp() {
    let root = std::env::temp_dir().join(format!("xime-lua-w36-tabledb-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let user = root.join("user");
    let shared = root.join("shared");
    std::fs::create_dir_all(&user).unwrap();
    std::fs::create_dir_all(&shared).unwrap();
    std::fs::write(
        shared.join("fallback.userdb.txt"),
        "# Rime user dictionary\n#@/db_name\tfallback\n#@/db_type\tuserdb\n#@/rime_version\t1.18.0\nni \t你\tc=1 d=0 t=1\n",
    )
    .unwrap();
    let lua = LuaRuntime::new();
    lua.configure_search_paths(&user, &shared);
    let value = lua
        .eval_text(
            r#"
            local db = TableDb("plain")
            local file_suffix = db.file_name:sub(-#".userdb.txt")
            local open = db:open()
            local update1 = db:update("ni \t你", "c=1 d=0.5 t=2")
            local update2 = db:update("hao\t好", "")
            local rows = {}
            for k, v in db:query("ni"):iter() do rows[#rows + 1] = k .. "=" .. v end
            local acc = db:query("")
            local all = {}
            for k, v in acc:iter() do all[#all + 1] = k .. "=" .. v end
            local reset_after_end = acc:reset()
            local next_fn, state = acc:iter()
            local first_key, first_value = next_fn(state, nil)
            local jump_ok = acc:jump("hao")
            local jump_key = acc:iter()(acc, nil)
            local jump_out = acc:jump("zzz")
            local close = db:close()
            local second = TableDb("plain")
            local open2 = second:open()
            local reloaded = second:fetch("hao \t好")
            local old_key_missing = second:fetch("hao\t好") == nil
            second:close()
            local shared_db = TableDb("fallback")
            local shared_open = shared_db:open()
            local shared_value = shared_db:fetch("ni \t你")
            local shared_file = shared_db.file_name:find("/shared/", 1, true) ~= nil
            shared_db:close()
            return table.concat({
              file_suffix, tostring(open), tostring(update1), tostring(update2),
              rows[1] or "nil", table.concat(all, ","), tostring(reset_after_end),
              tostring(first_key), jump_key or "nil", tostring(jump_ok), tostring(jump_out),
              tostring(close), tostring(open2), tostring(reloaded == ""),
              tostring(old_key_missing), tostring(shared_open), shared_value,
              tostring(shared_file),
            }, "|")
            "#,
        )
        .unwrap();
    assert_eq!(
        value,
        ".userdb.txt|true|true|true|ni \t你=c=1 d=0.5 t=2|\
hao\t好=,ni \t你=c=1 d=0.5 t=2|true|hao\t好|hao\t好|true|false|true|true|true|true|\
true|c=1 d=0 t=1|true"
    );
    let content = std::fs::read_to_string(user.join("plain.userdb.txt")).unwrap();
    assert_eq!(
        content,
        "# Rime user dictionary\n#@/db_name\tplain\n#@/db_type\tuserdb\n\
#@/rime_version\t1.18.0\nhao\t好\t\nni \t你\tc=1 d=0.5 t=2\n"
    );
    let _ = std::fs::remove_dir_all(&root);
}

// W3.7：真实 inert 惰性翻译协程（构造预取首个，后续按需推进）。
#[test]
fn lua_translator_is_lazy_and_prefetches_first_candidate() {
    use engine::segmentation::Segmentation;
    use engine::translator::Translator;
    use plugin_lua::LuaTranslator;
    use std::sync::{Arc, Mutex};

    let dir = std::env::temp_dir().join(format!("xime-lua-lazy-tr-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("lazy_tr.lua"),
        r#"
local M = {}
function M.func(input, seg, env)
  __step = (__step or 0) + 1
  yield(Candidate("lazy", 0, 1, "one", ""))
  __step = (__step or 0) + 1
  yield(Candidate("lazy", 0, 1, "two", ""))
end
return M
"#,
    )
    .unwrap();
    let runtime = Arc::new(Mutex::new(LuaRuntime::new()));
    runtime
        .lock()
        .unwrap()
        .add_package_path(&dir.to_string_lossy());
    let mut translator = LuaTranslator::new(runtime.clone(), "lazy_tr");
    let mut segmentation = Segmentation::default();
    segmentation.reset("a");
    let mut translation = translator
        .translate("a", &segmentation)
        .expect("translation");
    assert_eq!(
        runtime
            .lock()
            .unwrap()
            .eval_text("return tostring(__step)")
            .unwrap(),
        "1"
    );
    assert_eq!(translation.peek().unwrap().text(), "one");
    assert_eq!(
        runtime
            .lock()
            .unwrap()
            .eval_text("return tostring(__step)")
            .unwrap(),
        "1"
    );
    assert!(translation.next());
    assert_eq!(translation.peek().unwrap().text(), "two");
    assert_eq!(
        runtime
            .lock()
            .unwrap()
            .eval_text("return tostring(__step)")
            .unwrap(),
        "2"
    );
    assert!(translation.next());
    assert!(translation.peek().is_none());
    assert!(translation.exhausted());
    drop(translation);
    drop(translator);
    let _ = std::fs::remove_dir_all(dir);
}

// W3.7：filter 三参数 CandidateList、全字段候选保留与真实惰性拉取。
#[test]
fn lua_filter_preserves_phrase_fields_and_receives_candidate_list() {
    use engine::candidate::{PhraseCandidate, PhraseEntry, StaticSpansSyllabifier};
    use engine::spans::Spans;
    use engine::translation::FifoTranslation;
    use plugin_lua::LuaFilter;
    use std::sync::{Arc, Mutex};

    let dir = std::env::temp_dir().join(format!("xime-lua-full-filter-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("full_filter.lua"),
        r#"
local M = {}
function M.func(input, env, cands)
  assert(cands ~= nil)
  __third_arg = cands.__xime_candidate_list == true
  for cand in input:iter() do
    local p = cand:to_phrase()
    p.comment = "X" .. cand.comment
    p.preedit = "PRE"
    __input_quality = cand.quality
    __input_start = cand.start
    yield(cand)
  end
end
return M
"#,
    )
    .unwrap();
    let runtime = Arc::new(Mutex::new(LuaRuntime::new()));
    runtime
        .lock()
        .unwrap()
        .add_package_path(&dir.to_string_lossy());
    let mut filter = LuaFilter::new(runtime.clone(), "full_filter");
    let mut source = FifoTranslation::new();
    let phrase = PhraseCandidate::new(
        "phrase",
        0,
        5,
        PhraseEntry {
            text: "你好".to_string(),
            comment: "orig".to_string(),
            weight: -14.5,
            quality_len: 1.25,
            commit_count: 3,
            custom_code: "cc".to_string(),
            remaining_code_length: 2,
            matching_code_size: 1,
            code: vec![16, 21],
            ..PhraseEntry::default()
        },
    )
    .with_quality(0.75)
    .with_code_string("ni hao")
    .with_syllabifier(Arc::new(StaticSpansSyllabifier::new(Spans::from_spans(&[
        (0, 5),
    ]))));
    source.append(Arc::new(phrase));
    let mut filtered = filter.apply(Box::new(source), &mut Vec::new());
    let candidate = filtered.peek().expect("candidate");
    let preserved = candidate
        .as_any()
        .downcast_ref::<PhraseCandidate>()
        .expect("phrase kind preserved");
    assert_eq!(preserved.entry().text, "你好");
    assert_eq!(preserved.entry().comment, "Xorig");
    assert_eq!(preserved.entry().preedit, "PRE");
    assert_eq!(preserved.entry().code, vec![16, 21]);
    assert_eq!(preserved.entry().weight, -14.5);
    assert_eq!(preserved.entry().quality_len, 1.25);
    assert_eq!(preserved.entry().commit_count, 3);
    assert_eq!(preserved.entry().custom_code, "cc");
    assert_eq!(preserved.entry().remaining_code_length, 2);
    assert_eq!(preserved.entry().matching_code_size, 1);
    assert_eq!(preserved.quality(), 0.75);
    assert_eq!(preserved.code(), Some("ni hao"));
    assert_eq!(
        preserved.spans().vertices(),
        Spans::from_spans(&[(0, 5)]).vertices()
    );
    assert_eq!(
        runtime
            .lock()
            .unwrap()
            .eval_text("return tostring(__third_arg) .. ':' .. tostring(__input_quality) .. ':' .. tostring(__input_start)")
            .unwrap(),
        "true:0.75:0"
    );
    assert!(filtered.next());
    assert!(filtered.peek().is_none());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn lua_filter_is_lazy_when_script_ignores_input() {
    use engine::candidate::{CandidatePtr, SimpleCandidate};
    use engine::translation::{FifoTranslation, Translation};
    use plugin_lua::LuaFilter;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::{Arc, Mutex};

    struct CountingTranslation {
        inner: FifoTranslation,
        peeks: Arc<AtomicUsize>,
        nexts: Arc<AtomicUsize>,
    }
    impl Translation for CountingTranslation {
        fn next(&mut self) -> bool {
            self.nexts.fetch_add(1, Ordering::Relaxed);
            self.inner.next()
        }
        fn peek(&mut self) -> Option<CandidatePtr> {
            self.peeks.fetch_add(1, Ordering::Relaxed);
            self.inner.peek()
        }
        fn exhausted(&self) -> bool {
            self.inner.exhausted()
        }
        fn set_exhausted(&mut self, exhausted: bool) {
            self.inner.set_exhausted(exhausted);
        }
    }

    let dir = std::env::temp_dir().join(format!("xime-lua-lazy-filter-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("lazy_filter.lua"),
        r#"
local M = {}
function M.func(input, env, cands)
  yield(Candidate("lazy", 0, 1, "constant", ""))
end
return M
"#,
    )
    .unwrap();
    let runtime = Arc::new(Mutex::new(LuaRuntime::new()));
    runtime
        .lock()
        .unwrap()
        .add_package_path(&dir.to_string_lossy());
    let mut filter = LuaFilter::new(runtime, "lazy_filter");
    let peeks = Arc::new(AtomicUsize::new(0));
    let nexts = Arc::new(AtomicUsize::new(0));
    let mut inner = FifoTranslation::new();
    for text in ["a", "b", "c"] {
        inner.append(Arc::new(SimpleCandidate::new("table", 0, 1, text)) as CandidatePtr);
    }
    let source = CountingTranslation {
        inner,
        peeks: peeks.clone(),
        nexts: nexts.clone(),
    };
    let mut filtered = filter.apply(Box::new(source), &mut Vec::new());
    assert_eq!(filtered.peek().unwrap().text(), "constant");
    assert_eq!(peeks.load(Ordering::Relaxed), 0);
    assert_eq!(nexts.load(Ordering::Relaxed), 0);
    assert!(filtered.next());
    assert!(filtered.peek().is_none());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn lua_components_have_independent_env_fini_and_init_errors_visible() {
    use engine::translation::FifoTranslation;
    use plugin_lua::LuaFilter;
    use std::sync::{Arc, Mutex};

    let dir = std::env::temp_dir().join(format!("xime-lua-lifecycle-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("lifecycle.lua"),
        r#"
local M = {}
function M.init(env)
  env.n = 0
  __inits = (__inits or 0) + 1
end
function M.fini(env)
  __finis = (__finis or 0) + 1
end
function M.func(input, env, cands)
  env.n = env.n + 1
  yield(Candidate("life", 0, 1, tostring(env.n), ""))
end
return M
"#,
    )
    .unwrap();
    std::fs::write(
        dir.join("bad_init.lua"),
        r#"
local M = {}
function M.init(env) error("boom-init") end
function M.func(input, env) end
return M
"#,
    )
    .unwrap();
    let runtime = Arc::new(Mutex::new(LuaRuntime::new()));
    {
        let locked = runtime.lock().unwrap();
        locked.add_package_path(&dir.to_string_lossy());
        locked
            .eval(
                r#"
                __errors = {}
                log.error = function(s) __errors[#__errors + 1] = tostring(s) end
                return true
                "#,
            )
            .unwrap();
        locked.init_component("bad_init");
        locked.init_component("definitely_missing_module_xyz");
    }
    {
        let mut first = LuaFilter::new(runtime.clone(), "lifecycle");
        let mut second = LuaFilter::new(runtime.clone(), "lifecycle");
        let mut out1 = first.apply(Box::new(FifoTranslation::new()), &mut Vec::new());
        let mut out2 = second.apply(Box::new(FifoTranslation::new()), &mut Vec::new());
        assert_eq!(out1.peek().unwrap().text(), "1");
        assert_eq!(out2.peek().unwrap().text(), "1");
        drop(out1);
        drop(out2);
        drop(first);
        drop(second);
    }
    let value = runtime
        .lock()
        .unwrap()
        .eval_text(
            r#"
            local errors = table.concat(__errors, "\n")
            return tostring(__inits) .. ":" .. tostring(__finis) .. ":" ..
              tostring(errors:find("Lua Compoment of initialize  error:", 1, true) ~= nil) .. ":" ..
              tostring(errors:find("boom-init", 1, true) ~= nil) .. ":" ..
              tostring(errors:find("Lua Compoment of autoload error:", 1, true) ~= nil) .. ":" ..
              tostring(errors:find("func type error expect function", 1, true) ~= nil)
            "#,
        )
        .unwrap();
    assert_eq!(value, "2:2:true:true:true:true");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn lua_filter_rejects_non_candidate_yield_and_memorize_gets_real_elements() {
    use engine::candidate::PhraseEntry;
    use engine::translation::FifoTranslation;
    use plugin_lua::LuaFilter;
    use std::sync::{Arc, Mutex};

    let dir = std::env::temp_dir().join(format!("xime-lua-badyield-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("bad_yield.lua"),
        r#"
local M = {}
function M.func(input, env)
  yield({ type = "lua", text = "bad" })
end
return M
"#,
    )
    .unwrap();
    let runtime = Arc::new(Mutex::new(LuaRuntime::new()));
    runtime
        .lock()
        .unwrap()
        .add_package_path(&dir.to_string_lossy());
    let mut filter = LuaFilter::new(runtime.clone(), "bad_yield");
    let mut filtered = filter.apply(Box::new(FifoTranslation::new()), &mut Vec::new());
    assert!(filtered.peek().is_none());

    let locked = runtime.lock().unwrap();
    locked
        .eval(
            r#"
            local mem = Memory(nil, nil)
            mem:memorize(function(ce)
              local entries = ce:get()
              __memo = tostring(#entries) .. "|" .. entries[1].text .. "|" ..
                entries[1].comment .. "|" .. entries[1].code:print() .. "|" ..
                entries[1].weight
            end)
            return true
            "#,
        )
        .unwrap();
    locked.run_memorize_with_entries(
        "你好",
        &[
            PhraseEntry {
                text: "你".to_string(),
                comment: "c1".to_string(),
                code: vec![3, 4],
                weight: -1.5,
                ..PhraseEntry::default()
            },
            PhraseEntry {
                text: "好".to_string(),
                code: vec![5],
                ..PhraseEntry::default()
            },
        ],
    );
    assert_eq!(
        locked.eval_text("return __memo").unwrap(),
        "2|你|c1|3,4|-1.5"
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn sync_context_lazy_menu_reads_deep_candidates() {
    use std::cell::RefCell;
    use std::sync::Arc;

    use engine::candidate::SimpleCandidate;
    use engine::segmentation::Segment;
    use engine::translation::FifoTranslation;

    let lua = LuaRuntime::new();
    lua.eval("__xime_make_env('g')").unwrap();
    let mut ctx = engine::context::Context::new();
    ctx.set_input("g");
    let mut menu = engine::menu::Menu::new();
    let mut translation = FifoTranslation::new();
    for i in 0..500 {
        translation.append(Arc::new(
            SimpleCandidate::new("table", 0, 1, format!("字{i}")).with_comment("c"),
        ));
    }
    menu.add_translation(Box::new(translation));
    menu.prepare(500);
    ctx.composition_mut().segments_mut().push(Segment {
        start: 0,
        end: 1,
        length: 1,
        menu: Some(RefCell::new(menu)),
        ..Segment::default()
    });
    lua.sync_context(&ctx);
    let text = lua
        .eval_text(
            r#"
            local m = __xime_last_env.engine.context.composition:back().menu
            local deep = m:get_candidate_at(499)
            return tostring(m:candidate_count()) .. "|" .. tostring(deep.text) .. "|" ..
              tostring(deep.comment) .. "|" .. tostring(m:get_candidate_at(500) == nil) .. "|" ..
              tostring(m:empty()) .. "|" .. tostring(m:get_selected_candidate().text)
            "#,
        )
        .unwrap();
    assert_eq!(text, "500|字499|c|true|false|字0");

    // 快照按 runtime 覆盖：下一轮 sync 后不再保留上一轮的候选。
    let mut ctx2 = engine::context::Context::new();
    ctx2.set_input("g");
    let mut menu2 = engine::menu::Menu::new();
    let mut t2 = FifoTranslation::new();
    t2.append(Arc::new(SimpleCandidate::new("table", 0, 1, "新字")));
    menu2.add_translation(Box::new(t2));
    menu2.prepare(1);
    ctx2.composition_mut().segments_mut().push(Segment {
        start: 0,
        end: 1,
        length: 1,
        menu: Some(RefCell::new(menu2)),
        ..Segment::default()
    });
    lua.sync_context(&ctx2);
    assert_eq!(
        lua.eval_text(
            "local m = __xime_last_env.engine.context.composition:back().menu \
             return tostring(m:candidate_count()) .. '|' .. m:get_candidate_at(0).text"
        )
        .unwrap(),
        "1|新字"
    );
}
