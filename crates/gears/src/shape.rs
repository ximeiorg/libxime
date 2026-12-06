//! `shape`：全角形态转换，对应 C++ `gear/shape.cc`。

use config::Config;
use engine::context::Context;
use engine::key_event::KeyEvent;
use engine::processor::{ProcessResult, Processor};

pub fn format_text(text: &str) -> String {
    let mut out = String::new();
    for ch in text.chars() {
        if ch == ' ' {
            out.push('\u{3000}');
        } else if ('!'..='~').contains(&ch) {
            let code = ch as u32 - 0x21;
            let wide = 0xFF01 + code;
            out.push(char::from_u32(wide).unwrap_or(ch));
        } else {
            out.push(ch);
        }
    }
    out
}

#[derive(Default)]
pub struct ShapeProcessor;

impl Processor for ShapeProcessor {
    fn process_key(
        &mut self,
        key: &KeyEvent,
        context: &mut Context,
        _config: &Config,
    ) -> ProcessResult {
        if !context.get_option("full_shape")
            || key.release()
            || key.ctrl()
            || key.alt()
            || key.super_key()
        {
            return ProcessResult::Noop;
        }
        let code = key.keycode();
        if !(0x20..=0x7e).contains(&code) {
            return ProcessResult::Noop;
        }
        let Some(ch) = char::from_u32(code) else {
            return ProcessResult::Noop;
        };
        context.request_commit(format_text(&ch.to_string()), "raw");
        ProcessResult::Accepted
    }
}
