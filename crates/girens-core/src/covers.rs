//! Cover images on disk: downloaded once into the cache directory of the
//! server (`<cache>/<server id>/thumb_<key>~<picture>@<width>x<height>`).
//!
//! `<picture>` stands for the address the server gave the picture: when an
//! item gets another poster, that is another file. Covers nobody looked at
//! for a long time are removed by [`tidy`]. Decoding a file and keeping
//! what is on screen in memory is up to the interface.

// What fetches pictures into files is left out in a browser.
#![cfg_attr(target_arch = "wasm32", allow(unused_imports, dead_code))]

use girens_model::ItemId;
use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::{Duration, SystemTime};

use tokio::sync::Semaphore;

use crate::backend::Server;
use crate::host::cache_dir_of;
use crate::runtime;
use crate::util::{id_file_name, id_from_file_name};

/// How many pictures are fetched at once from one host.
const MAX_DOWNLOADS: usize = 6;
/// The folder, in that of a server, with the pictures of photos.
const PHOTOS: &str = "photos";
/// A picture of a photo is fetched again after this long: there are far
/// more photos than covers, and most are looked at once.
const PHOTO_KEPT: Duration = Duration::from_secs(45 * 24 * 60 * 60);
/// The widths images are asked in when the interface names the size it
/// paints them at: a few, so that a picture is fetched once for tiles that
/// differ a little. They are the widths an Ister server keeps.
const WIDTHS: [u32; 8] = [160, 240, 320, 480, 640, 960, 1280, 1920];

/// A cover that is not shown for this long is removed from the disk.
const UNUSED_AFTER: Duration = Duration::from_secs(180 * 24 * 60 * 60);
/// How old the date of a file may get before showing it renews that date;
/// not every time, to spare the disk.
const RENEW_AFTER: Duration = Duration::from_secs(7 * 24 * 60 * 60);

thread_local! {
    /// Where the cover that was shown last for an item is, by the folder of
    /// its server and its key.
    static SHOWN: RefCell<HashMap<(PathBuf, ItemId), PathBuf>> = RefCell::default();
}

/// Whether `time` is longer ago than `age`.
fn older_than(time: std::io::Result<SystemTime>, age: Duration) -> bool {
    time.ok()
        .and_then(|time| time.elapsed().ok())
        .is_some_and(|elapsed| elapsed > age)
}

/// The start of the name of every cover of an item.
fn name_start(key: ItemId) -> String {
    format!("thumb_{}", id_file_name(key))
}

/// A number for the address of a picture that is the same in every run.
fn picture_id(thumb: &str) -> String {
    // FNV-1a.
    let hash = thumb.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01b3)
    });
    format!("{hash:016x}")
}

/// File name of the cached cover `thumb` of an item in a size.
fn file_name(key: ItemId, thumb: &str, size: (u32, u32)) -> String {
    format!("{}~{}@{}x{}", name_start(key), picture_id(thumb), size.0, size.1)
}

/// The key of the item a file in the cache is a cover of. Earlier versions
/// named covers `thumb_<key>`, `thumb_<key>@2` and `thumb_<key>~<picture>`.
fn cover_key(file_name: &str) -> Option<ItemId> {
    let rest = file_name.strip_prefix("thumb_")?;
    let key = rest.split(['~', '@']).next()?;
    id_from_file_name(key)
}

/// The covers kept in `dir` for an item, newest first, whatever picture or
/// resolution they are.
fn covers_of(dir: &Path, key: ItemId) -> Vec<PathBuf> {
    let Ok(files) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut found: Vec<(SystemTime, PathBuf)> = files
        .flatten()
        .filter(|file| {
            let name = file.file_name();
            let name = name.to_string_lossy();
            cover_key(&name) == Some(key) && !name.ends_with(".part")
        })
        .filter_map(|file| Some((file.metadata().ok()?.modified().ok()?, file.path())))
        .collect();
    found.sort_by_key(|(modified, _)| std::cmp::Reverse(*modified));
    found.into_iter().map(|(_, path)| path).collect()
}

/// The covers that were downloaded earlier for an item, newest first; for
/// when the server is out of reach. Reads the folder: not for the main
/// thread.
pub fn cached_files(machine_identifier: &str, key: ItemId) -> Vec<PathBuf> {
    covers_of(&cache_dir_of(machine_identifier), key)
}

/// A cached cover of the item, whatever its resolution; for other programs
/// such as the desktop's media controls.
pub fn cached_cover(machine_identifier: &str, key: ItemId) -> Option<PathBuf> {
    let dir = cache_dir_of(machine_identifier);
    let shown = SHOWN.with_borrow(|shown| shown.get(&(dir.clone(), key)).cloned());
    shown
        .filter(|path| path.exists())
        .or_else(|| covers_of(&dir, key).into_iter().next())
}

