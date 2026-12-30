//! Offline copies: the list of items to keep on this device and the job
//! that downloads them.
//!
//! The files are shared by everyone who uses a server on this device
//! (`<cache>/<server>/item_<key>`, with the details of the item next to it in
//! `item_<key>.json`). What each user wants is kept per user: the list of
//! synced items in [`store`], and which copies that comes down to, with how
//! far the user has watched them, in `<cache>/<server>/user_<user>.json`. A
//! user sees only the own copies, and a file goes when nobody wants it.

// A page in a browser keeps no copies: what fetches them is left out there.
#![cfg_attr(target_arch = "wasm32", allow(unused_imports, dead_code))]

use girens_model::ItemId;
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;

use girens_model::model::{Item, ItemKind};
use serde::{Deserialize, Serialize};

use crate::backend::{Feature, Server};
use crate::session::Session;
use crate::store::{self, SyncEntry};
use crate::util::{id_file_name, id_from_file_name, write_atomic};
use crate::{host, runtime, task};

#[derive(Debug, Clone)]
pub enum Event {
    /// A sync run started or finished.
    Busy(bool),
    /// A download started (`true`) or ended.
    Downloading(Box<Item>, bool),
    /// How far the download of the item with this rating key is, from 0 to
    /// 1; `None` when the size is unknown (a transcoded copy).
    Progress(ItemId, Option<f64>),
    /// The list of synced items changed.
    EntriesChanged,
    /// A run would have something to do: something was watched or played
    /// that makes room for, or asks for, another copy.
    Wanted,
}

#[derive(Default)]
pub struct Sync {
    busy: Cell<bool>,
    /// Rating keys of the items with an offline copy, so that tiles can
    /// tell without touching the disk.
    downloaded: RefCell<HashSet<ItemId>>,
    task: RefCell<Option<task::JoinHandle>>,
    listeners: RefCell<Vec<Rc<dyn Fn(&Event)>>>,
}

thread_local! {
    static CURRENT: Rc<Sync> = Rc::default();
}

/// Where the offline copy of an item is, or would be, stored.
pub fn local_path(server: &Server, rating_key: ItemId) -> PathBuf {
    copy_path(&server.cache_dir(), rating_key)
}

/// The offline copy `user` has of an item of the server with this
/// identifier, if any. Works without a connection.
pub fn local_file(machine_identifier: &str, user: &str, rating_key: ItemId) -> Option<PathBuf> {
    let dir = host::cache_dir_of(machine_identifier);
    if !Manifest::read(&dir, user).items.contains_key(&rating_key) {
        return None;
    }
    Some(copy_path(&dir, rating_key)).filter(|path| path.exists())
}

/// Where the copy of an item is kept in the folder of its server.
fn copy_path(dir: &Path, rating_key: ItemId) -> PathBuf {
    dir.join(format!("item_{}", id_file_name(rating_key)))
}

/// The description of an offline copy, stored next to it so that it can be
/// shown and played without the server.
fn sidecar(dir: &Path, rating_key: ItemId) -> PathBuf {
    dir.join(format!("item_{}.json", id_file_name(rating_key)))
}

fn write_sidecar(dir: &Path, item: &Item) {
    match serde_json::to_string(item) {
        Ok(text) => {
            let path = sidecar(dir, item.rating_key);
            if let Err(err) = write_atomic(&path, text.as_bytes(), false) {
                log::warn!("Could not store the details of {}: {err}", item.rating_key);
            }
        }
        Err(err) => log::warn!("Could not store the details of {}: {err}", item.rating_key),
    }
}

/// How far a user is with an item: as the server told when it was synced,
/// or as watched from the offline copy since.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Watched {
    view_offset: u64,
    view_count: u32,
    user_rating: Option<f32>,
    /// Watched without the server knowing; it is told when it is back.
    unsent: bool,
}

/// From where an item counts as watched to the end.
const WATCHED_FRACTION: f64 = 0.9;

impl Watched {
    fn of(item: &Item) -> Self {
        Self {
            view_offset: item.view_offset,
            view_count: item.view_count,
            user_rating: item.user_rating,
            unsent: false,
        }
    }

    /// What to keep for `item` after asking the server: what it says,
    /// unless `self` holds progress it has not heard of yet.
    fn updated(self, item: &Item) -> Self {
        if self.unsent {
            self
        } else {
            Self::of(item)
        }
    }
}

/// The offline copies of one user on one server.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Manifest {
    items: BTreeMap<ItemId, Watched>,
    /// Which of the items are there for the music cache only: nobody asked
    /// to keep them, and they go when others were played since.
    cached: std::collections::BTreeSet<ItemId>,
}

const MANIFEST_PREFIX: &str = "user_";

thread_local! {
    /// The manifests as they were read or written last. While something
    /// plays, the position is noted every few seconds; that should not go
    /// to the disk to read what this program wrote there itself.
    static MANIFESTS: RefCell<std::collections::HashMap<PathBuf, Manifest>> =
        RefCell::default();
}

impl Manifest {
    fn path(dir: &Path, user: &str) -> PathBuf {
        // A user key may hold characters that do not belong in a file name.
        let name: String = user
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() || c == '-' { c } else { '_' })
            .collect();
        dir.join(format!("{MANIFEST_PREFIX}{name}.json"))
    }

    fn read_file(path: &Path) -> Self {
        if let Some(known) = MANIFESTS.with_borrow(|known| known.get(path).cloned()) {
            return known;
        }
        let manifest: Self = std::fs::read_to_string(path)
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default();
        MANIFESTS.with_borrow_mut(|known| known.insert(path.to_path_buf(), manifest.clone()));
        manifest
    }

    /// Removes the manifest of `user`; whether there was one.
    fn remove(dir: &Path, user: &str) -> bool {
        let path = Self::path(dir, user);
        MANIFESTS.with_borrow_mut(|known| known.remove(&path));
        std::fs::remove_file(path).is_ok()
    }

    fn read(dir: &Path, user: &str) -> Self {
        Self::read_file(&Self::path(dir, user))
    }

    fn write(&self, dir: &Path, user: &str) {
        let path = Self::path(dir, user);
        let written = serde_json::to_string(self)
            .map_err(std::io::Error::other)
            .and_then(|text| write_atomic(&path, text.as_bytes(), false));
        if let Err(err) = written {
            log::warn!("Could not write {}: {err}", path.display());
        }
        MANIFESTS.with_borrow_mut(|known| known.insert(path, self.clone()));
    }

    /// What to keep at the end of a sync run that planned `self`. `before`
    /// is the manifest as the run found it and `latest` as it is now: what
    /// changed in between was watched while the run was busy, and is newer
    /// than what the run heard from the server.
    fn merged(mut self, before: &Self, latest: &Self) -> Self {
        for (key, watched) in &mut self.items {
            match latest.items.get(key) {
                Some(now) if before.items.get(key) != Some(now) => *watched = *now,
                _ => {}
            }
        }
        self
    }

    /// The manifests of everyone with copies in `dir`.
    fn files(dir: &Path) -> Vec<PathBuf> {
        let Ok(files) = std::fs::read_dir(dir) else {
            return Vec::new();
        };
        files
            .flatten()
            .map(|file| file.path())
            .filter(|path| {
                path.file_name()
                    .and_then(|name| name.to_str())
                    .is_some_and(|name| {
                        name.starts_with(MANIFEST_PREFIX) && name.ends_with(".json")
                    })
            })
            .collect()
    }

    /// The items anyone has a copy of in `dir`.
    fn wanted_by_anyone(dir: &Path) -> HashSet<ItemId> {
        Self::files(dir)
            .iter()
            .flat_map(|path| Self::read_file(path).items.into_keys())
            .collect()
    }
}

