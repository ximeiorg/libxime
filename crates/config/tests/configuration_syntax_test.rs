//! 每条用例都尽量沿用文档里的示例（`include_example_*`、`patch_example_*`、
//! `patch_list_example_*`、`append_merge_example_*`），这样阅读文档的人可以直接
//! 对照。断言看的是编译后的取值，不看 YAML 字符串。
//!
//! 尚未实现的语法单独成组并标注 `ignore`，避免把缺口藏起来。

use std::collections::HashMap;

use config::{Config, ConfigCompiler};

/// 内存里的「配置文件夹」：资源名 → 文件内容。
///
/// 加载方式与运行时一致：先找 `<name>.yaml`，再找 `<name>.schema.yaml`。
fn compile_files(files: &[(&str, &str)], id: &str) -> Result<Config, String> {
    let map: HashMap<String, String> = files
        .iter()
        .map(|(name, text)| ((*name).to_string(), (*text).to_string()))
        .collect();
    let loader = move |resource: &str| {
        if let Some(text) = map.get(resource) {
            return Some(text.clone());
        }
        map.get(&format!("{resource}.yaml"))
            .cloned()
            .or_else(|| map.get(&format!("{resource}.schema.yaml")).cloned())
    };
    let mut compiler = ConfigCompiler::new(&loader);
    compiler.compile(id).map_err(|error| error.to_string())
}

fn compile(files: &[(&str, &str)], id: &str) -> Config {
    compile_files(files, id).unwrap_or_else(|error| panic!("{id} 编译失败: {error}"))
}

fn strings(config: &Config, path: &str) -> Vec<String> {
    config
        .get_list(path)
        .map(|list| {
            list.iter()
                .map(|item| {
                    item.as_value()
                        .map(config::ConfigValue::to_string_value)
                        .unwrap_or_default()
                })
                .collect::<Vec<_>>()
        })
        .unwrap_or_else(|| panic!("{path} 不是列表"))
}

// ---------------------------------------------------------------------------
// 包含 __include
// ---------------------------------------------------------------------------

#[test]
fn include_example_1_local_node() {
    let config = compile(
        &[(
            "cfg",
            "include_example_1:\n  __include: local/node\n\nlocal:\n  node: contents to include\n",
        )],
        "cfg",
    );
    assert_eq!(
        config.get_string("include_example_1").as_deref(),
        Some("contents to include")
    );
}

#[test]
fn include_example_2_and_3_external_file() {
    // 带扩展名和不带扩展名都指向同一份文件。
    for reference in ["config:/external/node", "config.yaml:/external/node"] {
        let source = format!("include_example:\n  __include: {reference}\n");
        let config = compile(
            &[
                ("cfg", source.as_str()),
                ("config", "external:\n  node: from other file\n"),
            ],
            "cfg",
        );
        assert_eq!(
            config.get_string("include_example").as_deref(),
            Some("from other file"),
            "引用写法 {reference} 失败"
        );
    }
}

#[test]
fn include_example_4_whole_file() {
    let config = compile(
        &[
            ("cfg", "include_example_4:\n  __include: config.yaml:/\n"),
            ("config", "alpha: 1\nbeta: 2\n"),
        ],
        "cfg",
    );
    assert_eq!(config.get_int("include_example_4/alpha"), Some(1));
    assert_eq!(config.get_int("include_example_4/beta"), Some(2));
}

#[test]
fn include_example_5_merge_and_override() {
    let config = compile(
        &[(
            "cfg",
            "include_example_5:\n  __include: some_map\n  occupation: journalist\n  simplicity: very\n\nsome_map:\n  simplicity: somewhat\n  naivety: sometimes\n",
        )],
        "cfg",
    );
    let prefix = "include_example_5/";
    assert_eq!(
        config.get_string(&format!("{prefix}simplicity")).as_deref(),
        Some("very"),
        "同名字段应被覆盖"
    );
    assert_eq!(
        config.get_string(&format!("{prefix}occupation")).as_deref(),
        Some("journalist")
    );
    assert_eq!(
        config.get_string(&format!("{prefix}naivety")).as_deref(),
        Some("sometimes"),
        "被包含节点的其他字段要保留"
    );
}