/// Removes the covers of `server` that were not shown for a long time, in
/// the background. Those of items with an offline copy stay: they are all
/// there is to show without the server.
pub fn tidy(server: &Server) {
    let dir = server.cache_dir();
    // Not awaited: nothing depends on it.
    runtime::spawn_blocking(move || {
        let keep = crate::sync::cover_keys_in(&dir);
        remove_unused(&dir, &keep, UNUSED_AFTER);
        if let Ok(files) = std::fs::read_dir(dir.join(PHOTOS)) {
            for file in files.flatten() {
                if older_than(file.metadata().and_then(|file| file.modified()), PHOTO_KEPT) {
                    let _ = std::fs::remove_file(file.path());
                }
            }
        }
    });
}

fn remove_unused(dir: &Path, keep: &std::collections::HashSet<ItemId>, unused_after: Duration) {
    let Ok(files) = std::fs::read_dir(dir) else {
        return;
    };
    for file in files.flatten() {
        let name = file.file_name();
        let Some(key) = name.to_str().and_then(cover_key) else {
            continue;
        };
        let unused = older_than(file.metadata().and_then(|file| file.modified()), unused_after);
        if unused && !keep.contains(&key) {
            if let Err(err) = std::fs::remove_file(file.path()) {
                log::warn!("Could not remove {}: {err}", file.path().display());
            }
        }
    }
}

/// Removes the pictures that were kept of the server `machine_identifier`,
/// and its folder when nothing else is in it; for when nobody on this
/// device uses the server any more.
pub fn forget_server(machine_identifier: &str) {
    // Never a folder other than one of a server.
    let name = Path::new(machine_identifier);
    if machine_identifier.is_empty()
        || name.components().count() != 1
        || name.file_name().is_none()
    {
        return;
    }
    forget_in(&cache_dir_of(machine_identifier));
}

fn forget_in(dir: &Path) {
    SHOWN.with_borrow_mut(|shown| shown.retain(|(of, _), _| of != dir));
    let Ok(files) = std::fs::read_dir(dir) else {
        return;
    };
    for file in files.flatten() {
        if file.file_name().to_str().and_then(cover_key).is_some() {
            let _ = std::fs::remove_file(file.path());
        }
    }
    let _ = std::fs::remove_dir_all(dir.join(PHOTOS));
    // Fails, as it should, while a copy someone keeps is in it.
    let _ = std::fs::remove_dir(dir);
}

/// What whoever fetches the file at `path` holds meanwhile. Turns nobody
/// holds any more are forgotten.
fn turn_for(path: &Path) -> std::sync::Arc<tokio::sync::Mutex<()>> {
    type Turns = HashMap<PathBuf, std::sync::Arc<tokio::sync::Mutex<()>>>;
    static TURNS: OnceLock<std::sync::Mutex<Turns>> = OnceLock::new();
    let mut turns = TURNS
        .get_or_init(Default::default)
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    turns.retain(|_, turn| std::sync::Arc::strong_count(turn) > 1);
    turns.entry(path.to_path_buf()).or_default().clone()
}

/// The size to ask an image in that is painted `width` by `height` pixels:
/// the next of [`WIDTHS`], with the height that goes with it.
pub fn fitting(width: u32, height: u32) -> (u32, u32) {
    let width = width.max(1);
    let fitting = WIDTHS
        .iter()
        .copied()
        .find(|known| *known >= width)
        .unwrap_or(WIDTHS[WIDTHS.len() - 1]);
    let height = (u64::from(height) * u64::from(fitting)).div_ceil(u64::from(width));
    (fitting, height.max(1) as u32)
}

/// Where the image `thumb` (an item's `thumb`, `composite`, …) of the item
/// `key` is kept, or will be, in a size [`fitting`] gave. Remembers it as the cover that was shown last for the
/// item.
pub fn target_sized(server: &Server, key: ItemId, thumb: &str, size: (u32, u32)) -> PathBuf {
    let dir = server.cache_dir();
    let path = dir.join(file_name(key, thumb, size));
    SHOWN.with_borrow_mut(|shown| shown.insert((dir, key), path.clone()));
    path
}

/// A picture of the item `key` that was fetched before and is still in
/// the folder `dir`, for when the server is not there: `thumb` in any
/// size, or else any picture of the item. The largest there is.
pub fn kept(dir: &Path, key: ItemId, thumb: &str) -> Option<PathBuf> {
    let of_item = format!("{}~", name_start(key));
    let of_picture = format!("{of_item}{}", picture_id(thumb));
    let mut found: Vec<(bool, u64, PathBuf)> = std::fs::read_dir(dir)
        .ok()?
        .filter_map(|entry| {
            let entry = entry.ok()?;
            let name = entry.file_name().into_string().ok()?;
            if !name.starts_with(&of_item) {
                return None;
            }
            let size = entry.metadata().ok()?.len();
            (size > 0).then(|| (name.starts_with(&of_picture), size, entry.path()))
        })
        .collect();
    found.sort();
    found.pop().map(|(_, _, path)| path)
}

