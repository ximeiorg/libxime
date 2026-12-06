use plugin_correction::geometry::{
    FreqTable, KEY_CENTERS, NeighborTable, TapDir, delta_of, dir_of, same_row,
};

#[test]
fn key_geometry_neighbors() {
    assert_eq!(KEY_CENTERS.len(), 26);
    assert!(same_row(0, 3)); // a, d
    assert!(!same_row(0, 4)); // a, e
    let table = NeighborTable::instance();
    assert!(table.neighbors(0).contains(&22)); // a -> w
    let delta = delta_of(0, 18);
    assert!(delta.dx > 0.0);
    assert_eq!(dir_of(0, 18), TapDir::Horiz);
}

#[test]
fn reads_wfq3_table() {
    let mut bytes = Vec::new();
    bytes.extend_from_slice(b"WFQ3");
    bytes.push(4);
    bytes.extend_from_slice(b"wubi");
    bytes.extend_from_slice(&2u32.to_le_bytes());
    for (code, value) in [("a", 1.0f32), ("ab", 2.5f32)] {
        bytes.push(code.len() as u8);
        bytes.extend_from_slice(code.as_bytes());
        bytes.extend_from_slice(&value.to_le_bytes());
    }
    bytes.extend_from_slice(&1u32.to_le_bytes());
    bytes.push(1);
    bytes.extend_from_slice(b"a");
    bytes.extend_from_slice(&3.0f32.to_le_bytes());
    let mut table = FreqTable::new();
    assert!(table.parse(&bytes));
    assert_eq!(table.name(), "wubi");
    assert_eq!(table.freq("a"), 1.0);
    assert_eq!(table.mass("a"), 3.0);
    assert_eq!(table.lang_score("a"), 1.0);
    assert_eq!(table.lang_score("b"), 0.0);
}

#[test]
fn correction_scorer_generates_nearby_letter_candidate() {
    use plugin_correction::scoring::{
        CodeLookup, CodeState, CorrectionConfig, CorrectionLookup, CorrectionScorer, LookupEntry,
        TapInfo,
    };

    struct Fake;
    impl CorrectionLookup for Fake {
        fn lookup(&self, code: &str) -> CodeLookup {
            if code == "ba" {
                CodeLookup {
                    lang_weight: 5.0,
                    state: CodeState::Word,
                    best_quality_weight: 5.0,
                    entries: vec![LookupEntry {
                        text: "把".into(),
                        weight: 5.0,
                    }],
                }
            } else {
                CodeLookup::default()
            }
        }
    }
    let config = CorrectionConfig {
        enable: true,
        margin: 0.0,
        ..CorrectionConfig::default()
    };
    let scorer = CorrectionScorer::new(config, None, "");
    let taps = vec![
        TapInfo {
            letter: 'v',
            off_x: 0.6,
            off_y: 0.0,
            has_offset: true,
        },
        TapInfo {
            letter: 'a',
            off_x: 0.0,
            off_y: 0.0,
            has_offset: true,
        },
    ];
    let hits = scorer.correct(&Fake, "va", &taps);
    assert!(hits.iter().any(|hit| hit.code == "ba" && hit.text == "把"));
}

#[test]
fn mnn_channel_missing_shim_is_soft_failure() {
    assert!(!plugin_correction::channel::probe(
        "/nonexistent/channel.mnn"
    ));
}

#[test]
fn use_mlp_without_model_falls_back_to_geometry() {
    use plugin_correction::scoring::{
        CodeLookup, CodeState, CorrectionConfig, CorrectionLookup, CorrectionScorer, LookupEntry,
        TapInfo,
    };

    struct Fake;
    impl CorrectionLookup for Fake {
        fn lookup(&self, code: &str) -> CodeLookup {
            if code == "ba" {
                CodeLookup {
                    lang_weight: 5.0,
                    state: CodeState::Word,
                    best_quality_weight: 5.0,
                    entries: vec![LookupEntry {
                        text: "把".into(),
                        weight: 5.0,
                    }],
                }
            } else {
                CodeLookup::default()
            }
        }
    }
    let config = CorrectionConfig {
        enable: true,
        use_mlp: true,
        margin: 0.0,
        ..CorrectionConfig::default()
    };
    let scorer = CorrectionScorer::new(config, None, "");
    let taps = vec![
        TapInfo {
            letter: 'v',
            off_x: 0.6,
            off_y: 0.0,
            has_offset: true,
        },
        TapInfo {
            letter: 'a',
            off_x: 0.0,
            off_y: 0.0,
            has_offset: true,
        },
    ];
    assert!(
        scorer
            .correct(&Fake, "va", &taps)
            .iter()
            .any(|hit| hit.text == "把")
    );
}

