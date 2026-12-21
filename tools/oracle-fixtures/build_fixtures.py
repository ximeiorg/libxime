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

COMPARE_DICT = """---
name: compare
version: "1"
sort: original
...
甲\tab\t10
乙\tc\t10
丙\ta\t10
丁\tbc\t10
"""

EXCLUDE_DICT = """---
name: exclude
version: "1"
sort: original
...
甲乙\tjiayi\t50
丙\tbing\t50
"""

AUTO_DICT = """---
name: auto
version: "1"
sort: original
...
你\tni\t10
"""

AUTO_MULTI_DICT = """---
name: auto_multi
version: "1"
sort: original
...
你\tni\t20
泥\tni\t10
你哈\tniha\t5
"""

# W2.5 FindEarlierMatch 递归分支：首次缩到 `ni` 提交「你」后余串 `hz`
# 无菜单，但 `h` 命中表类「哈」，递归再提交一次（一次按键两段上屏）。
AUTO_RECURSE_DICT = """---
name: auto_recurse
version: "1"
sort: original
...
你\tni\t20
你哈\tniha\t5
哈\th\t10
"""

# W2.5 user_table 候选编码串：先 table 提交「哈」学习 `ha→哈`，再次
# 输入 ha 时复用前次匹配提交 user_table 候选——其 code_string 须取
# userdb 存储串（C++ `Phrase::code()` 对用户词返回音节串），否则重复
# 提交的学习（c=2、d 衰减累积）丢失。
AUTO_SPLIT_DICT = """---
name: auto_split
version: "1"
sort: original
...
你\tni\t20
哈\tha\t20
你哈\tniha\t5
"""

ENCODED_DICT = """---
name: encoded
version: "1"
sort: by_weight
encoder:
  rules:
    - length_equal: 2
      formula: "AaBa"
    - length_equal: 3
      formula: "AaBaCa"
  exclude_patterns:
    - "^x.*$"
...
你\tni\t100
好\thao\t100
哈\tha\t90
泥\tni\t80
"""

PAGED_DICT = """---
name: paged
version: "1"
sort: by_weight
...
你\tni\t100
泥\tni\t90
尼\tni\t80
拟\tni\t70
腻\tni\t60
逆\tni\t50
匿\tni\t40
"""

TRAD_DICT = """---
name: trad
version: "1"
sort: original
...
裡	li	10
裏	li	8
體	ti	10
電話	dianhua	10
臺	tai	10
"""

SIMP_DICT = """---
name: simp
version: "1"
sort: original
...
发	fa	10
后	hou	10
干	gan	10
里	li	10
头发	toufa	10
"""

COMPAT_DICT = """---
name: compat
version: "1"
sort: original
...
豈	kao	10
兀	wu	10
"""

CORR_MANY_DICT = """---
name: corr_many
version: "1"
sort: by_weight
...
波	bo	100
诺	no	90
你	ni	80
比	bi	70
窝	vo	60
微	vi	50
哦	ob	40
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


def simplifier_schema(schema_id: str, name: str, extra: str) -> str:
    return (
        minimal_schema(schema_id, name, "script_translator")
        .replace(
            "  filters:\n    - uniquifier\n",
            "  filters:\n    - uniquifier\n    - simplifier@simplifier\n",
            1,
        )
        .replace("translator:\n  dictionary: test\n", "translator:\n  dictionary: trad\n", 1)
        + "simplifier:\n  opencc_config: t2s.json\n"
        + extra
    )


def simplifier_s2t_schema(schema_id: str, name: str, extra: str = "  tips: all\n") -> str:
    return (
        minimal_schema(schema_id, name, "script_translator")
        .replace(
            "  filters:\n    - uniquifier\n",
            "  filters:\n    - uniquifier\n    - simplifier@simplifier\n",
            1,
        )
        .replace("translator:\n  dictionary: test\n", "translator:\n  dictionary: simp\n", 1)
        + "simplifier:\n  opencc_config: s2t.json\n"
        + extra
    )


def simplifier_t2s_dict_schema(schema_id: str, name: str, dictionary: str) -> str:
    return (
        minimal_schema(schema_id, name, "script_translator")
        .replace(
            "  filters:\n    - uniquifier\n",
            "  filters:\n    - uniquifier\n    - simplifier@simplifier\n",
            1,
        )
        .replace(
            "translator:\n  dictionary: test\n",
            f"translator:\n  dictionary: {dictionary}\n",
            1,
        )
        + "simplifier:\n  opencc_config: t2s.json\n  tips: all\n"
    )
# W2.6：上下文建议批量补充方案的大码表——单码 `a` 40 个互异词条，
# 配合 `menu/page_size: 50` 观察 C++ Replenish 32 上限的逐批补充。
CONTEXTUAL_DICT = """---
name: contextual
version: "1"
sort: by_weight
...
你	ni	100
匐	a	50
匑	a	51
匒	a	52
匓	a	53
匔	a	54
匕	a	55
化	a	56
北	a	57
匘	a	58
匙	a	59
匚	a	60
匛	a	61
匜	a	62
匝	a	63
匞	a	64
匟	a	65
匠	a	66
匡	a	67
匢	a	68
匣	a	69
匤	a	70
匥	a	71
匦	a	72
匧	a	73
匨	a	74
匩	a	75
匪	a	76
匫	a	77
匬	a	78
匭	a	79
匮	a	80
匯	a	81
匰	a	82
匱	a	83
匲	a	84
匳	a	85
匴	a	86
匵	a	87
匶	a	88
匷	a	89
"""


def build_synthetic(out: Path) -> None:
    out.mkdir(parents=True, exist_ok=True)
    write(out / "test.dict.yaml", DICT)
    write(out / "compare.dict.yaml", COMPARE_DICT)
    write(out / "exclude.dict.yaml", EXCLUDE_DICT)
    write(out / "auto.dict.yaml", AUTO_DICT)
    write(out / "auto_multi.dict.yaml", AUTO_MULTI_DICT)
    write(out / "auto_recurse.dict.yaml", AUTO_RECURSE_DICT)
    write(out / "auto_split.dict.yaml", AUTO_SPLIT_DICT)
    write(out / "paged.dict.yaml", PAGED_DICT)
    write(out / "encoded.dict.yaml", ENCODED_DICT)
    write(out / "contextual.dict.yaml", CONTEXTUAL_DICT)
    write(out / "trad.dict.yaml", TRAD_DICT)
    write(out / "simp.dict.yaml", SIMP_DICT)
    write(out / "corr_many.dict.yaml", CORR_MANY_DICT)
    write(out / "compat.dict.yaml", COMPAT_DICT)
    # W2.8-O：OpenCC 夹具数据（t2s 配置 + 官方 ocd2，约 104KB）。
    opencc_src = Path(__file__).parent / "opencc"
    opencc_dst = out / "opencc"
    opencc_dst.mkdir(exist_ok=True)
    for item in opencc_src.iterdir():
        if item.is_file():
            (opencc_dst / item.name).write_bytes(item.read_bytes())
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
        # W2.7-S：单选开关组（`options` 形态），供 Switcher radio 归一/持久化差分。
        "minimal_radio": minimal_schema(
            "minimal_radio", "开关单选方案", "script_translator"
        ).replace(
            """switches:
  - name: ascii_mode
    reset: 0
    states: [中文, 英文]
  - name: full_shape
    states: [半角, 全角]
  - name: ascii_punct
    reset: 0
    states: [中文标点, 英文标点]
