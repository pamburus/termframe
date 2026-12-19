use std::path::Path;

use super::{CacheMiddleware, cache_key};

#[test]
fn rejects_invalid_uri_before_fetching() {
    let cache = CacheMiddleware::new(Path::new("unused-cache"));
    assert!(matches!(
        cache.get_or_fetch("https://[", || panic!("invalid URI must fail before fetch")),
        Err(ureq::Error::Http(_))
    ));
}

#[test]
fn cache_key_discards_uri_fragment() {
    assert_eq!(
        cache_key("https://example.test/font#preview").unwrap(),
        "https://example.test/font"
    );
}
