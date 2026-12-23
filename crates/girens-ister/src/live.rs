//! What the server tells by itself: one websocket per server that carries
//! every subscription, in the `graphql-transport-ws` protocol.
//!
//! The connection is only kept while something is subscribed. When it is
//! lost it is made again, and each subscription is told so with
//! [`Update::Resumed`]: the server repeats nothing of what was missed, so
//! whoever listens asks for the state as it is now.

use std::collections::BTreeMap;
use std::future::Future;
use std::marker::PhantomData;
use std::pin::Pin;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use girens_model::time::{timeout, Duration, Instant};
use girens_model::Result;
use serde::de::DeserializeOwned;
use serde_json::{json, Value};
use tokio::sync::mpsc;

use crate::socket::{Frame, Socket};

/// The wait before the first new attempt; it doubles up to [`LONGEST_WAIT`].
const FIRST_WAIT: Duration = Duration::from_secs(1);
const LONGEST_WAIT: Duration = Duration::from_secs(30);
/// How long the server may take to accept the connection.
const ACCEPT_TIME: Duration = Duration::from_secs(30);
/// The server sends something at least every 25 seconds; a connection
/// that is silent this long is gone.
const SILENCE: Duration = Duration::from_secs(70);

/// Gives the token to connect with; the argument is one the server just
/// refused.
pub type Tokens = Arc<dyn Fn(Option<String>) -> TokenFuture + Send + Sync>;

/// What [`Tokens`] answers with. In a browser everything stays on one
/// thread, and what waits for a request cannot leave it.
#[cfg(not(target_arch = "wasm32"))]
pub type TokenFuture = Pin<Box<dyn Future<Output = Result<String>> + Send>>;
#[cfg(target_arch = "wasm32")]
pub type TokenFuture = Pin<Box<dyn Future<Output = Result<String>>>>;

/// What a subscription gives.
#[derive(Debug, Clone, PartialEq)]
pub enum Update<T> {
    /// The subscription is open, for the first time or again after the
    /// connection was lost: what was told in between is missed.
    Resumed,
    Item(T),
}

enum Signal {
    Resumed,
    Item(Value),
}

enum Request {
    Subscribe {
        id: u64,
        document: String,
        variables: Value,
        sink: mpsc::UnboundedSender<Signal>,
    },
    Unsubscribe(u64),
}

struct Subscribed {
    document: String,
    variables: Value,
    sink: mpsc::UnboundedSender<Signal>,
}

/// An open subscription; dropping it ends it.
pub struct Subscription<T> {
    id: u64,
    signals: mpsc::UnboundedReceiver<Signal>,
    requests: mpsc::UnboundedSender<Request>,
    item: PhantomData<fn() -> T>,
}

impl<T: DeserializeOwned> Subscription<T> {
    /// The next thing told; `None` when the server ended or refused the
    /// subscription.
    pub async fn next(&mut self) -> Option<Update<T>> {
        loop {
            match self.signals.recv().await? {
                Signal::Resumed => return Some(Update::Resumed),
                Signal::Item(value) => match serde_json::from_value(value) {
                    Ok(item) => return Some(Update::Item(item)),
                    Err(err) => log::warn!("Could not read what the server told: {err}"),
                },
            }
        }
    }
}

impl<T: DeserializeOwned> Subscription<T> {
    /// What was told already and waits to be heard; `None` when nothing
    /// does.
    pub fn waiting(&mut self) -> Option<Update<T>> {
        loop {
            match self.signals.try_recv().ok()? {
                Signal::Resumed => return Some(Update::Resumed),
                Signal::Item(value) => match serde_json::from_value(value) {
                    Ok(item) => return Some(Update::Item(item)),
                    Err(err) => log::warn!("Could not read what the server told: {err}"),
                },
            }
        }
    }
}

impl<T> Drop for Subscription<T> {
    fn drop(&mut self) {
        let _ = self.requests.send(Request::Unsubscribe(self.id));
    }
}

/// The connection subscriptions are opened on.
pub struct Channel {
    requests: mpsc::UnboundedSender<Request>,
    next_id: AtomicU64,
}

