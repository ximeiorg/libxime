//! 移植自 `librime-t9/test/t9_undo_model_test.cc` 的基础段模型用例。

use plugin_t9::buffer::{SyllableOption, T9Buffer};
use plugin_t9::undo_model::{SegmentPhase, T9UndoModel};

fn scenario13() -> T9UndoModel {
    let mut model = T9UndoModel::new();
    for digit in "54482".chars() {
        model.digit_pressed(digit);
    }
    model.left_choice(SyllableOption::new("li", 2));
    model.left_choice(SyllableOption::new("gu", 2));
    model.left_choice(SyllableOption::new("b", 1));
    model.right_commit(0);
    model.right_commit(1);
    model
}

#[test]
fn digit_pressed_appends_to_tail() {
    let mut model = T9UndoModel::new();
    model.digit_pressed('5');
    model.digit_pressed('4');
    assert_eq!(model.tail_digits(), "54");
    assert_eq!(model.total_digits_entered(), 2);
    assert!(model.has_selectable_digits());
    assert!(!model.has_selected_segment());
}

#[test]
fn left_choice_consumes_tail_as_segment_digits() {
    let mut model = T9UndoModel::new();
    for digit in "54482".chars() {
        model.digit_pressed(digit);
    }
    model.left_choice(SyllableOption::new("li", 2));
    assert_eq!(model.segments().len(), 1);
    assert_eq!(model.segments()[0].option.pinyin, "li");
    assert_eq!(model.segments()[0].digits, "54");
    assert_eq!(model.segments()[0].phase, SegmentPhase::Selected);
    assert_eq!(model.tail_digits(), "482");
}

#[test]
fn right_commit_sets_committed() {
    let model = scenario13();
    assert_eq!(model.segments().len(), 3);
    assert_eq!(model.segments()[0].phase, SegmentPhase::Committed);
    assert_eq!(model.segments()[1].phase, SegmentPhase::Committed);
    assert_eq!(model.segments()[2].phase, SegmentPhase::Selected);
    assert!(!model.has_selectable_digits());
    assert!(model.has_selected_segment());
}

#[test]
fn committed_segments_yield_idle_when_all_consumed() {
    let mut model = scenario13();
    assert!(model.has_selected_segment());
    model.right_commit(2);
    assert!(!model.has_selectable_digits());
    assert!(!model.has_selected_segment());
}

#[test]
fn to_buffer_derives_scenario13_states() {
    let model = scenario13();
    let buffer = model.to_buffer();
    assert_eq!(buffer.digit_sequence, "54482");
    assert_eq!(buffer.consumed_count, 5);
    assert_eq!(buffer.selections.len(), 1);
    assert_eq!(buffer.selections[0].pinyin, "b");
    assert!(buffer.unassigned().is_empty());
}

#[test]
fn clear_and_has_pending_commit() {
    let mut model = scenario13();
    assert!(model.has_pending_commit());
    model.clear();
    assert!(!model.has_pending_commit());
    assert!(model.segments().is_empty());
    assert!(model.tail_digits().is_empty());
}

#[test]
fn clear_commit_captures() {
    let mut model = T9UndoModel::new();
    model.push_commit_capture("里", vec![1]);
    assert_eq!(model.commit_captures().len(), 1);
    assert_eq!(model.pop_last_commit_capture().unwrap().0, "里");
    assert!(model.pop_last_commit_capture().is_none());
    model.push_commit_capture("故", vec![2]);
    model.clear();
    assert!(model.commit_captures().is_empty());
}

#[test]
fn scenario13_full_undo_sequence() {
    let mut model = scenario13();
    assert!(model.backspace());
    assert_eq!(model.segments()[1].phase, SegmentPhase::Selected);
    assert_eq!(model.segments()[0].phase, SegmentPhase::Committed);
    assert_eq!(model.segments()[2].phase, SegmentPhase::Selected);

    assert!(model.backspace());
    assert_eq!(model.segments()[2].phase, SegmentPhase::Unassigned);
    assert_eq!(model.segments()[2].digits, "2");

    assert!(model.backspace());
    assert_eq!(model.segments()[2].digits, "");

    assert!(model.backspace());
    assert_eq!(model.segments()[1].phase, SegmentPhase::Unassigned);
    assert_eq!(model.segments()[1].digits, "48");

    assert!(model.backspace());
    assert_eq!(model.segments()[1].digits, "4");
    assert!(model.backspace());
    assert_eq!(model.segments()[1].digits, "");

    assert!(model.backspace());
    assert_eq!(model.segments()[0].phase, SegmentPhase::Unassigned);
    assert!(!model.segments()[0].has_lc);
    assert!(!model.segments()[0].has_rc);

    assert!(model.backspace());
    assert_eq!(model.segments()[0].digits, "5");
    assert!(model.backspace());
    assert_eq!(model.segments()[0].digits, "");

    assert!(!model.backspace());
    assert!(model.is_empty());
    assert_eq!(model.consume_undone_commit_count(), 2);
}

#[test]
fn backspace_deletes_tail_digit_when_no_segments() {
    let mut model = T9UndoModel::new();
    for digit in "54482".chars() {
        model.digit_pressed(digit);
    }
    assert!(model.backspace());
    assert_eq!(model.tail_digits(), "5448");
    assert!(model.backspace());
    assert_eq!(model.tail_digits(), "544");
}

#[test]
fn backspace_undo_selected_segment_after_tail_deleted() {
    let mut model = T9UndoModel::new();
    for digit in "54482".chars() {
        model.digit_pressed(digit);
    }
    model.left_choice(SyllableOption::new("li", 2));
    model.left_choice(SyllableOption::new("gu", 2));
    assert!(model.backspace());
    assert_eq!(model.segments()[1].phase, SegmentPhase::Unassigned);
    assert_eq!(model.segments()[1].digits, "48");
    assert_eq!(model.tail_digits(), "2");
    assert!(model.backspace());
    assert_eq!(model.tail_digits(), "");
    assert!(model.backspace());
    assert_eq!(model.segments()[1].digits, "4");
    assert!(model.backspace());
    assert_eq!(model.segments()[1].digits, "");
}

fn left_choice_model(digits: &str, choices: &[(&str, i32)]) -> T9UndoModel {
    let mut model = T9UndoModel::new();
    for digit in digits.chars() {
        model.digit_pressed(digit);
    }
    for (pinyin, length) in choices {
        model.left_choice(SyllableOption::new(*pinyin, *length));
    }
    model
}

