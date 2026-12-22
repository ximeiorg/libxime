use std::sync::Arc;

use plugin_lua::LuaRuntime;

fn component_fixture() -> LuaRuntime {
    let dir = std::env::temp_dir().join(format!("xime-component-compat-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let dict_yaml = dir.join("test.dict.yaml");
    std::fs::write(
        &dict_yaml,
        "---\nname: test\nversion: \"1\"\nsort: original\n...\n你\tni\t10\n好\thao\t10\n",
    )
    .unwrap();
    let table = dir.join("test.table.bin");
    let prism = dir.join("test.prism.bin");
    dict::dictionary::DictCompiler::compile(&[&dict_yaml], &table, &prism).unwrap();
    let dictionary = dict::dictionary::Dictionary::open(&table, &prism).unwrap();
    let lua = LuaRuntime::new();
    let config = config::Config::from_yaml_str(
        "schema:\n  schema_id: xime\ntranslator:\n  dictionary: test\n",
    )
    .unwrap();
    lua.set_schema_config(&config);
    lua.set_dictionary_named(Arc::new(dictionary), "test", None, "test");
    let _ = std::fs::remove_dir_all(&dir);
    lua
}

#[test]
fn component_bridge_matches_sample_surface() {
    let lua = component_fixture();
    let result = lua.eval_text(
        r#"
        local env = __xime_make_env("ni")
        local ctx = env.engine.context

        local speller = Component.Processor(env.engine, "", "speller")
        assert(speller and speller.name_space == "")
        assert(speller:process_key_event(KeyEvent("a")) == 1)
        assert(ctx.input == "nia", ctx.input)
        assert(Component.Processor(env.engine, "", "express_editor") ~= nil)

        local seg = Component.Segmentor(env.engine, "", "abc_segmentor")
        assert(seg and seg:proceed(ctx.composition) == true)

        local filter = Component.Filter(env.engine, "", "single_char_filter")
        assert(filter and filter:applies_to_segment(Segment(0, 2)))
        local input = Translation(function()
          yield(Candidate("phrase", 0, 2, "你好", ""))
          yield(Candidate("phrase", 0, 1, "你", ""))
        end)
        local ordered = {}
        for cand in filter:apply(input):iter() do ordered[#ordered + 1] = cand.text end
        assert(table.concat(ordered, ",") == "你,你好", table.concat(ordered, ","))

        local tr = Component.Translator(env.engine, "translator", "script_translator")
        assert(tr.name_space == "translator" and tr.lang_name == "test")
        local first
        for cand in tr:query("ni", Segment(0, 2)):iter() do
          first = cand.text
          break
        end
        assert(first == "你", tostring(first))

        local schema = Schema("xime")
        local scoped = Component.ScriptTranslator(env.engine, schema, "translator", "script_translator")
        assert(scoped ~= nil)
        local table_tr = Component.TableTranslator(env.engine, "translator", "table_translator")
        table_tr.spelling_hints = 7
        assert(table_tr.spelling_hints == 7)
        assert(table_tr:set_memorize_callback(function() end))
        assert(table_tr:start_session() and table_tr:finish_session() and table_tr:discard_session())
        assert(table_tr:disconnect())

        local sw = Switcher(env.engine)
        assert(sw.user_config ~= nil and sw:is_auto_save("x") == true)
        assert(sw:select_next_schema() == nil)

        ctx.commit_history:push("phrase", "你")
        local last
        for it, record in ctx.commit_history:iter() do
          last = record
          break
        end
        assert(last and last.type == "phrase" and last.text == "你")

        local missing = Component.Processor(env.engine, "", "not_a_processor")
        assert(missing == nil)
        return "ok"
        "#,
    );
    assert_eq!(result.unwrap(), "ok");
}

#[test]
fn context_panel_property_and_notifier_surface_matches_user_predict() {
    let lua = LuaRuntime::new();
    let result = lua
        .eval_text(
            r#"
            local env = __xime_make_env("")
            local ctx = env.engine.context
            assert(ctx:get_property("wanxiang.user_predict.session") == "")
            ctx:set_property("wanxiang.user_predict.session", "1")
            assert(ctx:get_property("wanxiang.user_predict.session") == "1")
            ctx.composition.segments = {}
            assert(ctx.composition:empty())

            local seg = Segment(0, 0)
            seg.tags = { placeholder = true, prediction = true, wanxiang_predict = true }
            assert(ctx.composition:toSegmentation():add_segment(seg))
            assert(not ctx.composition:empty())
            assert(ctx.composition:back():has_tag("wanxiang_predict"))

            ctx.commit_history:push("phrase", "你")
            local record = ctx.commit_history:back()
            assert(record.type == "phrase" and record.text == "你")

            local conn = ctx.update_notifier:connect(function() error("callback-boom") end, 0)
            assert(conn and conn.disconnect)
            __xime_captured_errors = {}
            log.error = function(message)
              __xime_captured_errors[#__xime_captured_errors + 1] = tostring(message)
            end
            __xime_fire_update()
            local captured = table.concat(__xime_captured_errors, "\n")
            assert(captured:find("callback-boom", 1, true), captured)
            assert(captured:find("Context::Notifier error", 1, true), captured)
            conn:disconnect()
            return "ok"
            "#,
        )
        .unwrap_or_else(|error| panic!("lua error: {}", lua.error_text(&error)));
    assert_eq!(result, "ok");
}
