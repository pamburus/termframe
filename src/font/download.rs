use std::{path::Path, result::Result, sync::LazyLock, time::Duration};

use anyhow::anyhow;
use exponential_backoff::Backoff;
use ureq::{Agent, Body, Error, http::Response};
use url::Url;

use super::{FontFile, Location, Result as FontResult};
use crate::ureqmw::{cache, proxy};

// retry loop backoff configuration
static BACKOFF: LazyLock<Backoff> =
    LazyLock::new(|| Backoff::new(8, Duration::from_secs(1), Some(Duration::from_secs(15))));

/// Downloads font files with a shared HTTP agent and on-disk response cache.
pub struct CachedDownloader {
    agent: Agent,
    cache: cache::CacheMiddleware,
}

impl CachedDownloader {
    /// Creates a downloader that stores cached responses in the supplied directory.
    pub fn new(cache_dir: &Path) -> Self {
        Self {
            agent: font_agent(),
            cache: cache::new(cache_dir),
        }
    }

    /// Loads a font from a URL, using the cached response when available.
    pub fn load(&self, url: Url) -> FontResult<FontFile> {
        FontFile::load_url_with(url, |url| {
            self.cache
                .get_or_fetch(url, || proxy::get(&self.agent, url))
        })
    }
}

fn font_agent() -> Agent {
    Agent::config_builder()
        .tls_config(proxy::tls_config())
        .build()
        .new_agent()
}

impl FontFile {
    /// Load a font file from a URL.
    pub fn load_url(url: Url) -> FontResult<Self> {
        let agent = font_agent();
        Self::load_url_with(url, |url| proxy::get(&agent, url))
    }

    /// Load a font file from a URL using a specific agent.
    #[allow(dead_code)]
    pub fn load_url_with_agent(url: Url, agent: &Agent) -> FontResult<Self> {
        Self::load_url_with(url, |url| agent.get(url).call())
    }

    pub(crate) fn load_url_with(
        url: Url,
        get: impl Fn(&str) -> Result<Response<Body>, Error>,
    ) -> FontResult<Self> {
        match url.scheme() {
            "file" => Self::load_file(
                url.to_file_path()
                    .map_err(|()| anyhow!("invalid file URL {url}"))?,
            ),
            _ => {
                let attempt = || get(url.as_ref())?.body_mut().read_to_vec();
                let bytes = retry_download(&BACKOFF, attempt)?;
                Self::load_bytes(&bytes, Location::Url(url))
            }
        }
    }
}

pub(super) fn retry_download(
    backoff: &Backoff,
    mut attempt: impl FnMut() -> Result<Vec<u8>, Error>,
) -> Result<Vec<u8>, Error> {
    let mut result = Err(Error::Other(anyhow!("Backoff loop malfunction").into()));

    for delay in backoff.iter() {
        result = attempt();
        match &result {
            Ok(_) => break,
            Err(e) if !is_transient(e) => break,
            Err(e) => match delay {
                Some(delay) => {
                    log::debug!("Retry in {delay:?} due to {e:?}");
                    std::thread::sleep(delay);
                }
                None => {
                    log::debug!("Retry limit exceeded");
                    break;
                }
            },
        }
    }

    result
}

/// Checks whether a failed font download may succeed if retried.
pub(super) fn is_transient(e: &Error) -> bool {
    matches!(
        e,
        Error::StatusCode(429 | 500 | 502..=504)
            | Error::Io(_)
            | Error::Timeout(_)
            | Error::HostNotFound
            | Error::ConnectionFailed
            | Error::Protocol(_)
    )
}
