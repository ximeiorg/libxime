//! W4.9：Rust 编译产物与 C++ 参考实现的交叉读写测试。
//!
//! 需要本地构建的参考 oracle（`tools/oracle/build/rime_oracle`）；不存在时跳过。

use std::path::{Path, PathBuf};
use std::process::Command;

use dict::dictionary::DictCompiler;
use dict::user_db::LevelDbUserDb;
use dict::user_dictionary::UserDictionary;

const SCHEMA: &str = r#"# Rime schema
schema:
  schema_id: minimal
  name: 最小脚本方案
  version: "1"
switches:
  - name: ascii_mode
    reset: 0
    states: [中文, 英文]
  - name: full_shape
    states: [半角, 全角]
  - name: ascii_punct
    reset: 0
    states: [中文标点, 英文标点]
engine:
  processors:
    - ascii_composer
    - recognizer
    - key_binder
    - speller
    - punctuator
    - selector
    - navigator
    - express_editor
  segmentors:
    - ascii_segmentor
    - matcher
    - abc_segmentor
    - punct_segmentor
    - fallback_segmentor
  translators:
    - punct_translator
    - script_translator
  filters:
    - uniquifier
speller:
  alphabet: zyxwvutsrqponmlkjihgfedcba
  delimiter: " '"
translator:
  dictionary: test
  enable_user_dict: true
  enable_sentence: true
menu:
  page_size: 5
"#;

const PACK_SCHEMA: &str = r#"schema:
  schema_id: minimal_pack
  name: 最小扩展包方案
  version: "1"
engine:
  processors:
    - speller
    - selector
    - express_editor
  segmentors:
    - abc_segmentor
  translators:
    - table_translator
speller:
  alphabet: zyxwvutsrqponmlkjihgfedcba
  delimiter: " '"
translator:
  dictionary: test
  packs:
    - pack
menu:
  page_size: 5
"#;

const CORRECTION_SCHEMA: &str = r#"schema:
  schema_id: minimal_correction
  name: 纠错插件最小方案
  version: "1"
engine:
  processors:
    - ascii_composer
    - recognizer
    - key_binder
    - speller
    - punctuator
    - selector
    - navigator
    - express_editor
  segmentors:
    - abc_segmentor
  translators:
    - correction_translator
translator:
  dictionary: test
correction:
  enable: true
  margin: 0.0
  min_frac_word: 0.0
  min_frac_prefix: 0.0
  max_candidates: 5
menu:
  page_size: 5
"#;

fn oracle_binary() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("XIME_ORACLE_BIN") {
        let path = PathBuf::from(path);
        return path.is_file().then_some(path);
    }
    let path =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tools/oracle/build/rime_oracle");
    path.is_file().then_some(path)
}

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("xime-w4-cross-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("build")).unwrap();
    dir
}

fn write_fixture(dir: &Path) {
    let default_yaml = "config_version: '1'\nschema_list:\n  - schema: minimal\n  - schema: minimal_pack\n  - schema: minimal_correction\n";
    std::fs::write(dir.join("default.yaml"), default_yaml).unwrap();
    std::fs::write(dir.join("build/default.yaml"), default_yaml).unwrap();
    for (name, content) in [
        ("minimal.schema.yaml", SCHEMA),
        ("minimal_pack.schema.yaml", PACK_SCHEMA),
        ("minimal_correction.schema.yaml", CORRECTION_SCHEMA),
    ] {
        std::fs::write(dir.join(name), content).unwrap();
        std::fs::write(dir.join("build").join(name), content).unwrap();
    }
    std::fs::write(dir.join("vocab.txt"), "甲乙\t100\n丙\t80\n").unwrap();
    let dict = dir.join("test.dict.yaml");
    std::fs::write(
        &dict,
        "---\nname: test\nversion: \"1\"\nuse_preset_vocabulary: true\nvocabulary: vocab\nsort: original\nencoder:\n  rules:\n    - length_equal: 2\n      formula: AaBa\n...\n甲\ta\t10\n乙\tb\t10\n丙\tc\t50%\n丁\td\t20\n你\tni\t100\n诺\tno\t80\n",
    )
    .unwrap();
    let pack = dir.join("pack.dict.yaml");
    std::fs::write(
        &pack,
        "---\nname: pack\nversion: \"1\"\nsort: original\n...\n丙丁\tc d\t10\n",
    )
    .unwrap();
    let table = dir.join("build/test.table.bin");
    let prism = dir.join("build/test.prism.bin");
    DictCompiler::compile(&[&dict], &table, &prism).unwrap();
    let dictionary = dict::Dictionary::open(&table, &prism).unwrap();
    let syllabary: Vec<String> = (0..dictionary.table().num_syllables())
        .map(|id| dictionary.table().get_syllable_by_id(id as i32))
        .collect();
    DictCompiler::compile_pack(
        &[pack.as_path()],
        &dir.join("build/pack.table.bin"),
        &syllabary,
    )
    .unwrap();
}

