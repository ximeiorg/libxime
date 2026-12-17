# PROGRESS — libxime 行为对齐移植

> 总计划：[plan.md](plan.md)（W0–W8 工作包与验收矩阵）
> 历史轮次日志：[local_docs/progress.md](local_docs/progress.md)（第 1–384 轮）
> 交付状态快照：[local_docs/final-status.md](local_docs/final-status.md)
> 重要决策：[DECISIONS.md](DECISIONS.md)

## 当前基线

- Rust 基线：`dc95c6c`（+ plan.md 提交 `8d5703b`）
- `cargo test --workspace --offline --no-fail-fast`：**947 passed / 2 failed / 17 ignored**（2026-12-17）
  - `cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets --offline -- -D warnings` 通过。
  - 2 个失败为共享工作区中另一条未提交改动引入的 `dict` `dictionary_compiler_test::predictive_lookup` / `predictive_lookup_follows_prism_order`（预测查询顺序与期望不符，未触碰其算法）；本轮修复了 `affix_segmentor_shows_tips_and_closing_tips`。
- 官方核心用例 216/216；T9 用例 348/348；JNI 70 符号；双 ABI Android 交叉编译通过
- C++ 参考实现：`/Users/kingzcheung/StudioProjects/Xime/app/src/main/jni`
  - `librime` @ `829c13a5`（1.18.0 fork，bundled deps：marisa/opencc/leveldb/yaml-cpp/spdlog）
  - `librime-lua`、`librime-octagram`、`librime-t9`、`librime-predict`、`librime-correction`
  - Boost 1.89（cmake 发行版，纯 header）
- 桌面参考构建（旧，1.17.0 dist，仅 wubi 基线用）：`/Users/kingzcheung/vscode/libimedesktop/librime/dist`

## 工作包追踪（对照 plan.md §4）

| 包 | 状态 | 备注 |
|---|---|---|
| W0 差分测试与 oracle | ✅ 基础设施完成 | 829c13a5 全插件 host oracle、JSONL trace（含用户库写文件快照）、分层夹具/黄金 trace、严格已知差异账本、CI 分层；已知差异 1831 条已逐条登记，行为修复留给后续包 |
| W1 Engine/Context/Session | ⚠️ 部分 | processor 链已下沉 Engine；Session 仍有影子管线（W1.7 未做）；真实分段确认/部分上屏/重开选择待差分验证 |
| W2 Gears/Translator/Poet | ⚠️ 部分 | ScriptTranslator/TableTranslator/Poet 主路径在；TranslatorOptions 全量装配、BeamSearch 细节、各 processor 完整语义待差分 |
| W3 Lua 兼容层 | ⚠️ 部分 | luna-core 4.0.3 纯 Rust VM（事实决策见 DECISIONS）；KeyEvent/通知器/Config/Memory 大量对象待补 |
| W4 词典/算法/存储 | ⚠️ 部分 | 编译 checksum 已对齐 C++；Prism/Table 互读通过；Darts 零拷贝、用户词事务/恢复、LookupAll 多起点待补 |
| W5 API/JNI/配置/部署 | ⚠️ 部分 | 70 JNI 符号 + 版本化 C API；maintenance 线程、提交队列、配置 ABI、levers patch 待补 |
| W6 Octagram | ⚠️ 部分 | 编码策略已决策（保留上游行为）；BeamSearch 接入 Poet、生命周期、互读待补 |
| W7 T9 | ⚠️ 部分 | Buffer/右选/撤销/过滤/学习核心在；主处理器全状态、组件注册、schema 补丁、引擎级差分待补 |

## 本轮（W0 收尾）

