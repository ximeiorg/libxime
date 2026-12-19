//! W1.7 increment 4：码表造句簇——前缀词条形态、`sentence_over_completion`
//! 插队、`enable_sentence` 对照、用户词前缀桶交错。

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use config::Config;
use dict::dictionary::DictCompiler;
use dict::translator::{ScriptTranslator, SharedResources};
use dict::user_dictionary::UserDictionary;
use engine::segmentation::{Segment, Segmentation};
use engine::translator::Translator;

static NEXT: AtomicUsize = AtomicUsize::new(0);

fn base_config() -> String {
    "speller:\n  delimiter: \" \"\ntranslator:\n  dictionary: test\n".to_string()
}

fn translator(extra: &str) -> ScriptTranslator {
    let seq = NEXT.fetch_add(1, Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!("xime-tbs-{}-{}", std::process::id(), seq));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("test.dict.yaml"),
        "---\nname: test\nversion: \"1\"\nsort: by_weight\n...\n\
         你\tni\t100\n好\thao\t90\n你好\tnihao\t80\n\
         世\tshi\t70\n界\tjie\t60\n世界\tshijie\t80\n\
         哈\tha\t50\n哦\to\t40\n",
    )
    .unwrap();
    let table = dir.join("test.table.bin");
    let prism = dir.join("test.prism.bin");
    DictCompiler::compile(&[&dir.join("test.dict.yaml")], &table, &prism).unwrap();
    let mut translator = ScriptTranslator::open_table(&table, &prism).unwrap();
    let config = Config::from_yaml_str(&(base_config() + extra)).unwrap();
    translator.configure(&config);
    translator
}

#[derive(Debug)]
struct Shot {
    text: String,
    kind: String,
    quality: f64,
    preedit: String,
    comment: String,
    end: usize,
}

fn shots(translator: &mut ScriptTranslator, input: &str) -> Vec<Shot> {
    let mut segmentation = Segmentation::new();
    segmentation
        .segments_mut()
        .push(Segment::new(0, input.len()));
    let Some(mut translation) = Translator::translate(&mut *translator, input, &segmentation)
    else {
        return Vec::new();
    };
    let mut out = Vec::new();
    while let Some(candidate) = translation.peek() {
        out.push(Shot {
            text: candidate.text().to_string(),
            kind: candidate.candidate_type().to_string(),
            quality: candidate.quality(),
            preedit: candidate.preedit(),
            comment: candidate.comment().to_string(),
            end: candidate.end(),
        });
        translation.next();
    }
    out
}

#[test]
fn table_sentence_carries_prefix_entries() {
    // 整串无码表命中时造句，☯ 注释 + 按词界空格的
    // preedit；前缀词条按消费长度降序、quality 0、preedit 为格式化输入前缀。
    let mut translator = translator("");
    let shots = shots(&mut translator, "shijieni");
    assert_eq!(
        shots
            .iter()
            .map(|shot| (
                shot.text.as_str(),
                shot.kind.as_str(),
                shot.preedit.as_str(),
                shot.comment.as_str(),
                shot.end,
            ))
            .collect::<Vec<_>>(),
        vec![
            ("世界你", "sentence", "shijie ni", " \u{262f} ", 8),
            ("世界", "table", "shijie", "", 6),
            ("世", "table", "shi", "", 3),
        ],
        "{shots:?}"
    );
    assert!(
        shots.iter().all(|shot| shot.quality == 0.0),
        "句候选与前缀词条 quality 均为 0：{shots:?}"
    );
}

#[test]
fn sentence_over_completion_prepends() {
    // `sentence_over_completion` 时主翻译非空，句插到补全
    // 词前面而不是回退替换。
    let mut translator = translator("  sentence_over_completion: true\n");
    let shots = shots(&mut translator, "niha");
    assert_eq!(
        shots
            .iter()
            .map(|shot| (
                shot.text.as_str(),
                shot.kind.as_str(),
                shot.preedit.as_str(),
                shot.comment.as_str(),
                shot.end,
            ))
            .collect::<Vec<_>>(),
        vec![
            ("你哈", "sentence", "ni ha", " \u{262f} ", 4),
            ("你好", "completion", "niha", "~o", 4),
        ],
        "{shots:?}"
    );
    assert!(shots[1].quality < 0.0, "补全词带 -1 罚分：{shots:?}");
}

