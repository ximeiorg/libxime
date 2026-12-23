//! 近邻纠错：基于 Darts 状态转移的容错搜索，以及编辑距离纠错器。

use std::collections::{BTreeMap, VecDeque};

use storage::prism::{Prism, PrismBuilder, PrismError, SpellingSpec};

pub const CORRECTION_CREDIBILITY: f64 = -4.605_170_185_988_091;

/// 一条纠错结果：命中的音节、编辑距离与匹配长度。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Correction {
    pub distance: usize,
    pub syllable: i32,
    pub length: usize,
}

/// 音节 id -> 最优纠错结果。
#[derive(Clone, Debug, Default)]
pub struct Corrections {
    inner: BTreeMap<i32, Correction>,
}

impl Corrections {
    fn alter(&mut self, syllable: i32, correction: Correction) {
        match self.inner.get(&syllable) {
            Some(existing) if existing.distance <= correction.distance => {}
            _ => {
                self.inner.insert(syllable, correction);
            }
        }
    }

    pub fn len(&self) -> usize {
        self.inner.len()
    }

    pub fn is_empty(&self) -> bool {
        self.inner.is_empty()
    }

    pub fn iter(&self) -> impl Iterator<Item = &Correction> {
        self.inner.values()
    }

    pub fn get(&self, syllable: i32) -> Option<&Correction> {
        self.inner.get(&syllable)
    }
}

#[derive(Default)]
pub struct NearSearchCorrector;

impl NearSearchCorrector {
    pub fn new() -> Self {
        Self
    }

    /// 对 `key` 的每个前缀做键盘邻键替换的容错遍历；与参考实现
    /// `NearSearchCorrector::ToleranceSearch` 同一套状态转移。
    pub fn tolerance_search(&self, prism: &Prism<'_>, key: &str, tolerance: usize) -> Corrections {
        let mut results = Corrections::default();
        let bytes = key.as_bytes();
        if bytes.is_empty() {
            return results;
        }

        #[derive(Clone, Copy)]
        struct State {
            node_pos: usize,
            idx: usize,
            distance: usize,
            ch: u8,
        }

        let mut buffer = bytes.to_vec();
        let mut queue = VecDeque::new();
        queue.push_back(State {
            node_pos: 0,
            idx: 0,
            distance: 0,
            ch: bytes[0],
        });
        for subst in keyboard_neighbors(bytes[0]) {
            queue.push_back(State {
                node_pos: 0,
                idx: 0,
                distance: 1,
                ch: *subst,
            });
        }

        while let Some(mut state) = queue.pop_front() {
            let idx = state.idx;
            if idx >= buffer.len() {
                continue;
            }
            let original = buffer[idx];
            buffer[idx] = state.ch;
            let mut node_pos = state.node_pos;
            let mut key_pos = idx;
            let value = prism
                .trie()
                .traverse_to(&buffer, &mut node_pos, &mut key_pos, idx + 1);
            buffer[idx] = original;

            if value == -2 {
                continue;
            }
            state.node_pos = node_pos;
            state.idx = key_pos;
            if value >= 0 {
                results.alter(
                    value,
                    Correction {
                        distance: state.distance,
                        syllable: value,
                        length: state.idx,
                    },
                );
            }
            if state.idx < bytes.len() {
                let next = bytes[state.idx];
                queue.push_back(State {
                    node_pos: state.node_pos,
                    idx: state.idx,
                    distance: state.distance,
                    ch: next,
                });
                if state.distance < tolerance {
                    for subst in keyboard_neighbors(next) {
                        queue.push_back(State {
                            node_pos: state.node_pos,
                            idx: state.idx,
                            distance: state.distance + 1,
                            ch: *subst,
                        });
                    }
                }
            }
        }
        results
    }

