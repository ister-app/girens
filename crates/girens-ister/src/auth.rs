//! Finding a server and signing in to it.
//!
//! An Ister server leaves passwords to an OpenID Connect provider: the user
//! signs in there, in the browser, and the provider sends the browser back to
//! a port this program listens on, or, when this program is itself a page
//! in that browser, back to that page.

use girens_model::time::{Duration, Instant};

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use girens_model::{Error, Result};
use serde::Deserialize;
use sha2::{Digest, Sha256};
#[cfg(not(target_arch = "wasm32"))]
use tokio::io::{AsyncReadExt, AsyncWriteExt};
#[cfg(not(target_arch = "wasm32"))]
use tokio::net::TcpListener;
use url::Url;

/// The client every Ister player signs in as; it has no secret.
pub(crate) const CLIENT_ID: &str = "ister";
/// How long whoever connects to the port of a sign-in gets to say what for.
#[cfg(not(target_arch = "wasm32"))]
const REQUEST_TIMEOUT: Duration = Duration::from_secs(5);
/// A token is replaced when it has less than this left.
const EXPIRY_MARGIN: Duration = Duration::from_secs(30);

/// What a server tells about itself at `/.well-known/ister`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WellKnown {
    pub name: String,
    /// The discovery document of the provider users sign in at.
    pub openid_url: String,
    /// Where the API is, which may be below the address the user typed.
    pub api_url: String,
}

/// `http` for this computer and for what is only known at home (a bare IP
/// address, a name without a dot or one that ends in `.local` and the
/// like), `https` for anything else, unless the address says which.
pub fn with_scheme(address: &str) -> String {
    let address = address.trim().trim_end_matches('/');
    if address.contains("://") {
        return address.to_owned();
    }
    // An IPv6 address is written between brackets in an address, so that
    // its colons are not taken for the one before a port.
    if address.parse::<std::net::Ipv6Addr>().is_ok() {
        return format!("http://[{address}]");
    }
    let host = match address.strip_prefix('[') {
        Some(rest) => rest.split(']').next().unwrap_or_default(),
        None => address.split(['/', ':']).next().unwrap_or_default(),
    };
    let host = host.to_ascii_lowercase();
    let at_home = host.parse::<std::net::IpAddr>().is_ok()
        || !host.contains('.')
        || [".local", ".lan", ".internal", ".home.arpa"]
            .iter()
            .any(|ending| host.ends_with(ending));
    format!("{}://{address}", if at_home { "http" } else { "https" })
}

/// Asks the server at `address` (as the user typed it) who it is.
pub async fn discover(http: &girens_model::http::Client, address: &str) -> Result<WellKnown> {
    let url = format!("{}/.well-known/ister", with_scheme(address));
    let response = http.get(&url).send().await?;
    let status = response.status();
    if !status.is_success() {
        return Err(Error::Status { status, url });
    }
    let text = response.text().await?;
    let lines: Vec<&str> = text.lines().map(str::trim).collect();
    match lines.as_slice() {
        [name, openid_url, api_url] if openid_url.starts_with("http") => Ok(WellKnown {
            name: (*name).to_owned(),
            openid_url: (*openid_url).to_owned(),
            api_url: api_url.trim_end_matches('/').to_owned(),
        }),
        _ => Err(Error::Server(format!("{url} is not an Ister server"))),
    }
}

/// The addresses of the provider that matter here.
#[derive(Debug, Clone, Deserialize, serde::Serialize)]
pub struct Provider {
    pub authorization_endpoint: String,
    pub token_endpoint: String,
    pub revocation_endpoint: Option<String>,
    /// Where a device without a browser asks for a code to sign in with on
    /// another one; a provider that has none does not offer that.
    #[serde(default)]
    pub device_authorization_endpoint: Option<String>,
}

impl Provider {
    pub async fn fetch(http: &girens_model::http::Client, openid_url: &str) -> Result<Self> {
        let response = http.get(openid_url).send().await?;
        let status = response.status();
        if !status.is_success() {
            return Err(Error::Status {
                status,
                url: openid_url.to_owned(),
            });
        }
        let text = response.text().await?;
        serde_json::from_str(&text).map_err(|source| Error::Decode {
            url: openid_url.to_owned(),
            source,
        })
    }
}

#[derive(Deserialize)]
struct TokenResponse {
    access_token: String,
    refresh_token: Option<String>,
    expires_in: Option<u64>,
}

