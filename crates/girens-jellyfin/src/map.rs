//! From what the server sends to the items Girens shows.

use std::collections::HashMap;

use girens_model::model::{
    CastMember, Chapter, Item, ItemKind, LibrarySection, Media, Part, Stream, Tag,
};
use girens_model::ItemId;

use crate::wire;

/// The server counts time in steps of 100 nanoseconds.
pub(crate) const TICKS_PER_MS: u64 = 10_000;

/// Which streams of a file the user chose, by the id of the file: the
/// audio, and the subtitles or none.
pub(crate) type Chosen = HashMap<ItemId, (Option<i32>, Option<Option<i32>>)>;

pub(crate) fn kind(of: Option<&str>) -> ItemKind {
    match of.unwrap_or_default() {
        "Movie" | "Video" => ItemKind::Movie,
        "Series" => ItemKind::Show,
        "Season" => ItemKind::Season,
        "Episode" => ItemKind::Episode,
        "MusicArtist" => ItemKind::Artist,
        "MusicAlbum" => ItemKind::Album,
        "Audio" => ItemKind::Track,
        "Playlist" => ItemKind::Playlist,
        "MusicVideo" | "Trailer" => ItemKind::Clip,
        _ => ItemKind::Other,
    }
}

/// What the server calls the items of a kind.
pub(crate) fn type_name(kind: ItemKind) -> Option<&'static str> {
    Some(match kind {
        ItemKind::Movie => "Movie",
        ItemKind::Show => "Series",
        ItemKind::Season => "Season",
        ItemKind::Episode => "Episode",
        ItemKind::Artist => "MusicArtist",
        ItemKind::Album => "MusicAlbum",
        ItemKind::Track => "Audio",
        ItemKind::Playlist => "Playlist",
        ItemKind::Clip => "MusicVideo",
        ItemKind::Photo | ItemKind::Other => return None,
    })
}

/// A library, when it is of a kind that is shown here.
pub(crate) fn section(view: &wire::BaseItem) -> Option<LibrarySection> {
    let kind = match view.collection_type.as_deref()? {
        "movies" => ItemKind::Movie,
        "tvshows" => ItemKind::Show,
        "music" => ItemKind::Artist,
        _ => return None,
    };
    Some(LibrarySection {
        key: ItemId::new(&view.id),
        uuid: view.id.clone(),
        title: view.name.clone().unwrap_or_default(),
        kind,
    })
}

/// The image `kind` of the item `id`, as [`crate::JellyfinServer::image_url`]
/// takes it.
fn image(id: &str, kind: &str, tag: &str) -> String {
    format!("/Items/{id}/Images/{kind}?tag={tag}")
}

/// Seconds since 1970 for `2026-01-02T03:04:05.0000000Z`, the only way the
/// server writes a moment.
pub(crate) fn unix_seconds(timestamp: &str) -> Option<i64> {
    let (date, time) = timestamp.split_once('T')?;
    let mut date = date.splitn(3, '-').map(str::parse::<i64>);
    let (year, month, day) = (date.next()?.ok()?, date.next()?.ok()?, date.next()?.ok()?);
    let mut time = time.get(..8)?.splitn(3, ':').map(str::parse::<i64>);
    let (hour, minute, second) = (time.next()?.ok()?, time.next()?.ok()?, time.next()?.ok()?);
    // Days since 1970 of a date, after Howard Hinnant.
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let of_era = year.rem_euclid(400);
    let of_year = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
    let days = era * 146_097 + of_era * 365 + of_era / 4 - of_era / 100 + of_year - 719_468;
    Some(days * 86_400 + hour * 3600 + minute * 60 + second)
}

