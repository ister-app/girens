//! Clocks and waiting, which a browser has in its own way: there `std`'s
//! clocks do not run, and nothing drives the timers of tokio.

#[cfg(not(target_arch = "wasm32"))]
pub use std::time::{Instant, SystemTime, UNIX_EPOCH};
#[cfg(not(target_arch = "wasm32"))]
pub use tokio::time::{sleep, timeout};

#[cfg(target_arch = "wasm32")]
pub use wasmtimer::std::{Instant, SystemTime, UNIX_EPOCH};
#[cfg(target_arch = "wasm32")]
pub use wasmtimer::tokio::{sleep, timeout};

pub use std::time::Duration;