#[test]
fn scenario2_li_undo_first() {
    let mut model = left_choice_model("54482", &[("li", 2)]);
    assert!(model.backspace());
    assert_eq!(model.segments()[0].phase, SegmentPhase::Unassigned);
    assert_eq!(model.segments()[0].digits, "54");
    assert_eq!(model.tail_digits(), "482");
    for expected in ["48", "4", ""] {
        assert!(model.backspace());
        assert_eq!(model.tail_digits(), expected);
    }
    assert!(model.backspace());
    assert_eq!(model.segments()[0].digits, "5");
    assert!(model.backspace());
    assert_eq!(model.segments()[0].digits, "");
    assert!(!model.backspace());
    assert!(model.is_empty());
}

#[test]
fn scenario3_ji_gua() {
    let mut model = left_choice_model("54482", &[("ji", 2), ("gua", 3)]);
    assert!(model.backspace());
    assert_eq!(model.segments()[1].phase, SegmentPhase::Unassigned);
    assert_eq!(model.segments()[1].digits, "482");
    for expected in ["48", "4", ""] {
        assert!(model.backspace());
        assert_eq!(model.segments()[1].digits, expected);
    }
    assert!(model.backspace());
    assert_eq!(model.segments()[0].phase, SegmentPhase::Unassigned);
    assert!(model.backspace());
    assert_eq!(model.segments()[0].digits, "5");
    assert!(model.backspace());
    assert_eq!(model.segments()[0].digits, "");
    assert!(!model.backspace());
    assert!(model.is_empty());
}

#[test]
fn scenario4_ji_gu_tail2() {
    let mut model = left_choice_model("54482", &[("ji", 2), ("gu", 2)]);
    assert_eq!(model.tail_digits(), "2");
    assert!(model.backspace());
    assert_eq!(model.segments()[1].phase, SegmentPhase::Unassigned);
    assert!(model.backspace());
    assert_eq!(model.tail_digits(), "");
    assert!(model.backspace());
    assert_eq!(model.segments()[1].digits, "4");
    assert!(model.backspace());
    assert_eq!(model.segments()[1].digits, "");
    assert!(model.backspace());
    assert_eq!(model.segments()[0].phase, SegmentPhase::Unassigned);
    assert!(model.backspace());
    assert_eq!(model.segments()[0].digits, "5");
    assert!(model.backspace());
    assert_eq!(model.segments()[0].digits, "");
    assert!(!model.backspace());
    assert!(model.is_empty());
}

#[test]
fn scenario5_ji_gu_b() {
    let mut model = left_choice_model("54482", &[("ji", 2), ("gu", 2), ("b", 1)]);
    assert!(model.backspace());
    assert_eq!(model.segments()[2].phase, SegmentPhase::Unassigned);
    assert_eq!(model.segments()[2].digits, "2");
    assert!(model.backspace());
    assert_eq!(model.segments()[2].digits, "");
    assert!(model.backspace());
    assert_eq!(model.segments()[1].phase, SegmentPhase::Unassigned);
    assert!(model.backspace());
    assert_eq!(model.segments()[1].digits, "4");
    assert!(model.backspace());
    assert_eq!(model.segments()[1].digits, "");
    assert!(model.backspace());
    assert_eq!(model.segments()[0].phase, SegmentPhase::Unassigned);
    assert!(model.backspace());
    assert_eq!(model.segments()[0].digits, "5");
    assert!(model.backspace());
    assert_eq!(model.segments()[0].digits, "");
    assert!(!model.backspace());
    assert!(model.is_empty());
}

#[test]
fn scenario6_ji_g_tail82() {
    let mut model = left_choice_model("54482", &[("ji", 2), ("g", 1)]);
    assert_eq!(model.tail_digits(), "82");
    assert!(model.backspace());
    assert_eq!(model.segments()[1].phase, SegmentPhase::Unassigned);
    assert_eq!(model.segments()[1].digits, "4");
    assert!(model.backspace());
    assert_eq!(model.tail_digits(), "8");
    assert!(model.backspace());
    assert_eq!(model.tail_digits(), "");
    assert!(model.backspace());
    assert_eq!(model.segments()[1].digits, "");
    assert!(model.backspace());
    assert_eq!(model.segments()[0].phase, SegmentPhase::Unassigned);
    assert!(model.backspace());
    assert_eq!(model.segments()[0].digits, "5");
    assert!(model.backspace());
    assert_eq!(model.segments()[0].digits, "");
    assert!(!model.backspace());
    assert!(model.is_empty());
}

#[test]
fn scenario7_ji_g_t_tail2() {
    let mut model = left_choice_model("54482", &[("ji", 2), ("g", 1), ("t", 1)]);
    assert_eq!(model.tail_digits(), "2");
    assert!(model.backspace());
    assert_eq!(model.segments()[2].phase, SegmentPhase::Unassigned);
    assert!(model.backspace());
    assert_eq!(model.tail_digits(), "");
    assert!(model.backspace());
    assert_eq!(model.segments()[2].digits, "");
    assert!(model.backspace());
    assert_eq!(model.segments()[1].phase, SegmentPhase::Unassigned);
    assert!(model.backspace());
    assert_eq!(model.segments()[1].digits, "");
    assert!(model.backspace());
    assert_eq!(model.segments()[0].phase, SegmentPhase::Unassigned);
    assert!(model.backspace());
    assert_eq!(model.segments()[0].digits, "5");
    assert!(model.backspace());
    assert_eq!(model.segments()[0].digits, "");
    assert!(!model.backspace());
    assert!(model.is_empty());
}

#[test]
fn sync_right_commit_scenario13_li() {
    let mut model = left_choice_model("54482", &[("li", 2), ("gu", 2), ("b", 1)]);
    let prev = T9Buffer::with_state(
        "54482",
        vec![
            SyllableOption::new("li", 2),
            SyllableOption::new("gu", 2),
            SyllableOption::new("b", 1),
        ],
        5,
        5,
        false,
        -1,
    );
    let next = T9Buffer::with_state(
        "54482",
        vec![SyllableOption::new("gu", 2), SyllableOption::new("b", 1)],
        5,
        5,
        false,
        -1,
    );
    model.sync_right_commit(&prev, &next);
    assert_eq!(model.segments()[0].phase, SegmentPhase::Committed);
    assert_eq!(model.segments()[1].phase, SegmentPhase::Selected);
    assert_eq!(model.segments()[2].phase, SegmentPhase::Selected);
}

#[test]
fn sync_right_commit_scenario13_gu() {
    let mut model = left_choice_model("54482", &[("li", 2), ("gu", 2), ("b", 1)]);
    model.right_commit(0);
    let prev = T9Buffer::with_state(
        "54482",
        vec![SyllableOption::new("gu", 2), SyllableOption::new("b", 1)],
        5,
        5,
        false,
        -1,
    );
    let next = T9Buffer::with_state("54482", vec![SyllableOption::new("b", 1)], 5, 5, false, -1);
    model.sync_right_commit(&prev, &next);
    assert_eq!(model.segments()[0].phase, SegmentPhase::Committed);
    assert_eq!(model.segments()[1].phase, SegmentPhase::Committed);
    assert_eq!(model.segments()[2].phase, SegmentPhase::Selected);
}

