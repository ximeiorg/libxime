//! Xime 的纯 Rust 输入法引擎。
//!
//! 目标：逐层替换上游 librime 的 C++ 实现，保持 Xime API / JNI /
//! 磁盘格式兼容。当前已落地的层：
//!
//! - [`common`]：CRC-32、版本比较、logging 等基础设施
//! - [`config`]：YAML 配置、`__include`/`__patch`
//! - [`algo`]：拼写代数、Syllabifier、Encoder、Corrector
//! - [`storage`]：Darts/Prism/Table/ReverseDb
//! - [`dict`]：词典编译与用户词典
//! - [`engine`]：输入引擎与组件管线
//! - [`api`]：进程内 API / 后续 C ABI、JNI
//!
//! 其余 crate 按 `docs/porting-todo.md` 逐步填充。

pub use algo;
pub use api;
pub use common;
pub use config;
pub use dict;
pub use engine;
pub use gears;
pub use levers;
pub use storage;