pub(crate) fn item(from: &wire::BaseItem, chosen: &Chosen) -> Item {
    let kind = kind(from.kind.as_deref());
    let id = from.id.as_str();
    let blur = |of: &str, tag: Option<&String>| {
        from.image_blur_hashes.get(of)?.get(tag?).cloned()
    };
    let primary = from.image_tags.get("Primary");
    let series_thumb = from
        .series_id
        .as_deref()
        .zip(from.series_primary_image_tag.as_deref())
        .map(|(series, tag)| image(series, "Primary", tag));
    let album_thumb = from
        .album_id
        .as_deref()
        .zip(from.album_primary_image_tag.as_deref())
        .map(|(album, tag)| image(album, "Primary", tag));
    let parent_thumb = from
        .parent_primary_image_item_id
        .as_deref()
        .zip(from.parent_primary_image_tag.as_deref())
        .map(|(parent, tag)| image(parent, "Primary", tag));
    let own_thumb = primary.map(|tag| image(id, "Primary", tag));
    let (thumb, thumb_blur_hash) = match (&own_thumb, kind) {
        (Some(thumb), _) => (Some(thumb.clone()), blur("Primary", primary)),
        // A track shows the cover of its album, a season without a cover
        // that of its series.
        (None, ItemKind::Track) => (
            album_thumb.clone(),
            blur("Primary", from.album_primary_image_tag.as_ref()),
        ),
        (None, ItemKind::Season) => (
            series_thumb.clone(),
            blur("Primary", from.series_primary_image_tag.as_ref()),
        ),
        (None, _) => (None, None),
    };
    let own_art = from
        .backdrop_image_tags
        .first()
        .map(|tag| (image(id, "Backdrop/0", tag), tag));
    let parent_art = from
        .parent_backdrop_item_id
        .as_deref()
        .zip(from.parent_backdrop_image_tags.first())
        .map(|(parent, tag)| (image(parent, "Backdrop/0", tag), tag));
    let (art, art_blur_hash) = match own_art.or(parent_art) {
        Some((art, tag)) => (Some(art), blur("Backdrop", Some(tag))),
        None => (None, None),
    };

    let user = from.user_data.clone().unwrap_or_default();
    let first_id = |list: &[wire::Named]| {
        list.first()
            .and_then(|named| named.id.as_deref())
            .map(ItemId::new)
    };
    let (parent_title, parent_rating_key, grandparent_title, grandparent_rating_key) = match kind {
        ItemKind::Episode => (
            from.season_name.clone(),
            from.season_id.as_deref().map(ItemId::new),
            from.series_name.clone(),
            from.series_id.as_deref().map(ItemId::new),
        ),
        ItemKind::Season => (
            from.series_name.clone(),
            from.series_id.as_deref().map(ItemId::new),
            None,
            None,
        ),
        ItemKind::Track => {
            let artist = from
                .album_artist
                .clone()
                .or_else(|| from.artist_items.first().map(|artist| artist.name.clone()));
            (
                from.album.clone(),
                from.album_id.as_deref().map(ItemId::new),
                artist,
                first_id(&from.album_artists).or_else(|| first_id(&from.artist_items)),
            )
        }
        ItemKind::Album => (
            from.album_artist.clone(),
            first_id(&from.album_artists),
            None,
            None,
        ),
        _ => (None, None, None, None),
    };

    // What is in a series or a season, and how much of it was played.
    let folder = matches!(kind, ItemKind::Show | ItemKind::Season);
    let leaf_count = match kind {
        ItemKind::Show => from.recursive_item_count,
        ItemKind::Season | ItemKind::Playlist | ItemKind::Album => from.child_count,
        _ => None,
    };
    let viewed_leaf_count = match (folder, leaf_count, user.unplayed_item_count) {
        (true, Some(total), Some(unplayed)) => Some(total.saturating_sub(unplayed)),
        (true, Some(total), None) if user.played => Some(total),
        _ => None,
    };
    let leaf_count = if folder && viewed_leaf_count.is_none() {
        None
    } else {
        leaf_count
    };

    Item {
        rating_key: ItemId::new(id),
        key: format!("/Items/{id}"),
        kind,
        title: from.name.clone().unwrap_or_default(),
        title_sort: from.sort_name.clone(),
        summary: from.overview.clone().filter(|text| !text.is_empty()),
        year: from.production_year,
        index: from.index_number,
        parent_index: from.parent_index_number,
        duration: from.run_time_ticks.map(|ticks| ticks / TICKS_PER_MS),
        view_offset: user.playback_position_ticks / TICKS_PER_MS,
        view_count: match (user.play_count, user.played) {
            (0, true) => 1,
            // Begun, not played to the end.
            (_, false) if !folder => 0,
            (count, _) => count,
        },
        // The server only knows favourites.
        user_rating: user.is_favorite.then_some(10.0),
        last_viewed_at: user.last_played_date.as_deref().and_then(unix_seconds),
        originally_available_at: from
            .premiere_date
            .as_deref()
            .and_then(|date| date.get(..10))
            .map(str::to_owned),
        content_rating: from.official_rating.clone().filter(|text| !text.is_empty()),
        audience_rating: from.community_rating,
        studio: from.studios.first().map(|studio| studio.name.clone()),
        status: from.status.clone(),
        thumb,
        art,
        thumb_blur_hash,
        art_blur_hash,
        parent_thumb: match kind {
            ItemKind::Track => album_thumb,
            ItemKind::Episode => parent_thumb,
            _ => None,
        },
        grandparent_thumb_blur_hash: blur("Primary", from.series_primary_image_tag.as_ref())
            .filter(|_| kind == ItemKind::Episode),
        grandparent_thumb: series_thumb.filter(|_| kind == ItemKind::Episode),
        parent_title,
        grandparent_title,
        parent_rating_key,
        grandparent_rating_key,
        leaf_count,
        viewed_leaf_count,
        child_count: from.child_count,
        playlist_type: (kind == ItemKind::Playlist).then(|| {
            match from.media_type.as_deref() {
                Some("Audio") => "audio",
                _ => "video",
            }
            .to_owned()
        }),
        playlist_item_id: from.playlist_item_id.as_deref().map(ItemId::new),
        chapters: chapters(&from.chapters, from.run_time_ticks),
        genres: from.genres.iter().map(|genre| Tag { tag: genre.clone() }).collect(),
        media: from
            .media_sources
            .iter()
            .map(|source| media(id, kind, source, chosen))
            .collect(),
        ..Item::default()
    }
}

