//! Work on the main loop of the application.
//!
//! The core is used from one thread, the one the interface runs on, and its
//! futures are not `Send`. The application hands in how such a future is
//! started on its main loop with [`set_spawner`]; timers and calls from
//! other threads are built on that.

use std::cell::{Cell, RefCell};
use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;
use std::task::{Context, Poll, Waker};
use std::time::Duration;

/// A future that stays on the thread it was made on.
pub type LocalFuture = Pin<Box<dyn Future<Output = ()>>>;

thread_local! {
    static SPAWNER: RefCell<Option<Rc<dyn Fn(LocalFuture)>>> = const { RefCell::new(None) };
    static MAIN: RefCell<Option<MainHandle>> = const { RefCell::new(None) };
}

/// Hands in how a future is run on the main loop of the calling thread. The
/// future must not be polled before `spawn` returns.
pub fn set_spawner(spawn: impl Fn(LocalFuture) + 'static) {
    SPAWNER.set(Some(Rc::new(spawn)));
    MAIN.set(None);
}

#[derive(Default)]
struct Shared {
    /// The work, until it is done or given up.
    future: RefCell<Option<LocalFuture>>,
    aborted: Cell<bool>,
    waker: RefCell<Option<Waker>>,
}

/// A task that was started with [`spawn_local`]. Dropping this lets the
/// task go on.
pub struct JoinHandle(Rc<Shared>);

impl JoinHandle {
    /// Gives the task up: it does not run any further, and what it holds is
    /// dropped. Called by the task itself, that happens when it next waits.
    pub fn abort(&self) {
        self.0.aborted.set(true);
        if let Ok(mut future) = self.0.future.try_borrow_mut() {
            future.take();
        }
        if let Some(waker) = self.0.waker.take() {
            waker.wake();
        }
    }
}

struct Task(Rc<Shared>);

impl Future for Task {
    type Output = ();

    fn poll(self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<()> {
        let shared = &self.0;
        if shared.aborted.get() {
            shared.future.borrow_mut().take();
            return Poll::Ready(());
        }
        shared.waker.replace(Some(context.waker().clone()));
        let mut slot = shared.future.borrow_mut();
        let Some(future) = slot.as_mut() else {
            return Poll::Ready(());
        };
        let polled = future.as_mut().poll(context);
        if polled.is_ready() || shared.aborted.get() {
            slot.take();
            shared.waker.take();
            return Poll::Ready(());
        }
        Poll::Pending
    }
}

/// Starts `future` on the main loop. It first runs after the caller went
/// back to the loop.
pub fn spawn_local(future: impl Future<Output = ()> + 'static) -> JoinHandle {
    let shared = Rc::new(Shared {
        future: RefCell::new(Some(Box::pin(future))),
        ..Shared::default()
    });
    let spawn = SPAWNER
        .with_borrow(Clone::clone)
        .expect("task::set_spawner was not called on this thread");
    spawn(Box::pin(Task(shared.clone())));
    JoinHandle(shared)
}

/// Waits for `duration`.
pub async fn sleep(duration: Duration) {
    // The timer is made on the network runtime: the main loop has none.
    // A browser has its own.
    crate::runtime::run(async move { girens_model::time::sleep(duration).await }).await;
}

/// Whether a timer goes on; see [`every`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ControlFlow {
    Continue,
    Break,
}

/// A timer that was started with [`every`]. Dropping this lets the timer
/// go on.
pub struct Timer(JoinHandle);

impl Timer {
    /// Stops the timer.
    pub fn remove(self) {
        self.0.abort();
    }
}

/// Calls `tick` after every `interval`, until it answers
/// [`ControlFlow::Break`].
pub fn every(interval: Duration, mut tick: impl FnMut() -> ControlFlow + 'static) -> Timer {
    Timer(spawn_local(async move {
        loop {
            sleep(interval).await;
            if tick() == ControlFlow::Break {
                break;
            }
        }
    }))
}

type Call = Box<dyn FnOnce() + Send>;

/// Reaches the main loop from other threads.
#[derive(Clone)]
pub struct MainHandle(tokio::sync::mpsc::UnboundedSender<Call>);

impl MainHandle {
    /// Has `call` run on the main loop, soon. Nothing happens when the main
    /// loop is gone.
    pub fn invoke(&self, call: impl FnOnce() + Send + 'static) {
        let _ = self.0.send(Box::new(call));
    }
}

