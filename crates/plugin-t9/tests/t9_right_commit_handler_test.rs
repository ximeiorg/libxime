//! 移植自 `librime-t9/test/t9_right_commit_handler_test.cc` 的 digitSegment 部分。

use plugin_t9::buffer::{SyllableOption, T9Buffer};
use plugin_t9::right_commit_handler::{RightCommitContext, T9RightCommitHandler};
use plugin_t9::state_machine::{T9State, T9StateMachine};

fn digit_context(digits: &str) -> RightCommitContext {
    RightCommitContext {
        input_buffer: T9Buffer::new(digits),
        state_machine: {
            let mut machine = T9StateMachine::new();
            machine.enter_input();
            machine
        },
        ..RightCommitContext::default()
    }
}

#[test]
fn digit_segment_full_commit_when_all_digits_consumed() {
    let mut context = digit_context("54482");
    let mut handler = T9RightCommitHandler::new();
    assert!(handler.handle_right_commit(&mut context, Some("ji hua"), 0, -1));
    assert!(context.input_buffer.is_empty());
    assert!(context.state_machine.is_idle());
}

#[test]
fn digit_segment_partial_commit_when_part_consumed() {
    let mut context = digit_context("54482");
    let mut handler = T9RightCommitHandler::new();
    assert!(!handler.handle_right_commit(&mut context, Some("ji"), 0, -1));
    assert_eq!(context.input_buffer.unassigned(), "482");
}

#[test]
fn digit_segment_partial_commit_wo_de() {
    let mut context = digit_context("96339633");
    let mut handler = T9RightCommitHandler::new();
    assert!(!handler.handle_right_commit(&mut context, Some("wo de"), 2, -1));
    assert_eq!(context.input_buffer.unassigned(), "9633");
    assert_eq!(context.input_buffer.consumed_count, 4);
    assert_eq!(context.input_buffer.digit_sequence, "96339633");
    assert!(context.state_machine.is_input());
}

#[test]
fn digit_segment_partial_commit_wo_de_wo_de() {
    let mut context = digit_context("96339633");
    let mut handler = T9RightCommitHandler::new();
    assert!(handler.handle_right_commit(&mut context, Some("wo de wo de"), 4, -1));
    assert!(context.input_buffer.is_empty());
    assert!(context.state_machine.is_idle());
}

#[test]
fn digit_segment_partial_commit_zou_de() {
    let mut context = digit_context("96339633");
    let mut handler = T9RightCommitHandler::new();
    assert!(!handler.handle_right_commit(&mut context, Some("zou de"), 2, -1));
    assert_eq!(context.input_buffer.consumed_count, 4);
    assert_eq!(context.input_buffer.unassigned(), "9633");
}

#[test]
fn digit_segment_partial_syllable_full_commit() {
    let mut context = digit_context("9435");
    let mut handler = T9RightCommitHandler::new();
    assert!(handler.handle_right_commit(&mut context, Some("zhe li"), 2, -1));
    assert!(context.input_buffer.is_empty());
}

#[test]
fn digit_segment_partial_syllable_partial_commit() {
    let mut context = digit_context("94356");
    let mut handler = T9RightCommitHandler::new();
    assert!(!handler.handle_right_commit(&mut context, Some("zhe li"), 2, -1));
    assert_eq!(context.input_buffer.unassigned(), "6");
}

#[test]
fn digit_segment_full_commit_with_null_candidate_pinyin() {
    let mut context = digit_context("54482");
    let mut handler = T9RightCommitHandler::new();
    assert!(!handler.handle_right_commit(&mut context, None, 0, -1));
}

#[test]
fn digit_segment_rime_consumed_yong_dong_full_commit() {
    let mut context = digit_context("96636");
    let mut handler = T9RightCommitHandler::new();
    assert!(handler.handle_right_commit(&mut context, Some("yong dong"), 2, 5));
    assert!(context.input_buffer.is_empty());
    assert!(context.state_machine.is_idle());
}

#[test]
fn digit_segment_rime_consumed_zong_men_full_commit() {
    let mut context = digit_context("96636");
    let mut handler = T9RightCommitHandler::new();
    assert!(handler.handle_right_commit(&mut context, Some("zong men"), 2, 5));
    assert!(context.input_buffer.is_empty());
}

#[test]
fn digit_segment_rime_consumed_yong_partial_commit() {
    let mut context = digit_context("96636");
    let mut handler = T9RightCommitHandler::new();
    assert!(!handler.handle_right_commit(&mut context, Some("yong"), 1, 3));
    assert_eq!(context.input_buffer.consumed_count, 3);
    assert_eq!(context.input_buffer.unassigned(), "36");
}

#[test]
fn digit_segment_rime_consumed_clamped_to_segment() {
    let mut context = digit_context("96636");
    let mut handler = T9RightCommitHandler::new();
    assert!(handler.handle_right_commit(&mut context, Some("yong dong"), 2, 99));
    assert!(context.input_buffer.is_empty());
}

#[test]
fn digit_segment_rime_consumed_negative_fallback_to_align() {
    let mut context = digit_context("96636");
    let mut handler = T9RightCommitHandler::new();
    assert!(handler.handle_right_commit(&mut context, Some("wo men"), 2, -1));
    assert!(context.input_buffer.is_empty());
}

#[test]
fn digit_segment_full_commit_when_all_abbrev_and_no_comment() {
    let mut machine = T9StateMachine::new();
    machine.restore_from(
        T9State::Selection,
        Some(SyllableOption::new("j", 1)),
        Some("5".to_string()),
        "",
        vec![SyllableOption::new("j", 1)],
    );
    let mut context = RightCommitContext {
        input_buffer: T9Buffer::with_state("5", vec![SyllableOption::new("j", 1)], 1, 1, false, -1),
        state_machine: machine,
        ..RightCommitContext::default()
    };
    let mut handler = T9RightCommitHandler::new();
    assert!(handler.handle_right_commit(&mut context, None, 0, -1));
    assert!(context.input_buffer.is_empty());
}

#[test]
fn empty_buffer_returns_true() {
    let mut context = RightCommitContext {
        input_buffer: T9Buffer::default(),
        state_machine: T9StateMachine::new(),
        ..RightCommitContext::default()
    };
    let mut handler = T9RightCommitHandler::new();
    assert!(handler.handle_right_commit(&mut context, Some("ji"), 0, -1));
}

