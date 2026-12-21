//! What the application tells the core about the platform it runs on.

use std::path::PathBuf;
use std::sync::OnceLock;

/// The folders Girens keeps its files in.
#[derive(Debug, Clone)]
pub struct Paths {
    /// Where the accounts and what belongs to them are kept.
    pub config_dir: PathBuf,
    /// Where pictures and copies for offline use are kept, per server.
    pub cache_dir: PathBuf,
}

static PATHS: OnceLock<Paths> = OnceLock::new();

/// Tells the core where its files go. Called once, before anything else of
/// the core is used; a later call changes nothing.
pub fn set_paths(paths: Paths) {
    let _ = PATHS.set(paths);
}

fn paths() -> &'static Paths {
    PATHS
        .get()
        .expect("host::set_paths was not called before the core was used")
}

/// See [`Paths::config_dir`].
pub fn config_dir() -> PathBuf {
    paths().config_dir.clone()
}

/// See [`Paths::cache_dir`].
pub fn cache_dir() -> PathBuf {
    paths().cache_dir.clone()
}
