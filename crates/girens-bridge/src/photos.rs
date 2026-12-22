//! The photos of an Ister server: the user's own pictures and videos, by
//! month, album, folder and place. A server without them says so in
//! [`PhotoConfig`]; everything else here is refused for it.

use girens_core::runtime::MaybeSend;
use std::future::Future;

use girens_ister::photos as wire;
use girens_ister::IsterServer;

use crate::error::BridgeError;
use crate::{server, Bridge};

#[cfg_attr(target_arch = "wasm32", girens_bridge_macros::web_type)]
#[derive(Debug, Clone, Copy, PartialEq, uniffi::Enum)]
pub enum PhotoKind {
    Image,
    Video,
    /// A still with a short clip of the moment around it.
    Live,
}

#[cfg_attr(target_arch = "wasm32", girens_bridge_macros::web_type)]
#[derive(Debug, Clone, uniffi::Record)]
pub struct Photo {
    pub id: String,
    pub kind: PhotoKind,
    /// The local date and time it was taken at (`2024-05-01T12:30:00`).
    pub taken_at: String,
    /// The size as it shows; not known until the server read the file.
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub duration_ms: Option<u64>,
    /// A few colours of it as a BlurHash, to paint until it is there.
    pub blur_hash: Option<String>,
    pub favorite: bool,
    /// The node that serves its pictures, to hand to
    /// [`Bridge::photo_picture`].
    pub node_url: String,
    /// Whether there is a picture to show yet.
    pub has_preview: bool,
    /// For a video: what to hand to `Bridge::photo_video` to play it.
    pub video_file: Option<String>,
    pub file_name: String,
    /// Whether it is in the trash.
    pub trashed: bool,
}

impl From<wire::Photo> for Photo {
    fn from(photo: wire::Photo) -> Self {
        Self {
            id: photo.id,
            kind: match photo.kind {
                wire::PhotoKind::Image => PhotoKind::Image,
                wire::PhotoKind::Video => PhotoKind::Video,
                wire::PhotoKind::Live => PhotoKind::Live,
            },
            taken_at: photo.taken_at,
            width: photo.width,
            height: photo.height,
            duration_ms: photo.duration_ms.map(|duration| duration.max(0.0) as u64),
            blur_hash: photo.blur_hash,
            favorite: photo.favorite,
            node_url: photo.node_url,
            has_preview: photo.has_preview,
            video_file: photo.media_file_id,
            file_name: photo.file_name,
            trashed: photo.trashed_at.is_some(),
        }
    }
}

fn photos(all: Vec<wire::Photo>) -> Vec<Photo> {
    all.into_iter().map(Photo::from).collect()
}

/// An album a photo is in.
#[cfg_attr(target_arch = "wasm32", girens_bridge_macros::web_type)]
#[derive(Debug, Clone, uniffi::Record)]
pub struct PhotoAlbumName {
    pub id: String,
    pub name: String,
}

/// What the camera and the server know about a photo.
#[cfg_attr(target_arch = "wasm32", girens_bridge_macros::web_type)]
#[derive(Debug, Clone, uniffi::Record)]
pub struct PhotoInfo {
    pub photo: Photo,
    pub folder: String,
    pub size_bytes: u64,
    pub mime_type: Option<String>,
    /// The make and model of the camera.
    pub camera: Option<String>,
    pub lens: Option<String>,
    pub f_number: Option<f64>,
    pub exposure_time: Option<String>,
    pub iso: Option<u32>,
    pub focal_length: Option<f64>,
    pub latitude: Option<f64>,
    pub longitude: Option<f64>,
    /// Where it was taken, as a name.
    pub place: Option<String>,
    pub uploaded_by: Option<String>,
    pub albums: Vec<PhotoAlbumName>,
    /// Whether the user may move it to the trash.
    pub can_delete: bool,
}

fn place_name(place: &wire::Place) -> String {
    [Some(&place.name), place.state.as_ref(), place.country.as_ref()]
        .into_iter()
        .flatten()
        .filter(|part| !part.is_empty())
        .cloned()
        .collect::<Vec<_>>()
        .join(", ")
}

impl From<wire::PhotoDetail> for PhotoInfo {
    fn from(detail: wire::PhotoDetail) -> Self {
        let camera = [detail.make.as_deref(), detail.model.as_deref()]
            .into_iter()
            .flatten()
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
            .join(" ");
        Self {
            photo: detail.photo.into(),
            folder: detail.folder,
            size_bytes: detail.size_bytes.max(0.0) as u64,
            mime_type: detail.mime_type,
            camera: (!camera.is_empty()).then_some(camera),
            lens: detail.lens,
            f_number: detail.f_number,
            exposure_time: detail.exposure_time,
            iso: detail.iso,
            focal_length: detail.focal_length,
            latitude: detail.latitude,
            longitude: detail.longitude,
            place: detail.place.as_ref().map(place_name),
            uploaded_by: detail.uploaded_by.map(|user| user.name),
            albums: detail
                .albums
                .into_iter()
                .map(|album| PhotoAlbumName {
                    id: album.id,
                    name: album.name,
                })
                .collect(),
            can_delete: detail.can_delete,
        }
    }
}