#[test]
fn letter_buffer_full_commit_when_all_consumed() {
    let selections = vec![SyllableOption::new("ji", 2), SyllableOption::new("hua", 3)];
    let mut machine = T9StateMachine::new();
    machine.restore_from(
        T9State::Selection,
        selections.last().cloned(),
        Some("482".to_string()),
        "ji",
        selections.clone(),
    );
    let mut context = RightCommitContext {
        input_buffer: T9Buffer::with_state("54482", selections, 5, 5, false, -1),
        state_machine: machine,
        ..RightCommitContext::default()
    };
    let mut handler = T9RightCommitHandler::new();
    assert!(handler.handle_right_commit(&mut context, Some("ji hua"), 2, -1));
    assert!(context.input_buffer.is_empty());
    assert!(context.state_machine.is_idle());
}

#[test]
fn letter_buffer_full_commit_when_candidate_covers_all() {
    let selections = vec![
        SyllableOption::new("li", 2),
        SyllableOption::new("gu", 2),
        SyllableOption::new("b", 1),
    ];
    let mut machine = T9StateMachine::new();
    machine.restore_from(
        T9State::Selection,
        selections.last().cloned(),
        Some("2".to_string()),
        "ligu",
        selections.clone(),
    );
    let mut context = RightCommitContext {
        input_buffer: T9Buffer::with_state("54482", selections, 5, 5, false, -1),
        state_machine: machine,
        ..RightCommitContext::default()
    };
    let mut handler = T9RightCommitHandler::new();
    assert!(!handler.handle_right_commit(&mut context, Some("li gu b"), 2, -1));
    assert_eq!(context.input_buffer.selected_pinyin(), "b");
}

#[test]
fn letter_buffer_partial_commit_bug4() {
    let selections = vec![SyllableOption::new("pi", 2), SyllableOption::new("h", 1)];
    let mut machine = T9StateMachine::new();
    machine.restore_from(
        T9State::Selection,
        selections.last().cloned(),
        Some("4".to_string()),
        "pi",
        selections.clone(),
    );
    let mut context = RightCommitContext {
        input_buffer: T9Buffer::with_state("744", selections, 3, 3, false, -1),
        state_machine: machine,
        ..RightCommitContext::default()
    };
    let mut handler = T9RightCommitHandler::new();
    assert!(!handler.handle_right_commit(&mut context, Some("pi h"), 1, -1));
    assert_eq!(context.input_buffer.selected_pinyin(), "h");
}

#[test]
fn letter_buffer_partial_selection_consumption_li_gua() {
    let selections = vec![SyllableOption::new("li", 2), SyllableOption::new("gua", 3)];
    let mut machine = T9StateMachine::new();
    machine.restore_from(
        T9State::Selection,
        selections.last().cloned(),
        Some("482".to_string()),
        "li",
        selections.clone(),
    );
    let mut context = RightCommitContext {
        input_buffer: T9Buffer::with_state("54482", selections, 5, 5, false, -1),
        state_machine: machine,
        ..RightCommitContext::default()
    };
    let mut handler = T9RightCommitHandler::new();
    assert!(!handler.handle_right_commit(&mut context, Some("li gu"), 2, -1));
    assert!(context.input_buffer.selections.is_empty());
    assert_eq!(context.input_buffer.unassigned(), "2");
    assert_eq!(context.input_buffer.to_rime_input_string('\''), "2");
}

#[test]
fn apostrophe_full_commit_when_all_consumed() {
    let sels = vec![SyllableOption::new("ji", 2)];
    let mut context = RightCommitContext {
        input_buffer: T9Buffer::with_state("54482", sels, 2, 5, false, -1),
        state_machine: {
            let mut m = T9StateMachine::new();
            m.enter_input();
            m
        },
        ..RightCommitContext::default()
    };
    let mut handler = T9RightCommitHandler::new();
    assert!(handler.handle_right_commit(&mut context, Some("ji hua"), 0, -1));
    assert!(context.input_buffer.is_empty());
}

#[test]
fn apostrophe_partial_commit_with_remaining_digits() {
    let sels = vec![SyllableOption::new("ji", 2)];
    let mut context = RightCommitContext {
        input_buffer: T9Buffer::with_state("54482", sels, 2, 5, false, -1),
        state_machine: {
            let mut m = T9StateMachine::new();
            m.enter_input();
            m
        },
        ..RightCommitContext::default()
    };
    let mut handler = T9RightCommitHandler::new();
    assert!(!handler.handle_right_commit(&mut context, Some("ji"), 0, -1));
    assert_eq!(context.input_buffer.unassigned(), "482");
}

#[test]
fn jianpin_alignment_full_commit() {
    let sels = vec![SyllableOption::new("k", 1), SyllableOption::new("he", 2)];
    let mut machine = T9StateMachine::new();
    machine.restore_from(
        T9State::Selection,
        sels.last().cloned(),
        Some("43".to_string()),
        "k",
        sels.clone(),
    );
    let mut context = RightCommitContext {
        input_buffer: T9Buffer::with_state("543", sels, 3, 3, false, -1),
        state_machine: machine,
        ..RightCommitContext::default()
    };
    let mut handler = T9RightCommitHandler::new();
    assert!(handler.handle_right_commit(&mut context, Some("ka ha er"), 3, -1));
    assert!(context.input_buffer.is_empty());
    assert!(context.state_machine.is_idle());
}

#[test]
fn candidate_pinyin_prefix_of_selected_option() {
    let sels = vec![SyllableOption::new("tian", 4)];
    let mut machine = T9StateMachine::new();
    machine.restore_from(
        T9State::Selection,
        sels.last().cloned(),
        Some("8426".to_string()),
        "",
        sels.clone(),
    );
    let mut context = RightCommitContext {
        input_buffer: T9Buffer::with_state("8426", sels, 4, 4, false, -1),
        state_machine: machine,
        ..RightCommitContext::default()
    };
    let mut handler = T9RightCommitHandler::new();
    assert!(!handler.handle_right_commit(&mut context, Some("ti"), 1, -1));
    assert!(context.state_machine.is_input());
    assert_eq!(context.input_buffer.unassigned(), "26");
}

#[test]
fn separator_full_commit_543_jia_ge() {
    let mut buffer = T9Buffer::with_state("543", vec![], 0, 3, true, 1);
    buffer.separator_positions = vec![1];
    let mut context = RightCommitContext {
        input_buffer: buffer,
        state_machine: {
            let mut m = T9StateMachine::new();
            m.enter_input();
            m
        },
        ..RightCommitContext::default()
    };
    let mut handler = T9RightCommitHandler::new();
    assert!(handler.handle_right_commit(&mut context, Some("jia ge"), 2, -1));
    assert!(context.input_buffer.is_empty());
}

