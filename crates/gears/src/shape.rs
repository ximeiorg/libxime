//! `shape`：全角形态转换（后处理器与格式化工具）。

use config::Config;
use engine::context::Context;
use engine::key_event::KeyEvent;
use engine::processor::{ProcessResult, Processor};

/// 全角形态转换（同 `engine::composition::format_full_shape`）。
pub fn format_text(text: &str) -> String {
    engine::composition::format_full_shape(text)
}

/// C++ `ConcreteEngine::InitializeComponents` 恒定的后处理器 `ShapeProcessor`：
/// `full_shape` 开启时把未处理的可打印 ASCII 键直接 sink 成全角（无通知、
/// 不清输入、不写提交历史）。
#[derive(Default)]
pub struct ShapeProcessor;

impl Processor for ShapeProcessor {
    fn process_key(
        &mut self,
        key: &KeyEvent,
        context: &mut Context,
        _config: &Config,
    ) -> ProcessResult {
        if !context.get_option("full_shape") {
            return ProcessResult::Noop;
        }
        if key.release() || key.ctrl() || key.alt() || key.super_key() {
            return ProcessResult::Noop;
        }
        let code = key.keycode();
        if !(0x20..=0x7e).contains(&code) {
            return ProcessResult::Noop;
        }
        let Some(ch) = char::from_u32(code) else {
            return ProcessResult::Noop;
        };
        let wide = format_text(&ch.to_string());
        context.append_pending_append_commit(&wide);
        ProcessResult::Accepted
    }
}
