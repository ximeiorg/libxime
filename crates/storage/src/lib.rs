//! 存储/格式层。
//!
//! 当前落地：
//! - [`mapped_file`]：只读 mmap 封装
//! - [`darts`]：Darts-clone double-array 的只读实现
//! - [`prism`]：`.prism.bin` 只读（`Rime::Prism/5.0`）
//!
//! TODO（P3）：
//! - `OffsetPtr`/`Array`/`List`/`String`（自相对偏移）
//! - Prism / Table / ReverseDb / UserDb
//! - 写入路径与 互读

pub mod artifact;
pub mod darts;
pub mod mapped_file;
pub mod offset;
pub mod prism;
pub mod reverse;
pub mod string_table;
pub mod table;

pub use artifact::artifact_path;
pub use darts::{Darts, DartsError};
pub use mapped_file::{ByteAllocator, MappedFile};
pub use prism::{Prism, PrismBuilder, PrismError, PrismMatch, SpellingDescriptor};
pub use reverse::{ReverseCodeEntry, ReverseDb, ReverseEntry, ReverseError};
pub use string_table::{INVALID_STRING_ID, StringTable, StringTableBuilder, StringTableError};
pub use table::{
    CompactDictEntryList, CompactEntry, Entry, LongEntry, ShortEntry, Table, TableAccessor,
    TableBuilder, TableError, Vocabulary, VocabularyPage,
};
