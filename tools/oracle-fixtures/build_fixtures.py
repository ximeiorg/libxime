#!/usr/bin/env python3
"""W0.4 分层夹具生成器：只写文本素材与规则，不依赖机器私有数据。

用法：
  python3 tools/oracle-fixtures/build_fixtures.py <out_dir>

生成 `<out_dir>/synthetic/`（最小合成方案 + 各组件/插件最小方案 + grammar/predict
二进制资源）。真实五笔/万象/T9 套件使用各自的 `prepare_*.sh` 或调用方提供的
数据目录，不把大词典和用户数据复制进仓库。
"""

import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]

DICT = """---
name: test
version: "1"
sort: by_weight
...
你\tni\t100
好\thao\t90
你好\tnihao\t80
吗\tma\t70
百\tbai\t50
度\tdu\t50
百度\tbaidu\t80
死\tsi\t60
了\tle\t80
吧\tba\t70
世\tshi\t60
界\tjie\t60
世界\tshijie\t80
哈\tha\t50
㓎\tha\t50
㓎哈\tha ha\t60
十\tshi\t50
是\tshi\t80
中\tzhong\t50
国\tguo\t50
中国\tzhongguo\t80
人\tren\t70
民\tmin\t60
人民\trenmin\t80
我\two\t90
爱\tai\t70
北\tbei\t50
京\tjing\t50
北京\tbeijing\t70
诺\tno\t80
把\tba\t80
"""

GRAMMAR_CONFIG = (
    "grammar:\n"
    "  language: zh\n"
    "  collocation_max_length: 8\n"
    "  collocation_min_length: 2\n"
    "  collocation_penalty: -15\n"
    "  non_collocation_penalty: -6\n"
    "  weak_collocation_penalty: -100\n"
    "  rear_penalty: -20\n"
)

SCHEMA_PREFIX = """# Rime schema
schema:
  schema_id: {id}
  name: {name}
  version: "1"
switches:
  - name: ascii_mode
    reset: 0
    states: [中文, 英文]
  - name: full_shape
    states: [半角, 全角]
  - name: ascii_punct
    reset: 0
    states: [中文标点, 英文标点]
"""

STANDARD_PROCESSORS = """engine:
  processors:
    - ascii_composer
    - recognizer
    - key_binder
    - speller
    - punctuator
    - selector
    - navigator
    - express_editor
"""

STANDARD_SEGMENTORS = """  segmentors:
    - ascii_segmentor
    - matcher
    - abc_segmentor
    - punct_segmentor
    - fallback_segmentor
"""


def write(path: Path, text: str) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(text, encoding="utf-8")


MINIMAL_REVERSE_SCHEMA = (
    SCHEMA_PREFIX.format(id="minimal_reverse", name="反查翻译器最小方案")
    + """engine:
  processors:
    - ascii_composer
    - recognizer
    - key_binder
    - speller
    - punctuator
    - selector
    - navigator
    - express_editor
  segmentors:
    - abc_segmentor
  translators:
    - reverse_lookup_translator
  filters:
    - uniquifier
abc_segmentor:
  extra_tags: [reverse_lookup]
reverse_lookup:
  dictionary: test
  target: translator
  tags: [reverse_lookup]
translator:
  dictionary: test
speller:
  alphabet: zyxwvutsrqponmlkjihgfedcba
  delimiter: "'"
menu:
  page_size: 5
"""
)


def minimal_schema(schema_id: str, name: str, translator: str, extra: str = "") -> str:
    return (
        SCHEMA_PREFIX.format(id=schema_id, name=name)
        + STANDARD_PROCESSORS
        + STANDARD_SEGMENTORS
        + "  translators:\n"
        + "    - punct_translator\n"
        + f"    - {translator}\n"
        + "  filters:\n"
        + "    - uniquifier\n"
        + extra
        + """
speller:
  alphabet: zyxwvutsrqponmlkjihgfedcba
  delimiter: " '"
translator:
  dictionary: test
  enable_user_dict: true
  enable_sentence: true
menu:
  page_size: 5
punctuator:
  half_shape:
    ".": ["。", "．"]
    ",": ["，", "、"]
    "!": ["！"]
    "?": ["？"]
key_binder:
  bindings:
    - {when: has_menu, accept: minus, send: Page_Up}
    - {when: has_menu, accept: equal, send: Page_Down}
    - {when: composing, accept: Tab, send: Right}
    - {when: composing, accept: ISO_Left_Tab, send: Left}
recognizer:
  patterns:
    url: "^https?://[a-z0-9./?=&_-]+$"
    email: "^[a-z0-9._%+-]+@[a-z0-9.-]+\\\\.[a-z]{2,}$"
"""
    )


