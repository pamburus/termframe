use ureq::{
    Agent, Body, Error, Proxy, SendBody,
    http::{Request, Response},
    middleware::MiddlewareNext,
};

use super::{follow_redirects, get_with_proxies, proxy_for_url, redirect_target, scheme_proxy};

const HTTPS: [&str; 2] = ["HTTPS_PROXY", "https_proxy"];
const HTTP: [&str; 2] = ["HTTP_PROXY", "http_proxy"];

#[test]
fn selects_proxy_by_scheme_and_preserves_credentials_and_bypass() {
    let lookup = |name: &str| {
        Some(
            match name {
                "HTTPS_PROXY" => "http://u%40ser:p%2540ss@secure-proxy:8080",
                "https_proxy" => "http://lowercase-proxy",
                "HTTP_PROXY" => "http://plain-proxy",
                "ALL_PROXY" => "socks5://fallback",
                _ => return None,
            }
            .to_owned(),
        )
    };

    let proxy = scheme_proxy(HTTPS, lookup, " localhost, , *.internal ").unwrap();
    assert_eq!(proxy.host(), "secure-proxy");
    assert_eq!(proxy.port(), 8080);
    assert_eq!(proxy.username(), Some("u@ser"));
    assert_eq!(proxy.password(), Some("p%40ss"));
    assert!(proxy.is_no_proxy(&"http://localhost".parse().unwrap()));
    assert!(proxy.is_no_proxy(&"https://host.internal".parse().unwrap()));
    assert!(!proxy.is_no_proxy(&"https://example.com".parse().unwrap()));

    let proxy = scheme_proxy(HTTP, lookup, "").unwrap();
    assert_eq!(proxy.host(), "plain-proxy");
}

#[test]
fn ignores_unusable_overrides() {
    for value in [
        "",
        "not a proxy",
        "socks5://unsupported",
        "gopher://unsupported",
    ] {
        let lookup = |name: &str| match name {
            "HTTPS_PROXY" => Some(value.to_owned()),
            "https_proxy" => Some("https://lowercase-proxy".to_owned()),
            _ => None,
        };
        assert_eq!(
            scheme_proxy(HTTPS, lookup, "").unwrap().host(),
            "lowercase-proxy"
        );
        assert!(
            scheme_proxy(
                HTTPS,
                |name: &str| (name == "HTTPS_PROXY").then(|| value.to_owned()),
                ""
            )
            .is_none()
        );
    }
}

#[test]
fn selects_proxy_for_each_redirect_and_checks_bypass() {
    let http = Proxy::new("http://plain-proxy").unwrap();
    let https = scheme_proxy(
        HTTPS,
        |_| Some("http://secure-proxy".into()),
        "internal.test",
    )
    .unwrap();
    let select = |url: &str| proxy_for_url(url, Some(&http), Some(&https), None);
    let mut hops = [
        (
            "http://example.test/start",
            Some("plain-proxy"),
            Some("https://example.test/next"),
        ),
        (
            "https://example.test/next",
            Some("secure-proxy"),
            Some("https://internal.test/hop"),
        ),
        (
            "https://internal.test/hop",
            None,
            Some("/font.woff2#fragment"),
        ),
        ("https://internal.test/font.woff2", None, None),
    ]
    .into_iter();

    let response = follow_redirects("http://example.test/start", 3, select, |url, proxy| {
        let (expected_url, expected_proxy, location) = hops.next().unwrap();
        assert_eq!(url, expected_url);
        let uri = url.parse().unwrap();
        let proxy = proxy.as_ref().filter(|proxy| !proxy.is_no_proxy(&uri));
        assert_eq!(proxy.map(Proxy::host), expected_proxy);

        Ok(match location {
            Some(location) => Response::builder().status(302).header("Location", location),
            None => Response::builder().status(200),
        }
        .body(Body::builder().data([]))
        .unwrap())
    })
    .unwrap();

    assert_eq!(response.status(), 200);
    assert!(hops.next().is_none());
}

#[test]
fn handles_missing_override_and_malformed_redirect() {
    let fallback = Proxy::new("http://fallback-proxy").unwrap();
    let select = |url: &str| proxy_for_url(url, None, None, Some(&fallback));
    let url = "https://example.test/start";
    assert_eq!(select(url).unwrap().host(), "fallback-proxy");
    assert!(proxy_for_url("ftp://example.test/font.ttf", None, None, None).is_none());

    for (limit, error) in [
        (1, Error::Protocol(ureq_proto::Error::NoLocationHeader)),
        (0, Error::TooManyRedirects),
    ] {
        let result = follow_redirects(url, limit, select, |_, _| {
            Ok(Response::builder()
                .status(302)
                .body(Body::builder().data([]))
                .unwrap())
        });
        assert_eq!(result.unwrap_err().to_string(), error.to_string());
    }
}