#[test]
fn include_example_6_list_then_append() {
    let config = compile(
        &[(
            "cfg",
            "include_example_6:\n  __include: some_list\n  __append:\n    - someone else\n\nsome_list:\n  - youngster\n  - elder\n",
        )],
        "cfg",
    );
    assert_eq!(
        strings(&config, "include_example_6"),
        vec!["youngster", "elder", "someone else"]
    );
    // 被引用节点不能被修改。
    assert_eq!(strings(&config, "some_list"), vec!["youngster", "elder"]);
}

// ---------------------------------------------------------------------------
// 补靪 __patch
// ---------------------------------------------------------------------------

#[test]
fn patch_example_1_operators() {
    let config = compile(
        &[(
            "cfg",
            "patch_example_1:\n  sibling: old value\n  append_to_list:\n    - existing item\n  merge_with_map:\n    key: value\n  replace_list:\n    - item 1\n    - item 2\n  replace_map:\n    a: value\n    b: value\n  __patch:\n    sibling: new value\n    append_to_list/+:\n      - appended item\n    merge_with_map/+:\n      key: new value\n      new_key: value\n    replace_list/=:\n      - only item\n    replace_map/=:\n      only_key: value\n",
        )],
        "cfg",
    );
    let prefix = "patch_example_1/";
    assert_eq!(
        config.get_string(&format!("{prefix}sibling")).as_deref(),
        Some("new value")
    );
    assert_eq!(
        strings(&config, &format!("{prefix}append_to_list")),
        vec!["existing item", "appended item"]
    );
    assert_eq!(
        config
            .get_string(&format!("{prefix}merge_with_map/key"))
            .as_deref(),
        Some("new value")
    );
    assert_eq!(
        config
            .get_string(&format!("{prefix}merge_with_map/new_key"))
            .as_deref(),
        Some("value")
    );
    assert_eq!(
        strings(&config, &format!("{prefix}replace_list")),
        vec!["only item"]
    );
    assert_eq!(config.get_list_size(&format!("{prefix}replace_map")), 0);
    assert_eq!(
        config
            .get_string(&format!("{prefix}replace_map/only_key"))
            .as_deref(),
        Some("value")
    );
}

#[test]
fn patch_example_2_include_then_patch() {
    let config = compile(
        &[(
            "cfg",
            "patch_example_1:\n  sibling: old value\n  append_to_list:\n    - existing item\n  merge_with_map:\n    key: value\n\npatch_example_2:\n  __include: patch_example_1\n  __patch:\n    sibling: even newer value\n    append_to_list/+:\n      - another appended item\n",
        )],
        "cfg",
    );
    let prefix = "patch_example_2/";
    assert_eq!(
        config.get_string(&format!("{prefix}sibling")).as_deref(),
        Some("even newer value")
    );
    assert_eq!(
        strings(&config, &format!("{prefix}append_to_list")),
        vec!["existing item", "another appended item"]
    );
    assert_eq!(
        config
            .get_string(&format!("{prefix}merge_with_map/key"))
            .as_deref(),
        Some("value")
    );
}

#[test]
fn patch_example_3_patch_from_other_node() {
    let config = compile(
        &[(
            "cfg",
            "patch_example_3:\n  __patch: changes\n  some_list:\n    - youngster\n    - elder\n  some_map:\n    simplicity: somewhat\n    naivety: sometimes\n\nchanges:\n  some_list/+:\n    - someone else\n  some_map/simplicity: too much\n",
        )],
        "cfg",
    );
    let prefix = "patch_example_3/";
    assert_eq!(
        strings(&config, &format!("{prefix}some_list")),
        vec!["youngster", "elder", "someone else"]
    );
    assert_eq!(
        config
            .get_string(&format!("{prefix}some_map/simplicity"))
            .as_deref(),
        Some("too much")
    );
    assert_eq!(
        config
            .get_string(&format!("{prefix}some_map/naivety"))
            .as_deref(),
        Some("sometimes")
    );
}

#[test]
fn patch_example_4_patch_list() {
    let config = compile(
        &[(
            "cfg",
            "patch_example_4:\n  __include: base_config\n  __patch:\n    - company_standard\n    - team_convention\n    - personal_preference\n\nbase_config:\n  actors: []\n  company_info:\n    based_in: unknown location\n  favorites: {}\n\ncompany_standard:\n  company_info/based_in: american san diego\n\nteam_convention:\n  actors/+:\n    - feifei\n    - meimei\n    - riri\n\npersonal_preference:\n  favorites/fertilizer: jinkela\n",
        )],
        "cfg",
    );
    let prefix = "patch_example_4/";
    assert_eq!(
        config
            .get_string(&format!("{prefix}company_info/based_in"))
            .as_deref(),
        Some("american san diego")
    );
    assert_eq!(
        strings(&config, &format!("{prefix}actors")),
        vec!["feifei", "meimei", "riri"]
    );
    assert_eq!(
        config
            .get_string(&format!("{prefix}favorites/fertilizer"))
            .as_deref(),
        Some("jinkela")
    );
}

