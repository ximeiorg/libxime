//! T9 方案补丁工具，对应 `librime-t9/src/t9_patch_utils.{h,cc}`。

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum PacksState {
    Keep,
    Repair,
    Missing,
}

const IMPORTED_BLOCK_BEGIN: &str = "# >>> xime-imported-dicts";
const IMPORTED_BLOCK_END: &str = "# <<< xime-imported-dicts";

pub fn sanitize_pack_name(schema_id: &str) -> String {
    schema_id
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '_')
        .collect()
}

fn extract_pack_token(line: &str) -> Option<String> {
    let colon = line.find(':')?;
    if let (Some(lb), Some(rb)) = (line[colon..].find('['), line[colon..].find(']')) {
        let lb = colon + lb;
        let rb = colon + rb;
        if rb > lb {
            let inner = &line[lb + 1..rb];
            let start = inner.find(|c: char| !matches!(c, ' ' | '\t' | '"' | '\''));
            let Some(start) = start else {
                return Some(String::new());
            };
            let rest = &inner[start..];
            let end = rest
                .find([' ', '\t', '"', '\'', ',', ']'])
                .unwrap_or(rest.len());
            return Some(rest[..end].to_string());
        }
    }
    let after = &line[colon + 1..];
    let start = after.find(|c: char| !matches!(c, ' ' | '\t' | '"' | '\''));
    let Some(start) = start else {
        return Some(String::new());
    };
    let rest = &after[start..];
    let end = rest.find([' ', '\t', '"', '\'']).unwrap_or(rest.len());
    Some(rest[..end].to_string())
}

pub fn evaluate_packs_state(content: &str, out_name: &mut Option<String>) -> PacksState {
    let mut in_imported = false;
    for line in content.split('\n') {
        if in_imported {
            if line.contains(IMPORTED_BLOCK_END) {
                in_imported = false;
            }
            continue;
        }
        if line.contains(IMPORTED_BLOCK_BEGIN) {
            in_imported = true;
            continue;
        }
        let Some(start) = line.find(|c: char| !matches!(c, ' ' | '\t' | '\r')) else {
            continue;
        };
        let trimmed = &line[start..];
        if trimmed.contains("translator/packs") {
            let Some(name) = extract_pack_token(trimmed) else {
                return PacksState::Missing;
            };
            *out_name = Some(name.clone());
            let valid = name.starts_with("user_")
                && name.len() > 5
                && name[5..]
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '_');
            return if valid {
                PacksState::Keep
            } else {
                PacksState::Repair
            };
        }
    }
    PacksState::Missing
}

pub fn strip_packs_lines(content: &str) -> String {
    let mut result = String::new();
    let mut in_imported = false;
    let mut dropping_children = false;
    let mut dropped_indent = 0usize;
    for line in content.split_inclusive('\n') {
        let line_without_newline = line.strip_suffix('\n').unwrap_or(line);
        let mut keep = true;
        if in_imported {
            if line_without_newline.contains(IMPORTED_BLOCK_END) {
                in_imported = false;
            }
        } else if line_without_newline.contains(IMPORTED_BLOCK_BEGIN) {
            in_imported = true;
        } else {
            let start = line_without_newline.find(|c: char| !matches!(c, ' ' | '\t' | '\r'));
            if dropping_children {
                if let Some(start) = start
                    && start > dropped_indent
                {
                    keep = false;
                } else {
                    dropping_children = false;
                }
            }
            if keep
                && let Some(start) = start
                && line_without_newline[start..].contains("translator/packs")
            {
                keep = false;
                dropping_children = true;
                dropped_indent = start;
            }
        }
        if keep {
            result.push_str(line_without_newline);
            result.push('\n');
        }
    }
    result
}