/// The tracks a user played on one server, the last one first.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Played {
    tracks: Vec<ItemId>,
}

/// More than any cache holds; what was played longer ago is forgotten.
const PLAYED_MAX: usize = 5000;

thread_local! {
    /// The track noted last, so that the seconds a track goes on playing
    /// do not go to the disk.
    static PLAYED_LAST: RefCell<Option<(PathBuf, ItemId)>> = RefCell::default();
}

impl Played {
    fn path(dir: &Path, user: &str) -> PathBuf {
        let manifest = Manifest::path(dir, user);
        let name = manifest.file_name().and_then(|name| name.to_str()).unwrap_or_default();
        dir.join(name.replacen(MANIFEST_PREFIX, "played_", 1))
    }

    fn read(dir: &Path, user: &str) -> Self {
        std::fs::read_to_string(Self::path(dir, user))
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default()
    }

    /// Puts `rating_key` in front; whether that changed anything.
    fn note(dir: &Path, user: &str, rating_key: ItemId) -> bool {
        let path = Self::path(dir, user);
        let same = PLAYED_LAST.with_borrow(|last| {
            last.as_ref().is_some_and(|(at, key)| *at == path && *key == rating_key)
        });
        if same {
            return false;
        }
        let mut played = Self::read(dir, user);
        let changed = played.tracks.first() != Some(&rating_key);
        if changed {
            played.tracks.retain(|key| *key != rating_key);
            played.tracks.insert(0, rating_key);
            played.tracks.truncate(PLAYED_MAX);
            let written = serde_json::to_string(&played)
                .map_err(std::io::Error::other)
                .and_then(|text| {
                    std::fs::create_dir_all(dir)?;
                    write_atomic(&path, text.as_bytes(), false)
                });
            if let Err(err) = written {
                log::warn!("Could not write {}: {err}", path.display());
            }
        }
        PLAYED_LAST.with_borrow_mut(|last| *last = Some((path, rating_key)));
        changed
    }

    fn forget(dir: &Path, user: &str) {
        PLAYED_LAST.with_borrow_mut(|last| *last = None);
        let _ = std::fs::remove_file(Self::path(dir, user));
    }
}

/// How large a track is taken to be before one was fetched.
const TRACK_BYTES: u64 = 8_000_000;

/// What the music cache holds after a run.
#[derive(Debug, Default, PartialEq)]
struct CachePlan {
    /// Copies that are there and stay.
    stay: Vec<ItemId>,
    /// What to fetch, the track played last first.
    fetch: Vec<ItemId>,
}

/// What the cache should hold: the `max_tracks` tracks of `played` (the
/// last one first), as far as they fit in `max_bytes` together with what
/// the user asked to keep (`kept`, `kept_bytes`). `there` are the copies
/// the cache has, with their sizes. When it does not fit, what was played
/// longest ago goes first, but never `playing`.
fn plan_cache(
    played: &[ItemId],
    kept: &HashSet<ItemId>,
    kept_bytes: u64,
    there: &std::collections::HashMap<ItemId, u64>,
    cache: &store::MusicCache,
    playing: Option<ItemId>,
) -> CachePlan {
    // What the user keeps anyway takes a place, and no room of the cache.
    let recent: Vec<ItemId> = played
        .iter()
        .take(cache.max_tracks as usize)
        .filter(|key| !kept.contains(key))
        .copied()
        .collect();
    let mut stay: Vec<ItemId> = recent.iter().filter(|key| there.contains_key(key)).copied().collect();
    let mut bytes = kept_bytes + stay.iter().map(|key| there[key]).sum::<u64>();
    let mut full = false;
    while bytes > cache.max_bytes {
        let Some(at) = stay.iter().rposition(|key| Some(*key) != playing) else {
            break;
        };
        bytes -= there[&stay.remove(at)];
        full = true;
    }
    let estimate = match stay.len() as u64 {
        0 => TRACK_BYTES,
        count => stay.iter().map(|key| there[key]).sum::<u64>() / count,
    };
    let mut fetch = Vec::new();
    for key in recent.iter().filter(|key| !there.contains_key(key)) {
        if full || bytes + estimate > cache.max_bytes {
            break;
        }
        fetch.push(*key);
        bytes += estimate;
    }
    CachePlan { stay, fetch }
}

/// How many bytes a copy takes: a file, or a folder for a stream.
fn size_of(path: &Path) -> u64 {
    match std::fs::metadata(path) {
        Ok(found) if found.is_dir() => std::fs::read_dir(path)
            .map(|files| files.flatten().map(|file| size_of(&file.path())).sum())
            .unwrap_or(0),
        Ok(found) => found.len(),
        Err(_) => 0,
    }
}

/// The rating key in the name of a copy, complete or partial, or of its
/// description.
fn copy_key(file_name: &str) -> Option<ItemId> {
    let key = file_name.strip_prefix("item_")?;
    let key = [".tmp.etag", ".tmp", ".json"]
        .into_iter()
        .find_map(|suffix| key.strip_suffix(suffix))
        .unwrap_or(key);
    id_from_file_name(key)
}

/// Removes the copies in `dir`, complete or partial, of items not in `keep`.
fn prune(dir: &Path, keep: &HashSet<ItemId>) {
    let Ok(files) = std::fs::read_dir(dir) else {
        return;
    };
    for file in files.flatten() {
        let name = file.file_name();
        let unwanted = name
            .to_str()
            .and_then(copy_key)
            .is_some_and(|key| !keep.contains(&key));
        if unwanted {
            // A copy is a file, or a folder for a stream.
            let path = file.path();
            let removed = if path.is_dir() {
                std::fs::remove_dir_all(&path)
            } else {
                std::fs::remove_file(&path)
            };
            if let Err(err) = removed {
                log::warn!("Could not remove {}: {err}", file.path().display());
            }
        }
    }
}

/// The complete copies in `dir`, whoever they are of.
fn copies(dir: &Path) -> HashSet<ItemId> {
    std::fs::read_dir(dir)
        .map(|files| {
            files
                .flatten()
                .filter_map(|file| {
                    // Not the description or the partial copy beside it.
                    let name = file.file_name();
                    id_from_file_name(name.to_str()?.strip_prefix("item_")?)
                })
                .collect()
        })
        .unwrap_or_default()
}

/// The keys covers are kept under for the copies in `dir`: an item has its
/// own, or that of its album or show.
pub fn cover_keys_in(dir: &Path) -> HashSet<ItemId> {
    copies(dir)
        .into_iter()
        .flat_map(|key| {
            let item = std::fs::read_to_string(sidecar(dir, key))
                .ok()
                .and_then(|text| serde_json::from_str::<Item>(&text).ok());
            let parents = item.map(|item| [item.parent_rating_key, item.grandparent_rating_key]);
            std::iter::once(key).chain(parents.into_iter().flatten().flatten())
        })
        .collect()
}

