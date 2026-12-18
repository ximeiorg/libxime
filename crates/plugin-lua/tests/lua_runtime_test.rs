use engine::filter::Filter;
use plugin_lua::{LuaCandidate, LuaRuntime};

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
        mem:memorize(function(entry) __xime_last_memorized = entry.text end)
        "#,
    )
    .unwrap();
    lua.run_memorize("你好");
    assert_eq!(
        lua.eval_text("return __xime_last_memorized").unwrap(),
        "你好"
    );
}

#[test]
fn reverse_lookup_returns_empty_without_database() {
    let lua = LuaRuntime::new();
    let value = lua
        .eval_text(
            r#"
            local db = ReverseLookup("missing")
            return db:lookup("你")
            "#,
        )
        .unwrap();
    assert_eq!(value, "");
}

#[test]
fn memory_exposes_user_dictionary_facade() {
    let lua = LuaRuntime::new();
    let value = lua
        .eval_text(
            r#"
            local mem = Memory(nil, nil)
            local ud = mem.user_dict
            return tostring(ud:loaded()) .. ":" .. ud:name()
            "#,
        )
        .unwrap();
    assert_eq!(value, "true:");
}

#[test]
fn spans_accumulate_vertices() {
    let lua = LuaRuntime::new();
    let value = lua
        .eval_text(
            r#"
            local spans = Spans()
            spans:add(0, 2)
            spans:add(2, 4)
            local out = {}
            for span in spans:iter() do
              out[#out + 1] = span.start .. ":" .. span._end
            end
            return spans:count() .. "|" .. table.concat(out, ",")
            "#,
        )
        .unwrap();
    assert_eq!(value, "2|0:2,2:4");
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
    let lua = LuaRuntime::new();
    let value = lua
        .eval_text(
            r#"
            local mem = Memory(nil, nil, "ns")
            return tostring(mem:lang_name()) .. ":" .. #mem.dict:lookup_words("ni", false)
            "#,
        )
        .unwrap();
    assert_eq!(value, "ns:0");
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
        local sentence = Candidate("sentence", 0, 2, "你好", "")
        sentence.word_lengths = { 1, 1 }
        __xime_to_sentence = sentence:to_sentence() == sentence
        __xime_simple_sentence = original:to_sentence() == nil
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
        lua.eval_text("return tostring(__xime_to_sentence)")
            .unwrap(),
        "true"
    );
    assert_eq!(
        lua.eval_text("return tostring(__xime_simple_sentence)")
            .unwrap(),
        "true"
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