/// How many photos a month (`2024-05`) holds.
#[cfg_attr(target_arch = "wasm32", girens_bridge_macros::web_type)]
#[derive(Debug, Clone, uniffi::Record)]
pub struct PhotoMonth {
    pub month: String,
    pub count: u32,
}

#[cfg_attr(target_arch = "wasm32", girens_bridge_macros::web_type)]
#[derive(Debug, Clone, uniffi::Record)]
pub struct PhotoFolder {
    pub directory_id: String,
    /// From the root of its directory, such as `anna/2024/05`.
    pub path: String,
    pub count: u32,
    pub cover: Option<Photo>,
}

#[cfg_attr(target_arch = "wasm32", girens_bridge_macros::web_type)]
#[derive(Debug, Clone, uniffi::Record)]
pub struct PhotoAlbum {
    pub id: String,
    pub name: String,
    pub owner: String,
    pub is_owner: bool,
    /// Whether the user may add photos to it.
    pub can_contribute: bool,
    pub can_manage: bool,
    pub count: u32,
    pub cover: Option<Photo>,
}

impl From<wire::Album> for PhotoAlbum {
    fn from(album: wire::Album) -> Self {
        Self {
            id: album.id,
            name: album.name,
            owner: album.owner.name,
            is_owner: album.is_owner,
            can_contribute: album.can_contribute,
            can_manage: album.can_manage,
            count: album.photo_count,
            cover: album.cover.map(Photo::from),
        }
    }
}

#[cfg_attr(target_arch = "wasm32", girens_bridge_macros::web_type)]
#[derive(Debug, Clone, uniffi::Record)]
pub struct PhotoPlace {
    pub id: String,
    pub name: String,
    pub count: u32,
    pub cover: Option<Photo>,
}

#[cfg_attr(target_arch = "wasm32", girens_bridge_macros::web_type)]
#[derive(Debug, Clone, uniffi::Record)]
pub struct PhotoConfig {
    /// Whether the server has photos at all.
    pub available: bool,
    /// Whether photos can be sent to it.
    pub can_upload: bool,
    /// Whether photos get the name of where they were taken.
    pub places: bool,
    /// How many days a photo stays in the trash.
    pub trash_days: u32,
}

/// Whose photos, or which of them.
#[cfg_attr(target_arch = "wasm32", girens_bridge_macros::web_type)]
#[derive(Debug, Clone, Copy, PartialEq, uniffi::Enum)]
pub enum PhotoScope {
    Mine,
    Shared,
    Album,
    All,
    Trash,
}

/// Which photos are meant; what is left out does not narrow.
#[cfg_attr(target_arch = "wasm32", girens_bridge_macros::web_type)]
#[derive(Debug, Clone, uniffi::Record)]
pub struct PhotoFilter {
    pub scope: PhotoScope,
    pub album_id: Option<String>,
    pub directory_id: Option<String>,
    pub folder: Option<String>,
    pub favorite: bool,
    pub place_id: Option<String>,
}

impl From<PhotoFilter> for wire::Filter {
    fn from(filter: PhotoFilter) -> Self {
        Self {
            scope: Some(match filter.scope {
                PhotoScope::Mine => wire::Scope::Mine,
                PhotoScope::Shared => wire::Scope::Shared,
                PhotoScope::Album => wire::Scope::Album,
                PhotoScope::All => wire::Scope::All,
                PhotoScope::Trash => wire::Scope::Trash,
            }),
            album_id: filter.album_id,
            folder: filter.folder,
            directory_id: filter.directory_id,
            favorite: filter.favorite.then_some(true),
            place_id: filter.place_id,
        }
    }
}

impl Bridge {
    /// Asks the connected server about its photos, off the thread of the
    /// core. Only an Ister server has them.
    async fn photos<T, Ask, Asking>(&self, ask: Ask) -> Result<T, BridgeError>
    where
        T: MaybeSend + 'static,
        Ask: FnOnce(IsterServer) -> Asking + MaybeSend + 'static,
        Asking: Future<Output = girens_model::Result<T>> + MaybeSend + 'static,
    {
        self.on_core(move || async move {
            let server = server()?;
            let Some(ister) = server.as_ister().cloned() else {
                return Err(BridgeError::failed("this server has no photos"));
            };
            Ok(girens_core::runtime::run(ask(ister)).await?)
        })
        .await
    }
}

