# libxime

## 项目简介
这是一个 librime 移植项目，目地是使用 rust 完整地实现 librime 所有功能，保证外部 api 完全一致。
## 快速开始
- 构建： `cargo build --quiet`
- 测试： `./cargo test`

## 硬性规则（必须遵守，CI 会验证）
- 禁止自己提交代码
- PR 必须遵循最小修改原则
- 代码要符合 rust 范式
- 禁止使用 `cargo clean`
- 必须使用中文回复
- 修改功能时，需要审查是否影响到其他功能。
- 除非明确需要，否则不要自行提交git
- 代码注释要简洁明了，不要做多余的注释
- 输入法设置有输入框，测试应该在输入法设置里进行

## 工作规则
- 每次只做一个功能点
- 当前功能点端到端验证通过后，才能开始下一个
- 不要在实现功能 A 时"顺便"重构功能 B
- 当觉得有必要时，就添加单元测试
- 修改代码使用 edit 编辑，除非有必要，不然不要使用python 替换


## 每次会话开始时（上班打卡）
1. 读 PROGRESS.md 了解当前状态
2. 读 DECISIONS.md 了解重要决策
3. 从 PROGRESS.md 的"下一步"部分继续工作

## 每次会话结束前（下班打卡）
1. 更新 PROGRESS.md
2. 跑 `cargo fmt --all -- --check` 确认代码格式
3. 跑`cargo clippy --workspace --all-targets -- -D warnings` 确认代码是否可提交
3. 提交所有已完成的工作
