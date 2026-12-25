//! HTTP that something else carries: the system the application runs on.
//!
//! An Apple Watch lets an application open no connection of its own; only
//! the requests of the system reach a server from there. So where this is
//! built in, a request is handed to a [`Transport`] the application gives,
//! and what is here has the shape of the client the rest of Girens is
//! written against, for as much of it as Girens uses.

use std::fmt;
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, OnceLock, RwLock};
use std::time::Duration;

use bytes::Bytes;
use reqwest::header::{HeaderMap, HeaderName, HeaderValue, AUTHORIZATION, CONTENT_LENGTH, CONTENT_TYPE};
use reqwest::{Method, StatusCode, Url};
use serde::de::DeserializeOwned;
use serde::Serialize;

/// Something that comes later, and may be waited for on any thread.
pub type Pending<T> = Pin<Box<dyn Future<Output = T> + Send>>;

/// A request as it is handed over.
#[derive(Debug, Clone)]
pub struct Sent {
    pub method: String,
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub body: Option<Vec<u8>>,
    /// How long all of it may take.
    pub timeout: Option<Duration>,
    /// How long the server may stay silent.
    pub idle: Option<Duration>,
    /// Whether a server that sends on to another address is followed there.
    pub follow: bool,
}

/// The start of an answer: what the server said of it, and the way to what
/// it sent.
pub struct Answered {
    pub status: u16,
    /// Where the answer came from, after any redirections.
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub body: Box<dyn Incoming>,
}

/// What a server sends, a piece at a time. Dropping it gives up on the rest.
pub trait Incoming: Send {
    /// The next piece; `None` when all of it came.
    fn next(&mut self) -> Pending<Result<Option<Vec<u8>>, Failure>>;
}

/// Why a request did not get an answer, or not all of it.
#[derive(Debug, Clone)]
pub struct Failure {
    /// It took too long.
    pub timeout: bool,
    pub text: String,
}

/// What carries the requests.
pub trait Transport: Send + Sync {
    fn send(&self, request: Sent) -> Pending<Result<Answered, Failure>>;
}

fn transport() -> &'static RwLock<Option<Arc<dyn Transport>>> {
    static TRANSPORT: OnceLock<RwLock<Option<Arc<dyn Transport>>>> = OnceLock::new();
    TRANSPORT.get_or_init(|| RwLock::new(None))
}

/// Has every request from now on carried by `carrier`.
pub fn carry_by(carrier: Arc<dyn Transport>) {
    if let Ok(mut transport) = transport().write() {
        *transport = Some(carrier);
    }
}

/// What went wrong with a request.
#[derive(Debug)]
pub struct Error {
    kind: Kind,
    text: String,
    status: Option<StatusCode>,
}

#[derive(Debug, PartialEq, Eq)]
enum Kind {
    Builder,
    Request,
    Timeout,
    Status,
    Body,
    Decode,
}

impl Error {
    fn new(kind: Kind, text: impl fmt::Display) -> Self {
        Self {
            kind,
            text: text.to_string(),
            status: None,
        }
    }

    fn failed(failure: Failure, kind: Kind) -> Self {
        Self::new(if failure.timeout { Kind::Timeout } else { kind }, failure.text)
    }

    pub fn is_timeout(&self) -> bool {
        self.kind == Kind::Timeout
    }

    pub fn is_connect(&self) -> bool {
        self.kind == Kind::Request
    }

    pub fn is_status(&self) -> bool {
        self.kind == Kind::Status
    }

    pub fn is_decode(&self) -> bool {
        self.kind == Kind::Decode
    }

    pub fn status(&self) -> Option<StatusCode> {
        self.status
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.text)
    }
}

impl std::error::Error for Error {}

/// What can be made a URL of.
pub trait IntoUrl {
    fn into_url(self) -> Result<Url, Error>;
}

impl IntoUrl for Url {
    fn into_url(self) -> Result<Url, Error> {
        Ok(self)
    }
}

