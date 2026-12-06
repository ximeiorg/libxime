//! 移植自 `librime/test/menu_test.cc`。

use std::sync::Arc;

use engine::candidate::{CandidatePtr, SimpleCandidate};
use engine::menu::Menu;
use engine::translation::Translation;

struct TranslationAlpha {
    exhausted: bool,
}

impl Translation for TranslationAlpha {
    fn next(&mut self) -> bool {
        if self.exhausted {
            return false;
        }
        self.exhausted = true;
        true
    }
    fn peek(&mut self) -> Option<CandidatePtr> {
        if self.exhausted {
            None
        } else {
            Some(Arc::new(SimpleCandidate::new("alpha", 0, 5, "Alpha")))
        }
    }
    fn exhausted(&self) -> bool {
        self.exhausted
    }
    fn set_exhausted(&mut self, exhausted: bool) {
        self.exhausted = exhausted;
    }
}

struct TranslationBeta {
    candies: Vec<CandidatePtr>,
    cursor: usize,
    exhausted: bool,
}

impl TranslationBeta {
    fn new() -> Self {
        Self {
            candies: vec![
                Arc::new(SimpleCandidate::new("beta", 0, 4, "Beta-1")),
                Arc::new(SimpleCandidate::new("beta", 0, 4, "Beta-2")),
                Arc::new(SimpleCandidate::new("beta", 0, 4, "Beta-3")),
            ],
            cursor: 0,
            exhausted: false,
        }
    }
}

impl Translation for TranslationBeta {
    fn next(&mut self) -> bool {
        if self.exhausted {
            return false;
        }
        self.cursor += 1;
        if self.cursor >= self.candies.len() {
            self.exhausted = true;
        }
        true
    }
    fn peek(&mut self) -> Option<CandidatePtr> {
        if self.exhausted {
            None
        } else {
            self.candies.get(self.cursor).cloned()
        }
    }
    fn exhausted(&self) -> bool {
        self.exhausted
    }
    fn set_exhausted(&mut self, exhausted: bool) {
        self.exhausted = exhausted;
    }
}

#[test]
fn recipe_alpha_beta() {
    let mut menu = Menu::new();
    menu.add_translation(Box::new(TranslationAlpha { exhausted: false }));
    menu.add_translation(Box::new(TranslationBeta::new()));
    menu.prepare(2);

    let page = menu.create_page(5, 0).expect("first page");
    assert_eq!(page.page_size, 5);
    assert_eq!(page.page_no, 0);
    assert!(page.is_last_page);
    assert_eq!(page.candidates.len(), 4);
    assert_eq!(page.candidates[0].candidate_type(), "alpha");
    assert_eq!(page.candidates[0].text(), "Alpha");
    assert_eq!(page.candidates[1].candidate_type(), "beta");
    assert_eq!(page.candidates[1].text(), "Beta-1");
    assert_eq!(page.candidates[3].text(), "Beta-3");

    assert!(menu.create_page(5, 1).is_none());
}
