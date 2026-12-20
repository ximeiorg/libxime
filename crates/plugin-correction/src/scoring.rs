//! Correction candidate generation/scoring, ported from the core of
//! .
//!
//! The translator owns the dictionary; this module only needs a lookup
//! interface so the scoring logic stays testable without internals.

use crate::channel::ChannelModel;
use crate::geometry::{FreqTable, NeighborTable, TapDir, delta_of, dir_of};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TapInfo {
    pub letter: char,
    pub off_x: f32,
    pub off_y: f32,
    pub has_offset: bool,
}

#[derive(Clone, Debug)]
pub struct CorrectionConfig {
    pub enable: bool,
    pub lambda: f32,
    pub margin: f32,
    pub max_candidates: usize,
    pub min_code_length: usize,
    pub sigma_x: f32,
    pub sigma_y: f32,
    pub dir_prior_h: f32,
    pub dir_prior_d: f32,
    pub dir_prior_v: f32,
    pub min_frac_empty: f32,
    pub margin_empty: f32,
    pub dead_end_len: usize,
    pub min_frac_prefix: f32,
    pub min_frac_word: f32,
    pub use_mlp: bool,
}

impl Default for CorrectionConfig {
    fn default() -> Self {
        Self {
            enable: false,
            lambda: 1.0,
            margin: 2.0,
            max_candidates: 3,
            min_code_length: 2,
            sigma_x: 0.272,
            sigma_y: 0.206,
            dir_prior_h: 0.0,
            dir_prior_d: -1.52,
            dir_prior_v: -2.56,
            min_frac_empty: 0.0,
            margin_empty: 0.0,
            dead_end_len: 4,
            min_frac_prefix: 0.50,
            min_frac_word: 0.20,
            use_mlp: false,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CodeState {
    Empty,
    Prefix,
    Word,
}

#[derive(Clone, Debug, Default)]
pub struct LookupEntry {
    pub text: String,
    pub weight: f64,
}

#[derive(Clone, Debug)]
pub struct CodeLookup {
    pub lang_weight: f32,
    pub state: CodeState,
    pub best_quality_weight: f64,
    pub entries: Vec<LookupEntry>,
}

impl Default for CodeLookup {
    fn default() -> Self {
        Self {
            lang_weight: -30.0,
            state: CodeState::Empty,
            best_quality_weight: 0.0,
            entries: Vec::new(),
        }
    }
}

pub trait CorrectionLookup {
    fn lookup(&self, code: &str) -> CodeLookup;
}

#[derive(Clone, Debug)]
pub struct CorrectionCandidate {
    pub code: String,
    pub text: String,
    pub quality: f64,
    pub gain: f32,
    pub direction: TapDir,
}

pub struct CorrectionScorer<'a> {
    pub config: CorrectionConfig,
    pub freq: Option<&'a FreqTable>,
    pub dict_name: &'a str,
    pub channel: Option<&'a ChannelModel>,
}

impl<'a> CorrectionScorer<'a> {
    pub fn new(config: CorrectionConfig, freq: Option<&'a FreqTable>, dict_name: &'a str) -> Self {
        Self {
            config,
            freq,
            dict_name,
            channel: None,
        }
    }

    pub fn with_channel(mut self, channel: Option<&'a ChannelModel>) -> Self {
        self.channel = channel;
        self
    }

    pub fn correct<L: CorrectionLookup>(
        &self,
        lookup: &L,
        code: &str,
        taps: &[TapInfo],
    ) -> Vec<CorrectionCandidate> {
        if !self.config.enable
            || code.chars().count() < self.config.min_code_length
            || taps.len() != code.len()
            || !code.chars().all(|ch| ch.is_ascii_lowercase())
        {
            return Vec::new();
        }
        let sigma_x = if self.config.sigma_x > 0.02 {
            self.config.sigma_x
        } else {
            0.272
        };
        let sigma_y = if self.config.sigma_y > 0.02 {
            self.config.sigma_y
        } else {
            0.206
        };
        let inv_sxx = 1.0 / (sigma_x * sigma_x);
        let inv_syy = 1.0 / (sigma_y * sigma_y);
        let mlp_probs = if self.config.use_mlp {
            self.channel.and_then(|channel| {
                let mut features = Vec::with_capacity(taps.len() * 28);
                for (pos, tap) in taps.iter().enumerate() {
                    features.push(if tap.has_offset { tap.off_x } else { 0.0 });
                    features.push(if tap.has_offset { tap.off_y } else { 0.0 });
                    let pressed = letter_index(tap.letter)
                        .or_else(|| code.chars().nth(pos).and_then(letter_index))
                        .unwrap_or(0);
                    for index in 0..26 {
                        features.push(if index == pressed { 1.0 } else { 0.0 });
                    }
                }
                channel.predict(&features)
            })
        } else {
            None
        };
        let base_lookup = self.adjust_lookup(code, lookup.lookup(code));
        let base_lang = self.language_weight(code, &base_lookup);
        let base_geo = self.geo_sum(code, taps, mlp_probs.as_deref());
        let _base = base_geo + self.config.lambda * base_lang;
        let prefix_only = base_lookup.state == CodeState::Prefix;
        let dead_end = base_lookup.state != CodeState::Word
            && (base_lookup.state == CodeState::Empty
                || (self.config.dead_end_len > 0 && code.len() >= self.config.dead_end_len));
        let margin = if dead_end {
            self.config.margin_empty
        } else {
            self.config.margin
        };

        let mut candidates = vec![code.to_string()];
        let neighbors = NeighborTable::instance();
        for (pos, ch) in code.chars().enumerate() {
            let Some(letter) = letter_index(ch) else {
                return Vec::new();
            };
            for &neighbor in neighbors.neighbors(letter) {
                let mut candidate = code.to_string();
                let replacement = char::from(b'a' + neighbor as u8);
                candidate.replace_range(pos..pos + 1, &replacement.to_string());
                candidates.push(candidate);
            }
        }

        let mut hits = Vec::new();
        for candidate in candidates.iter().skip(1) {
            let Some(diff_pos) = candidate
                .chars()
                .zip(code.chars())
                .position(|(a, b)| a != b)
            else {
                continue;
            };
            let pressed_char = code.as_bytes()[diff_pos] as char;
            let intended_char = candidate.as_bytes()[diff_pos] as char;
            let (Some(pressed), Some(intended)) =
                (letter_index(pressed_char), letter_index(intended_char))
            else {
                continue;
            };
            let delta = delta_of(pressed, intended);
            if taps[diff_pos].has_offset {
                let ax = delta.dx * inv_sxx;
                let ay = delta.dy * inv_syy;
                let denom = delta.dx * ax + delta.dy * ay;
                let projection = if denom > 1e-6 {
                    (taps[diff_pos].off_x * ax + taps[diff_pos].off_y * ay) / denom
                } else {
                    0.0
                };
                let threshold = if dead_end {
                    self.config.min_frac_empty
                } else if prefix_only {
                    self.config.min_frac_prefix
                } else {
                    self.config.min_frac_word
                };
                if projection < threshold {
                    continue;
                }
            }
            let geo_gain = self.geo_at(diff_pos, intended_char, code, taps, mlp_probs.as_deref())
                - self.geo_at(diff_pos, pressed_char, code, taps, mlp_probs.as_deref());
            let candidate_lookup = self.adjust_lookup(candidate, lookup.lookup(candidate));
            let candidate_lang = self.language_weight(candidate, &candidate_lookup);
            let gain = geo_gain
                + self.config.lambda * (candidate_lang - base_lang)
                + self.dir_prior(pressed, intended);
            if gain >= margin {
                hits.push((
                    gain,
                    candidate.clone(),
                    dir_of(pressed, intended),
                    candidate_lookup,
                ));
            }
        }
        hits.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
        let mut out = Vec::new();
        let mut seen = std::collections::BTreeSet::new();
        for (gain, corrected, direction, lookup_result) in hits {
            if out.len() >= self.config.max_candidates {
                break;
            }
            let quality = lookup_result.best_quality_weight.exp().max(1e-9) - 0.5;
            for entry in lookup_result.entries {
                if entry.text.is_empty() || !seen.insert(entry.text.clone()) {
                    continue;
                }
                out.push(CorrectionCandidate {
                    code: corrected.clone(),
                    text: entry.text,
                    quality,
                    gain,
                    direction,
                });
            }
        }
        out
    }

    fn language_weight(&self, _code: &str, lookup: &CodeLookup) -> f32 {
        lookup.lang_weight
    }

    /// `LookupExactCode` 的 freq 后处理：
    /// 完整词叠加真实词频；前缀用 mass；没有前缀质量则视为空码。
    pub(crate) fn adjust_lookup(&self, code: &str, mut lookup: CodeLookup) -> CodeLookup {
        if let Some(freq) = self.freq
            && freq.name() == self.dict_name
        {
            if lookup.state == CodeState::Word {
                lookup.lang_weight = lookup.lang_weight.max(freq.freq(code));
            } else {
                let mass = freq.mass(code);
                if mass > 0.0 {
                    lookup.state = CodeState::Prefix;
                    lookup.lang_weight = mass;
                } else {
                    lookup.state = CodeState::Empty;
                    lookup.lang_weight = -30.0;
                }
            }
        }
        lookup
    }

    fn geo_sum(&self, code: &str, taps: &[TapInfo], probs: Option<&[f32]>) -> f32 {
        let mut sum = 0.0;
        for (pos, ch) in code.chars().enumerate() {
            sum += self.geo_at(pos, ch, code, taps, probs);
        }
        sum
    }

    fn geo_at(
        &self,
        pos: usize,
        intended: char,
        code: &str,
        taps: &[TapInfo],
        probs: Option<&[f32]>,
    ) -> f32 {
        let (Some(intended), Some(pressed)) = (
            letter_index(intended),
            code.chars().nth(pos).and_then(letter_index),
        ) else {
            return -1e9;
        };
        if let Some(probs) = probs {
            let value = probs
                .get(pos * 26 + intended)
                .copied()
                .unwrap_or(0.0)
                .max(1e-9);
            return value.ln();
        }
        let sigma_x = if self.config.sigma_x > 0.02 {
            self.config.sigma_x
        } else {
            0.272
        };
        let sigma_y = if self.config.sigma_y > 0.02 {
            self.config.sigma_y
        } else {
            0.206
        };
        let inv_sxx = 1.0 / (sigma_x * sigma_x);
        let inv_syy = 1.0 / (sigma_y * sigma_y);
        let delta = delta_of(pressed, intended);
        let (ox, oy) = if taps[pos].has_offset {
            (taps[pos].off_x, taps[pos].off_y)
        } else {
            (0.0, 0.0)
        };
        let rx = delta.dx - ox;
        let ry = delta.dy - oy;
        -0.5 * (rx * rx * inv_sxx + ry * ry * inv_syy)
    }

    fn dir_prior(&self, pressed: usize, intended: usize) -> f32 {
        match dir_of(pressed, intended) {
            TapDir::Horiz => self.config.dir_prior_h,
            TapDir::Vert => self.config.dir_prior_v,
            TapDir::Diag => self.config.dir_prior_d,
            TapDir::Same => 0.0,
        }
    }
}

fn letter_index(ch: char) -> Option<usize> {
    if ch.is_ascii_lowercase() {
        Some((ch as u8 - b'a') as usize)
    } else {
        None
    }
}

/// 侧信道 taps 与编码的对齐（`CorrectionPriors::TapsFor`）：组合编码可能与
/// tap 序列不完全一致（上屏后残留、反查、T9 等），取尾部 `code.len()` 个，
/// 按位置逐个判定——字母一致才用它的落点，不一致则该位置标记为「无几何
/// 证据」（off=0、has_offset=false），仍允许语言项驱动救回；至少一半位置
/// 对得上才采用，避免彻底错位时拿别人的落点乱打分。
pub fn align_taps(taps: &[TapInfo], code: &str) -> Option<Vec<TapInfo>> {
    let n = code.len();
    if n == 0 || taps.len() < n {
        return None;
    }
    let mut out: Vec<TapInfo> = taps[taps.len() - n..].to_vec();
    let mut matched = 0;
    for (i, tap) in out.iter_mut().enumerate() {
        if tap.letter == code.as_bytes()[i] as char {
            matched += 1;
        } else {
            tap.has_offset = false;
        }
    }
    if matched * 2 < n {
        return None;
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geometry::FreqTable;

    fn freq_with_mass(code: &str, mass: f32) -> FreqTable {
        let mut bytes = Vec::new();
        bytes.extend_from_slice(b"WFQ3");
        let name = b"test";
        bytes.push(name.len() as u8);
        bytes.extend_from_slice(name);
        bytes.extend_from_slice(&0u32.to_le_bytes());
        bytes.extend_from_slice(&1u32.to_le_bytes());
        bytes.push(code.len() as u8);
        bytes.extend_from_slice(code.as_bytes());
        bytes.extend_from_slice(&mass.to_le_bytes());
        let mut table = FreqTable::new();
        assert!(table.parse(&bytes));
        table
    }

    #[test]
    fn freq_turns_empty_prefix_into_empty_state() {
        let freq = freq_with_mass("zz", 0.0);
        let scorer = CorrectionScorer::new(CorrectionConfig::default(), Some(&freq), "test");
        let lookup = CodeLookup {
            lang_weight: -6.0,
            state: CodeState::Prefix,
            best_quality_weight: 0.0,
            entries: Vec::new(),
        };
        let adjusted = scorer.adjust_lookup("ni", lookup);
        assert_eq!(adjusted.state, CodeState::Empty);
        assert_eq!(adjusted.lang_weight, -30.0);
    }

    #[test]
    fn freq_mass_sets_prefix_language_weight() {
        let freq = freq_with_mass("ni", 2.5);
        let scorer = CorrectionScorer::new(CorrectionConfig::default(), Some(&freq), "test");
        let lookup = CodeLookup {
            lang_weight: -6.0,
            state: CodeState::Prefix,
            best_quality_weight: 0.0,
            entries: Vec::new(),
        };
        let adjusted = scorer.adjust_lookup("ni", lookup);
        assert_eq!(adjusted.state, CodeState::Prefix);
        assert_eq!(adjusted.lang_weight, 2.5);
    }

    fn tap(letter: char, off_x: f32) -> TapInfo {
        TapInfo {
            letter,
            off_x,
            off_y: 0.0,
            has_offset: true,
        }
    }

    #[test]
    fn align_taps_takes_tail_and_marks_mismatched_positions() {
        let taps = vec![tap('x', 0.1), tap('n', 0.2), tap('i', 0.885)];
        let aligned = align_taps(&taps, "ni").unwrap_or_default();
        assert_eq!(aligned.len(), 2);
        assert_eq!(aligned[0].letter, 'n');
        assert!(aligned[0].has_offset);
        assert_eq!(aligned[1].off_x, 0.885);
        // 字母不一致的位置保留但标记无几何证据
        let mixed = align_taps(&[tap('q', 0.5), tap('i', 0.3)], "ni").unwrap_or_default();
        assert_eq!(mixed.len(), 2);
        assert!(!mixed[0].has_offset);
        assert!(mixed[1].has_offset);
    }

    #[test]
    fn align_taps_requires_tail_length_and_half_match() {
        // taps 少于编码长度：不猜
        assert!(align_taps(&[tap('n', 0.0)], "ni").is_none());
        // 一半以上位置不符：整体放弃
        assert!(align_taps(&[tap('q', 0.0), tap('w', 0.0)], "ni").is_none());
        // 尾部 2 个中恰好 1 个相符（matched*2 >= n）仍采用
        let half = align_taps(&[tap('x', 0.0), tap('n', 0.0), tap('q', 0.0)], "ni");
        let half = half.unwrap_or_default();
        assert_eq!(half.len(), 2);
        assert!(half[0].has_offset);
        assert!(!half[1].has_offset);
        // 空编码
        assert!(align_taps(&[tap('n', 0.0)], "").is_none());
    }
}