""",
            """switches:
  - options: [zh, en]
    states: [中文, 英文]
    abbrev: [中, 英]
""",
            1,
        ),
        # W2.8-O：simplifier + OpenCC 差分（t2s.json + 繁体词典）。
        "minimal_simplifier": minimal_schema(
            "minimal_simplifier", "简体化试验方案", "script_translator"
        )
        .replace(
            "  filters:\n    - uniquifier\n",
            "  filters:\n    - uniquifier\n    - simplifier@simplifier\n",
            1,
        )
        .replace(
            "translator:\n  dictionary: test\n",
            "translator:\n  dictionary: trad\n",
            1,
        )
        + "simplifier:\n  opencc_config: t2s.json\n  tips: all\n",
        "minimal_simplifier_none": simplifier_schema(
            "minimal_simplifier_none", "简体化无提示方案", "  tips: none\n"
        ),
        "minimal_simplifier_char": simplifier_schema(
            "minimal_simplifier_char", "简体化单字提示方案", "  tips: char\n"
        ),
        "minimal_simplifier_comment": simplifier_schema(
            "minimal_simplifier_comment",
            "简体化原文保留注释方案",
            "  tips: all\n  show_in_comment: true\n",
        ),
        "minimal_simplifier_format": simplifier_schema(
            "minimal_simplifier_format",
            "简体化注释格式方案",
            "  tips: all\n  comment_format:\n"
            "    - xform/^(.*)$/<$1>/\n",
        ),
        "minimal_simplifier_excluded": simplifier_schema(
            "minimal_simplifier_excluded",
            "简体化排除短语方案",
            "  tips: all\n  excluded_types: [phrase]\n",
        ),
        "minimal_simplifier_option": simplifier_schema(
            "minimal_simplifier_option",
            "简体化自定义选项方案",
            "  tips: all\n  option_name: simp_x\n",
        ),
        "minimal_simplifier_s2t": simplifier_s2t_schema(
            "minimal_simplifier_s2t", "繁体化多译方案"
        ),
        "minimal_simplifier_compat": simplifier_t2s_dict_schema(
            "minimal_simplifier_compat", "兼容字归一化方案", "compat"
        ),
        "minimal_simplifier_inherit_on": simplifier_s2t_schema(
            "minimal_simplifier_inherit_on",
            "繁体化保留原注释方案",
            "  tips: none\n  inherit_comment: true\n",
        ).replace(
            "translator:\n  dictionary: simp\n",
            "translator:\n  dictionary: simp\n"
            "  spelling_hints: 1\n  always_show_comments: true\n",
            1,
        ),
        "minimal_simplifier_inherit_off": simplifier_s2t_schema(
            "minimal_simplifier_inherit_off",
            "繁体化丢弃原注释方案",
            "  tips: none\n  inherit_comment: false\n",
        ).replace(
            "translator:\n  dictionary: simp\n",
            "translator:\n  dictionary: simp\n"
            "  spelling_hints: 1\n  always_show_comments: true\n",
            1,
        ),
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
        # W2.3/W2.4：等权切分时码表 Poet 的 LeftAssociateCompare 平局规则。
        "minimal_table_compare": minimal_schema(
            "minimal_table_compare",
            "等权码表平局方案",
            "table_translator",
        ).replace("  dictionary: test\n", "  dictionary: compare\n", 1),
        "minimal_table_homographs": minimal_schema(
            "minimal_table_homographs",
            "码表同音词上限方案",
            "table_translator",
        ).replace(
            "translator:\n  dictionary: test\n",
            "translator:\n  dictionary: test\n  max_homographs: 2\n",
            1,
        ),
        "minimal_script_compare": minimal_schema(
            "minimal_script_compare",
            "等权脚本平局方案",
            "script_translator",
        ).replace("  dictionary: test\n", "  dictionary: compare\n", 1),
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
        "minimal_cjk_minifier": minimal_schema(
            "minimal_cjk_minifier",
            "CJK 过滤别名方案",
            "script_translator",
            "    - cjk_minifier\n",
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
        "minimal_select_alt": minimal_schema(
            "minimal_select_alt",
            "自定义选词键方案",
            "script_translator",
        ).replace(
            "menu:\n  page_size: 5\n",
            "menu:\n  page_size: 5\n  alternative_select_keys: \"asdf\"\n",
            1,
        ),
        "minimal_editor_char_noop": minimal_schema(
            "minimal_editor_char_noop",
            "编辑器字符处理器 noop 方案",
            "script_translator",
        ).replace(
            "menu:\n",
            "editor:\n  char_handler: noop\nmenu:\n",
            1,
        ),
        "minimal_fluid": minimal_schema(
            "minimal_fluid",
            "句式流编辑器方案",
            "script_translator",
        ).replace("    - express_editor\n", "    - fluid_editor\n", 1),
        "minimal_fluid_core": minimal_schema(
            "minimal_fluid_core",
            "句式流核心词学习方案",
            "script_translator",
        )
        .replace(
            "translator:\n  dictionary: test\n",
            "translator:\n  dictionary: test\n  core_word_length: 2\n",
            1,
        )
        .replace("    - express_editor\n", "    - fluid_editor\n", 1),
        "minimal_script_correction": minimal_schema(
            "minimal_script_correction",
            "脚本近邻纠错方案",
            "script_translator",
        ).replace(
            "translator:\n  dictionary: test\n",
            "translator:\n  dictionary: test\n  enable_correction: true\n",
            1,
        ),
        "minimal_script_correction_many": minimal_schema(
            "minimal_script_correction_many",
            "脚本近邻纠错多候选限流方案",
            "script_translator",
        ).replace(
            "translator:\n  dictionary: test\n",
            "translator:\n  dictionary: corr_many\n  enable_correction: true\n",
            1,
        ).replace("menu:\n  page_size: 5\n", "menu:\n  page_size: 10\n", 1),
        "minimal_fluid_hints": minimal_schema(
            "minimal_fluid_hints",
            "句式流全注释方案",
            "script_translator",
        )
        .replace(
            "translator:\n  dictionary: test\n",
            "translator:\n  dictionary: test\n  spelling_hints: 1\n"
            "  always_show_comments: true\n",
            1,
        )
        .replace("    - express_editor\n", "    - fluid_editor\n", 1),
        "minimal_fluid_direct_char": minimal_schema(
            "minimal_fluid_direct_char",
            "句式流直接提交字符方案",
            "script_translator",
        )
        .replace("    - express_editor\n", "    - fluid_editor\n", 1)
        .replace(
            "menu:\n",
            "editor:\n  char_handler: direct_commit\nmenu:\n",
            1,
        ),
        "minimal_fluid_toggle_f5": minimal_schema(
            "minimal_fluid_toggle_f5",
            "句式流 F5 切换选择方案",
            "script_translator",
        )
        .replace("    - express_editor\n", "    - fluid_editor\n", 1)
        .replace(
            "menu:\n",
            "editor:\n  bindings:\n    F5: toggle_selection\nmenu:\n",
            1,
        ),
        "minimal_express_toggle_f5": minimal_schema(
            "minimal_express_toggle_f5",
            "表达流 F5 切换选择方案",
            "script_translator",
        ).replace(
            "menu:\n",
            "editor:\n  bindings:\n    F5: toggle_selection\nmenu:\n",
            1,
        ),
        "minimal_express_raw_f5": minimal_schema(
            "minimal_express_raw_f5",
            "表达流 F5 原始提交方案",
            "script_translator",
        ).replace(
            "menu:\n",
            "editor:\n  bindings:\n    F5: commit_raw_input\nmenu:\n",
            1,
        ),
        "minimal_express_script_f5": minimal_schema(
            "minimal_express_script_f5",
            "表达流 F5 脚本文本方案",
            "script_translator",
        ).replace(
            "menu:\n",
            "editor:\n  bindings:\n    F5: commit_script_text\nmenu:\n",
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
        # W2.1：`max_sentences`/`sentence_cutoff_threshold` 多句候选。
        "minimal_multi_sentence": minimal_schema(
            "minimal_multi_sentence",
            "多句候选方案",
            "script_translator",
        )
        .replace(
            "engine:\n",
            GRAMMAR_CONFIG + "engine:\n",
            1,
        )
        .replace(
            "  dictionary: test\n",
            "  dictionary: test\n  max_sentences: 4\n  sentence_cutoff_threshold: 0.5\n",
            1,
        ),
        # W2.2：脚本翻译器不读取 `enable_sentence`（该开关仅码表翻译器生效）。
        "minimal_script_sentence_off": minimal_schema(
            "minimal_script_sentence_off",
            "脚本关闭造句开关对照方案",
            "script_translator",
        ).replace(
            "  enable_sentence: true\n",
            "  enable_sentence: false\n",
            1,
        ),
        # W2.2：脚本翻译器 `canonicalize` 拼写投影（输入别名映射到词典音节）。
        "minimal_canonicalize": minimal_schema(
            "minimal_canonicalize",
            "拼写归一化方案",
            "script_translator",
        ).replace(
            "translator:\n  dictionary: test\n",
            "translator:\n  dictionary: test\n  canonicalize:\n    - \"derive/^nii$/ni/\"\n",
            1,
        ),
        "minimal_script_no_completion": minimal_schema(
            "minimal_script_no_completion",
            "关闭补全方案",
            "script_translator",
        )
        .replace(
            "translator:\n  dictionary: test\n",
            "translator:\n  dictionary: test\n  enable_completion: false\n",
            1,
        ),
        "minimal_speller_use_space": minimal_schema(
            "minimal_speller_use_space",
            "空格作为拼写字符方案",
            "script_translator",
        )
        .replace(
            "speller:\n  alphabet: zyxwvutsrqponmlkjihgfedcba\n  delimiter: \" '\"\n",
            "speller:\n  alphabet: zyxwvutsrqponmlkjihgfedcba\n  delimiter: \"'\"\n  use_space: true\n",
            1,
        ),
        "minimal_punct_space": minimal_schema(
            "minimal_punct_space",
            "标点空格方案",
            "script_translator",
        ).replace(
            "punctuator:\n  half_shape:\n",
            "punctuator:\n  use_space: true\n  half_shape:\n    \" \": { commit: \"　\" }\n",
            1,
        ),
        "minimal_punct_pair_quote": minimal_schema(
            "minimal_punct_pair_quote",
            "配对引号方案",
            "script_translator",
        )
        .replace(
            "speller:\n  alphabet: zyxwvutsrqponmlkjihgfedcba\n  delimiter: \" '\"\n",
            "speller:\n  alphabet: zyxwvutsrqponmlkjihgfedcba\n  delimiter: \" \"\n",
            1,
        )
        .replace(
            "punctuator:\n  half_shape:\n",
            "punctuator:\n  half_shape:\n    \"'\": { pair: ['‘', '’'] }\n",
            1,
        ),
        "minimal_punct_value": minimal_schema(
            "minimal_punct_value",
            "唯一标点直出方案",
            "script_translator",
        ).replace(
            "    \".\": [\"。\", \"．\"]\n",
            "    \".\": \"。\"\n",
            1,
        ),
        "minimal_digit_separator": minimal_schema(
            "minimal_digit_separator",
            "数字分隔符提交方案",
            "script_translator",
        ).replace(
            "punctuator:\n  half_shape:\n",
            "punctuator:\n  digit_separator_action: commit\n  half_shape:\n",
            1,
        ),
        # W2.5：默认 digit_separator_action（非 commit）→ Forward 留 punct_number
        # 段，下一数字键 AbortComposition+PushInput 合并提交。
        "minimal_digit_separator_fwd": minimal_schema(
            "minimal_digit_separator_fwd",
            "数字分隔符前移方案",
            "script_translator",
        ),
        # W2.2：spelling_hints 的原始拼写按 translator/delimiter 首字符连接。
        "minimal_spelling_delimiter": minimal_schema(
            "minimal_spelling_delimiter",
            "拼写提示分隔符方案",
            "script_translator",
        ).replace(
            "translator:\n  dictionary: test\n",
            "translator:\n  dictionary: test\n  delimiter: \"'\"\n  spelling_hints: 3\n  always_show_comments: true\n",
            1,
        ),
        # W2.2：dictionary_exclude 词条不进入句候选 Poet 词图。
        "minimal_script_exclude": minimal_schema(
            "minimal_script_exclude",
            "句候选黑名单方案",
            "script_translator",
        ).replace(
            "translator:\n  dictionary: test\n",
            "translator:\n  dictionary: exclude\n  dictionary_exclude:\n    - \"甲乙\"\n",
            1,
        ),
        # W2.2：max_word_length 超出学习词长上限的词条不写入用户库。
        "minimal_max_word_length": minimal_schema(
            "minimal_max_word_length",
            "学习词长上限方案",
            "script_translator",
        ).replace(
            "translator:\n  dictionary: test\n",
            "translator:\n  dictionary: test\n  max_word_length: 1\n",
            1,
        ),
        "minimal_core_word_length": minimal_schema(
            "minimal_core_word_length",
            "核心词长学习方案",
            "script_translator",
        )
        .replace(
            "translator:\n  dictionary: test\n",
            "translator:\n  dictionary: test\n  core_word_length: 4\n",
            1,
        ),
        "minimal_user_dict_off": minimal_schema(
            "minimal_user_dict_off",
            "关闭用户词典方案",
            "script_translator",
        )
        .replace(
            "translator:\n  dictionary: test\n  enable_user_dict: true\n",
            "translator:\n  dictionary: test\n  enable_user_dict: false\n",
            1,
        ),
        # W2.6：`reverse_lookup_filter@rev` 按实例命名空间读 `rev/dictionary`。
        "minimal_reverse_filter_ns": minimal_schema(
            "minimal_reverse_filter_ns",
            "反查滤镜实例命名空间方案",
            "script_translator",
        )
        .replace(
            "  filters:\n    - uniquifier\n",
            "  filters:\n    - reverse_lookup_filter@rev\n    - uniquifier\n",
            1,
        )
        .replace(
            "menu:\n",
            "rev:\n  dictionary: compare\nmenu:\n",
            1,
        ),
        # W2.6：两个 reverse_lookup_filter 实例顺序叠加（a 设置注释，b append）。
        "minimal_reverse_filter_multi": minimal_schema(
            "minimal_reverse_filter_multi",
            "反查滤镜叠加方案",
            "script_translator",
        )
        .replace(
            "  filters:\n    - uniquifier\n",
            "  filters:\n    - reverse_lookup_filter@a\n    - reverse_lookup_filter@b\n    - uniquifier\n",
            1,
        )
        .replace(
            "menu:\n",
            "a:\n  dictionary: test\n  comment_format:\n    - xform/^ni$/a/\n"
            "b:\n  dictionary: test\n  append_comment: true\n  comment_format:\n    - xform/^ni$/b/\n"
            "menu:\n",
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
        # W2.6：上下文建议补充口径——码表组类型 / fluid `GetTextBefore`
        # 前置文本 / >32 逐批补充（独立大码表与大页宽）。
        "minimal_contextual_table": minimal_schema(
            "minimal_contextual_table",
            "上下文建议码表方案",
            "table_translator",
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
        "minimal_contextual_fluid": minimal_schema(
            "minimal_contextual_fluid",
            "上下文建议流式方案",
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
        )
        .replace("    - express_editor\n", "    - fluid_editor\n", 1),
        "minimal_contextual_limit": minimal_schema(
            "minimal_contextual_limit",
            "上下文建议批量方案",
            "script_translator",
        )
        .replace(
            "engine:\n",
            GRAMMAR_CONFIG + "engine:\n",
            1,
        )
        .replace(
            "  dictionary: test\n",
            "  dictionary: contextual\n  contextual_suggestions: true\n",
            1,
        )
        .replace("  page_size: 5\n", "  page_size: 50\n", 1),
        # W2.7：history_translator 回填近期提交 / echo_translator 原文兜底。
        "minimal_history": minimal_schema(
            "minimal_history",
            "历史回填方案",
            "script_translator",
        )
        .replace(
            "    - script_translator\n",
            "    - script_translator\n    - history_translator\n",
            1,
        )
        .replace(
            "translator:\n",
            "history:\n  input: \"hi\"\n  size: 2\n  initial_quality: 1000\n  tag: abc\ntranslator:\n",
            1,
        ),
        "minimal_echo": minimal_schema(
            "minimal_echo",
            "回声兜底方案",
            "script_translator",
        ).replace(
            "    - script_translator\n",
            "    - script_translator\n    - echo_translator\n",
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
        # W2.7：predictor processor + predict_translator translator（预测候选
        # 挂在 prediction/placeholder 段的菜单上）。
        "minimal_predict_translator": minimal_schema(
            "minimal_predict_translator",
            "预测翻译器方案",
            "script_translator",
        )
        .replace(
            "engine:\n  processors:\n",
            "engine:\n  processors:\n    - predictor\n",
            1,
        )
        .replace(
            "    - script_translator\n",
            "    - script_translator\n    - predict_translator\n",
            1,
        )
        .replace(
            "translator:\n",
            "predictor:\n  db: predict.db\n  max_iterations: 3\ntranslator:\n",
            1,
        ),
        # W2.5：key_binder 条件 predicting/composing/has_menu/paging。
        "minimal_predict_binder": minimal_schema(
            "minimal_predict_binder",
            "预测条件绑定方案",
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
        )
        .replace(
            "key_binder:\n  bindings:\n",
            "key_binder:\n  bindings:\n"
            "    - { when: predicting, accept: \"Control+r\", send: \"z\" }\n"
            "    - { when: composing, accept: \"Control+t\", send: \"x\" }\n",
            1,
        ),
        "minimal_has_menu_ascii_binder": minimal_schema(
            "minimal_has_menu_ascii_binder",
            "菜单与英文模式条件绑定方案",
            "script_translator",
        )
        .replace(
            "key_binder:\n  bindings:\n",
            "key_binder:\n  bindings:\n"
            "    - { when: always, accept: \"Control+a\", set_option: ascii_mode }\n"
            "    - { when: has_menu, accept: \"Control+r\", select: minimal_table }\n",
            1,
        ),
        "minimal_binder_sequence": minimal_schema(
            "minimal_binder_sequence",
            "按键序列发送方案",
            "script_translator",
        ).replace(
            "key_binder:\n  bindings:\n",
            "key_binder:\n  bindings:\n"
            "    - { when: always, accept: F1, send_sequence: \"ni\" }\n"
            "    - { when: always, accept: F2, send: \"a\" }\n",
            1,
        ),
        "minimal_recognizer_space": minimal_schema(
            "minimal_recognizer_space",
            "识别器空格方案",
            "script_translator",
        ).replace(
            "recognizer:\n  patterns:\n",
            "recognizer:\n  patterns:\n    space_pair: \"^n $\"\n",
            1,
        ),
        "minimal_recognizer_tail": minimal_schema(
            "minimal_recognizer_tail",
            "识别器尾部匹配方案",
            "script_translator",
        ).replace(
            "recognizer:\n  patterns:\n",
            "recognizer:\n  patterns:\n    late_match: \"i;\"\n",
            1,
        ),
        "minimal_recognizer_space_on": minimal_schema(
            "minimal_recognizer_space_on",
            "识别器空格启用方案",
            "script_translator",
        ).replace(
            "recognizer:\n  patterns:\n",
            "recognizer:\n  use_space: true\n  patterns:\n    space_pair: \"^n $\"\n",
            1,
        ),
        "minimal_paging_binder": minimal_schema(
            "minimal_paging_binder",
            "翻页条件绑定方案",
            "script_translator",
        )
        .replace("menu:\n  page_size: 5", "menu:\n  page_size: 2", 1)
        .replace(
            "key_binder:\n  bindings:\n",
            "key_binder:\n  bindings:\n"
            "    - { when: paging, accept: \"Control+r\", select: minimal_table }\n",
            1,
        ),
        # W2.5：speller auto_select / auto_clear 语义。
        "minimal_speller_auto": minimal_schema(
            "minimal_speller_auto",
            "最长码自动上屏方案",
            "table_translator",
        )
        .replace(
            "speller:\n",
            "speller:\n  auto_select: true\n  max_code_length: 2\n",
            1,
        )
        .replace(
            "translator:\n  dictionary: test\n",
            "translator:\n  dictionary: auto\n",
            1,
        ),
        "minimal_auto_clear_auto": (
            "schema:\n"
            "  schema_id: minimal_auto_clear_auto\n"
            "  name: 无候选自动清空方案\n"
            "speller:\n"
            "  auto_clear: auto\n"
            "engine:\n"
            "  processors:\n"
            "    - speller\n"
            "    - selector\n"
            "    - express_editor\n"
        ),
        "minimal_auto_clear_max_length": (
            "schema:\n"
            "  schema_id: minimal_auto_clear_max_length\n"
            "  name: 最长码无候选自动清空方案\n"
            "speller:\n"
            "  auto_clear: max_length\n"
            "  max_code_length: 2\n"
            "engine:\n"
            "  processors:\n"
            "    - speller\n"
            "    - selector\n"
            "    - express_editor\n"
        ),
        # W2.5：auto_select_pattern 必须整串匹配（regex_match）。
        "minimal_speller_auto_pattern": minimal_schema(
            "minimal_speller_auto_pattern",
            "自动上屏模式方案",
            "table_translator",
        )
        .replace(
            "speller:\n",
            "speller:\n  auto_select: true\n  auto_select_pattern: \"n\"\n",
            1,
        )
        .replace(
            "translator:\n  dictionary: test\n",
            "translator:\n  dictionary: auto\n",
            1,
        ),
        "minimal_auto_clear_manual": (
            "schema:\n"
            "  schema_id: minimal_auto_clear_manual\n"
            "  name: 手动无候选自动清空方案\n"
            "speller:\n"
            "  auto_clear: manual\n"
            "engine:\n"
            "  processors:\n"
            "    - speller\n"
            "    - selector\n"
            "    - express_editor\n"
        ),
        # W2.5：auto_select=false 时到达最长码后下一首字母键先确认旧选择。
        "minimal_speller_max_length_no_auto": minimal_schema(
            "minimal_speller_max_length_no_auto",
            "最长码按键确认方案",
            "table_translator",
        )
        .replace(
            "speller:\n",
            "speller:\n  max_code_length: 2\n",
            1,
        )
        .replace(
            "translator:\n  dictionary: test\n",
            "translator:\n  dictionary: auto\n",
            1,
        ),
        # W2.5：auto_select + 无 max_code_length 时，下一键无候选则复用前次匹配。
        "minimal_speller_auto_prev": minimal_schema(
            "minimal_speller_auto_prev",
            "前次匹配自动上屏方案",
            "table_translator",
        )
        .replace(
            "speller:\n",
            "speller:\n  auto_select: true\n",
            1,
        )
        .replace(
            "translator:\n  dictionary: test\n",
            "translator:\n  dictionary: auto_multi\n",
            1,
        ),
        # W2.5：FindEarlierMatch 递归分支——余串无菜单但更短前缀可自动上屏。
        "minimal_speller_auto_recurse": minimal_schema(
            "minimal_speller_auto_recurse",
            "递归拆分自动上屏方案",
            "table_translator",
        )
        .replace(
            "speller:\n",
            "speller:\n  auto_select: true\n",
            1,
        )
        .replace(
            "translator:\n  dictionary: test\n",
            "translator:\n  dictionary: auto_recurse\n",
            1,
        )
        .replace(
            "  enable_sentence: true\n",
            "  enable_sentence: false\n",
            1,
        ),
        "minimal_speller_auto_split": minimal_schema(
            "minimal_speller_auto_split",
            "前次匹配自动上屏拆分方案",
            "table_translator",
        )
        .replace(
            "speller:\n",
            "speller:\n  auto_select: true\n",
            1,
        )
        .replace(
            "translator:\n  dictionary: test\n",
            "translator:\n  dictionary: auto_split\n",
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
        # W2.7：反查翻译器 prefix 剥离（无 suffix 时不能回退原串）与 tips prompt。
        "minimal_reverse_meta": MINIMAL_REVERSE_SCHEMA.replace(
            "reverse_lookup:\n  dictionary: test\n  target: translator\n  tags: [reverse_lookup]\n",
            "reverse_lookup:\n  dictionary: test\n  target: translator\n  tags: [reverse_lookup]\n  prefix: \"r\"\n  tips: \"反查提示\"\n",
            1,
        ),
        "minimal_reverse_completion_comment": MINIMAL_REVERSE_SCHEMA.replace(
            "reverse_lookup:\n  dictionary: test\n  target: translator\n  tags: [reverse_lookup]\n",
            "reverse_lookup:\n  dictionary: test\n  target: compare\n  tags: [reverse_lookup]\n  enable_completion: true\n",
            1,
        ),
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
        # W2.5：`ascii_composer/switch_key` 各类切换样式的独立方案。
        "minimal_switch_inline": minimal_schema(
            "minimal_switch_inline", "临时西文切换方案", "script_translator"
        ).replace(
            "switches:\n",
            "ascii_composer:\n  switch_key:\n    Shift_L: inline_ascii\nswitches:\n",
            1,
        ),
        "minimal_switch_commit_text": minimal_schema(
            "minimal_switch_commit_text", "确认上屏切换方案", "script_translator"
        ).replace(
            "switches:\n",
            "ascii_composer:\n  switch_key:\n    Shift_L: commit_text\nswitches:\n",
            1,
        ),
        "minimal_switch_commit_code": minimal_schema(
            "minimal_switch_commit_code", "原始编码上屏切换方案", "script_translator"
        ).replace(
            "switches:\n",
            "ascii_composer:\n  switch_key:\n    Shift_L: commit_code\nswitches:\n",
            1,
        ),
        "minimal_switch_set": minimal_schema(
            "minimal_switch_set", "定向开关西文方案", "script_translator"
        ).replace(
            "switches:\n",
            "ascii_composer:\n  switch_key:\n"
            "    Shift_L: set_ascii_mode\n"
            "    Control_L: unset_ascii_mode\n"
            "switches:\n",
            1,
        ),
        "minimal_switch_inline_upper": minimal_schema(
            "minimal_switch_inline_upper", "大写进入临时西文方案", "script_translator"
        ).replace(
            "switches:\n",
            "ascii_composer:\n  inline_uppercase: true\nswitches:\n",
            1,
        ),
        "minimal_switch_inline_keypad": minimal_schema(
            "minimal_switch_inline_keypad", "小键盘临时西文方案", "script_translator"
        ).replace(
            "switches:\n",
            "ascii_composer:\n  inline_keypad: true\nswitches:\n",
            1,
        ),
        # W2.5：`key_binder` 单选组/索引 toggle 与条件优先级方案。
        "minimal_kb_radio": minimal_schema(
            "minimal_kb_radio", "单选组绑定方案", "script_translator"
        ).replace(
            """switches:
  - name: ascii_mode
    reset: 0
    states: [中文, 英文]
  - name: full_shape
    states: [半角, 全角]
  - name: ascii_punct
    reset: 0
    states: [中文标点, 英文标点]
