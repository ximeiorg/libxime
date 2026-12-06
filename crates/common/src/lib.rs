//! librime 基础设施的 Rust 版本。
//!
//! 当前包含：
//! - [`crc32`]：与 `boost::crc_32_type` 语义一致的 CRC-32。
//! - [`version`]：`CompareVersionString`。
//!
//! 约定：这一层不依赖任何其他 其他 crate crate。

pub mod crc32;
pub mod version;

pub use crc32::{Crc32, checksum, checksum_file};
pub use version::compare_version_string;

pub mod logging;
pub use logging::{
    LogSeverity, initialize as initialize_logging, is_initialized as is_logging_initialized,
    is_log_to_stderr, log_message, logging_directories, set_vlog_level,
    shutdown as shutdown_logging, vlog_is_on,
};