/// A handle to the main loop of the calling thread, to take along to
/// another thread.
pub fn main_handle() -> MainHandle {
    // In a browser the tasks of the page are the main loop.
    #[cfg(target_arch = "wasm32")]
    if SPAWNER.with_borrow(Option::is_none) {
        set_spawner(|future| wasm_bindgen_futures::spawn_local(future));
    }
    if let Some(handle) = MAIN.with_borrow(Clone::clone) {
        return handle;
    }
    let (sender, mut receiver) = tokio::sync::mpsc::unbounded_channel::<Call>();
    let handle = MainHandle(sender);
    MAIN.set(Some(handle.clone()));
    spawn_local(async move {
        while let Some(call) = receiver.recv().await {
            call();
        }
    });
    handle
}

/// Runs `future` to its end on the calling thread, which is the main loop
/// of the core meanwhile: for tests and for programs without a main loop of
/// their own.
#[cfg(not(target_arch = "wasm32"))]
pub fn block_on<T>(future: impl Future<Output = T>) -> T {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("could not start a main loop");
    let local = tokio::task::LocalSet::new();
    let previous = SPAWNER.replace(Some(Rc::new(|future| {
        tokio::task::spawn_local(future);
    })));
    let previous_main = MAIN.take();
    let output = local.block_on(&runtime, future);
    // What is left of the tasks goes with the loop.
    drop(local);
    SPAWNER.set(previous);
    MAIN.set(previous_main);
    output
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Waits until `done`, however busy the machine is with other tests.
    async fn wait_for(done: impl Fn() -> bool) {
        let started = std::time::Instant::now();
        while !done() {
            assert!(started.elapsed() < Duration::from_secs(20), "nothing happened");
            sleep(Duration::from_millis(2)).await;
        }
    }

    #[test]
    fn waiting_works_on_a_main_loop_that_is_not_tokio() {
        let mut wait = Box::pin(sleep(Duration::from_millis(1)));
        let mut context = Context::from_waker(Waker::noop());
        let started = std::time::Instant::now();
        while wait.as_mut().poll(&mut context).is_pending() {
            assert!(started.elapsed() < Duration::from_secs(20), "nothing happened");
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    #[test]
    fn a_task_runs_until_it_is_given_up() {
        block_on(async {
            let count = Rc::new(Cell::new(0));
            let dropped = Rc::new(Cell::new(false));
            struct Mark(Rc<Cell<bool>>);
            impl Drop for Mark {
                fn drop(&mut self) {
                    self.0.set(true);
                }
            }
            let task = spawn_local({
                let (count, mark) = (count.clone(), Mark(dropped.clone()));
                async move {
                    let _mark = mark;
                    loop {
                        count.set(count.get() + 1);
                        sleep(Duration::from_millis(5)).await;
                    }
                }
            });
            // Not before the caller is back at the loop.
            assert_eq!(count.get(), 0);
            wait_for(|| count.get() > 1).await;
            let seen = count.get();
            task.abort();
            assert!(dropped.get());
            sleep(Duration::from_millis(30)).await;
            assert_eq!(count.get(), seen);
        });
    }

    #[test]
    fn a_timer_ticks_until_it_is_removed_or_breaks() {
        block_on(async {
            let ticks = Rc::new(Cell::new(0));
            let timer = every(Duration::from_millis(5), {
                let ticks = ticks.clone();
                move || {
                    ticks.set(ticks.get() + 1);
                    ControlFlow::Continue
                }
            });
            wait_for(|| ticks.get() > 1).await;
            timer.remove();
            let seen = ticks.get();
            sleep(Duration::from_millis(30)).await;
            assert_eq!(ticks.get(), seen);

            let once = Rc::new(Cell::new(0));
            let _timer = every(Duration::from_millis(2), {
                let once = once.clone();
                move || {
                    once.set(once.get() + 1);
                    ControlFlow::Break
                }
            });
            wait_for(|| once.get() > 0).await;
            sleep(Duration::from_millis(30)).await;
            assert_eq!(once.get(), 1);
        });
    }

    #[test]
    fn other_threads_reach_the_main_loop() {
        block_on(async {
            let main = std::thread::current().id();
            let (sender, receiver) = tokio::sync::oneshot::channel();
            let handle = main_handle();
            std::thread::spawn(move || {
                handle.invoke(move || {
                    let _ = sender.send(std::thread::current().id());
                });
            });
            assert_eq!(receiver.await.unwrap(), main);
        });
    }
}
