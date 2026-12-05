use ureq::{
    Agent, Body, SendBody,
    http::{Request, Response},
    middleware::MiddlewareNext,
};

use super::CacheMiddleware;

#[test]
fn caches_successful_fetches_under_the_original_request_uri() {
    let dir = std::env::temp_dir().join(format!("termframe-http-cache-{}", std::process::id()));
    let url = "https://example.test/font";

    let agent = Agent::config_builder()
        .middleware(CacheMiddleware::new(&dir))
        .middleware(|request: Request<SendBody>, _: MiddlewareNext| {
            assert_eq!(request.uri(), "https://example.test/font");
            Ok(Response::new(Body::builder().data(b"font data")))
        })
        .build()
        .new_agent();

    let mut response = agent.get(url).call().unwrap();
    assert_eq!(response.body_mut().read_to_vec().unwrap(), b"font data");
    let cache = CacheMiddleware::new(&dir);
    let mut hit = cache
        .get_or_fetch("https://example.test/font#preview", || {
            panic!("expected a cache hit")
        })
        .unwrap();
    assert_eq!(hit.body_mut().read_to_vec().unwrap(), b"font data");
    assert!(matches!(
        cache.get_or_fetch("https://[", || panic!("invalid URI must fail before fetch")),
        Err(ureq::Error::Http(_))
    ));
    std::fs::remove_dir_all(dir).unwrap();
}