#[test]
fn multi_separator_full_commit_5436() {
    let mut buffer = T9Buffer::with_state("5436", vec![], 0, 4, false, -1);
    buffer.separator_positions = vec![1, 3];
    let mut context = RightCommitContext {
        input_buffer: buffer,
        state_machine: {
            let mut m = T9StateMachine::new();
            m.enter_input();
            m
        },
        ..RightCommitContext::default()
    };
    let mut handler = T9RightCommitHandler::new();
    assert!(handler.handle_right_commit(&mut context, Some("jian ge mian"), 3, -1));
    assert!(context.input_buffer.is_empty());
}

#[test]
fn multi_separator_full_commit_5436_ming() {
    let mut buffer = T9Buffer::with_state("5436", vec![], 0, 4, false, -1);
    buffer.separator_positions = vec![1, 3];
    let mut context = RightCommitContext {
        input_buffer: buffer,
        state_machine: {
            let mut m = T9StateMachine::new();
            m.enter_input();
            m
        },
        ..RightCommitContext::default()
    };
    let mut handler = T9RightCommitHandler::new();
    assert!(handler.handle_right_commit(&mut context, Some("jian ge ming"), 3, -1));
    assert!(context.input_buffer.is_empty());
}

#[test]
fn t11_5_locked_digits_zero_when_selections_empty() {
    let mut machine = T9StateMachine::new();
    machine.enter_input();
    let mut context = RightCommitContext {
        input_buffer: T9Buffer::with_state("543", vec![], 1, 3, true, 1),
        state_machine: machine,
        ..RightCommitContext::default()
    };
    let mut handler = T9RightCommitHandler::new();
    assert!(handler.handle_right_commit(&mut context, Some("he"), 1, -1));
    assert!(context.input_buffer.is_empty());
}

#[test]
fn t11_7_apostrophe_consumed_digits_from_pinyin() {
    let sels = vec![SyllableOption::new("k", 1)];
    let mut machine = T9StateMachine::new();
    machine.enter_input();
    machine.restore_from(
        T9State::Input,
        Some(sels[0].clone()),
        Some("5".to_string()),
        "",
        sels.clone(),
    );
    let mut context = RightCommitContext {
        input_buffer: T9Buffer::with_state("543", sels, 1, 3, false, -1),
        state_machine: machine,
        ..RightCommitContext::default()
    };
    let mut handler = T9RightCommitHandler::new();
    assert!(!handler.handle_right_commit(&mut context, Some("ku"), 1, -1));
    assert_eq!(context.input_buffer.unassigned(), "43");
}

#[test]
fn t11_6_letter_buffer_consumed_digits_from_pinyin() {
    let sels = vec![SyllableOption::new("k", 1), SyllableOption::new("he", 2)];
    let mut machine = T9StateMachine::new();
    machine.restore_from(
        T9State::Selection,
        sels.last().cloned(),
        Some("43".to_string()),
        "k",
        sels.clone(),
    );
    let mut context = RightCommitContext {
        input_buffer: T9Buffer::with_state("543", sels, 3, 3, false, -1),
        state_machine: machine,
        ..RightCommitContext::default()
    };
    let mut handler = T9RightCommitHandler::new();
    assert!(!handler.handle_right_commit(&mut context, Some("ke"), 1, -1));
    assert_eq!(context.input_buffer.selections.len(), 1);
    assert_eq!(context.input_buffer.selections[0].pinyin, "he");
    assert_eq!(context.input_buffer.unassigned(), "");
    assert_eq!(context.input_buffer.to_rime_input_string('\''), "he");
}

#[test]
fn single_syllable_no_consume_from_unassigned() {
    let sels = vec![SyllableOption::new("j", 1)];
    let mut machine = T9StateMachine::new();
    machine.restore_from(
        T9State::Selection,
        sels.last().cloned(),
        Some("4482".to_string()),
        "j",
        sels.clone(),
    );
    let mut context = RightCommitContext {
        input_buffer: T9Buffer::with_state("54482", sels, 1, 5, false, -1),
        state_machine: machine,
        ..RightCommitContext::default()
    };
    let mut handler = T9RightCommitHandler::new();
    assert!(!handler.handle_right_commit(&mut context, Some("ji"), 1, -1));
    assert!(!context.input_buffer.is_empty());
    assert!(context.input_buffer.selections.is_empty());
    assert_eq!(context.input_buffer.unassigned(), "4482");
    assert_eq!(context.input_buffer.digit_sequence, "4482");
    assert!(context.state_machine.is_input());
}

#[test]
fn t11_2_letter_buffer_remaining_digits_54482_ji_hua() {
    let sels = vec![SyllableOption::new("ji", 2), SyllableOption::new("hua", 3)];
    let mut machine = T9StateMachine::new();
    machine.restore_from(
        T9State::Selection,
        sels.last().cloned(),
        Some("482".to_string()),
        "ji",
        sels.clone(),
    );
    let mut context = RightCommitContext {
        input_buffer: T9Buffer::with_state("54482", sels, 5, 5, false, -1),
        state_machine: machine,
        ..RightCommitContext::default()
    };
    let mut handler = T9RightCommitHandler::new();
    assert!(!handler.handle_right_commit(&mut context, Some("ji hu"), 2, -1));
    assert!(context.input_buffer.selections.is_empty());
    assert_eq!(context.input_buffer.unassigned(), "2");
    assert_eq!(context.input_buffer.to_rime_input_string('\''), "2");
}

#[test]
fn t11_8_letter_buffer_preserve_remaining_selections() {
    let sels = vec![
        SyllableOption::new("jiu", 3),
        SyllableOption::new("jian", 4),
    ];
    let mut machine = T9StateMachine::new();
    machine.restore_from(
        T9State::Selection,
        sels.last().cloned(),
        Some("5426".to_string()),
        "jiu",
        sels.clone(),
    );
    let mut context = RightCommitContext {
        input_buffer: T9Buffer::with_state("5485426", sels, 7, 7, false, -1),
        state_machine: machine,
        ..RightCommitContext::default()
    };
    let mut handler = T9RightCommitHandler::new();
    assert!(!handler.handle_right_commit(&mut context, Some("jiu"), 1, -1));
    assert_eq!(context.input_buffer.selections.len(), 1);
    assert_eq!(context.input_buffer.selections[0].pinyin, "jian");
    assert_eq!(context.input_buffer.unassigned(), "");
    assert_eq!(context.input_buffer.to_rime_input_string('\''), "jian");
}

