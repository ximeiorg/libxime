//! 经典 `chord_composer`，对应 `src/rime/gear/chord_composer.cc`。
//!
//! 支持字母键并击、chord prompt、bindings 的 `commit_raw_input`，以及
//! `unhandled_key_notifier` 对 raw sequence 的清理。C++ 的 `ProcessSyntheticKey`
//! 在本实现中简化为直接提交输出字符。

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
};

use algo::algebra::Projection;
use config::Config;
use engine::context::Context;
use engine::key_event::{KeyEvent, KeySequence};
use engine::processor::{ProcessResult, Processor};
use engine::segmentation::Segment;

const XK_BACKSPACE: u32 = 0xff08;
const SHIFT_MASK: i32 = 1 << 0;

#[derive(Default)]
struct ChordingState {
    pressed_keys: BTreeSet<u32>,
    recognized_chord: BTreeSet<u32>,
}

impl ChordingState {
    fn press(&mut self, ch: u32) -> bool {
        self.pressed_keys.insert(ch)
    }

    fn release(&mut self, ch: u32) -> bool {
        self.pressed_keys.remove(&ch)
    }

    fn add_to_chord(&mut self, ch: u32) -> bool {
        self.recognized_chord.insert(ch)
    }

    fn clear(&mut self) {
        self.pressed_keys.clear();
        self.recognized_chord.clear();
    }
}

pub struct ChordComposer {
    chording_keys: KeySequence,
    delimiter: String,
    algebra: Projection,
    output_format: Projection,
    prompt_format: Projection,
    use_control: bool,
    use_alt: bool,
    use_shift: bool,
    use_super: bool,
    use_caps: bool,
    finish_chord_on_first_key_release: bool,
    state: ChordingState,
    editing_chord: bool,
    sending_chord: bool,
    composing: bool,
    raw_sequence: Arc<Mutex<String>>,
    bindings: BTreeMap<KeyEvent, ()>,
    connected: bool,
    update_connected: bool,
    initialized: bool,
}

impl ChordComposer {
    pub fn from_config(config: &Config) -> Self {
        let mut composer = Self {
            chording_keys: KeySequence::new(),
            delimiter: String::new(),
            algebra: Projection::new(),
            output_format: Projection::new(),
            prompt_format: Projection::new(),
            use_control: false,
            use_alt: false,
            use_shift: false,
            use_super: false,
            use_caps: false,
            finish_chord_on_first_key_release: false,
            state: ChordingState::default(),
            editing_chord: false,
            sending_chord: false,
            composing: false,
            raw_sequence: Arc::new(Mutex::new(String::new())),
            bindings: BTreeMap::new(),
            connected: false,
            update_connected: false,
            initialized: false,
        };
        if let Some(alphabet) = config.get_string("chord_composer/alphabet") {
            composer.chording_keys.parse(&alphabet);
        }
        composer.delimiter = config.get_string("speller/delimiter").unwrap_or_default();
        composer.use_control = config
            .get_bool("chord_composer/use_control")
            .unwrap_or(false);
        composer.use_alt = config.get_bool("chord_composer/use_alt").unwrap_or(false);
        composer.use_shift = config.get_bool("chord_composer/use_shift").unwrap_or(false);
        composer.use_super = config.get_bool("chord_composer/use_super").unwrap_or(false);
        composer.use_caps = config.get_bool("chord_composer/use_caps").unwrap_or(false);
        composer.finish_chord_on_first_key_release = config
            .get_bool("chord_composer/finish_chord_on_first_key_release")
            .unwrap_or(false);
        if let Some(list) = config.get_list("chord_composer/algebra") {
            composer.algebra.load(list);
        }
        if let Some(list) = config.get_list("chord_composer/output_format") {
            composer.output_format.load(list);
        }
        if let Some(list) = config.get_list("chord_composer/prompt_format") {
            composer.prompt_format.load(list);
        }
        if let Some(map) = config.get_map("chord_composer/bindings") {
            for (key, value) in map.iter() {
                if value.as_value().map(|value| value.to_string_value())
                    != Some("commit_raw_input".to_string())
                {
                    continue;
                }
                let mut event = KeyEvent::default();
                if event.parse(key) {
                    composer.bindings.insert(event, ());
                }
            }
        }
        composer
    }

