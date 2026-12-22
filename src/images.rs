//! Cover images as textures: the files are kept by [`girens_core::covers`],
//! decoded here off the main thread and kept in a small in-memory cache.

use girens_core::covers;
use girens_model::ItemId;
use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};

use crate::backend::Server;
use gtk::prelude::*;
use gtk::{gdk, gio};

pub use girens_core::covers::{cached_cover, tidy};

/// Decoded images kept in memory, in bytes of pixel data.
const MEMORY_CACHE_BYTES: usize = 32 * 1024 * 1024;

/// The size of the cover of what plays: more than the window needs, as the
/// desktop shows the same file in its media controls and on the lock screen.
pub const PLAYING: (i32, i32) = (320, 320);

#[derive(Default)]
struct MemoryCache {
    textures: HashMap<PathBuf, gdk::Texture>,
    order: VecDeque<PathBuf>,
    bytes: usize,
}

thread_local! {
    static MEMORY: RefCell<MemoryCache> = RefCell::default();
}

fn size_of(texture: &gdk::Texture) -> usize {
    texture.width().max(0) as usize * texture.height().max(0) as usize * 4
}

fn remember(path: &Path, texture: &gdk::Texture) {
    MEMORY.with_borrow_mut(|cache| {
        if cache
            .textures
            .insert(path.to_path_buf(), texture.clone())
            .is_none()
        {
            cache.order.push_back(path.to_path_buf());
            cache.bytes += size_of(texture);
        }
        // What was not shown for the longest time goes first; widgets that
        // still show an image keep it alive themselves.
        while cache.bytes > MEMORY_CACHE_BYTES && cache.order.len() > 1 {
            let Some(oldest) = cache.order.pop_front() else {
                break;
            };
            if let Some(texture) = cache.textures.remove(&oldest) {
                cache.bytes = cache.bytes.saturating_sub(size_of(&texture));
            }
        }
    });
}

/// The image that was decoded before from `path`, which makes it the last
/// to be forgotten.
fn recall(path: &Path) -> Option<gdk::Texture> {
    MEMORY.with_borrow_mut(|cache| {
        let texture = cache.textures.get(path).cloned()?;
        if let Some(at) = cache.order.iter().position(|known| known == path) {
            if let Some(known) = cache.order.remove(at) {
                cache.order.push_back(known);
            }
        }
        Some(texture)
    })
}

/// 2 on a HiDPI screen, where images at scale 1 would look blurry.
fn scale() -> u32 {
    let Some(display) = gdk::Display::default() else {
        return 1;
    };
    let monitors = display.monitors();
    (0..monitors.n_items())
        .filter_map(|index| monitors.item(index).and_downcast::<gdk::Monitor>())
        .map(|monitor| monitor.scale_factor())
        .max()
        .unwrap_or(1)
        .clamp(1, 2) as u32
}

/// A cover that was downloaded earlier, for when the server is out of reach.
pub async fn cached(machine_identifier: &str, key: ItemId) -> Option<gdk::Texture> {
    let machine_identifier = machine_identifier.to_owned();
    let file = gio::spawn_blocking(move || {
        covers::cached_files(&machine_identifier, key)
            .into_iter()
            .find_map(|path| gdk::Texture::from_filename(path).ok())
    })
    .await;
    file.ok().flatten()
}

/// A picture from elsewhere on the web, by its address. It is kept with
/// the other files that may be thrown away.
pub async fn web(url: &str) -> Option<gdk::Texture> {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    url.hash(&mut hasher);
    let dir = girens_core::host::cache_dir().join("web");
    let path = dir.join(format!("{:016x}", hasher.finish()));
    if !path.exists() {
        let _ = std::fs::create_dir_all(&dir);
        let (url, file) = (url.to_owned(), path.clone());
        let fetched =
            crate::runtime::run(async move { covers::fetch_url(url, &file).await }).await;
        if let Err(err) = fetched {
            log::warn!("Could not download a picture: {err}");
            return None;
        }
    }
    gio::spawn_blocking(move || gdk::Texture::from_filename(&path).ok())
        .await
        .ok()
        .flatten()
}

/// The image `thumb` (an item's `thumb`, `composite`, …), cached under `key`,
/// in a size that fits where it is shown: `size`, in pixels of the interface.
/// Returns `None` when it cannot be loaded; the reason is logged.
pub async fn cover(server: &Server, key: ItemId, thumb: &str, size: (i32, i32)) -> Option<gdk::Texture> {
    let pixels = |length: i32| length.max(1) as u32 * scale();
    let size = covers::fitting(pixels(size.0), pixels(size.1));
    let path = covers::target_sized(server, key, thumb, size);
    if let Some(texture) = recall(&path) {
        return Some(texture);
    }

    // Checking the disk, downloading and decoding all happen off the main
    // thread.
    if let Err(err) = covers::fetch_sized(server, thumb, size, &path).await {
        log::warn!("Could not download the image for {key}: {err}");
        return None;
    }

    let file = path.clone();
    let decoded = gio::spawn_blocking(move || {
        let texture = gdk::Texture::from_filename(&file);
        covers::shown(&file, texture.is_ok());
        texture
    })
    .await;
    match decoded {
        Ok(Ok(texture)) => {
            remember(&path, &texture);
            Some(texture)
        }
        Ok(Err(err)) => {
            log::warn!("Could not decode {}: {err}", path.display());
            None
        }
        Err(_) => None,
    }
}