/// What proves to the server who is asking.
#[derive(Clone)]
pub struct Tokens {
    pub access: String,
    /// Gets a new access token when that has expired. The provider may hand
    /// out a new one with every use, which then replaces this one.
    pub refresh: String,
    expires: Instant,
}

impl Tokens {
    fn new(response: TokenResponse, previous_refresh: Option<&str>) -> Result<Self> {
        let refresh = response
            .refresh_token
            .or_else(|| previous_refresh.map(str::to_owned))
            .ok_or_else(|| Error::Server("the sign-in gave no refresh token".into()))?;
        Ok(Self {
            access: response.access_token,
            refresh,
            expires: Instant::now() + Duration::from_secs(response.expires_in.unwrap_or(60)),
        })
    }

    /// From what a token endpoint answers, handed over in another answer: a
    /// server that signs people in itself gives it when it is set up.
    pub(crate) fn from_answer(answer: serde_json::Value) -> std::result::Result<Self, serde_json::Error> {
        let response: TokenResponse = serde_json::from_value(answer)?;
        Self::new(response, None).map_err(|_| serde::de::Error::custom("no refresh token"))
    }

    pub fn is_fresh(&self) -> bool {
        Instant::now() + EXPIRY_MARGIN < self.expires
    }
}

async fn request_tokens(
    http: &girens_model::http::Client,
    provider: &Provider,
    form: &[(&str, &str)],
    previous_refresh: Option<&str>,
) -> Result<Tokens> {
    let response = http
        .post(&provider.token_endpoint)
        .form(form)
        .send()
        .await?;
    let status = response.status();
    // The provider refuses a code or refresh token it no longer accepts
    // with 400 `invalid_grant`.
    if status == girens_model::http::StatusCode::BAD_REQUEST || status == girens_model::http::StatusCode::UNAUTHORIZED {
        return Err(Error::Unauthorized);
    }
    if !status.is_success() {
        return Err(Error::Status {
            status,
            url: provider.token_endpoint.clone(),
        });
    }
    let text = response.text().await?;
    let response = serde_json::from_str(&text).map_err(|source| Error::Decode {
        url: provider.token_endpoint.clone(),
        source,
    })?;
    Tokens::new(response, previous_refresh)
}

/// New tokens for a refresh token; [`Error::Unauthorized`] when the provider
/// no longer accepts it, which means signing in again.
pub async fn refresh(http: &girens_model::http::Client, provider: &Provider, refresh: &str) -> Result<Tokens> {
    let form = [
        ("grant_type", "refresh_token"),
        ("client_id", CLIENT_ID),
        ("refresh_token", refresh),
    ];
    request_tokens(http, provider, &form, Some(refresh)).await
}

/// Makes the provider forget a refresh token, when signing out.
pub async fn revoke(http: &girens_model::http::Client, provider: &Provider, refresh: &str) -> Result<()> {
    let Some(endpoint) = &provider.revocation_endpoint else {
        return Ok(());
    };
    let form = [
        ("client_id", CLIENT_ID),
        ("token", refresh),
        ("token_type_hint", "refresh_token"),
    ];
    let status = http.post(endpoint).form(&form).send().await?.status();
    if !status.is_success() {
        return Err(Error::Status {
            status,
            url: endpoint.clone(),
        });
    }
    Ok(())
}

/// What the provider answers a device that asks to sign in with a code.
#[derive(Deserialize)]
struct DeviceAnswer {
    device_code: String,
    user_code: String,
    verification_uri: String,
    verification_uri_complete: Option<String>,
    expires_in: Option<u64>,
    interval: Option<u64>,
}

/// Why the provider refuses, in its own words.
#[derive(Deserialize)]
struct Refusal {
    error: String,
    error_description: Option<String>,
}

/// A sign-in on a device without a browser, like a television (RFC 8628):
/// the user goes to [`DeviceLogin::page`] on another device and types
/// [`DeviceLogin::code`] there, or opens [`DeviceLogin::url`], which has
/// the code in it, from a QR code.
pub struct DeviceLogin {
    /// The page with the code in it already.
    pub url: String,
    /// The page to type the code at.
    pub page: String,
    /// The code to type.
    pub code: String,
    provider: Provider,
    device_code: String,
    /// What proves that the one who trades the code is the one who asked
    /// for it (PKCE), which a provider may demand of this client.
    verifier: String,
    /// How long to wait between asking whether the user has signed in.
    interval: Duration,
    expires: Instant,
}