// ---------------------------------------------------------------------------
// 用补靪修改列表：@下标 / @last / @before / @after / @next
// ---------------------------------------------------------------------------

#[test]
fn patch_list_example_1_index_and_last() {
    let config = compile(
        &[(
            "cfg",
            "cfg:\n  some_list:\n    - simplicity: somewhat\n    - naivety: sometimes\n  __patch:\n    some_list/@0/simplicity: very\n    some_list/@last/naivety: always\n",
        )],
        "cfg",
    );
    assert_eq!(
        config.get_string("cfg/some_list/@0/simplicity").as_deref(),
        Some("very")
    );
    assert_eq!(
        config.get_string("cfg/some_list/@last/naivety").as_deref(),
        Some("always")
    );
}

#[test]
fn patch_list_example_2_before_after_next() {
    let config = compile(
        &[(
            "cfg",
            "cfg:\n  some_list:\n    - simplicity: somewhat\n  __patch:\n    'some_list/@before 0/youthfulness': too much\n    'some_list/@after last/velocity': greater than westerners\n    some_list/@next/questions: no good\n",
        )],
        "cfg",
    );
    let list = config.get_list("cfg/some_list").expect("some_list");
    assert_eq!(list.size(), 4, "原有一项 + 前插 + 后插 + 末尾");
    assert_eq!(
        config
            .get_string("cfg/some_list/@0/youthfulness")
            .as_deref(),
        Some("too much")
    );
    assert_eq!(
        config.get_string("cfg/some_list/@1/simplicity").as_deref(),
        Some("somewhat"),
        "原有项被前插挤到第 2 位"
    );
    assert_eq!(
        config
            .get_string("cfg/some_list/@last/questions")
            .as_deref(),
        Some("no good")
    );
}

// ---------------------------------------------------------------------------
// 可选的包含与补靪：路径以 `?` 结尾
// ---------------------------------------------------------------------------

#[test]
fn optional_include_and_patch() {
    let config = compile(
        &[(
            "cfg",
            "nice_to_have:\n  __include: optional_config?\nroot:\n  keep: 'yes'\n  __patch: missing.custom:/patch?\n",
        )],
        "cfg",
    );
    assert_eq!(
        config.get_string("root/keep").as_deref(),
        Some("yes"),
        "可选补靪缺文件时不能报错，也不能影响其他字段"
    );
}

#[test]
fn required_include_of_missing_file_fails() {
    let error = compile_files(&[("cfg", "x:\n  __include: not_there:/node\n")], "cfg")
        .expect_err("非可选引用缺失应当报错");
    assert!(!error.is_empty());
}

// ---------------------------------------------------------------------------
// 追加与合并 __append / __merge / 运算符
// ---------------------------------------------------------------------------

#[test]
fn append_merge_example_1() {
    let config = compile(
        &[(
            "cfg",
            "append_merge_example_1:\n  __include: starcraft\n  __merge:\n    made_by: blizzard entertainment\n    races:\n      __append:\n        - protoss\n        - zerg\n\nstarcraft:\n  first_release: 1998\n  races:\n    - terrans\n",
        )],
        "cfg",
    );
    let prefix = "append_merge_example_1/";
    assert_eq!(
        config.get_int(&format!("{prefix}first_release")),
        Some(1998)
    );
    assert_eq!(
        config.get_string(&format!("{prefix}made_by")).as_deref(),
        Some("blizzard entertainment")
    );
    assert_eq!(
        strings(&config, &format!("{prefix}races")),
        vec!["terrans", "protoss", "zerg"]
    );
}

#[test]
fn append_merge_example_2_append_operator() {
    let config = compile(
        &[(
            "cfg",
            "append_merge_example_2:\n  __include: starcraft\n  made_by: blizzard entertainment\n  races/+:\n    - protoss\n    - zerg\n\nstarcraft:\n  first_release: 1998\n  races:\n    - terrans\n",
        )],
        "cfg",
    );
    assert_eq!(
        strings(&config, "append_merge_example_2/races"),
        vec!["terrans", "protoss", "zerg"]
    );
}