#[test]
fn sentence_disabled_keeps_completion() {
    let mut translator = translator("  enable_sentence: false\n");
    let shots = shots(&mut translator, "niha");
    assert_eq!(
        shots
            .iter()
            .map(|shot| (
                shot.text.as_str(),
                shot.kind.as_str(),
                shot.comment.as_str(),
            ))
            .collect::<Vec<_>>(),
        vec![("你好", "completion", "~o")],
        "{shots:?}"
    );
}

#[test]
fn user_prefix_bucket_precedes_table() {
    // 用户桶：学过的词进前缀词条（`user_table`），同长度用户词优先于码表词，
    // 同文本重复由 Distinct 收敛。
    let mut translator = translator("");
    let mut user = UserDictionary::new();
    assert!(user.add_raw("shijie \t世界", "c=1 d=1 t=1"));
    user.reload();
    let resources = Arc::new(SharedResources::new());
    resources.set_user_dict(&user);
    translator.set_resources(resources);
    let shots = shots(&mut translator, "shijieni");
    assert_eq!(
        shots
            .iter()
            .map(|shot| (shot.text.as_str(), shot.kind.as_str()))
            .collect::<Vec<_>>(),
        vec![
            ("世界你", "sentence"),
            ("世界", "user_table"),
            ("世", "table"),
        ],
        "{shots:?}"
    );
}

#[test]
fn user_phrase_participates_in_table_sentence_graph() {
    let seq = NEXT.fetch_add(1, Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!("xime-tug-{}-{}", std::process::id(), seq));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("test.dict.yaml"),
        "---\nname: test\nversion: \"1\"\nsort: by_weight\n...\n\
         你\tni\t100\n好\thao\t90\n吗\tma\t80\n",
    )
    .unwrap();
    let table = dir.join("test.table.bin");
    let prism = dir.join("test.prism.bin");
    DictCompiler::compile(&[&dir.join("test.dict.yaml")], &table, &prism).unwrap();
    let mut translator = ScriptTranslator::open_table(&table, &prism).unwrap();
    let config =
        Config::from_yaml_str("speller:\n  delimiter: \" \"\ntranslator:\n  dictionary: test\n")
            .unwrap();
    translator.configure(&config);
    assert_eq!(shots(&mut translator, "nihaoma")[0].text, "你好吗");

    let mut user = UserDictionary::new();
    user.set_syllabary(vec!["hao".to_string(), "ma".to_string(), "ni".to_string()]);
    assert!(user.add_raw("ni hao \t泥好", "c=20 d=1 t=1"));
    user.reload();
    let resources = Arc::new(SharedResources::new());
    resources.set_user_dict(&user);
    translator.set_resources(resources);
    assert_eq!(shots(&mut translator, "nihaoma")[0].text, "泥好吗");
}

#[test]
fn encoded_user_phrase_participates_in_table_sentence_graph() {
    let seq = NEXT.fetch_add(1, Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!("xime-tue-{}-{}", std::process::id(), seq));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("test.dict.yaml"),
        "---\nname: test\nversion: \"1\"\nsort: by_weight\n...\n\
         你\tni\t100\n好\thao\t90\n吗\tma\t80\n",
    )
    .unwrap();
    let table = dir.join("test.table.bin");
    let prism = dir.join("test.prism.bin");
    DictCompiler::compile(&[&dir.join("test.dict.yaml")], &table, &prism).unwrap();
    let mut translator = ScriptTranslator::open_table(&table, &prism).unwrap();
    let config = Config::from_yaml_str(
        "speller:\n  delimiter: \" \"\ntranslator:\n  dictionary: test\n  enable_encoder: true\n",
    )
    .unwrap();
    translator.configure(&config);
    let mut user = UserDictionary::new();
    user.set_syllabary(vec!["hao".to_string(), "ma".to_string(), "ni".to_string()]);
    assert!(user.add_raw("\u{7f}enc\u{1f}ni hao \t泥好", "c=20 d=1 t=1"));
    user.reload();
    let resources = Arc::new(SharedResources::new());
    resources.set_user_dict(&user);
    translator.set_resources(resources);
    assert_eq!(shots(&mut translator, "nihaoma")[0].text, "泥好吗");
}
