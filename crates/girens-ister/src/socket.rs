//! A websocket that carries text, made by tokio or by the browser.

/// What comes in over a [`Socket`].
pub(crate) enum Frame {
    Text(String),
    /// The other side closed, with this code when it gave one.
    Closed(Option<u16>),
    /// Anything that is not text.
    Other,
}

#[cfg(not(target_arch = "wasm32"))]
mod native {
    use futures_util::{SinkExt, StreamExt};
    use tokio_tungstenite::tungstenite::client::IntoClientRequest;
    use tokio_tungstenite::tungstenite::http::HeaderValue;
    use tokio_tungstenite::tungstenite::Message;
    use tokio_tungstenite::{MaybeTlsStream, WebSocketStream};

    use super::Frame;

    pub(crate) struct Socket(WebSocketStream<MaybeTlsStream<tokio::net::TcpStream>>);

    /// TLS whose certificates the system checks. An iPhone has no files with
    /// its certificate authorities to read, so the list tokio-tungstenite
    /// would check against is empty there and no connection is trusted. The
    /// same on an Apple Watch, which allows such a connection only while it
    /// plays sound from a server.
    #[cfg(any(target_os = "ios", target_os = "watchos"))]
    fn checked_by_system() -> Result<tokio_tungstenite::Connector, String> {
        use rustls_platform_verifier::ConfigVerifierExt;

        let config = rustls::ClientConfig::with_platform_verifier()
            .map_err(|err| format!("no check of certificates: {err}"))?;
        Ok(tokio_tungstenite::Connector::Rustls(std::sync::Arc::new(config)))
    }

    impl Socket {
        /// Connects to `url`, speaking `protocol`.
        pub(crate) async fn connect(url: &str, protocol: &'static str) -> Result<Self, String> {
            let mut request = url
                .into_client_request()
                .map_err(|err| format!("no address for a websocket: {err}"))?;
            request
                .headers_mut()
                .insert("Sec-WebSocket-Protocol", HeaderValue::from_static(protocol));
            #[cfg(any(target_os = "ios", target_os = "watchos"))]
            let connected = tokio_tungstenite::connect_async_tls_with_config(
                request,
                None,
                false,
                Some(checked_by_system()?),
            )
            .await;
            #[cfg(not(any(target_os = "ios", target_os = "watchos")))]
            let connected = tokio_tungstenite::connect_async(request).await;
            match connected {
                Ok((socket, _)) => Ok(Self(socket)),
                Err(err) => Err(err.to_string()),
            }
        }

        pub(crate) async fn send(&mut self, text: String) -> Result<(), String> {
            self.0
                .send(Message::text(text))
                .await
                .map_err(|err| err.to_string())
        }

        /// The next frame; `None` when the connection is gone.
        pub(crate) async fn next(&mut self) -> Option<Result<Frame, String>> {
            Some(match self.0.next().await? {
                Ok(Message::Text(text)) => Ok(Frame::Text(text.as_str().to_owned())),
                Ok(Message::Close(frame)) => {
                    Ok(Frame::Closed(frame.map(|frame| frame.code.into())))
                }
                Ok(_) => Ok(Frame::Other),
                Err(err) => Err(err.to_string()),
            })
        }

        pub(crate) async fn close(&mut self) {
            let _ = self.0.close(None).await;
        }
    }
}

#[cfg(target_arch = "wasm32")]
mod browser {
    use tokio::sync::mpsc;
    use wasm_bindgen::closure::Closure;
    use wasm_bindgen::JsCast;
    use web_sys::{CloseEvent, Event, MessageEvent, WebSocket};

    use super::Frame;

    enum Told {
        Open,
        Frame(Frame),
        Error,
    }

    pub(crate) struct Socket {
        socket: WebSocket,
        told: mpsc::UnboundedReceiver<Told>,
        // What the browser calls; kept for as long as the socket.
        _on_open: Closure<dyn FnMut(Event)>,
        _on_message: Closure<dyn FnMut(MessageEvent)>,
        _on_close: Closure<dyn FnMut(CloseEvent)>,
        _on_error: Closure<dyn FnMut(Event)>,
    }

    impl Socket {
        /// Connects to `url`, speaking `protocol`.
        pub(crate) async fn connect(url: &str, protocol: &'static str) -> Result<Self, String> {
            let socket = WebSocket::new_with_str(url, protocol)
                .map_err(|_| "no address for a websocket".to_owned())?;
            let (sender, told) = mpsc::unbounded_channel();
            let on_open = Closure::<dyn FnMut(Event)>::new({
                let sender = sender.clone();
                move |_| {
                    let _ = sender.send(Told::Open);
                }
            });
            let on_message = Closure::<dyn FnMut(MessageEvent)>::new({
                let sender = sender.clone();
                move |event: MessageEvent| {
                    let frame = match event.data().as_string() {
                        Some(text) => Frame::Text(text),
                        None => Frame::Other,
                    };
                    let _ = sender.send(Told::Frame(frame));
                }
            });
            let on_close = Closure::<dyn FnMut(CloseEvent)>::new({
                let sender = sender.clone();
                move |event: CloseEvent| {
                    let _ = sender.send(Told::Frame(Frame::Closed(Some(event.code()))));
                }
            });
            let on_error = Closure::<dyn FnMut(Event)>::new(move |_| {
                let _ = sender.send(Told::Error);
            });
            socket.set_onopen(Some(on_open.as_ref().unchecked_ref()));
            socket.set_onmessage(Some(on_message.as_ref().unchecked_ref()));
            socket.set_onclose(Some(on_close.as_ref().unchecked_ref()));
            socket.set_onerror(Some(on_error.as_ref().unchecked_ref()));
            let mut socket = Self {
                socket,
                told,
                _on_open: on_open,
                _on_message: on_message,
                _on_close: on_close,
                _on_error: on_error,
            };
            match socket.told.recv().await {
                Some(Told::Open) => Ok(socket),
                // The browser does not tell why.
                _ => Err("the connection was refused".to_owned()),
            }
        }

        pub(crate) async fn send(&mut self, text: String) -> Result<(), String> {
            self.socket
                .send_with_str(&text)
                .map_err(|_| "the connection is closed".to_owned())
        }

        /// The next frame; `None` when the connection is gone.
        pub(crate) async fn next(&mut self) -> Option<Result<Frame, String>> {
            match self.told.recv().await? {
                Told::Frame(frame) => Some(Ok(frame)),
                Told::Open => Some(Ok(Frame::Other)),
                Told::Error => Some(Err("the connection broke".to_owned())),
            }
        }

        pub(crate) async fn close(&mut self) {
            let _ = self.socket.close();
        }
    }

    impl Drop for Socket {
        fn drop(&mut self) {
            self.socket.set_onopen(None);
            self.socket.set_onmessage(None);
            self.socket.set_onclose(None);
            self.socket.set_onerror(None);
            let _ = self.socket.close();
        }
    }
}

#[cfg(target_arch = "wasm32")]
pub(crate) use browser::Socket;
#[cfg(not(target_arch = "wasm32"))]
pub(crate) use native::Socket;