    fn raw(&self) -> String {
        self.raw_sequence
            .lock()
            .map(|raw| raw.clone())
            .unwrap_or_default()
    }

    fn set_raw(&self, value: String) {
        if let Ok(mut raw) = self.raw_sequence.lock() {
            *raw = value;
        }
    }

    fn clear_raw(&self) {
        self.set_raw(String::new());
    }

    fn ensure_notifier(&mut self, context: &mut Context) {
        if !self.connected {
            self.connected = true;
            let raw = Arc::clone(&self.raw_sequence);
            let _ = context.connect_unhandled_key(move |_ctx, key| {
                if (key.modifier() & !SHIFT_MASK) == 0
                    && (0x20..=0x7e).contains(&key.keycode())
                    && let Ok(mut raw) = raw.lock()
                {
                    raw.clear();
                }
            });
        }
        if !self.update_connected {
            self.update_connected = true;
            let raw = Arc::clone(&self.raw_sequence);
            let composing = Arc::new(AtomicBool::new(false));
            let _ = context.connect_update(move |ctx| {
                if !ctx.composition().is_empty() {
                    composing.store(true, Ordering::SeqCst);
                } else if composing.swap(false, Ordering::SeqCst)
                    && let Ok(mut raw) = raw.lock()
                {
                    raw.clear();
                }
            });
        }
    }

    fn finish_condition_met(&self) -> bool {
        self.finish_chord_on_first_key_release || self.state.pressed_keys.is_empty()
    }

    fn serialize_chord(&mut self, chord: &BTreeSet<u32>) -> String {
        let mut sequence = KeySequence::new();
        for key in self.chording_keys.iter() {
            if chord.contains(&key.keycode()) {
                sequence.push(*key);
            }
        }
        let mut code = sequence.repr();
        self.algebra.apply_str(&mut code);
        code
    }

    fn update_chord(&mut self, context: &mut Context, chord: &BTreeSet<u32>) {
        if chord.is_empty() || (chord.len() == 1 && chord.contains(&(b' ' as u32))) {
            self.clear_chord(context);
            return;
        }
        let mut code = self.serialize_chord(chord);
        self.prompt_format.apply_str(&mut code);
        if context.composition().is_empty() {
            let mut placeholder = Segment::new(0, context.input().len());
            placeholder.tags.insert("phony".to_string());
            context.composition_mut().segments_mut().push(placeholder);
        }
        if let Some(last) = context.composition_mut().segments_mut().last_mut() {
            last.tags.insert("chord_prompt".to_string());
            last.prompt = code;
        }
    }

    fn clear_chord(&mut self, context: &mut Context) {
        let composition = context.composition_mut();
        if composition.is_empty() {
            return;
        }
        let only_phony = composition.len() == 1
            && composition
                .segments()
                .last()
                .is_some_and(|segment| segment.has_tag("phony"));
        if only_phony {
            context.set_input("");
            context.composition_mut().segments_mut().clear();
            context.clear_menu();
            return;
        }
        if let Some(last) = context.composition_mut().segments_mut().last_mut()
            && last.has_tag("chord_prompt")
        {
            last.prompt.clear();
            last.tags.remove("chord_prompt");
        }
    }

    fn commit_raw_input(&mut self, context: &mut Context) -> bool {
        let raw = self.raw();
        if raw.is_empty() {
            return false;
        }
        context.set_input(raw.clone());
        context.composition_mut().segments_mut().clear();
        context.request_commit(raw, "raw");
        self.clear_raw();
        true
    }

    fn process_function_key(&mut self, key: &KeyEvent, context: &mut Context) -> ProcessResult {
        if self.bindings.contains_key(key) && self.commit_raw_input(context) {
            return ProcessResult::Accepted;
        }
        if !key.release() && (key.keycode() == XK_BACKSPACE || key.keycode() == 0xff1b) {
            self.clear_raw();
        }
        ProcessResult::Noop
    }

