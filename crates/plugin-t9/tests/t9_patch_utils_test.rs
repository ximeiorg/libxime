//! 移植自 `librime-t9/test/t9_patch_utils_test.cc`。

use plugin_t9::patch_utils::{
    PacksState, evaluate_packs_state, has_preedit_lua_filter, normalize_imported_dicts_block,
    read_managed_block, replace_managed_block, sanitize_pack_name, strip_packs_lines,
};

const IMPORTED_BLOCK: &str = "  # >>> xime-imported-dicts\n  \"translator/packs/+\":\n    - xime_import_ab12cd34\n  # <<< xime-imported-dicts\n";

#[test]
fn sanitize_keeps_alnum_underscore() {
    assert_eq!(sanitize_pack_name("t9_pinyin"), "t9_pinyin");
    assert_eq!(sanitize_pack_name("t9"), "t9");
}

#[test]
fn sanitize_strips_illegal_chars() {
    assert_eq!(sanitize_pack_name("rime_ice.t9"), "rime_icet9");
    assert_eq!(sanitize_pack_name("a-b/c"), "abc");
}

#[test]
fn sanitize_empty_when_all_illegal() {
    assert_eq!(sanitize_pack_name("\"\"'"), "");
    assert_eq!(sanitize_pack_name(""), "");
}

#[test]
fn evaluate_keep_valid_pack() {
    let content = "patch:\n  \"engine/processors/@before 0\": t9_processor\n  \"translator/packs\": [\"user_pinyin_simp\"]\n";
    assert_eq!(evaluate_packs_state(content, &mut None), PacksState::Keep);
}

#[test]
fn evaluate_keep_unquoted_pack() {
    let content = "patch:\n  \"translator/packs\": [user_t9]\n";
    assert_eq!(evaluate_packs_state(content, &mut None), PacksState::Keep);
}

#[test]
fn evaluate_repair_quoted_empty_value() {
    let content = "patch:\n  \"translator/packs\": [\"user_\"\"\"]\n";
    assert_eq!(evaluate_packs_state(content, &mut None), PacksState::Repair);
}

#[test]
fn evaluate_repair_empty_list() {
    let content = "patch:\n  \"translator/packs\": []\n";
    assert_eq!(evaluate_packs_state(content, &mut None), PacksState::Repair);
}

#[test]
fn evaluate_repair_illegal_name() {
    let content = "patch:\n  \"translator/packs\": [\"user_\"\"]\n";
    assert_eq!(evaluate_packs_state(content, &mut None), PacksState::Repair);
}

#[test]
fn evaluate_missing_no_packs_line() {
    let content = "patch:\n  \"engine/filters/@before 0\": t9_filter\n";
    assert_eq!(
        evaluate_packs_state(content, &mut None),
        PacksState::Missing
    );
}

#[test]
fn evaluate_missing_empty_content() {
    assert_eq!(evaluate_packs_state("", &mut None), PacksState::Missing);
}

#[test]
fn strip_removes_only_packs_lines() {
    let content = "patch:\n  \"engine/processors/@before 0\": t9_processor\n  \"translator/packs\": [\"user_\"\"\"]\n  \"t9/isDisplayOriginalPreedit\": false\n";
    let stripped = strip_packs_lines(content);
    assert!(!stripped.contains("translator/packs"));
    assert!(stripped.contains("t9_processor"));
    assert!(stripped.contains("isDisplayOriginalPreedit"));
}

#[test]
fn strip_no_packs_line_keeps_content() {
    let content = "patch:\n  \"t9/isDisplayOriginalPreedit\": false\n";
    let stripped = strip_packs_lines(content);
    assert!(stripped.contains("t9/isDisplayOriginalPreedit"));
    assert!(!stripped.contains("translator/packs"));
}

#[test]
fn evaluate_skips_imported_dicts_block() {
    let content =
        format!("patch:\n{IMPORTED_BLOCK}  \"engine/processors/@before 0\": t9_processor\n");
    let mut name = Some("sentinel".to_string());
    assert_eq!(
        evaluate_packs_state(&content, &mut name),
        PacksState::Missing
    );
    assert_eq!(name.as_deref(), Some("sentinel"));
}

