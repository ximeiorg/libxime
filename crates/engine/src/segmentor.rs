//! Segmentor 与 `abc_segmentor`，对应 `src/rime/segmentor.h` 与
//! `src/rime/gear/abc_segmentor.cc`。

use crate::context::Context;
use crate::engine::Engine;
use crate::segmentation::{Segment, SegmentStatus, Segmentation};
use crate::ticket::Ticket;

pub trait Segmentor {
    fn proceed(&mut self, segmentation: &mut Segmentation, context: &Context) -> bool;
}

pub struct AbcSegmentor {
    alphabet: String,
    delimiter: String,
    initials: String,
    finals: String,
    extra_tags: Vec<String>,
}

impl AbcSegmentor {
    pub const DEFAULT_ALPHABET: &'static str = "zyxwvutsrqponmlkjihgfedcba";

    pub fn new(ticket: &Ticket<'_>) -> Self {
        ticket.schema.map_or_else(
            || Self::from_config(&config::Config::default()),
            |schema| Self::from_config(schema.config()),
        )
    }

    pub fn from_config(config: &config::Config) -> Self {
        let mut segmentor = Self {
            alphabet: Self::DEFAULT_ALPHABET.to_string(),
            delimiter: String::new(),
            initials: String::new(),
            finals: String::new(),
            extra_tags: Vec::new(),
        };
        {
            if let Some(value) = config.get_string("speller/alphabet") {
                segmentor.alphabet = value;
            }
            if let Some(value) = config.get_string("speller/delimiter") {
                segmentor.delimiter = value;
            }
            if let Some(value) = config.get_string("speller/initials") {
                segmentor.initials = value;
            }
            if let Some(value) = config.get_string("speller/finals") {
                segmentor.finals = value;
            }
            if let Some(tags) = config.get_list("abc_segmentor/extra_tags") {
                for i in 0..tags.size() {
                    if let Some(value) = tags.get(i).and_then(|item| item.as_value()) {
                        segmentor.extra_tags.push(value.to_string_value());
                    }
                }
            }
        }
        if segmentor.initials.is_empty() {
            segmentor.initials = segmentor.alphabet.clone();
        }
        segmentor
    }
}

impl Segmentor for AbcSegmentor {
    fn proceed(&mut self, segmentation: &mut Segmentation, _context: &Context) -> bool {
        let input = segmentation.input().as_bytes();
        let j = segmentation.get_current_start_position();
        let mut k = j;
        let mut expecting_an_initial = true;
        while k < input.len() {
            let ch = input[k] as char;
            let is_letter = self.alphabet.contains(ch);
            let is_delimiter = k != 0 && self.delimiter.contains(ch);
            if !is_letter && !is_delimiter {
                break;
            }
            let is_initial = self.initials.contains(ch);
            let is_final = self.finals.contains(ch);
            if expecting_an_initial && !is_initial && !is_delimiter {
                break;
            }
            expecting_an_initial = is_final || is_delimiter;
            k += 1;
        }
        if j < k {
            let mut segment = Segment::new(j, k);
            segment.tags.insert("abc".to_string());
            for tag in &self.extra_tags {
                segment.tags.insert(tag.clone());
            }
            segmentation.add_segment(segment);
        }
        true
    }
}

/// 组件工厂，对应 `Segmentor::Require("abc_segmentor")`。
#[derive(Clone, Copy, Default)]
pub struct SegmentorComponent;

impl SegmentorComponent {
    pub fn create(&self, engine: &Engine) -> Box<dyn Segmentor> {
        let ticket = Ticket::new(engine);
        Box::new(AbcSegmentor::new(&ticket))
    }
}

pub fn require(name: &str) -> Option<SegmentorComponent> {
    (name == "abc_segmentor").then(SegmentorComponent::default)
}

/// `ascii_segmentor`：ascii_mode 下整段作为 raw，结束本轮分词。
#[derive(Default)]
pub struct AsciiSegmentor;

impl Segmentor for AsciiSegmentor {
    fn proceed(&mut self, segmentation: &mut Segmentation, context: &Context) -> bool {
        if !context.get_option("ascii_mode") {
            return true;
        }
        let j = segmentation.get_current_start_position();
        let end = segmentation.input().len();
        if j < end {
            let mut segment = Segment::new(j, end);
            segment.tags.insert("raw".to_string());
            segmentation.add_segment(segment);
        }
        false
    }
}

/// `fallback_segmentor`：没有匹配时逐字符生成 raw 段。
#[derive(Default)]
pub struct FallbackSegmentor;