#[cfg(unix)]
#[test]
fn channel_predicts_with_fake_shim() {
    let dir = std::env::temp_dir().join(format!("xime-channel-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let source = dir.join("shim.c");
    std::fs::write(
        &source,
        r#"
int xime_channel_load(const char* path) { return path ? 1 : 0; }
int xime_channel_predict(const float* taps, int n, float* probs, int cap) {
  (void)taps;
  if (cap < n * 26) return 0;
  for (int i = 0; i < n * 26; ++i) probs[i] = 1.0f / 26.0f;
  return 1;
}
"#,
    )
    .unwrap();
    let library = dir.join(if cfg!(target_os = "macos") {
        "libfake.dylib"
    } else {
        "libfake.so"
    });
    let output = std::process::Command::new("cc")
        .args(["-shared", "-fPIC", "-o"])
        .arg(&library)
        .arg(&source)
        .output()
        .unwrap();
    if !output.status.success() {
        eprintln!(
            "skip fake shim: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        return;
    }
    let model = plugin_correction::channel::ChannelModel::open_with_library(
        library.to_str().unwrap(),
        "/fake/model.mnn",
    )
    .expect("fake shim should load");
    let probs = model.predict(&[0.0f32; 28]).unwrap();
    assert_eq!(probs.len(), 26);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
#[ignore = "requires XIME_WUBI_FREQ pointing at wubi_freq.bin"]
fn real_wubi_freq_table_loads() {
    let Some(path) = std::env::var_os("XIME_WUBI_FREQ") else {
        return;
    };
    let mut table = plugin_correction::geometry::FreqTable::new();
    assert!(table.load(path));
    assert!(!table.name().is_empty());
    assert!(table.freq("a").is_finite());
}

#[cfg(unix)]
#[test]
fn use_mlp_channel_changes_geometry_score() {
    use plugin_correction::scoring::{
        CodeLookup, CodeState, CorrectionConfig, CorrectionLookup, CorrectionScorer, LookupEntry,
        TapInfo,
    };

    struct Fake;
    impl CorrectionLookup for Fake {
        fn lookup(&self, code: &str) -> CodeLookup {
            if code == "ba" {
                CodeLookup {
                    lang_weight: 0.0,
                    state: CodeState::Word,
                    best_quality_weight: 0.0,
                    entries: vec![LookupEntry {
                        text: "把".into(),
                        weight: 0.0,
                    }],
                }
            } else {
                CodeLookup {
                    lang_weight: 0.0,
                    state: CodeState::Empty,
                    best_quality_weight: 0.0,
                    entries: Vec::new(),
                }
            }
        }
    }

    let dir = std::env::temp_dir().join(format!("xime-mlp-score-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let source = dir.join("shim.c");
    std::fs::write(
        &source,
        r#"
int xime_channel_load(const char* path) { return path ? 1 : 0; }
int xime_channel_predict(const float* taps, int n, float* probs, int cap) {
  (void)taps;
  if (cap < n * 26) return 0;
  for (int i = 0; i < n * 26; ++i) probs[i] = 1.0f / 26.0f;
  for (int row = 0; row < n; ++row) probs[row * 26] = 0.9f;
  return 1;
}
"#,
    )
    .unwrap();
    let library = dir.join(if cfg!(target_os = "macos") {
        "libfake.dylib"
    } else {
        "libfake.so"
    });
    let output = std::process::Command::new("cc")
        .args(["-shared", "-fPIC", "-o"])
        .arg(&library)
        .arg(&source)
        .output()
        .unwrap();
    if !output.status.success() {
        return;
    }
    let channel = plugin_correction::channel::ChannelModel::open_with_library(
        library.to_str().unwrap(),
        "model",
    )
    .unwrap();
    let config = CorrectionConfig {
        enable: true,
        use_mlp: true,
        margin: 1.0,
        ..CorrectionConfig::default()
    };
    let scorer = CorrectionScorer::new(config, None, "").with_channel(Some(&channel));
    let taps = vec![
        TapInfo {
            letter: 'v',
            off_x: 0.0,
            off_y: 0.0,
            has_offset: true,
        },
        TapInfo {
            letter: 'a',
            off_x: 0.0,
            off_y: 0.0,
            has_offset: true,
        },
    ];
    assert!(
        scorer
            .correct(&Fake, "va", &taps)
            .iter()
            .any(|hit| hit.text == "把")
    );
    let _ = std::fs::remove_dir_all(dir);
}
