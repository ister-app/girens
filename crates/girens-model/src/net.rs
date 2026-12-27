//! Fetching files over HTTP.

use std::time::Duration;

use crate::{Error, Result};

/// How long a server gets to accept a connection.
pub const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
/// How long a server may stay silent in the middle of an answer. Not a limit
/// on the whole answer: a download takes as long as it takes.
pub const READ_TIMEOUT: Duration = Duration::from_secs(60);

/// How often a connection that is not in use is checked to be still there.
#[cfg(not(target_arch = "wasm32"))]
const KEEPALIVE: Duration = Duration::from_secs(30);

/// What every HTTP client of Girens starts from: without these limits a
/// server that accepts a connection and then says nothing is waited for
/// forever. Answers may come compressed, which makes the lists of a server
/// many times smaller.
#[cfg(not(target_arch = "wasm32"))]
pub fn client_builder() -> crate::http::ClientBuilder {
    let builder = crate::http::Client::builder()
        .connect_timeout(CONNECT_TIMEOUT)
        .read_timeout(READ_TIMEOUT)
        // A connection that is kept for the next request can die unnoticed
        // (a router that forgot it, a server that restarted): asking after
        // it finds out before a request is sent into the void.
        .tcp_keepalive(KEEPALIVE);
    // Android keeps its certificate authorities and its proxy where only
    // an application reads them, so there the application tells both.
    #[cfg(target_os = "android")]
    let builder = builder
        .tls_certs_only(android_roots().iter().cloned())
        .proxy(reqwest::Proxy::custom(|url| proxy_for(url.host_str()?)));
    builder
}

/// A proxy the system wants requests to go through.
#[cfg(not(target_arch = "wasm32"))]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Proxy {
    pub host: String,
    pub port: u16,
    /// The hosts that are reached without it: a name, or the end of one
    /// (`*.example.org`, `.example.org`).
    pub except: Vec<String>,
}

#[cfg(not(target_arch = "wasm32"))]
impl Proxy {
    /// The address of the proxy to reach `host` through; `None` when `host`
    /// is reached without it.
    pub fn address_for(&self, host: &str) -> Option<String> {
        let host = host.trim_start_matches('[').trim_end_matches(']');
        let host = host.trim_end_matches('.').to_ascii_lowercase();
        // What is on this device is never beyond a proxy.
        let here = host == "localhost"
            || host.ends_with(".localhost")
            || host
                .parse::<std::net::IpAddr>()
                .is_ok_and(|address| address.is_loopback());
        if here || self.except.iter().any(|rule| excepts(rule, &host)) {
            return None;
        }
        match self.host.contains(':') {
            true => Some(format!("http://[{}]:{}", self.host, self.port)),
            false => Some(format!("http://{}:{}", self.host, self.port)),
        }
    }
}

/// Whether `rule` of the exceptions of a proxy names `host` (in small
/// letters).
#[cfg(not(target_arch = "wasm32"))]
fn excepts(rule: &str, host: &str) -> bool {
    let rule = rule.trim().to_ascii_lowercase();
    let rule = rule.trim_start_matches('[').trim_end_matches(']');
    if rule.is_empty() {
        return false;
    }
    if let Some(end) = rule.strip_prefix('*') {
        // `*` alone is every host, `*.example.org` what ends that way and
        // the name itself.
        host.ends_with(end) || end.strip_prefix('.') == Some(host)
    } else if let Some(start) = rule.strip_suffix('*') {
        // `192.168.*`
        host.starts_with(start)
    } else if let Some(name) = rule.strip_prefix('.') {
        host.ends_with(rule) || name == host
    } else {
        rule == host
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn proxy() -> &'static std::sync::RwLock<Option<Proxy>> {
    static PROXY: std::sync::RwLock<Option<Proxy>> = std::sync::RwLock::new(None);
    &PROXY
}

/// Has what is asked from now on go through `proxy`, or reach its server
/// straight with `None`.
///
/// Only for a system that keeps its proxy where an application has to ask
/// for it, which is Android; elsewhere the client finds it by itself, and
/// this is left alone. The answer is whether this was news.
#[cfg(not(target_arch = "wasm32"))]
pub fn go_through(proxy: Option<Proxy>) -> bool {
    let mut current = self::proxy().write().unwrap_or_else(|err| err.into_inner());
    let news = *current != proxy;
    *current = proxy;
    news
}

/// The address of the proxy that was told with [`go_through`] to reach
/// `host` through, if any.
#[cfg(not(target_arch = "wasm32"))]
pub fn proxy_for(host: &str) -> Option<String> {
    let proxy = proxy().read().unwrap_or_else(|err| err.into_inner());
    proxy.as_ref()?.address_for(host)
}

/// In a browser the requests are the browser's own: it keeps the
/// connections, and gives up on a server that does not answer.
#[cfg(target_arch = "wasm32")]
pub fn client_builder() -> crate::http::ClientBuilder {
    crate::http::Client::builder()
}

/// The certificate authorities Android trusts, read once.
///
/// reqwest would have Android check each certificate, and Android then
/// fetches the list of everything the authority ever revoked: tens of
/// megabytes for a large one, which a phone chews on until it is out of
/// memory. Checking against the same authorities here is what the desktop
/// does. Where they are is in `SSL_CERT_FILE`, which the application sets
/// to a file with the ones of the system and those the user added, or else
/// in `SSL_CERT_DIR`, with only those of the system.
#[cfg(target_os = "android")]
fn android_roots() -> &'static [reqwest::Certificate] {
    static ROOTS: std::sync::OnceLock<Vec<reqwest::Certificate>> = std::sync::OnceLock::new();
    ROOTS.get_or_init(|| {
        let found = rustls_native_certs::load_native_certs();
        for err in &found.errors {
            log::warn!("Could not read a certificate authority: {err}");
        }
        found
            .certs
            .iter()
            .filter_map(|cert| reqwest::Certificate::from_der(cert.as_ref()).ok())
            .collect()
    })
}