pub fn normalize_imported_dicts_block(content: &str) -> String {
    let Some(begin) = content.find(IMPORTED_BLOCK_BEGIN) else {
        return content.to_string();
    };
    let Some(end_marker) = content[begin..].find(IMPORTED_BLOCK_END) else {
        return content.to_string();
    };
    let end_marker = begin + end_marker;
    let block_start = content[..begin].rfind('\n').map_or(0, |pos| pos + 1);
    let block_end = content[end_marker..]
        .find('\n')
        .map_or(content.len(), |pos| end_marker + pos + 1);
    let inner = &content[begin..end_marker];
    let mut names = Vec::new();
    for line in inner.split('\n') {
        let line = line.trim_end_matches('\r');
        let Some(start) = line.find(|c: char| !matches!(c, ' ' | '\t')) else {
            continue;
        };
        if line[start..].starts_with('#') {
            continue;
        }
        if let (Some(lb), Some(rb)) = (line.find('['), line.find(']'))
            && rb > lb
        {
            for token in line[lb + 1..rb].split(',') {
                let token = token.trim_matches(|c: char| matches!(c, ' ' | '\t' | '"' | '\''));
                if !token.is_empty() {
                    names.push(token.to_string());
                }
            }
        } else if line[start..].starts_with('-') {
            let token =
                line[start + 1..].trim_matches(|c: char| matches!(c, ' ' | '\t' | '"' | '\''));
            if !token.is_empty() {
                names.push(token.to_string());
            }
        }
    }
    let mut valid: Vec<String> = Vec::new();
    for name in names {
        let ok = name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-');
        if ok && !valid.contains(&name) {
            valid.push(name);
        }
    }
    let rebuilt = if valid.is_empty() {
        String::new()
    } else {
        let mut block = format!("  {IMPORTED_BLOCK_BEGIN}\n  \"translator/packs/+\":\n");
        for name in valid {
            block.push_str(&format!("    - {name}\n"));
        }
        block.push_str(&format!("  {IMPORTED_BLOCK_END}\n"));
        block
    };
    format!(
        "{}{}{}",
        &content[..block_start],
        rebuilt,
        &content[block_end..]
    )
}

fn trim(line: &str) -> &str {
    line.trim_matches(|c: char| matches!(c, ' ' | '\t' | '\r'))
}

pub fn read_managed_block(text: &str, begin: &str, end: &str) -> Option<String> {
    let mut body = String::new();
    let mut inside = false;
    for line in text.split_inclusive('\n') {
        let line = line.strip_suffix('\n').unwrap_or(line);
        if !inside {
            if trim(line) == begin {
                inside = true;
            }
        } else if trim(line) == end {
            return Some(body);
        } else {
            body.push_str(line);
            body.push('\n');
        }
    }
    None
}

pub fn replace_managed_block(text: &str, begin: &str, end: &str, body: &str) -> String {
    let mut without = String::new();
    let mut inside = false;
    for line in text.split_inclusive('\n') {
        let line = line.strip_suffix('\n').unwrap_or(line);
        if !inside {
            if trim(line) == begin {
                inside = true;
            } else {
                without.push_str(line);
                without.push('\n');
            }
        } else if trim(line) == end {
            inside = false;
        }
    }
    let base = without.trim_end().to_string();
    if body.is_empty() || trim(body).is_empty() {
        return if base.is_empty() {
            String::new()
        } else {
            format!("{base}\n")
        };
    }
    let rendered = format!("  {begin}\n{}\n  {end}", body.trim_end());
    if base.is_empty() {
        return format!("patch:\n{rendered}\n");
    }
    let mut offset = 0usize;
    for line in base.split_inclusive('\n') {
        let line_text = line.strip_suffix('\n').unwrap_or(line);
        let line_trimmed = trim(line_text);
        if line_trimmed == "patch:" || line_trimmed.starts_with("patch:") {
            if line_trimmed == "patch: {}" || line_trimmed == "patch:{}" {
                let head = format!("{}patch:", &base[..offset]);
                let tail = &base[offset + line_text.len()..];
                return format!("{head}\n{rendered}{tail}\n");
            }
            if line_trimmed == "patch:" {
                let head = &base[..offset + line_text.len()];
                let tail = &base[offset + line_text.len()..];
                return format!("{head}\n{rendered}{tail}\n");
            }
        }
        offset += line.len();
    }
    format!("{base}\n\npatch:\n{rendered}\n")
}

pub fn has_preedit_lua_filter(content: &str) -> bool {
    for line in content.split('\n') {
        let line = line.trim_end_matches('\r');
        let Some(first) = line.find(|c: char| !matches!(c, ' ' | '\t')) else {
            continue;
        };
        if line[first..].starts_with('#') {
            continue;
        }
        let Some(position) = line.find("lua_filter@") else {
            continue;
        };
        let rest = &line[position + "lua_filter@".len()..];
        let end = rest
            .find([' ', '\t', '#', ']', '"', '\r'])
            .unwrap_or(rest.len());
        if rest[..end].contains("preedit") {
            return true;
        }
    }
    false
}