/// Makes the copies that were made before they were kept per user those of
/// `user`. Does nothing once anyone has copies of their own.
pub fn adopt_downloads(machine_identifier: &str, user: &str) {
    adopt_downloads_in(&host::cache_dir_of(machine_identifier), user);
}

fn adopt_downloads_in(dir: &Path, user: &str) {
    if !Manifest::files(dir).is_empty() {
        return;
    }
    let items: BTreeMap<ItemId, Watched> = copies(dir)
        .into_iter()
        .map(|key| {
            let watched = std::fs::read_to_string(sidecar(dir, key))
                .ok()
                .and_then(|text| serde_json::from_str::<Item>(&text).ok())
                .map(|item| Watched::of(&item))
                .unwrap_or_default();
            (key, watched)
        })
        .collect();
    if !items.is_empty() {
        Manifest { items, ..Manifest::default() }.write(dir, user);
    }
}

/// Forgets the offline copies of users that are gone, on every server, and
/// removes the files nobody else wants.
pub fn forget_users(users: &[String]) {
    if users.is_empty() {
        return;
    }
    let Ok(servers) = std::fs::read_dir(host::cache_dir()) else {
        return;
    };
    for server in servers.flatten() {
        forget_users_in(&server.path(), users);
    }
}

fn forget_users_in(dir: &Path, users: &[String]) {
    let mut removed = false;
    for user in users {
        removed |= Manifest::remove(dir, user);
        Played::forget(dir, user);
    }
    if removed {
        prune(dir, &Manifest::wanted_by_anyone(dir));
    }
}

/// The items `user` has an offline copy of for this server, as far as their
/// details are known.
pub fn offline_items(machine_identifier: &str, user: &str) -> Vec<Item> {
    offline_items_in(&host::cache_dir_of(machine_identifier), user)
}

fn offline_items_in(dir: &Path, user: &str) -> Vec<Item> {
    let present = copies(dir);
    let mut items: Vec<Item> = Manifest::read(dir, user)
        .items
        .into_iter()
        .filter(|(key, _)| present.contains(key))
        .filter_map(|(key, watched)| {
            let text = std::fs::read_to_string(sidecar(dir, key)).ok()?;
            let mut item: Item = serde_json::from_str(&text).ok()?;
            // The details are shared; how far someone is, is not.
            item.view_offset = watched.view_offset;
            item.view_count = watched.view_count;
            item.user_rating = watched.user_rating;
            Some(item)
        })
        .collect();
    items.sort_by(|a, b| {
        (&a.grandparent_title, &a.parent_index, &a.index, &a.title).cmp(&(
            &b.grandparent_title,
            &b.parent_index,
            &b.index,
            &b.title,
        ))
    });
    items
}

/// Remembers how far `user` is in an offline copy, so that it resumes there
/// without the server too. `duration` tells when it is watched to the end.
/// The server is still to be told: the offset that is returned (`None`
/// when the user has no copy of the item) is what to call [`progress_sent`]
/// with once it knows.
pub fn record_progress(
    machine_identifier: &str,
    user: &str,
    rating_key: ItemId,
    position: u64,
    duration: Option<u64>,
) -> Option<u64> {
    let dir = host::cache_dir_of(machine_identifier);
    record_progress_in(&dir, user, rating_key, position, duration)
}

fn record_progress_in(
    dir: &Path,
    user: &str,
    rating_key: ItemId,
    position: u64,
    duration: Option<u64>,
) -> Option<u64> {
    let mut manifest = Manifest::read(dir, user);
    let watched = manifest.items.get_mut(&rating_key)?;
    let finished = duration
        .is_some_and(|duration| duration > 0 && position as f64 >= duration as f64 * WATCHED_FRACTION);
    let known = *watched;
    if finished {
        watched.view_offset = 0;
        watched.view_count = watched.view_count.max(1);
    } else {
        watched.view_offset = position;
    }
    watched.unsent = true;
    let offset = watched.view_offset;
    if *watched != known {
        manifest.write(dir, user);
    }
    Some(offset)
}

/// Notes that `user` played a track, for the music cache. Asks for a run
/// when that changes what the cache should hold.
pub fn record_play(machine_identifier: &str, user: &str, rating_key: ItemId) {
    let dir = host::cache_dir_of(machine_identifier);
    if Played::note(&dir, user, rating_key) && store::music_cache(user, machine_identifier).enabled {
        Sync::current().emit(Event::Wanted);
    }
}

thread_local! {
    /// The video a run was asked for last, so that it is asked once.
    static WATCHED_LAST: Cell<Option<ItemId>> = Cell::default();
}

/// Notes that `user` watched a video to the end. Asks for a run when the
/// next ones are kept of something: this one makes room for another.
pub fn record_watched(machine_identifier: &str, user: &str, rating_key: ItemId) {
    if WATCHED_LAST.replace(Some(rating_key)) == Some(rating_key) {
        return;
    }
    let follows = store::sync_entries(user, machine_identifier)
        .iter()
        .any(|entry| entry.only_unwatched);
    if follows {
        Sync::current().emit(Event::Wanted);
    }
}

/// The tracks the music cache of the active user holds, each with the
/// bytes it takes.
pub fn cached() -> Vec<(ItemId, u64)> {
    let Some((user, machine)) = scope() else {
        return Vec::new();
    };
    let dir = host::cache_dir_of(&machine);
    let there = copies(&dir);
    Manifest::read(&dir, &user)
        .cached
        .into_iter()
        .filter(|key| there.contains(key))
        .map(|key| (key, size_of(&copy_path(&dir, key))))
        .collect()
}

/// Notes that the server knows that `user` is at `offset` in an offline
/// copy. Answers do not always come in the order of the questions: when
/// the user has moved on since, there is still something to tell.
pub fn progress_sent(machine_identifier: &str, user: &str, rating_key: ItemId, offset: u64) {
    let dir = host::cache_dir_of(machine_identifier);
    progress_sent_in(&dir, user, rating_key, offset);
}

fn progress_sent_in(dir: &Path, user: &str, rating_key: ItemId, offset: u64) {
    let mut manifest = Manifest::read(dir, user);
    if let Some(watched) = manifest.items.get_mut(&rating_key) {
        if watched.view_offset == offset && std::mem::take(&mut watched.unsent) {
            manifest.write(dir, user);
        }
    }
}

/// The offline copies `user` watched without the server, with how far.
fn unsent_progress(dir: &Path, user: &str) -> Vec<(Item, Watched)> {
    Manifest::read(dir, user)
        .items
        .into_iter()
        .filter(|(_, watched)| watched.unsent)
        .filter_map(|(key, watched)| {
            let text = std::fs::read_to_string(sidecar(dir, key)).ok()?;
            Some((serde_json::from_str(&text).ok()?, watched))
        })
        .collect()
}