impl IntoUrl for &Url {
    fn into_url(self) -> Result<Url, Error> {
        Ok(self.clone())
    }
}

impl IntoUrl for &str {
    fn into_url(self) -> Result<Url, Error> {
        Url::parse(self).map_err(|err| Error::new(Kind::Builder, err))
    }
}

impl IntoUrl for &String {
    fn into_url(self) -> Result<Url, Error> {
        self.as_str().into_url()
    }
}

impl IntoUrl for String {
    fn into_url(self) -> Result<Url, Error> {
        self.as_str().into_url()
    }
}

/// What is sent along with a request.
#[derive(Debug, Clone, Default)]
pub struct Body(Vec<u8>);

impl From<Vec<u8>> for Body {
    fn from(bytes: Vec<u8>) -> Self {
        Self(bytes)
    }
}

impl From<Bytes> for Body {
    fn from(bytes: Bytes) -> Self {
        Self(bytes.to_vec())
    }
}

impl From<String> for Body {
    fn from(text: String) -> Self {
        Self(text.into_bytes())
    }
}

impl From<&'static str> for Body {
    fn from(text: &'static str) -> Self {
        Self(text.as_bytes().to_vec())
    }
}

impl From<&'static [u8]> for Body {
    fn from(bytes: &'static [u8]) -> Self {
        Self(bytes.to_vec())
    }
}

#[derive(Debug, Default)]
struct Settings {
    headers: HeaderMap,
    timeout: Option<Duration>,
    idle: Option<Duration>,
    /// Whether an answer may come compressed.
    plain: bool,
    /// Whether a server that sends on elsewhere is left at that.
    stay: bool,
}

/// How a [`Client`] is set up. What only matters to a client that opens
/// its own connections is taken and left unused.
#[derive(Debug, Default)]
pub struct ClientBuilder {
    settings: Settings,
}

impl ClientBuilder {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn default_headers(mut self, headers: HeaderMap) -> Self {
        self.settings.headers.extend(headers);
        self
    }

    pub fn timeout(mut self, timeout: Duration) -> Self {
        self.settings.timeout = Some(timeout);
        self
    }

    /// The system knows no limit for the connecting alone: the silence of a
    /// server that does not answer is cut short by `read_timeout`.
    pub fn connect_timeout(self, _timeout: Duration) -> Self {
        self
    }

    pub fn read_timeout(mut self, timeout: Duration) -> Self {
        self.settings.idle = Some(timeout);
        self
    }

    pub fn tcp_keepalive(self, _every: Duration) -> Self {
        self
    }

    /// The only policy Girens ever gives is to follow nowhere, so that is
    /// what giving one means here.
    pub fn redirect(mut self, _policy: reqwest::redirect::Policy) -> Self {
        self.settings.stay = true;
        self
    }

    pub fn gzip(mut self, allowed: bool) -> Self {
        self.settings.plain = !allowed;
        self
    }

    pub fn build(self) -> Result<Client, Error> {
        Ok(Client {
            settings: Arc::new(self.settings),
        })
    }
}

/// Sends requests, with what was set for all of them.
#[derive(Debug, Clone, Default)]
pub struct Client {
    settings: Arc<Settings>,
}

impl Client {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn builder() -> ClientBuilder {
        ClientBuilder::new()
    }

    pub fn request(&self, method: Method, url: impl IntoUrl) -> RequestBuilder {
        RequestBuilder {
            client: self.clone(),
            parts: url.into_url().map(|url| Parts {
                method,
                url,
                headers: HeaderMap::new(),
                body: None,
                timeout: None,
            }),
        }
    }

    pub fn get(&self, url: impl IntoUrl) -> RequestBuilder {
        self.request(Method::GET, url)
    }

    pub fn post(&self, url: impl IntoUrl) -> RequestBuilder {
        self.request(Method::POST, url)
    }

