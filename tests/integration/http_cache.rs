use ureq::{
    Agent, Body, SendBody,
    http::{Request, Response},
    middleware::MiddlewareNext,
};

use termframe::{font::CachedDownloader, ureqmw::cache::CacheMiddleware};

#[test]
fn caches_successful_fetches_under_the_original_request_uri() {
    let dir = tempfile::tempdir().unwrap();
    let url = "https://example.test/font";

    let agent = Agent::config_builder()
        .middleware(CacheMiddleware::new(dir.path()))
        .middleware(|request: Request<SendBody>, _: MiddlewareNext| {
            assert_eq!(request.uri(), "https://example.test/font");
            Ok(Response::builder()
                .header("Content-Type", "font/woff2")
                .header("Cache-Control", "public, max-age=3600")
                .body(Body::builder().data(b"font data"))
                .unwrap())
        })
        .build()
        .new_agent();

    let mut response = agent.get(url).call().unwrap();
    assert_eq!(response.body_mut().read_to_vec().unwrap(), b"font data");
    let agent = Agent::config_builder()
        .middleware(CacheMiddleware::new(dir.path()))
        .middleware(|_: Request<SendBody>, _: MiddlewareNext| panic!("expected a cache hit"))
        .build()
        .new_agent();
    let mut hit = agent
        .get("https://example.test/font#preview")
        .call()
        .unwrap();
    assert_eq!(hit.headers()["Content-Type"], "font/woff2");
    assert_eq!(hit.headers()["Cache-Control"], "public, max-age=3600");
    assert_eq!(hit.body_mut().read_to_vec().unwrap(), b"font data");
    let downloader = CachedDownloader::new(dir.path());
    let font = downloader.load(url.parse().unwrap()).unwrap();
    assert_eq!(font.data(), b"font data");

    dir.close().unwrap();
}