#[test]
fn evaluate_keeps_personal_pack_beside_imported_block() {
    let content =
        format!("patch:\n{IMPORTED_BLOCK}  \"translator/packs\": [\"user_wanxiang_t9\"]\n");
    let mut name = None;
    assert_eq!(evaluate_packs_state(&content, &mut name), PacksState::Keep);
    assert_eq!(name.as_deref(), Some("user_wanxiang_t9"));
}

#[test]
fn strip_keeps_imported_dicts_block() {
    let content = format!("patch:\n{IMPORTED_BLOCK}  \"translator/packs\": [\"user_\"\"\"]\n");
    let stripped = strip_packs_lines(&content);
    assert!(stripped.contains("xime_import_ab12cd34"));
    assert!(stripped.contains("xime-imported-dicts"));
    assert!(!stripped.contains("user_\""));
}

#[test]
fn strip_drops_children_of_removed_key() {
    let content = "patch:\n  \"translator/packs\":\n    - user_bad\n  \"engine/filters/@before 0\": t9_filter\n";
    let stripped = strip_packs_lines(content);
    assert!(!stripped.contains("user_bad"));
    assert!(stripped.contains("t9_filter"));
}

#[test]
fn normalize_repairs_orphan_items() {
    let broken = "patch:\n  # >>> xime-imported-dicts\n    - xime_import_ab12cd34\n  # <<< xime-imported-dicts\n  \"engine/processors/@before 0\": t9_processor\n";
    let fixed = normalize_imported_dicts_block(broken);
    assert!(fixed.contains("  \"translator/packs/+\":\n"));
    assert!(fixed.contains("    - xime_import_ab12cd34\n"));
    assert!(fixed.contains("t9_processor"));
    assert_eq!(normalize_imported_dicts_block(&fixed), fixed);
}

#[test]
fn normalize_noop_on_healthy_block() {
    let content =
        format!("patch:\n{IMPORTED_BLOCK}  \"engine/processors/@before 0\": t9_processor\n");
    assert_eq!(normalize_imported_dicts_block(&content), content);
}

#[test]
fn normalize_noop_without_markers() {
    let content = "patch:\n  \"translator/packs\": [\"user_t9\"]\n";
    assert_eq!(normalize_imported_dicts_block(content), content);
}

#[test]
fn normalize_noop_when_end_marker_missing() {
    let content = "patch:\n  # >>> xime-imported-dicts\n  \"translator/packs/+\":\n    - xime_import_ab12cd34\n";
    assert_eq!(normalize_imported_dicts_block(content), content);
}

#[test]
fn normalize_removes_empty_block() {
    let content = "patch:\n  # >>> xime-imported-dicts\n  # <<< xime-imported-dicts\n  \"engine/processors/@before 0\": t9_processor\n";
    let fixed = normalize_imported_dicts_block(content);
    assert!(!fixed.contains("xime-imported-dicts"));
    assert!(fixed.contains("t9_processor"));
}

#[test]
fn normalize_dedupes_and_drops_illegal_names() {
    let content = "patch:\n  # >>> xime-imported-dicts\n    - xime_import_a\n    - xime_import_a\n    - xime_import_b\n  # <<< xime-imported-dicts\n";
    let fixed = normalize_imported_dicts_block(content);
    assert_eq!(fixed.find("xime_import_a"), fixed.rfind("xime_import_a"));
    assert!(fixed.contains("xime_import_b"));
}

#[test]
fn normalize_parses_inline_list_form() {
    let content = "patch:\n  # >>> xime-imported-dicts\n  \"translator/packs/+\": [xime_import_a, \"xime_import_b\"]\n  # <<< xime-imported-dicts\n";
    let fixed = normalize_imported_dicts_block(content);
    assert!(fixed.contains("    - xime_import_a\n"));
    assert!(fixed.contains("    - xime_import_b\n"));
}