#[cfg_attr(not(target_arch = "wasm32"), uniffi::export)]
#[cfg_attr(target_arch = "wasm32", girens_bridge_macros::web)]
impl Bridge {
    /// Whether the connected server has photos, and what goes with them.
    /// A server that knows no photos has none.
    pub async fn photo_config(&self) -> Result<PhotoConfig, BridgeError> {
        let none = PhotoConfig {
            available: false,
            can_upload: false,
            places: false,
            trash_days: 0,
        };
        let asked = self
            .photos(|server| async move { server.photo_config().await })
            .await;
        Ok(match asked {
            Ok(config) => PhotoConfig {
                available: config.available,
                can_upload: config.upload_node_url.is_some(),
                places: config.places_enabled,
                trash_days: config.trash_retention_days,
            },
            // Plex, or an Ister server from before it had photos.
            Err(BridgeError::Failed { .. }) => none,
            Err(err) => return Err(err),
        })
    }

    /// The months that hold photos, newest first: the whole length of the
    /// timeline before a single photo is asked for.
    pub async fn photo_months(&self, filter: PhotoFilter) -> Result<Vec<PhotoMonth>, BridgeError> {
        self.photos(move |server| async move {
            let months = server.photo_buckets(&filter.into()).await?;
            Ok(months
                .into_iter()
                .map(|bucket| PhotoMonth {
                    month: bucket.month,
                    count: bucket.count,
                })
                .collect())
        })
        .await
    }

    /// The photos of one month (`2024-05`), newest first.
    pub async fn photos_of_month(
        &self,
        filter: PhotoFilter,
        month: String,
    ) -> Result<Vec<Photo>, BridgeError> {
        self.photos(move |server| async move {
            Ok(photos(server.photo_timeline(&filter.into(), &month).await?))
        })
        .await
    }

    /// The newest photos, `limit` at most.
    pub async fn recent_photos(
        &self,
        filter: PhotoFilter,
        limit: u32,
    ) -> Result<Vec<Photo>, BridgeError> {
        self.photos(move |server| async move {
            Ok(photos(server.recent_photos(&filter.into(), limit).await?))
        })
        .await
    }

    /// All there is to tell about a photo; nothing when it is gone.
    pub async fn photo_info(&self, id: String) -> Result<Option<PhotoInfo>, BridgeError> {
        self.photos(move |server| async move { Ok(server.photo(&id).await?.map(PhotoInfo::from)) })
            .await
    }

    /// The folders that hold photos: the user's own, or with `shared` the
    /// ones everybody sees.
    pub async fn photo_folders(&self, shared: bool) -> Result<Vec<PhotoFolder>, BridgeError> {
        self.photos(move |server| async move {
            let scope = if shared { wire::Scope::Shared } else { wire::Scope::Mine };
            Ok(server
                .photo_folders(scope)
                .await?
                .into_iter()
                .map(|folder| PhotoFolder {
                    directory_id: folder.directory_id,
                    path: folder.path,
                    count: folder.count,
                    cover: folder.cover.map(Photo::from),
                })
                .collect())
        })
        .await
    }

    /// The albums the user made or was let into.
    pub async fn photo_albums(&self) -> Result<Vec<PhotoAlbum>, BridgeError> {
        self.photos(|server| async move {
            Ok(server
                .photo_albums()
                .await?
                .into_iter()
                .map(PhotoAlbum::from)
                .collect())
        })
        .await
    }

    /// Where photos were taken, the place with most first.
    pub async fn photo_places(&self) -> Result<Vec<PhotoPlace>, BridgeError> {
        self.photos(|server| async move {
            let filter = wire::Filter::default();
            Ok(server
                .photo_places(&filter)
                .await?
                .into_iter()
                .map(|found| PhotoPlace {
                    name: place_name(&found.place),
                    id: found.place.id,
                    count: found.count,
                    cover: found.cover.map(Photo::from),
                })
                .collect())
        })
        .await
    }

    pub async fn set_photos_favorite(
        &self,
        ids: Vec<String>,
        favorite: bool,
    ) -> Result<(), BridgeError> {
        self.photos(move |server| async move { server.set_photo_favorite(&ids, favorite).await })
            .await
    }

    /// Moves photos to the trash, where they stay for
    /// [`PhotoConfig::trash_days`].
    pub async fn trash_photos(&self, ids: Vec<String>) -> Result<(), BridgeError> {
        self.photos(move |server| async move { server.trash_photos(&ids).await })
            .await
    }

    pub async fn restore_photos(&self, ids: Vec<String>) -> Result<(), BridgeError> {
        self.photos(move |server| async move { server.restore_photos(&ids).await })
            .await
    }

    /// Removes photos in the trash for good; without `ids` all of it.
    pub async fn purge_photos(&self, ids: Option<Vec<String>>) -> Result<(), BridgeError> {
        self.photos(move |server| async move { server.purge_photos(ids.as_deref()).await })
            .await
    }