""",
            """switches:
  - options: [zh, en, fr]
    states: [中文, 英文, 法文]
  - name: ascii_mode
    reset: 0
    states: [中文, 英文]
""",
            1,
        ).replace(
            "    - {when: has_menu, accept: minus, send: Page_Up}\n",
            "    - {when: has_menu, accept: minus, send: Page_Up}\n"
            "    - {when: always, accept: F1, toggle: \"@0\"}\n"
            "    - {when: always, accept: F2, toggle: zh}\n"
            "    - {when: always, accept: F3, set_option: en}\n"
            "    - {when: always, accept: F4, unset_option: en}\n"
            "    - {when: always, accept: F5, toggle: \"@9\"}\n"
            "    - {when: always, accept: F6, toggle: \"@1\"}\n"
            "    - {when: always, accept: F7, set_option: \"@0\"}\n"
            "    - {when: always, accept: F8, unset_option: en}\n"
            "    - {when: always, accept: F9, unset_option: zh}\n"
            "    - {when: always, accept: F10, toggle: \"@0\"}\n",
            1,
        ),
        "minimal_kb_priority": minimal_schema(
            "minimal_kb_priority", "绑定条件优先级方案", "script_translator"
        ).replace(
            "key_binder:\n  bindings:\n",
            "key_binder:\n  bindings:\n"
            "    - {when: always, accept: F1, send: a}\n"
            "    - {when: composing, accept: F1, send: b}\n"
            "    - {when: always, accept: F2, send: a}\n"
            "    - {when: always, accept: F2, send: b}\n",
            1,
        ),
        "minimal_kb_period": minimal_schema(
            "minimal_kb_period", "翻页键重释方案", "script_translator"
        ).replace(
            "key_binder:\n  bindings:\n",
            "key_binder:\n  bindings:\n"
            "    - {when: has_menu, accept: period, send: Page_Down}\n",
            1,
        ),
        # W2.5：`auto_select` 边界（反查候选白名单、page_size=1 唯一性判定、
        # `AutoSelectAtMaxCodeLength` 跳过 `auto_clear: manual` 前置清理）。
        "minimal_reverse_auto": MINIMAL_REVERSE_SCHEMA.replace(
            "speller:\n  alphabet: zyxwvutsrqponmlkjihgfedcba\n  delimiter: \"'\"\n",
            "speller:\n  alphabet: zyxwvutsrqponmlkjihgfedcba\n  delimiter: \"'\"\n  auto_select: true\n",
            1,
        ),
        "minimal_speller_maxcode_manual": minimal_schema(
            "minimal_speller_maxcode_manual",
            "最长码自动上屏与手动清理方案",
            "table_translator",
        )
        .replace(
            "speller:\n",
            "speller:\n  max_code_length: 2\n  auto_clear: manual\n",
            1,
        )
        .replace(
            "translator:\n  dictionary: test\n",
            "translator:\n  dictionary: auto\n",
            1,
        ),
        "minimal_speller_auto_page1": minimal_schema(
            "minimal_speller_auto_page1",
            "单页自动上屏唯一性方案",
            "table_translator",
        )
        .replace(
            "speller:\n",
            "speller:\n  auto_select: true\n",
            1,
        )
        .replace(
            "translator:\n  dictionary: test\n",
            "translator:\n  dictionary: auto_multi\n",
            1,
        )
        .replace("menu:\n  page_size: 5\n", "menu:\n  page_size: 1\n", 1),
        # W2.5：标点处理器完整语义（fluid 确认不发提交、pair 奇偶、full_shape、
        # 数字分隔符无定义/空格后随）。
        "minimal_fluid_punct_pair": minimal_schema(
            "minimal_fluid_punct_pair",
            "句式流配对引号方案",
            "script_translator",
        )
        .replace("    - express_editor\n", "    - fluid_editor\n", 1)
        .replace(
            "speller:\n  alphabet: zyxwvutsrqponmlkjihgfedcba\n  delimiter: \" '\"\n",
            "speller:\n  alphabet: zyxwvutsrqponmlkjihgfedcba\n  delimiter: \" \"\n",
            1,
        )
        .replace(
            "punctuator:\n  half_shape:\n",
            "punctuator:\n  half_shape:\n    \"'\": { pair: ['‘', '’'] }\n",
            1,
        ),
        "minimal_punct_shape": minimal_schema(
            "minimal_punct_shape", "全角标点方案", "script_translator"
        ).replace(
            "punctuator:\n  half_shape:\n",
            "punctuator:\n  full_shape:\n    \",\": [\"，\"]\n  half_shape:\n",
            1,
        ),
        "minimal_punct_nodef": minimal_schema(
            "minimal_punct_nodef", "数字分隔符无定义方案", "script_translator"
        ).replace(
            "punctuator:\n  half_shape:\n    \".\": [\"。\", \"．\"]\n    \",\": [\"，\", \"、\"]\n    \"!\": [\"！\"]\n    \"?\": [\"？\"]\n",
            "punctuator:\n  digit_separator_action: commit\n  half_shape:\n    \",\": [\"，\", \"、\"]\n",
            1,
        ),
        "minimal_fluid_punct_value": minimal_schema(
            "minimal_fluid_punct_value",
            "句式流唯一标点方案",
            "script_translator",
        )
        .replace("    - express_editor\n", "    - fluid_editor\n", 1)
        .replace("    \".\": [\"。\", \"．\"]\n", "    \".\": \"。\"\n", 1),
        "minimal_punct_commit_prefix": minimal_schema(
            "minimal_punct_commit_prefix", "提交标点前缀方案", "script_translator"
        ).replace(
            """punctuator:
  half_shape:
    ".": ["。", "．"]
    ",": ["，", "、"]
    "!": ["！"]
    "?": ["？"]
