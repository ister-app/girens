//! Requests to a Jellyfin server.

use girens_model::http::header::{HeaderValue, ACCEPT, AUTHORIZATION};
use girens_model::http::{Method, StatusCode};
use serde::de::DeserializeOwned;
use url::Url;

use girens_model::{Error, Result};

/// How this application introduces itself to the server.
#[derive(Debug, Clone)]
pub struct ClientInfo {
    /// Stable per installation; the server lists devices by it.
    pub identifier: String,
    pub product: String,
    pub version: String,
    pub device_name: String,
}

impl ClientInfo {
    /// What goes in `Authorization`. The values stand between quotes, so
    /// what could end one is written as a percent code.
    pub(crate) fn authorization(&self, token: Option<&str>) -> String {
        let quoted = |text: &str| -> String {
            url::form_urlencoded::byte_serialize(text.as_bytes())
                .collect::<String>()
                .replace('+', "%20")
        };
        let mut header = format!(
            "MediaBrowser Client=\"{}\", Device=\"{}\", DeviceId=\"{}\", Version=\"{}\"",
            quoted(&self.product),
            quoted(&self.device_name),
            quoted(&self.identifier),
            quoted(&self.version),
        );
        if let Some(token) = token {
            header.push_str(&format!(", Token=\"{}\"", quoted(token)));
        }
        header
    }
}

/// The address of a server as typed, as a URL without a slash at its end:
/// one without a scheme is taken to be `https`, or `http` when it names a
/// port or a machine of the network at home.
pub(crate) fn base_url(address: &str) -> Result<Url> {
    let address = address.trim().trim_end_matches('/');
    let lower = address.to_ascii_lowercase();
    let with_scheme = if lower.starts_with("http://") || lower.starts_with("https://") {
        address.to_owned()
    } else {
        let host = address.split('/').next().unwrap_or_default();
        let plain = host.contains(':')
            || host == "localhost"
            || host.ends_with(".local")
            || host.parse::<std::net::Ipv4Addr>().is_ok();
        format!("{}://{address}", if plain { "http" } else { "https" })
    };
    Ok(Url::parse(&with_scheme)?)
}

/// `path` (with its query) on the server at `base`, which may itself be in
/// a folder of its host.
pub(crate) fn join(base: &Url, path: &str) -> String {
    format!("{}{path}", base.as_str().trim_end_matches('/'))
}

/// URLs in errors end up in logs; never include the token there.
fn redact(url: &Url) -> String {
    let mut url = url.clone();
    let pairs: Vec<(String, String)> = url
        .query_pairs()
        .filter(|(name, _)| !name.eq_ignore_ascii_case("api_key") && !name.eq_ignore_ascii_case("ApiKey"))
        .map(|(name, value)| (name.into_owned(), value.into_owned()))
        .collect();
    if pairs.is_empty() {
        url.set_query(None);
    } else {
        url.query_pairs_mut().clear().extend_pairs(pairs);
    }
    url.to_string()
}

/// Sends `request` and reads the answer, which is empty for most commands.
pub(crate) async fn send<T: DeserializeOwned>(request: girens_model::http::RequestBuilder) -> Result<T> {
    let response = request.send().await?;
    let status = response.status();
    let url = redact(response.url());
    if status == StatusCode::UNAUTHORIZED {
        return Err(Error::Unauthorized);
    }
    if !status.is_success() {
        return Err(Error::Status { status, url });
    }
    let body = response.bytes().await?;
    let body: &[u8] = if body.is_empty() { b"null" } else { &body };
    serde_json::from_slice(body).map_err(|source| Error::Decode { url, source })
}

/// A request to `path` of the server at `base`.
pub(crate) fn request(
    http: &girens_model::http::Client,
    client: &ClientInfo,
    token: Option<&str>,
    method: Method,
    base: &Url,
    path: &str,
) -> girens_model::http::RequestBuilder {
    let mut request = http
        .request(method, join(base, path))
        .header(ACCEPT, HeaderValue::from_static("application/json"));
    if let Ok(value) = HeaderValue::from_str(&client.authorization(token)) {
        request = request.header(AUTHORIZATION, value);
    }
    request
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_an_address_as_typed() {
        let url = |address| base_url(address).unwrap().to_string();
        assert_eq!(url("jellyfin.example.org"), "https://jellyfin.example.org/");
        assert_eq!(url("localhost:8096"), "http://localhost:8096/");
        assert_eq!(url("192.168.1.5"), "http://192.168.1.5/");
        assert_eq!(url("HTTPS://example.org/jellyfin/"), "https://example.org/jellyfin");
        let base = base_url("example.org/jellyfin").unwrap();
        assert_eq!(join(&base, "/Items?x=1"), "https://example.org/jellyfin/Items?x=1");
    }

    #[test]
    fn quotes_what_it_tells_about_itself() {
        let client = ClientInfo {
            identifier: "id-1".into(),
            product: "Girens".into(),
            version: "1.0".into(),
            device_name: "Gerben's \"laptop\"".into(),
        };
        assert_eq!(
            client.authorization(Some("abc")),
            "MediaBrowser Client=\"Girens\", Device=\"Gerben%27s%20%22laptop%22\", \
             DeviceId=\"id-1\", Version=\"1.0\", Token=\"abc\""
        );
    }
}