#[test]
fn letter_buffer_initial_only_match_543_kai_hu() {
    let sels = vec![SyllableOption::new("k", 1), SyllableOption::new("he", 2)];
    let mut machine = T9StateMachine::new();
    machine.restore_from(
        T9State::Selection,
        sels.last().cloned(),
        Some("43".to_string()),
        "k",
        sels.clone(),
    );
    let mut context = RightCommitContext {
        input_buffer: T9Buffer::with_state("543", sels, 3, 3, false, -1),
        state_machine: machine,
        ..RightCommitContext::default()
    };
    let mut handler = T9RightCommitHandler::new();
    assert!(!handler.handle_right_commit(&mut context, Some("kai hu"), 2, -1));
    assert!(context.input_buffer.selections.is_empty());
    assert_eq!(context.input_buffer.unassigned(), "3");
}

#[test]
fn t11_4_all_full_pinyin_branch_send_pinyin() {
    let sels = vec![SyllableOption::new("tian", 4)];
    let mut machine = T9StateMachine::new();
    machine.restore_from(
        T9State::Selection,
        sels.last().cloned(),
        Some("8426".to_string()),
        "",
        sels.clone(),
    );
    let mut context = RightCommitContext {
        input_buffer: T9Buffer::with_state("8426", sels, 4, 4, false, -1),
        state_machine: machine,
        ..RightCommitContext::default()
    };
    let mut handler = T9RightCommitHandler::new();
    assert!(!handler.handle_right_commit(&mut context, Some("ti"), 1, -1));
    assert!(context.state_machine.is_input());
    assert_eq!(context.input_buffer.unassigned(), "26");
}

#[test]
fn apostrophe_single_syllable_partial_match_54482_jin() {
    let sels = vec![SyllableOption::new("j", 1)];
    let mut machine = T9StateMachine::new();
    machine.restore_from(
        T9State::Selection,
        sels.last().cloned(),
        Some("4482".to_string()),
        "j",
        sels.clone(),
    );
    let mut context = RightCommitContext {
        input_buffer: T9Buffer::with_state("54482", sels, 1, 5, false, -1),
        state_machine: machine,
        ..RightCommitContext::default()
    };
    let mut handler = T9RightCommitHandler::new();
    assert!(!handler.handle_right_commit(&mut context, Some("jin"), 1, -1));
    assert!(!context.input_buffer.is_empty());
    assert!(context.input_buffer.selections.is_empty());
    assert_eq!(context.input_buffer.unassigned(), "4482");
    assert_eq!(context.input_buffer.digit_sequence, "4482");
    assert!(context.state_machine.is_input());
}

#[test]
fn apostrophe_multi_syllable_full_commit_jie_gou_hua() {
    let sels = vec![SyllableOption::new("j", 1)];
    let mut machine = T9StateMachine::new();
    machine.restore_from(
        T9State::Selection,
        sels.last().cloned(),
        Some("4482".to_string()),
        "j",
        sels.clone(),
    );
    let mut context = RightCommitContext {
        input_buffer: T9Buffer::with_state("54482", sels, 1, 5, false, -1),
        state_machine: machine,
        ..RightCommitContext::default()
    };
    let mut handler = T9RightCommitHandler::new();
    assert!(handler.handle_right_commit(&mut context, Some("jie gou hua"), 3, -1));
    assert!(context.input_buffer.is_empty());
    assert!(context.state_machine.is_idle());
}

#[test]
fn apostrophe_multi_syllable_partial_commit_jie_hun_hou() {
    let sels = vec![SyllableOption::new("j", 1)];
    let mut machine = T9StateMachine::new();
    machine.restore_from(
        T9State::Selection,
        sels.last().cloned(),
        Some("4482".to_string()),
        "j",
        sels.clone(),
    );
    let mut context = RightCommitContext {
        input_buffer: T9Buffer::with_state("54482", sels, 1, 5, false, -1),
        state_machine: machine,
        ..RightCommitContext::default()
    };
    let mut handler = T9RightCommitHandler::new();
    assert!(!handler.handle_right_commit(&mut context, Some("jie hun hou"), 3, -1));
    assert!(!context.input_buffer.is_empty());
    assert!(context.input_buffer.selections.is_empty());
    assert_eq!(context.input_buffer.unassigned(), "82");
    assert_eq!(context.input_buffer.digit_sequence, "82");
    assert!(context.state_machine.is_input());
}

use plugin_t9::right_commit_handler::check_extra_syllable_commit;

#[test]
fn check_extra_syllable_full_when_covering_syl_matches_last_sel() {
    let syllables: Vec<String> = ["kai", "de", "qi", "wan", "xiao"]
        .iter()
        .map(|value| value.to_string())
        .collect();
    let check = check_extra_syllable_commit(&syllables, 4, &SyllableOption::new("w", 1), false, 5);
    assert!(check.last_syl_covers_prev_opt);
    assert!(check.is_full_commit);
}

#[test]
fn check_extra_syllable_not_full_when_covering_syl_mismatch() {
    let syllables: Vec<String> = ["kai", "hu"].iter().map(|v| v.to_string()).collect();
    let check = check_extra_syllable_commit(&syllables, 2, &SyllableOption::new("he", 2), false, 2);
    assert!(!check.last_syl_covers_prev_opt);
    assert!(!check.is_full_commit);
}

#[test]
fn check_extra_syllable_not_full_when_text_length_insufficient() {
    let syllables: Vec<String> = ["kai", "de", "qi", "wan", "xiao"]
        .iter()
        .map(|value| value.to_string())
        .collect();
    let check = check_extra_syllable_commit(&syllables, 4, &SyllableOption::new("w", 1), false, 4);
    assert!(!check.is_full_commit);
}

#[test]
fn check_extra_syllable_full_when_unassigned() {
    let syllables: Vec<String> = ["jia", "ge", "hu", "c"]
        .iter()
        .map(|value| value.to_string())
        .collect();
    let check = check_extra_syllable_commit(&syllables, 3, &SyllableOption::new("hu", 2), true, 4);
    assert!(check.is_full_commit);
}

#[test]
fn check_extra_syllable_full_when_last_syl_equals_prev_opt() {
    let syllables: Vec<String> = ["kai", "hu"].iter().map(|v| v.to_string()).collect();
    let check = check_extra_syllable_commit(&syllables, 2, &SyllableOption::new("hu", 2), false, 2);
    assert!(check.is_full_commit);
}

