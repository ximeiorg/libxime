//! 编译第三方 `.dict.yaml` 为 Table/Prism，用于真实方案验收。
//! 用法：cargo run -p dict --example compile_dict -- <dict.yaml> [out_dir]

use std::path::PathBuf;
use std::time::Instant;

use dict::dictionary::DictCompiler;

fn main() {
    let path = std::env::args()
        .nth(1)
        .expect("usage: <dict.yaml> [out_dir]");
    let out = PathBuf::from(
        std::env::args()
            .nth(2)
            .unwrap_or_else(|| std::env::temp_dir().to_string_lossy().to_string()),
    );
    let stem = PathBuf::from(&path)
        .file_stem()
        .unwrap()
        .to_string_lossy()
        .to_string();
    let table = out.join(format!("{stem}.table.bin"));
    let prism = out.join(format!("{stem}.prism.bin"));
    let start = Instant::now();
    match DictCompiler::compile(&[&path], &table, &prism) {
        Ok(()) => {
            let table_size = std::fs::metadata(&table).map(|m| m.len()).unwrap_or(0);
            let prism_size = std::fs::metadata(&prism).map(|m| m.len()).unwrap_or(0);
            println!(
                "OK {stem}: {:.2}s table={}B prism={}B",
                start.elapsed().as_secs_f64(),
                table_size,
                prism_size
            );
        }
        Err(error) => {
            println!("FAIL {stem}: {error}");
            std::process::exit(1);
        }
    }
}