    /// 兼容旧入口：返回 `(匹配长度, 音节 id)`。
    pub fn search(&self, input: &[u8], prism: &Prism<'_>) -> Vec<(usize, i32)> {
        let Ok(key) = std::str::from_utf8(input) else {
            return Vec::new();
        };
        let corrections = self.tolerance_search(prism, key, 5);
        let mut result: Vec<(usize, i32)> = corrections
            .iter()
            .map(|correction| (correction.length, correction.syllable))
            .collect();
        result.sort_unstable();
        result
    }

    pub fn credibility(&self) -> f64 {
        CORRECTION_CREDIBILITY
    }
}

/// 编辑距离纠错器（保留参考实现的本树状态：自带纠错 trie 与 tips 描述符）。
pub struct EditDistanceCorrector {
    prism: Option<Prism<'static>>,
}

impl EditDistanceCorrector {
    pub fn new() -> Self {
        Self { prism: None }
    }

    /// 从音节表构建伤删（删除一个字符）纠错 trie。
    pub fn build(syllabary: &[String], script: Option<&[String]>) -> Result<Self, PrismError> {
        let origins: Vec<String> = script
            .map(|keys| keys.to_vec())
            .unwrap_or_else(|| syllabary.to_vec());
        let ids: BTreeMap<&str, u32> = syllabary
            .iter()
            .enumerate()
            .map(|(index, syllable)| (syllable.as_str(), index as u32))
            .collect();
        let mut spellings: BTreeMap<String, Vec<SpellingSpec>> = BTreeMap::new();
        for origin in &origins {
            let chars: Vec<char> = origin.chars().collect();
            for index in 0..chars.len() {
                let mut deleted = String::with_capacity(origin.len());
                for (i, ch) in chars.iter().enumerate() {
                    if i != index {
                        deleted.push(*ch);
                    }
                }
                let spec = SpellingSpec {
                    syllable_id: ids.get(origin.as_str()).copied().unwrap_or(0),
                    type_code: 0,
                    credibility: 0.0,
                    tips: origin.clone(),
                };
                let list = spellings.entry(deleted).or_default();
                if !list.iter().any(|existing| existing.tips == *origin) {
                    list.push(spec);
                }
            }
        }
        let image = PrismBuilder::build_script(syllabary, &spellings, 0, 0);
        let prism = Prism::from_owned(image)?;
        Ok(Self { prism: Some(prism) })
    }

    pub fn tolerance_search(&self, prism: &Prism<'_>, key: &str, tolerance: usize) -> Corrections {
        let mut results = Corrections::default();
        let Some(own) = &self.prism else {
            return results;
        };
        if key.is_empty() {
            return results;
        }
        let bytes = key.as_bytes();
        let key_len = bytes.len();
        let mut jump_pos = vec![0usize; key_len];
        let match_next = |node: &mut usize, point: &mut usize, results: &mut Corrections| -> bool {
            let limit = *point + 1;
            let value = own.trie().traverse_to(bytes, node, point, limit);
            if value == -2 {
                return false;
            }
            if value >= 0 {
                for descriptor in own.query_spelling(value as u32) {
                    let origin = descriptor.tips.clone();
                    if origin.is_empty() || origin == key[..*point] {
                        continue;
                    }
                    let current_input = &key[..*point];
                    let distance = Self::restricted_distance(&origin, current_input, tolerance);
                    if distance <= tolerance
                        && let Some(corrected) = prism.get_value(origin.as_bytes())
                    {
                        results.alter(
                            corrected,
                            Correction {
                                distance,
                                syllable: corrected,
                                length: *point,
                            },
                        );
                    }
                }
            }
            true
        };

        let mut max_match = 0usize;
        let mut next_node = 0usize;
        while max_match < key_len {
            jump_pos[max_match] = next_node;
            if !match_next(&mut next_node, &mut max_match, &mut results) {
                break;
            }
        }
        for del_pos in 0..=max_match.min(key_len) {
            let mut node = jump_pos[del_pos.min(key_len.saturating_sub(1))];
            let mut key_point = del_pos + 1;
            while key_point < key_len {
                if !match_next(&mut node, &mut key_point, &mut results) {
                    break;
                }
            }
        }
        results
    }