#[test]
fn letter_buffer_all_abbrev_completion_extra_syllable_5379() {
    let sels = vec![
        SyllableOption::new("k", 1),
        SyllableOption::new("d", 1),
        SyllableOption::new("q", 1),
        SyllableOption::new("w", 1),
    ];
    let mut machine = T9StateMachine::new();
    machine.restore_from(
        T9State::Selection,
        sels.last().cloned(),
        Some("9".to_string()),
        "kdq",
        sels.clone(),
    );
    let mut context = RightCommitContext {
        input_buffer: T9Buffer::with_state("5379", sels, 4, 4, false, -1),
        state_machine: machine,
        ..RightCommitContext::default()
    };
    let mut handler = T9RightCommitHandler::new();
    assert!(handler.handle_right_commit(&mut context, Some("kai de qi wan xiao"), 5, -1));
    assert!(context.input_buffer.is_empty());
    assert!(context.state_machine.is_idle());
}

#[test]
fn letter_buffer_selection_offset_consumption() {
    let sels = vec![SyllableOption::new("pi", 2), SyllableOption::new("h", 1)];
    let mut machine = T9StateMachine::new();
    machine.restore_from(
        T9State::Selection,
        sels.last().cloned(),
        Some("4".to_string()),
        "",
        sels.clone(),
    );
    let mut context = RightCommitContext {
        input_buffer: T9Buffer::with_state("23744", sels, 5, 5, false, -1),
        state_machine: machine,
        ..RightCommitContext::default()
    };
    let mut handler = T9RightCommitHandler::new();
    assert!(!handler.handle_right_commit(&mut context, Some("pi"), 1, -1));
    assert_eq!(context.input_buffer.digit_sequence, "4");
    assert_eq!(context.input_buffer.selections.len(), 1);
    assert_eq!(context.input_buffer.selections[0].pinyin, "h");
    assert_eq!(context.input_buffer.consumed_count, 1);
    assert!(context.state_machine.is_selection());
    assert_eq!(context.state_machine.selected_option().unwrap().pinyin, "h");
}

#[test]
fn letter_buffer_mixed_abbrev_full_pinyin_full_commit_54482() {
    let sels = vec![
        SyllableOption::new("j", 1),
        SyllableOption::new("g", 1),
        SyllableOption::new("hu", 2),
        SyllableOption::new("c", 1),
    ];
    let mut machine = T9StateMachine::new();
    machine.restore_from(
        T9State::Selection,
        sels.last().cloned(),
        Some("2".to_string()),
        "jghu",
        sels.clone(),
    );
    let mut context = RightCommitContext {
        input_buffer: T9Buffer::with_state("54482", sels, 5, 5, false, -1),
        state_machine: machine,
        ..RightCommitContext::default()
    };
    let mut handler = T9RightCommitHandler::new();
    assert!(handler.handle_right_commit(&mut context, Some("ji gou hu chu"), 4, -1));
    assert!(context.input_buffer.is_empty());
    assert!(context.state_machine.is_idle());
}

#[test]
fn letter_buffer_full_match_last_syllable_54482() {
    let sels = vec![
        SyllableOption::new("j", 1),
        SyllableOption::new("g", 1),
        SyllableOption::new("hu", 2),
        SyllableOption::new("a", 1),
    ];
    let mut machine = T9StateMachine::new();
    machine.restore_from(
        T9State::Selection,
        sels.last().cloned(),
        Some("2".to_string()),
        "jghu",
        sels.clone(),
    );
    let mut context = RightCommitContext {
        input_buffer: T9Buffer::with_state("54482", sels, 5, 5, false, -1),
        state_machine: machine,
        ..RightCommitContext::default()
    };
    let mut handler = T9RightCommitHandler::new();
    assert!(handler.handle_right_commit(&mut context, Some("jiu guo hu a"), 4, -1));
    assert!(context.input_buffer.is_empty());
    assert!(context.state_machine.is_idle());
}

#[test]
fn letter_buffer_selection_with_unassigned_54482_ji_ge_hu_c() {
    let sels = vec![
        SyllableOption::new("j", 1),
        SyllableOption::new("g", 1),
        SyllableOption::new("hu", 2),
    ];
    let mut machine = T9StateMachine::new();
    machine.restore_from(
        T9State::Selection,
        sels.last().cloned(),
        Some("48".to_string()),
        "jghu",
        sels.clone(),
    );
    let mut context = RightCommitContext {
        input_buffer: T9Buffer::with_state("54482", sels, 4, 5, false, -1),
        state_machine: machine,
        ..RightCommitContext::default()
    };
    let mut handler = T9RightCommitHandler::new();
    assert!(handler.handle_right_commit(&mut context, Some("jia ge hu c"), 4, -1));
    assert!(context.input_buffer.is_empty());
    assert!(context.state_machine.is_idle());
}

#[test]
fn letter_buffer_selection_with_unassigned_ji_ge_partial() {
    let sels = vec![
        SyllableOption::new("j", 1),
        SyllableOption::new("g", 1),
        SyllableOption::new("hu", 2),
    ];
    let mut machine = T9StateMachine::new();
    machine.restore_from(
        T9State::Selection,
        sels.last().cloned(),
        Some("48".to_string()),
        "jghu",
        sels.clone(),
    );
    let mut context = RightCommitContext {
        input_buffer: T9Buffer::with_state("54482", sels, 4, 5, false, -1),
        state_machine: machine,
        ..RightCommitContext::default()
    };
    let mut handler = T9RightCommitHandler::new();
    assert!(!handler.handle_right_commit(&mut context, Some("jia ge"), 2, -1));
    assert!(!context.input_buffer.is_empty());
    assert_eq!(context.input_buffer.selections.len(), 1);
    assert_eq!(context.input_buffer.selections[0].pinyin, "hu");
    assert!(!context.state_machine.is_idle());
}

#[test]
fn letter_buffer_partial_consume_ji_ge_hu_b() {
    let sels = vec![
        SyllableOption::new("j", 1),
        SyllableOption::new("g", 1),
        SyllableOption::new("hu", 2),
        SyllableOption::new("b", 1),
    ];
    let mut machine = T9StateMachine::new();
    machine.restore_from(
        T9State::Selection,
        sels.last().cloned(),
        Some("2".to_string()),
        "jghub",
        sels.clone(),
    );
    let mut context = RightCommitContext {
        input_buffer: T9Buffer::with_state("54482", sels, 5, 5, false, -1),
        state_machine: machine,
        ..RightCommitContext::default()
    };
    let mut handler = T9RightCommitHandler::new();
    assert!(!handler.handle_right_commit(&mut context, Some("ji ge"), 2, -1));
    assert_eq!(context.input_buffer.selections.len(), 2);
    assert_eq!(context.input_buffer.selections[0].pinyin, "hu");
    assert_eq!(context.input_buffer.selections[1].pinyin, "b");
}