impl DeviceLogin {
    /// Asks the provider for a code. Like a sign-in in the browser it asks
    /// for a session that lasts, and without when the provider refuses that.
    pub async fn start(http: &girens_model::http::Client, provider: Provider) -> Result<Self> {
        let Some(endpoint) = provider.device_authorization_endpoint.clone() else {
            return Err(Error::Server(
                "this server does not let a device sign in with a code".into(),
            ));
        };
        let verifier = random_text(48)?;
        let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
        let mut answer = None;
        for scope in ["openid offline_access", "openid"] {
            let form = [
                ("client_id", CLIENT_ID),
                ("scope", scope),
                ("code_challenge", challenge.as_str()),
                ("code_challenge_method", "S256"),
            ];
            let response = match http.post(&endpoint).form(&form).send().await {
                Ok(response) => response,
                // A page is not shown why a provider refuses, as that
                // comes without leave to read it: to a page it looks as if
                // the provider was not reached. So the plain question is
                // tried before giving up.
                #[cfg(target_arch = "wasm32")]
                Err(_) if scope != "openid" => continue,
                Err(error) => return Err(error.into()),
            };
            let status = response.status();
            let text = response.text().await?;
            if status.is_success() {
                answer = Some(serde_json::from_str::<DeviceAnswer>(&text).map_err(|source| {
                    Error::Decode {
                        url: endpoint.clone(),
                        source,
                    }
                })?);
                break;
            }
            match serde_json::from_str::<Refusal>(&text) {
                Ok(refusal) if refusal.error == "invalid_scope" && scope != "openid" => {}
                Ok(refusal) => {
                    return Err(Error::Server(
                        refusal.error_description.unwrap_or(refusal.error),
                    ))
                }
                Err(_) => {
                    return Err(Error::Status {
                        status,
                        url: endpoint,
                    })
                }
            }
        }
        let Some(answer) = answer else {
            return Err(Error::Unauthorized);
        };
        Ok(Self {
            url: answer
                .verification_uri_complete
                .unwrap_or_else(|| answer.verification_uri.clone()),
            page: answer.verification_uri,
            code: answer.user_code,
            provider,
            device_code: answer.device_code,
            verifier,
            interval: Duration::from_secs(answer.interval.unwrap_or(5).max(1)),
            expires: Instant::now() + Duration::from_secs(answer.expires_in.unwrap_or(600)),
        })
    }

    /// Waits until the user has signed in on the other device, and gives
    /// the tokens. Dropping the future gives up the sign-in.
    pub async fn finish(mut self, http: &girens_model::http::Client) -> Result<Tokens> {
        loop {
            girens_model::time::sleep(self.interval).await;
            if let Some(tokens) = self.check(http).await? {
                return Ok(tokens);
            }
        }
    }

    /// How long to wait before asking [`Self::check`] once more.
    pub fn interval(&self) -> Duration {
        self.interval
    }

    /// Asks once whether the user has signed in on the other device by
    /// now, and gives the tokens when so. For a page, which asks time
    /// after time instead of waiting in [`Self::finish`]. An error means
    /// the code is no longer good.
    pub async fn check(&mut self, http: &girens_model::http::Client) -> Result<Option<Tokens>> {
        if Instant::now() >= self.expires {
            return Err(Error::Server("the code to sign in with has expired".into()));
        }
        let form = [
            ("grant_type", "urn:ietf:params:oauth:grant-type:device_code"),
            ("client_id", CLIENT_ID),
            ("device_code", self.device_code.as_str()),
            ("code_verifier", self.verifier.as_str()),
        ];
        let endpoint = self.provider.token_endpoint.clone();
        let response = http.post(&endpoint).form(&form).send().await?;
        let status = response.status();
        let text = response.text().await?;
        if status.is_success() {
            let response = serde_json::from_str(&text).map_err(|source| Error::Decode {
                url: endpoint.clone(),
                source,
            })?;
            return Tokens::new(response, None).map(Some);
        }
        let Ok(refusal) = serde_json::from_str::<Refusal>(&text) else {
            return Err(Error::Status {
                status,
                url: endpoint,
            });
        };
        match refusal.error.as_str() {
            // Not yet.
            "authorization_pending" => Ok(None),
            // Asked too often: the provider wants more time between.
            "slow_down" => {
                self.interval += Duration::from_secs(5);
                Ok(None)
            }
            "access_denied" => Err(Error::Unauthorized),
            "expired_token" => Err(Error::Server("the code to sign in with has expired".into())),
            _ => Err(Error::Server(
                refusal.error_description.unwrap_or(refusal.error),
            )),
        }
    }
}