#[test]
fn sync_right_commit_multi_word_jia_ge() {
    let mut model = left_choice_model("54482", &[("j", 1), ("g", 1)]);
    let prev = T9Buffer::with_state(
        "54482",
        vec![SyllableOption::new("j", 1), SyllableOption::new("g", 1)],
        2,
        5,
        false,
        -1,
    );
    let next = T9Buffer::with_state("54482", vec![], 2, 5, false, -1);
    model.sync_right_commit(&prev, &next);
    assert_eq!(model.segments()[0].phase, SegmentPhase::Committed);
    assert_eq!(model.segments()[1].phase, SegmentPhase::Committed);
    assert_eq!(model.tail_digits(), "482");
}

#[test]
fn sync_right_commit_tail_consume_gu() {
    let mut model = left_choice_model("54482", &[("j", 1), ("g", 1)]);
    model.right_commit_multi(&[0, 1]);
    let prev = T9Buffer::with_state("54482", vec![], 2, 5, false, -1);
    let next = T9Buffer::with_state("54482", vec![], 4, 5, false, -1);
    model.sync_right_commit(&prev, &next);
    assert_eq!(model.tail_digits(), "2");
    assert!(model.has_pending_commit());
}

#[test]
fn scenario8_ji_g_t_a() {
    let mut model = left_choice_model("54482", &[("ji", 2), ("g", 1), ("t", 1), ("a", 1)]);
    assert!(model.backspace());
    assert_eq!(model.segments()[3].phase, SegmentPhase::Unassigned);
    assert!(model.backspace());
    assert_eq!(model.segments()[3].digits, "");
    assert!(model.backspace());
    assert_eq!(model.segments()[2].phase, SegmentPhase::Unassigned);
    assert!(model.backspace());
    assert_eq!(model.segments()[2].digits, "");
    assert!(model.backspace());
    assert_eq!(model.segments()[1].phase, SegmentPhase::Unassigned);
    assert!(model.backspace());
    assert_eq!(model.segments()[1].digits, "");
    assert!(model.backspace());
    assert_eq!(model.segments()[0].phase, SegmentPhase::Unassigned);
    assert!(model.backspace());
    assert_eq!(model.segments()[0].digits, "5");
    assert!(model.backspace());
    assert_eq!(model.segments()[0].digits, "");
    assert!(!model.backspace());
    assert!(model.is_empty());
}

#[test]
fn scenario9_ji_g_ta() {
    let mut model = left_choice_model("54482", &[("ji", 2), ("g", 1), ("ta", 2)]);
    assert!(model.backspace());
    assert_eq!(model.segments()[2].phase, SegmentPhase::Unassigned);
    assert_eq!(model.segments()[2].digits, "82");
    assert!(model.backspace());
    assert_eq!(model.segments()[2].digits, "8");
    assert!(model.backspace());
    assert_eq!(model.segments()[2].digits, "");
    assert!(model.backspace());
    assert_eq!(model.segments()[1].phase, SegmentPhase::Unassigned);
    assert!(model.backspace());
    assert_eq!(model.segments()[1].digits, "");
    assert!(model.backspace());
    assert_eq!(model.segments()[0].phase, SegmentPhase::Unassigned);
    assert!(model.backspace());
    assert_eq!(model.segments()[0].digits, "5");
    assert!(model.backspace());
    assert_eq!(model.segments()[0].digits, "");
    assert!(!model.backspace());
    assert!(model.is_empty());
}

#[test]
fn deleted_segment_digits_not_restored() {
    let mut model = scenario13();
    assert!(model.backspace());
    assert_eq!(model.segments()[1].phase, SegmentPhase::Selected);
    assert!(model.backspace());
    assert_eq!(model.segments()[2].phase, SegmentPhase::Unassigned);
    assert!(model.backspace());
    assert_eq!(model.segments()[2].digits, "");
    assert!(model.backspace());
    assert_eq!(model.segments()[1].phase, SegmentPhase::Unassigned);
    assert!(model.backspace());
    assert_eq!(model.segments()[1].digits, "4");
    assert!(model.backspace());
    assert_eq!(model.segments()[1].digits, "");
    assert!(model.backspace());
    assert_eq!(model.segments()[0].phase, SegmentPhase::Unassigned);
    assert_eq!(model.segments()[1].digits, "");
}

#[test]
fn variant2_jiu_gu_full_undo_sequence() {
    let mut model = left_choice_model("54482", &[("j", 1), ("g", 1)]);
    model.right_commit(0);
    model.right_commit(1);

    assert!(model.backspace());
    assert_eq!(model.segments()[0].phase, SegmentPhase::Committed);
    assert_eq!(model.segments()[1].phase, SegmentPhase::Selected);
    assert_eq!(model.tail_digits(), "482");

    assert!(model.backspace());
    assert_eq!(model.tail_digits(), "48");
    assert_eq!(model.segments()[0].phase, SegmentPhase::Committed);

    assert!(model.backspace());
    assert_eq!(model.tail_digits(), "4");
    assert!(model.backspace());
    assert_eq!(model.tail_digits(), "");

    assert!(model.backspace());
    assert_eq!(model.segments()[1].phase, SegmentPhase::Unassigned);
    assert_eq!(model.segments()[1].digits, "4");
    assert_eq!(model.segments()[0].phase, SegmentPhase::Committed);

    assert!(model.backspace());
    assert_eq!(model.segments()[1].digits, "");

    assert!(model.backspace());
    assert_eq!(model.segments()[0].phase, SegmentPhase::Selected);
    assert_eq!(model.segments()[0].digits, "5");

    assert!(model.backspace());
    assert_eq!(model.segments()[0].phase, SegmentPhase::Unassigned);
    assert_eq!(model.segments()[0].digits, "5");

    assert!(model.backspace());
    assert_eq!(model.segments()[0].digits, "");
    assert!(!model.backspace());
    assert!(model.is_empty());
    assert_eq!(model.consume_undone_commit_count(), 2);
}

