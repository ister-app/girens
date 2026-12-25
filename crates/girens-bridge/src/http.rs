//! The requests of the core, carried by the application.
//!
//! An Apple Watch lets an application open no connection of its own: only
//! the requests of the system reach a server from there. The application
//! gives an [`HttpHost`] that makes those, and every request of the core
//! goes through it (see `girens_model::http`). Elsewhere the core reaches a
//! server by itself and nothing is carried, unless the feature
//! `system-http` asks for it, to try this where it is easier to look at.

#![cfg_attr(not(any(target_os = "watchos", feature = "system-http")), allow(dead_code))]

use std::sync::{Arc, Mutex};

use tokio::sync::{mpsc, oneshot};

/// One line of what is said along with a request or an answer.
#[derive(Debug, Clone, uniffi::Record)]
pub struct HttpHeader {
    pub name: String,
    pub value: String,
}

/// A request for the application to make.
#[derive(Debug, Clone, uniffi::Record)]
pub struct HttpRequest {
    /// What it is known by, to give up on it.
    pub id: u64,
    pub method: String,
    pub url: String,
    pub headers: Vec<HttpHeader>,
    pub body: Option<Vec<u8>>,
    /// How long all of it may take, in milliseconds.
    pub timeout_ms: Option<u64>,
    /// How long the server may stay silent, in milliseconds.
    pub idle_ms: Option<u64>,
    /// Whether a server that sends on to another address is followed there.
    pub follow: bool,
}

/// Makes the requests of the core.
#[uniffi::export(with_foreign)]
pub trait HttpHost: Send + Sync {
    /// Makes `request`, and tells `answer` what comes of it: `head` once,
    /// `data` for every piece that comes, and `done` at the end, whatever
    /// that end is.
    fn start(&self, request: HttpRequest, answer: Arc<HttpAnswer>);
    /// The core no longer waits for the request `id`.
    fn cancel(&self, id: u64);
}

/// Why a request ended before all of its answer came.
#[derive(Debug, Clone)]
pub(crate) struct Broke {
    pub(crate) timeout: bool,
    pub(crate) text: String,
}

/// What the server said first.
pub(crate) struct Head {
    pub(crate) status: u16,
    pub(crate) url: String,
    pub(crate) headers: Vec<HttpHeader>,
}

/// Where the application tells what comes of a request.
#[derive(uniffi::Object)]
pub struct HttpAnswer {
    head: Mutex<Option<oneshot::Sender<Result<Head, Broke>>>>,
    pieces: mpsc::UnboundedSender<Result<Vec<u8>, Broke>>,
}

/// The side of an answer the core waits on.
pub(crate) struct Waited {
    pub(crate) head: oneshot::Receiver<Result<Head, Broke>>,
    pub(crate) pieces: mpsc::UnboundedReceiver<Result<Vec<u8>, Broke>>,
}

impl HttpAnswer {
    pub(crate) fn new() -> (Arc<Self>, Waited) {
        let (head, head_waited) = oneshot::channel();
        let (pieces, pieces_waited) = mpsc::unbounded_channel();
        let answer = Arc::new(Self {
            head: Mutex::new(Some(head)),
            pieces,
        });
        (
            answer,
            Waited {
                head: head_waited,
                pieces: pieces_waited,
            },
        )
    }

    fn take_head(&self) -> Option<oneshot::Sender<Result<Head, Broke>>> {
        self.head.lock().ok().and_then(|mut head| head.take())
    }
}

#[uniffi::export]
impl HttpAnswer {
    /// The server answered: what it said of its answer.
    pub fn head(&self, status: u16, url: String, headers: Vec<HttpHeader>) {
        if let Some(head) = self.take_head() {
            let _ = head.send(Ok(Head { status, url, headers }));
        }
    }

    /// A piece of what the server sent.
    pub fn data(&self, bytes: Vec<u8>) {
        let _ = self.pieces.send(Ok(bytes));
    }

    /// The request is over: all of it came, or with `error` it broke off,
    /// and `timeout` says whether that was for taking too long.
    pub fn done(&self, error: Option<String>, timeout: bool) {
        let broke = error.map(|text| Broke { timeout, text });
        if let Some(head) = self.take_head() {
            // Over before the server said anything.
            let _ = head.send(Err(broke.clone().unwrap_or(Broke {
                timeout: false,
                text: "the request ended without an answer".into(),
            })));
        }
        if let Some(broke) = broke {
            let _ = self.pieces.send(Err(broke));
        }
        // What waits for more finds the end once this is dropped by the
        // application; an empty piece tells it at once.
        let _ = self.pieces.send(Ok(Vec::new()));
    }
}

