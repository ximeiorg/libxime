use std::time::{Duration, Instant};

#[test]
#[ignore]
fn bench_commit() {
    let dir = std::path::PathBuf::from("/tmp/xime-qrepro");
    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "wubi86_pinyin"));
    api.process_key(id, 'f' as u32, 0);
    api.process_key(id, ' ' as u32, 0);

    let deadline = Instant::now() + Duration::from_secs(20);
    let mut total = Duration::ZERO;
    let mut n = 0u32;
    while Instant::now() < deadline {
        let t = Instant::now();
        api.process_key(id, 'f' as u32, 0);
        total += t.elapsed();
        n += 1;
        api.process_key(id, ' ' as u32, 0);
    }
    println!("字母键 {} 次，平均 {:?}", n, total / n);
}
