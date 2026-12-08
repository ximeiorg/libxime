//! `lua_*` 组件适配层：把 Lua 模块包装成 engine 的处理器/过滤器/翻译器。

pub mod filter;
pub mod processor;
pub mod segmentor;
pub mod translator;

/// Lua 产出的一段：起点、终点、标签。
pub type LuaSegment = (usize, usize, Vec<String>);
/// 是否接受，以及产出的分段。
pub type SegmentationResult = (bool, Vec<LuaSegment>);