#[test]
fn replace_operator_on_included_subtree() {
    // 文档 revealed_map：include 之后用 `/= `把整个子 map 换掉。
    let config = compile(
        &[(
            "cfg",
            "revealed_map:\n  __include: old_map\n  terran_command_center/=:\n    x: 3.14\n    y: 6.28\n\nold_map:\n  terran_command_center:\n    location: unexplored\n  protoss_nexus:\n    x: 128\n    y: 256\n",
        )],
        "cfg",
    );
    let prefix = "revealed_map/";
    assert_eq!(
        config.get_string(&format!("{prefix}terran_command_center/x")),
        Some("3.14".to_string()),
        "浮点值按字符串比较，避免精度噪声"
    );
    assert!(
        config
            .get_string(&format!("{prefix}terran_command_center/location"))
            .is_none(),
        "`/=` 应当替换整个节点"
    );
    assert_eq!(
        config.get_int(&format!("{prefix}protoss_nexus/x")),
        Some(128),
        "未被补靪的兄弟节点保留"
    );
}

// ---------------------------------------------------------------------------
// 编译指令的执行顺序：__include → 合并字面量 → __patch
// ---------------------------------------------------------------------------

#[test]
fn directive_order_is_include_then_literal_then_patch() {
    let config = compile(
        &[(
            "cfg",
            "node:\n  __include: base\n  value: literal\n  __patch:\n    value: patched\n\nbase:\n  value: base\n  extra: keep\n",
        )],
        "cfg",
    );
    assert_eq!(
        config.get_string("node/value").as_deref(),
        Some("patched"),
        "__patch 最后执行"
    );
    assert_eq!(
        config.get_string("node/extra").as_deref(),
        Some("keep"),
        "include 的内容保留"
    );
}

// ---------------------------------------------------------------------------
// 编译器插件
// ---------------------------------------------------------------------------

#[test]
fn auto_patch_from_custom_file() {
    // 文档「自动应用补靪」：插件会在源文件根节点插入
    //   __patch: <config>.custom:/patch?
    // 这里直接写这条指令，验证它的语义。运行时（`api`）对 `.custom.yaml`
    // 的自动应用另有用例覆盖。
    let config = compile(
        &[
            ("cfg", "__patch: cfg.custom:/patch?\nalpha: 1\nbeta: 2\n"),
            ("cfg.custom", "patch:\n  beta: 20\n  gamma: 3\n"),
        ],
        "cfg",
    );
    assert_eq!(config.get_int("alpha"), Some(1));
    assert_eq!(
        config.get_int("beta"),
        Some(20),
        "custom 里的 patch 段应当覆盖源文件"
    );
    assert_eq!(config.get_int("gamma"), Some(3), "patch 里的新键应当被加上");
}

#[test]
fn import_preset_translates_to_include() {
    // 文档「导入成套组件配置」：`<component>: {import_preset: default}`
    // 等价于 `<component>: {__include: default:/<component>}`。
    let config = compile(
        &[
            (
                "cfg",
                "key_binder:\n  import_preset: default\n  bindings:\n    - { accept: space, send: 1 }\n",
            ),
            (
                "default",
                "key_binder:\n  bindings:\n    - { accept: Return, send: Return }\n  tick: 1\n",
            ),
        ],
        "cfg",
    );
    // `__include` 对 list 是"整体替换"：方案自己写了 bindings，就用自己的。
    let bindings = config
        .get_list("key_binder/bindings")
        .expect("key_binder/bindings");
    assert_eq!(bindings.size(), 1);
    assert_eq!(
        config.get_int("key_binder/tick"),
        Some(1),
        "预设的标量项要带过来"
    );
}

#[test]
#[ignore = "未实现：default 缺项自动导入只覆盖 ascii_composer 的几个键"]
fn default_config_is_imported_for_missing_keys() {
    // 文档「应用默认配置」：方案未指定 `menu/page_size` 时导入 `default.yaml`。
    let config = compile(
        &[
            ("cfg", "menu: {}\n"),
            ("default", "menu:\n  page_size: 5\n"),
        ],
        "cfg",
    );
    assert_eq!(config.get_int("menu/page_size"), Some(5));
}
