//! What the server sends, as far as it is read.

use std::collections::HashMap;

use serde::Deserialize;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub(crate) struct Items {
    #[serde(default)]
    pub items: Vec<BaseItem>,
    #[serde(default)]
    pub total_record_count: u32,
    #[serde(default)]
    pub start_index: u32,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub(crate) struct BaseItem {
    pub id: String,
    pub name: Option<String>,
    pub sort_name: Option<String>,
    #[serde(rename = "Type")]
    pub kind: Option<String>,
    pub collection_type: Option<String>,
    pub media_type: Option<String>,
    pub overview: Option<String>,
    pub production_year: Option<u32>,
    pub premiere_date: Option<String>,
    pub index_number: Option<u32>,
    pub parent_index_number: Option<u32>,
    pub run_time_ticks: Option<u64>,
    pub official_rating: Option<String>,
    pub community_rating: Option<f32>,
    pub status: Option<String>,
    pub studios: Vec<Named>,
    pub genres: Vec<String>,
    pub user_data: Option<UserData>,
    pub child_count: Option<u32>,
    pub recursive_item_count: Option<u32>,

    pub image_tags: HashMap<String, String>,
    pub backdrop_image_tags: Vec<String>,
    pub image_blur_hashes: HashMap<String, HashMap<String, String>>,
    pub parent_backdrop_item_id: Option<String>,
    pub parent_backdrop_image_tags: Vec<String>,
    pub series_primary_image_tag: Option<String>,
    pub parent_primary_image_item_id: Option<String>,
    pub parent_primary_image_tag: Option<String>,
    pub album_primary_image_tag: Option<String>,

    pub series_id: Option<String>,
    pub series_name: Option<String>,
    pub season_id: Option<String>,
    pub season_name: Option<String>,
    pub album: Option<String>,
    pub album_id: Option<String>,
    pub album_artist: Option<String>,
    pub album_artists: Vec<Named>,
    pub artist_items: Vec<Named>,
    pub playlist_item_id: Option<String>,

    pub people: Vec<Person>,
    pub chapters: Vec<Chapter>,
    pub media_sources: Vec<MediaSource>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub(crate) struct Named {
    pub name: String,
    pub id: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub(crate) struct UserData {
    pub playback_position_ticks: u64,
    pub play_count: u32,
    pub is_favorite: bool,
    pub played: bool,
    pub unplayed_item_count: Option<u32>,
    pub last_played_date: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub(crate) struct Person {
    pub id: String,
    pub name: String,
    pub role: Option<String>,
    #[serde(rename = "Type")]
    pub kind: Option<String>,
    pub primary_image_tag: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub(crate) struct Chapter {
    pub start_position_ticks: u64,
    pub name: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub(crate) struct MediaSource {
    pub id: String,
    pub name: Option<String>,
    pub container: Option<String>,
    pub size: Option<u64>,
    pub media_streams: Vec<MediaStream>,
    pub default_audio_stream_index: Option<i32>,
    pub default_subtitle_stream_index: Option<i32>,
    pub transcoding_url: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub(crate) struct MediaStream {
    #[serde(rename = "Type")]
    pub kind: String,
    pub index: i32,
    pub codec: Option<String>,
    pub title: Option<String>,
    pub display_title: Option<String>,
    pub language: Option<String>,
    pub is_external: bool,
    pub is_text_subtitle_stream: bool,
    pub height: Option<u32>,
    pub width: Option<u32>,
    pub bit_depth: Option<u32>,
    pub channels: Option<u32>,
    /// How the picture is kept, like `yuv420p10le`.
    pub pixel_format: Option<String>,
    /// The profile of Dolby Vision of a video that has it.
    pub dv_profile: Option<u32>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub(crate) struct PlaybackInfo {
    #[serde(default)]
    pub media_sources: Vec<MediaSource>,
    #[serde(default)]
    pub play_session_id: Option<String>,
    #[serde(default)]
    pub error_code: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub(crate) struct Segments {
    #[serde(default)]
    pub items: Vec<Segment>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub(crate) struct Segment {
    #[serde(rename = "Type")]
    pub kind: String,
    #[serde(default)]
    pub start_ticks: u64,
    #[serde(default)]
    pub end_ticks: u64,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub(crate) struct Created {
    pub id: String,
}