""",
            """punctuator:
  half_shape:
    ",": {commit: "，"}
    "!": ["！"]
    "?": ["？"]
""",
            1,
        ),
        # W2.5：`matcher` 分段回退（匹配起点早于当前段起点时 pop_back 后覆盖）。
        "minimal_matcher": minimal_schema(
            "minimal_matcher", "匹配器分段回退方案", "script_translator"
        ).replace(
            "recognizer:\n  patterns:\n",
            "recognizer:\n  patterns:\n    spanned: \"[a-z,]+!$\"\n",
            1,
        ),
        # W2.5：`navigator/syllable_jump_position` 分隔符前/后跳转落点。
        "minimal_nav_before": minimal_schema(
            "minimal_nav_before", "导航分隔符前方案", "script_translator"
        )
        + "navigator:\n  syllable_jump_position: before_delimiter\n",
        "minimal_nav_after": minimal_schema(
            "minimal_nav_after", "导航分隔符后方案", "script_translator"
        )
        + "navigator:\n  syllable_jump_position: after_delimiter\n",
        "minimal_paged_selector": (
            SCHEMA_PREFIX.format(
                id="minimal_paged_selector", name="分页选择器方案"
            )
            + """engine:
  processors:
    - key_binder
    - speller
    - selector
    - navigator
    - express_editor
  segmentors:
    - ascii_segmentor
    - abc_segmentor
    - fallback_segmentor
  translators:
    - script_translator
  filters:
    - uniquifier
