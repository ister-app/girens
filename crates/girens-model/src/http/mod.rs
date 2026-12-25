//! The HTTP client the rest of Girens is written against.
//!
//! Nearly everywhere that is the client that opens its own connections. An
//! Apple Watch allows an application none of its own, so there (and with
//! the feature `system-http`, to try it elsewhere) the requests are handed
//! to the system, through what is in [`system`].

pub use reqwest::{header, Method, StatusCode, Url};

#[cfg(not(any(target_os = "watchos", feature = "system-http")))]
pub use reqwest::{get, Body, Client, ClientBuilder, Error, RequestBuilder, Response};

#[cfg(any(target_os = "watchos", feature = "system-http"))]
pub mod system;
#[cfg(any(target_os = "watchos", feature = "system-http"))]
pub use system::{get, Body, Client, ClientBuilder, Error, RequestBuilder, Response};
