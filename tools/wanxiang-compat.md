# W3.9 万象 Lua 兼容清单

真实脚本来自 `rime-wanxiang-base` 的 `lua/wanxiang/*.lua`（通过 `WANXIANG_LUA` 指定），
常规 CI 不依赖该数据包；安装了万象包的本地/可选任务用 `tools/wanxiang_acceptance.sh`
执行下列真实脚本回归。

## 初始化与错误可见性

- `crates/plugin-lua/tests/wanxiang_compat_test.rs`
  - `wanxiang_scripts_initialize_without_hidden_errors`：加载包内全部 `wanxiang.*` 模块，
    初始化 schema 装配的组件与剩余组件脚本，捕获 `log.error`，要求初始化/回调错误真实上报
    且无被吞掉的错误。
  - `component_init_errors_are_reported_not_swallowed`：坏 `init` 与缺失模块的 autoload
    错误必须出现在 `log.error`。
  - `auto_phrase_writes_user_dictionary_entry`：真实 `auto_phrase` filter + commit notifier
    把多段上屏写入用户词典。
- `crates/plugin-lua/tests/component_compat_test.rs`
  - `component_bridge_matches_sample_surface`：`Component.Processor/Segmentor/Filter/
    Translator/ScriptTranslator/TableTranslator`、`Switcher`、`commit_history:iter`。
  - `context_panel_property_and_notifier_surface_matches_user_predict`：property 读写、
    `Composition:add_segment` 空段 panel、`commit_history:back`、通知回调错误日志。
- 通知器回调错误统一记录 `Context::Notifier error(2): ...`，不再被 `pcall` 静默吞掉。

## 万象脚本逐项覆盖

| 能力/脚本 | 运行面 | 回归 |
|---|---|---|
| `wanxiang.key_binder` | `ConfigMap/List` + `Projection` erase（fancy-regex/lookaround）+ `KeySequence` + `engine:process_key` 合成键 | `wanxiang_compat::key_binder_custom_match_and_send_sequence` |
| `wanxiang.super_sequence` | `UserDb` 记录 + processor/filter 共享状态 + `highlight`/`refresh_non_confirmed_composition` | `wanxiang_compat::super_sequence_manual_ordering_persists_in_userdb` |
| `wanxiang.auto_phrase` | filter 候选注释缓存 + commit notifier + `Memory:update_userdict` | `wanxiang_compat_test::auto_phrase_writes_user_dictionary_entry`、`wanxiang_compat::auto_phrase_filter_loads_and_passes_candidates` |
| `wanxiang.user_predict`（v18.4+） | property 会话槽、commit/delete/option/update 通知、`Composition:add_segment` 预测面板、`UserDb` 学习/召回、空组合段翻译与结果菜单同步 | `wanxiang_compat::user_predict_learns_and_shows_prediction_panel`（包内无该脚本时跳过）+ 合成面测试；既有 `lua_memory_predictive_lookup_finds_full_code` 覆盖用户词学习/预测查询 |
| `wanxiang.super_lookup` | `ReverseLookup` 辅助码过滤/排序、`tags_match`、select/update 回调 | `wanxiang_compat::super_lookup_auxiliary_code_filters_and_ranks` |
| `wanxiang.charset_filter` | `ConfigList/Map` 配置读取、`ReverseDb` 字库、选项/字符集门控 | `wanxiang_compat::charset_filter_reads_config_rules` |
| `wanxiang.super_tips` | `UserDb("build/tips")` 建库/加载、update 通知器写 `Segment.prompt` 回真实 Context | `wanxiang_compat::super_tips_updates_segment_prompt` |
| `wanxiang.shijian` | `os.date/os.time` 本地时区、`date_formats` 配置、prompt | `wanxiang_compat::date_translator_uses_local_timezone` |
| `wanxiang.super_processor` / `unicode_conversion` / `super_calculator` / `super_symbols` / `super_replacer` / `super_filter` / `super_english` / `context_reorder` / `partial_commit` / `custom_phrase` / `input_statistics` / `random_tools` / `super_comment_preedit` / `version_display` / `set_input_types` | 全量 init 无隐藏错误；前序 W3.7/W3.8 调用协议、候选 wire、配置、通知器、DB 语义 | `wanxiang_scripts_initialize_without_hidden_errors`、`wanxiang_partial_commit_truncates_input`、`wanxiang_super_lookup_initializes_and_translates` |

## 说明

- `wanxiang.user_predict.lua` 属于 v18.4+ 万象包；旧包无此文件时对应测试显式跳过并打印说明。
- 上游 `librime-lua/sample/lua` 所需对象/组件接口由
  `component_bridge_matches_sample_surface` 与 W3.1–W3.8 对象测试覆盖。
