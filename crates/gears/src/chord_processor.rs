//! 流式和弦双功能键处理器，对应 `src/rime/gear/streaming_chord_processor.cc` 的
//! 双功能键状态机（semicolon / space 暂存、超时回放、并击解冻）。

use std::time::Instant;

use config::Config;
use engine::context::Context;
use engine::key_event::KeyEvent;
use engine::key_table::{RELEASE_MASK, key_name};
use engine::processor::{ProcessResult, Processor};

#[derive(Default)]
pub struct StreamingChordProcessor {
    initialized: bool,
}

impl StreamingChordProcessor {
    pub fn new() -> Self {
        Self { initialized: false }
    }
}

fn duration_ms(config: &Config, path: &str, default: u128) -> u128 {
    config
        .get_int(path)
        .filter(|value| *value >= 0)
        .map_or(default, |value| value as u128)
}

fn mapped_key(config: &Config, name: &str) -> Option<String> {
    config
        .get_string(&format!("streaming_chord/key_map/{name}"))
        .filter(|mapped| !mapped.is_empty())
}

fn replay_solo_key(context: &mut Context, keycode: u32, native: &str) {
    // C++ `ReplayPendingKey`：空闲态直接把原生字符上屏，组词态交回处理器链。
    let fallback = if context.input().is_empty() && !native.is_empty() {
        Some(native.to_string())
    } else {
        None
    };
    context.push_synthetic_key(KeyEvent::new(keycode, 0), fallback);
}

fn is_chord_key(name: &str) -> bool {
    matches!(name, "semicolon" | "space")
}

fn prompt_for(name: &str) -> &'static str {
    match name {
        "semicolon" => "[;]",
        "space" => "␣",
        _ => "",
    }
}

fn native_text(name: &str) -> &'static str {
    match name {
        "semicolon" => ";",
        "space" => " ",
        _ => "",
    }
}

impl Processor for StreamingChordProcessor {
    fn process_key(
        &mut self,
        key: &KeyEvent,
        context: &mut Context,
        config: &Config,
    ) -> ProcessResult {
        // C++ `is_replaying_`：合成键回放期间不再进入并击状态机。
        if context.is_synthetic_key() {
            return ProcessResult::Noop;
        }
        if !self.initialized {
            self.initialized = true;
            context.set_option("_chord_typing", true);
        }
        let release = key.modifier() & RELEASE_MASK != 0;
        let name = key_name(key.keycode()).unwrap_or_default().to_string();

        if release {
            let chord = context.chord().clone();
            if chord.pending_keycode == Some(key.keycode()) {
                let keycode = key.keycode();
                let native = chord.pending_native.clone();
                replay_solo_key(context, keycode, &native);
                let chord = context.chord_mut();
                chord.pending_keycode = None;
                chord.pending_mapped.clear();
                chord.pending_native.clear();
                chord.pending_time = None;
                context.clear_chord_prompt();
                return ProcessResult::Accepted;
            }
            return ProcessResult::Noop;
        }

        if name == "BackSpace" {
            let chord = context.chord().clone();
            if chord.pending_keycode.is_some() {
                let chord = context.chord_mut();
                chord.pending_keycode = None;
                chord.pending_mapped.clear();
                chord.pending_native.clear();
                chord.pending_time = None;
                context.clear_chord_prompt();
                return ProcessResult::Accepted;
            }
            return ProcessResult::Noop;
        }

        let mapped = mapped_key(config, &name);
        let duration = duration_ms(config, "streaming_chord/chord_duration_ms", 60);
        let timeout = duration_ms(config, "streaming_chord/chord_timeout_ms", 120);
        let now = Instant::now();
        let chord = context.chord().clone();

        if let Some(pending_keycode) = chord.pending_keycode {
            let elapsed = chord
                .pending_time
                .map_or(u128::MAX, |started| now.duration_since(started).as_millis());
            if pending_keycode == key.keycode() {
                // 同键连击：回放第一次，吞噬第二次（C++ 分支 A 不区分间隔）。
                replay_solo_key(context, pending_keycode, &chord.pending_native);
                let chord = context.chord_mut();
                chord.pending_keycode = None;
                chord.pending_time = None;
                context.clear_chord_prompt();
                return ProcessResult::Accepted;
            }
            if elapsed <= duration {
                // 并击：解冻暂存映射 + 当前映射。
                let mut text = String::new();
                if let Some(last) = chord.last_input_time {
                    let gap = now.duration_since(last).as_millis();
                    if gap > timeout && !context.input().is_empty() {
                        let delimiter = config
                            .get_string("streaming_chord/delimiter")
                            .unwrap_or_else(|| "'".to_string());
                        text.push_str(&delimiter);
                    }
                }
                text.push_str(&chord.pending_mapped);
                if let Some(mapped) = mapped {
                    text.push_str(&mapped);
                }
                context.append_input(&text);
                context.chord_mut().last_input_time = Some(now);
                let chord = context.chord_mut();
                chord.pending_keycode = None;
                chord.pending_time = None;
                context.clear_chord_prompt();
                return ProcessResult::Accepted;
            }
            // 超时：回放原生文本，再处理当前键。
            replay_solo_key(context, pending_keycode, &chord.pending_native);
            let chord = context.chord_mut();
            chord.pending_keycode = None;
            chord.pending_time = None;
            context.clear_chord_prompt();
        }

        if is_chord_key(&name)
            && let Some(mapped) = mapped.clone()
        {
            if let Some(last) = context.chord().last_input_time {
                let gap = now.duration_since(last).as_millis();
                if gap <= duration {
                    context.append_input(&mapped);
                    context.chord_mut().last_input_time = Some(now);
                    return ProcessResult::Accepted;
                }
            }
            let native = native_text(&name).to_string();
            let prompt = prompt_for(&name).to_string();
            let chord = context.chord_mut();
            chord.pending_keycode = Some(key.keycode());
            chord.pending_mapped = mapped;
            chord.pending_native = native;
            chord.pending_time = Some(now);
            context.push_chord_prompt(&prompt);
            return ProcessResult::Accepted;
        }

        if let Some(mapped) = mapped {
            context.append_input(&mapped);
            context.chord_mut().last_input_time = Some(now);
            return ProcessResult::Accepted;
        }
        ProcessResult::Noop
    }
}