impl Channel {
    /// For the API at `api_url`. Must be called within a Tokio runtime,
    /// except in a browser; nothing is connected until something subscribes.
    pub fn new(api_url: &str, tokens: Tokens) -> Self {
        let (requests, receiver) = mpsc::unbounded_channel();
        let run = run(socket_url(api_url), tokens, receiver);
        #[cfg(not(target_arch = "wasm32"))]
        tokio::spawn(run);
        #[cfg(target_arch = "wasm32")]
        wasm_bindgen_futures::spawn_local(run);
        Self {
            requests,
            next_id: AtomicU64::new(1),
        }
    }

    /// Opens a subscription. Each item is the value of the one field the
    /// document asks for.
    pub fn subscribe<T: DeserializeOwned>(&self, document: &str, variables: Value) -> Subscription<T> {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let (sink, signals) = mpsc::unbounded_channel();
        let _ = self.requests.send(Request::Subscribe {
            id,
            document: document.to_owned(),
            variables,
            sink,
        });
        Subscription {
            id,
            signals,
            requests: self.requests.clone(),
            item: PhantomData,
        }
    }
}

/// Where the websocket of the API at `api_url` is.
fn socket_url(api_url: &str) -> String {
    let url = api_url.trim_end_matches('/');
    let url = match url.split_once("://") {
        Some(("https", rest)) => format!("wss://{rest}"),
        Some((_, rest)) => format!("ws://{rest}"),
        None => format!("wss://{url}"),
    };
    format!("{url}/graphql")
}

/// How a connection ended.
enum End {
    /// Nobody can subscribe any more.
    Closed,
    /// Nothing is subscribed.
    Idle,
    Lost {
        /// Whether the server had accepted the connection.
        accepted: bool,
        /// Whether the server refused the token.
        refused: bool,
    },
}

/// Takes a request into the list; `false` when nobody can ask any more.
fn apply(subscribed: &mut BTreeMap<u64, Subscribed>, request: Option<Request>) -> bool {
    match request {
        Some(Request::Subscribe {
            id,
            document,
            variables,
            sink,
        }) => {
            subscribed.insert(
                id,
                Subscribed {
                    document,
                    variables,
                    sink,
                },
            );
            true
        }
        Some(Request::Unsubscribe(id)) => {
            subscribed.remove(&id);
            true
        }
        None => false,
    }
}

async fn run(url: String, tokens: Tokens, mut requests: mpsc::UnboundedReceiver<Request>) {
    let mut subscribed = BTreeMap::new();
    let mut wait = FIRST_WAIT;
    let mut refused_token = None;
    loop {
        while subscribed.is_empty() {
            if !apply(&mut subscribed, requests.recv().await) {
                return;
            }
        }
        let end = match tokens(refused_token.take()).await {
            Ok(token) => {
                let end = connection(&url, &token, &mut subscribed, &mut requests).await;
                if let End::Lost { refused: true, .. } = end {
                    refused_token = Some(token);
                }
                end
            }
            Err(err) => {
                log::debug!("No token for the live connection: {err}");
                End::Lost {
                    accepted: false,
                    refused: false,
                }
            }
        };
        match end {
            End::Closed => return,
            End::Idle => wait = FIRST_WAIT,
            End::Lost { accepted, .. } => {
                if accepted {
                    wait = FIRST_WAIT;
                }
                let until = Instant::now() + wait;
                wait = (wait * 2).min(LONGEST_WAIT);
                // Meanwhile subscriptions still come and go.
                while let Ok(request) =
                    timeout(until - Instant::now().min(until), requests.recv()).await
                {
                    if !apply(&mut subscribed, request) {
                        return;
                    }
                }
            }
        }
    }
}

fn subscribe_message(id: u64, subscription: &Subscribed) -> String {
    json!({
        "id": id.to_string(),
        "type": "subscribe",
        "payload": { "query": subscription.document, "variables": subscription.variables },
    })
    .to_string()
}