fn single_syllable_boundary_case(candidate: &str) {
    let sels = vec![
        SyllableOption::new("j", 1),
        SyllableOption::new("g", 1),
        SyllableOption::new("hu", 2),
        SyllableOption::new("b", 1),
    ];
    let mut machine = T9StateMachine::new();
    machine.restore_from(
        T9State::Selection,
        sels.last().cloned(),
        Some("2".to_string()),
        "jghub",
        sels.clone(),
    );
    let mut context = RightCommitContext {
        input_buffer: T9Buffer::with_state("54482", sels, 5, 5, false, -1),
        state_machine: machine,
        ..RightCommitContext::default()
    };
    let mut handler = T9RightCommitHandler::new();
    assert!(!handler.handle_right_commit(&mut context, Some(candidate), 1, -1));
    assert!(!context.input_buffer.is_empty());
    assert_eq!(context.input_buffer.selections.len(), 3);
    assert_eq!(context.input_buffer.selections[0].pinyin, "g");
    assert_eq!(context.input_buffer.selections[1].pinyin, "hu");
    assert_eq!(context.input_buffer.selections[2].pinyin, "b");
    assert!(!context.state_machine.is_idle());
}

#[test]
fn single_syllable_no_cross_boundary_jin() {
    single_syllable_boundary_case("jin");
}

#[test]
fn single_syllable_no_cross_boundary_jun() {
    single_syllable_boundary_case("jun");
}

#[test]
fn single_syllable_no_cross_boundary_jiong() {
    single_syllable_boundary_case("jiong");
}

#[test]
fn single_syllable_no_cross_boundary_jiang() {
    single_syllable_boundary_case("jiang");
}

#[test]
fn letter_buffer_with_unassigned_54482_jin() {
    let sels = vec![
        SyllableOption::new("j", 1),
        SyllableOption::new("g", 1),
        SyllableOption::new("hu", 2),
    ];
    let mut machine = T9StateMachine::new();
    machine.restore_from(
        T9State::Selection,
        sels.last().cloned(),
        Some("482".to_string()),
        "jghu",
        sels.clone(),
    );
    let mut context = RightCommitContext {
        input_buffer: T9Buffer::with_state("54482", sels, 4, 5, false, -1),
        state_machine: machine,
        ..RightCommitContext::default()
    };
    let mut handler = T9RightCommitHandler::new();
    assert!(!handler.handle_right_commit(&mut context, Some("jin"), 1, -1));
    assert_eq!(context.input_buffer.selections.len(), 2);
    assert_eq!(context.input_buffer.selections[0].pinyin, "g");
    assert_eq!(context.input_buffer.selections[1].pinyin, "hu");
    assert_eq!(context.input_buffer.unassigned(), "2");
    assert!(!context.state_machine.is_idle());
}

#[test]
fn letter_buffer_with_unassigned_54482_guan_hu() {
    let sels = vec![SyllableOption::new("g", 1), SyllableOption::new("hu", 2)];
    let mut machine = T9StateMachine::new();
    machine.restore_from(
        T9State::Selection,
        sels.last().cloned(),
        Some("482".to_string()),
        "",
        sels.clone(),
    );
    let mut context = RightCommitContext {
        input_buffer: T9Buffer::with_state("4482", sels, 3, 4, false, -1),
        state_machine: machine,
        ..RightCommitContext::default()
    };
    let mut handler = T9RightCommitHandler::new();
    assert!(!handler.handle_right_commit(&mut context, Some("guan hu"), 2, -1));
    assert!(context.input_buffer.selections.is_empty());
    assert_eq!(context.input_buffer.unassigned(), "2");
    assert!(context.state_machine.is_input());
}

#[test]
fn letter_buffer_with_unassigned_54482_kong() {
    let sels = vec![
        SyllableOption::new("k", 1),
        SyllableOption::new("h", 1),
        SyllableOption::new("hu", 2),
    ];
    let mut machine = T9StateMachine::new();
    machine.restore_from(
        T9State::Selection,
        sels.last().cloned(),
        Some("482".to_string()),
        "khhu",
        sels.clone(),
    );
    let mut context = RightCommitContext {
        input_buffer: T9Buffer::with_state("54482", sels, 4, 5, false, -1),
        state_machine: machine,
        ..RightCommitContext::default()
    };
    let mut handler = T9RightCommitHandler::new();
    assert!(!handler.handle_right_commit(&mut context, Some("kong"), 1, -1));
    assert_eq!(context.input_buffer.selections.len(), 2);
    assert_eq!(context.input_buffer.selections[0].pinyin, "h");
    assert_eq!(context.input_buffer.selections[1].pinyin, "hu");
    assert_eq!(context.input_buffer.unassigned(), "2");
}

#[test]
fn letter_buffer_with_unassigned_54482_kai_hu() {
    let sels = vec![
        SyllableOption::new("k", 1),
        SyllableOption::new("h", 1),
        SyllableOption::new("hu", 2),
    ];
    let mut machine = T9StateMachine::new();
    machine.restore_from(
        T9State::Selection,
        sels.last().cloned(),
        Some("482".to_string()),
        "khhu",
        sels.clone(),
    );
    let mut context = RightCommitContext {
        input_buffer: T9Buffer::with_state("54482", sels, 4, 5, false, -1),
        state_machine: machine,
        ..RightCommitContext::default()
    };
    let mut handler = T9RightCommitHandler::new();
    assert!(!handler.handle_right_commit(&mut context, Some("kai hu"), 2, -1));
    assert_eq!(context.input_buffer.selections.len(), 1);
    assert_eq!(context.input_buffer.selections[0].pinyin, "hu");
    assert_eq!(context.input_buffer.unassigned(), "2");
}

#[test]
fn letter_buffer_with_unassigned_54482_kai_hu_hang() {
    let sels = vec![SyllableOption::new("k", 1), SyllableOption::new("h", 1)];
    let mut machine = T9StateMachine::new();
    machine.restore_from(
        T9State::Selection,
        sels.last().cloned(),
        Some("482".to_string()),
        "kh",
        sels.clone(),
    );
    let mut context = RightCommitContext {
        input_buffer: T9Buffer::with_state("54482", sels, 2, 5, false, -1),
        state_machine: machine,
        ..RightCommitContext::default()
    };
    let mut handler = T9RightCommitHandler::new();
    assert!(!handler.handle_right_commit(&mut context, Some("kai hu hang"), 3, -1));
    assert!(context.input_buffer.selections.is_empty());
    assert_eq!(context.input_buffer.unassigned(), "82");
}

