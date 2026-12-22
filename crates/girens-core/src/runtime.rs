//! Network requests run on a small tokio runtime; the interface awaits
//! their results on its main loop. In a browser there is one thread and
//! the requests are the browser's: there they simply run where they are.

#[cfg(not(target_arch = "wasm32"))]
pub use native::*;
#[cfg(target_arch = "wasm32")]
pub use single::*;

/// What may go to another thread, where there is one.
#[cfg(not(target_arch = "wasm32"))]
pub trait MaybeSend: Send {}
#[cfg(not(target_arch = "wasm32"))]
impl<T: Send> MaybeSend for T {}

/// What may go to another thread, where there is one.
#[cfg(target_arch = "wasm32")]
pub trait MaybeSend {}
#[cfg(target_arch = "wasm32")]
impl<T> MaybeSend for T {}

#[cfg(target_arch = "wasm32")]
mod single {
    use std::future::Future;

    /// Runs `future` and returns its output. Dropping the returned future
    /// cancels the work.
    pub async fn run<F>(future: F) -> F::Output
    where
        F: Future + 'static,
        F::Output: 'static,
    {
        future.await
    }

    /// Runs `work` soon, without waiting for it.
    pub fn spawn_blocking(work: impl FnOnce() + 'static) {
        wasm_bindgen_futures::spawn_local(async move { work() });
    }

    /// Runs `work` and returns what it gives.
    pub async fn blocking<T: 'static>(work: impl FnOnce() -> T + 'static) -> T {
        work()
    }
}

#[cfg(not(target_arch = "wasm32"))]
mod native {
    use std::future::Future;
    use std::sync::OnceLock;

    use tokio::runtime::Runtime;

    fn runtime() -> &'static Runtime {
        static RUNTIME: OnceLock<Runtime> = OnceLock::new();
        RUNTIME.get_or_init(|| {
            tokio::runtime::Builder::new_multi_thread()
                .worker_threads(2)
                .enable_all()
                .thread_name("girens-net")
                .build()
                .expect("could not start the network runtime")
        })
    }

    /// Runs `future` on the network runtime and returns its output to the caller,
    /// which is typically a future spawned with [`crate::task::spawn_local`].
    /// Dropping the returned future cancels the work.
    pub async fn run<F>(future: F) -> F::Output
    where
        F: Future + Send + 'static,
        F::Output: Send + 'static,
    {
        struct AbortOnDrop<T>(tokio::task::JoinHandle<T>);
        impl<T> Drop for AbortOnDrop<T> {
            fn drop(&mut self) {
                self.0.abort();
            }
        }

        let mut task = AbortOnDrop(runtime().spawn(future));
        match (&mut task.0).await {
            Ok(output) => output,
            Err(error) => std::panic::resume_unwind(error.into_panic()),
        }
    }

    /// Runs `work`, which may block, on a thread of its own, without waiting
    /// for it.
    pub fn spawn_blocking(work: impl FnOnce() + Send + 'static) {
        drop(runtime().spawn_blocking(work));
    }

    /// Runs `work`, which may block, on a thread of its own and returns what it
    /// gives.
    pub async fn blocking<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> T {
        match runtime().spawn_blocking(work).await {
            Ok(output) => output,
            Err(error) => std::panic::resume_unwind(error.into_panic()),
        }
    }
}