/// Makes sure the image `thumb` is in `file` (see [`target_sized`]),
/// downloading it when it is not. Nothing of this happens on the calling
/// thread.
pub async fn fetch_sized(
    server: &Server,
    thumb: &str,
    size: (u32, u32),
    file: &Path,
) -> Result<(), String> {
    download(server.image_url(thumb, size.0, size.1), file).await
}

/// Where a picture of a photo is kept, or will be: in a folder of its own
/// beside the covers. `picture` tells which of its pictures.
pub fn photo_target(server: &Server, id: &str, picture: &str) -> PathBuf {
    let safe = |text: &str| -> String {
        text.chars()
            .map(|letter| if letter.is_ascii_alphanumeric() || letter == '-' { letter } else { '_' })
            .collect()
    };
    server
        .cache_dir()
        .join(PHOTOS)
        .join(format!("{}@{}", safe(id), safe(picture)))
}

/// Makes sure what is at `url` is in `file`, downloading it when it is not.
pub async fn fetch_url(url: String, file: &Path) -> Result<(), String> {
    download(url, file).await
}

/// The host in `url`, with its port.
fn host_of(url: &str) -> &str {
    let rest = url.split_once("://").map_or(url, |(_, rest)| rest);
    rest.split(['/', '?', '#']).next().unwrap_or(rest)
}

/// What limits the downloads from the host of `url`. Each host has its own:
/// the pictures of an Ister server can be on several nodes, and one that is
/// out of reach must not keep those of the others waiting.
fn limit_for(url: &str) -> std::sync::Arc<Semaphore> {
    type Limits = HashMap<String, std::sync::Arc<Semaphore>>;
    static LIMITS: OnceLock<std::sync::Mutex<Limits>> = OnceLock::new();
    LIMITS
        .get_or_init(Default::default)
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .entry(host_of(url).to_owned())
        .or_insert_with(|| std::sync::Arc::new(Semaphore::new(MAX_DOWNLOADS)))
        .clone()
}

/// A page in a browser has no disk: it loads a picture from its address,
/// and the browser keeps it.
#[cfg(target_arch = "wasm32")]
async fn download(_url: String, _file: &Path) -> Result<(), String> {
    Err("a page in a browser keeps no files".to_owned())
}

/// Puts what is at `url` in `file`, unless it is there.
#[cfg(not(target_arch = "wasm32"))]
async fn download(url: String, file: &Path) -> Result<(), String> {
    let file = file.to_path_buf();
    runtime::run(async move {
        // The same cover is often asked for twice at once (an item that is
        // both new and being watched): the second waits for the first and
        // then finds the file, instead of both writing it.
        let turn = turn_for(&file);
        let _turn = turn.lock().await;
        if !tokio::fs::try_exists(&file).await.unwrap_or(false) {
            let limit = limit_for(&url);
            let _permit = limit.acquire().await.map_err(|err| err.to_string())?;
            let bytes = girens_model::net::download(&url)
                .await
                .map_err(|err| err.to_string())?;
            // Write next to the target and rename, so that a partial download
            // is never mistaken for a cached image.
            let mut partial = file.clone().into_os_string();
            partial.push(".part");
            let partial = PathBuf::from(partial);
            if let Some(dir) = file.parent() {
                tokio::fs::create_dir_all(dir)
                    .await
                    .map_err(|err| err.to_string())?;
            }
            tokio::fs::write(&partial, bytes)
                .await
                .map_err(|err| err.to_string())?;
            tokio::fs::rename(&partial, &file)
                .await
                .map_err(|err| err.to_string())?;
        }
        Ok::<_, String>(())
    })
    .await
}