fn random_text(bytes: usize) -> Result<String> {
    let mut buffer = vec![0u8; bytes];
    getrandom::fill(&mut buffer)
        .map_err(|err| Error::Server(format!("no random numbers: {err}")))?;
    Ok(URL_SAFE_NO_PAD.encode(buffer))
}

/// The question a sign-in asks the provider, and what tells its answer from
/// any other.
#[derive(Debug, Clone, serde::Serialize, Deserialize)]
struct Question {
    /// The page to sign in at.
    url: String,
    /// The same sign-in without the wish for a session that lasts; where
    /// the browser is sent when the provider refuses that wish.
    plain_url: String,
    redirect: String,
    state: String,
    verifier: String,
}

impl Question {
    /// With `ask_again` the provider asks who it is even when the browser
    /// is still signed in, to add another user.
    ///
    /// The provider is asked for a session that outlasts the one of the
    /// browser (`offline_access`), so that the user stays signed in. Not
    /// every provider grants that to this client; one that refuses sends
    /// the browser back, and it is then sent on to ask without.
    fn new(provider: &Provider, ask_again: bool, redirect: String) -> Result<Self> {
        let state = random_text(16)?;
        let verifier = random_text(48)?;
        let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));

        let page = |scope: &str| -> Result<String> {
            let mut url = Url::parse(&provider.authorization_endpoint)?;
            {
                let mut query = url.query_pairs_mut();
                query
                    .append_pair("response_type", "code")
                    .append_pair("client_id", CLIENT_ID)
                    .append_pair("redirect_uri", &redirect)
                    .append_pair("scope", scope)
                    .append_pair("state", &state)
                    .append_pair("code_challenge", &challenge)
                    .append_pair("code_challenge_method", "S256");
                if ask_again {
                    query.append_pair("prompt", "login");
                }
            }
            Ok(url.into())
        };
        // `openid` alone is what the other players ask, and what a provider
        // set up for Ister is sure to grant.
        let (url, plain_url) = (page("openid offline_access")?, page("openid")?);
        Ok(Self {
            url,
            plain_url,
            redirect,
            state,
            verifier,
        })
    }

    /// What the address the browser came back at says. `asked_plainly`
    /// tells whether the browser was sent to ask without a lasting session
    /// already.
    fn read_answer(&self, url: &Url, asked_plainly: bool) -> Option<Answer> {
        let value = |name: &str| {
            url.query_pairs()
                .find(|(key, _)| key == name)
                .map(|(_, value)| value.into_owned())
        };
        if let Some(error) = value("error") {
            // Once: a provider that also refuses the plain question has
            // another reason.
            if error == "invalid_scope" && !asked_plainly {
                return Some(Answer::AskPlainly);
            }
            let detail = value("error_description").unwrap_or(error);
            return Some(Answer::Failed(Error::Server(detail)));
        }
        let code = value("code")?;
        // Only the answer to the question that was asked counts.
        if value("state").as_deref() != Some(&self.state) {
            return Some(Answer::Failed(Error::Unauthorized));
        }
        Some(Answer::Code(code))
    }

    async fn trade(&self, http: &girens_model::http::Client, provider: &Provider, code: &str) -> Result<Tokens> {
        let form = [
            ("grant_type", "authorization_code"),
            ("client_id", CLIENT_ID),
            ("code", code),
            ("redirect_uri", self.redirect.as_str()),
            ("code_verifier", self.verifier.as_str()),
        ];
        request_tokens(http, provider, &form, None).await
    }
}

/// A sign-in by a page in the browser: the page goes to
/// [`PageLogin::url`] and is loaded anew when the provider sends the
/// browser back, so this is kept as text ([`PageLogin::written`]) meanwhile.
#[derive(Debug, Clone, serde::Serialize, Deserialize)]
pub struct PageLogin {
    provider: Provider,
    question: Question,
    asked_plainly: bool,
}

