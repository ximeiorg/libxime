# 方案配置覆盖情况（对照 schema.yaml 文档）

按 [schema.yaml 详解](https://rimeinn.github.io/rime/schema.html) 的模块顺序逐项核对。

状态含义：

- ✅ 已实现：配置项会被读取，行为可用；
- ⚠️ 部分实现：名字有了，但选项/边界行为不全；
- ❌ 缺失：没有实现，配了也不生效。

> 核验方式：先读代码确认配置项是否被消费，再用真实 `rime-wubi 2.2.2` 方案包跑
> `cargo test -p api --test align_rime_wubi`（1000 条编码与基准逐条比对）验证行为。

## 一、方案描述 `schema`

| 配置项 | 状态 | 说明 |
| --- | --- | --- |
| name / schema_id / author / description / dependencies / version | ✅ | 方案列表与切换使用 |

## 二、开关 `switches`

| 配置项 | 状态 | 说明 |
| --- | --- | --- |
| `switches`（name/states/reset/options） | ⚠️ | 开关名与 reset 已读；`states` 只用于展示，多选开关（`options`）未验证 |
| `key_binder` 的 `toggle` | ✅ | 切换开关 |
| `set_option` / `unset_option` | ✅ | 多选开关 |

待办：

- [ ] 多选开关（`options` + `states`）在方案选单/状态栏的呈现
- [ ] `switches` 的 `reset` 在切方案、重新部署后的行为核对

## 三、处理器 `engine/processors`

| 组件 | 状态 | 说明 |
| --- | --- | --- |
| `ascii_composer` | ✅ | Shift/CapsLock 切换、临时西文态；切换键缺失时回落 default 预设 |
| `recognizer` | ✅ | `patterns` 已读 |
| `key_binder` | ⚠️ | `send`/`toggle`/`select` 可用；`send_sequence` 缺失 |
| `speller` | ✅ | alphabet/initials/finals/delimiter/algebra/max_code_length/auto_select(_pattern)/use_space |
| `punctuator` | ✅ | `full_shape`/`half_shape` 映射、`commit` 直出、`pair` 交替上屏 |
| `selector` | ✅ | 数字选字、上下定位 |
| `navigator` | ✅ | 光标移动 |
| `express_editor` | ✅ | 按 `editor/bindings` 分派动作：confirm / commit_comment / commit_raw_input / commit_script_text / commit_composition / revert / back / back_syllable / delete / cancel |
| `fluid_editor` | ❌ | 目前用 `express_editor` 顶替，句式流（空格断词）未实现 |
| `chord_composer` | ✅ | alphabet/algebra/output_format/prompt_format |
| `lua_processor` | ✅ | `lua_processor@module` |

待办：

- [ ] `key_binder` 的 `send_sequence`
- [x] `express_editor`：`editor/bindings` + 各动作（`toggle_selection` / `delete_candidate` 暂未实现）
- [x] `punctuator` 的 `full_shape` / `half_shape` / `pair`（核对后确认已实现）
- [ ] `fluid_editor`（句式流编辑器）

## 四、分段器 `engine/segmentors`

| 组件 | 状态 | 说明 |
| --- | --- | --- |
| `ascii_segmentor` | ✅ | 西文模式整段上屏 |
| `matcher` | ✅ | 配合 recognizer |
| `abc_segmentor` | ✅ | 基本分段 + `extra_tags`（反查按 tag 触发） |
| `punct_segmentor` | ❌ | 未实现，标点不走分段流程 |
| `fallback_segmentor` | ✅ | |
| `affix_segmentor@tag` | ⚠️ | 基本可用；`tips`/`closing_tips` 未验证 |
| `lua_segmentor` | ✅ | |

待办（**P0**）：

- [x] `abc_segmentor: extra_tags`；反查翻译器按 tag 触发（tag 未配置时保持旧行为）
- [ ] `punct_segmentor` + `punct_translator`
- [ ] `affix_segmentor` 的 `tips` / `closing_tips`

## 五、翻译器 `engine/translators`

| 组件 | 状态 | 说明 |
| --- | --- | --- |
| `table_translator` | ✅ | 码表查询、补全、用户词典 |
| `script_translator` | ✅ | 音节切分 + 查询 |
| `echo_translator` | ✅ | |
| `punct_translator` | ❌ | 未实现 |
| `history_translator` | ✅ | size/input 待核对 |
| `reverse_lookup_translator` | ✅ | |
| `lua_translator@module` | ✅ | |

翻译器配置项：

| 配置项 | 状态 |
| --- | --- |
| enable_charset_filter / enable_encoder / encode_commit_history / max_phrase_length / enable_completion | ✅ |
| sentence_over_completion / strict_spelling / disable_user_dict_for_patterns / enable_sentence / enable_user_dict | ✅ |
| dictionary / prism / user_dict / spelling_hints / always_show_comments | ✅ |
| initial_quality / max_homophones / max_homographs / contextual_suggestions | ✅ |
| `preedit_format` | ❌ 未读取 |
| `comment_format` | ⚠️ 反查/简繁过滤器里有，翻译器主配置待核对 |
| `db_class`（tabledb 文本用户词典） | ❌ 未实现 |
| `enable_correction` | ⚠️ 只在缺省逻辑里出现 |

待办：

- [ ] `preedit_format` / `comment_format`
- [ ] `db_class: tabledb`
- [ ] `enable_correction`

## 六、过滤器 `engine/filters`

| 组件 | 状态 | 说明 |
| --- | --- | --- |
| `uniquifier` | ⚠️ | 去重函数存在；是否按组件名注册待核对 |
| `single_char_filter` | ✅ | |
| `simplifier@name` | ⚠️ | `option_name`/`opencc_config`/`tags` 可用；`tips`/`comment_format`/`allow_erase_comment`/`show_in_comment`/`excluded_types` 未实现 |
| `reverse_lookup_filter` | ⚠️ | 基本提示码可用；`overwrite_comment`/`apply_comment` 未实现 |
| `cjk_minifier` | ❌ | 未实现 |
| `lua_filter@module` | ✅ | |

待办：

- [ ] `simplifier` 的 `tips` / `comment_format` / `allow_erase_comment` / `show_in_comment` / `excluded_types`
- [ ] `reverse_lookup_filter` 的 `overwrite_comment` / `apply_comment`
- [ ] `cjk_minifier`

## 七、其它

| 项目 | 状态 |
| --- | --- |
| `speller` 全部选项 | ✅ |
| `chord_composer` 全部选项 | ✅ |
| `recognizer` 的 `import_preset` | ⚠️ 预设导入走编译期 include，待核对 |
| `grammar`（language / collocation_max_length / collocation_min_length） | ⚠️ 仅有基础支持，待核对 |

## TODO（按优先级）

**P0 影响输入可用性**

- [ ] `abc_segmentor: extra_tags`，并把反查翻译器恢复成「按 tag 触发」
- [ ] `express_editor`: `commit_comment` / `commit_script_text` / `back_syllable`
- [ ] `punctuator`: `full_shape` / `half_shape` / `use_space` / `pair`

**P1 影响候选正确性**

- [ ] `preedit_format` / `comment_format`
- [ ] `simplifier` 的 5 个选项；`reverse_lookup_filter` 的 2 个选项
- [ ] `cjk_minifier`；`db_class: tabledb`
- [ ] `key_binder`: `send_sequence`

**P2 边缘功能**

- [ ] `fluid_editor`
- [ ] `punct_segmentor` + `punct_translator`
- [ ] `grammar` 细分参数、`affix_segmentor` 的 tips