#[test]
fn variant2_jia_ge_gu_full_undo_sequence() {
    let mut model = left_choice_model("54482", &[("j", 1), ("g", 1)]);
    model.right_commit_multi(&[0, 1]);
    model.consume_tail(2, false);

    assert!(model.backspace());
    assert_eq!(model.tail_digits(), "482");
    assert!(model.backspace());
    assert_eq!(model.tail_digits(), "48");
    assert_eq!(model.segments()[0].phase, SegmentPhase::Committed);
    assert_eq!(model.segments()[1].phase, SegmentPhase::Committed);

    assert!(model.backspace());
    assert_eq!(model.tail_digits(), "4");
    assert!(model.backspace());
    assert_eq!(model.tail_digits(), "");

    assert!(model.backspace());
    assert_eq!(model.segments()[0].phase, SegmentPhase::Selected);
    assert_eq!(model.segments()[1].phase, SegmentPhase::Selected);

    assert!(model.backspace());
    assert_eq!(model.segments()[1].phase, SegmentPhase::Unassigned);
    assert_eq!(model.segments()[1].digits, "4");
    assert_eq!(model.segments()[0].phase, SegmentPhase::Selected);

    assert!(model.backspace());
    assert_eq!(model.segments()[1].digits, "");
    assert_eq!(model.segments()[0].phase, SegmentPhase::Selected);

    assert!(model.backspace());
    assert_eq!(model.segments()[0].phase, SegmentPhase::Unassigned);
    assert_eq!(model.segments()[0].digits, "5");

    assert!(model.backspace());
    assert_eq!(model.segments()[0].digits, "");
    assert!(!model.backspace());
    assert!(model.is_empty());
    assert_eq!(model.consume_undone_commit_count(), 2);
}

#[test]
fn stale_empty_segments_to_buffer_skips() {
    let mut model = left_choice_model("54482", &[("li", 2), ("gua", 3)]);
    while model.backspace() {}
    assert!(model.is_empty());
    for digit in "54482".chars() {
        model.digit_pressed(digit);
    }
    model.left_choice(SyllableOption::new("li", 2));
    model.left_choice(SyllableOption::new("gua", 3));
    let buffer = model.to_buffer();
    assert_eq!(buffer.digit_sequence, "54482");
    assert_eq!(buffer.consumed_count, 5);
    assert_eq!(buffer.selections.len(), 2);
    assert_eq!(buffer.selections[0].pinyin, "li");
    assert_eq!(buffer.selections[1].pinyin, "gua");
    assert!(buffer.unassigned().is_empty());
    let mut steps = 0;
    while model.backspace() {
        steps += 1;
    }
    assert_eq!(steps, 7);
    assert!(model.is_empty());
}

#[test]
fn delete_phase_reset_second_input_undo_first() {
    let mut model = left_choice_model("54482", &[("li", 2)]);
    while model.backspace() {}
    assert!(model.is_empty());
    for digit in "54482".chars() {
        model.digit_pressed(digit);
    }
    model.left_choice(SyllableOption::new("ji", 2));
    let ji = model.segments().len() - 1;
    assert!(model.backspace());
    assert_eq!(model.segments()[ji].phase, SegmentPhase::Unassigned);
    assert_eq!(model.segments()[ji].digits, "54");
    let mut steps = 1;
    while model.backspace() {
        steps += 1;
    }
    assert_eq!(steps, 6);
    assert!(model.is_empty());
}

#[test]
fn sync_right_commit_matches_direct_undo_trace() {
    let mut direct = left_choice_model("54482", &[("li", 2), ("gu", 2), ("b", 1)]);
    direct.right_commit(0);
    direct.right_commit(1);

    let mut synced = left_choice_model("54482", &[("li", 2), ("gu", 2), ("b", 1)]);
    synced.sync_right_commit(
        &T9Buffer::with_state(
            "54482",
            vec![
                SyllableOption::new("li", 2),
                SyllableOption::new("gu", 2),
                SyllableOption::new("b", 1),
            ],
            5,
            5,
            false,
            -1,
        ),
        &T9Buffer::with_state(
            "54482",
            vec![SyllableOption::new("gu", 2), SyllableOption::new("b", 1)],
            5,
            5,
            false,
            -1,
        ),
    );
    synced.sync_right_commit(
        &T9Buffer::with_state(
            "54482",
            vec![SyllableOption::new("gu", 2), SyllableOption::new("b", 1)],
            5,
            5,
            false,
            -1,
        ),
        &T9Buffer::with_state("54482", vec![SyllableOption::new("b", 1)], 5, 5, false, -1),
    );

    for _ in 0..12 {
        let d_ok = direct.backspace();
        let s_ok = synced.backspace();
        assert_eq!(d_ok, s_ok);
        if !d_ok {
            break;
        }
        let db = direct.to_buffer();
        let sb = synced.to_buffer();
        assert_eq!(db.digit_sequence, sb.digit_sequence);
        assert_eq!(db.consumed_count, sb.consumed_count);
        assert_eq!(db.unassigned(), sb.unassigned());
        assert_eq!(db.selections.len(), sb.selections.len());
        for (a, b) in db.selections.iter().zip(&sb.selections) {
            assert_eq!(a.pinyin, b.pinyin);
        }
    }
    assert_eq!(
        direct.consume_undone_commit_count(),
        synced.consume_undone_commit_count()
    );
}

#[test]
fn sync_right_commit_jgg_two_singles_no_leak() {
    let mut model = left_choice_model("54482", &[("j", 1), ("g", 1), ("g", 1)]);
    model.sync_right_commit(
        &T9Buffer::with_state(
            "54482",
            vec![
                SyllableOption::new("j", 1),
                SyllableOption::new("g", 1),
                SyllableOption::new("g", 1),
            ],
            3,
            5,
            false,
            -1,
        ),
        &T9Buffer::with_state(
            "54482",
            vec![SyllableOption::new("g", 1), SyllableOption::new("g", 1)],
            3,
            5,
            false,
            -1,
        ),
    );
    assert_eq!(model.segments()[0].phase, SegmentPhase::Committed);
    model.sync_right_commit(
        &T9Buffer::with_state(
            "54482",
            vec![SyllableOption::new("g", 1), SyllableOption::new("g", 1)],
            3,
            5,
            false,
            -1,
        ),
        &T9Buffer::with_state("54482", vec![SyllableOption::new("g", 1)], 3, 5, false, -1),
    );
    assert_eq!(model.segments()[1].phase, SegmentPhase::Committed);
    assert_eq!(model.segments()[2].phase, SegmentPhase::Selected);
    assert_eq!(model.tail_digits(), "82");
}

#[test]
fn sync_right_commit_jgg_jia_ge_gong_no_leak() {
    let mut model = left_choice_model("54482", &[("j", 1), ("g", 1), ("g", 1)]);
    model.sync_right_commit(
        &T9Buffer::with_state(
            "54482",
            vec![
                SyllableOption::new("j", 1),
                SyllableOption::new("g", 1),
                SyllableOption::new("g", 1),
            ],
            3,
            5,
            false,
            -1,
        ),
        &T9Buffer::with_state("54482", vec![SyllableOption::new("g", 1)], 3, 5, false, -1),
    );
    assert_eq!(model.segments()[0].phase, SegmentPhase::Committed);
    assert_eq!(model.segments()[1].phase, SegmentPhase::Committed);
    assert_eq!(model.segments()[2].phase, SegmentPhase::Selected);
    model.sync_right_commit(
        &T9Buffer::with_state("54482", vec![SyllableOption::new("g", 1)], 3, 5, false, -1),
        &T9Buffer::with_state("82", vec![], 0, 3, false, -1),
    );
    assert_eq!(model.segments()[2].phase, SegmentPhase::Committed);
    assert_eq!(model.tail_digits(), "82");
}

