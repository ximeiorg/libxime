//! T9 插件。

pub mod buffer;
pub mod date_translator;
pub mod filter_component;
pub mod processor;
pub use buffer::{SyllableOption, T9Buffer};
pub use processor::T9Processor;

pub mod patch_utils;

pub mod digit_userdict_core;
pub use digit_userdict_core::{Entry, StorageOp, StorageOpKind, T9DigitUserDictCore};

pub mod state_machine;
pub use state_machine::{LeftSelection, StateSnapshot, T9State, T9StateMachine};

pub mod panel_state;
pub use panel_state::{LeftPanelMode, LeftPanelState, LeftPanelStateData, T9PanelStateContext};

pub mod right_commit_utils;
pub use right_commit_utils::{ConsumedResult, ConsumedResultStatus};

pub mod preedit;
pub use preedit::{convert_candidate_preedit, convert_preedit, normalize_pinyin_comment};

pub mod filter;
pub use filter::build_single_char_promotion_order;

pub mod syllable_alignment;
pub use syllable_alignment::{AlignmentResult, MatchType, SyllableAlignment};

pub mod pinyin_map;
pub use pinyin_map::{
    are_digit_codes_matching, candidates, first_syllable_options, greedy_split,
    letter_to_digit_public, pinyin_to_digit_code,
};

pub mod right_commit_handler;
pub use right_commit_handler::{RightCommitContext, RouteType, T9RightCommitHandler};

pub mod apostrophe_strategy;
pub mod letter_buffer_strategy;

pub mod undo_model;
pub use undo_model::{SegmentPhase, T9Segment, T9UndoModel};

pub mod string_utils;

pub mod digit_segment_strategy;

pub mod digit_userdict;
