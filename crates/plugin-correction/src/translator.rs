//! Dictionary-backed correction translator adapter.

use std::collections::BTreeSet;
use std::sync::Arc;

use algo::syllabifier::Syllabifier;
use dict::dictionary::Dictionary;
use dict::user_dictionary::UserDictionary;
use engine::candidate::SimpleCandidate;
use engine::segmentation::Segmentation;
use engine::syllable::SyllableGraph;
use engine::translation::{FifoTranslation, Translation};
use engine::translator::Translator;

use crate::channel::ChannelModel;
use crate::geometry::FreqTable;
use crate::scoring::{
    CodeLookup, CodeState, CorrectionConfig, CorrectionLookup, CorrectionScorer, LookupEntry,
    TapInfo, align_taps,
};

pub struct DictionaryLookup<'a> {
    pub dictionary: &'a Dictionary,
    pub user_dict: Option<&'a UserDictionary>,
    pub user_entries: usize,
    pub use_user_dict: bool,
    pub blacklist: Option<&'a BTreeSet<String>>,
}

impl CorrectionLookup for DictionaryLookup<'_> {
    fn lookup(&self, code: &str) -> CodeLookup {
        let mut entries = Vec::new();
        let mut lang = -30.0f32;
        let mut best = 0.0f64;
        let mut state = CodeState::Empty;
        if self.use_user_dict
            && let Some(user_dict) = self.user_dict
        {
            let words = user_dict.lookup_words(code, false);
            for entry in words.iter().take(self.user_entries) {
                if entry.text.is_empty() {
                    continue;
                }
                lang = lang.max(entry.weight as f32 + 0.5);
                best = best.max(entry.weight + 0.5);
                state = CodeState::Word;
                entries.push(LookupEntry {
                    text: entry.text.clone(),
                    weight: entry.weight,
                });
            }
        }
        // `LookupExactCode`：完整码必须走 Syllabifier + LookupAll 的
        // 完整匹配桶；`LookupWords(exact)` 对拼音多音节码永远查不到。
        let mut syllabifier = Syllabifier::new("");
        let mut graph = SyllableGraph::default();
        let farthest = syllabifier.build_syllable_graph(code, self.dictionary.prism(), &mut graph);
        if farthest >= code.len() {
            state = CodeState::Prefix;
            lang = lang.max(0.0);
            if let Some(full) = self
                .dictionary
                .lookup(&graph, 0, self.blacklist)
                .and_then(|buckets| buckets.get(&(code.len() as i32)).cloned())
            {
                for entry in full.iter().take(self.user_entries) {
                    if entry.text.is_empty() {
                        continue;
                    }
                    // DictEntryIterator 的 weight = 表层词频 − log(1e8) + credibility
                    // （log 域）；还原偏移后才是语言分。
                    let raw = entry.weight + dict::dictionary::LOG_WEIGHT_OFFSET;
                    let weight = if raw > -30.0 { raw as f32 } else { 0.0 };
                    lang = lang.max(weight);
                    best = best.max(entry.weight);
                    state = CodeState::Word;
                    entries.push(LookupEntry {
                        text: entry.text.clone(),
                        weight: entry.weight,
                    });
                }
            }
        }
        CodeLookup {
            lang_weight: lang,
            state,
            best_quality_weight: best,
            entries,
        }
    }
}

pub struct CorrectionTranslator {
    dictionary: Arc<Dictionary>,
    user_dict: Option<UserDictionary>,
    config: CorrectionConfig,
    freq: Option<FreqTable>,
    dict_name: String,
    taps: Vec<TapInfo>,
    channel: Option<ChannelModel>,
    user_dict_disabled: bool,
    tags: Vec<String>,
    /// 宿主侧信道开关（C++ `CorrectionPriors::enabled()`）：与 schema 的
    /// `correction/enable` 相互独立，两者均为真纠错才生效。
    priors_enabled: bool,
}

impl CorrectionTranslator {
    pub fn new(
        dictionary: Arc<Dictionary>,
        user_dict: Option<UserDictionary>,
        config: CorrectionConfig,
        freq: Option<FreqTable>,
        dict_name: impl Into<String>,
    ) -> Self {
        Self {
            dictionary,
            user_dict,
            config,
            freq,
            dict_name: dict_name.into(),
            taps: Vec::new(),
            channel: None,
            user_dict_disabled: false,
            tags: vec!["abc".to_string()],
            priors_enabled: false,
        }
    }

    pub fn with_channel(mut self, channel: Option<ChannelModel>) -> Self {
        self.channel = channel;
        self
    }

    pub fn set_taps(&mut self, taps: Vec<TapInfo>) {
        self.taps = taps;
    }

    pub fn config_mut(&mut self) -> &mut CorrectionConfig {
        &mut self.config
    }

    /// 宿主侧信道开关（C++ `CorrectionPriors::SetEnabled`），不覆盖 schema 配置。
    pub fn set_enabled(&mut self, enabled: bool) {
        self.priors_enabled = enabled;
    }

    pub fn set_user_dict_disabled(&mut self, disabled: bool) {
        self.user_dict_disabled = disabled;
    }

    pub fn set_tags(&mut self, tags: Vec<String>) {
        if !tags.is_empty() {
            self.tags = tags;
        }
    }

    pub fn set_channel_params(&mut self, sigma_x: f32, sigma_y: f32) {
        if sigma_x > 0.0 {
            self.config.sigma_x = sigma_x;
        }
        if sigma_y > 0.0 {
            self.config.sigma_y = sigma_y;
        }
    }
}

impl Translator for CorrectionTranslator {
    fn translate(
        &mut self,
        input: &str,
        segmentation: &Segmentation,
    ) -> Option<Box<dyn Translation>> {
        if !self.config.enable || !self.priors_enabled {
            return None;
        }
        if !segmentation.segments().is_empty()
            && !segmentation.segments().iter().any(|segment| {
                segment.has_any_tag_in(&self.tags.iter().map(String::as_str).collect::<Vec<_>>())
            })
        {
            return None;
        }
        let taps = align_taps(&self.taps, input)?;
        let lookup = DictionaryLookup {
            dictionary: &self.dictionary,
            user_dict: self.user_dict.as_ref(),
            user_entries: 2,
            use_user_dict: !self.user_dict_disabled,
            blacklist: None,
        };
        let scorer =
            CorrectionScorer::new(self.config.clone(), self.freq.as_ref(), &self.dict_name);
        let hits = scorer.correct(&lookup, input, &taps);
        if hits.is_empty() {
            return None;
        }
        let segment = segmentation.segments().first();
        let (start, end) = segment
            .map(|segment| (segment.start, segment.end))
            .unwrap_or((0, input.len()));
        let mut translation = FifoTranslation::new();
        for hit in hits {
            let candidate = SimpleCandidate::new("correction", start, end, hit.text)
                .with_comment("纠错")
                .with_quality(hit.quality);
            translation.append(Arc::new(candidate));
        }
        Some(Box::new(translation))
    }
}
