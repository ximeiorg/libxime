//! `single_char_filter`：把连续的 table/user_table 单字候选提到前面。

use engine::candidate::CandidatePtr;

pub fn reorder(candidates: Vec<CandidatePtr>) -> Vec<CandidatePtr> {
    let mut top = Vec::new();
    let mut bottom = Vec::new();
    let mut rest = Vec::new();
    let mut in_table_run = true;
    for candidate in candidates {
        let table_candidate = matches!(candidate.candidate_type(), "table" | "user_table");
        if in_table_run && table_candidate {
            if candidate.text().chars().count() == 1 {
                top.push(candidate);
            } else {
                bottom.push(candidate);
            }
        } else {
            in_table_run = false;
            rest.push(candidate);
        }
    }
    top.append(&mut bottom);
    top.append(&mut rest);
    top
}