/// Notes what became of showing the cover in `file`: one that cannot be
/// shown is not kept, and the date of one that can tells when it was last
/// of use (see [`tidy`]). Touches the disk: not for the main thread.
pub fn shown(file: &Path, decoded: bool) {
    if !decoded {
        let _ = std::fs::remove_file(file);
    } else if older_than(std::fs::metadata(file).and_then(|file| file.modified()), RENEW_AFTER) {
        let _ = std::fs::File::options()
            .write(true)
            .open(file)
            .and_then(|file| file.set_modified(SystemTime::now()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_host_that_is_silent_does_not_hold_up_another() {
        use std::io::{Read, Write};
        use std::net::TcpListener;

        assert_eq!(host_of("http://10.0.0.1:8085/images/1?token=a"), "10.0.0.1:8085");

        // Takes connections, and never says anything.
        let silent = TcpListener::bind("127.0.0.1:0").unwrap();
        let answers = TcpListener::bind("127.0.0.1:0").unwrap();
        let silent_url = format!("http://{}/", silent.local_addr().unwrap());
        let url = format!("http://{}/picture", answers.local_addr().unwrap());
        std::thread::spawn(move || {
            let (mut stream, _) = answers.accept().unwrap();
            let _ = stream.read(&mut [0; 2048]);
            let _ = stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 4\r\nConnection: close\r\n\r\nfine");
        });
        let dir = std::env::temp_dir().join(format!("girens-covers-{}", std::process::id()));
        let runtime = tokio::runtime::Runtime::new().unwrap();
        for number in 0..MAX_DOWNLOADS * 2 {
            let (url, file) = (format!("{silent_url}{number}"), dir.join(number.to_string()));
            runtime.spawn(async move { download(url, &file).await });
        }
        let file = dir.join("picture");
        runtime
            .block_on(async {
                tokio::time::sleep(Duration::from_millis(200)).await;
                tokio::time::timeout(Duration::from_secs(10), download(url, &file)).await
            })
            .expect("does not wait for the other host")
            .unwrap();
        assert_eq!(std::fs::read(&file).unwrap(), b"fine");
        runtime.shutdown_background();
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_picture_is_asked_in_the_next_width_that_is_kept() {
        assert_eq!(fitting(160, 240), (160, 240));
        assert_eq!(fitting(300, 450), (320, 480));
        assert_eq!(fitting(1080, 608), (1280, 721));
        // Nothing is kept larger than the last.
        assert_eq!(fitting(4000, 2000), (1920, 960));
        assert_eq!(fitting(0, 0), (160, 1));
    }

    #[test]
    fn another_picture_of_an_item_is_another_file() {
        let key: ItemId = 12.into();
        let first = file_name(key, "/library/metadata/12/thumb/1700000000", (160, 240));
        let second = file_name(key, "/library/metadata/12/thumb/1700000999", (160, 240));
        assert_ne!(first, second);
        // The same in every run.
        assert_eq!(first, "thumb_12~cfb0996a5d550ef5@160x240");

        for name in [first.as_str(), second.as_str(), "thumb_12", "thumb_12@2", "thumb_12~cfb0996a5d550ef5"] {
            assert_eq!(cover_key(name), Some(key), "{name}");
        }
        assert_eq!(cover_key("thumb_123"), Some(123.into()));
        assert_eq!(cover_key("item_12"), None);
        // An id cannot take a cover out of the folder.
        assert!(!file_name("../12".into(), "t", (160, 240)).contains('/'));
    }

    #[test]
    fn the_pictures_of_a_server_that_is_gone_are_removed() {
        let root = std::env::temp_dir().join(format!("girens-forget-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let (empty, held) = (root.join("empty"), root.join("held"));
        for dir in [&empty, &held] {
            std::fs::create_dir_all(dir.join(PHOTOS)).unwrap();
            std::fs::write(dir.join("thumb_12~cfb0996a5d550ef5@160x240"), b"x").unwrap();
            std::fs::write(dir.join(PHOTOS).join("a@b"), b"x").unwrap();
        }
        std::fs::write(held.join("item_12"), b"x").unwrap();

        forget_in(&empty);
        forget_in(&held);

        assert!(!empty.exists());
        let left: Vec<_> = std::fs::read_dir(&held)
            .unwrap()
            .flatten()
            .map(|file| file.file_name())
            .collect();
        assert_eq!(left, ["item_12"]);
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn covers_nobody_looked_at_are_removed() {
        let dir = std::env::temp_dir().join(format!("girens-images-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let long_ago = SystemTime::now() - Duration::from_secs(1000);
        let cover = |name: &str, old: bool| {
            let path = dir.join(name);
            std::fs::write(&path, "picture").unwrap();
            if old {
                let file = std::fs::File::options().write(true).open(&path).unwrap();
                file.set_modified(long_ago).unwrap();
            }
            path
        };
        let old = cover(&file_name(1.into(), "a", (160, 240)), true);
        let legacy = cover("thumb_1@2", true);
        let renewed = cover(&file_name(1.into(), "b", (160, 240)), false);
        let offline = cover(&file_name(2.into(), "a", (160, 240)), true);
        let copy = cover("item_1", true);

        // The newest is what is shown without the server.
        assert_eq!(covers_of(&dir, 1.into())[0], renewed);
        assert_eq!(covers_of(&dir, 1.into()).len(), 3);

        let keep = std::collections::HashSet::from([ItemId::from(2)]);
        remove_unused(&dir, &keep, Duration::from_secs(500));
        assert!(!old.exists() && !legacy.exists());
        assert!(renewed.exists() && offline.exists() && copy.exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