/// Tells the server what `user` watched from offline copies while it was
/// out of reach.
pub async fn push_progress(server: &Server, user: &str) {
    let dir = server.cache_dir();
    for (item, watched) in unsent_progress(&dir, user) {
        let key = item.rating_key;
        let sent = {
            let server = server.clone();
            runtime::run(async move {
                if watched.view_offset > 0 {
                    let stopped = girens_model::PlaybackState::Stopped;
                    server
                        .update_timeline(&item, watched.view_offset, stopped, None, &Default::default())
                        .await
                } else {
                    server.mark_watched(key).await
                }
            })
            .await
        };
        match sent {
            Ok(()) => progress_sent_in(&dir, user, key, watched.view_offset),
            Err(err) => {
                log::warn!("Could not tell the server how far item {key} was watched: {err}");
                // The others will not get through either.
                if err.is_network() {
                    return;
                }
            }
        }
    }
}

/// The offline copy of an item, if there is one, whoever asked for it.
fn downloaded(server: &Server, rating_key: ItemId) -> Option<PathBuf> {
    Some(local_path(server, rating_key)).filter(|path| path.exists())
}

/// The active user and the server whose copies are meant.
fn scope() -> Option<(String, String)> {
    let session = Session::current();
    Some((session.user_key()?, session.machine_identifier()?))
}

impl Sync {
    pub fn current() -> Rc<Self> {
        CURRENT.with(Rc::clone)
    }

    /// Whether the active user has an offline copy of the item.
    pub fn is_downloaded(&self, rating_key: ItemId) -> bool {
        self.downloaded.borrow().contains(&rating_key)
    }

    /// Looks on the disk which items `user` has an offline copy of.
    pub fn rescan(&self, machine_identifier: &str, user: &str) {
        let dir = host::cache_dir_of(machine_identifier);
        let present = copies(&dir);
        let keys = Manifest::read(&dir, user)
            .items
            .into_keys()
            .filter(|key| present.contains(key))
            .collect();
        self.downloaded.replace(keys);
    }

    /// The items the active user wants to have offline of the server in
    /// use.
    pub fn entries(&self) -> Vec<SyncEntry> {
        scope()
            .map(|(user, machine)| store::sync_entries(&user, &machine))
            .unwrap_or_default()
    }

    /// Forgets whose copies were looked up, when someone else takes over.
    pub fn forget(&self) {
        self.downloaded.borrow_mut().clear();
        self.emit(Event::EntriesChanged);
    }

    pub fn connect(&self, listener: impl Fn(&Event) + 'static) {
        self.listeners.borrow_mut().push(Rc::new(listener));
    }

    fn emit(&self, event: Event) {
        let listeners: Vec<_> = self.listeners.borrow().clone();
        for listener in listeners {
            listener(&event);
        }
    }

    pub fn add(self: &Rc<Self>, entry: SyncEntry) {
        let Some((user, machine)) = scope() else {
            return;
        };
        store::add_sync_entry(&user, &machine, &entry);
        self.emit(Event::EntriesChanged);
        self.run();
    }

    pub fn remove(&self, rating_key: ItemId) {
        let Some((user, machine)) = scope() else {
            return;
        };
        store::remove_sync_entry(&user, &machine, rating_key);
        self.emit(Event::EntriesChanged);
    }

    /// Downloads what is missing and deletes copies that are no longer
    /// wanted. Does nothing while a run is in progress.
    pub fn run(self: &Rc<Self>) {
        let session = Session::current();
        let (Some(server), Some(user)) = (session.server(), session.user_key()) else {
            return;
        };
        if !server.supports(Feature::Downloads) || self.busy.replace(true) {
            return;
        }
        self.emit(Event::Busy(true));
        let sync = self.clone();
        let task = task::spawn_local(async move {
            // Before the server is asked how far the user is.
            push_progress(&server, &user).await;
            if let Err(err) = sync.run_once(&server, &user).await {
                crate::notify::failure(&crate::i18n::gettext("Sync failed"), &err);
            }
            sync.task.take();
            sync.busy.set(false);
            sync.emit(Event::Busy(false));
        });
        self.task.replace(Some(task));
    }

    pub fn is_busy(&self) -> bool {
        self.busy.get()
    }

    /// Stops the running sync. The download in progress is kept and continued
    /// by the next run.
    pub fn cancel(&self) {
        let Some(task) = self.task.take() else {
            return;
        };
        // Dropping the task also aborts the network request it waits for.
        // What was downloaded so far stays, to be continued next time.
        task.abort();
        self.busy.set(false);
        self.emit(Event::Busy(false));
    }

    /// Sees to it that the user has a copy of `item`, fetching it when it
    /// is not there; whether there is one now.
    async fn have(
        &self,
        server: &Server,
        user: &str,
        item: &Item,
        (converted, height): (bool, Option<u32>),
        watched: Watched,
        manifest: &mut Manifest,
    ) -> bool {
        let dir = server.cache_dir();
        if downloaded(server, item.rating_key).is_some() {
            // Copies from before the details were stored get them now. The
            // file may be there for someone else; it serves this user as
            // well.
            if !sidecar(&dir, item.rating_key).exists() {
                write_sidecar(&dir, item);
            }
            manifest.items.insert(item.rating_key, watched);
            self.downloaded.borrow_mut().insert(item.rating_key);
            return true;
        }
        // What is gone would be converted to nothing, or fail without a word
        // of why.
        let asked = (server.clone(), item.clone());
        let gone = runtime::run(async move {
            let (server, item) = asked;
            // A list does not always tell what files its items have.
            let known = if item.parts().next().is_some() {
                Some(item)
            } else {
                server.item(item.rating_key).await.ok()
            };
            match known {
                Some(item) => server.file_is_gone(&item).await,
                None => false,
            }
        })
        .await;
        if gone {
            let err = girens_model::Error::FileGone(item.rating_key);
            crate::notify::failure(&crate::i18n::gettext("The file is not on the server (any more)"), &err);
            return false;
        }
        self.emit(Event::Downloading(Box::new(item.clone()), true));
        let result = self.download(server, item, converted, height).await;
        if result.is_ok() {
            write_sidecar(&dir, item);
            manifest.items.insert(item.rating_key, watched);
            self.downloaded.borrow_mut().insert(item.rating_key);
            // So that the copy is the user's even when the rest of the run
            // is cancelled.
            let mut so_far = Manifest::read(&dir, user);
            so_far.items.entry(item.rating_key).or_insert(watched);
            so_far.write(&dir, user);
        }
        self.emit(Event::Downloading(Box::new(item.clone()), false));
        match result {
            Ok(()) => true,
            Err(err) => {
                crate::notify::failure(&crate::i18n::gettext("Could not download an item"), &err);
                false
            }
        }
    }

    /// Forgets what the active user played, and with it the copies the
    /// music cache holds: a run takes them away.
    pub fn clear_cache(self: &Rc<Self>) {
        let Some((user, machine)) = scope() else {
            return;
        };
        Played::forget(&host::cache_dir_of(&machine), &user);
        self.run();
    }

