//! 移植自上游同名测试。

use std::path::PathBuf;

use config::{Config, ConfigCompiler};

fn compile(id: &str) -> Config {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/data");
    let loader =
        move |resource: &str| std::fs::read_to_string(dir.join(format!("{resource}.yaml"))).ok();
    let mut compiler = ConfigCompiler::new(&loader);
    compiler.compile(id).expect("config should compile")
}

#[test]
fn include_local_reference() {
    let config = compile("config_compiler_test");
    for i in 0..4 {
        let prefix = format!("include_local_reference/@{i}/");
        assert!(config.is_null(&format!("{prefix}__include")));
        assert_eq!(
            config
                .get_string(&format!("{prefix}terrans/player"))
                .as_deref(),
            Some("slayers_boxer")
        );
        assert_eq!(
            config
                .get_string(&format!("{prefix}protoss/player"))
                .as_deref(),
            Some("grrrr")
        );
        assert_eq!(
            config
                .get_string(&format!("{prefix}zerg/player"))
                .as_deref(),
            Some("yellow")
        );
    }
}

#[test]
fn include_external_reference() {
    let config = compile("config_compiler_test");
    let prefix = "include_external_reference/";
    assert!(config.is_null(&format!("{prefix}terrans/__include")));
    assert_eq!(
        config.get_int(&format!("{prefix}terrans/tank/cost/mineral")),
        Some(150)
    );
    assert_eq!(
        config.get_int(&format!("{prefix}terrans/tank/cost/gas")),
        Some(100)
    );
    assert!(config.is_null(&format!("{prefix}protoss")));
    assert!(config.is_null(&format!("{prefix}zerg")));
}

#[test]
fn include_external_file() {
    let config = compile("config_compiler_test");
    let prefix = "include_external_file/";
    assert!(config.is_null(&format!("{prefix}__include")));
    assert!(config.is_map(&format!("{prefix}terrans")));
    assert!(config.is_map(&format!("{prefix}protoss")));
    assert!(config.is_map(&format!("{prefix}zerg")));
    assert_eq!(
        config.get_int(&format!("{prefix}terrans/supply/produced")),
        Some(28)
    );
    assert!(config.is_list(&format!("{prefix}protoss/air_force")));
    assert_eq!(
        config.get_string(&format!("{prefix}zerg/queen")).as_deref(),
        Some("Kerrigan")
    );
}

#[test]
fn patch_reference() {
    let config = compile("config_compiler_test");
    let prefix = "patch_reference/";
    assert!(config.is_null(&format!("{prefix}__patch")));
    assert_eq!(config.get_list_size(&format!("{prefix}battlefields")), 4);
    assert_eq!(
        config
            .get_string(&format!("{prefix}battlefields/@3"))
            .as_deref(),
        Some("match point")
    );
}

#[test]
fn patch_literal() {
    let config = compile("config_compiler_test");
    let prefix = "patch_literal/";
    assert!(config.is_null(&format!("{prefix}__patch")));
    assert_eq!(
        config.get_list_size(&format!("{prefix}zerg/ground_units")),
        6
    );
    assert_eq!(
        config
            .get_string(&format!("{prefix}zerg/ground_units/@5"))
            .as_deref(),
        Some("lurker")
    );
    assert_eq!(config.get_list_size("/starcraft/zerg/ground_units"), 5);
}

#[test]
fn patch_list() {
    let config = compile("config_compiler_test");
    let prefix = "patch_list/";
    assert!(config.is_null(&format!("{prefix}protoss/__patch")));
    assert_eq!(
        config.get_list_size(&format!("{prefix}protoss/ground_units")),
        8
    );
    assert_eq!(
        config
            .get_string(&format!("{prefix}protoss/ground_units/@6"))
            .as_deref(),
        Some("dark templar")
    );
    assert_eq!(
        config
            .get_string(&format!("{prefix}protoss/ground_units/@7"))
            .as_deref(),
        Some("dark archon")
    );
    assert_eq!(config.get_list_size("/starcraft/protoss/ground_units"), 6);
}

#[test]
fn dependency_chaining() {
    let config = compile("config_dependency_test");
    let prefix = "dependency_chaining/";
    for key in ["alpha", "beta", "delta"] {
        assert!(config.is_null(&format!("{prefix}{key}/__include")));
        assert_eq!(
            config.get_string(&format!("{prefix}{key}")).as_deref(),
            Some("success")
        );
    }
}

#[test]
fn dependency_priorities() {
    let config = compile("config_dependency_test");
    let prefix = "dependency_priorities/";
    assert!(config.is_null(&format!("{prefix}terrans/__include")));
    assert!(config.is_null(&format!("{prefix}terrans/__patch")));
    assert!(config.is_null(&format!("{prefix}protoss/__include")));
    assert!(config.is_null(&format!("{prefix}protoss/__patch")));
    assert_eq!(
        config
            .get_string(&format!("{prefix}terrans/player"))
            .as_deref(),
        Some("nada")
    );
    assert_eq!(
        config
            .get_string(&format!("{prefix}protoss/player"))
            .as_deref(),
        Some("bisu")
    );
}

#[test]
fn optional_reference() {
    let config = compile("config_optional_reference_test");
    assert!(config.is_null("/__include"));
    assert!(config.is_null("/__patch"));
    assert_eq!(config.get_bool("untouched"), Some(true));
}