def build_synthetic(out: Path) -> None:
    out.mkdir(parents=True, exist_ok=True)
    write(out / "test.dict.yaml", DICT)
    cmd = [
        "cargo",
        "run",
        "--quiet",
        "-p",
        "oracle-diff",
        "--bin",
        "w0_assets",
        "--",
        str(out),
    ]
    subprocess.run(cmd, cwd=ROOT, check=True)

    schemas = {
        "minimal": minimal_schema("minimal", "最小脚本方案", "script_translator"),
        "minimal_table": minimal_schema(
            "minimal_table",
            "最小码表方案",
            "table_translator",
        ),
        # W1.7 increment 4：码表造句簇——`sentence_over_completion` 句插补全
        # 词前 / `enable_sentence` 关闭对照（同源 `minimal_table`）。
        "minimal_table_over": minimal_schema(
            "minimal_table_over",
            "最小码表插队方案",
            "table_translator",
        ).replace(
            "  enable_sentence: true\n",
            "  enable_sentence: true\n  sentence_over_completion: true\n",
            1,
        ),
        "minimal_table_off": minimal_schema(
            "minimal_table_off",
            "最小码表无造句方案",
            "table_translator",
        ).replace("  enable_sentence: true\n", "  enable_sentence: false\n", 1),
        # W1.7 increment 5：码表 `enable_charset_filter`——主翻译/造句过滤
        # 扩展 CJK 词（同源 `minimal_table` 对照）。
        "minimal_table_charset": minimal_schema(
            "minimal_table_charset",
            "最小码表字符集过滤方案",
            "table_translator",
        ).replace(
            "  enable_sentence: true\n",
            "  enable_sentence: true\n  enable_charset_filter: true\n",
            1,
        ),
        # W1.7 increment 5：charset/single_char filter 引擎组件（词典带扩展
        # CJK 词 㓎/㓎哈，输入 ha 时对照过滤效果）。
        "minimal_charset": minimal_schema(
            "minimal_charset",
            "扩展字符集过滤方案",
            "script_translator",
            "    - charset_filter\n",
        ),
        "minimal_single_char": minimal_schema(
            "minimal_single_char",
            "单字优先方案",
            "table_translator",
            "    - single_char_filter\n",
        ),
        # W1.8：CapsLock 模式切换。`caps` 配了 `ascii_composer/switch_key`，
        # `caps_old` 额外开 `good_old_caps_lock`（按键透传给系统）。
        "caps": minimal_schema("caps", "CapsLock 切换样式方案", "script_translator").replace(
            "switches:\n",
            "ascii_composer:\n  switch_key:\n    Caps_Lock: clear\nswitches:\n",
            1,
        ),
        "caps_old": minimal_schema(
            "caps_old", "CapsLock 旧式大写方案", "script_translator"
        ).replace(
            "switches:\n",
            "ascii_composer:\n  good_old_caps_lock: true\n  switch_key:\n    Caps_Lock: clear\nswitches:\n",
            1,
        ),
        # W1.8：方案切换（`key_binder` 的 `select:` 绑定）。
        "minimal_select": minimal_schema(
            "minimal_select", "方案切换方案", "script_translator"
        ).replace(
            "    - {when: has_menu, accept: minus, send: Page_Up}\n",
            "    - {when: always, accept: Control+o, select: minimal_table}\n"
            "    - {when: has_menu, accept: minus, send: Page_Up}\n",
            1,
        ),
        # W1.8：`ascii_composer/bindings` 自定义上屏绑定；`bind_noop` 用
        # `noop` 解除绑定。
        "bind": minimal_schema("bind", "绑定上屏方案", "script_translator").replace(
            "switches:\n",
            "ascii_composer:\n"
            "  switch_key:\n"
            "    Shift_L: inline_ascii\n"
            "  bindings:\n"
            "    Control+slash: commit_raw_input\n"
            "    Alt+g: commit_raw_input_with_space\n"
            "switches:\n",
            1,
        ),
        "bind_noop": minimal_schema("bind_noop", "绑定解除方案", "script_translator").replace(
            "switches:\n",
            "ascii_composer:\n"
            "  bindings:\n"
            "    Control+slash: noop\n"
            "switches:\n",
            1,
        ),
        "minimal_grammar": minimal_schema(
            "minimal_grammar",
            "带语法模型",
            "script_translator",
        ).replace(
            "engine:\n",
            GRAMMAR_CONFIG + "engine:\n",
            1,
        ),
        "minimal_contextual": minimal_schema(
            "minimal_contextual",
            "上下文建议",
            "script_translator",
        )
        .replace(
            "engine:\n",
            GRAMMAR_CONFIG + "engine:\n",
            1,
        )
        .replace(
            "  dictionary: test\n",
            "  dictionary: test\n  contextual_suggestions: true\n",
            1,
        ),
        "minimal_grammar_missing": minimal_schema(
            "minimal_grammar_missing",
            "缺失语法模型",
            "script_translator",
        ).replace("engine:\n", "grammar:\n  language: absent-model\nengine:\n", 1),
        "minimal_affix": (
            SCHEMA_PREFIX.format(id="minimal_affix", name="前后缀分词")
            + """engine:
  segmentors:
    - abc_segmentor
    - affix_segmentor@pinyin
pinyin:
  tag: abc
  prefix: "p"
  suffix: "e"
  tips: "【汉拼】"
  closing_tips: "【结束】"
translator:
  dictionary: test
"""
        ),
        "minimal_predict": minimal_schema(
            "minimal_predict",
            "预测插件最小方案",
            "script_translator",
        )
        .replace(
            "engine:\n  processors:\n",
            "engine:\n  processors:\n    - predictor\n",
            1,
        )
        .replace(
            "translator:\n",
            "predictor:\n  db: predict.db\n  max_iterations: 3\ntranslator:\n",
            1,
        ),
        "minimal_lua": minimal_schema(
            "minimal_lua",
            "Lua 插件最小方案",
            "lua_translator@*extra",
            "",
        )
        .replace(
            "  filters:\n    - uniquifier\n",
            "  filters:\n    - lua_filter@*rewrite\n    - uniquifier\n",
            1,
        )
        .replace(
            "  translators:\n    - punct_translator\n    - lua_translator@*extra\n",
            "  translators:\n    - punct_translator\n    - script_translator\n    - lua_translator@*extra\n",
            1,
        ),
        "minimal_reverse": MINIMAL_REVERSE_SCHEMA,
        # W1.7 increment 5：`reverse_lookup_filter` 引擎组件（同源方案加
        # filter，反查候选补注释）。
        "minimal_reverse_filter": MINIMAL_REVERSE_SCHEMA.replace(
            "  filters:\n    - uniquifier\n",
            "  filters:\n    - reverse_lookup_filter\n    - uniquifier\n",
            1,
        ),
        "minimal_correction": (
            SCHEMA_PREFIX.format(id="minimal_correction", name="纠错插件最小方案")
            + """engine:
  processors:
    - ascii_composer
    - recognizer
    - key_binder
    - speller
    - punctuator
    - selector
    - navigator
    - express_editor
  segmentors:
    - abc_segmentor
  translators:
    - correction_translator
translator:
  dictionary: test
correction:
  enable: true
  margin: 0.0
  min_frac_word: 0.0
  min_frac_prefix: 0.0
  max_candidates: 5
menu:
  page_size: 5
"""
        ),
        "minimal_t9": (
            SCHEMA_PREFIX.format(id="minimal_t9", name="T9 最小状态机方案")
            + """engine:
  processors:
    - t9_processor
    - ascii_composer
    - recognizer
    - key_binder
    - speller
    - punctuator
    - selector
    - navigator
    - express_editor
  segmentors:
    - ascii_segmentor
    - matcher
    - abc_segmentor
    - punct_segmentor
    - fallback_segmentor
  translators:
    - t9_date_translator
    - punct_translator
    - script_translator
  filters:
    - t9_filter
    - uniquifier
speller:
  alphabet: zyxwvutsrqponmlkjihgfedcba9876543210
  initials: zyxwvutsrqponmlkjihgfedcba9876543210
  delimiter: " '"
  algebra:
    - abbrev/^([a-z]).+$/$1/
    - abbrev/^([zcs]h).+$/$1/
    - derive/[abc]/2/
    - derive/[def]/3/
    - derive/[hgi]/4/
    - derive/[jkl]/5/
    - derive/[omn]/6/
    - derive/[pqrs]/7/
    - derive/[tuv]/8/
    - derive/[wxyz]/9/
translator:
  dictionary: test
  prism: test
  spelling_hints: 100
  always_show_comments: true
  preedit_format:
    - xlit/ABCDEFGHIJKLMNOPQRSTUVWXYZ/abcdefghijklmnopqrstuvwxyz/
t9:
  isDisplayOriginalPreedit: false
  enable_date_translator: true
  date_translator:
    date: rq
    time: sj
    week: xq
    datetime: dt
    timestamp: ts
    lunar: nl
    idx: 2
menu:
  page_size: 5
punctuator:
  half_shape:
    ".": ["。", "．"]
    ",": ["，", "、"]
key_binder:
  bindings:
    - {when: has_menu, accept: 1, send: apostrophe}
"""
        ),
    }
    for schema_id, text in schemas.items():
        write(out / f"{schema_id}.schema.yaml", text)
    # 语法模型是二进制资产（Rime::Grammar/1.0），随 fixtures 一起分发。
    (out / "zh.gram").write_bytes((Path(__file__).parent / "zh.gram").read_bytes())
    schema_list = "\n".join(f"  - schema: {sid}" for sid in schemas)
    write(
        out / "default.yaml",
        "config_version: '1'\nschema_list:\n" + schema_list + "\nmenu:\n  page_size: 5\n",
    )
    write(
        out / "lua" / "rewrite.lua",
        """local M = {}
function M.func(input, env)
  for cand in input:iter() do
    cand.text = cand.text .. "!"
    yield(cand)
  end
end
return M
""",
    )
    write(
        out / "lua" / "extra.lua",
        """local M = {}
function M.func(input, segment, env)
  yield({ type = "lua", text = "L" .. input, comment = "luatr", start = 0, _end = #input })
end
return M
""",
    )


def main() -> int:
    if len(sys.argv) != 2:
        print("usage: build_fixtures.py <out_dir>", file=sys.stderr)
        return 2
    out = Path(sys.argv[1]).resolve() / "synthetic"
    build_synthetic(out)
    print(f"synthetic fixtures: {out}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
