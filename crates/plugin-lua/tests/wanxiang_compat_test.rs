//! W3.9 万象 Lua 兼容清单与真实脚本回归。
//!
//! 需要 `WANXIANG_LUA` 指向 `rime-wanxiang-base/lua`（或包含 `lua/` 的
//! 根目录）；常规测试在未设置环境变量时跳过。

use std::path::{Path, PathBuf};

use plugin_lua::LuaRuntime;

fn wanxiang_root() -> Option<PathBuf> {
    let source = std::env::var_os("WANXIANG_LUA")?;
    let source = PathBuf::from(source);
    if source.file_name().and_then(|name| name.to_str()) == Some("lua") {
        source.parent().map(Path::to_path_buf)
    } else {
        Some(source)
    }
}

fn wanxiang_runtime() -> Option<(String, PathBuf, LuaRuntime)> {
    let root = wanxiang_root()?;
    let root_text = root.to_string_lossy().to_string();
    let user =
        std::env::temp_dir().join(format!("xime-wanxiang-compat-user-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&user);
    std::fs::create_dir_all(user.join("build")).unwrap();
    if let Ok(default_yaml) = std::fs::read(root.join("default.yaml")) {
        std::fs::write(user.join("build/default.yaml"), default_yaml).unwrap();
    }
    let lua = LuaRuntime::new();
    lua.configure_search_paths(&user, &root);
    lua.set_rime_api_identity("", "", "", "unknown");
    let schema_path = root.join("wanxiang.schema.yaml");
    if let Ok(source) = std::fs::read_to_string(&schema_path)
        && let Ok(config) = config::Config::from_yaml_str(&source)
    {
        lua.set_schema_config(&config);
    }
    Some((root_text, root, lua))
}

fn component_prescriptions(root: &Path) -> Vec<String> {
    let Ok(source) = std::fs::read_to_string(root.join("wanxiang.schema.yaml")) else {
        return Vec::new();
    };
    let mut names = Vec::new();
    for line in source.lines() {
        let line = line.trim();
        let Some(rest) = line.strip_prefix("- lua_") else {
            continue;
        };
        let Some((_kind, prescription)) = rest.split_once('@') else {
            continue;
        };
        let prescription = prescription.split('#').next().unwrap_or("").trim();
        if !prescription.is_empty() {
            names.push(prescription.to_string());
        }
    }
    names
}

#[test]
#[ignore = "requires WANXIANG_LUA pointing at a wanxiang lua directory"]
fn wanxiang_scripts_initialize_without_hidden_errors() {
    let Some((_root_text, root, lua)) = wanxiang_runtime() else {
        return;
    };
    let prescriptions = component_prescriptions(&root);
    let mut covered = std::collections::BTreeSet::new();
    for prescription in &prescriptions {
        let raw = prescription.trim_start_matches('*');
        let module = raw.split('*').next().unwrap_or(raw);
        covered.insert(module.replace('.', "/"));
    }
    let mut modules = std::fs::read_dir(root.join("lua/wanxiang"))
        .map(|entries| {
            entries
                .flatten()
                .filter_map(|entry| {
                    entry
                        .file_name()
                        .to_string_lossy()
                        .strip_suffix(".lua")
                        .map(str::to_string)
                })
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    modules.retain(|name| name != "librime");
    modules.sort();
    let list = modules
        .iter()
        .map(|name| format!("\"wanxiang/{name}\""))
        .collect::<Vec<_>>()
        .join(",");
    let load_errors = lua
        .eval_text(&format!(
            "local errors = {{}}\n\
             local modules = {{{list}}}\n\
             for _, name in ipairs(modules) do\n\
               local ok, err = pcall(require, name)\n\
               if not ok then errors[#errors + 1] = name .. ': ' .. tostring(err) end\n\
             end\n\
             return table.concat(errors, '\\n')"
        ))
        .unwrap_or_else(|error| lua.error_text(&error));
    assert!(load_errors.is_empty(), "require errors:\n{load_errors}");

    lua.eval(
        r#"
        __xime_captured_errors = {}
        log.error = function(message)
          __xime_captured_errors[#__xime_captured_errors + 1] = tostring(message)
        end
        "#,
    )
    .unwrap();
    for prescription in &prescriptions {
        lua.init_component(prescription);
    }
    let uncovered = modules
        .iter()
        .filter(|name| !covered.contains(format!("wanxiang/{name}").as_str()))
        .map(|name| format!("\"wanxiang/{name}\""))
        .collect::<Vec<_>>()
        .join(",");
    let component_modules = lua
        .eval_text(&format!(
            "local names = {{}}\n\
             for _, name in ipairs({{{uncovered}}}) do\n\
               local ok, mod = pcall(require, name)\n\
               if ok and (type(mod) == 'function' or (type(mod) == 'table' and\n\
                   (type(mod.init) == 'function' or type(mod.func) == 'function'))) then\n\
                 names[#names + 1] = name\n\
               end\n\
             end\n\
             return table.concat(names, '\\n')"
        ))
        .unwrap_or_else(|error| lua.error_text(&error));
    for name in component_modules.lines().filter(|line| !line.is_empty()) {
        lua.init_component(name);
    }
    let errors = lua
        .eval_text("return table.concat(__xime_captured_errors or {}, '\\n---\\n')")
        .unwrap_or_else(|error| lua.error_text(&error));
    assert!(
        errors.is_empty(),
        "wanxiang initialization reported errors:\n{errors}"
    );
}

#[test]
fn component_init_errors_are_reported_not_swallowed() {
    let dir = std::env::temp_dir().join(format!("xime-component-errors-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("broken_init.lua"),
        r#"
local M = {}
function M.init(env)
  error("boom-init:" .. tostring(env.name_space))
end
function M.func(input, env)
end
return M
"#,
    )
    .unwrap();
    let lua = LuaRuntime::new();
    lua.add_package_path(&dir.to_string_lossy());
    lua.eval(
        r#"
        __xime_captured_errors = {}
        log.error = function(message)
          __xime_captured_errors[#__xime_captured_errors + 1] = tostring(message)
        end
        "#,
    )
    .unwrap();
    lua.init_component_keyed("broken_init@ns", "broken");
    lua.init_component_keyed("*missing_component_module", "missing");
    let errors = lua
        .eval_text("return table.concat(__xime_captured_errors or {}, '\\n---\\n')")
        .unwrap();
    assert!(errors.contains("boom-init:ns"), "{errors}");
    assert!(errors.contains("initialize"), "{errors}");
    assert!(errors.contains("autoload error"), "{errors}");
    assert!(errors.contains("missing_component_module"), "{errors}");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
#[ignore = "requires WANXIANG_LUA pointing at a wanxiang lua directory"]
fn auto_phrase_writes_user_dictionary_entry() {
    let Some(root) = wanxiang_root() else {
        return;
    };
    let dir = std::env::temp_dir().join(format!("xime-auto-phrase-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("build")).unwrap();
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
    let syllabary = (0..dictionary.table().num_syllables())
        .map(|id| dictionary.table().get_syllable_by_id(id as i32))
        .collect();
    let mut user = dict::user_dictionary::UserDictionary::new();
    user.set_syllabary(syllabary);
    user.load();

    let lua = LuaRuntime::new();
    lua.configure_search_paths(&dir, &root);
    let config = config::Config::from_yaml_str(
        r#"
schema:
  schema_id: xime
translator:
  dictionary: test
  spelling_hints: 30
  always_show_comments: true
add_user_dict:
  enable_auto_phrase: true
  enable_user_dict: true
  dictionary: test
speller:
  delimiter: " '"
"#,
    )
    .unwrap();
    lua.set_schema_config(&config);
    lua.set_dictionary_named(std::sync::Arc::new(dictionary), "test", Some(user), "test");
    lua.init_component("wanxiang/auto_phrase");
    let candidates = vec![
        plugin_lua::LuaCandidate {
            text: "你".to_string(),
            comment: "ni".to_string(),
            kind: "phrase".to_string(),
            start: 0,
            end: 2,
            quality: 0.0,
        },
        plugin_lua::LuaCandidate {
            text: "好".to_string(),
            comment: "hao".to_string(),
            kind: "phrase".to_string(),
            start: 2,
            end: 6,
            quality: 0.0,
        },
    ];
    lua.run_filter("wanxiang/auto_phrase", &candidates, "ni'hao")
        .unwrap();
    lua.eval(
        r#"
        local env = __xime_envs["wanxiang/auto_phrase"]
        local ctx = env.engine.context
        ctx.input = "ni'hao"
        local seg1 = Segment(0, 2)
        local menu1 = Menu()
        menu1:add_translation(Translation(function()
          yield(Candidate("phrase", 0, 2, "你", "ni"))
        end))
        menu1:prepare(1)
        seg1.menu = menu1
        local seg2 = Segment(2, 6)
        local menu2 = Menu()
        menu2:add_translation(Translation(function()
          yield(Candidate("phrase", 2, 6, "好", "hao"))
        end))
        menu2:prepare(1)
        seg2.menu = menu2
        ctx.composition.segments = { seg1, seg2 }
        __xime_fire_commit("你好")
        return true
        "#,
    )
    .unwrap();
    let entries = lua
        .eval_text("return __xime_user_lookup(__xime_memory_id, 'ni hao', false, 0) or ''")
        .unwrap();
    assert!(
        entries.contains("你好"),
        "userdb entry missing: {entries:?}"
    );
    let _ = std::fs::remove_dir_all(dir);
}