/// What a page that was loaded during a [`PageLogin`] has to do.
pub enum PageAnswer {
    /// The user signed in.
    Tokens(Tokens),
    /// Go to this address: the provider is asked once more, for less.
    Go(String),
}

impl PageLogin {
    /// Prepares a sign-in that comes back at `redirect`, the address of
    /// the page. With `ask_again` the provider asks who it is even when
    /// the browser is still signed in.
    pub fn start(provider: Provider, ask_again: bool, redirect: &str) -> Result<Self> {
        Ok(Self {
            question: Question::new(&provider, ask_again, redirect.to_owned())?,
            provider,
            asked_plainly: false,
        })
    }

    /// The page to sign in at.
    pub fn url(&self) -> &str {
        &self.question.url
    }

    /// The provider that is asked.
    pub fn provider(&self) -> &Provider {
        &self.provider
    }

    /// This sign-in as text, to keep while the browser is away.
    pub fn written(&self) -> String {
        serde_json::to_string(self).unwrap_or_default()
    }

    /// The sign-in that was kept as `text`.
    pub fn read(text: &str) -> Option<Self> {
        serde_json::from_str(text).ok()
    }

    /// Whether `address`, where the page was loaded at, is an answer of
    /// the provider.
    pub fn is_answer(address: &str) -> bool {
        Url::parse(address).is_ok_and(|url| {
            let has = |name: &str| url.query_pairs().any(|(key, _)| key == name);
            has("state") && (has("code") || has("error"))
        })
    }

    /// Trades what the provider sent along in `address` for tokens. When
    /// it says [`PageAnswer::Go`], keep this sign-in again before going.
    pub async fn finish(&mut self, http: &girens_model::http::Client, address: &str) -> Result<PageAnswer> {
        let url = Url::parse(address)?;
        match self.question.read_answer(&url, self.asked_plainly) {
            Some(Answer::Code(code)) => Ok(PageAnswer::Tokens(
                self.question.trade(http, &self.provider, &code).await?,
            )),
            Some(Answer::AskPlainly) => {
                self.asked_plainly = true;
                Ok(PageAnswer::Go(self.question.plain_url.clone()))
            }
            Some(Answer::Failed(err)) => Err(err),
            None => Err(Error::Server("the provider gave no answer".into())),
        }
    }
}

/// A sign-in under way: the user has to open [`Login::url`] in a browser,
/// and [`Login::finish`] waits for the browser to come back.
#[cfg(not(target_arch = "wasm32"))]
pub struct Login {
    /// The page to sign in at.
    pub url: String,
    provider: Provider,
    listener: TcpListener,
    question: Question,
    /// Whether the browser was sent to ask without a lasting session
    /// already.
    asked_plainly: std::sync::atomic::AtomicBool,
    pages: Pages,
}

/// What the browser shows when it comes back from the provider, in the
/// language of the user.
#[derive(Debug, Clone)]
pub struct Pages {
    pub signed_in: String,
    pub failed: String,
}

impl Default for Pages {
    fn default() -> Self {
        Self {
            signed_in: "You are signed in. You can close this page and return to Girens.".into(),
            failed: "Signing in did not work. Return to Girens to try again.".into(),
        }
    }
}

/// What a request of the browser turned out to be.
enum Answer {
    Code(String),
    Failed(Error),
    /// The provider does not hand out sessions that last: ask without.
    AskPlainly,
}

#[cfg(not(target_arch = "wasm32"))]
fn escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

#[cfg(not(target_arch = "wasm32"))]
impl Login {
    /// Prepares a sign-in. With `ask_again` the provider asks who it is
    /// even when the browser is still signed in, to add another user.
    pub async fn start(provider: Provider, ask_again: bool, pages: Pages) -> Result<Self> {
        let io = |source| Error::Io {
            path: "localhost".into(),
            source,
        };
        let listener = TcpListener::bind(("127.0.0.1", 0)).await.map_err(io)?;
        let port = listener.local_addr().map_err(io)?.port();
        // The form the other players use, which is what providers are set
        // up to allow.
        let question = Question::new(&provider, ask_again, format!("http://localhost:{port}"))?;
        Ok(Self {
            url: question.url.clone(),
            asked_plainly: std::sync::atomic::AtomicBool::new(false),
            pages,
            provider,
            listener,
            question,
        })
    }