speller:
  alphabet: zyxwvutsrqponmlkjihgfedcba
  delimiter: " '"
translator:
  dictionary: paged
  enable_user_dict: false
  enable_sentence: false
menu:
  page_size: 2
key_binder:
  bindings:
    - {when: always, accept: F1, set_option: _vertical}
    - {when: always, accept: F2, set_option: _linear}
    - {when: always, accept: F3, unset_option: _vertical}
    - {when: always, accept: F11, unset_option: _linear}
selector:
  bindings:
    F5: next_candidate
    F6: previous_candidate
    F7: next_page
    F8: previous_page
    F9: home
    F10: end
    Up: noop
    F12: not_an_action
    BadKey: next_candidate
  linear:
    bindings:
      F5: previous_candidate
      F6: next_candidate
  vertical:
    bindings:
      F5: next_candidate
      F6: previous_candidate
    linear:
      bindings:
        F5: home
"""
        ),
        "minimal_paged_cycle": (
            SCHEMA_PREFIX.format(id="minimal_paged_cycle", name="分页循环方案")
            + """engine:
  processors:
    - speller
    - selector
    - express_editor
  segmentors:
    - ascii_segmentor
    - abc_segmentor
    - fallback_segmentor
  translators:
    - script_translator
  filters:
    - uniquifier