#[test]
fn append_with_include() {
    let config = compile("config_merge_test");
    let prefix = "append_with_include/";
    assert!(config.is_null(&format!("{prefix}list/__include")));
    assert!(config.is_null(&format!("{prefix}list/__append")));
    assert!(config.is_list(&format!("{prefix}list")));
    assert_eq!(config.get_list_size(&format!("{prefix}list")), 8);
    assert_eq!(
        config.get_string(&format!("{prefix}list/@6")).as_deref(),
        Some("dark templar")
    );
    assert_eq!(
        config.get_string(&format!("{prefix}list/@7")).as_deref(),
        Some("dark archon")
    );
    assert_eq!(config.get_list_size("/starcraft/protoss/ground_units"), 6);
}

#[test]
fn append_with_patch() {
    let config = compile("config_merge_test");
    let prefix = "append_with_patch/";
    assert!(config.is_null(&format!("{prefix}__include")));
    assert!(config.is_null(&format!("{prefix}__patch")));
    assert_eq!(
        config
            .get_string(&format!("{prefix}terrans/player"))
            .as_deref(),
        Some("slayers_boxer, nada")
    );
    assert_eq!(
        config.get_list_size(&format!("{prefix}terrans/air_units")),
        2
    );
    assert_eq!(
        config
            .get_string(&format!("{prefix}terrans/air_units/@0"))
            .as_deref(),
        Some("wraith")
    );
    assert_eq!(
        config
            .get_string(&format!("{prefix}terrans/air_units/@1"))
            .as_deref(),
        Some("battlecruiser")
    );
    assert_eq!(
        config.get_list_size(&format!("{prefix}protoss/ground_units")),
        8
    );
    assert_eq!(
        config.get_string("/starcraft/terrans/player").as_deref(),
        Some("slayers_boxer")
    );
    assert!(config.is_null("/starcraft/terrans/air_units"));
    assert_eq!(config.get_list_size("/starcraft/protoss/ground_units"), 6);
}

#[test]
fn merge_tree() {
    let config = compile("config_merge_test");
    let prefix = "merge_tree/";
    assert!(config.is_null(&format!("{prefix}__include")));
    assert_eq!(
        config
            .get_string(&format!("{prefix}terrans/player"))
            .as_deref(),
        Some("slayers_boxer")
    );
    assert!(config.is_null(&format!("{prefix}terrans/air_units")));
    assert!(config.is_list(&format!("{prefix}terrans/ground_units")));
    assert_eq!(
        config.get_list_size(&format!("{prefix}terrans/ground_units")),
        7
    );
    assert_eq!(
        config
            .get_string(&format!("{prefix}terrans/ground_units/@5"))
            .as_deref(),
        Some("medic")
    );
    assert_eq!(
        config
            .get_string(&format!("{prefix}terrans/ground_units/@6"))
            .as_deref(),
        Some("goliath")
    );
    assert_eq!(
        config
            .get_string(&format!("{prefix}protoss/player"))
            .as_deref(),
        Some("grrrr")
    );
    assert!(config.is_null(&format!("{prefix}protoss/ground_units/__append")));
    assert!(config.is_list(&format!("{prefix}protoss/ground_units")));
    assert_eq!(
        config.get_list_size(&format!("{prefix}protoss/ground_units")),
        8
    );
    assert_eq!(
        config
            .get_string(&format!("{prefix}protoss/ground_units/@6"))
            .as_deref(),
        Some("dark templar")
    );
    assert_eq!(
        config
            .get_string(&format!("{prefix}protoss/ground_units/@7"))
            .as_deref(),
        Some("dark archon")
    );
    assert_eq!(
        config
            .get_string(&format!("{prefix}zerg/player"))
            .as_deref(),
        Some("yellow")
    );
    assert!(config.is_list(&format!("{prefix}zerg/ground_units")));
    assert_eq!(
        config.get_list_size(&format!("{prefix}zerg/ground_units")),
        0
    );
    assert!(config.is_null("/starcraft/terrans/ground_units"));
    assert_eq!(config.get_list_size("/starcraft/protoss/ground_units"), 6);
    assert_eq!(config.get_list_size("/starcraft/zerg/ground_units"), 5);
}

#[test]
fn create_list_with_inplace_patch() {
    let config = compile("config_merge_test");
    let prefix = "create_list_with_inplace_patch/";
    assert!(config.is_list(&format!("{prefix}all_ground_units")));
    assert_eq!(
        config.get_list_size(&format!("{prefix}all_ground_units")),
        16
    );
}

#[test]
fn best_effort_resolution() {
    let config = compile("config_circular_dependency_test");
    let prefix = "test/";
    assert!(config.is_null(&format!("{prefix}__patch")));
    assert!(config.is_null(&format!("{prefix}work/__include")));
    assert_eq!(
        config.get_string(&format!("{prefix}home")).as_deref(),
        Some("naive")
    );
    assert_eq!(
        config.get_string(&format!("{prefix}work")).as_deref(),
        Some("excited")
    );
}

#[test]
fn slash_prefixed_map_keys_stay_literal() {
    // `punctuator/symbols` 的分类键是字面量（`/fh`、`/1`）：按 `/` 拆路径会被
    // 写成 `fh`、`1`，于是按数字键会冒出符号候选。
    let sources = std::collections::HashMap::from([(
        "literal_slash",
        "punctuator:\n  symbols:\n    '/fh': [\"©\", \"®\"]\n    '/1': [\"一\", \"壹\"]\n",
    )]);
    let loader = |resource: &str| sources.get(resource).map(|text| text.to_string());
    let mut compiler = ConfigCompiler::new(&loader);
    let config = compiler.compile("literal_slash").expect("compile");
    let symbols = config.get_map("punctuator/symbols").expect("symbols map");
    assert!(symbols.get("/fh").is_some(), "以斜杠开头的键必须原样保留");
    assert!(symbols.get("/1").is_some());
    assert!(symbols.get("fh").is_none(), "不能把 / 拆成路径");
}