    pub async fn create_photo_album(&self, name: String) -> Result<PhotoAlbum, BridgeError> {
        self.photos(move |server| async move { Ok(server.create_photo_album(&name).await?.into()) })
            .await
    }

    pub async fn rename_photo_album(&self, id: String, name: String) -> Result<(), BridgeError> {
        self.photos(move |server| async move { server.rename_photo_album(&id, &name).await })
            .await
    }

    pub async fn delete_photo_album(&self, id: String) -> Result<(), BridgeError> {
        self.photos(move |server| async move { server.delete_photo_album(&id).await })
            .await
    }

    /// The photo an album shows itself with; without one its newest.
    pub async fn set_photo_album_cover(
        &self,
        id: String,
        photo: Option<String>,
    ) -> Result<(), BridgeError> {
        self.photos(move |server| async move {
            server.set_photo_album_cover(&id, photo.as_deref()).await
        })
        .await
    }

    pub async fn add_photos_to_album(
        &self,
        album: String,
        photos: Vec<String>,
    ) -> Result<(), BridgeError> {
        self.photos(move |server| async move { server.add_photos_to_album(&album, &photos).await })
            .await
    }

    pub async fn remove_photos_from_album(
        &self,
        album: String,
        photos: Vec<String>,
    ) -> Result<(), BridgeError> {
        self.photos(move |server| async move {
            server.remove_photos_from_album(&album, &photos).await
        })
        .await
    }

    /// The file with a picture of a photo, downloaded when it was not
    /// there yet: about `width` pixels wide, or with 0 one that fills a
    /// screen. `None` when it cannot be had; the reason is logged.
    /// Where the video of a photo plays from; `file` is its
    /// [`Photo::video_file`]. The address holds a key that lasts a while,
    /// so it is asked for when the video is started.
    pub async fn photo_video(&self, file: String, node_url: String) -> Result<String, BridgeError> {
        self.photos(move |server| async move { Ok(server.photo_video_url(&node_url, &file)) })
            .await
    }

    pub async fn photo_picture(
        &self,
        id: String,
        node_url: String,
        width: u32,
    ) -> Result<Option<String>, BridgeError> {
        self.on_core(move || async move {
            let server = server()?;
            let Some(ister) = server.as_ister() else {
                return Ok(None);
            };
            let picture = match width {
                0 => wire::Picture::Full,
                width => wire::Picture::Thumb(width),
            };
            let url = ister.photo_url(&node_url, &id, picture);
            let target = || girens_core::covers::photo_target(&server, &id, &picture.name());
            match crate::fetched(url, target).await {
                Ok(place) => Ok(Some(place)),
                Err(err) => {
                    log::warn!("Could not download the photo {id}: {err}");
                    Ok(None)
                }
            }
        })
        .await
    }
}

/// What became of a photo that was sent to the server.
#[cfg_attr(target_arch = "wasm32", girens_bridge_macros::web_type)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum PhotoUploaded {
    Added,
    /// The server had it already.
    Duplicate,
}

#[cfg_attr(not(target_arch = "wasm32"), uniffi::export)]
#[cfg_attr(target_arch = "wasm32", girens_bridge_macros::web)]
impl Bridge {
    /// Sends the photo or video in the file at `path` to the photos of the
    /// user, into the album `album` when one is named. `name` is what the
    /// file is called and `taken_ms` when it was made, as far as known.
    #[cfg(not(target_arch = "wasm32"))]
    pub async fn upload_photo(
        &self,
        path: String,
        name: String,
        taken_ms: Option<i64>,
        album: Option<String>,
    ) -> Result<PhotoUploaded, BridgeError> {
        self.photos(move |server| async move {
            let uploaded = server
                .upload_photo(std::path::Path::new(&path), &name, taken_ms, album.as_deref())
                .await?;
            Ok(match uploaded {
                girens_ister::upload::Uploaded::Added => PhotoUploaded::Added,
                girens_ister::upload::Uploaded::Duplicate => PhotoUploaded::Duplicate,
            })
        })
        .await
    }

    /// Sends a photo or video of this device to the photos of the user as
    /// part of its backup: `asset` is what the device knows it by.
    #[cfg(not(target_arch = "wasm32"))]
    pub async fn backup_photo(
        &self,
        path: String,
        name: String,
        taken_ms: Option<i64>,
        asset: String,
    ) -> Result<PhotoUploaded, BridgeError> {
        self.photos(move |server| async move {
            let uploaded = server
                .backup_photo(std::path::Path::new(&path), &name, taken_ms, &asset)
                .await?;
            Ok(match uploaded {
                girens_ister::upload::Uploaded::Added => PhotoUploaded::Added,
                girens_ister::upload::Uploaded::Duplicate => PhotoUploaded::Duplicate,
            })
        })
        .await
    }
}