#[test]
fn letter_buffer_with_unassigned_54482_hai() {
    let sels = vec![SyllableOption::new("h", 1), SyllableOption::new("hu", 2)];
    let mut machine = T9StateMachine::new();
    machine.restore_from(
        T9State::Selection,
        sels.last().cloned(),
        Some("482".to_string()),
        "",
        sels.clone(),
    );
    let mut context = RightCommitContext {
        input_buffer: T9Buffer::with_state("54482", sels, 4, 5, false, -1),
        state_machine: machine,
        ..RightCommitContext::default()
    };
    let mut handler = T9RightCommitHandler::new();
    assert!(!handler.handle_right_commit(&mut context, Some("hai"), 1, -1));
    assert_eq!(context.input_buffer.selections.len(), 1);
    assert_eq!(context.input_buffer.selections[0].pinyin, "hu");
    assert_eq!(context.input_buffer.unassigned(), "2");
}

#[test]
fn letter_buffer_full_commit_8268426_tiao_clean_history() {
    let sels = vec![SyllableOption::new("tiao", 4)];
    let mut machine = T9StateMachine::new();
    machine.restore_from(
        T9State::Selection,
        sels.last().cloned(),
        Some("8426".to_string()),
        "",
        sels.clone(),
    );
    let mut context = RightCommitContext {
        input_buffer: T9Buffer::with_state("8268426", sels, 7, 7, false, -1),
        state_machine: machine,
        ..RightCommitContext::default()
    };
    let mut handler = T9RightCommitHandler::new();
    assert!(handler.handle_right_commit(&mut context, Some("tiao"), 1, -1));
    assert!(context.input_buffer.is_empty());
    assert!(context.state_machine.is_idle());
}

#[test]
fn letter_buffer_partial_commit_8268426_tiao_duplicated_history() {
    let sels = vec![SyllableOption::new("tiao", 4)];
    let mut machine = T9StateMachine::new();
    machine.restore_from(
        T9State::Selection,
        sels.last().cloned(),
        Some("8426".to_string()),
        "",
        vec![sels[0].clone(), sels[0].clone()],
    );
    let mut context = RightCommitContext {
        input_buffer: T9Buffer::with_state("8268426", sels, 7, 7, false, -1),
        state_machine: machine,
        ..RightCommitContext::default()
    };
    let mut handler = T9RightCommitHandler::new();
    assert!(!handler.handle_right_commit(&mut context, Some("tiao"), 1, -1));
}

#[test]
fn letter_buffer_extra_syllable_partial_commit_54482() {
    let sels = vec![SyllableOption::new("j", 1), SyllableOption::new("g", 1)];
    let mut machine = T9StateMachine::new();
    machine.restore_from(
        T9State::Selection,
        sels.last().cloned(),
        Some("4".to_string()),
        "j",
        sels.clone(),
    );
    let mut context = RightCommitContext {
        input_buffer: T9Buffer::with_state("54482", sels, 2, 5, false, -1),
        state_machine: machine,
        ..RightCommitContext::default()
    };
    let mut handler = T9RightCommitHandler::new();
    assert!(!handler.handle_right_commit(&mut context, Some("jie gou guan"), 3, -1));
    assert!(!context.input_buffer.is_empty());
    assert_eq!(context.input_buffer.unassigned(), "82");
    assert!(context.state_machine.is_input());
}

fn letter_buffer_543_case(candidate: &str) -> (bool, String) {
    let sels = vec![SyllableOption::new("k", 1), SyllableOption::new("he", 2)];
    let mut machine = T9StateMachine::new();
    machine.restore_from(
        T9State::Selection,
        sels.last().cloned(),
        Some("43".to_string()),
        "k",
        sels.clone(),
    );
    let mut context = RightCommitContext {
        input_buffer: T9Buffer::with_state("543", sels, 3, 3, false, -1),
        state_machine: machine,
        ..RightCommitContext::default()
    };
    let mut handler = T9RightCommitHandler::new();
    let result = handler.handle_right_commit(&mut context, Some(candidate), 2, -1);
    (result, context.input_buffer.unassigned().to_string())
}

#[test]
fn letter_buffer_kai_hu_543_diverging_last_syllable_partial() {
    let (result, unassigned) = letter_buffer_543_case("kai hu");
    assert!(!result);
    assert_eq!(unassigned, "3");
}

#[test]
fn letter_buffer_kao_he_543_exact_last_syllable_full() {
    let (result, unassigned) = letter_buffer_543_case("kao he");
    assert!(result);
    assert_eq!(unassigned, "");
}

fn apostrophe_543_case(candidate: &str) -> (bool, String) {
    let sels = vec![SyllableOption::new("k", 1)];
    let mut machine = T9StateMachine::new();
    machine.restore_from(
        T9State::Input,
        sels.last().cloned(),
        Some("5".to_string()),
        "",
        sels.clone(),
    );
    let mut context = RightCommitContext {
        input_buffer: T9Buffer::with_state("543", sels, 1, 3, false, -1),
        state_machine: machine,
        ..RightCommitContext::default()
    };
    let mut handler = T9RightCommitHandler::new();
    let result = handler.handle_right_commit(&mut context, Some(candidate), 2, -1);
    (result, context.input_buffer.unassigned().to_string())
}

#[test]
fn apostrophe_ke_hen_543_extended_over_unassigned_partial() {
    let (result, unassigned) = apostrophe_543_case("ke hen");
    assert!(!result);
    assert_eq!(unassigned, "3");
}

#[test]
fn apostrophe_kai_hu_543_k_selected_partial() {
    let (result, unassigned) = apostrophe_543_case("kai hu");
    assert!(!result);
    assert_eq!(unassigned, "3");
}

#[test]
fn apostrophe_ke_he_543_exact_over_unassigned_full() {
    let (result, unassigned) = apostrophe_543_case("ke he");
    assert!(result);
    assert_eq!(unassigned, "");
}

