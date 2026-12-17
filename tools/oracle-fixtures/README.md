# W0.4 / W0.5 分层差分夹具

本目录存放可入库的夹具生成器、按键用例、C++ oracle golden trace 与已知差异账本；
参考实现驱动和本地构建产物仍在 `tools/oracle/`（该目录被 `.gitignore` 忽略）。

## 分层

| 套件 | 目录/来源 | 覆盖 |
|---|---|---|
| `synthetic` | `build_fixtures.py` 生成 | 合成最小 schema、Script/Table/Affix/Predict/Correction/Lua 最小用例、grammar 有/缺失 `.gram`、T9 最小状态序列、`baidu`/`baidusileba` 句候选、部分选择、用户词学习 |
| `wubi` | `WUBI_DIR` 公开 rime-wubi 2.2.2 | 真实五笔码表、补全、标点、学习 |
| `t9_real` | `T9_DATA_DIR`（含 `t9_pinyin`） | 真实 T9 数字/分隔/选择/退格/取消/导航/上屏/学习 |
| `wanxiang` | `WANXIANG_DIR` 万象基础包 | base 全拼/常用简拼/句候选/简繁/英文/符号/表情与 advanced unicode/数字/计算器/反查 |

`cases/*.json` 每例显式 `reset_user`（学习链只有后一例为 false），不依赖本机已有
用户词库；日期/时间类输出不入 golden，避免按天漂移。

## 运行

快速 PR 差分（不需要 C++ 二进制，使用已冻结 golden）：

```bash
python3 tools/oracle-fixtures/build_fixtures.py /tmp/w0-fixtures
tools/oracle-fixtures/check_golden.sh /tmp/w0-fixtures/synthetic \
  tools/oracle-fixtures/cases/synthetic.json \
  tools/oracle-fixtures/golden/synthetic.jsonl \
  tools/oracle-fixtures/ledgers/synthetic.json
```

真实参考差分（需要 `tools/oracle/build/rime_oracle` 与 `rime_snapshot`，在干净副本上运行）：

```bash
tools/oracle/run-diff.sh <shared_copy> tools/oracle-fixtures/cases/wubi.json \
  --ledger "$PWD/tools/oracle-fixtures/ledgers/wubi.json"
```

按需大模型/私有包：

```bash
WUBI_DIR=/path/to/rime-wubi-2.2.2 T9_DATA_DIR=/path/to/real-t9 \
  WANXIANG_DIR=/path/to/rime-wanxiang-base \
  tools/oracle-fixtures/check_optional.sh
```

## 账本

每个套件一份 `ledgers/<suite>.json`，由 `update_ledger.py` 从完整差分输出生成，
每条包含复现 schema/按键、step、字段、C++/Rust 输出、工作项和原因。出现未登记差异、
登记项过期或变化都会失败；修复差异后必须同步删除对应条目。`known-diffs.json`
只保存 seed 套件的登记差异。