async fn connection(
    url: &str,
    token: &str,
    subscribed: &mut BTreeMap<u64, Subscribed>,
    requests: &mut mpsc::UnboundedReceiver<Request>,
) -> End {
    let mut accepted = false;
    let lost = |accepted: bool, refused: bool| End::Lost { accepted, refused };
    let mut socket = match Socket::connect(url, "graphql-transport-ws").await {
        Ok(socket) => socket,
        Err(err) => {
            log::debug!("No live connection with {url}: {err}");
            return lost(false, false);
        }
    };
    let init = json!({
        "type": "connection_init",
        "payload": { "Authorization": format!("Bearer {token}") },
    });
    if socket.send(init.to_string()).await.is_err() {
        return lost(false, false);
    }

    loop {
        let limit = if accepted { SILENCE } else { ACCEPT_TIME };
        let message = tokio::select! {
            message = timeout(limit, socket.next()) => match message {
                Ok(Some(Ok(message))) => message,
                Ok(Some(Err(err))) => {
                    log::debug!("The live connection broke: {err}");
                    return lost(accepted, false);
                }
                Ok(None) => return lost(accepted, false),
                Err(_) => {
                    log::debug!("The live connection fell silent");
                    return lost(accepted, false);
                }
            },
            request = requests.recv() => {
                let message = match &request {
                    Some(Request::Subscribe { id, document, variables, sink }) if accepted => {
                        let _ = sink.send(Signal::Resumed);
                        Some(subscribe_message(*id, &Subscribed {
                            document: document.clone(),
                            variables: variables.clone(),
                            sink: sink.clone(),
                        }))
                    }
                    Some(Request::Unsubscribe(id)) if accepted && subscribed.contains_key(id) => {
                        Some(json!({ "id": id.to_string(), "type": "complete" }).to_string())
                    }
                    _ => None,
                };
                if !apply(subscribed, request) {
                    socket.close().await;
                    return End::Closed;
                }
                if let Some(message) = message {
                    if socket.send(message).await.is_err() {
                        return lost(accepted, false);
                    }
                }
                if subscribed.is_empty() {
                    socket.close().await;
                    return End::Idle;
                }
                continue;
            }
        };

        let text = match message {
            Frame::Text(text) => text,
            Frame::Closed(code) => {
                // 4401 and 4403 are what the protocol closes with when it
                // does not take the token.
                return lost(accepted, matches!(code, Some(4401 | 4403)));
            }
            Frame::Other => continue,
        };
        let Ok(message) = serde_json::from_str::<Value>(text.as_str()) else {
            continue;
        };
        let id = message["id"].as_str().and_then(|id| id.parse::<u64>().ok());
        match message["type"].as_str().unwrap_or_default() {
            "connection_ack" => {
                accepted = true;
                for (id, subscription) in subscribed.iter() {
                    if socket.send(subscribe_message(*id, subscription)).await.is_err() {
                        return lost(accepted, false);
                    }
                    let _ = subscription.sink.send(Signal::Resumed);
                }
            }
            "ping" => {
                let pong = json!({ "type": "pong" }).to_string();
                if socket.send(pong).await.is_err() {
                    return lost(accepted, false);
                }
            }
            "next" => {
                let Some(subscription) = id.and_then(|id| subscribed.get(&id)) else {
                    continue;
                };
                let payload = &message["payload"];
                if let Some(error) = payload["errors"].get(0) {
                    log::warn!("The server told of an error: {}", error["message"]);
                }
                // The one field that was asked for.
                let item = payload["data"]
                    .as_object()
                    .and_then(|data| data.values().next())
                    .filter(|item| !item.is_null());
                if let Some(item) = item {
                    let _ = subscription.sink.send(Signal::Item(item.clone()));
                }
            }
            // Ended or refused by the server: asking again would end the
            // same way, so whoever listens hears that it is over.
            kind @ ("error" | "complete") => {
                if let Some(id) = id {
                    if kind == "error" {
                        log::warn!("The server refused a subscription: {}", message["payload"]);
                    }
                    subscribed.remove(&id);
                }
                if subscribed.is_empty() {
                    socket.close().await;
                    return End::Idle;
                }
            }
            _ => {}
        }
    }
}