#[test]
fn t11_9_all_abbrev_multi_syllable_full_commit() {
    let sels = vec![
        SyllableOption::new("j", 1),
        SyllableOption::new("g", 1),
        SyllableOption::new("e", 1),
        SyllableOption::new("g", 1),
    ];
    let mut machine = T9StateMachine::new();
    machine.enter_input();
    machine.restore_from(T9State::Input, None, None, "", sels.clone());
    let mut context = RightCommitContext {
        input_buffer: T9Buffer::with_state("54347", sels, 4, 5, false, -1),
        state_machine: machine,
        ..RightCommitContext::default()
    };
    let mut handler = T9RightCommitHandler::new();
    assert!(handler.handle_right_commit(&mut context, Some("jiu gen er gong si"), 5, -1));
    assert!(context.input_buffer.is_empty());
    assert!(context.state_machine.is_idle());
}

#[test]
fn t11_11_branch2_lock_left_column() {
    let sels = vec![
        SyllableOption::new("j", 1),
        SyllableOption::new("g", 1),
        SyllableOption::new("e", 1),
        SyllableOption::new("g", 1),
    ];
    let mut machine = T9StateMachine::new();
    machine.restore_from(T9State::Input, None, None, "", sels.clone());
    let mut context = RightCommitContext {
        input_buffer: T9Buffer::with_state("54347", sels, 4, 5, false, -1),
        state_machine: machine,
        ..RightCommitContext::default()
    };
    let mut handler = T9RightCommitHandler::new();
    assert!(!handler.handle_right_commit(&mut context, Some("jiu gen er"), 3, -1));
    assert_eq!(context.input_buffer.selections.len(), 1);
    assert_eq!(context.input_buffer.selections[0].pinyin, "g");
    assert_eq!(context.input_buffer.unassigned(), "7");
    assert!(context.left_column_locked);
    assert_eq!(context.separator_consumed_digits.as_deref(), Some("4"));
}

#[test]
fn apostrophe_multi_syllable_partial_commit_guo_hui() {
    let sels = vec![SyllableOption::new("g", 1)];
    let mut machine = T9StateMachine::new();
    machine.restore_from(
        T9State::Input,
        sels.last().cloned(),
        Some("4".to_string()),
        "",
        sels.clone(),
    );
    let mut context = RightCommitContext {
        input_buffer: T9Buffer::with_state("54482", sels, 2, 5, false, -1),
        state_machine: machine,
        ..RightCommitContext::default()
    };
    let mut handler = T9RightCommitHandler::new();
    assert!(!handler.handle_right_commit(&mut context, Some("guo hui"), 2, -1));
    assert_eq!(context.input_buffer.unassigned(), "82");
}

#[test]
fn t11_separator_partial_commit_543_kan_guo() {
    let sels = vec![SyllableOption::new("k", 1)];
    let mut machine = T9StateMachine::new();
    machine.restore_from(
        T9State::Input,
        sels.last().cloned(),
        Some("5".to_string()),
        "",
        sels.clone(),
    );
    let mut context = RightCommitContext {
        input_buffer: T9Buffer::with_state("43", sels, 0, 2, true, 1),
        state_machine: machine,
        ..RightCommitContext::default()
    };
    let mut handler = T9RightCommitHandler::new();
    assert!(!handler.handle_right_commit(&mut context, Some("kan guo"), 2, -1));
    assert_eq!(context.input_buffer.unassigned(), "3");
}

#[test]
fn digit_segment_partial_commit_4482_hai_hui() {
    let mut context = RightCommitContext {
        input_buffer: T9Buffer::new("4482"),
        state_machine: {
            let mut m = T9StateMachine::new();
            m.enter_input();
            m
        },
        ..RightCommitContext::default()
    };
    let mut handler = T9RightCommitHandler::new();
    assert!(!handler.handle_right_commit(&mut context, Some("hai hui"), 2, -1));
    assert_eq!(context.input_buffer.unassigned(), "82");
    assert_eq!(context.input_buffer.consumed_count, 2);
    assert!(context.state_machine.is_input());
}

#[test]
fn letter_buffer_ke_hen_543_extended_last_syllable_partial() {
    let sels = vec![SyllableOption::new("k", 1), SyllableOption::new("he", 2)];
    let mut machine = T9StateMachine::new();
    machine.restore_from(
        T9State::Selection,
        sels.last().cloned(),
        Some("43".to_string()),
        "k",
        sels.clone(),
    );
    let mut context = RightCommitContext {
        input_buffer: T9Buffer::with_state("543", sels, 3, 3, false, -1),
        state_machine: machine,
        ..RightCommitContext::default()
    };
    let mut handler = T9RightCommitHandler::new();
    assert!(!handler.handle_right_commit(&mut context, Some("ke hen"), 2, -1));
    assert!(context.input_buffer.selections.is_empty());
    assert_eq!(context.input_buffer.unassigned(), "3");
}

#[test]
fn letter_buffer_kang_heng_543_extended_last_syllable_partial() {
    let sels = vec![SyllableOption::new("k", 1), SyllableOption::new("he", 2)];
    let mut machine = T9StateMachine::new();
    machine.restore_from(
        T9State::Selection,
        sels.last().cloned(),
        Some("43".to_string()),
        "k",
        sels.clone(),
    );
    let mut context = RightCommitContext {
        input_buffer: T9Buffer::with_state("543", sels, 3, 3, false, -1),
        state_machine: machine,
        ..RightCommitContext::default()
    };
    let mut handler = T9RightCommitHandler::new();
    assert!(!handler.handle_right_commit(&mut context, Some("kang heng"), 2, -1));
    assert_eq!(context.input_buffer.unassigned(), "3");
}

#[test]
fn letter_buffer_initial_only_prefix_refund_54482() {
    let sels = vec![
        SyllableOption::new("j", 1),
        SyllableOption::new("g", 1),
        SyllableOption::new("gua", 3),
    ];
    let mut machine = T9StateMachine::new();
    machine.restore_from(
        T9State::Selection,
        sels.last().cloned(),
        Some("482".to_string()),
        "jg",
        sels.clone(),
    );
    let mut context = RightCommitContext {
        input_buffer: T9Buffer::with_state("54482", sels, 5, 5, false, -1),
        state_machine: machine,
        ..RightCommitContext::default()
    };
    let mut handler = T9RightCommitHandler::new();
    assert!(!handler.handle_right_commit(&mut context, Some("jun gong gu"), 3, -1));
    assert!(context.input_buffer.selections.is_empty());
    assert_eq!(context.input_buffer.consumed_count, 4);
    assert_eq!(context.input_buffer.unassigned(), "2");
    assert_eq!(context.input_buffer.digit_sequence, "54482");
    assert!(context.state_machine.is_input());
}
