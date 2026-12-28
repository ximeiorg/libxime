//! T9 预编辑转换。

fn tone_to_ascii(ch: char) -> Option<char> {
    match ch {
        '\u{0101}' | '\u{01CE}' | '\u{00E1}' | '\u{00E0}' | '\u{0100}' | '\u{01CD}'
        | '\u{00C1}' | '\u{00C0}' => Some('a'),
        '\u{0113}' | '\u{011B}' | '\u{00E9}' | '\u{00E8}' | '\u{0112}' | '\u{011A}'
        | '\u{00C9}' | '\u{00C8}' => Some('e'),
        '\u{012B}' | '\u{01D0}' | '\u{00ED}' | '\u{00EC}' | '\u{012A}' | '\u{01CF}'
        | '\u{00CD}' | '\u{00CC}' => Some('i'),
        '\u{014D}' | '\u{01D2}' | '\u{00F3}' | '\u{00F2}' | '\u{014C}' | '\u{01D1}'
        | '\u{00D3}' | '\u{00D2}' => Some('o'),
        '\u{016B}' | '\u{01D4}' | '\u{00FA}' | '\u{00F9}' | '\u{016A}' | '\u{01D3}'
        | '\u{00DA}' | '\u{00D9}' => Some('u'),
        '\u{01D6}' | '\u{01D8}' | '\u{01DA}' | '\u{01DC}' | '\u{00FC}' | '\u{01D5}'
        | '\u{01D7}' | '\u{01D9}' | '\u{01DB}' | '\u{00DC}' => Some('v'),
        '\u{0144}' | '\u{0148}' | '\u{01F9}' | '\u{0143}' | '\u{0147}' | '\u{01F8}' => Some('n'),
        '\u{1E3F}' | '\u{1E3E}' => Some('m'),
        _ => None,
    }
}

pub fn normalize_pinyin_comment(comment: &str) -> String {
    let mut result = String::new();
    for ch in comment.chars() {
        if ch.is_ascii_alphabetic() {
            result.push(ch.to_ascii_lowercase());
        } else if ch == ' ' {
            result.push(' ');
        } else if let Some(mapped) = tone_to_ascii(ch) {
            result.push(mapped);
        }
    }
    result
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Part {
    Text {
        text: String,
        all_digits: bool,
        chinese: bool,
    },
    Separator,
}

fn is_chinese(ch: char) -> bool {
    ('\u{4e00}'..='\u{9fff}').contains(&ch)
}

fn split_preedit(preedit: &str) -> Vec<Part> {
    let mut parts = Vec::new();
    let mut buffer = String::new();
    let mut buffer_chinese = false;
    let flush = |parts: &mut Vec<Part>, buffer: &mut String, chinese: bool| {
        if buffer.is_empty() {
            return;
        }
        let all_digits = !chinese && buffer.chars().all(|ch| ch.is_ascii_digit());
        parts.push(Part::Text {
            text: std::mem::take(buffer),
            all_digits,
            chinese,
        });
    };
    for ch in preedit.chars() {
        if ch == ' ' || ch == '\'' {
            flush(&mut parts, &mut buffer, buffer_chinese);
            buffer_chinese = false;
            parts.push(Part::Separator);
            continue;
        }
        let chinese = is_chinese(ch);
        if !buffer.is_empty() && buffer_chinese != chinese {
            flush(&mut parts, &mut buffer, buffer_chinese);
        }
        buffer_chinese = chinese;
        buffer.push(ch);
    }
    flush(&mut parts, &mut buffer, buffer_chinese);
    parts
}

pub fn convert_preedit(preedit: &str, comment: &str) -> String {
    if preedit.is_empty() || comment.is_empty() {
        return preedit.to_string();
    }
    let pinyin_parts: Vec<String> = comment
        .split_whitespace()
        .map(normalize_pinyin_comment)
        .filter(|part| !part.is_empty())
        .collect();
    if pinyin_parts.is_empty() {
        return preedit.to_string();
    }
    if !preedit
        .chars()
        .any(|ch| ch.is_ascii_digit() || ch == '\'' || ch == ' ')
    {
        return preedit.to_string();
    }
    let mut parts = split_preedit(preedit);
    let single_segment_multiple = parts.len() == 1 && pinyin_parts.len() > 1;
    let mut pinyin_index = 0usize;
    for index in 0..parts.len() {
        if matches!(parts[index], Part::Separator) {
            parts[index] = Part::Text {
                text: " ".to_string(),
                all_digits: false,
                chinese: false,
            };
            continue;
        }
        let Part::Text {
            text,
            all_digits,
            chinese,
        } = &parts[index]
        else {
            continue;
        };
        if *chinese {
            continue;
        }
        if !*all_digits {
            pinyin_index += 1;
            continue;
        }
        let Some(pinyin) = pinyin_parts.get(pinyin_index) else {
            continue;
        };
        let replacement = if text.len() == 1 {
            let mut last = true;
            let mut next_separator = false;
            for part in &parts[index + 1..] {
                if matches!(part, Part::Separator) {
                    next_separator = true;
                } else {
                    last = false;
                    break;
                }
            }
            if last || next_separator {
                let prefix = &pinyin[..pinyin.len().min(2)];
                if prefix == "zh" || prefix == "ch" || prefix == "sh" {
                    prefix.to_string()
                } else {
                    pinyin.chars().next().unwrap_or('*').to_string()
                }
            } else {
                pinyin.clone()
            }
        } else if single_segment_multiple {
            pinyin_parts.concat()
        } else {
            pinyin.clone()
        };
        parts[index] = Part::Text {
            text: replacement,
            all_digits: false,
            chinese: false,
        };
        pinyin_index += 1;
    }
    let mut result = String::new();
    for part in parts {
        match part {
            Part::Text { text, .. } => result.push_str(&text),
            Part::Separator => result.push(' '),
        }
    }
    result
}

pub fn convert_candidate_preedit(preedit: &str, comment: &str, candidate_text: &str) -> String {
    if comment.is_empty() || comment.starts_with('~') {
        candidate_text.to_string()
    } else {
        convert_preedit(preedit, comment)
    }
}