fn client() -> &'static crate::http::Client {
    static CLIENT: std::sync::OnceLock<crate::http::Client> = std::sync::OnceLock::new();
    // Files as they are: a compressed answer has no length to tell the
    // progress by, and cannot be continued halfway.
    CLIENT.get_or_init(|| {
        let builder = client_builder();
        #[cfg(not(target_arch = "wasm32"))]
        let builder = builder.gzip(false);
        builder.build().unwrap_or_default()
    })
}

/// Downloads `url` (an image or an avatar).
pub async fn download(url: &str) -> Result<Vec<u8>> {
    let response = client().get(url).send().await?;
    let status = response.status();
    if !status.is_success() {
        // The URL may carry a token, so it is left out of the error.
        return Err(Error::Status {
            status,
            url: "download".into(),
        });
    }
    Ok(response.bytes().await?.to_vec())
}

#[cfg(not(target_arch = "wasm32"))]
/// Downloads `url` into `path` without holding the file in memory. The data
/// is written to `<path>.tmp` first, so `path` only ever holds a complete
/// download.
pub async fn download_to_file(url: &str, path: &std::path::Path) -> Result<()> {
    download_to_file_with_progress(url, path, false, |_, _| {}).await
}

#[cfg(not(target_arch = "wasm32"))]
fn beside(path: &std::path::Path, suffix: &str) -> std::path::PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(suffix);
    name.into()
}

#[cfg(not(target_arch = "wasm32"))]
/// What tells one version of a file on the server from the next, for
/// `If-Range`: a strong `ETag`, or else when it was last changed.
fn validator(response: &crate::http::Response) -> Option<String> {
    let header = |name| {
        response
            .headers()
            .get(name)
            .and_then(|value| value.to_str().ok())
            .map(str::to_owned)
    };
    header(crate::http::header::ETAG)
        .filter(|tag| !tag.starts_with("W/"))
        .or_else(|| header(crate::http::header::LAST_MODIFIED))
}

#[cfg(not(target_arch = "wasm32"))]
/// The size in `Content-Range: bytes */<size>`, which comes with a 416.
fn whole_size(response: &crate::http::Response) -> Option<u64> {
    response
        .headers()
        .get(crate::http::header::CONTENT_RANGE)?
        .to_str()
        .ok()?
        .rsplit('/')
        .next()?
        .trim()
        .parse()
        .ok()
}