#[test]
fn scenario16_j_jie_hun_hou() {
    let mut model = left_choice_model("54482", &[("j", 1)]);
    model.right_commit(0);
    model.consume_tail(2, true);
    assert_eq!(model.tail_digits(), "82");
    assert!(model.backspace());
    assert_eq!(model.segments()[0].phase, SegmentPhase::Selected);
    assert_eq!(model.tail_digits(), "4482");
    for expected in ["448", "44", "4", ""] {
        assert!(model.backspace());
        assert_eq!(model.tail_digits(), expected);
    }
    assert!(model.backspace());
    assert_eq!(model.segments()[0].phase, SegmentPhase::Unassigned);
    assert_eq!(model.segments()[0].digits, "5");
    assert!(model.backspace());
    assert_eq!(model.segments()[0].digits, "");
    assert!(!model.backspace());
    assert!(model.is_empty());
}

#[test]
fn scenario17_j_jia_ge() {
    let mut model = left_choice_model("54482", &[("j", 1)]);
    model.right_commit(0);
    model.consume_tail(1, true);
    assert_eq!(model.tail_digits(), "482");
    assert!(model.backspace());
    assert_eq!(model.segments()[0].phase, SegmentPhase::Selected);
    assert_eq!(model.tail_digits(), "4482");
    for expected in ["448", "44", "4", ""] {
        assert!(model.backspace());
        assert_eq!(model.tail_digits(), expected);
    }
    assert!(model.backspace());
    assert_eq!(model.segments()[0].phase, SegmentPhase::Unassigned);
    assert_eq!(model.segments()[0].digits, "5");
    assert!(model.backspace());
    assert_eq!(model.segments()[0].digits, "");
    assert!(!model.backspace());
    assert!(model.is_empty());
}

#[test]
fn scenario18_j_jia_ge_gu() {
    let mut model = left_choice_model("54482", &[("j", 1)]);
    model.right_commit(0);
    model.consume_tail(1, true);
    model.consume_tail(2, false);
    assert_eq!(model.tail_digits(), "2");
    assert!(model.backspace());
    assert_eq!(model.tail_digits(), "482");
    for expected in ["48", "4", ""] {
        assert!(model.backspace());
        assert_eq!(model.tail_digits(), expected);
    }
    assert!(model.backspace());
    assert_eq!(model.segments()[0].phase, SegmentPhase::Selected);
    assert_eq!(model.tail_digits(), "4");
    assert!(model.backspace());
    assert_eq!(model.tail_digits(), "");
    assert!(model.backspace());
    assert_eq!(model.segments()[0].phase, SegmentPhase::Unassigned);
    assert_eq!(model.segments()[0].digits, "5");
    assert!(model.backspace());
    assert_eq!(model.segments()[0].digits, "");
    assert!(!model.backspace());
    assert!(model.is_empty());
}

#[test]
fn scenario29_jg_jiu_undo_rc_first() {
    let mut model = left_choice_model("54482", &[("j", 1), ("g", 1)]);
    model.right_commit(0);
    assert_eq!(model.tail_digits(), "482");
    assert!(model.backspace());
    assert_eq!(model.segments()[0].phase, SegmentPhase::Selected);
    assert_eq!(model.segments()[1].phase, SegmentPhase::Selected);
    assert_eq!(model.tail_digits(), "482");
    for expected in ["48", "4", ""] {
        assert!(model.backspace());
        assert_eq!(model.tail_digits(), expected);
    }
    assert!(model.backspace());
    assert_eq!(model.segments()[1].phase, SegmentPhase::Unassigned);
    assert_eq!(model.segments()[1].digits, "4");
    assert!(model.backspace());
    assert_eq!(model.segments()[1].digits, "");
    assert!(model.backspace());
    assert_eq!(model.segments()[0].phase, SegmentPhase::Unassigned);
    assert_eq!(model.segments()[0].digits, "5");
    assert!(model.backspace());
    assert_eq!(model.segments()[0].digits, "");
    assert!(!model.backspace());
    assert!(model.is_empty());
}

#[test]
fn scenario30_jgg_jiu_gan_gan() {
    let mut model = left_choice_model("54482", &[("j", 1), ("g", 1), ("g", 1)]);
    model.right_commit(0);
    model.right_commit(1);
    model.right_commit(2);
    assert_eq!(model.tail_digits(), "82");

    assert!(model.backspace());
    assert_eq!(model.segments()[2].phase, SegmentPhase::Selected);
    assert_eq!(model.segments()[0].phase, SegmentPhase::Committed);
    assert_eq!(model.segments()[1].phase, SegmentPhase::Committed);
    assert!(model.backspace());
    assert_eq!(model.tail_digits(), "8");
    assert!(model.backspace());
    assert_eq!(model.tail_digits(), "");

    assert!(model.backspace());
    assert_eq!(model.segments()[2].phase, SegmentPhase::Unassigned);
    assert_eq!(model.segments()[2].digits, "4");
    assert!(model.backspace());
    assert_eq!(model.segments()[2].digits, "");

    assert!(model.backspace());
    assert_eq!(model.segments()[1].phase, SegmentPhase::Selected);
    assert!(model.backspace());
    assert_eq!(model.segments()[1].phase, SegmentPhase::Unassigned);
    assert!(model.backspace());
    assert_eq!(model.segments()[1].digits, "");

    assert!(model.backspace());
    assert_eq!(model.segments()[0].phase, SegmentPhase::Selected);
    assert_eq!(model.segments()[0].digits, "5");
    assert!(model.backspace());
    assert_eq!(model.segments()[0].phase, SegmentPhase::Unassigned);
    assert!(model.backspace());
    assert_eq!(model.segments()[0].digits, "");
    assert!(!model.backspace());
    assert!(model.is_empty());
    assert_eq!(model.consume_undone_commit_count(), 3);
}

