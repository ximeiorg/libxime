//! OpenCC 1.x `ocd2`（Marisa）配置与词级转换的最小读取层。
//!
//! `ferrous-opencc` 只暴露整串 `convert()`，无法取得词级多形式；
//! 这里直接读取 OpenCC 官方 `OPENCC_MARISA_0.2.5` 字典与 JSON 链。

use std::path::Path;

use rsmarisa::{Agent, Trie};
use serde_json::Value;

const OCD2_HEADER: &[u8] = b"OPENCC_MARISA_0.2.5";

struct MarisaDict {
    trie: Trie,
    entries: Vec<Vec<String>>,
}

fn read_u16(data: &[u8], offset: &mut usize) -> Option<u16> {
    let bytes = data.get(*offset..offset.checked_add(2)?)?;
    *offset += 2;
    Some(u16::from_le_bytes([bytes[0], bytes[1]]))
}

fn read_u32(data: &[u8], offset: &mut usize) -> Option<u32> {
    let bytes = data.get(*offset..offset.checked_add(4)?)?;
    *offset += 4;
    Some(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
}

impl MarisaDict {
    fn open(path: &Path) -> Option<Self> {
        let bytes = std::fs::read(path).ok()?;
        let body = bytes.strip_prefix(OCD2_HEADER)?;
        let leaked: &'static [u8] = Box::leak(body.to_vec().into_boxed_slice());
        let mut trie = Trie::new();
        trie.map(leaked).ok()?;
        let trie_size = trie.io_size();
        let values_data = leaked.get(trie_size..)?;
        let mut offset = 0usize;
        let num_items = read_u32(values_data, &mut offset)? as usize;
        let total_length = read_u32(values_data, &mut offset)? as usize;
        let value_buffer = values_data.get(offset..offset.checked_add(total_length)?)?;
        offset += total_length;
        let mut cursor = 0usize;
        let mut entries = Vec::with_capacity(num_items);
        for _ in 0..num_items {
            let count = read_u16(values_data, &mut offset)? as usize;
            let mut forms = Vec::with_capacity(count);
            for _ in 0..count {
                let length = read_u16(values_data, &mut offset)? as usize;
                if length == 0 {
                    return None;
                }
                let slice = value_buffer.get(cursor..cursor.checked_add(length)?)?;
                cursor += length;
                if slice.last().copied() != Some(0) {
                    return None;
                }
                forms.push(std::str::from_utf8(&slice[..length - 1]).ok()?.to_string());
            }
            entries.push(forms);
        }
        if entries.len() != trie.num_keys() {
            return None;
        }
        Some(Self { trie, entries })
    }

    fn lookup(&self, key: &str) -> Option<Vec<String>> {
        let mut agent = Agent::new();
        agent.set_query_bytes(key.as_bytes());
        if !self.trie.lookup(&mut agent) {
            return None;
        }
        self.entries.get(agent.key().id()).cloned()
    }

    fn match_prefix(&self, word: &str) -> Option<(usize, Vec<String>)> {
        let mut agent = Agent::new();
        agent.set_query_bytes(word.as_bytes());
        let mut best = None;
        while self.trie.common_prefix_search(&mut agent) {
            let length = agent.key().as_bytes().len();
            if let Some(forms) = self.entries.get(agent.key().id()) {
                best = Some((length, forms.clone()));
            }
        }
        best
    }
}

enum DictNode {
    Marisa(MarisaDict),
    Group {
        short_circuit: bool,
        children: Vec<DictNode>,
    },
}

impl DictNode {
    fn load(value: &Value, dir: &Path) -> Option<Self> {
        let kind = value.get("type")?.as_str()?;
        if kind == "ocd2" || kind == "text" {
            let file = value.get("file")?.as_str()?;
            return Some(Self::Marisa(MarisaDict::open(&dir.join(file))?));
        }
        if kind != "group" {
            return None;
        }
        let short_circuit = value
            .get("match_policy")
            .and_then(Value::as_str)
            .is_none_or(|policy| policy != "union");
        let mut children = Vec::new();
        for item in value.get("dicts")?.as_array()? {
            children.push(Self::load(item, dir)?);
        }
        Some(Self::Group {
            short_circuit,
            children,
        })
    }

    fn match_exact(&self, word: &str) -> Option<Vec<String>> {
        match self {
            Self::Marisa(dict) => dict.lookup(word),
            Self::Group { children, .. } => {
                children.iter().find_map(|child| child.match_exact(word))
            }
        }
    }

    fn match_prefix(&self, word: &str) -> Option<(usize, Vec<String>)> {
        match self {
            Self::Marisa(dict) => dict.match_prefix(word),
            Self::Group {
                short_circuit,
                children,
            } => {
                if *short_circuit {
                    children.iter().find_map(|child| child.match_prefix(word))
                } else {
                    let mut best: Option<(usize, Vec<String>)> = None;
                    for child in children {
                        if let Some(found) = child.match_prefix(word)
                            && best.as_ref().is_none_or(|(len, _)| found.0 > *len)
                        {
                            best = Some(found);
                        }
                    }
                    best
                }
            }
        }
    }

    fn convert_text(&self, text: &str) -> String {
        self.convert_text_with(text, &mut |_count| 0)
    }

    fn convert_text_with(&self, text: &str, pick: &mut dyn FnMut(usize) -> usize) -> String {
        let mut result = String::with_capacity(text.len());
        let mut pos = 0usize;
        while pos < text.len() {
            let rest = text.get(pos..).unwrap_or("");
            if let Some((length, forms)) = self.match_prefix(rest)
                && !forms.is_empty()
            {
                let index = pick(forms.len()).min(forms.len() - 1);
                result.push_str(&forms[index]);
                pos += length;
                continue;
            }
            let ch = rest.chars().next();
            if let Some(ch) = ch {
                result.push(ch);
                pos += ch.len_utf8();
            } else {
                break;
            }
        }
        result
    }
}

pub struct OpenccChain {
    normalization: Vec<DictNode>,
    nodes: Vec<DictNode>,
}

impl OpenccChain {
    pub fn from_file(path: &Path) -> Option<Self> {
        let text = std::fs::read_to_string(path).ok()?;
        let value: Value = serde_json::from_str(&text).ok()?;
        let dir = path.parent().unwrap_or_else(|| Path::new("."));
        let mut normalization = Vec::new();
        if let Some(list) = value.get("normalization").and_then(Value::as_array) {
            for node in list {
                let dict = node.get("dict")?;
                normalization.push(DictNode::load(dict, dir)?);
            }
        }
        let mut nodes = Vec::new();
        for node in value.get("conversion_chain")?.as_array()? {
            let dict = node.get("dict")?;
            nodes.push(DictNode::load(dict, dir)?);
        }
        if nodes.is_empty() {
            return None;
        }
        Some(Self {
            normalization,
            nodes,
        })
    }

    pub fn convert_text(&self, text: &str) -> String {
        let mut current = text.to_string();
        for node in &self.normalization {
            current = node.convert_text(&current);
        }
        for node in &self.nodes {
            current = node.convert_text(&current);
        }
        current
    }

    pub fn random_convert_text(
        &self,
        text: &str,
        mut next_random: impl FnMut() -> usize,
    ) -> String {
        let mut current = text.to_string();
        for node in &self.nodes {
            current = node.convert_text_with(&current, &mut |count| next_random() % count.max(1));
        }
        current
    }

    pub fn convert_word(&self, text: &str) -> Option<Vec<String>> {
        let mut words = vec![text.to_string()];
        let mut matched = false;
        for node in &self.nodes {
            let mut next = Vec::new();
            for word in &words {
                if let Some(forms) = node.match_exact(word) {
                    matched = true;
                    for form in forms {
                        if !next.contains(&form) {
                            next.push(form);
                        }
                    }
                } else {
                    let converted = node.convert_text(word);
                    if !next.contains(&converted) {
                        next.push(converted);
                    }
                }
            }
            words = next;
        }
        matched.then_some(words)
    }
}