#[test]
fn keeps_ureq_fallback_and_accepts_not_modified() {
    let agent = Agent::config_builder()
        .timeout_global(Some(std::time::Duration::from_secs(2)))
        .middleware(|_: Request<SendBody>, _: MiddlewareNext| {
            Ok(Response::builder()
                .status(304)
                .body(Body::builder().data([]))
                .unwrap())
        })
        .build()
        .new_agent();
    let url = "https://example.test/font";
    let proxy = Proxy::new("http://test-proxy").unwrap();
    for proxy in [None, Some(&proxy)] {
        assert_eq!(
            get_with_proxies(&agent, url, None, proxy).unwrap().status(),
            304
        );
    }
}

#[test]
fn rejects_invalid_redirect_location() {
    let response = follow_redirects(
        "https://example.test",
        1,
        |_| None,
        |_, _| {
            Ok(Response::builder()
                .status(302)
                .header("Location", "//[")
                .body(Body::builder().data([]))
                .unwrap())
        },
    );
    assert!(matches!(
        response,
        Err(Error::Protocol(ureq_proto::Error::BadLocationHeader(_)))
    ));
}

#[test]
fn redirect_targets_preserve_encoded_path_segments() {
    use ureq::http::{HeaderMap, HeaderValue, header::LOCATION};

    let base = "https://example.test/objects/sub/%2e.ttf?old=1";
    for (location, expected) in [
        (
            "/objects/%2e/font.ttf",
            "https://example.test/objects/%2e/font.ttf",
        ),
        (
            "/../.././%2e/font.ttf?next=/../other#preview",
            "https://example.test/%2e/font.ttf?next=/../other",
        ),
        (
            ".././%2e/font.ttf",
            "https://example.test/objects/%2e/font.ttf",
        ),
        ("../../../../font.ttf", "https://example.test/font.ttf"),
        ("../../..", "https://example.test/"),
        ("../..?", "https://example.test/?"),
        (
            "?version=2",
            "https://example.test/objects/sub/%2e.ttf?version=2",
        ),
        ("#section", "https://example.test/objects/sub/%2e.ttf?old=1"),
        (
            "font.ttf?next=/../other#section",
            "https://example.test/objects/sub/font.ttf?next=/../other",
        ),
        (
            "//other.test/objects/%2e/font.ttf",
            "https://other.test/objects/%2e/font.ttf",
        ),
        (
            "https://other.test/objects/%2e/font.ttf",
            "https://other.test/objects/%2e/font.ttf",
        ),
    ] {
        let mut headers = HeaderMap::new();
        headers.append(LOCATION, HeaderValue::from_static("/ignored-location"));
        headers.append(LOCATION, HeaderValue::from_static(location));
        assert_eq!(redirect_target(base, &headers).unwrap(), expected);
    }

    let mut headers = HeaderMap::new();
    headers.insert(LOCATION, HeaderValue::from_bytes(&[0xff]).unwrap());
    assert!(matches!(
        redirect_target(base, &headers),
        Err(Error::Protocol(ureq_proto::Error::BadLocationHeader(_)))
    ));
}

#[test]
fn test_font_download_retries_malformed_redirect() {
    // A malformed first redirect should retain ureq's retryable protocol error.
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };
    let attempts = Arc::new(AtomicUsize::new(0));
    let fetch_count = Arc::clone(&attempts);
    let agent = ureq::Agent::config_builder()
        .middleware(move |_: Request<SendBody>, _: MiddlewareNext| {
            if fetch_count.fetch_add(1, Ordering::Relaxed) == 0 {
                Ok(Response::builder()
                    .status(302)
                    .body(Body::builder().data([]))
                    .unwrap())
            } else {
                Ok(Response::new(Body::builder().data(b"font")))
            }
        })
        .build()
        .new_agent();
    let https = Proxy::new("http://environment-proxy:8080").unwrap();
    let url = url::Url::parse("https://example.test/font.ttf").unwrap();
    let font = crate::font::FontFile::load_url_with(url, |url| {
        get_with_proxies(&agent, url, None, Some(&https))
    })
    .unwrap();
    assert_eq!(font.data(), b"font");
    assert_eq!(attempts.load(Ordering::Relaxed), 2);
}
