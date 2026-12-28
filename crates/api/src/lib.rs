//! 进程内 API 层。
//!
//! `Session`（一次输入过程）、`XimeApi`（引擎生命周期与门面）、部署编译、
//! 配置读写、用户词典各自成模块；C ABI 与 JNI 导出在 [`c_api`] 系列里。

pub(crate) use std::collections::BTreeMap;
pub(crate) use std::collections::BTreeSet;
pub(crate) use std::path::Path;

pub(crate) use algo::syllabifier::Syllabifier;
pub(crate) use dict::dictionary::{DictCompiler, Dictionary, collect_char_codes};
pub(crate) use dict::user_dictionary::UserDictionary;
pub(crate) use engine::engine::Engine;
pub(crate) use engine::translation::Translation;
pub(crate) use engine::translator::Translator;
pub(crate) use plugin_correction::scoring::{CorrectionConfig, TapInfo};
pub(crate) use plugin_correction::translator::CorrectionTranslator;
pub(crate) use plugin_octagram::{GramDb, Octagram};
pub(crate) use plugin_predict::PredictEngine;

mod config_patch;
mod deploy;
mod dict_admin;
mod facade;
pub(crate) mod maintenance;
mod rerank;
pub(crate) mod session;
mod settings;
mod types;
mod user_config;
mod userdb;

pub mod c_api;
pub mod c_api_levers;
pub mod c_api_table;

pub use deploy::{COMPILE_FORMAT, COMPILE_FORMAT_FILE, compile_format_matches};
pub use facade::XimeApi;
pub use facade::{DistributionIdentity, TraitsConfig};
pub use rerank::rerank_contextual;
pub use session::Session;
pub use types::{
    CommitRecord, ConfigValue, HistoryTranslatorConfig, T9RimeCandidate, XimeContext,
    XimeMenuSnapshot, XimeStatus,
};