#[test]
fn preedit_filter_detects_wanxiang_schema() {
    let content = "engine:\n  filters:\n    - lua_filter@*wanxiang.super_lookup\n    - lua_filter@*wanxiang.super_comment_preedit\n    - lua_filter@*wanxiang.super_filter\n    - uniquifier\n";
    assert!(has_preedit_lua_filter(content));
}

#[test]
fn preedit_filter_detects_custom_yaml_patch() {
    let content = "patch:\n  \"engine/filters/+prepend\": [lua_filter@*wanxiang.super_comment_preedit]\n  \"t9/isDisplayOriginalPreedit\": true\n";
    assert!(has_preedit_lua_filter(content));
}

#[test]
fn preedit_filter_ignores_preedit_format_only() {
    let content = "translator:\n  preedit_format:\n    - xlit/ABCDEFGHIJKLMNOPQRSTUVWXYZ/abcdefghijklmnopqrstuvwxyz/\n";
    assert!(!has_preedit_lua_filter(content));
}

#[test]
fn preedit_filter_ignores_comment_mention() {
    let content =
        "engine:\n  filters:\n    # 注释说明：此方案由 t9_filter 管理 preedit\n    - t9_filter\n";
    assert!(!has_preedit_lua_filter(content));
}

#[test]
fn preedit_filter_ignores_lua_translator() {
    let content = "engine:\n  translators:\n    - lua_translator@*wanxiang.preedit_demo\n";
    assert!(!has_preedit_lua_filter(content));
}

#[test]
fn preedit_filter_ignores_doc_example_in_comment() {
    let content =
        "# 用法示例：lua_filter@*my.preedit_filter\nengine:\n  filters:\n    - uniquifier\n";
    assert!(!has_preedit_lua_filter(content));
}

#[test]
fn preedit_filter_empty_content() {
    assert!(!has_preedit_lua_filter(""));
}

const BEGIN: &str = "# >>> xime:t9";
const END: &str = "# <<< xime:t9";

#[test]
fn read_returns_body_and_nullopt_when_missing() {
    let text = "patch:\n  # >>> xime:t9\n  \"a\": 1\n  # <<< xime:t9\n";
    let body = read_managed_block(text, BEGIN, END).expect("body");
    assert!(body.contains("\"a\": 1"));
    assert!(read_managed_block("patch:\n  b: 2\n", BEGIN, END).is_none());
}

#[test]
fn replace_creates_block_and_keeps_others() {
    let text = "patch:\n  menu/page_size: 7\n";
    let next = replace_managed_block(text, BEGIN, END, "  \"a\": 1\n");
    assert!(next.contains("# >>> xime:t9"));
    assert!(next.contains("  \"a\": 1"));
    assert!(next.contains("menu/page_size: 7"));
    assert_eq!(
        replace_managed_block(&next, BEGIN, END, "  \"a\": 1\n"),
        next
    );
}

#[test]
fn replace_empty_body_removes_block() {
    let text = "patch:\n  # >>> xime:t9\n  \"a\": 1\n  # <<< xime:t9\n  menu/page_size: 7\n";
    let next = replace_managed_block(text, BEGIN, END, "");
    assert!(!next.contains("xime:t9"));
    assert!(next.contains("menu/page_size: 7"));
}

#[test]
fn two_blocks_coexist() {
    let a = replace_managed_block("", "# >>> xime:t9", "# <<< xime:t9", "  \"a\": 1\n");
    let b = replace_managed_block(
        &a,
        "# >>> xime:correction",
        "# <<< xime:correction",
        "  \"b\": 2\n",
    );
    assert!(b.contains("\"a\": 1"));
    assert!(b.contains("\"b\": 2"));
    let c = replace_managed_block(&b, "# >>> xime:t9", "# <<< xime:t9", "  \"a\": 3\n");
    assert!(c.contains("\"a\": 3"));
    assert!(!c.contains("\"a\": 1"));
    assert!(c.contains("\"b\": 2"));
}
