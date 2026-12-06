//! T9 结构化输入模型，对应 `librime-t9/src/t9_buffer.{h,cc}`。

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SyllableOption {
    pub pinyin: String,
    pub digit_length: i32,
}

impl SyllableOption {
    pub fn new(pinyin: impl Into<String>, digit_length: i32) -> Self {
        Self {
            pinyin: pinyin.into(),
            digit_length,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct T9Buffer {
    pub digit_sequence: String,
    pub selections: Vec<SyllableOption>,
    pub consumed_count: i32,
    pub total_digits_entered: i32,
    pub separator_positions: Vec<i32>,
}

impl T9Buffer {
    pub fn new(digits: impl Into<String>) -> Self {
        let digit_sequence = digits.into();
        let total_digits_entered = digit_sequence.len() as i32;
        Self {
            digit_sequence,
            total_digits_entered,
            ..Self::default()
        }
    }

    pub fn with_state(
        digits: impl Into<String>,
        selections: Vec<SyllableOption>,
        consumed: i32,
        total_entered: i32,
        has_sep: bool,
        sep_pos: i32,
    ) -> Self {
        let mut buffer = Self {
            digit_sequence: digits.into(),
            selections,
            consumed_count: consumed,
            total_digits_entered: total_entered,
            separator_positions: Vec::new(),
        };
        if has_sep && sep_pos >= 0 {
            buffer.separator_positions.push(sep_pos);
        }
        buffer
    }

    pub fn unassigned(&self) -> &str {
        let start = (self.consumed_count.max(0) as usize).min(self.digit_sequence.len());
        &self.digit_sequence[start..]
    }

    pub fn has_separator(&self) -> bool {
        !self.separator_positions.is_empty()
    }

    pub fn separator_position(&self) -> i32 {
        self.separator_positions.first().copied().unwrap_or(-1)
    }

    pub fn selected_pinyin(&self) -> String {
        self.selections
            .iter()
            .map(|sel| sel.pinyin.as_str())
            .collect()
    }

    pub fn is_fully_consumed(&self) -> bool {
        self.consumed_count >= self.digit_sequence.len() as i32
    }

    pub fn selections_digit_length(&self) -> i32 {
        self.selections.iter().map(|sel| sel.digit_length).sum()
    }

    pub fn is_empty(&self) -> bool {
        self.digit_sequence.is_empty() && self.selections.is_empty()
    }

    pub fn add_digit(&self, digit: char) -> Self {
        let mut result = self.clone();
        result.digit_sequence.push(digit);
        result.total_digits_entered = result
            .total_digits_entered
            .max(self.digit_sequence.len() as i32 + 1);
        result
    }

    pub fn add_selection(&self, pinyin: &str, digit_len: i32) -> Self {
        let mut result = self.clone();
        result
            .selections
            .push(SyllableOption::new(pinyin, digit_len));
        result.consumed_count = self.consumed_count + digit_len;
        result
    }

    pub fn replace_last_selection(&self, pinyin: &str, digit_len: i32) -> Self {
        let Some(last) = self.selections.last() else {
            return self.clone();
        };
        let previous = last.digit_length;
        let mut result = self.clone();
        let last_index = result.selections.len() - 1;
        result.selections[last_index] = SyllableOption::new(pinyin, digit_len);
        result.consumed_count = self.consumed_count - previous + digit_len;
        result
    }

    pub fn clear(&self) -> Self {
        Self::default()
    }

    pub fn with_remaining_digits(&self, digits: &str, previous: &T9Buffer) -> Self {
        Self {
            digit_sequence: digits.to_string(),
            total_digits_entered: (digits.len() as i32).max(previous.total_digits_entered),
            ..Self::default()
        }
    }

    pub fn assert_invariants(&self) {
        debug_assert!(self.consumed_count >= 0);
        debug_assert!(self.consumed_count <= self.digit_sequence.len() as i32);
        debug_assert!(self.total_digits_entered >= self.digit_sequence.len() as i32);
        let mut previous = -1;
        for &position in &self.separator_positions {
            debug_assert!(position >= 0 && position <= self.digit_sequence.len() as i32);
            debug_assert!(position > previous);
            previous = position;
        }
        debug_assert!(self.selections_digit_length() <= self.digit_sequence.len() as i32);
    }

    pub fn to_buffer_string(&self, manual_delimiter: char) -> String {
        if self.selections.is_empty() && self.consumed_count == 0 {
            if !self.separator_positions.is_empty() {
                return insert_delimiters(
                    &self.digit_sequence,
                    &self.separator_positions,
                    manual_delimiter,
                );
            }
            return self.digit_sequence.clone();
        }
        if self.selections.is_empty() {
            return self.unassigned().to_string();
        }
        let selections_total_len = self.selections_digit_length();
        if self.is_fully_consumed() && selections_total_len == self.consumed_count {
            if (self.digit_sequence.len() as i32) < self.total_digits_entered {
                return format!("{}'", self.selected_pinyin());
            }
            return self.selected_pinyin();
        }
        let offset = (self.consumed_count - selections_total_len).max(0);
        let mut result = String::new();
        let mut pos = offset;
        for (index, selection) in self.selections.iter().enumerate() {
            result.push_str(&selection.pinyin);
            pos += selection.digit_length;
            if pos >= self.consumed_count && pos < self.digit_sequence.len() as i32 {
                let next_is_abbrev = self
                    .selections
                    .get(index + 1)
                    .is_some_and(|next| next.pinyin.len() == 1);
                if selection.pinyin.len() != 1 || !next_is_abbrev {
                    result.push('\'');
                }
            }
        }
        result.push_str(self.unassigned());
        result
    }

    pub fn to_preedit_string(&self, manual_delimiter: char) -> String {
        if self.selections.is_empty() {
            let mut result = self.unassigned().to_string();
            if !self.separator_positions.is_empty() && self.consumed_count == 0 {
                result = insert_delimiters(&result, &self.separator_positions, manual_delimiter);
            }
            return result;
        }
        let mut result = String::new();
        for (index, selection) in self.selections.iter().enumerate() {
            if index > 0 {
                result.push('\'');
            }
            result.push_str(&selection.pinyin);
        }
        if !self.is_fully_consumed() {
            result.push('\'');
            result.push_str(self.unassigned());
        }
        result
    }

    pub fn to_rime_input_string(&self, manual_delimiter: char) -> String {
        if self.selections.is_empty() {
            return self.build_rime_input_for_empty_selections(manual_delimiter);
        }
        if !self.unassigned().is_empty() {
            return self.build_rime_input_with_unassigned();
        }
        self.build_rime_input_fully_consumed()
    }

    fn build_rime_input_for_empty_selections(&self, manual_delimiter: char) -> String {
        if self.consumed_count > 0 {
            let unassigned = self.unassigned();
            if !unassigned.is_empty() {
                return unassigned.to_string();
            }
        }
        if !self.separator_positions.is_empty() && self.consumed_count == 0 {
            return insert_delimiters(
                &self.digit_sequence,
                &self.separator_positions,
                manual_delimiter,
            );
        }
        self.digit_sequence.clone()
    }

    fn build_rime_input_with_unassigned(&self) -> String {
        let mut result = String::new();
        for (index, selection) in self.selections.iter().enumerate() {
            if index > 0 {
                result.push('\'');
            }
            result.push_str(&selection.pinyin);
        }
        result.push('\'');
        result.push_str(self.unassigned());
        result
    }

    fn build_rime_input_fully_consumed(&self) -> String {
        let mut result = String::new();
        for (index, selection) in self.selections.iter().enumerate() {
            if index > 0 {
                result.push('\'');
            }
            result.push_str(&selection.pinyin);
        }
        result
    }
}

fn insert_delimiters(input: &str, positions: &[i32], delimiter: char) -> String {
    let mut result = input.to_string();
    for &position in positions.iter().rev() {
        if position < 0 || position as usize > result.len() {
            continue;
        }
        result.insert(position as usize, delimiter);
    }
    result
}