fn chapters(from: &[wire::Chapter], length: Option<u64>) -> Vec<Chapter> {
    let starts: Vec<u64> = from
        .iter()
        .map(|chapter| chapter.start_position_ticks / TICKS_PER_MS)
        .collect();
    let length = length.map(|ticks| ticks / TICKS_PER_MS);
    from.iter()
        .enumerate()
        .map(|(index, chapter)| Chapter {
            index: index as u32 + 1,
            start_time_offset: starts[index],
            end_time_offset: starts
                .get(index + 1)
                .copied()
                .or(length)
                .unwrap_or(starts[index]),
            tag: chapter.name.clone().filter(|name| !name.is_empty()),
        })
        .collect()
}

/// The id of the stream `index` of the file `source`.
pub(crate) fn stream_id(source: &str, index: i32) -> ItemId {
    ItemId::new(&format!("{source}:{index}"))
}

/// The place of a stream in its file, from [`stream_id`].
pub(crate) fn stream_index(id: ItemId) -> Option<i32> {
    id.as_str().rsplit_once(':')?.1.parse().ok()
}

/// What subtitles kept beside the file are asked for as: what they are
/// when the player reads that, or else plain text with times.
fn subtitle_format(codec: Option<&str>) -> &'static str {
    match codec.unwrap_or_default().to_ascii_lowercase().as_str() {
        "ass" => "ass",
        "ssa" => "ssa",
        "vtt" | "webvtt" => "vtt",
        _ => "srt",
    }
}

/// The place in the file of the stream the server numbers `index`: the
/// server counts what is kept beside the file along with what is in it,
/// and puts that first.
fn in_file(streams: &[wire::MediaStream], index: i32) -> u32 {
    let beside = streams
        .iter()
        .filter(|stream| stream.is_external && stream.index < index)
        .count() as i32;
    (index - beside).max(0) as u32
}