#[cfg(not(target_arch = "wasm32"))]
/// Like [`download_to_file`]; `progress` is called with the bytes received so
/// far and, when the server tells, the total.
///
/// With `resume`, a `<path>.tmp` left by an earlier attempt is continued
/// where it stopped, and it is kept when this attempt fails too. What tells
/// that the file on the server is still the same one is kept beside it in
/// `<path>.tmp.etag`; when the server gave nothing of the kind, or the file
/// changed since, the download starts over.
pub async fn download_to_file_with_progress(
    url: &str,
    path: &std::path::Path,
    resume: bool,
    progress: impl Fn(u64, Option<u64>) + Send,
) -> Result<()> {
    use tokio::io::AsyncWriteExt;

    let io_error = |path: &std::path::Path| {
        let path = path.display().to_string();
        move |source| Error::Io { path, source }
    };
    if let Some(dir) = path.parent() {
        tokio::fs::create_dir_all(dir)
            .await
            .map_err(io_error(dir))?;
    }
    let partial = beside(path, ".tmp");
    let version_file = beside(path, ".tmp.etag");
    let mut existing = match (resume, tokio::fs::metadata(&partial).await) {
        (true, Ok(metadata)) => metadata.len(),
        _ => 0,
    };
    let version = match existing {
        0 => None,
        _ => tokio::fs::read_to_string(&version_file)
            .await
            .ok()
            .filter(|version| !version.trim().is_empty()),
    };
    if version.is_none() {
        // Nothing tells whether what is there is a part of this file.
        existing = 0;
    }

    let mut response = loop {
        let mut request = client().get(url);
        if let (true, Some(version)) = (existing > 0, &version) {
            request = request
                .header(crate::http::header::RANGE, format!("bytes={existing}-"))
                .header(crate::http::header::IF_RANGE, version.trim());
        }
        let response = request.send().await?;
        let status = response.status();
        if status == crate::http::StatusCode::RANGE_NOT_SATISFIABLE && existing > 0 {
            if whole_size(&response) == Some(existing) {
                // Everything was there already; only the last step was
                // missing.
                let _ = tokio::fs::remove_file(&version_file).await;
                progress(existing, Some(existing));
                return tokio::fs::rename(&partial, path)
                    .await
                    .map_err(io_error(path));
            }
            // More than the file holds: not a part of it. Once more, whole.
            existing = 0;
            continue;
        }
        if !status.is_success() {
            return Err(Error::Status {
                status,
                url: "download".into(),
            });
        }
        break response;
    };
    // 206 means the server continues after what is already there; anything
    // else is the whole file again.
    let continued = existing > 0 && response.status() == crate::http::StatusCode::PARTIAL_CONTENT;
    let mut received = if continued { existing } else { 0 };
    let total = response.content_length().map(|length| received + length);

    if resume {
        // Before the first byte, so that what is written can be continued.
        match validator(&response) {
            Some(version) => tokio::fs::write(&version_file, version)
                .await
                .map_err(io_error(&version_file))?,
            None => {
                let _ = tokio::fs::remove_file(&version_file).await;
            }
        }
    }
    let mut file = tokio::fs::OpenOptions::new()
        .create(true)
        .write(true)
        .append(continued)
        .truncate(!continued)
        .open(&partial)
        .await
        .map_err(io_error(&partial))?;
    let written = async {
        while let Some(chunk) = response.chunk().await? {
            file.write_all(&chunk).await.map_err(io_error(&partial))?;
            received += chunk.len() as u64;
            progress(received, total);
        }
        file.flush().await.map_err(io_error(&partial))
    }
    .await;
    drop(file);
    if let Err(err) = written {
        if !resume {
            let _ = tokio::fs::remove_file(&partial).await;
        }
        return Err(err);
    }
    let _ = tokio::fs::remove_file(&version_file).await;
    tokio::fs::rename(&partial, path)
        .await
        .map_err(io_error(path))
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::Proxy;

    fn proxy(except: &[&str]) -> Proxy {
        Proxy {
            host: "proxy.example".into(),
            port: 3128,
            except: except.iter().map(|rule| rule.to_string()).collect(),
        }
    }

    #[test]
    fn a_host_goes_through_the_proxy() {
        let proxy = proxy(&[]);
        assert_eq!(
            proxy.address_for("plex.tv").as_deref(),
            Some("http://proxy.example:3128")
        );
        assert_eq!(
            proxy.address_for("192.168.1.5").as_deref(),
            Some("http://proxy.example:3128")
        );
    }

    #[test]
    fn what_is_on_this_device_does_not() {
        let proxy = proxy(&[]);
        for host in ["localhost", "LOCALHOST", "127.0.0.1", "[::1]", "::1", "a.localhost"] {
            assert_eq!(proxy.address_for(host), None, "{host}");
        }
    }

    #[test]
    fn the_exceptions_are_reached_straight() {
        let proxy = proxy(&["nas.home", "*.lan", ".example.org", "192.168.*", " Other.Example "]);
        for host in [
            "nas.home",
            "NAS.home.",
            "tv.lan",
            "lan",
            "a.example.org",
            "example.org",
            "192.168.1.5",
            "other.example",
        ] {
            assert_eq!(proxy.address_for(host), None, "{host}");
        }
        for host in ["x.nas.home", "wlan", "example.org.evil", "10.0.0.1", "badexample.org"] {
            assert!(proxy.address_for(host).is_some(), "{host}");
        }
    }

    #[test]
    fn a_star_excepts_everything() {
        assert_eq!(proxy(&["*"]).address_for("plex.tv"), None);
    }

    #[test]
    fn an_address_of_the_newer_kind_keeps_its_brackets() {
        let proxy = Proxy {
            host: "fd00::1".into(),
            port: 8080,
            except: Vec::new(),
        };
        assert_eq!(
            proxy.address_for("plex.tv").as_deref(),
            Some("http://[fd00::1]:8080")
        );
    }
}
