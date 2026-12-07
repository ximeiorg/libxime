use std::time::{Duration, Instant};

#[test]
#[ignore]
fn bench_commit() {
    let dir = std::path::PathBuf::from("/tmp/xime-qrepro");
    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "wubi86_pinyin"));

    let deadline = Instant::now() + Duration::from_secs(20);
    let mut keys = 0u32;
    let mut worst = Duration::ZERO;
    while Instant::now() < deadline {
        let t = Instant::now();
        api.process_key(id, 'f' as u32, 0);
        api.process_key(id, ' ' as u32, 0);
        let elapsed = t.elapsed();
        worst = worst.max(elapsed);
        keys += 2;
    }
    println!("按键 {keys} 次，最慢一次 {worst:?}");
}