speller:
  alphabet: zyxwvutsrqponmlkjihgfedcba
  delimiter: " '"
translator:
  dictionary: paged
  enable_user_dict: false
  enable_sentence: false
menu:
  page_size: 2
  page_down_cycle: true
"""
        ),
        "minimal_table_encoder": (
            SCHEMA_PREFIX.format(id="minimal_table_encoder", name="码表编码器方案")
            + """engine:
  processors:
    - speller
    - selector
    - navigator
    - express_editor
  segmentors:
    - ascii_segmentor
    - abc_segmentor
    - fallback_segmentor
  translators:
    - table_translator
  filters:
    - uniquifier
speller:
  alphabet: zyxwvutsrqponmlkjihgfedcba
  delimiter: " '"
translator:
  dictionary: encoded
  enable_encoder: true
  enable_user_dict: true
menu:
  page_size: 5
"""
        ),
        "minimal_table_paged": (
            SCHEMA_PREFIX.format(id="minimal_table_paged", name="码表多同音方案")
            + """engine:
  processors:
    - speller
    - selector
    - navigator
    - express_editor
  segmentors:
    - ascii_segmentor
    - abc_segmentor
    - fallback_segmentor
  translators:
    - table_translator
  filters:
    - uniquifier
speller:
  alphabet: zyxwvutsrqponmlkjihgfedcba
  delimiter: " '"