/// Has every request of the core made by `host` from now on. It does
/// nothing where the core reaches a server by itself.
#[uniffi::export]
pub fn carry_http_by(host: Arc<dyn HttpHost>) {
    #[cfg(any(target_os = "watchos", feature = "system-http"))]
    carried::install(host);
    #[cfg(not(any(target_os = "watchos", feature = "system-http")))]
    drop(host);
}

/// Whether the requests of the core are made by the application.
#[uniffi::export]
pub fn http_is_carried() -> bool {
    cfg!(any(target_os = "watchos", feature = "system-http"))
}

#[cfg(any(target_os = "watchos", feature = "system-http"))]
mod carried {
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::sync::Arc;

    use girens_model::http::system::{Answered, Failure, Incoming, Pending, Sent, Transport};
    use tokio::sync::{mpsc, Mutex};

    use super::{Broke, HttpAnswer, HttpHeader, HttpHost, HttpRequest};

    struct Carrier {
        host: Arc<dyn HttpHost>,
        next: AtomicU64,
    }

    pub(super) fn install(host: Arc<dyn HttpHost>) {
        girens_model::http::system::carry_by(Arc::new(Carrier {
            host,
            next: AtomicU64::new(1),
        }));
    }

    fn failure(broke: Broke) -> Failure {
        Failure {
            timeout: broke.timeout,
            text: broke.text,
        }
    }

    /// Gives up on the request when nobody waits for it any more.
    struct Request {
        host: Arc<dyn HttpHost>,
        id: u64,
        over: bool,
    }

    impl Drop for Request {
        fn drop(&mut self) {
            if !self.over {
                self.host.cancel(self.id);
            }
        }
    }

    struct Body {
        pieces: Arc<Mutex<mpsc::UnboundedReceiver<Result<Vec<u8>, Broke>>>>,
        request: Arc<std::sync::Mutex<Request>>,
        /// Kept until the body is: the application tells it what comes.
        _answer: Arc<HttpAnswer>,
    }

    impl Incoming for Body {
        fn next(&mut self) -> Pending<Result<Option<Vec<u8>>, Failure>> {
            let pieces = self.pieces.clone();
            let request = self.request.clone();
            Box::pin(async move {
                let over = |request: &Arc<std::sync::Mutex<Request>>| {
                    if let Ok(mut request) = request.lock() {
                        request.over = true;
                    }
                };
                match pieces.lock().await.recv().await {
                    // The empty piece that says all of it came.
                    Some(Ok(piece)) if piece.is_empty() => {
                        over(&request);
                        Ok(None)
                    }
                    Some(Ok(piece)) => Ok(Some(piece)),
                    Some(Err(broke)) => {
                        over(&request);
                        Err(failure(broke))
                    }
                    None => {
                        over(&request);
                        Ok(None)
                    }
                }
            })
        }
    }

    impl Transport for Carrier {
        fn send(&self, sent: Sent) -> Pending<Result<Answered, Failure>> {
            let id = self.next.fetch_add(1, Ordering::Relaxed);
            let host = self.host.clone();
            Box::pin(async move {
                let (answer, waited) = HttpAnswer::new();
                let request = Arc::new(std::sync::Mutex::new(Request {
                    host: host.clone(),
                    id,
                    over: false,
                }));
                let millis = |time: std::time::Duration| u64::try_from(time.as_millis()).unwrap_or(u64::MAX);
                host.start(
                    HttpRequest {
                        id,
                        method: sent.method,
                        url: sent.url,
                        headers: sent
                            .headers
                            .into_iter()
                            .map(|(name, value)| HttpHeader { name, value })
                            .collect(),
                        body: sent.body,
                        timeout_ms: sent.timeout.map(millis),
                        idle_ms: sent.idle.map(millis),
                        follow: sent.follow,
                    },
                    answer.clone(),
                );
                let head = match waited.head.await {
                    Ok(Ok(head)) => head,
                    Ok(Err(broke)) => {
                        if let Ok(mut request) = request.lock() {
                            request.over = true;
                        }
                        return Err(failure(broke));
                    }
                    Err(_) => {
                        return Err(Failure {
                            timeout: false,
                            text: "the request was dropped".into(),
                        })
                    }
                };
                Ok(Answered {
                    status: head.status,
                    url: head.url,
                    headers: head
                        .headers
                        .into_iter()
                        .map(|header| (header.name, header.value))
                        .collect(),
                    body: Box::new(Body {
                        pieces: Arc::new(Mutex::new(waited.pieces)),
                        request,
                        _answer: answer,
                    }),
                })
            })
        }
    }
}
