//! Segmentor 与 `abc_segmentor`，对应 `src/rime/segmentor.h` 与
//! `src/rime/gear/abc_segmentor.cc`。

use crate::engine::Engine;
use crate::segmentation::{Segment, Segmentation};
use crate::ticket::Ticket;

pub trait Segmentor {
    fn proceed(&mut self, segmentation: &mut Segmentation) -> bool;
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
    fn proceed(&mut self, segmentation: &mut Segmentation) -> bool {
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