impl Segmentor for FallbackSegmentor {
    fn proceed(&mut self, segmentation: &mut Segmentation, _context: &Context) -> bool {
        if segmentation.get_current_segment_length() > 0 {
            return false;
        }
        let k = segmentation.get_current_start_position();
        if k == segmentation.input().len() {
            return false;
        }
        if let Some(last) = segmentation.back()
            && last.start == last.end
        {
            segmentation.pop_back();
        }
        if let Some(last) = segmentation.back_mut()
            && last.has_tag("raw")
        {
            last.end = k + 1;
            last.length = last.end.saturating_sub(last.start);
            last.clear();
            last.tags.insert("raw".to_string());
            return false;
        }
        let mut segment = Segment::new(k, k + 1);
        segment.tags.insert("raw".to_string());
        segmentation.forward();
        segmentation.add_segment(segment);
        false
    }
}

/// `affix_segmentor@*`：prefix + code + suffix 分段。
pub struct AffixSegmentor {
    tag: String,
    prefix: String,
    suffix: String,
    tips: String,
    closing_tips: String,
    extra_tags: Vec<String>,
}

impl AffixSegmentor {
    pub fn from_config(config: &config::Config, namespace: &str) -> Self {
        let key = |name: &str| format!("{namespace}/{name}");
        Self {
            tag: config
                .get_string(&key("tag"))
                .unwrap_or_else(|| "abc".to_string()),
            prefix: config.get_string(&key("prefix")).unwrap_or_default(),
            suffix: config.get_string(&key("suffix")).unwrap_or_default(),
            tips: config.get_string(&key("tips")).unwrap_or_default(),
            closing_tips: config.get_string(&key("closing_tips")).unwrap_or_default(),
            extra_tags: config
                .get_list(&key("extra_tags"))
                .map(|list| {
                    list.iter()
                        .filter_map(|item| item.as_value().map(|value| value.to_string_value()))
                        .collect()
                })
                .unwrap_or_default(),
        }
    }
}

impl Segmentor for AffixSegmentor {
    fn proceed(&mut self, segmentation: &mut Segmentation, _context: &Context) -> bool {
        if segmentation.is_empty() {
            return true;
        }
        if !segmentation
            .back()
            .is_some_and(|segment| segment.has_tag(&self.tag))
        {
            if segmentation.size() >= 2 {
                let previous = &segmentation.segments()[segmentation.size() - 2];
                let inherit = previous.has_tag("partial") && previous.has_tag(&self.tag);
                let keep_abc = previous.has_tag("abc");
                if inherit && let Some(last) = segmentation.back_mut() {
                    last.tags.insert(self.tag.clone());
                    if !keep_abc {
                        last.tags.remove("abc");
                    }
                }
            }
            return true;
        }
        let j = segmentation.get_current_start_position();
        let k = segmentation.get_current_end_position();
        let active = segmentation.input().get(j..k).unwrap_or("").to_string();
        if self.prefix.is_empty() || !active.starts_with(&self.prefix) {
            return true;
        }
        let prefix_len = self.prefix.len();
        if active.len() == prefix_len {
            if let Some(segment) = segmentation.back_mut() {
                segment.tags.remove(&self.tag);
                segment.prompt = self.tips.clone();
                segment.tags.insert(format!("{}_prefix", self.tag));
            }
            return true;
        }
        let mut prefix_segment = Segment::new(j, j + prefix_len);
        prefix_segment.status = SegmentStatus::Guess;
        prefix_segment.prompt = self.tips.clone();
        prefix_segment.tags.insert(format!("{}_prefix", self.tag));
        prefix_segment.tags.insert("phony".to_string());
        segmentation.pop_back();
        segmentation.forward();
        segmentation.add_segment(prefix_segment);
        let code_start = j + prefix_len;
        let mut code_segment = Segment::new(code_start, k);
        code_segment.tags.insert(self.tag.clone());
        for tag in &self.extra_tags {
            code_segment.tags.insert(tag.clone());
        }
        segmentation.forward();
        segmentation.add_segment(code_segment);
        if !self.suffix.is_empty() && active.ends_with(&self.suffix) {
            let suffix_len = self.suffix.len();
            let code_end = k - suffix_len;
            let empty_code = segmentation
                .back()
                .is_some_and(|segment| segment.start == code_end);
            if empty_code {
                segmentation.pop_back();
            } else if let Some(segment) = segmentation.back_mut() {
                segment.end = code_end;
                segment.length = segment.end.saturating_sub(segment.start);
            }
            let mut suffix_segment = Segment::new(code_end, code_end + suffix_len);
            suffix_segment.status = SegmentStatus::Guess;
            suffix_segment.prompt = if self.closing_tips.is_empty() {
                self.tips.clone()
            } else {
                self.closing_tips.clone()
            };
            suffix_segment.tags.insert(format!("{}_suffix", self.tag));
            suffix_segment.tags.insert("phony".to_string());
            segmentation.forward();
            segmentation.add_segment(suffix_segment);
        }
        false
    }
}
