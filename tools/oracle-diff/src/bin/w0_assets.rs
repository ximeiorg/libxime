//! 生成 W0.4 合成夹具用到的二进制资源（grammar / predict）。
//!
//! 用法：w0-build-assets <out_dir>

use std::path::PathBuf;

fn build_predict_db(dir: &std::path::Path, key: &str, text: &str) -> std::io::Result<()> {
    let mut strings = storage::string_table::StringTableBuilder::new();
    strings.add(text, 1.0);
    let ids = strings.build();
    let value_image = strings.dump();
    let key_offset = 64usize;
    let trie = storage::darts::DartsBuilder::build(&[(key.as_bytes().to_vec(), 0)])
        .map_err(std::io::Error::other)?;
    let value_offset = key_offset + trie.len();
    let candidates_offset = value_offset + value_image.len();
    let trie =
        storage::darts::DartsBuilder::build(&[(key.as_bytes().to_vec(), candidates_offset as i32)])
            .map_err(std::io::Error::other)?;
    let mut bytes = vec![0u8; 64];
    bytes[.."Rime::Predict/1.0".len()].copy_from_slice(b"Rime::Predict/1.0");
    bytes[36..40].copy_from_slice(&((key_offset as i32 - 36) as u32).to_le_bytes());
    bytes[40..44].copy_from_slice(&((trie.len() / 4) as u32).to_le_bytes());
    bytes[44..48].copy_from_slice(&((value_offset as i32 - 44) as u32).to_le_bytes());
    bytes[48..52].copy_from_slice(&(value_image.len() as u32).to_le_bytes());
    bytes.extend_from_slice(&trie);
    bytes.extend_from_slice(&value_image);
    bytes.extend_from_slice(&1u32.to_le_bytes());
    bytes.extend_from_slice(&ids[0].to_le_bytes());
    bytes.extend_from_slice(&1.0f32.to_le_bytes());
    std::fs::write(dir.join("predict.db"), bytes)
}

fn main() {
    let Some(dir) = std::env::args().nth(1).map(PathBuf::from) else {
        eprintln!("usage: w0-build-assets <out_dir>");
        std::process::exit(2);
    };
    if let Err(error) = std::fs::create_dir_all(&dir) {
        eprintln!("mkdir {}: {error}", dir.display());
        std::process::exit(2);
    }
    let gram = [
        ("百度死了吧".to_string(), 6.0),
        ("你好世界".to_string(), 4.0),
        ("你好中国".to_string(), 1.0),
        ("世界你好".to_string(), 1.0),
    ];
    if let Err(error) = plugin_octagram::GramDbBuilder::save(dir.join("zh.gram"), &gram) {
        eprintln!("write zh.gram: {error}");
        std::process::exit(1);
    }
    if let Err(error) = build_predict_db(&dir, "你", "世界") {
        eprintln!("write predict.db: {error}");
        std::process::exit(1);
    }
}
