//! 扫描第三方方案目录，验证 prism/table/reverse 二进制可读。
//!
//! 用法：cargo run -p storage --example verify_third_party -- <dir>

use std::path::{Path, PathBuf};

use storage::prism::Prism;
use storage::reverse::ReverseDb;
use storage::table::Table;

fn walk(dir: &Path, files: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            walk(&path, files);
        } else {
            files.push(path);
        }
    }
}

fn main() {
    let dir = std::env::args().nth(1).expect("usage: <dir>");
    let mut files = Vec::new();
    walk(Path::new(&dir), &mut files);
    files.sort();
    let mut ok = 0;
    let mut failed = 0;
    for path in files {
        let name = path.file_name().unwrap().to_string_lossy().to_string();
        let result = if name.ends_with(".prism.bin") {
            std::fs::read(&path)
                .map_err(|e| e.to_string())
                .and_then(|data| {
                    Prism::from_bytes(&data)
                        .map(|prism| {
                            format!(
                                "prism syllables={} spellings={} max_key={}",
                                prism.num_syllables(),
                                prism.num_spellings(),
                                prism.max_key_length()
                            )
                        })
                        .map_err(|e| e.to_string())
                })
        } else if name.ends_with(".table.bin") {
            std::fs::read(&path)
                .map_err(|e| e.to_string())
                .and_then(|data| {
                    Table::from_bytes(data)
                        .map(|table| {
                            format!(
                                "table syllables={} entries={} checksum={:#x}",
                                table.num_syllables(),
                                table.num_entries(),
                                table.dict_file_checksum()
                            )
                        })
                        .map_err(|e| e.to_string())
                })
        } else if name.ends_with(".reverse.bin") {
            std::fs::read(&path)
                .map_err(|e| e.to_string())
                .and_then(|data| {
                    ReverseDb::from_bytes(&data)
                        .map(|db| format!("reverse checksum={:#x}", db.dict_file_checksum()))
                        .map_err(|e| e.to_string())
                })
        } else {
            continue;
        };
        match result {
            Ok(info) => {
                ok += 1;
                println!("OK   {name}: {info}");
            }
            Err(error) => {
                failed += 1;
                println!("FAIL {name}: {error}");
            }
        }
    }
    println!("--- ok={ok} failed={failed} ---");
    if failed > 0 {
        std::process::exit(1);
    }
}