    async fn run_once(&self, server: &Server, user: &str) -> Result<(), girens_model::Error> {
        let dir = server.cache_dir();
        let mut wanted = HashSet::new();
        // What the user has a copy of when this run is over.
        let mut manifest = Manifest::default();
        let before = Manifest::read(&dir, user);
        let watched = |item: &Item| {
            before
                .items
                .get(&item.rating_key)
                .map_or_else(|| Watched::of(item), |known| known.updated(item))
        };
        for entry in store::sync_entries(user, server.machine_identifier()) {
            let items = {
                let server = server.clone();
                runtime::run(async move { expand(&server, entry.rating_key).await }).await
            };
            let items = match items {
                Ok(items) => items,
                Err(girens_model::Error::NotFound(key)) => {
                    log::warn!("Synced item {key} no longer exists on the server");
                    continue;
                }
                // Without the full list nothing may be deleted below.
                Err(err) => return Err(err),
            };
            for item in selected(items, &entry) {
                wanted.insert(item.rating_key);
                let watched = watched(&item);
                let how = (entry.converted, entry.height);
                self.have(server, user, &item, how, watched, &mut manifest).await;
            }
        }

        // The music cache: the tracks played last, as far as they fit.
        let cache = store::music_cache(user, server.machine_identifier());
        if cache.enabled {
            let there = copies(&dir);
            let kept_bytes = wanted
                .iter()
                .filter(|key| there.contains(key))
                .map(|key| size_of(&copy_path(&dir, *key)))
                .sum();
            let cached = Played::read(&dir, user)
                .tracks
                .iter()
                .filter(|key| there.contains(key) && !wanted.contains(key))
                .map(|key| (*key, size_of(&copy_path(&dir, *key))))
                .collect();
            let playing = crate::player::now_playing();
            let plan = plan_cache(
                &Played::read(&dir, user).tracks,
                &wanted,
                kept_bytes,
                &cached,
                &cache,
                playing,
            );
            for key in plan.stay {
                wanted.insert(key);
                manifest.cached.insert(key);
                manifest
                    .items
                    .insert(key, before.items.get(&key).copied().unwrap_or_default());
                self.downloaded.borrow_mut().insert(key);
            }
            for key in plan.fetch {
                let item = {
                    let server = server.clone();
                    runtime::run(async move { server.item(key).await }).await
                };
                // A track that is gone, or a server that does not answer:
                // the cache does without.
                let Ok(item) = item else {
                    continue;
                };
                wanted.insert(key);
                let watched = watched(&item);
                let how = (cache.converted, None);
                if self.have(server, user, &item, how, watched, &mut manifest).await {
                    manifest.cached.insert(key);
                    let mut so_far = Manifest::read(&dir, user);
                    so_far.cached.insert(key);
                    so_far.write(&dir, user);
                }
            }
        }

        manifest
            .merged(&before, &Manifest::read(&dir, user))
            .write(&dir, user);
        // Remove copies, complete or partial, of items that nobody syncs
        // any more. A partial copy of an item this user wants stays: the
        // next run continues it.
        let mut keep = Manifest::wanted_by_anyone(&dir);
        keep.extend(wanted);
        prune(&dir, &keep);
        self.rescan(server.machine_identifier(), user);
        Ok(())
    }
}

/// Where the playable items behind a synced item are found.
#[derive(Debug, PartialEq, Eq)]
enum Behind {
    /// The item is played itself.
    Itself,
    /// What the item holds directly: the tracks of an album, the episodes
    /// of a season.
    Children,
    /// Everything below the item, however deep.
    Leaves,
    PlaylistItems,
    /// Nothing that can be kept.
    Nothing,
}

fn behind(kind: ItemKind) -> Behind {
    match kind {
        kind if kind.is_playable() => Behind::Itself,
        ItemKind::Album | ItemKind::Season => Behind::Children,
        ItemKind::Artist | ItemKind::Show => Behind::Leaves,
        ItemKind::Playlist => Behind::PlaylistItems,
        _ => Behind::Nothing,
    }
}

/// What of `items`, in the order of the server, an entry keeps.
///
/// The next few that were not watched go on from where the user is: with
/// episode 6 the last one watched, two more are 7 and 8, also when an
/// earlier one was skipped. One that was started and not finished is the
/// first of them.
fn selected(items: Vec<Item>, entry: &SyncEntry) -> Vec<Item> {
    let max = entry.max_items.map_or(usize::MAX, |max| max as usize);
    if !entry.only_unwatched {
        return items.into_iter().take(max).collect();
    }
    let video = |item: &Item| matches!(item.kind, ItemKind::Movie | ItemKind::Episode);
    let from = match entry.max_items {
        Some(_) => items
            .iter()
            .rposition(|item| video(item) && (item.is_watched() || item.view_offset > 0))
            .map_or(0, |last| if items[last].is_watched() { last + 1 } else { last }),
        // Everything that was not watched, wherever it is.
        None => 0,
    };
    items
        .into_iter()
        .skip(from)
        .filter(|item| video(item) && !item.is_watched())
        .take(max)
        .collect()
}

/// The playable items behind a synced item.
async fn expand(server: &Server, rating_key: ItemId) -> Result<Vec<Item>, girens_model::Error> {
    let item = server.item(rating_key).await?;
    match behind(item.kind) {
        Behind::Itself => Ok(vec![item]),
        Behind::Children => server.children(rating_key).await,
        Behind::Leaves => server.all_leaves(rating_key).await,
        Behind::PlaylistItems => server.playlist_items(rating_key).await,
        Behind::Nothing => Ok(Vec::new()),
    }
}

impl Sync {
    /// A page in a browser has no disk to keep a copy on.
    #[cfg(target_arch = "wasm32")]
    async fn download(
        &self,
        _server: &Server,
        _item: &Item,
        _converted: bool,
        _height: Option<u32>,
    ) -> Result<(), String> {
        Err("a page in a browser keeps no copies".to_owned())
    }

