use std::{borrow::Cow, env, time::Instant};

use ureq::{
    Agent, Body, Error, Proxy, ProxyProtocol,
    http::{HeaderMap, Response, StatusCode, Uri, header},
};
use ureq_proto::Error::{BadLocationHeader, NoLocationHeader};

/// Keep ureq's configured proxy when the request has no usable scheme-specific override.
pub(crate) fn get(agent: &Agent, url: &str) -> Result<Response<Body>, Error> {
    let bypass = env::var("NO_PROXY").or_else(|_| env::var("no_proxy"));
    let bypass = bypass.as_deref().unwrap_or("");
    let lookup = |name: &str| env::var(name).ok();
    let http = scheme_proxy(["HTTP_PROXY", "http_proxy"], lookup, bypass);
    let https = scheme_proxy(["HTTPS_PROXY", "https_proxy"], lookup, bypass);
    get_with_proxies(agent, url, http.as_ref(), https.as_ref())
}

fn get_with_proxies(
    agent: &Agent,
    url: &str,
    http: Option<&Proxy>,
    https: Option<&Proxy>,
) -> Result<Response<Body>, Error> {
    if http.is_none() && https.is_none() {
        return agent.get(url).call();
    }

    let config = agent.config();
    let started = Instant::now();
    let select_proxy = |url: &str| proxy_for_url(url, http, https, config.proxy());
    follow_redirects(url, config.max_redirects(), select_proxy, |url, proxy| {
        let timeout = config
            .timeouts()
            .global
            .map(|total| total.saturating_sub(started.elapsed()));
        agent
            .get(url)
            .config()
            .proxy(proxy)
            // Require a complete redirect response before selecting the next
            // proxy. ureq only accepts partial redirect headers when it follows
            // the redirect itself.
            .max_redirects(0)
            .timeout_global(timeout)
            .build()
            .call()
    })
}

fn proxy_for_url(
    url: &str,
    http: Option<&Proxy>,
    https: Option<&Proxy>,
    fallback: Option<&Proxy>,
) -> Option<Proxy> {
    url.parse::<Uri>()
        .ok()
        .and_then(|uri| match uri.scheme_str() {
            Some("http") => http,
            Some("https") => https,
            _ => None,
        })
        .or(fallback)
        .cloned()
}

// Only default GETs use this loop. ureq reuses the first hop's request config
// on its own redirects, so reissue each hop with the proxy for its URL.
fn follow_redirects(
    url: &str,
    mut remaining: u32,
    select_proxy: impl Fn(&str) -> Option<Proxy>,
    mut send: impl FnMut(&str, Option<Proxy>) -> Result<Response<Body>, Error>,
) -> Result<Response<Body>, Error> {
    let mut url = Cow::Borrowed(url);
    loop {
        let response = send(&url, select_proxy(&url))?;
        if !response.status().is_redirection() || response.status() == StatusCode::NOT_MODIFIED {
            return Ok(response);
        }
        if remaining == 0 {
            return Err(Error::TooManyRedirects);
        }
        remaining -= 1;

        url = Cow::Owned(redirect_target(&url, response.headers())?.to_string());
    }
}

fn redirect_target(base: &str, headers: &HeaderMap) -> Result<Uri, Error> {
    let location = headers
        .get_all(header::LOCATION)
        .into_iter()
        .next_back()
        .ok_or(NoLocationHeader)?;
    let location = location.to_str().map_err(|_| {
        BadLocationHeader(String::from_utf8_lossy(location.as_bytes()).into_owned())
    })?;
    let invalid = || BadLocationHeader(location.to_owned());
    let location = location
        .split_once('#')
        .map_or(location, |(reference, _)| reference);
    if let Ok(uri) = location.parse::<Uri>()
        && uri.scheme().is_some()
    {
        return Ok(uri);
    }

    let base = base.parse::<Uri>().map_err(|_| invalid())?;
    if location.starts_with("//") {
        let scheme = base.scheme_str().ok_or_else(invalid)?;
        return Ok(format!("{scheme}:{location}")
            .parse()
            .map_err(|_| invalid())?);
    }

    let (path, query) = location.split_at(location.find('?').unwrap_or(location.len()));
    let target = if path.is_empty() {
        if query.is_empty() {
            return Ok(base);
        }
        format!("{}{query}", base.path())
    } else {
        // Resolve only literal path segments. Encoded bytes can be significant
        // for signed URLs, and slashes in the query are not path separators.
        let (mut segments, path) = if let Some(path) = path.strip_prefix('/') {
            (vec![""], path)
        } else {
            let directory = base.path().rsplit_once('/').map_or("", |(dir, _)| dir);
            (directory.split('/').collect(), path)
        };
        for segment in path.split('/') {
            match segment {
                "." => {}
                ".." if segments.len() == 1 => {}
                ".." => {
                    segments.pop();
                }
                _ => segments.push(segment),
            }
        }
        if matches!(path.rsplit('/').next(), Some("." | "..")) {
            segments.push("");
        }
        format!("{}{query}", segments.join("/"))
    };

    let mut parts = base.into_parts();
    parts.path_and_query = Some(target.parse().map_err(|_| invalid())?);
    Ok(Uri::from_parts(parts).map_err(|_| invalid())?)
}

fn scheme_proxy(
    names: [&str; 2],
    lookup: impl Fn(&str) -> Option<String>,
    bypass: &str,
) -> Option<Proxy> {
    names.into_iter().find_map(|name| {
        let proxy = Proxy::new(&lookup(name)?).ok()?;
        // Termframe enables TLS but does not enable ureq's SOCKS connector. Setting
        // a SOCKS proxy explicitly without that connector would panic.
        if !matches!(proxy.protocol(), ProxyProtocol::Http | ProxyProtocol::Https) {
            return None;
        }

        let mut builder = Proxy::builder(proxy.protocol())
            .host(proxy.host())
            .port(proxy.port());
        if let Some(username) = proxy.username() {
            builder = builder.username(username);
        }
        if let Some(password) = proxy.password() {
            builder = builder.password(password);
        }

        // Attach bypass rules so ureq can skip the proxy for this host.
        for entry in bypass
            .split(',')
            .map(str::trim)
            .filter(|entry| !entry.is_empty())
        {
            builder = builder.no_proxy(entry);
        }
        builder.build().ok()
    })
}

// On Windows, use native-tls to avoid the ring/clang requirement.
pub(crate) fn tls_config() -> ureq::tls::TlsConfig {
    let builder = ureq::tls::TlsConfig::builder();
    #[cfg(windows)]
    let builder = builder
        .provider(ureq::tls::TlsProvider::NativeTls)
        .root_certs(ureq::tls::RootCerts::PlatformVerifier);
    builder.build()
}

#[cfg(test)]
#[path = "proxy/tests.rs"]
mod tests;
