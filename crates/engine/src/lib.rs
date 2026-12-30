//! 引擎核心层。
//!
//! 当前落地：
//! - [`key_table`]：键名/修饰键表
//! - [`key_event`]：`KeyEvent` / `KeySequence`
//!
//! 下一步（P5）：Context / Composition / Menu / Schema / Service / Session。

pub mod candidate;
pub mod charset_filter;
pub mod component;
pub mod composition;
pub mod condition;
pub mod context;
pub mod contextual;
pub mod engine;
pub mod filter;
pub mod key_event;
pub mod key_table;
pub mod menu;
pub mod processor;
pub mod registry;
pub mod resource;
pub mod schema;
pub mod segmentation;
pub mod segmentor;
pub mod spans;
pub mod syllable;
pub mod ticket;
pub mod translation;
pub mod translator;

pub use candidate::{
    Candidate, CandidatePtr, GraphSyllabifier, PhraseCandidate, PhraseEntry, PhraseSyllabifier,
    PhraseSyllabifyView, SentenceCandidate, SentenceSyllabifier, ShadowCandidate, SimpleCandidate,
    StaticSpansSyllabifier, UniquifiedCandidate, compare_candidates, get_genuine_candidate,
    get_genuine_candidates, phrase_spans,
};
pub use component::{Component, SimpleComponent};
pub use composition::{CandidatePreview, Composition, Preedit};
pub use condition::condition_matches;
pub use context::Context;
pub use engine::Engine;
pub use filter::Filter;
pub use key_event::{KeyEvent, KeySequence};
pub use key_table::{
    ALT_MASK, CONTROL_MASK, MODIFIER_MASK, RELEASE_MASK, SHIFT_MASK, SUPER_MASK, VOID_SYMBOL,
    key_name, keycode_by_name, modifier_by_name, modifier_name,
};
pub use menu::{Menu, Page};
pub use processor::{ProcessResult, Processor};
pub use registry::Registry;
pub use resource::{FallbackResourceResolver, ResourceResolver, ResourceType};
pub use schema::Schema;
pub use segmentation::{Segment, SegmentStatus, Segmentation};
pub use segmentor::{AbcSegmentor, Segmentor, SegmentorComponent};
pub use spans::Spans;
pub use syllable::{
    EdgeMap, SpellingIndices, SpellingProperties, SpellingType, SyllableGraph, SyllableId,
};
pub use ticket::Ticket;
pub use translation::{MergedTranslation, Translation, UniqueTranslation};
pub use translator::{EchoTranslator, EmptyTranslator, Translator};

pub mod poet;
pub use poet::{Poet, PoetEntry, Sentence, WordGraph};

pub mod language;
