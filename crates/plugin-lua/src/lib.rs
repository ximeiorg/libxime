//! Pure-Rust Lua plugin runtime.
//!
//! The VM is `luna-core`, a zero-dependency Lua 5.4/5.5 interpreter.  The
//! `rime_api`-compatible bindings and `lua_translator` /
//! `lua_filter` / `lua_processor` adapters are layered on top of this crate.
//!
//! 布局：
//! - `prelude.lua`：`rime_api` 的 Lua 侧垫片，`include_str!` 引入
//! - [`runtime`]：VM + 组件装配
//! - [`native`]：暴露给 Lua 的原生库，按 API 家族分文件
//! - [`components`]：`lua_filter` / `lua_segmentor` / `lua_processor` / `lua_translator`
//! - [`convert`]：`ConfigItem` ↔ Lua 值、候选编解码

mod components;
mod convert;
mod native;
mod runtime;

pub use components::filter::LuaFilter;
pub use components::processor::LuaProcessor;
pub use components::segmentor::LuaSegmentor;
pub use components::translator::LuaTranslator;
pub use convert::LuaCandidate;
pub use runtime::LuaRuntime;