fn media(item: &str, kind: ItemKind, source: &wire::MediaSource, chosen: &Chosen) -> Media {
    let id = ItemId::new(&source.id);
    let (audio, subtitles) = chosen.get(&id).copied().unwrap_or_default();
    let audio = audio.or(source.default_audio_stream_index);
    let subtitles = subtitles
        .unwrap_or(source.default_subtitle_stream_index)
        .filter(|index| *index >= 0);
    let streams = source
        .media_streams
        .iter()
        .filter_map(|stream| {
            let stream_type = match stream.kind.as_str() {
                "Video" => 1,
                "Audio" => 2,
                "Subtitle" => 3,
                _ => return None,
            };
            // Subtitles in a file of their own are fetched apart from the
            // video; pictures cannot be, and are left out.
            let key = match (stream_type, stream.is_external) {
                (3, true) if !stream.is_text_subtitle_stream => return None,
                (3, true) => Some(format!(
                    "/Videos/{item}/{}/Subtitles/{}/Stream.{}",
                    source.id,
                    stream.index,
                    subtitle_format(stream.codec.as_deref())
                )),
                _ => None,
            };
            Some(Stream {
                id: stream_id(&source.id, stream.index),
                stream_type,
                index: (!stream.is_external).then(|| in_file(&source.media_streams, stream.index)),
                key,
                codec: stream.codec.clone(),
                title: stream.title.clone(),
                display_title: stream.display_title.clone(),
                extended_display_title: stream.display_title.clone(),
                language: None,
                language_code: stream.language.clone(),
                selected: match stream_type {
                    2 => audio == Some(stream.index),
                    3 => subtitles == Some(stream.index),
                    _ => false,
                },
                pictures: false,
                dolby_only: false,
                dovi_profile: stream.dv_profile,
                bit_depth: stream.bit_depth.filter(|depth| stream_type == 1 && *depth > 0),
                chroma_subsampling: stream.pixel_format.as_deref().filter(|_| stream_type == 1).and_then(chroma),
                width: stream.width.filter(|_| stream_type == 1),
                height: stream.height.filter(|_| stream_type == 1),
                channels: stream.channels.filter(|channels| stream_type == 2 && *channels > 0),
            })
        })
        .collect();
    let height = source
        .media_streams
        .iter()
        .find(|stream| stream.kind == "Video")
        .and_then(|stream| stream.height.zip(stream.width));
    let stream = if kind.is_audio() { "Audio" } else { "Videos" };
    Media {
        id,
        container: source.container.clone(),
        video_resolution: height.map(|(height, width)| resolution(width, height)),
        parts: vec![Part {
            id,
            key: format!("/{stream}/{item}/stream?static=true&mediaSourceId={}", source.id),
            container: source.container.clone(),
            size: source.size,
            streams,
        }],
    }
}

/// How much colour a picture has that is kept as `format`, in the words of
/// FFmpeg.
fn chroma(format: &str) -> Option<String> {
    ["4:2:0", "4:2:2", "4:4:4"]
        .into_iter()
        .find(|chroma| format.contains(&format!("{}p", chroma.replace(':', ""))))
        .map(str::to_owned)
}

/// The name of a size of picture, as Plex gives it: `1080`, `4k`, `sd`.
fn resolution(width: u32, height: u32) -> String {
    match (width, height) {
        (width, height) if width > 2600 || height > 1500 => "4k",
        (width, height) if width > 1300 || height > 800 => "1080",
        (width, height) if width > 1000 || height > 600 => "720",
        (width, height) if width > 700 || height > 400 => "480",
        _ => "sd",
    }
    .to_owned()
}

/// Who made or plays in what `of` is.
pub(crate) fn cast(of: &wire::BaseItem) -> Vec<CastMember> {
    of.people
        .iter()
        .filter(|person| !person.id.is_empty())
        .map(|person| CastMember {
            id: person.id.clone(),
            name: person.name.clone(),
            role: person
                .role
                .clone()
                .filter(|role| !role.is_empty())
                .or_else(|| person.kind.clone().filter(|kind| kind != "Actor")),
            thumb: person
                .primary_image_tag
                .as_deref()
                .map(|tag| image(&person.id, "Primary", tag)),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_moment() {
        assert_eq!(unix_seconds("1970-01-01T00:00:00.0000000Z"), Some(0));
        assert_eq!(unix_seconds("2026-12-23T12:10:05.1234567Z"), Some(1_798_027_805));
        assert_eq!(unix_seconds("yesterday"), None);
    }

    #[test]
    fn counts_the_streams_of_the_file_without_those_beside_it() {
        let stream = |index, is_external| wire::MediaStream {
            kind: "Subtitle".into(),
            index,
            is_external,
            ..Default::default()
        };
        let streams = [stream(0, true), stream(1, false), stream(2, false), stream(3, false)];
        assert_eq!(in_file(&streams, 1), 0);
        assert_eq!(in_file(&streams, 3), 2);
        assert_eq!(in_file(&streams[1..], 3), 3);
    }

    #[test]
    fn names_a_stream_by_file_and_place() {
        let id = stream_id("abc", 3);
        assert_eq!(id.as_str(), "abc:3");
        assert_eq!(stream_index(id), Some(3));
    }
}
