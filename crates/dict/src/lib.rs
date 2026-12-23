//! 词典/格式层。
//!
//! 当前落地：`UserDbValue`、文本后端 `TextDb`、`UserDb` 包装。
//! 后续：LevelDB `UserDb`、`Prism`/`Table`/`Reverse` 的字典封装、编译器。

pub mod dictionary;
pub mod entry_collector;
pub mod user_db;
pub mod user_dictionary;

pub use dictionary::{DictCompiler, Dictionary};
pub use entry_collector::{
    EntryCollector, PhraseEncoder, RawDictEntry, ScriptPhraseEncoder, TablePhraseEncoder,
};
pub use user_db::{LevelDbUserDb, PlainUserDb, TextDb, UserDb, UserDbValue};
pub use user_dictionary::{DictEntry, UserDictionary};

pub mod translator;
pub use translator::ScriptTranslator;