    /// Downloads one item, reporting progress twice a second.
    #[cfg(not(target_arch = "wasm32"))]
    async fn download(
        &self,
        server: &Server,
        item: &Item,
        converted: bool,
        height: Option<u32>,
    ) -> Result<(), String> {
        let key = item.rating_key;
        // An original file has a known size: refuse it when it does not fit,
        // rather than filling the disk.
        if let (false, Some(size)) = (converted, item.parts().next().and_then(|part| part.size)) {
            let free = free_space(&server.cache_dir());
            if free.is_some_and(|free| free < size.saturating_add(DISK_RESERVE)) {
                return Err(crate::i18n::gettext(
                    "Not enough disk space for the download",
                ));
            }
        }
        let counters = Arc::new((AtomicU64::new(0), AtomicU64::new(0)));
        let reporter = task::every(Duration::from_millis(500), {
            let counters = counters.clone();
            move || {
                let received = counters.0.load(Ordering::Relaxed);
                let total = counters.1.load(Ordering::Relaxed);
                let fraction = (total > 0).then(|| received as f64 / total as f64);
                Sync::current().emit(Event::Progress(key, fraction));
                task::ControlFlow::Continue
            }
        });
        // Stops the reports when the download ends or is cancelled.
        struct StopOnDrop(Option<task::Timer>);
        impl Drop for StopOnDrop {
            fn drop(&mut self) {
                if let Some(source) = self.0.take() {
                    source.remove();
                }
            }
        }
        let _reporter = StopOnDrop(Some(reporter));

        let target = local_path(server, key);
        let (server, item) = (server.clone(), item.clone());
        // The height that was asked for, or what converted playback is set to.
        let resolution = match height {
            Some(height) => format!("{}x{height}", (height * 16 / 9).div_ceil(2) * 2),
            None => host::settings().string("transcode-media-to-resolution"),
        };
        let resolution = (converted && !item.kind.is_audio()).then_some(resolution);
        let height = height.filter(|_| converted && !item.kind.is_audio());
        if let Some(ister) = server.as_ister().cloned() {
            // A stream is copied part by part into a folder, which takes
            // the place of the file once it is whole.
            let partial = PathBuf::from(format!("{}.tmp", target.display()));
            return runtime::run(async move {
                let progress = move |done: u64, total: u64| {
                    counters.0.store(done, Ordering::Relaxed);
                    counters.1.store(total, Ordering::Relaxed);
                };
                ister
                    .download_stream(&item, converted, height, &partial, progress)
                    .await?;
                tokio::fs::rename(&partial, &target)
                    .await
                    .map_err(|source| girens_model::Error::Io {
                        path: target.display().to_string(),
                        source,
                    })
            })
            .await
            .map_err(|err: girens_model::Error| err.to_string());
        }
        // The player of iOS and macOS does not open the one file a
        // conversion comes as; it does play the stream, kept part by part.
        #[cfg(target_vendor = "apple")]
        if let Some(source) = resolution
            .as_deref()
            .and_then(|resolution| server.download_list(&item, resolution))
        {
            let partial = PathBuf::from(format!("{}.tmp", target.display()));
            return runtime::run(async move {
                let progress = move |done: u64, total: u64| {
                    counters.0.store(done, Ordering::Relaxed);
                    counters.1.store(total, Ordering::Relaxed);
                };
                let result = copy_stream(&source.url, &partial, progress).await;
                if let Some(session) = &source.session {
                    if let Err(err) = server.end_stream(&item, session).await {
                        log::warn!("Could not end the transcode session: {err}");
                    }
                }
                result?;
                tokio::fs::rename(&partial, &target)
                    .await
                    .map_err(|source| girens_model::Error::Io {
                        path: target.display().to_string(),
                        source,
                    })
            })
            .await
            .map_err(|err: girens_model::Error| err.to_string());
        }
        runtime::run(async move {
            let progress = move |received: u64, total: Option<u64>| {
                counters.0.store(received, Ordering::Relaxed);
                counters.1.store(total.unwrap_or(0), Ordering::Relaxed);
            };
            let source = server.download_source(&item, resolution.as_deref())?;
            // A conversion cannot be continued, so it always starts over.
            let result = girens_model::net::download_to_file_with_progress(
                &source.url,
                &target,
                source.session.is_none(),
                progress,
            )
            .await;
            if let Some(session) = &source.session {
                if let Err(err) = server.end_stream(&item, session).await {
                    log::warn!("Could not end the transcode session: {err}");
                }
            }
            // A conversion that fails still answers, with nothing in it.
            let empty = tokio::fs::metadata(&target)
                .await
                .is_ok_and(|file| file.is_file() && file.len() == 0);
            if result.is_ok() && empty {
                let _ = tokio::fs::remove_file(&target).await;
                return Err(girens_model::Error::Server(
                    "the server sent nothing to keep".into(),
                ));
            }
            result
        })
        .await
        .map_err(|err: girens_model::Error| err.to_string())
    }
}

/// Copies the stream that starts at the list `address` into the folder
/// `dir`: its lists, named as a copy of a stream is, and the parts they
/// name. `progress` hears how many of the parts are there. What an earlier
/// attempt left is not kept: a conversion starts over.
#[cfg(target_vendor = "apple")]
async fn copy_stream(
    address: &str,
    dir: &Path,
    progress: impl Fn(u64, u64) + Send,
) -> girens_model::Result<()> {
    use girens_ister::download::{localise_list, localise_master, MASTER};
    use girens_model::net::download;

    let io = |path: &Path| {
        let path = path.display().to_string();
        move |source| girens_model::Error::Io { path, source }
    };
    let text = |bytes: Vec<u8>| String::from_utf8_lossy(&bytes).into_owned();
    let _ = tokio::fs::remove_dir_all(dir).await;
    tokio::fs::create_dir_all(dir).await.map_err(io(dir))?;

    let master = girens_model::http::Url::parse(address)?;
    let (local_master, lists) = localise_master(&text(download(address).await?), &master, None)?;
    let mut parts = Vec::new();
    for (name, list) in &lists {
        let (local, of_list) = localise_list(&text(download(list.as_str()).await?), list)?;
        let path = dir.join(name);
        tokio::fs::write(&path, local).await.map_err(io(&path))?;
        parts.extend(of_list);
    }
    let total = parts.len() as u64;
    for (done, (name, part)) in parts.iter().enumerate() {
        // A part is there once the conversion has come to it.
        let mut tries = 0;
        let bytes = loop {
            match download(part.as_str()).await {
                Ok(bytes) if !bytes.is_empty() => break bytes,
                Ok(_) | Err(girens_model::Error::Status { .. }) if tries < 45 => {
                    tries += 1;
                    tokio::time::sleep(Duration::from_secs(2)).await;
                }
                Ok(_) => {
                    return Err(girens_model::Error::Server(
                        "the server sent nothing to keep".into(),
                    ))
                }
                Err(err) => return Err(err),
            }
        };
        let path = dir.join(name);
        tokio::fs::write(&path, bytes).await.map_err(io(&path))?;
        progress(done as u64 + 1, total);
    }
    if total == 0 {
        return Err(girens_model::Error::Server(
            "the stream lists nothing to play".into(),
        ));
    }
    // The first list last: with it the copy is whole.
    let path = dir.join(MASTER);
    tokio::fs::write(&path, local_master).await.map_err(io(&path))
}

/// Space to leave free on the disk after a download.
const DISK_RESERVE: u64 = 500 * 1024 * 1024;