#[test]
fn scenario31_jggt_jia_ge_gong_tong() {
    let mut model = left_choice_model("54482", &[("j", 1), ("g", 1), ("g", 1), ("t", 1)]);
    model.right_commit_multi(&[0, 1]);
    model.right_commit_multi(&[2, 3]);
    assert_eq!(model.tail_digits(), "2");

    assert!(model.backspace());
    assert_eq!(model.segments()[2].phase, SegmentPhase::Selected);
    assert_eq!(model.segments()[3].phase, SegmentPhase::Selected);
    assert_eq!(model.segments()[0].phase, SegmentPhase::Committed);
    assert_eq!(model.segments()[1].phase, SegmentPhase::Committed);

    assert!(model.backspace());
    assert_eq!(model.tail_digits(), "");

    assert!(model.backspace());
    assert_eq!(model.segments()[3].phase, SegmentPhase::Unassigned);
    assert_eq!(model.segments()[3].digits, "8");
    assert!(model.backspace());
    assert_eq!(model.segments()[3].digits, "");

    assert!(model.backspace());
    assert_eq!(model.segments()[2].phase, SegmentPhase::Unassigned);
    assert_eq!(model.segments()[2].digits, "4");
    assert!(model.backspace());
    assert_eq!(model.segments()[2].digits, "");

    assert!(model.backspace());
    assert_eq!(model.segments()[0].phase, SegmentPhase::Selected);
    assert_eq!(model.segments()[1].phase, SegmentPhase::Selected);

    assert!(model.backspace());
    assert_eq!(model.segments()[1].phase, SegmentPhase::Unassigned);
    assert!(model.backspace());
    assert_eq!(model.segments()[1].digits, "");

    assert!(model.backspace());
    assert_eq!(model.segments()[0].phase, SegmentPhase::Unassigned);
    assert_eq!(model.segments()[0].digits, "5");
    assert!(model.backspace());
    assert_eq!(model.segments()[0].digits, "");
    assert!(!model.backspace());
    assert!(model.is_empty());
    assert_eq!(model.consume_undone_commit_count(), 2);
}

#[test]
fn scenario31_jggt_jie_guo_gong() {
    let mut model = left_choice_model("54482", &[("j", 1), ("g", 1), ("g", 1), ("t", 1)]);
    model.right_commit_multi(&[0, 1]);
    model.right_commit(2);
    assert_eq!(model.segments()[3].phase, SegmentPhase::Selected);
    assert_eq!(model.tail_digits(), "2");
    assert!(model.backspace());
    assert_eq!(model.segments()[2].phase, SegmentPhase::Selected);
    assert!(model.backspace());
    assert_eq!(model.tail_digits(), "");
    assert!(model.backspace());
    assert_eq!(model.segments()[3].phase, SegmentPhase::Unassigned);
    assert_eq!(model.segments()[3].digits, "8");
    assert!(model.backspace());
    assert_eq!(model.segments()[3].digits, "");
    assert!(model.backspace());
    assert_eq!(model.segments()[2].phase, SegmentPhase::Unassigned);
    assert!(model.backspace());
    assert_eq!(model.segments()[2].digits, "");
    assert!(model.backspace());
    assert_eq!(model.segments()[0].phase, SegmentPhase::Selected);
    assert_eq!(model.segments()[1].phase, SegmentPhase::Selected);
    assert!(model.backspace());
    assert_eq!(model.segments()[1].phase, SegmentPhase::Unassigned);
    assert!(model.backspace());
    assert_eq!(model.segments()[1].digits, "");
    assert!(model.backspace());
    assert_eq!(model.segments()[0].phase, SegmentPhase::Unassigned);
    assert!(model.backspace());
    assert_eq!(model.segments()[0].digits, "");
    assert!(!model.backspace());
    assert!(model.is_empty());
}

#[test]
fn scenario31_jggt_ji_ge_guan_ting() {
    let mut model = left_choice_model("54482", &[("j", 1), ("g", 1), ("g", 1), ("t", 1)]);
    model.right_commit_multi(&[0, 1]);
    model.right_commit(2);
    model.right_commit(3);
    assert_eq!(model.tail_digits(), "2");
    assert!(model.backspace());
    assert_eq!(model.segments()[3].phase, SegmentPhase::Selected);
    assert!(model.backspace());
    assert_eq!(model.tail_digits(), "");
    assert!(model.backspace());
    assert_eq!(model.segments()[3].phase, SegmentPhase::Unassigned);
    assert!(model.backspace());
    assert_eq!(model.segments()[3].digits, "");
    assert!(model.backspace());
    assert_eq!(model.segments()[2].phase, SegmentPhase::Selected);
    assert!(model.backspace());
    assert_eq!(model.segments()[2].phase, SegmentPhase::Unassigned);
    assert!(model.backspace());
    assert_eq!(model.segments()[2].digits, "");
    assert!(model.backspace());
    assert_eq!(model.segments()[0].phase, SegmentPhase::Selected);
    assert_eq!(model.segments()[1].phase, SegmentPhase::Selected);
    assert!(model.backspace());
    assert_eq!(model.segments()[1].phase, SegmentPhase::Unassigned);
    assert!(model.backspace());
    assert_eq!(model.segments()[1].digits, "");
    assert!(model.backspace());
    assert_eq!(model.segments()[0].phase, SegmentPhase::Unassigned);
    assert!(model.backspace());
    assert_eq!(model.segments()[0].digits, "");
    assert!(!model.backspace());
    assert!(model.is_empty());
}

#[test]
fn sync_right_commit_jggtb_jiu_gong_ge_no_dup() {
    let mut model = left_choice_model("54482", &[("j", 1), ("g", 1), ("g", 1), ("t", 1), ("b", 1)]);
    model.sync_right_commit(
        &T9Buffer::with_state(
            "54482",
            vec![
                SyllableOption::new("j", 1),
                SyllableOption::new("g", 1),
                SyllableOption::new("g", 1),
                SyllableOption::new("t", 1),
                SyllableOption::new("b", 1),
            ],
            5,
            5,
            false,
            -1,
        ),
        &T9Buffer::with_state(
            "54482",
            vec![SyllableOption::new("t", 1), SyllableOption::new("b", 1)],
            5,
            5,
            false,
            -1,
        ),
    );
    assert_eq!(model.segments()[0].phase, SegmentPhase::Committed);
    assert_eq!(model.segments()[1].phase, SegmentPhase::Committed);
    assert_eq!(model.segments()[2].phase, SegmentPhase::Committed);
    assert_eq!(model.segments()[3].phase, SegmentPhase::Selected);
    assert_eq!(model.segments()[4].phase, SegmentPhase::Selected);
}

