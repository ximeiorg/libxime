/// `ContextualTranslation` 的近似：按 (end,type) 分组，用 grammar 重排。
pub fn rerank_contextual(
    candidates: Vec<engine::candidate::CandidatePtr>,
    grammar: &dyn engine::poet::Grammar,
    preceding: &str,
) -> Vec<engine::candidate::CandidatePtr> {
    let mut result: Vec<engine::candidate::CandidatePtr> = Vec::new();
    let mut group: Vec<engine::candidate::CandidatePtr> = Vec::new();
    let mut group_key: Option<(usize, String)> = None;
    let flush = |group: &mut Vec<engine::candidate::CandidatePtr>,
                 result: &mut Vec<engine::candidate::CandidatePtr>| {
        if group.is_empty() {
            return;
        }
        group.sort_by(|left, right| {
            let left_score = grammar.query(preceding, left.text(), true);
            let right_score = grammar.query(preceding, right.text(), true);
            right_score
                .partial_cmp(&left_score)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        result.append(group);
    };
    for candidate in candidates {
        let key = (candidate.end(), candidate.candidate_type().to_string());
        if group_key.as_ref().is_some_and(|current| *current != key) {
            flush(&mut group, &mut result);
        }
        group_key = Some(key);
        group.push(candidate);
    }
    flush(&mut group, &mut result);
    result
}