    pub fn put(&self, url: impl IntoUrl) -> RequestBuilder {
        self.request(Method::PUT, url)
    }

    pub fn patch(&self, url: impl IntoUrl) -> RequestBuilder {
        self.request(Method::PATCH, url)
    }

    pub fn delete(&self, url: impl IntoUrl) -> RequestBuilder {
        self.request(Method::DELETE, url)
    }

    pub fn head(&self, url: impl IntoUrl) -> RequestBuilder {
        self.request(Method::HEAD, url)
    }
}

/// Fetches `url` with a client of its own.
pub async fn get(url: impl IntoUrl) -> Result<Response, Error> {
    Client::new().get(url).send().await
}

#[derive(Debug)]
struct Parts {
    method: Method,
    url: Url,
    headers: HeaderMap,
    body: Option<Vec<u8>>,
    timeout: Option<Duration>,
}

/// A request that is being put together.
#[derive(Debug)]
#[must_use = "a request does nothing until it is sent"]
pub struct RequestBuilder {
    client: Client,
    parts: Result<Parts, Error>,
}

impl RequestBuilder {
    fn change(mut self, change: impl FnOnce(&mut Parts) -> Result<(), Error>) -> Self {
        if let Ok(parts) = &mut self.parts {
            if let Err(err) = change(parts) {
                self.parts = Err(err);
            }
        }
        self
    }

    pub fn header<K, V>(self, name: K, value: V) -> Self
    where
        K: TryInto<HeaderName>,
        K::Error: fmt::Display,
        V: TryInto<HeaderValue>,
        V::Error: fmt::Display,
    {
        self.change(|parts| {
            let name = name.try_into().map_err(|err| Error::new(Kind::Builder, err))?;
            let value = value.try_into().map_err(|err| Error::new(Kind::Builder, err))?;
            parts.headers.append(name, value);
            Ok(())
        })
    }

    pub fn headers(self, headers: HeaderMap) -> Self {
        self.change(|parts| {
            // As the client this stands in for: what is given replaces what
            // was there under the same name.
            let mut replaced = std::collections::HashSet::new();
            for (name, value) in &headers {
                if replaced.insert(name.clone()) {
                    parts.headers.remove(name);
                }
                parts.headers.append(name.clone(), value.clone());
            }
            Ok(())
        })
    }

    pub fn bearer_auth(self, token: impl fmt::Display) -> Self {
        self.header(AUTHORIZATION, format!("Bearer {token}"))
    }

    pub fn query<T: Serialize + ?Sized>(self, query: &T) -> Self {
        self.change(|parts| {
            let mut pairs = parts.url.query_pairs_mut();
            let written = query
                .serialize(serde_urlencoded::Serializer::new(&mut pairs))
                .map(|_| ())
                .map_err(|err| err.to_string());
            drop(pairs);
            written.map_err(|err| Error::new(Kind::Builder, err))?;
            if parts.url.query() == Some("") {
                parts.url.set_query(None);
            }
            Ok(())
        })
    }

    pub fn json<T: Serialize + ?Sized>(self, json: &T) -> Self {
        self.change(|parts| {
            parts.body = Some(serde_json::to_vec(json).map_err(|err| Error::new(Kind::Builder, err))?);
            if !parts.headers.contains_key(CONTENT_TYPE) {
                parts
                    .headers
                    .insert(CONTENT_TYPE, HeaderValue::from_static("application/json"));
            }
            Ok(())
        })
    }

    pub fn form<T: Serialize + ?Sized>(self, form: &T) -> Self {
        self.change(|parts| {
            let body = serde_urlencoded::to_string(form).map_err(|err| Error::new(Kind::Builder, err))?;
            parts.body = Some(body.into_bytes());
            if !parts.headers.contains_key(CONTENT_TYPE) {
                parts.headers.insert(
                    CONTENT_TYPE,
                    HeaderValue::from_static("application/x-www-form-urlencoded"),
                );
            }
            Ok(())
        })
    }