#[test]
fn scenario32_jggtb_jiu_gong_ge_tang() {
    let mut model = left_choice_model("54482", &[("j", 1), ("g", 1), ("g", 1), ("t", 1), ("b", 1)]);
    model.right_commit_multi(&[0, 1, 2]);
    model.right_commit(3);
    assert_eq!(model.segments()[4].phase, SegmentPhase::Selected);
    assert!(model.tail_digits().is_empty());

    assert!(model.backspace());
    assert_eq!(model.segments()[3].phase, SegmentPhase::Selected);
    assert!(model.backspace());
    assert_eq!(model.segments()[4].phase, SegmentPhase::Unassigned);
    assert_eq!(model.segments()[4].digits, "2");
    assert!(model.backspace());
    assert_eq!(model.segments()[4].digits, "");
    assert!(model.backspace());
    assert_eq!(model.segments()[3].phase, SegmentPhase::Unassigned);
    assert!(model.backspace());
    assert_eq!(model.segments()[3].digits, "");
    assert!(model.backspace());
    assert_eq!(model.segments()[0].phase, SegmentPhase::Selected);
    assert_eq!(model.segments()[1].phase, SegmentPhase::Selected);
    assert_eq!(model.segments()[2].phase, SegmentPhase::Selected);
    assert!(model.backspace());
    assert_eq!(model.segments()[2].phase, SegmentPhase::Unassigned);
    assert!(model.backspace());
    assert_eq!(model.segments()[2].digits, "");
    assert!(model.backspace());
    assert_eq!(model.segments()[1].phase, SegmentPhase::Unassigned);
    assert!(model.backspace());
    assert_eq!(model.segments()[1].digits, "");
    assert!(model.backspace());
    assert_eq!(model.segments()[0].phase, SegmentPhase::Unassigned);
    assert!(model.backspace());
    assert_eq!(model.segments()[0].digits, "");
    assert!(!model.backspace());
    assert!(model.is_empty());
    assert_eq!(model.consume_undone_commit_count(), 2);
}

#[test]
fn scenario543_kh_tail3_delete_first() {
    let mut model = T9UndoModel::new();
    model.digit_pressed('5');
    model.left_choice(SyllableOption::new("k", 1));
    model.digit_pressed('4');
    model.left_choice(SyllableOption::new("h", 1));
    model.digit_pressed('3');
    assert!(model.backspace());
    assert_eq!(model.tail_digits(), "");
    assert_eq!(model.segments()[1].phase, SegmentPhase::Selected);
    assert!(model.backspace());
    assert_eq!(model.segments()[1].phase, SegmentPhase::Unassigned);
    assert_eq!(model.segments()[1].digits, "4");
    assert!(model.backspace());
    assert_eq!(model.segments()[1].digits, "");
    assert!(model.backspace());
    assert_eq!(model.segments()[0].phase, SegmentPhase::Unassigned);
    assert_eq!(model.segments()[0].digits, "5");
    assert!(model.backspace());
    assert_eq!(model.segments()[0].digits, "");
    assert!(!model.backspace());
    assert!(model.is_empty());
}

#[test]
fn scenario5143_k_sep_tail43_delete_first() {
    let mut model = T9UndoModel::new();
    model.digit_pressed('5');
    model.separator_pressed(1);
    model.digit_pressed('4');
    model.digit_pressed('3');
    model.left_choice(SyllableOption::new("k", 1));
    assert!(model.backspace());
    assert_eq!(model.tail_digits(), "4");
    assert_eq!(model.segments()[0].phase, SegmentPhase::Selected);
    assert!(model.backspace());
    assert_eq!(model.tail_digits(), "");
    assert!(model.backspace());
    assert_eq!(model.segments()[0].phase, SegmentPhase::Unassigned);
    assert_eq!(model.segments()[0].digits, "5");
    assert!(model.backspace());
    assert!(model.separator_positions().is_empty());
    assert!(model.backspace());
    assert_eq!(model.segments()[0].digits, "");
    assert!(!model.backspace());
    assert!(model.is_empty());
}

#[test]
fn scenario_ji_gu_two_tail_consume() {
    let mut model = T9UndoModel::new();
    for digit in "54482".chars() {
        model.digit_pressed(digit);
    }
    model.consume_tail(2, false);
    model.consume_tail(2, false);
    assert_eq!(model.tail_digits(), "2");
    assert!(model.backspace());
    assert_eq!(model.tail_digits(), "482");
    for expected in ["48", "4", ""] {
        assert!(model.backspace());
        assert_eq!(model.tail_digits(), expected);
    }
    assert!(model.backspace());
    assert_eq!(model.tail_digits(), "54");
    assert!(model.backspace());
    assert_eq!(model.tail_digits(), "5");
    assert!(model.backspace());
    assert_eq!(model.tail_digits(), "");
    assert!(!model.backspace());
    assert!(model.is_empty());
}

#[test]
fn scenario8268426_tao_tiao_undo_lc_no_selected() {
    let mut model = T9UndoModel::new();
    for digit in "8268426".chars() {
        model.digit_pressed(digit);
    }
    model.left_choice(SyllableOption::new("tao", 3));
    model.sync_right_commit(
        &T9Buffer::with_state(
            "8268426",
            vec![SyllableOption::new("tao", 3)],
            3,
            7,
            false,
            -1,
        ),
        &T9Buffer::with_state("8426", vec![], 0, 7, false, -1),
    );
    assert_eq!(model.segments().len(), 1);
    assert_eq!(model.segments()[0].phase, SegmentPhase::Committed);
    assert_eq!(model.tail_digits(), "8426");
    model.left_choice(SyllableOption::new("tiao", 4));
    assert_eq!(model.segments().len(), 2);
    assert_eq!(model.segments()[1].phase, SegmentPhase::Selected);
    assert_eq!(model.segments()[1].digits, "8426");
    assert!(model.tail_digits().is_empty());
    assert!(model.backspace());
    assert_eq!(model.segments()[1].phase, SegmentPhase::Unassigned);
    assert_eq!(model.segments()[1].digits, "8426");
    assert!(!model.has_selected_segment());
    assert!(model.has_selectable_digits());
    let buffer = model.to_buffer();
    assert_eq!(buffer.digit_sequence, "8268426");
    assert_eq!(buffer.consumed_count, 3);
    assert_eq!(buffer.unassigned(), "8426");
    assert!(buffer.selections.is_empty());
}

#[test]
fn scenario5143_k_sep_he_kao_undo_rc_first() {
    let mut model = T9UndoModel::new();
    for digit in "543".chars() {
        model.digit_pressed(digit);
    }
    model.separator_pressed(1);
    model.left_choice(SyllableOption::new("k", 1));
    model.left_choice(SyllableOption::new("he", 2));
    model.right_commit(0);
    assert!(model.backspace());
    assert_eq!(model.segments()[0].phase, SegmentPhase::Selected);
    assert_eq!(model.segments()[1].phase, SegmentPhase::Selected);
    assert!(model.backspace());
    assert_eq!(model.segments()[1].phase, SegmentPhase::Unassigned);
    assert_eq!(model.segments()[1].digits, "43");
    assert!(model.backspace());
    assert_eq!(model.segments()[1].digits, "4");
    assert!(model.backspace());
    assert_eq!(model.segments()[1].digits, "");
    assert!(model.backspace());
    assert_eq!(model.segments()[0].phase, SegmentPhase::Unassigned);
    assert_eq!(model.segments()[0].digits, "5");
    assert!(model.backspace());
    assert!(model.separator_positions().is_empty());
    assert_eq!(model.segments()[0].digits, "5");
    assert!(model.backspace());
    assert_eq!(model.segments()[0].digits, "");
    assert!(!model.backspace());
    assert!(model.is_empty());
}