    fn process_chording_key(&mut self, key: &KeyEvent, context: &mut Context) -> ProcessResult {
        if (key.ctrl() && !self.use_control)
            || (key.alt() && !self.use_alt)
            || (key.shift() && !self.use_shift)
            || (key.super_key() && !self.use_super)
            || (key.caps() && !self.use_caps)
        {
            self.clear_chord(context);
            self.state.clear();
            return ProcessResult::Noop;
        }
        let ch = base_layer_keycode(key);
        if !self
            .chording_keys
            .iter()
            .any(|candidate| candidate.keycode() == ch)
        {
            self.clear_chord(context);
            self.state.clear();
            return ProcessResult::Noop;
        }
        self.editing_chord = true;
        let result = if key.release() {
            let released = self.state.release(ch);
            if released && self.finish_condition_met() && !self.state.recognized_chord.is_empty() {
                let chord = std::mem::take(&mut self.state.recognized_chord);
                self.finish_chord(context, &chord);
            }
            if released {
                ProcessResult::Accepted
            } else {
                ProcessResult::Rejected
            }
        } else if self.state.press(ch) && self.state.add_to_chord(ch) {
            let chord = self.state.recognized_chord.clone();
            self.update_chord(context, &chord);
            ProcessResult::Accepted
        } else {
            ProcessResult::Accepted
        };
        self.editing_chord = false;
        result
    }

    fn finish_chord(&mut self, context: &mut Context, chord: &BTreeSet<u32>) {
        let mut code = self.serialize_chord(chord);
        self.output_format.apply_str(&mut code);
        self.clear_chord(context);
        let mut sequence = KeySequence::new();
        if !sequence.parse(&code) || sequence.is_empty() {
            return;
        }
        self.sending_chord = true;
        for key in sequence.iter() {
            let fallback = char::from_u32(key.keycode())
                .filter(|ch| ch.is_ascii_graphic() || *ch == ' ' || !ch.is_ascii())
                .map(|ch| ch.to_string());
            context.push_synthetic_key(*key, fallback);
        }
        self.sending_chord = false;
    }

    fn update_composing(&mut self, context: &Context) {
        if !context.input().is_empty() {
            self.composing = true;
        } else if self.composing {
            self.composing = false;
            if !self.editing_chord || self.sending_chord {
                self.clear_raw();
            }
        }
    }
}

fn base_layer_keycode(key: &KeyEvent) -> u32 {
    // Note: QWERTY layout only，与 C++ `map_to_base_layer` 一致。
    const MAP: &[u8] = b" 1'3457'908=,-./\
0123456789;;,=./\
2abcdefghijklmno\
pqrstuvwxyz[\\]6-\
`abcdefghijklmno\
pqrstuvwxyz[\\]`";
    let ch = key.keycode();
    if key.shift() && (0x20..=0x7e).contains(&ch) {
        MAP[(ch - 0x20) as usize] as u32
    } else {
        ch
    }
}

impl Processor for ChordComposer {
    fn process_key(
        &mut self,
        key: &KeyEvent,
        context: &mut Context,
        _config: &Config,
    ) -> ProcessResult {
        if !self.initialized {
            self.initialized = true;
            context.set_option("_chord_typing", true);
        }
        self.ensure_notifier(context);
        if context.get_option("ascii_mode") {
            return ProcessResult::Noop;
        }
        if context.is_synthetic_key() {
            // C++ `sending_chord_` 期间只处理 function key，不再缓冲 raw。
            return self.process_function_key(key, context);
        }
        // 近似 C++ OnContextUpdate：在处理新键前同步组合状态。
        self.update_composing(context);
        if self.sending_chord {
            return self.process_function_key(key, context);
        }
        let is_key_up = key.release();
        let ch = key.keycode();
        if !is_key_up && (0x20..=0x7e).contains(&ch) {
            let modifier_breaks = key.ctrl() || key.alt() || key.super_key() || key.caps();
            if modifier_breaks {
                self.clear_raw();
            } else if (context.input().is_empty() || !self.raw().is_empty())
                && let Ok(mut raw) = self.raw_sequence.lock()
                && let Some(c) = char::from_u32(ch)
            {
                raw.push(c);
            }
        }
        let result = self.process_chording_key(key, context);
        let result = if result == ProcessResult::Noop {
            self.process_function_key(key, context)
        } else {
            result
        };
        self.update_composing(context);
        result
    }
}
