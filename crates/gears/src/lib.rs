//! 组件层占位。按 TODO P5 实现 processors/translators/filters/formatters。

pub mod simplifier;
pub use simplifier::{Converter, Simplifier};

pub mod opencc;
mod opencc_dict;
pub use opencc::Opencc;

pub mod chord_composer;
pub mod chord_processor;
pub use chord_composer::ChordComposer;
pub use chord_processor::StreamingChordProcessor;

pub mod key_pipeline;
pub use key_pipeline::{
    AsciiComposer, ExpressEditor, KeyBinder, Matcher, MatcherWithConfig, Navigator,
    PunctSegmentorWithConfig, PunctTranslator, Punctuator, PunctuatorAction, Recognizer, Selector,
    Speller, punctuator_digit_separator_action, punctuator_post_action,
};

pub mod charset_filter;
pub mod reverse_lookup;
pub mod shape;
pub mod single_char_filter;