#[test]
fn scenario5143_kgd_kua_guo_undo_rc_first() {
    let mut model = T9UndoModel::new();
    model.digit_pressed('5');
    model.separator_pressed(1);
    model.digit_pressed('4');
    model.digit_pressed('3');
    model.left_choice(SyllableOption::new("k", 1));
    model.left_choice(SyllableOption::new("g", 1));
    model.left_choice(SyllableOption::new("d", 1));
    model.right_commit_multi(&[0, 1]);
    assert!(model.backspace());
    assert_eq!(model.segments()[0].phase, SegmentPhase::Selected);
    assert_eq!(model.segments()[1].phase, SegmentPhase::Selected);
    assert_eq!(model.segments()[2].phase, SegmentPhase::Selected);
    assert!(model.backspace());
    assert_eq!(model.segments()[2].phase, SegmentPhase::Unassigned);
    assert!(model.backspace());
    assert_eq!(model.segments()[2].digits, "");
    assert!(model.backspace());
    assert_eq!(model.segments()[1].phase, SegmentPhase::Unassigned);
    assert!(model.backspace());
    assert_eq!(model.segments()[1].digits, "");
    assert!(model.backspace());
    assert_eq!(model.segments()[0].phase, SegmentPhase::Unassigned);
    assert!(model.backspace());
    assert!(model.separator_positions().is_empty());
    assert!(model.backspace());
    assert_eq!(model.segments()[0].digits, "");
    assert!(!model.backspace());
    assert!(model.is_empty());
}

#[test]
fn scenario33_release_partial_consume() {
    let mut model = T9UndoModel::new();
    model.digit_pressed('5');
    model.separator_pressed(1);
    model.digit_pressed('4');
    model.digit_pressed('3');
    model.left_choice(SyllableOption::new("k", 1));
    model.left_choice(SyllableOption::new("he", 2));
    model.sync_right_commit(
        &T9Buffer::with_state(
            "543",
            vec![SyllableOption::new("k", 1), SyllableOption::new("he", 2)],
            3,
            4,
            false,
            -1,
        ),
        &T9Buffer::with_state("543", vec![], 2, 4, false, -1),
    );
    assert_eq!(model.segments()[1].digits, "4");
    assert_eq!(model.tail_digits(), "3");
    model.left_choice(SyllableOption::new("d", 1));
    assert!(model.backspace());
    assert!(model.backspace());
    assert_eq!(model.segments()[0].phase, SegmentPhase::Selected);
    assert_eq!(model.segments()[1].phase, SegmentPhase::Selected);
    assert_eq!(model.segments()[1].digits, "43");
    assert_eq!(model.segments()[2].digits, "");
    assert_eq!(model.tail_digits(), "");
    assert!(model.backspace());
    assert_eq!(model.segments()[1].phase, SegmentPhase::Unassigned);
    assert!(model.backspace());
    assert_eq!(model.segments()[1].digits, "4");
    assert!(model.backspace());
    assert_eq!(model.segments()[1].digits, "");
    assert!(model.backspace());
    assert_eq!(model.segments()[0].phase, SegmentPhase::Unassigned);
    assert!(model.backspace());
    assert!(model.separator_positions().is_empty());
    assert!(model.backspace());
    assert!(model.is_empty());
}

#[test]
fn scenario5143_ke_hu_tail_order() {
    let mut model = T9UndoModel::new();
    for digit in "543".chars() {
        model.digit_pressed(digit);
    }
    model.separator_pressed(1);
    model.left_choice(SyllableOption::new("k", 1));
    model.sync_right_commit(
        &T9Buffer::with_state("543", vec![SyllableOption::new("k", 1)], 1, 4, false, -1),
        &T9Buffer::with_state("3", vec![], 0, 4, false, -1),
    );
    assert_eq!(model.tail_digits(), "3");
    model.left_choice(SyllableOption::new("e", 1));
    assert!(model.backspace());
    assert!(model.backspace());
    assert_eq!(model.segments()[0].phase, SegmentPhase::Selected);
    assert_eq!(model.tail_digits(), "43");
    assert_eq!(model.segments()[1].digits, "");
    assert!(model.backspace());
    assert_eq!(model.tail_digits(), "4");
    assert!(model.backspace());
    assert_eq!(model.tail_digits(), "");
    assert!(model.backspace());
    assert_eq!(model.segments()[0].phase, SegmentPhase::Unassigned);
    assert!(model.backspace());
    assert!(model.separator_positions().is_empty());
    assert!(model.backspace());
    assert!(model.is_empty());
}

#[test]
fn scenario34_release_lost_goes_unassigned() {
    let mut model = T9UndoModel::new();
    for digit in "8268426".chars() {
        model.digit_pressed(digit);
    }
    model.left_choice(SyllableOption::new("tao", 3));
    model.sync_right_commit(
        &T9Buffer::with_state(
            "8268426",
            vec![SyllableOption::new("tao", 3)],
            3,
            7,
            false,
            -1,
        ),
        &T9Buffer::with_state("8426", vec![], 0, 7, false, -1),
    );
    model.left_choice(SyllableOption::new("tiao", 4));
    model.sync_right_commit(
        &T9Buffer::with_state(
            "8426",
            vec![SyllableOption::new("tiao", 4)],
            4,
            7,
            false,
            -1,
        ),
        &T9Buffer::with_state("26", vec![], 0, 7, false, -1),
    );
    model.left_choice(SyllableOption::new("an", 2));
    for _ in 0..4 {
        assert!(model.backspace());
    }
    assert_eq!(model.segments()[1].phase, SegmentPhase::Unassigned);
    assert!(!model.segments()[1].has_lc);
    assert_eq!(model.segments()[1].digits, "84");
    assert_eq!(model.to_buffer().unassigned(), "84");
    assert!(model.backspace());
    assert_eq!(model.segments()[1].digits, "8");
    assert!(model.backspace());
    assert_eq!(model.segments()[1].digits, "");
    assert!(model.backspace());
    assert_eq!(model.segments()[0].phase, SegmentPhase::Unassigned);
    assert_eq!(model.segments()[0].digits, "826");
    assert_eq!(model.consume_undone_commit_count(), 2);
}
