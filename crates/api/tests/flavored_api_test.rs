//! 移植自 `librime/test/flavored_api_test.cc` 的 session 部分。

use api::XimeApi;

#[test]
fn get_context() {
    let mut api = XimeApi::new();
    let session = api.create_session();
    assert_ne!(session, 0);
    let context = api.get_context(session).expect("context");
    assert!(context.candidates.is_empty());
    let status = api.get_status(session).expect("status");
    assert!(!status.is_composing);
    assert!(api.destroy_session(session));
}