/// Free bytes on the file system that holds `dir`.
fn free_space(dir: &std::path::Path) -> Option<u64> {
    // The directory may not exist yet; its parent is on the same disk.
    let existing = dir.ancestors().find(|path| path.exists())?;
    (host::platform().free_space)(existing)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn whatever_sync_is_offered_for_has_something_to_keep() {
        // A single track, clip or season can be synced as well.
        for kind in [ItemKind::Movie, ItemKind::Episode, ItemKind::Track, ItemKind::Clip] {
            assert_eq!(behind(kind), Behind::Itself, "{kind:?}");
        }
        assert_eq!(behind(ItemKind::Album), Behind::Children);
        assert_eq!(behind(ItemKind::Season), Behind::Children);
        assert_eq!(behind(ItemKind::Artist), Behind::Leaves);
        assert_eq!(behind(ItemKind::Show), Behind::Leaves);
        assert_eq!(behind(ItemKind::Playlist), Behind::PlaylistItems);
        assert_eq!(behind(ItemKind::Photo), Behind::Nothing);
    }

    /// Episodes numbered from 1, each `(times watched, how far in)`.
    fn episodes(state: &[(u64, u64)]) -> Vec<Item> {
        state
            .iter()
            .enumerate()
            .map(|(index, (view_count, view_offset))| {
                serde_json::from_value(serde_json::json!({
                    "ratingKey": (index + 1).to_string(),
                    "key": format!("/library/metadata/{}", index + 1),
                    "type": "episode",
                    "title": format!("Episode {}", index + 1),
                    "viewCount": view_count,
                    "viewOffset": view_offset,
                }))
                .unwrap()
            })
            .collect()
    }

    fn keys(items: Vec<Item>) -> Vec<String> {
        items.iter().map(|item| item.rating_key.to_string()).collect()
    }

    fn entry(only_unwatched: bool, max_items: Option<u32>) -> SyncEntry {
        SyncEntry {
            rating_key: ItemId::new("show"),
            converted: false,
            only_unwatched,
            max_items,
            height: None,
        }
    }

    #[test]
    fn the_next_few_go_on_from_where_the_user_is() {
        // Episode 6 was the last one watched; 2 and 3 were skipped.
        let state = [(1, 0), (0, 0), (0, 0), (1, 0), (1, 0), (1, 0), (0, 0), (0, 0), (0, 0)];
        assert_eq!(keys(selected(episodes(&state), &entry(true, Some(2)))), ["7", "8"]);
        // One that was started is the first of them, also after a watched one.
        let state = [(1, 0), (1, 0), (0, 5000), (0, 0), (0, 0)];
        assert_eq!(keys(selected(episodes(&state), &entry(true, Some(2)))), ["3", "4"]);
        // A later one that was seen before is passed over.
        let state = [(1, 0), (0, 5000), (1, 0), (0, 0), (1, 0), (0, 0)];
        assert_eq!(keys(selected(episodes(&state), &entry(true, Some(5)))), ["6"]);
        // Nothing watched yet: from the start. All watched: nothing.
        assert_eq!(keys(selected(episodes(&[(0, 0); 4]), &entry(true, Some(2)))), ["1", "2"]);
        assert!(selected(episodes(&[(1, 0); 4]), &entry(true, Some(2))).is_empty());
    }

    #[test]
    fn without_a_number_all_that_was_not_watched_is_kept() {
        let state = [(1, 0), (0, 0), (1, 0), (0, 0)];
        assert_eq!(keys(selected(episodes(&state), &entry(true, None))), ["2", "4"]);
        assert_eq!(keys(selected(episodes(&state), &entry(false, None))), ["1", "2", "3", "4"]);
        assert_eq!(keys(selected(episodes(&state), &entry(false, Some(3)))), ["1", "2", "3"]);
    }

    fn ids(keys: &[u64]) -> Vec<ItemId> {
        keys.iter().map(|key| ItemId::from(*key)).collect()
    }

    fn cache(max_tracks: u32, max_bytes: u64) -> store::MusicCache {
        store::MusicCache { enabled: true, max_tracks, max_bytes, converted: false }
    }

    #[test]
    fn the_cache_holds_the_tracks_played_last() {
        let played = ids(&[5, 4, 3, 2, 1]);
        let none = HashSet::new();
        // Three tracks: the three played last, two of which are there.
        let there = [(4.into(), 10), (2.into(), 10), (1.into(), 10)].into();
        let plan = plan_cache(&played, &none, 0, &there, &cache(3, 1000), None);
        assert_eq!(plan, CachePlan { stay: ids(&[4]), fetch: ids(&[5, 3]) });
        // What the user keeps anyway takes a place and is left alone.
        let kept: HashSet<ItemId> = ids(&[5]).into_iter().collect();
        let plan = plan_cache(&played, &kept, 0, &there, &cache(3, 1000), None);
        assert_eq!(plan, CachePlan { stay: ids(&[4]), fetch: ids(&[3]) });
    }

    #[test]
    fn the_cache_stays_within_its_room() {
        let played = ids(&[5, 4, 3, 2, 1]);
        let none = HashSet::new();
        let there = [(4.into(), 40), (3.into(), 40), (2.into(), 40)].into();
        // Room for two: what was played longest ago goes, nothing is fetched.
        let plan = plan_cache(&played, &none, 0, &there, &cache(10, 100), None);
        assert_eq!(plan, CachePlan { stay: ids(&[4, 3]), fetch: vec![] });
        // But not what plays.
        let plan = plan_cache(&played, &none, 0, &there, &cache(10, 100), Some(2.into()));
        assert_eq!(plan, CachePlan { stay: ids(&[4, 2]), fetch: vec![] });
        // What the user keeps counts: with 80 of it only one fits.
        let plan = plan_cache(&played, &none, 80, &there, &cache(10, 130), None);
        assert_eq!(plan, CachePlan { stay: ids(&[4]), fetch: vec![] });
        // With room left, as many more as are taken to fit: 40 each.
        let plan = plan_cache(&played, &none, 0, &there, &cache(10, 170), None);
        assert_eq!(plan, CachePlan { stay: ids(&[4, 3, 2]), fetch: ids(&[5]) });
    }

    #[test]
    fn a_track_is_noted_once_while_it_plays() {
        with_dir(|dir| {
            assert!(Played::note(dir, "me", 1.into()));
            assert!(!Played::note(dir, "me", 1.into()));
            assert!(Played::note(dir, "me", 2.into()));
            assert!(Played::note(dir, "me", 1.into()));
            assert_eq!(Played::read(dir, "me").tracks, ids(&[1, 2]));
            Played::forget(dir, "me");
            assert!(Played::read(dir, "me").tracks.is_empty());
        });
    }

    fn with_dir(test: impl FnOnce(&Path)) {
        let dir = std::env::temp_dir().join(format!(
            "girens-sync-test-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        test(&dir);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A copy with its details, as a sync run leaves it.
    fn copy(dir: &Path, rating_key: u64, view_offset: u64) {
        std::fs::write(copy_path(dir, rating_key.into()), "media").unwrap();
        let details = serde_json::json!({
            "ratingKey": rating_key.to_string(),
            "key": format!("/library/metadata/{rating_key}"),
            "type": "movie",
            "title": format!("Movie {rating_key}"),
            "viewOffset": view_offset,
        });
        std::fs::write(sidecar(dir, rating_key.into()), details.to_string()).unwrap();
    }

    fn manifest(dir: &Path, user: &str, keys: &[ItemId]) {
        Manifest {
            items: keys
                .iter()
                .map(|key| (*key, Watched::default()))
                .collect(),
            ..Manifest::default()
        }
        .write(dir, user);
    }

    fn titles(dir: &Path, user: &str) -> Vec<String> {
        offline_items_in(dir, user)
            .into_iter()
            .map(|item| item.title)
            .collect()
    }

    #[test]
    fn copies_from_before_become_those_of_the_user_who_was_signed_in() {
        with_dir(|dir| {
            copy(dir, 1, 60_000);
            copy(dir, 2, 0);
            std::fs::write(dir.join("item_3.tmp"), "half").unwrap();
            std::fs::write(dir.join("thumb_1"), "cover").unwrap();

            adopt_downloads_in(dir, "me");
            assert_eq!(titles(dir, "me"), ["Movie 1", "Movie 2"]);
            assert_eq!(offline_items_in(dir, "me")[0].view_offset, 60_000);
            assert!(titles(dir, "child").is_empty());

            // Not again once someone has copies of their own.
            copy(dir, 4, 0);
            adopt_downloads_in(dir, "child");
            assert!(titles(dir, "child").is_empty());
            assert_eq!(titles(dir, "me"), ["Movie 1", "Movie 2"]);
        });
    }

    #[test]
    fn everyone_sees_the_own_copies_with_the_own_progress() {
        with_dir(|dir| {
            copy(dir, 1, 60_000);
            copy(dir, 2, 0);
            manifest(dir, "me", &[ItemId::from(1), ItemId::from(2)]);
            let mut child = Manifest::default();
            child.items.insert(
                ItemId::from(2),
                Watched {
                    view_offset: 5_000,
                    view_count: 1,
                    ..Watched::default()
                },
            );
            // Wanted, but the file is not there (yet).
            child.items.insert(ItemId::from(9), Watched::default());
            child.write(dir, "child");

            assert_eq!(titles(dir, "me"), ["Movie 1", "Movie 2"]);
            // The progress in the shared details is someone else's.
            assert_eq!(offline_items_in(dir, "me")[0].view_offset, 0);
            let items = offline_items_in(dir, "child");
            assert_eq!(items.len(), 1);
            assert_eq!(items[0].title, "Movie 2");
            assert_eq!(items[0].view_offset, 5_000);
            assert_eq!(items[0].view_count, 1);
        });
    }

    #[test]
    fn what_is_watched_offline_is_kept_until_the_server_knows() {
        with_dir(|dir| {
            copy(dir, 1, 0);
            copy(dir, 2, 0);
            manifest(dir, "me", &[ItemId::from(1), ItemId::from(2)]);
            manifest(dir, "child", &[ItemId::from(1)]);

            // Half way through the first, to the end of the second.
            let hour = Some(60 * 60_000);
            assert_eq!(
                record_progress_in(dir, "me", ItemId::from(1), 30 * 60_000, hour),
                Some(30 * 60_000)
            );
            assert_eq!(record_progress_in(dir, "me", ItemId::from(2), 56 * 60_000, hour), Some(0));
            // Not a copy of this user: nothing to remember.
            assert_eq!(record_progress_in(dir, "me", ItemId::from(3), 1_000, None), None);

            let items = offline_items_in(dir, "me");
            assert_eq!(items[0].view_offset, 30 * 60_000);
            assert_eq!(items[0].view_count, 0);
            assert_eq!((items[1].view_offset, items[1].view_count), (0, 1));
            assert_eq!(offline_items_in(dir, "child")[0].view_offset, 0);

            let unsent: Vec<ItemId> = unsent_progress(dir, "me")
                .iter()
                .map(|(item, _)| item.rating_key)
                .collect();
            assert_eq!(unsent, [ItemId::from(1), ItemId::from(2)]);
            assert!(unsent_progress(dir, "child").is_empty());

            // A sync that hears older news from the server keeps this.
            let stale: Item =
                serde_json::from_str(&std::fs::read_to_string(sidecar(dir, ItemId::from(1))).unwrap()).unwrap();
            let known = Manifest::read(dir, "me").items[&ItemId::from(1)];
            assert_eq!(known.updated(&stale).view_offset, 30 * 60_000);

            // The answer to an earlier report does not count for this one.
            progress_sent_in(dir, "me", ItemId::from(1), 25 * 60_000);
            assert_eq!(unsent_progress(dir, "me").len(), 2);
            progress_sent_in(dir, "me", ItemId::from(1), 30 * 60_000);
            let unsent = unsent_progress(dir, "me");
            assert_eq!(unsent.len(), 1);
            assert_eq!(unsent[0].0.rating_key, ItemId::from(2));
            // The position stays for resuming; the server has it now too.
            let known = Manifest::read(dir, "me").items[&ItemId::from(1)];
            assert_eq!(known.view_offset, 30 * 60_000);
            assert_eq!(known.updated(&stale).view_offset, 0);
        });
    }

    #[test]
    fn what_is_watched_during_a_sync_run_outlives_it() {
        let seen = |view_offset, unsent| Watched {
            view_offset,
            unsent,
            ..Watched::default()
        };
        let manifest = |items: &[(u64, Watched)]| Manifest {
            items: items.iter().map(|(key, watched)| ((*key).into(), *watched)).collect(),
            ..Manifest::default()
        };
        // As the run found it, and what it means to keep after asking the
        // server: 4 is new, 5 is no longer wanted.
        let before = manifest(&[(1, seen(10, false)), (2, seen(20, false)), (5, seen(0, false))]);
        let planned = manifest(&[
            (1, seen(11, false)),
            (2, seen(20, false)),
            (3, seen(0, false)),
            (4, seen(0, false)),
        ]);
        // Meanwhile 2 was watched on, and 3 was downloaded and begun.
        let latest = manifest(&[
            (1, seen(10, false)),
            (2, seen(99, true)),
            (3, seen(7, false)),
            (5, seen(0, false)),
        ]);
        assert_eq!(
            planned.merged(&before, &latest),
            manifest(&[
                (1, seen(11, false)),
                (2, seen(99, true)),
                (3, seen(7, false)),
                (4, seen(0, false)),
            ])
        );
    }

    #[test]
    fn a_copy_cannot_be_kept_outside_the_folder_of_its_server() {
        with_dir(|dir| {
            let odd: ItemId = "../outside".into();
            assert_eq!(copy_path(dir, odd).parent(), Some(dir));
            assert_eq!(sidecar(dir, odd).parent(), Some(dir));
            std::fs::write(copy_path(dir, odd), "media").unwrap();
            std::fs::write(beside(&copy_path(dir, odd), ".tmp.etag"), "v1").unwrap();
            assert_eq!(copies(dir), HashSet::from([odd]));
            prune(dir, &HashSet::new());
            assert_eq!(std::fs::read_dir(dir).unwrap().count(), 0);
        });
    }

    fn beside(path: &Path, suffix: &str) -> PathBuf {
        let mut name = path.as_os_str().to_owned();
        name.push(suffix);
        name.into()
    }

    #[test]
    fn a_file_stays_for_as_long_as_someone_wants_it() {
        with_dir(|dir| {
            for key in [1, 2, 3] {
                copy(dir, key, 0);
            }
            std::fs::write(dir.join("item_3.tmp"), "half").unwrap();
            std::fs::write(dir.join("thumb_1"), "cover").unwrap();
            manifest(dir, "me", &[ItemId::from(1), ItemId::from(2)]);
            manifest(dir, "child", &[ItemId::from(2), ItemId::from(3)]);
            manifest(dir, "server:abc", &[ItemId::from(1)]);
            assert!(Manifest::path(dir, "server:abc")
                .to_string_lossy()
                .ends_with("user_server_abc.json"));

            forget_users_in(dir, &["me".to_owned()]);
            assert!(titles(dir, "me").is_empty());
            assert_eq!(copies(dir), HashSet::from([ItemId::from(1), ItemId::from(2), ItemId::from(3)]));

            forget_users_in(dir, &["child".to_owned(), "nobody".to_owned()]);
            assert_eq!(copies(dir), HashSet::from([ItemId::from(1)]));
            assert!(!dir.join("item_3.tmp").exists());
            assert!(!sidecar(dir, ItemId::from(2)).exists());
            // Covers are not copies.
            assert!(dir.join("thumb_1").exists());
            assert_eq!(titles(dir, "server:abc"), ["Movie 1"]);
        });
    }
}
