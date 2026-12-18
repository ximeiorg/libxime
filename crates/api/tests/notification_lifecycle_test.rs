//! W1.6 通知生命周期：property / delete 通知链路。
//!
//! 对齐 C++ `Context::set_property`（发 property_update 通知）与
//! `Context::DeleteCandidate`（发 delete 通知）。

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use api::XimeApi;

#[test]
fn set_property_writes_context_and_emits_notification() {
    let mut api = XimeApi::new();
    let id = api.create_session();

    let property_hits = Arc::new(AtomicUsize::new(0));
    let seen_name = Arc::new(std::sync::Mutex::new(String::new()));
    {
        let session = api.session(id).expect("session");
        let hits = Arc::clone(&property_hits);
        let name = Arc::clone(&seen_name);
        session
            .engine_mut()
            .context_mut()
            .connect_property(move |_ctx, property| {
                hits.fetch_add(1, Ordering::SeqCst);
                if let Ok(mut slot) = name.lock() {
                    *slot = property.to_string();
                }
            });
    }

    assert!(api.set_property(id, "customer", "acme"));
    assert_eq!(property_hits.load(Ordering::SeqCst), 1);
    assert_eq!(
        seen_name.lock().expect("name").as_str(),
        "customer",
        "property 通知必须带上属性名"
    );

    // 值写入会话 Context，可读回。
    assert_eq!(
        api.get_property(id, "customer").as_deref(),
        Some("acme"),
        "property 必须落到会话 Context"
    );

    // 未知会话不报错、不写全局。
    assert!(!api.set_property(id + 9999, "customer", "other"));
}

#[test]
fn get_property_returns_none_for_unknown_property() {
    let mut api = XimeApi::new();
    let id = api.create_session();
    assert!(api.set_property(id, "customer", "acme"));
    assert_eq!(api.get_property(id, "customer").as_deref(), Some("acme"));
    assert_eq!(api.get_property(id, "missing"), None);
}

#[test]
fn delete_candidate_emits_delete_notification() {
    let mut api = XimeApi::new();
    let id = api.create_session();
    for text in ["甲", "乙"] {
        api.add_candidate(id, text);
    }

    let delete_hits = Arc::new(AtomicUsize::new(0));
    {
        let session = api.session(id).expect("session");
        let hits = Arc::clone(&delete_hits);
        session
            .engine_mut()
            .context_mut()
            .connect_delete(move |_ctx| {
                hits.fetch_add(1, Ordering::SeqCst);
            });
    }

    // 没有候选时删除不成立，也不该发通知。
    assert!(!api.delete_candidate(id, 9));
    assert_eq!(delete_hits.load(Ordering::SeqCst), 0);

    // 删除成功才发 delete 通知（同 C++ `Context::DeleteCandidate`）。
    assert!(api.delete_candidate(id, 0));
    assert_eq!(delete_hits.load(Ordering::SeqCst), 1);
}
