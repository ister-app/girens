//! The photos of an Ister server: the pictures and videos people made
//! themselves, by the month they were taken in, by album, by folder and by
//! place.
//!
//! They are not items like films and tracks are: nothing of them is
//! watched or queued, and they are the user's own rather than of a library
//! everybody sees.

use girens_model::{Error, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::queries;
use crate::server::IsterServer;

/// The widths the server keeps the small picture of a photo in.
const WIDTHS: [u32; 8] = [160, 240, 320, 480, 640, 960, 1280, 1920];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum PhotoKind {
    Image,
    Video,
    /// A still with a short clip of the moment around it.
    Live,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Photo {
    pub id: String,
    pub kind: PhotoKind,
    /// The local date and time it was taken at (`2024-05-01T12:30:00`).
    pub taken_at: String,
    /// The size as it shows; not known until the server read the file.
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub duration_ms: Option<f64>,
    pub blur_hash: Option<String>,
    pub favorite: bool,
    pub node_url: String,
    /// The file of a video, to play it.
    pub media_file_id: Option<String>,
    /// Whether there is a picture to show yet.
    pub has_preview: bool,
    pub file_name: String,
    pub trashed_at: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Named {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Place {
    pub id: String,
    pub name: String,
    pub state: Option<String>,
    pub country: Option<String>,
}

/// A photo with what the camera and the server know about it.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PhotoDetail {
    #[serde(flatten)]
    pub photo: Photo,
    pub taken_at_offset_minutes: Option<i32>,
    pub folder: String,
    pub size_bytes: f64,
    pub mime_type: Option<String>,
    pub make: Option<String>,
    pub model: Option<String>,
    pub lens: Option<String>,
    pub f_number: Option<f64>,
    pub exposure_time: Option<String>,
    pub iso: Option<u32>,
    pub focal_length: Option<f64>,
    pub latitude: Option<f64>,
    pub longitude: Option<f64>,
    pub altitude: Option<f64>,
    pub can_delete: bool,
    pub place: Option<Place>,
    pub uploaded_by: Option<Named>,
    #[serde(default)]
    pub albums: Vec<Named>,
}

/// How many photos a month (`2024-05`) holds.
#[derive(Debug, Clone, Deserialize)]
pub struct Bucket {
    pub month: String,
    pub count: u32,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Folder {
    pub directory_id: String,
    /// From the root of its directory, such as `anna/2024/05`.
    pub path: String,
    pub count: u32,
    pub cover: Option<Photo>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Album {
    pub id: String,
    pub name: String,
    pub is_owner: bool,
    /// What the user may do in it as a member: `VIEWER`, `CONTRIBUTOR` or
    /// `MANAGER`; none for who it belongs to.
    #[serde(default)]
    pub role: Option<String>,
    pub can_contribute: bool,
    pub can_manage: bool,
    pub photo_count: u32,
    pub owner: Named,
    pub cover: Option<Photo>,
}

/// Somebody an album is shared with.
#[derive(Debug, Clone, Deserialize)]
pub struct Member {
    pub user: Named,
    /// `VIEWER`, `CONTRIBUTOR` or `MANAGER`.
    pub role: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct PlaceCount {
    pub place: Place,
    pub count: u32,
    pub cover: Option<Photo>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Config {
    /// Whether the server has photos at all.
    pub available: bool,
    /// Where photos can be sent to; nowhere when the server takes none.
    pub upload_node_url: Option<String>,
    /// Whether photos get the name of where they were taken.
    pub places_enabled: bool,
    pub trash_retention_days: u32,
}

/// Whose photos, or which of them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum Scope {
    Mine,
    Shared,
    Album,
    All,
    Trash,
}

/// Which photos are meant; everything left out does not narrow.
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Filter {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scope: Option<Scope>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub album_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub folder: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub directory_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub favorite: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub place_id: Option<String>,
}

/// Which picture of a photo to fetch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Picture {
    /// A small one, about this many pixels wide.
    Thumb(u32),
    /// One that fills a screen, in a format every device shows.
    Full,
    /// The file as the camera made it.
    Original,
}

impl Picture {
    /// What tells this picture from the others of the photo, for a file
    /// name.
    pub fn name(self) -> String {
        match self {
            Picture::Thumb(width) => format!("{}", fitting(width)),
            Picture::Full => "full".into(),
            Picture::Original => "original".into(),
        }
    }
}

/// The next width the server keeps.
fn fitting(width: u32) -> u32 {
    WIDTHS
        .iter()
        .copied()
        .find(|known| *known >= width)
        .unwrap_or(WIDTHS[WIDTHS.len() - 1])
}

impl IsterServer {
    pub async fn photo_config(&self) -> Result<Config> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Answer {
            photo_config: Config,
        }
        let answer: Answer = self.query(queries::PHOTO_CONFIG, json!({})).await?;
        Ok(answer.photo_config)
    }

    /// The months that hold photos, newest first, with how many: the
    /// whole length of the timeline before a single photo is asked for.
    pub async fn photo_buckets(&self, filter: &Filter) -> Result<Vec<Bucket>> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Answer {
            photo_timeline_buckets: Vec<Bucket>,
        }
        let answer: Answer = self
            .query(queries::PHOTO_BUCKETS, json!({ "filter": filter }))
            .await?;
        Ok(answer.photo_timeline_buckets)
    }

    /// The photos of one month (`2024-05`), newest first.
    pub async fn photo_timeline(&self, filter: &Filter, month: &str) -> Result<Vec<Photo>> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Answer {
            photo_timeline: Vec<Photo>,
        }
        let answer: Answer = self
            .query(queries::PHOTO_TIMELINE, json!({ "filter": filter, "month": month }))
            .await?;
        Ok(answer.photo_timeline)
    }

    /// The newest photos, `limit` at most.
    pub async fn recent_photos(&self, filter: &Filter, limit: u32) -> Result<Vec<Photo>> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Answer {
            recent_photos: Vec<Photo>,
        }
        let answer: Answer = self
            .query(queries::RECENT_PHOTOS, json!({ "filter": filter, "limit": limit }))
            .await?;
        Ok(answer.recent_photos)
    }

    /// One photo; nothing when it is gone or not for the user.
    pub async fn photo(&self, id: &str) -> Result<Option<PhotoDetail>> {
        #[derive(Deserialize)]
        struct Answer {
            photo: Option<PhotoDetail>,
        }
        let answer: Answer = self.query(queries::PHOTO_DETAIL, json!({ "id": id })).await?;
        Ok(answer.photo)
    }

    /// The folders that hold photos, of the user or the ones everybody
    /// shares.
    pub async fn photo_folders(&self, scope: Scope) -> Result<Vec<Folder>> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Answer {
            photo_folders: Vec<Folder>,
        }
        let answer: Answer = self
            .query(queries::PHOTO_FOLDERS, json!({ "scope": scope }))
            .await?;
        Ok(answer.photo_folders)
    }

    /// The albums the user made or was let into.
    pub async fn photo_albums(&self) -> Result<Vec<Album>> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Answer {
            photo_albums: Vec<Album>,
        }
        let answer: Answer = self.query(queries::PHOTO_ALBUMS, json!({})).await?;
        Ok(answer.photo_albums)
    }

    /// Where photos were taken, the place with most first.
    pub async fn photo_places(&self, filter: &Filter) -> Result<Vec<PlaceCount>> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Answer {
            photo_places: Vec<PlaceCount>,
        }
        let answer: Answer = self
            .query(queries::PHOTO_PLACES, json!({ "filter": filter }))
            .await?;
        Ok(answer.photo_places)
    }

    pub async fn set_photo_favorite(&self, ids: &[String], favorite: bool) -> Result<()> {
        self.change(
            queries::SET_PHOTO_FAVORITE,
            json!({ "ids": ids, "favorite": favorite }),
        )
        .await
    }

    /// Moves photos to the trash, where they stay for a while.
    pub async fn trash_photos(&self, ids: &[String]) -> Result<()> {
        self.change(queries::TRASH_PHOTOS, json!({ "ids": ids })).await
    }

    pub async fn restore_photos(&self, ids: &[String]) -> Result<()> {
        self.change(queries::RESTORE_PHOTOS, json!({ "ids": ids })).await
    }

    /// Removes photos in the trash for good; without `ids` all of it.
    pub async fn purge_photos(&self, ids: Option<&[String]>) -> Result<()> {
        self.change(queries::PURGE_PHOTOS, json!({ "ids": ids })).await
    }

    pub async fn create_photo_album(&self, name: &str) -> Result<Album> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Answer {
            create_photo_album: Album,
        }
        let answer: Answer = self
            .query(queries::CREATE_PHOTO_ALBUM, json!({ "name": name }))
            .await?;
        Ok(answer.create_photo_album)
    }

    pub async fn rename_photo_album(&self, id: &str, name: &str) -> Result<()> {
        self.change(queries::RENAME_PHOTO_ALBUM, json!({ "id": id, "name": name }))
            .await
    }

    pub async fn delete_photo_album(&self, id: &str) -> Result<()> {
        self.change(queries::DELETE_PHOTO_ALBUM, json!({ "id": id })).await
    }

    /// The photo an album shows itself with; without one its newest.
    pub async fn set_photo_album_cover(&self, id: &str, photo: Option<&str>) -> Result<()> {
        self.change(
            queries::SET_PHOTO_ALBUM_COVER,
            json!({ "id": id, "photo": photo }),
        )
        .await
    }

    pub async fn add_photos_to_album(&self, album: &str, photos: &[String]) -> Result<()> {
        self.change(
            queries::ADD_PHOTOS_TO_ALBUM,
            json!({ "album": album, "photos": photos }),
        )
        .await
    }

    pub async fn remove_photos_from_album(&self, album: &str, photos: &[String]) -> Result<()> {
        self.change(
            queries::REMOVE_PHOTOS_FROM_ALBUM,
            json!({ "album": album, "photos": photos }),
        )
        .await
    }

    /// Sends a change of which only matters that it went through.
    /// Who is in an album with what they may do there, and besides them
    /// whom the user could add.
    pub async fn photo_album_members(&self, album: &str) -> Result<(Vec<Member>, Vec<Named>)> {
        #[derive(Deserialize)]
        struct Album {
            members: Vec<Member>,
        }
        #[derive(Deserialize)]
        struct Other {
            id: String,
            name: Option<String>,
        }
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Answer {
            photo_album: Option<Album>,
            #[serde(default)]
            shareable_users: Vec<Other>,
        }
        let answer: Answer = self.query(queries::PHOTO_ALBUM_MEMBERS, json!({ "id": album })).await?;
        let members = answer
            .photo_album
            .ok_or_else(|| Error::Server("the album is gone".into()))?
            .members;
        let others = answer
            .shareable_users
            .into_iter()
            .filter(|other| !members.iter().any(|member| member.user.id == other.id))
            .map(|other| Named {
                name: other.name.unwrap_or_else(|| other.id.clone()),
                id: other.id,
            })
            .collect();
        Ok((members, others))
    }

    /// Lets a user into an album as `role` (`VIEWER`, `CONTRIBUTOR` or
    /// `MANAGER`), changes what they may do, or without a role takes them
    /// out of it.
    pub async fn set_photo_album_member(&self, album: &str, user: &str, role: Option<&str>) -> Result<()> {
        let variables = json!({ "album": album, "user": user, "role": role });
        self.change(queries::SET_PHOTO_ALBUM_MEMBER, variables).await
    }

    /// Takes the user out of an album somebody else let them into.
    pub async fn leave_photo_album(&self, album: &str) -> Result<()> {
        self.change(queries::LEAVE_PHOTO_ALBUM, json!({ "album": album })).await
    }

    async fn change(&self, document: &str, variables: Value) -> Result<()> {
        let _: Value = self.query(document, variables).await?;
        Ok(())
    }

    /// Where the video in the media file `file` plays from, as it is.
    pub fn photo_video_url(&self, node_url: &str, file: &str) -> String {
        format!(
            "{}/hls/{file}/master.m3u8?direct=true&transcode=false&subtitleFormat=SRT{}&token={}",
            node_url.trim_end_matches('/'),
            crate::server::VIDEO_FORM,
            self.stream_token()
        )
    }

    /// Where to get a picture of the photo `id`, which the node at
    /// `node_url` serves.
    pub fn photo_url(&self, node_url: &str, id: &str, picture: Picture) -> String {
        let base = format!("{}/photo/{id}", node_url.trim_end_matches('/'));
        let token = self.stream_token();
        match picture {
            Picture::Thumb(width) => {
                format!("{base}/thumb?width={}&token={token}", fitting(width))
            }
            Picture::Full => format!("{base}/full?token={token}"),
            Picture::Original => format!("{base}/original?token={token}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_filter_says_only_what_narrows() {
        let filter = Filter {
            scope: Some(Scope::Album),
            album_id: Some("a".into()),
            ..Filter::default()
        };
        assert_eq!(
            serde_json::to_value(&filter).unwrap(),
            json!({ "scope": "ALBUM", "albumId": "a" })
        );
        assert_eq!(serde_json::to_value(Filter::default()).unwrap(), json!({}));
    }

    #[test]
    fn a_photo_is_read_with_its_details() {
        let detail: PhotoDetail = serde_json::from_value(json!({
            "id": "p", "kind": "LIVE", "takenAt": "2024-05-01T12:30:00", "width": 4000,
            "height": 3000, "durationMs": null, "blurHash": null, "favorite": true,
            "nodeUrl": "https://node", "mediaFileId": null, "hasPreview": true,
            "fileName": "a.heic", "trashedAt": null, "takenAtOffsetMinutes": 120,
            "folder": "2024", "sizeBytes": 123456.0, "mimeType": "image/heic", "make": null,
            "model": null, "lens": null, "fNumber": 1.8, "exposureTime": "1/50", "iso": 100,
            "focalLength": 4.2, "latitude": null, "longitude": null, "altitude": null,
            "canDelete": true, "place": null, "uploadedBy": null, "albums": []
        }))
        .unwrap();
        assert_eq!(detail.photo.kind, PhotoKind::Live);
        assert!(detail.photo.favorite);
        assert_eq!(detail.iso, Some(100));
    }

    #[test]
    fn a_thumb_is_asked_in_a_width_the_server_keeps() {
        assert_eq!(Picture::Thumb(300).name(), "320");
        assert_eq!(Picture::Thumb(5000).name(), "1920");
        assert_eq!(Picture::Full.name(), "full");
    }
}