    pub fn body(self, body: impl Into<Body>) -> Self {
        self.change(|parts| {
            parts.body = Some(body.into().0);
            Ok(())
        })
    }

    pub fn timeout(self, timeout: Duration) -> Self {
        self.change(|parts| {
            parts.timeout = Some(timeout);
            Ok(())
        })
    }

    pub async fn send(self) -> Result<Response, Error> {
        let parts = self.parts?;
        let settings = &self.client.settings;
        let mut headers = settings.headers.clone();
        let mut replaced = std::collections::HashSet::new();
        for (name, value) in &parts.headers {
            // What a request says of itself goes before what is said for all.
            if replaced.insert(name.clone()) {
                headers.remove(name);
            }
            headers.append(name.clone(), value.clone());
        }
        if settings.plain && !headers.contains_key(reqwest::header::ACCEPT_ENCODING) {
            headers.insert(
                reqwest::header::ACCEPT_ENCODING,
                HeaderValue::from_static("identity"),
            );
        }
        let mut told = Vec::with_capacity(headers.len());
        for (name, value) in &headers {
            let value = value
                .to_str()
                .map_err(|err| Error::new(Kind::Builder, format!("header {name}: {err}")))?;
            told.push((name.as_str().to_owned(), value.to_owned()));
        }
        let carrier = transport().read().ok().and_then(|transport| transport.clone());
        // Where the usual client works too, it carries what nothing else was
        // given for: that is how this is tried.
        #[cfg(all(not(target_os = "watchos"), not(target_arch = "wasm32")))]
        let carrier = carrier.or_else(|| {
            static USUAL: OnceLock<Arc<dyn Transport>> = OnceLock::new();
            Some(USUAL.get_or_init(|| Arc::new(loopback::Loopback::default())).clone())
        });
        let carrier = carrier.ok_or_else(|| Error::new(Kind::Request, "nothing carries requests yet"))?;
        let sent = Sent {
            method: parts.method.as_str().to_owned(),
            url: parts.url.as_str().to_owned(),
            headers: told,
            body: parts.body,
            timeout: parts.timeout.or(settings.timeout),
            idle: settings.idle,
            follow: !settings.stay,
        };
        let answered = carrier
            .send(sent)
            .await
            .map_err(|failure| Error::failed(failure, Kind::Request))?;
        let status = StatusCode::from_u16(answered.status)
            .map_err(|err| Error::new(Kind::Request, format!("status {}: {err}", answered.status)))?;
        let mut headers = HeaderMap::new();
        for (name, value) in answered.headers {
            if let (Ok(name), Ok(value)) = (
                HeaderName::from_bytes(name.as_bytes()),
                HeaderValue::from_str(&value),
            ) {
                headers.append(name, value);
            }
        }
        Ok(Response {
            status,
            url: Url::parse(&answered.url).unwrap_or(parts.url),
            headers,
            body: answered.body,
        })
    }
}

/// What a server answered. Its body is read once.
pub struct Response {
    status: StatusCode,
    url: Url,
    headers: HeaderMap,
    body: Box<dyn Incoming>,
}

impl fmt::Debug for Response {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Response")
            .field("status", &self.status)
            .field("url", &self.url.as_str())
            .finish()
    }
}

impl Response {
    pub fn status(&self) -> StatusCode {
        self.status
    }

    pub fn url(&self) -> &Url {
        &self.url
    }

    pub fn headers(&self) -> &HeaderMap {
        &self.headers
    }

    /// How much is still to come, when the server said so and what comes
    /// is as it said: an answer the system unpacked is longer than that.
    pub fn content_length(&self) -> Option<u64> {
        if self.headers.contains_key(reqwest::header::CONTENT_ENCODING) {
            return None;
        }
        self.headers.get(CONTENT_LENGTH)?.to_str().ok()?.trim().parse().ok()
    }