    pub fn levenshtein_distance(s1: &str, s2: &str) -> usize {
        let a: Vec<char> = s1.chars().collect();
        let b: Vec<char> = s2.chars().collect();
        let mut column: Vec<usize> = (0..=a.len()).collect();
        for (x, ch_b) in b.iter().enumerate() {
            let mut last_diagonal = x;
            column[0] = x + 1;
            for (y, ch_a) in a.iter().enumerate() {
                let old_diagonal = column[y + 1];
                column[y + 1] = (column[y + 1] + 1)
                    .min(column[y] + 1)
                    .min(last_diagonal + Self::subst_cost(*ch_a, *ch_b));
                last_diagonal = old_diagonal;
            }
        }
        column[a.len()]
    }

    pub fn restricted_distance(s1: &str, s2: &str, threshold: usize) -> usize {
        let a: Vec<char> = s1.chars().collect();
        let b: Vec<char> = s2.chars().collect();
        let len1 = a.len();
        let len2 = b.len();
        let mut d = vec![0usize; (len1 + 1) * (len2 + 1)];
        let index = |i: usize, j: usize| i * (len2 + 1) + j;
        for i in 1..=len1 {
            d[index(i, 0)] = i * 2;
        }
        for j in 1..=len2 {
            d[index(0, j)] = j * 2;
        }
        for i in 1..=len1 {
            let mut min_d = threshold + 1;
            for j in 1..=len2 {
                let mut value = (d[index(i - 1, j)] + 2)
                    .min(d[index(i, j - 1)] + 2)
                    .min(d[index(i - 1, j - 1)] + Self::subst_cost(a[i - 1], b[j - 1]));
                if i > 1 && j > 1 && a[i - 2] == b[j - 1] && a[i - 1] == b[j - 2] {
                    value = value.min(d[index(i - 2, j - 2)] + 2);
                }
                d[index(i, j)] = value;
                min_d = min_d.min(value);
            }
            if min_d > threshold {
                return min_d;
            }
        }
        d[index(len1, len2)]
    }

    fn subst_cost(left: char, right: char) -> usize {
        if left == right {
            return 0;
        }
        if left.is_ascii() && keyboard_neighbors(left as u8).contains(&(right as u8)) {
            1
        } else {
            4
        }
    }
}

impl Default for EditDistanceCorrector {
    fn default() -> Self {
        Self::new()
    }
}

fn keyboard_neighbors(ch: u8) -> &'static [u8] {
    match ch {
        b'1' => b"2qw",
        b'2' => b"13qwe",
        b'3' => b"24wer",
        b'4' => b"35ert",
        b'5' => b"46rty",
        b'6' => b"57tyu",
        b'7' => b"68yui",
        b'8' => b"79uio",
        b'9' => b"80iop",
        b'0' => b"9-op[",
        b'-' => b"0=p[]",
        b'=' => b"-[]\\",
        b'[' => b"p]",
        b']' => b"[\\",
        b'\\' => b"]",
        b';' => b"l'",
        b'\'' => b";",
        b',' => b"m.",
        b'.' => b",/",
        b'/' => b".",
        b'q' => b"w",
        b'w' => b"qe",
        b'e' => b"wr",
        b'r' => b"et",
        b't' => b"ry",
        b'y' => b"tu",
        b'u' => b"yi",
        b'i' => b"uo",
        b'o' => b"ip",
        b'p' => b"o[",
        b'a' => b"s",
        b's' => b"ad",
        b'd' => b"sf",
        b'f' => b"dg",
        b'g' => b"fh",
        b'h' => b"gj",
        b'j' => b"hk",
        b'k' => b"jl",
        b'l' => b"k;",
        b'z' => b"x",
        b'x' => b"zc",
        b'c' => b"xv",
        b'v' => b"cb",
        b'b' => b"vn",
        b'n' => b"bm",
        b'm' => b"n,",
        _ => b"",
    }
}