    /// Waits for the browser to return from the provider and trades what it
    /// brings for tokens. Dropping the future gives up the sign-in.
    pub async fn finish(self, http: &girens_model::http::Client) -> Result<Tokens> {
        let code = loop {
            if let Some(answer) = self.next_answer().await? {
                break answer?;
            }
        };
        self.question.trade(http, &self.provider, &code).await
    }

    /// Handles one request of the browser. `None` when it was not the
    /// answer of the provider (browsers also ask for an icon), or when the
    /// browser was sent back to the provider to ask again.
    async fn next_answer(&self) -> Result<Option<Result<String>>> {
        let io = |source| Error::Io {
            path: self.question.redirect.clone(),
            source,
        };
        let (mut stream, _) = self.listener.accept().await.map_err(io)?;
        let mut buffer = vec![0u8; 8192];
        let mut length = 0;
        // The first line holds everything that matters. Whoever connects
        // and then says nothing does not keep the browser waiting.
        let first_line = async {
            while length < buffer.len() && !buffer[..length].contains(&b'\n') {
                match stream.read(&mut buffer[length..]).await {
                    Ok(0) | Err(_) => break,
                    Ok(read) => length += read,
                }
            }
        };
        if tokio::time::timeout(REQUEST_TIMEOUT, first_line).await.is_err() {
            return Ok(None);
        }
        let request = String::from_utf8_lossy(&buffer[..length]);
        let target = request.split_whitespace().nth(1).unwrap_or_default();
        let answer = Url::parse(&format!("{}{target}", self.question.redirect))
            .ok()
            .and_then(|url| self.read_answer(&url));
        let response = match &answer {
            Some(Answer::AskPlainly) => format!(
                "HTTP/1.1 302 Found\r\nLocation: {}\r\nContent-Length: 0\r\n\
                 Connection: close\r\n\r\n",
                self.question.plain_url
            ),
            other => {
                let (status, text) = match other {
                    Some(Answer::Code(_)) => ("200 OK", self.pages.signed_in.as_str()),
                    Some(_) => ("400 Bad Request", self.pages.failed.as_str()),
                    None => ("404 Not Found", ""),
                };
                let body = format!(
                    "<!doctype html><meta charset=utf-8>\
                     <meta name=viewport content=\"width=device-width\"><title>Girens</title>\
                     <style>body{{font:1.1rem system-ui,sans-serif;display:grid;place-items:center;\
                     min-height:90vh;margin:0;background:#fafafa;color:#222}}\
                     main{{max-width:28rem;padding:2rem;text-align:center}}h1{{font-size:1.6rem}}\
                     @media(prefers-color-scheme:dark){{body{{background:#222;color:#eee}}}}</style>\
                     <main><h1>Girens</h1><p>{}</p></main>",
                    escape(text)
                );
                format!(
                    "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\n\
                     Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                )
            }
        };
        let _ = stream.write_all(response.as_bytes()).await;
        let _ = stream.shutdown().await;
        Ok(match answer {
            Some(Answer::Code(code)) => Some(Ok(code)),
            Some(Answer::Failed(err)) => Some(Err(err)),
            Some(Answer::AskPlainly) | None => None,
        })
    }

    fn read_answer(&self, url: &Url) -> Option<Answer> {
        use std::sync::atomic::Ordering;
        let answer = self
            .question
            .read_answer(url, self.asked_plainly.load(Ordering::Acquire));
        // Whatever the provider said, the next refusal is final.
        if url.query_pairs().any(|(key, _)| key == "error") {
            self.asked_plainly.store(true, Ordering::Release);
        }
        answer
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_scheme_follows_the_address() {
        assert_eq!(with_scheme("localhost:8080"), "http://localhost:8080");
        assert_eq!(with_scheme("192.168.1.5/api/"), "http://192.168.1.5/api");
        assert_eq!(with_scheme("media.example.org"), "https://media.example.org");
        assert_eq!(with_scheme(" http://nas.lan/ "), "http://nas.lan");
        assert_eq!(with_scheme("nas:8080"), "http://nas:8080");
        assert_eq!(with_scheme("media.local/api"), "http://media.local/api");
        assert_eq!(with_scheme("Server.LAN"), "http://Server.LAN");
        assert_eq!(with_scheme("[fd00::5]:8080"), "http://[fd00::5]:8080");
        assert_eq!(with_scheme("fd00::5"), "http://[fd00::5]");
        assert_eq!(with_scheme("local.example.org:8443"), "https://local.example.org:8443");
    }
}
