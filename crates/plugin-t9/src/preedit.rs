//! T9 预编辑转换，对应 `librime-t9/src/t9_filter.cc` 的 converter 部分。

fn tone_to_ascii(ch: char) -> Option<char> {
    let lower = ch.to_lowercase().next().unwrap_or(ch);
    let mapped = match lower {
        'ā' | 'á' | 'ǎ' | 'à' | 'a' => 'a',
        'ē' | 'é' | 'ě' | 'è' | 'e' => 'e',
        'ī' | 'í' | 'ǐ' | 'ì' | 'i' => 'i',
        'ō' | 'ó' | 'ǒ' | 'ò' | 'o' => 'o',
        'ū' | 'ú' | 'ǔ' | 'ù' | 'u' => 'u',
        'ǖ' | 'ǘ' | 'ǚ' | 'ǜ' | 'ü' | 'v' => 'v',
        'ń' | 'ň' | 'ǹ' | 'n' => 'n',
        'ḿ' | 'm' => 'm',
        _ => return None,
    };
    Some(mapped)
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