fn run_oracle(bin: &Path, args: &[&str], dir: &Path) -> String {
    let output = Command::new(bin)
        .args(args)
        .current_dir(dir)
        .output()
        .expect("run oracle");
    assert!(
        output.status.success(),
        "oracle failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).to_string()
}

#[test]
fn rust_artifacts_load_in_cpp_and_userdb_roundtrips() {
    let Some(oracle) = oracle_binary() else {
        eprintln!("skipped: C++ oracle not built");
        return;
    };
    let dir = temp_dir("main");
    write_fixture(&dir);

    // Rust 预写用户词（C++ 读取并查询）。
    let mut user = UserDictionary::new();
    user.add_raw("ni \t倪", "c=100 d=1 t=1");
    let mut db = LevelDbUserDb::new(dir.join("test.userdb"))
        .with_name("test")
        .with_user_id("rust-user");
    assert!(db.open());
    assert!(user.sync_to_leveldb(&mut db));
    db.close();

    // C++ 加载 Rust 编译的 table/prism/reverse 与用户库。
    let out = run_oracle(
        &oracle,
        &["smoke", dir.to_str().unwrap(), "minimal", "n", "i"],
        &dir,
    );
    assert!(
        out.contains("\"倪\""),
        "C++ 未读到 Rust 写入的用户词: {out}"
    );
    assert!(out.contains("\"你\""), "C++ 未加载 Rust 编译的词典: {out}");

    // preset + 规则编码 + 百分比权重：甲乙来自 vocab 预设，编码为 ab。
    let out = run_oracle(
        &oracle,
        &["smoke", dir.to_str().unwrap(), "minimal", "a", "b"],
        &dir,
    );
    assert!(
        out.contains("甲乙"),
        "C++ 未加载 preset/规则编码词条: {out}"
    );
    // 百分比权重词条（丙 = 50% * preset 80）在 C++ 可查询。
    let out = run_oracle(
        &oracle,
        &["smoke", dir.to_str().unwrap(), "minimal", "c"],
        &dir,
    );
    assert!(out.contains("丙"), "C++ 未加载百分比权重词条: {out}");

    // 扩展包由 Rust 编译，C++ 读取。
    let out = run_oracle(
        &oracle,
        &["smoke", dir.to_str().unwrap(), "minimal_pack", "c", "d"],
        &dir,
    );
    assert!(out.contains("丙丁"), "C++ 未读到 Rust 编译的 pack: {out}");

    // 纠错插件在 Rust 产物上运行（C++ 侧 taps 侧信道）。
    let cases = dir.join("cases.json");
    std::fs::write(
        &cases,
        r#"[{"name":"cross-correction","schema":"minimal_correction","keys":["n","i"],"correction_taps":[{"letter":"n","off_x":0.0,"off_y":0.0,"has_offset":true},{"letter":"i","off_x":0.885,"off_y":0.0,"has_offset":true}],"reset_user":true}]"#,
    )
    .unwrap();
    let trace = dir.join("trace.jsonl");
    let output = Command::new(&oracle)
        .args(["run", cases.to_str().unwrap(), dir.to_str().unwrap()])
        .env("XIME_ORACLE_TRACE_OUT", &trace)
        .output()
        .expect("run oracle");
    assert!(
        output.status.success(),
        "oracle run failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let trace_text = std::fs::read_to_string(&trace).unwrap();
    assert!(
        trace_text.contains("诺") || trace_text.contains("纠错"),
        "C++ 纠错插件未产出候选: {trace_text}"
    );

    // C++ 提交学习后写用户库，Rust 再读取。
    let out = run_oracle(
        &oracle,
        &["smoke", dir.to_str().unwrap(), "minimal", "a", "b", "space"],
        &dir,
    );
    assert!(out.contains("甲乙"), "{out}");
    let mut db = LevelDbUserDb::new(dir.join("test.userdb")).with_name("test");
    assert!(db.open());
    let mut loaded = UserDictionary::new();
    let count = loaded.load_from_leveldb(&mut db);
    assert!(count > 0, "C++ 未写回用户库");
    db.close();

    // 损坏 CURRENT 后 Rust 侧修复读取 C++ 写出的 userdb（recovery 互操作）。
    std::fs::write(dir.join("test.userdb/CURRENT"), "MANIFEST-missing\n").unwrap();
    let mut db = LevelDbUserDb::new(dir.join("test.userdb")).with_name("test");
    assert!(db.open(), "Rust 未修复 C++ 写出的 userdb");
    assert!(
        db.query_all()
            .iter()
            .any(|(key, _)| !key.starts_with('\u{1}')),
        "修复后应保留条目"
    );
    db.close();

    // Rust 再写入/更新并让 C++ 再次读取（sync 互操作）。
    let mut user = UserDictionary::new();
    user.add_raw("ni \t倪", "c=100 d=1 t=1");
    let mut db = LevelDbUserDb::new(dir.join("test.userdb")).with_name("test");
    assert!(db.open());
    assert!(user.sync_to_leveldb(&mut db));
    db.close();
    let out = run_oracle(
        &oracle,
        &["smoke", dir.to_str().unwrap(), "minimal", "n", "i"],
        &dir,
    );
    assert!(out.contains("倪"), "Rust 同步后 C++ 再次读取失败: {out}");
    let _ = std::fs::remove_dir_all(dir);
}