    pub fn error_for_status(self) -> Result<Self, Error> {
        if self.status.is_client_error() || self.status.is_server_error() {
            let mut error = Error::new(Kind::Status, format!("HTTP status {}", self.status));
            error.status = Some(self.status);
            return Err(error);
        }
        Ok(self)
    }

    pub async fn chunk(&mut self) -> Result<Option<Bytes>, Error> {
        loop {
            match self.body.next().await {
                // Nothing in a piece is not the end.
                Ok(Some(piece)) if piece.is_empty() => continue,
                Ok(piece) => return Ok(piece.map(Bytes::from)),
                Err(failure) => return Err(Error::failed(failure, Kind::Body)),
            }
        }
    }

    pub async fn bytes(mut self) -> Result<Bytes, Error> {
        let mut all = Vec::new();
        while let Some(piece) = self.chunk().await? {
            all.extend_from_slice(&piece);
        }
        Ok(Bytes::from(all))
    }

    pub async fn text(self) -> Result<String, Error> {
        let bytes = self.bytes().await?;
        Ok(String::from_utf8_lossy(&bytes).into_owned())
    }

    pub async fn json<T: DeserializeOwned>(self) -> Result<T, Error> {
        let bytes = self.bytes().await?;
        serde_json::from_slice(&bytes).map_err(|err| Error::new(Kind::Decode, err))
    }
}

/// Carries the requests with the client the rest of the world is built
/// with: to try what is here where that works too.
#[cfg(all(not(target_os = "watchos"), not(target_arch = "wasm32")))]
pub mod loopback {
    use super::{Answered, Failure, Incoming, Pending, Sent, Transport};

    pub struct Loopback {
        client: reqwest::Client,
        /// One that follows no server elsewhere.
        staying: reqwest::Client,
    }

    impl Default for Loopback {
        fn default() -> Self {
            Self {
                client: reqwest::Client::new(),
                staying: reqwest::Client::builder()
                    .redirect(reqwest::redirect::Policy::none())
                    .build()
                    .unwrap_or_default(),
            }
        }
    }

    /// The answer is shared with what waits for its next piece: there is no
    /// telling how long that lives.
    struct Body(std::sync::Arc<tokio::sync::Mutex<reqwest::Response>>);

    impl Incoming for Body {
        fn next(&mut self) -> Pending<Result<Option<Vec<u8>>, Failure>> {
            let response = self.0.clone();
            Box::pin(async move {
                let piece = response.lock().await.chunk().await.map_err(failure)?;
                Ok(piece.map(|piece| piece.to_vec()))
            })
        }
    }

    fn failure(err: reqwest::Error) -> Failure {
        Failure {
            timeout: err.is_timeout(),
            text: err.to_string(),
        }
    }

    impl Transport for Loopback {
        fn send(&self, request: Sent) -> Pending<Result<Answered, Failure>> {
            let client = if request.follow { self.client.clone() } else { self.staying.clone() };
            Box::pin(async move {
                let method = reqwest::Method::from_bytes(request.method.as_bytes()).map_err(|err| Failure {
                    timeout: false,
                    text: err.to_string(),
                })?;
                let mut sending = client.request(method, &request.url);
                for (name, value) in &request.headers {
                    sending = sending.header(name, value);
                }
                if let Some(body) = request.body {
                    sending = sending.body(body);
                }
                if let Some(timeout) = request.timeout {
                    sending = sending.timeout(timeout);
                }
                let response = sending.send().await.map_err(failure)?;
                Ok(Answered {
                    status: response.status().as_u16(),
                    url: response.url().as_str().to_owned(),
                    headers: response
                        .headers()
                        .iter()
                        .filter_map(|(name, value)| Some((name.as_str().to_owned(), value.to_str().ok()?.to_owned())))
                        .collect(),
                    body: Box::new(Body(std::sync::Arc::new(tokio::sync::Mutex::new(response)))),
                })
            })
        }
    }
}
