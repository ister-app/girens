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
    use tokio_tungstenite::tungstenite::handshake::client::Request;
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

    /// Asks the proxy at `proxy` (`http://host:port`) for a way to `target`
    /// (`host:port`), and gives the connection once what is sent over it
    /// reaches the target.
    async fn tunnel(proxy: &str, target: &str) -> Result<tokio::net::TcpStream, String> {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};

        let failed = |err: std::io::Error| format!("the proxy does not answer: {err}");
        let address = proxy.strip_prefix("http://").unwrap_or(proxy);
        let mut stream = tokio::net::TcpStream::connect(address).await.map_err(failed)?;
        stream
            .write_all(format!("CONNECT {target} HTTP/1.1\r\nHost: {target}\r\n\r\n").as_bytes())
            .await
            .map_err(failed)?;
        // A byte at a time: what comes after the empty line is the server's.
        let mut head = Vec::new();
        let mut byte = [0u8; 1];
        while !head.ends_with(b"\r\n\r\n") {
            if head.len() > 16 * 1024 || stream.read(&mut byte).await.map_err(failed)? == 0 {
                return Err("the proxy gave no answer to read".into());
            }
            head.push(byte[0]);
        }
        let head = String::from_utf8_lossy(&head);
        let status = head.lines().next().unwrap_or_default();
        match status.split_whitespace().nth(1) {
            Some(code) if code.starts_with('2') => Ok(stream),
            _ => Err(format!("the proxy does not lead to the server: {status}")),
        }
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
            let proxy = request.uri().host().and_then(girens_model::net::proxy_for);
            Self::open(request, proxy.as_deref()).await
        }

        /// Makes the connection `request` asks for: straight, or through
        /// the proxy at `proxy`.
        async fn open(request: Request, proxy: Option<&str>) -> Result<Self, String> {
            #[cfg(any(target_os = "ios", target_os = "watchos"))]
            let connector = Some(checked_by_system()?);
            #[cfg(not(any(target_os = "ios", target_os = "watchos")))]
            let connector = None;
            let connected = match proxy {
                Some(proxy) => {
                    let uri = request.uri();
                    let port = uri.port_u16().unwrap_or(match uri.scheme_str() {
                        Some("wss") => 443,
                        _ => 80,
                    });
                    let target = format!("{}:{port}", uri.host().unwrap_or_default());
                    let stream = tokio::time::timeout(
                        girens_model::net::CONNECT_TIMEOUT,
                        tunnel(proxy, &target),
                    )
                    .await
                    .map_err(|_| "the proxy takes too long".to_owned())??;
                    tokio_tungstenite::client_async_tls_with_config(request, stream, None, connector)
                        .await
                }
                None => {
                    tokio_tungstenite::connect_async_tls_with_config(request, None, false, connector)
                        .await
                }
            };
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

    #[cfg(test)]
    mod tests {
        use futures_util::{SinkExt, StreamExt};
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        use tokio::net::TcpListener;
        use tokio_tungstenite::tungstenite::client::IntoClientRequest;
        use tokio_tungstenite::tungstenite::Message;

        use super::super::Frame;
        use super::Socket;

        /// A server that says back what it is told, and where it listens.
        async fn echo() -> String {
            let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let address = listener.local_addr().unwrap().to_string();
            tokio::spawn(async move {
                while let Ok((stream, _)) = listener.accept().await {
                    tokio::spawn(async move {
                        let mut socket = tokio_tungstenite::accept_async(stream).await.unwrap();
                        while let Some(Ok(Message::Text(text))) = socket.next().await {
                            socket.send(Message::text(format!("back: {text}"))).await.unwrap();
                        }
                    });
                }
            });
            address
        }

        /// A proxy that answers every `CONNECT` with `answer`, and leads
        /// to what was asked for when that is a yes. It tells what it was
        /// asked.
        async fn proxy(answer: &'static str) -> (String, tokio::sync::mpsc::UnboundedReceiver<String>) {
            let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let address = listener.local_addr().unwrap().to_string();
            let (asked, told) = tokio::sync::mpsc::unbounded_channel();
            tokio::spawn(async move {
                while let Ok((mut stream, _)) = listener.accept().await {
                    let asked = asked.clone();
                    tokio::spawn(async move {
                        let mut head = Vec::new();
                        let mut byte = [0u8; 1];
                        while !head.ends_with(b"\r\n\r\n") {
                            if stream.read(&mut byte).await.unwrap() == 0 {
                                return;
                            }
                            head.push(byte[0]);
                        }
                        let head = String::from_utf8(head).unwrap();
                        let line = head.lines().next().unwrap().to_owned();
                        let target = line.split(' ').nth(1).unwrap().to_owned();
                        let _ = asked.send(line);
                        stream
                            .write_all(format!("HTTP/1.1 {answer}\r\n\r\n").as_bytes())
                            .await
                            .unwrap();
                        if answer.starts_with('2') {
                            let mut server = tokio::net::TcpStream::connect(target).await.unwrap();
                            let _ = tokio::io::copy_bidirectional(&mut stream, &mut server).await;
                        }
                    });
                }
            });
            (address, told)
        }

        #[tokio::test]
        async fn a_websocket_goes_through_a_proxy() {
            let server = echo().await;
            let (proxy, mut asked) = proxy("200 Connection established").await;
            let request = format!("ws://{server}/").into_client_request().unwrap();
            let mut socket = Socket::open(request, Some(&format!("http://{proxy}")))
                .await
                .unwrap();
            assert_eq!(asked.recv().await.unwrap(), format!("CONNECT {server} HTTP/1.1"));
            socket.send("hello".into()).await.unwrap();
            match socket.next().await {
                Some(Ok(Frame::Text(text))) => assert_eq!(text, "back: hello"),
                _ => panic!("no answer through the proxy"),
            }
            socket.close().await;
        }

        #[tokio::test]
        async fn a_proxy_that_refuses_is_told() {
            let server = echo().await;
            let (proxy, _asked) = proxy("403 Forbidden").await;
            let request = format!("ws://{server}/").into_client_request().unwrap();
            let Err(err) = Socket::open(request, Some(&format!("http://{proxy}"))).await else {
                panic!("connected through a proxy that refused");
            };
            assert!(err.contains("403"), "{err}");
        }

        #[tokio::test]
        async fn without_a_proxy_the_server_is_reached_straight() {
            let server = echo().await;
            let request = format!("ws://{server}/").into_client_request().unwrap();
            let mut socket = Socket::open(request, None).await.unwrap();
            socket.send("hello".into()).await.unwrap();
            assert!(matches!(socket.next().await, Some(Ok(Frame::Text(_)))));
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