translator:
  dictionary: paged
  enable_user_dict: false
menu:
  page_size: 5
"""
        ),
        "minimal_paged_altkeys": (
            SCHEMA_PREFIX.format(id="minimal_paged_altkeys", name="自定义选词键方案")
            + """engine:
  processors:
    - speller
    - selector
    - express_editor
  segmentors:
    - ascii_segmentor
    - abc_segmentor
    - fallback_segmentor
  translators:
    - script_translator
  filters:
    - uniquifier
speller:
  alphabet: zyxwvutsrqponmlkjihgfedcba
  delimiter: " '"
translator:
  dictionary: paged
  enable_user_dict: false
  enable_sentence: false
menu:
  page_size: 2
  alternative_select_keys: "[]"
"""
        ),
        "minimal_nav_cfg": minimal_schema(
            "minimal_nav_cfg", "导航配置方案", "script_translator"
        )
        .replace(
            "    - {when: has_menu, accept: minus, send: Page_Up}\n",
            "    - {when: has_menu, accept: minus, send: Page_Up}\n"
            "    - {when: always, accept: F1, set_option: _vertical}\n"
            "    - {when: always, accept: F2, unset_option: _vertical}\n",
            1,
        )
        + """navigator:
  bindings:
    F5: left_by_char
    F6: right_by_char
    F7: left_by_syllable
    F8: right_by_syllable
    F9: left_by_char_no_loop
    F10: right_by_char_no_loop
    F11: left_by_syllable_no_loop
    F12: right_by_syllable_no_loop
    KP_1: rewind
    KP_2: forward
    KP_3: home
    KP_4: end
    Right: noop
    Shift+F8: left_by_char
  vertical:
    bindings:
      F5: right_by_char
      KP_1: forward
""",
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
    schema_lines = []
    for sid in schemas:
        if sid == "minimal_table":
            # `case` 条件假（`mode/missing` 未定义）：Switcher 方案列表应过滤掉。
            schema_lines.append(f"  - {{schema: {sid}, case: [mode/missing]}}")
        elif sid == "minimal_select":
            # `case` 条件真：仍应出现（recency 排序用例里会被排进首页）。
            schema_lines.append(f"  - {{schema: {sid}, case: [mode/wubi]}}")
        else:
            schema_lines.append(f"  - schema: {sid}")
    schema_list = "\n".join(schema_lines)
    write(
        out / "default.yaml",
        "config_version: '1'\nschema_list:\n"
        + schema_list
        + "\nmenu:\n  page_size: 5\n  page_down_cycle: true\n"
        + "mode:\n  wubi: true\n"
        + "switcher:\n"
        + "  caption: \"[方案選單]\"\n"
        + "  hotkeys:\n    - F4\n"
        + "  save_options:\n    - ascii_mode\n    - full_shape\n    - ascii_punct\n"
        + "  fold_options: true\n"
        + "  option_list_separator: \" / \"\n",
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