- [x] 打卡：建 PROGRESS.md / DECISIONS.md（本文件）
- [x] W0.1 host 参考构建：jni/librime 829c13a5 + 全插件（lua/octagram/t9/correction/predict）在 macOS 原生机构建，固定版本 oracle（`tools/oracle/`，deploy/run/smoke 可跑）
- [x] W0.2 trace 格式定义（JSONL：input/preedit/segments/tags/status/caret/highlight/candidates/commit/通知）
- [x] W0.3 差分执行器（oracle driver + Rust 侧 driver + 比较器）（`tools/oracle-diff/` + `run-diff.sh`，seed 7 cases 跑通）
- [x] W0.4 分层 fixture（`tools/oracle-fixtures/`：合成最小/各 gear/插件最小、±grammar、五笔、T9、万象 base/common/advanced；`baidu`/`baidusileba` 句候选、选择、用户词学习；日期类不入 golden）
- [x] W0.5 CI 分层（PR `diff-quick` 走合成 golden；定时/手动 `diff-real-scheduled` 走公开 rime-wubi 2.2.2 golden；大模型/真实数据走 `check_optional.sh` 显式开关）
- [x] W0.6 测试可移植性（`crates/api/tests/common` 的 `link_dir`，三处测试迁入；Unix symlink / 非 Unix 复制）
- [x] W0.7 已知差异账本（seed `tools/oracle/known-diffs.json` 2 条；分层套件 `tools/oracle-fixtures/ledgers/*.json` 1831 条；`update_ledger.py` 生成，严格输入/output 匹配，未登记与过期均失败）
- [x] W0.2 写文件差异（`rime_snapshot` 在 oracle 退出后读 userdb，逐用例附加 `files` 并参与 Rust 对比）
- [x] oracle 驱动修复：`select_labels` 按 page_size 读取（C API 分配无结尾 NULL）、properties JSON 冒号补齐、oracle 输出走独立 trace 文件避免方案 Lua stdout 污染、correction taps 侧信道注入两端

### 本轮已修的真实缺陷（差分驱动）

- 引擎逐段翻译重写：`TranslateSegments` 口径（复用组合、逐段建菜单挂 segment、status Void→Guess）；菜单归属 C++ 同口径
- `script_translator` 引擎级工厂注册（此前只在 Session 影子管线，引擎逐段翻译拿不到）
- `_auto_commit` 选项：`create_session`/`switch_schema` 时写入（C++ `Editor::Editor` 同口径）
- ScriptTranslator preedit/comment 口径：preedit = 音节切分拼接（同 `GetPreeditString`）；comment 仅 `spelling_hints`/`always_show_comments` 开启时给（同 `GetOriginalSpelling` 门控）
- 标点同键换候选：输入未变时段菜单同步到 context 菜单（保留高亮）；`preedit_text` 末段以 context 高亮为准
- oracle 采集口径：menu 按 `CreatePage(5,0)` 同页吐候选；segments 用 `{count, items}` 包装

### 下一步

- [ ] `translate_table` 改 C++ `LazyTableTranslation` 同款懒展开（limit 10 起步 ×10 扩容）：当前一次性 limit=100 全量展开导致同文本多 key 重复 → uniquifier 误包 `uniquified`
- [ ] 清理 `XIME_ENGINE_DEBUG` 探针（input.rs uniquify 块、engine.rs menus 块、dictionary.rs key/push 块）
- [ ] t9_flush() 实现；notifications/preedit/quality 余量差异按账本 work_item 逐条修（W2/W3/W4/W6/W7）
- [ ] CI workflow 上线后复核 scheduled 真实词典任务与 PR 缓存命中

## 上班打卡记录

- 读 plan.md、local_docs/progress.md、final-status.md、completeness-review.md；基线 949 tests 复核通过。
- 2026-12-17 续做 W0 剩余：读 PROGRESS/DECISIONS/plan，核对工作区既有未提交改动，不提交 git。

## 下班打卡记录

- 完成 W0.4/W0.5/W0.6/W0.7 与 W0.2 写文件比较；fmt/clippy 通过；全部 W0 套件本地实跑 0 未解释差异（seed 2、synthetic 557、wubi 87、t9_real 642、wanxiang 543 条已入账）。未提交 git。
