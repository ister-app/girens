//! The GraphQL documents sent to the server.
//!
//! Each is a complete document: the operation followed by the fragments it
//! uses. The tests check all of them against the server's schema.

macro_rules! document {
    ($operation:expr $(, $fragment:ident)*) => {
        concat!($operation $(, "\n", $fragment!())*)
    };
}

macro_rules! image {
    () => {
        "fragment Img on Image { id type selected blurHash directory { servingNode { url } } }"
    };
}
macro_rules! metadata {
    () => {
        "fragment Meta on Metadata { language title description released genre }"
    };
}
macro_rules! status {
    () => {
        "fragment Status on WatchStatus { id watched progressInMilliseconds updatedAt }"
    };
}
macro_rules! file {
    () => {
        "fragment File on MediaFile { id size durationInMilliseconds format \
         directory { servingNode { url } } \
         mediaFileStreams { id streamIndex codecName codecType width height language title pixFmt dvProfile } \
         segments { type startInMilliseconds endInMilliseconds episodeId } }"
    };
}
/// A file as far as a list needs it: how long it plays. What it holds is
/// asked for when the item itself is.
macro_rules! file_brief {
    () => {
        "fragment File on MediaFile { id durationInMilliseconds }"
    };
}
macro_rules! movie {
    () => {
        "fragment MovieF on Movie { id name releaseYear rating images { ...Img } \
         metadata { ...Meta } watchStatus { ...Status } mediaFile { ...File } }"
    };
}
macro_rules! show {
    () => {
        "fragment ShowF on Show { id name releaseYear rating images { ...Img } metadata { ...Meta } }"
    };
}
macro_rules! episode {
    () => {
        "fragment EpisodeF on Episode { id number rating season { id number } \
         show { id name images { ...Img } } images { ...Img } metadata { ...Meta } \
         watchStatus { ...Status } mediaFile { ...File } \
         mediaFileParts { startInMilliseconds durationInMilliseconds mediaFile { id } } }"
    };
}
macro_rules! artist {
    () => {
        "fragment ArtistF on Person { id name images { ...Img } metadata { ...Meta } }"
    };
}
macro_rules! album {
    () => {
        "fragment AlbumF on Album { id name releaseYear rating artist { id name } images { ...Img } }"
    };
}
macro_rules! track {
    () => {
        "fragment TrackF on Track { id number discNumber rating playCount artist { id name } \
         artists { type person { id name } } \
         album { id name images { ...Img } } metadata { ...Meta } mediaFile { ...File } }"
    };
}
macro_rules! book {
    () => {
        "fragment BookF on Book { id title releaseYear rating author { id name } \
         images { ...Img } chapters { id } }"
    };
}
macro_rules! book_read {
    () => {
        "fragment BookRead on Book { ...BookF seriesIndex series { id name readingDirection } \
         epubFiles { id format pageCount mediaOverlays directory { servingNode { url } } } \
         watchStatus { watched readingLocation readingProgress } \
         progress { mode progress finished } metadata { ...Meta } }"
    };
}
macro_rules! chapter {
    () => {
        "fragment ChapterF on Chapter { id number author { id name } \
         book { id title images { ...Img } } metadata { ...Meta } \
         watchStatus { ...Status } mediaFile { ...File } }"
    };
}
macro_rules! podcast {
    () => {
        "fragment PodcastF on Podcast { id title author rating images { ...Img } }"
    };
}
macro_rules! podcast_episode {
    () => {
        "fragment PodcastEpisodeF on PodcastEpisode { id episodeNumber downloaded publishedAt \
         durationInMilliseconds podcast { id title author images { ...Img } } \
         metadata { ...Meta } watchStatus { ...Status } mediaFile { ...File } }"
    };
}
macro_rules! queue {
    () => {
        "fragment Queue on PlayQueue { id currentItemId shuffle \
         playQueueItems { id type movie { ...MovieF } episode { ...EpisodeF } track { ...TrackF } \
         chapter { ...ChapterF } podcastEpisode { ...PodcastEpisodeF } } }"
    };
}

pub const ME: &str = "query Me { me { id name email } }";

pub const AM_ADMIN: &str = "query AmAdmin { me { isAdmin } }";

pub const ADMIN_LIBRARIES: &str = "query AdminLibraries { libraries { id name type visibleToAll } }";

pub const ADMIN_USERS: &str =
    "query AdminUsers { users { id name email isAdmin grantedLibraries { id name type } } }";

pub const SET_LIBRARY_VISIBLE_TO_ALL: &str = "mutation SetLibraryVisibleToAll($library: ID!, $visible: Boolean!) { \
     setLibraryVisibleToAll(libraryId: $library, visibleToAll: $visible) }";

pub const SET_USER_LIBRARY_ACCESS: &str = "mutation SetUserLibraryAccess($user: ID!, $library: ID!, $granted: Boolean!) { \
     setUserLibraryAccess(userId: $user, libraryId: $library, granted: $granted) }";

pub const SCAN_LIBRARIES: &str = "mutation ScanLibraries($library: ID) { scanLibraries(libraryId: $library) }";

pub const REFRESH_METADATA: &str = "mutation RefreshMetadata($mode: MetadataRefreshMode!, $library: ID) { \
     refreshMetadata(mode: $mode, libraryId: $library) }";

pub const REBUILD_SEARCH_INDEX: &str = "mutation RebuildSearchIndex { rebuildSearchIndex }";

pub const SERVER_INFO: &str = "query ServerInfo { getServerInfo { name url nodes { id name url version } } }";

/// What every server tells of what it is busy with.
macro_rules! activity_plain {
    () => {
        "nodeName processedCount failedCount \
         processing { queue eventType startedAt subject step context }"
    };
}
/// What a server that reports on itself (6.6 and later) adds for a node.
macro_rules! node_info {
    () => {
        "nodeInfo { hostname startedAt version ffmpegMajorVersion \
         dbPool { max active idle waiting peakActive peakWaiting } }"
    };
}
macro_rules! transcode {
    () => {
        "nodeName mediaFileId title quality background context startSegment lastSegment segments"
    };
}
macro_rules! ended_transcode {
    () => {
        "nodeName mediaFileId title quality background startSegment firstSegment lastSegment \
         segments startedAt endedAt outcome reason"
    };
}
macro_rules! capacity {
    () => {
        "nodeName fileSlots fileSlotsInUse passThreads passesWaiting"
    };
}

pub const SERVER_ACTIVITY_PLAIN: &str = concat!(
    "query ServerActivity { serverActivitySnapshot { nodes { ",
    activity_plain!(),
    " } queueStats { queue depth consumers } \
     recentFailures { nodeName queue eventType errorMessage occurredAt } \
     transcodes { nodeName title quality background context } } }",
);

pub const SERVER_ACTIVITY: &str = concat!(
    "query ServerActivity { serverActivitySnapshot { nodes { ",
    activity_plain!(),
    " ",
    node_info!(),
    " } queueStats { queue depth consumers } \
     recentFailures { nodeName queue eventType errorMessage occurredAt } \
     transcodes { ",
    transcode!(),
    " } transcodeCapacity { ",
    capacity!(),
    " } endedTranscodes { ",
    ended_transcode!(),
    " } } }",
);

pub const SERVER_ACTIVITY_CHANGES_PLAIN: &str = concat!(
    "subscription ServerActivityChanges { serverActivity { type ",
    activity_plain!(),
    " queueStats { queue depth consumers } \
     failure { nodeName queue eventType errorMessage occurredAt } \
     transcodes { nodeName title quality background context } } }",
);

pub const SERVER_ACTIVITY_CHANGES: &str = concat!(
    "subscription ServerActivityChanges { serverActivity { type ",
    activity_plain!(),
    " ",
    node_info!(),
    " queueStats { queue depth consumers } \
     failure { nodeName queue eventType errorMessage occurredAt } \
     transcodes { ",
    transcode!(),
    " } transcodeCapacity { ",
    capacity!(),
    " } endedTranscodes { ",
    ended_transcode!(),
    " } } }",
);

/// Asked to find out whether the server has what came with its
/// diagnostics; an older one refuses the question.
pub const KNOWS_DIAGNOSTICS: &str = "query KnowsDiagnostics { scheduledJobRuns { name } }";

pub const DEAD_LETTERS: &str = "query DeadLetters($limit: Int) { deadLetters(limit: $limit) { \
     id eventType queue errorMessage stackTrace occurredAt payload } }";

pub const REPLAY_DEAD_LETTERS: &str = "mutation ReplayDeadLetters($filter: DeadLetterFilter) { \
     replayDeadLetters(filter: $filter) }";

pub const DISCARD_DEAD_LETTERS: &str = "mutation DiscardDeadLetters($filter: DeadLetterFilter!) { \
     discardDeadLetters(filter: $filter) }";

pub const REPUBLISH_EVENT: &str = "mutation RepublishEvent($event: RepublishableEvent!, $ids: [ID!]!) { \
     republishEvent(eventType: $event, ids: $ids) { published notFound unsupported } }";

pub const CONSISTENCY_REPORT: &str = "query ConsistencyReport($check: ConsistencyCheck!, $library: ID, $limit: Int) { \
     consistencyReport(check: $check, libraryId: $library, limit: $limit) { \
     check total items { type id title detail } } }";

pub const MAINTENANCE: &str = "query Maintenance { \
     maintenanceRuns { job directoryName nodeName ranAt dryRun affected bytes kept examples error } \
     scheduledJobRuns { name lastRunAt } }";

pub const TRANSCODE_STATE: &str = concat!(
    "query TranscodeState($file: ID!) { transcodeState(mediaFileId: $file) { \
     mediaFileId nodeName localFiles sharedTmp masterPlaylist legacyTiming viewers \
     renditions { rendition seekable done segmentsAdvertised segmentsPresent segmentsShared \
     missing { from to } activeStarts } running { ",
    transcode!(),
    " } ended { ",
    ended_transcode!(),
    " } } }",
);

/// The files of an item, for asking the server about one of them.
pub const MEDIA_FILES_OF_MOVIE: &str = "query MediaFilesOfMovie($id: ID!) { movieById(id: $id) { mediaFile { id path } } }";

pub const MEDIA_FILES_OF_EPISODE: &str = "query MediaFilesOfEpisode($id: ID!) { episodeById(id: $id) { mediaFile { id path } } }";

pub const LIBRARIES: &str = "query Libraries { libraries { id name type } }";

pub const USER_SETTINGS: &str = "query UserSettings { userSettings { \
     preferredAudioLanguages preferredSubtitleLanguages hideSubtitlesMatchingAudio autoSkipIntro } }";

pub const CREATE_STREAM_TOKEN: &str = "mutation CreateStreamToken { createStreamToken { token } }";

pub const MOVIES: &str = document!(
    "query Movies($library: ID, $page: Int, $size: Int, $sorting: SortingEnum, $order: SortingOrder) { \
     movies(libraryId: $library, page: $page, size: $size, sorting: $sorting, sortingOrder: $order) { \
     totalElements content { ...MovieF } } }",
    movie,
    image,
    metadata,
    status,
    file_brief
);

pub const SHOWS: &str = document!(
    "query Shows($library: ID, $page: Int, $size: Int, $sorting: SortingEnum, $order: SortingOrder) { \
     shows(libraryId: $library, page: $page, size: $size, sorting: $sorting, sortingOrder: $order) { \
     totalElements content { ...ShowF } } }",
    show,
    image,
    metadata
);

pub const ARTISTS: &str = document!(
    "query Artists($library: ID, $page: Int, $size: Int, $sorting: SortingEnum, $order: SortingOrder) { \
     persons(libraryId: $library, page: $page, size: $size, sorting: $sorting, sortingOrder: $order) { \
     totalElements content { ...ArtistF } } }",
    artist,
    image,
    metadata
);

pub const ALBUMS: &str = document!(
    "query Albums($library: ID, $artist: ID, $page: Int, $size: Int, $sorting: SortingEnum, $order: SortingOrder) { \
     albums(libraryId: $library, artistId: $artist, page: $page, size: $size, sorting: $sorting, sortingOrder: $order) { \
     totalElements content { ...AlbumF } } }",
    album,
    image
);

pub const TRACKS: &str = document!(
    "query Tracks($library: ID, $artist: ID, $page: Int, $size: Int, $sorting: SortingEnum, $order: SortingOrder) { \
     tracks(libraryId: $library, artistId: $artist, page: $page, size: $size, sorting: $sorting, sortingOrder: $order) { \
     totalElements content { ...TrackF } } }",
    track,
    image,
    metadata,
    file_brief
);

/// What fits the rules of a playlist that is made by them, of each kind
/// such a playlist can hold.
pub const FILTERED_TRACKS: &str = document!(
    "query FilteredTracks($library: ID, $page: Int, $size: Int, $sorting: SortingEnum, $order: SortingOrder, $filter: MediaFilterInput) { \
     tracks(libraryId: $library, page: $page, size: $size, sorting: $sorting, sortingOrder: $order, filter: $filter) { \
     totalElements content { ...TrackF } } }",
    track,
    image,
    metadata,
    file_brief
);

pub const FILTERED_MOVIES: &str = document!(
    "query FilteredMovies($library: ID, $page: Int, $size: Int, $sorting: SortingEnum, $order: SortingOrder, $filter: MediaFilterInput) { \
     movies(libraryId: $library, page: $page, size: $size, sorting: $sorting, sortingOrder: $order, filter: $filter) { \
     totalElements content { ...MovieF } } }",
    movie,
    image,
    metadata,
    status,
    file_brief
);

pub const FILTERED_EPISODES: &str = document!(
    "query FilteredEpisodes($library: ID, $page: Int, $size: Int, $sorting: SortingEnum, $order: SortingOrder, $filter: MediaFilterInput) { \
     episodes(libraryId: $library, page: $page, size: $size, sorting: $sorting, sortingOrder: $order, filter: $filter) { \
     totalElements content { ...EpisodeF } } }",
    episode,
    image,
    metadata,
    status,
    file_brief
);

pub const EPISODES: &str = document!(
    "query Episodes($library: ID, $page: Int, $size: Int, $sorting: SortingEnum, $order: SortingOrder) { \
     episodes(libraryId: $library, page: $page, size: $size, sorting: $sorting, sortingOrder: $order) { \
     totalElements content { ...EpisodeF } } }",
    episode,
    image,
    metadata,
    status,
    file_brief
);

pub const MOVIE: &str = document!(
    "query Movie($id: ID) { movieById(id: $id) { ...MovieF voteAverage contentRating status studios } }",
    movie,
    image,
    metadata,
    status,
    file
);

/// A show with what tells how much of it was watched.
pub const SHOW: &str = document!(
    "query Show($id: ID) { showById(id: $id) { ...ShowF voteAverage contentRating status networks \
     seasons { id number episodes { id watchStatus { watched } } } } }",
    show,
    image,
    metadata
);

pub const SHOW_EPISODES: &str = document!(
    "query ShowEpisodes($id: ID) { showById(id: $id) { episodes { ...EpisodeF } } }",
    episode,
    image,
    metadata,
    status,
    file_brief
);

pub const SEASON: &str = document!(
    "query Season($id: ID) { seasonById(id: $id) { id number show { ...ShowF } \
     episodes { ...EpisodeF } } }",
    show,
    episode,
    image,
    metadata,
    status,
    file_brief
);

pub const EPISODE: &str = document!(
    "query Episode($id: ID) { episodeById(id: $id) { ...EpisodeF } }",
    episode,
    image,
    metadata,
    status,
    file
);

pub const ARTIST: &str = document!(
    "query Artist($id: ID) { personById(id: $id) { ...ArtistF albums { ...AlbumF metadata { ...Meta } } } }",
    artist,
    album,
    image,
    metadata
);

pub const ALBUM: &str = document!(
    "query Album($id: ID) { albumById(id: $id) { ...AlbumF metadata { ...Meta } tracks { ...TrackF } } }",
    album,
    track,
    image,
    metadata,
    file_brief
);

pub const TRACK: &str = document!(
    "query Track($id: ID) { trackById(id: $id) { ...TrackF } }",
    track,
    image,
    metadata,
    file
);

pub const BOOKS: &str = document!(
    "query Books($library: ID, $page: Int, $size: Int, $sorting: SortingEnum, $order: SortingOrder) { \
     books(libraryId: $library, page: $page, size: $size, sorting: $sorting, sortingOrder: $order) { \
     totalElements content { ...BookF } } }",
    book,
    image
);

pub const BOOK_TO_READ: &str = document!(
    "query BookToRead($id: ID) { bookById(id: $id) { ...BookRead } }",
    book_read,
    book,
    image,
    metadata
);

pub const SERIES_LIST: &str = document!(
    "query SeriesList($library: ID, $page: Int, $size: Int) { \
     series(libraryId: $library, page: $page, size: $size) { totalElements \
     content { id name startYear readingDirection cover { ...Img } } } }",
    image
);

pub const SERIES: &str = document!(
    "query Series($id: ID) { seriesById(id: $id) { id name startYear readingDirection \
     cover { ...Img } metadata { ...Meta } books { ...BookRead } } }",
    book_read,
    book,
    image,
    metadata
);

pub const UPDATE_READING_PROGRESS: &str = "mutation UpdateReadingProgress($book: ID!, $location: String!, \
     $progress: Float!) { updateReadingProgress(bookId: $book, location: $location, progress: $progress) { id } }";

pub const SET_SERIES_DIRECTION: &str = "mutation SetSeriesDirection($series: ID!, $direction: ReadingDirection) { \
     setSeriesReadingDirection(seriesId: $series, direction: $direction) }";

pub const BOOK: &str = document!(
    "query Book($id: ID) { bookById(id: $id) { ...BookF metadata { ...Meta } chapters { ...ChapterF } } }",
    book,
    chapter,
    image,
    metadata,
    status,
    file_brief
);

pub const CHAPTER: &str = document!(
    "query Chapter($id: ID) { chapterById(id: $id) { ...ChapterF } }",
    chapter,
    image,
    metadata,
    status,
    file
);

pub const PODCASTS: &str = document!(
    "query Podcasts($library: ID, $page: Int, $size: Int, $sorting: SortingEnum, $order: SortingOrder) { \
     podcasts(libraryId: $library, page: $page, size: $size, sorting: $sorting, sortingOrder: $order) { \
     totalElements content { ...PodcastF } } }",
    podcast,
    image
);

pub const PODCAST: &str = document!(
    "query Podcast($id: ID) { podcastById(id: $id) { ...PodcastF episodeOrder metadata { ...Meta } } }",
    podcast,
    image,
    metadata
);

pub const PODCAST_EPISODES: &str = document!(
    "query PodcastEpisodes($podcast: ID!, $page: Int, $size: Int) { \
     podcastEpisodes(podcastId: $podcast, page: $page, size: $size) { \
     totalElements content { ...PodcastEpisodeF } } }",
    podcast_episode,
    image,
    metadata,
    status,
    file_brief
);

pub const PODCAST_EPISODE: &str = document!(
    "query PodcastEpisode($id: ID) { podcastEpisodeById(id: $id) { ...PodcastEpisodeF } }",
    podcast_episode,
    image,
    metadata,
    status,
    file
);

pub const RECENTLY_WATCHED: &str = document!(
    "query RecentlyWatched($library: ID) { recentlyWatched(libraryId: $library) { \
     type movie { ...MovieF } episode { ...EpisodeF } chapter { ...ChapterF } \
     book { ...BookF } podcastEpisode { ...PodcastEpisodeF } } }",
    book,
    chapter,
    podcast_episode,
    movie,
    episode,
    image,
    metadata,
    status,
    file_brief
);

pub const SEARCH: &str = document!(
    "query Search($term: String!, $size: Int) { search(term: $term, size: $size) { __typename \
     ... on Movie { ...MovieF } ... on Show { ...ShowF } ... on Episode { ...EpisodeF } \
     ... on Person { ...ArtistF } ... on Album { ...AlbumF } ... on Track { ...TrackF } } }",
    movie,
    show,
    episode,
    artist,
    album,
    track,
    image,
    metadata,
    status,
    file_brief
);

// What a user played and rated of a library, a query for each kind of
// library.

pub const DISCOVER_MOVIES: &str = document!(
    "query DiscoverMovies($library: ID!, $limit: Int) { libraryById(id: $library) { id \
     recentlyPlayedMovies(limit: $limit) { ...MovieF } mostPlayedMovies(limit: $limit) { ...MovieF } \
     highestRatedMovies(limit: $limit) { ...MovieF } } }",
    movie,
    image,
    metadata,
    status,
    file_brief
);

pub const DISCOVER_SHOWS: &str = document!(
    "query DiscoverShows($library: ID!, $limit: Int) { libraryById(id: $library) { id \
     recentlyPlayedShows(limit: $limit) { ...ShowF } mostPlayedShows(limit: $limit) { ...ShowF } \
     highestRatedShows(limit: $limit) { ...ShowF } } }",
    show,
    image,
    metadata
);

pub const DISCOVER_ALBUMS: &str = document!(
    "query DiscoverAlbums($library: ID!, $limit: Int) { libraryById(id: $library) { id \
     recentlyPlayedAlbums(limit: $limit) { ...AlbumF } mostPlayedAlbums(limit: $limit) { ...AlbumF } \
     highestRatedAlbums(limit: $limit) { ...AlbumF } } }",
    album,
    image
);

pub const ARTIST_DISCOVER: &str = document!(
    "query ArtistDiscover($id: ID, $limit: Int) { personById(id: $id) { id \
     topPlayedTracks(limit: $limit) { ...TrackF } recentlyPlayedTracks(limit: $limit) { ...TrackF } \
     topRatedTracks(limit: $limit) { ...TrackF } recentlyAddedTracks(limit: $limit) { ...TrackF } } \
     albums(appearsOnArtistId: $id, sorting: DATE_CREATED, sortingOrder: DESCENDING, page: 0, size: 200) { \
     totalElements content { ...AlbumF } } \
     books(authorId: $id, sorting: RELEASE_YEAR, sortingOrder: DESCENDING, page: 0, size: 200) { \
     totalElements content { ...BookF } } }",
    track,
    album,
    book,
    image,
    metadata,
    file
);

pub const DISCOVER_PODCASTS: &str = document!(
    "query DiscoverPodcasts($library: ID!, $limit: Int) { libraryById(id: $library) { id \
     recentlyPlayedPodcasts(limit: $limit) { ...PodcastF } mostPlayedPodcasts(limit: $limit) { ...PodcastF } \
     highestRatedPodcasts(limit: $limit) { ...PodcastF } } }",
    podcast,
    image
);

/// Who is in a film, a series or an episode.
pub const CAST: &str = document!(
    "query Cast($show: ID, $movie: ID, $episode: ID, $size: Int) { \
     cast(showId: $show, movieId: $movie, episodeId: $episode, page: 0, size: $size) { \
     content { id characterName person { ...ArtistF } } } }",
    artist,
    image,
    metadata
);

/// The films and series a person is in.
pub const PERSON_CREDITS: &str = document!(
    "query PersonCredits($id: ID) { personById(id: $id) { id credits { id characterName \
     movie { ...MovieF } show { ...ShowF } episode { id show { ...ShowF } } } } }",
    movie,
    show,
    image,
    metadata,
    status,
    file_brief
);

pub const RELATED_SHOWS: &str = document!(
    "query RelatedShows($id: ID, $limit: Int) { showById(id: $id) { id related(limit: $limit) { ...ShowF } } }",
    show,
    image,
    metadata
);

/// [`SEARCH`] within one library.
pub const SEARCH_IN: &str = document!(
    "query SearchIn($term: String!, $size: Int, $library: ID) { \
     search(term: $term, size: $size, libraryId: $library) { __typename \
     ... on Movie { ...MovieF } ... on Show { ...ShowF } ... on Episode { ...EpisodeF } \
     ... on Person { ...ArtistF } ... on Album { ...AlbumF } ... on Track { ...TrackF } } }",
    movie,
    show,
    episode,
    artist,
    album,
    track,
    image,
    metadata,
    status,
    file_brief
);

pub const PLAYLISTS: &str = document!(
    "query Playlists { playlists { id name type libraryType itemCount coverImages { ...Img } } }",
    image
);

pub const PLAYLIST: &str = document!(
    "query Playlist($id: ID!) { playlistById(id: $id) { id name type libraryType itemCount \
     libraryId filterKind sorting sortingOrder \
     filter { match limit conditions { field operator value } \
     groups { match conditions { field operator value } \
     groups { match conditions { field operator value } \
     groups { match conditions { field operator value } } } } } \
     coverImages { ...Img } \
     items { id type movie { ...MovieF } episode { ...EpisodeF } track { ...TrackF } } } }",
    movie,
    episode,
    track,
    image,
    metadata,
    status,
    file_brief
);

pub const CREATE_PLAY_QUEUE: &str = document!(
    "mutation CreatePlayQueue($input: CreatePlayQueueInput!) { createPlayQueue(input: $input) { ...Queue } }",
    queue,
    chapter,
    podcast_episode,
    movie,
    episode,
    track,
    image,
    metadata,
    status,
    file_brief
);

pub const PLAY_QUEUE_PROGRESS: &str =
    "query PlayQueueProgress($id: ID!) { getPlayQueue(id: $id) { progressInMilliseconds } }";

pub const GET_PLAY_QUEUE: &str = document!(
    "query GetPlayQueue($id: ID!) { getPlayQueue(id: $id) { ...Queue } }",
    queue,
    chapter,
    podcast_episode,
    movie,
    episode,
    track,
    image,
    metadata,
    status,
    file_brief
);

pub const MOVE_PLAY_QUEUE_ITEM: &str = document!(
    "mutation MovePlayQueueItem($queue: ID!, $entry: ID!, $after: ID) { \
     movePlayQueueItem(playQueueId: $queue, playQueueItemId: $entry, \
     afterPlayQueueItemId: $after) { ...Queue } }",
    queue,
    chapter,
    podcast_episode,
    movie,
    episode,
    track,
    image,
    metadata,
    status,
    file_brief
);

pub const ADD_PLAY_QUEUE_ITEM: &str = document!(
    "mutation AddPlayQueueItem($queue: ID!, $type: MediaType!, $id: ID!, $after: ID) { \
     addPlayQueueItem(playQueueId: $queue, mediaType: $type, mediaId: $id, \
     afterPlayQueueItemId: $after) { ...Queue } }",
    queue,
    chapter,
    podcast_episode,
    movie,
    episode,
    track,
    image,
    metadata,
    status,
    file_brief
);

pub const CREATE_PLAYLIST: &str = "mutation CreatePlaylist($input: PlaylistInput!) { \
     createPlaylist(input: $input) { id } }";

pub const DELETE_PLAYLIST: &str = "mutation DeletePlaylist($id: ID!) { deletePlaylist(id: $id) }";

pub const REMOVE_PLAYLIST_ITEM: &str = "mutation RemovePlaylistItem($playlist: ID!, $entry: ID!) { \
     removePlaylistItem(playlistId: $playlist, playlistItemId: $entry) { id } }";

pub const ADD_PLAYLIST_ITEM: &str = "mutation AddPlaylistItem($playlist: ID!, $id: ID!) { \
     addPlaylistItem(playlistId: $playlist, mediaId: $id) { id } }";

/// Reports the position; also what keeps the session of the player alive.
pub const UPDATE_PLAY_QUEUE: &str = "mutation UpdatePlayQueue($id: ID!, $item: ID!, $progress: Int!, \
     $settings: StreamSettingsInput, $state: PlayState, $device: ID, $anchorPosition: Int, \
     $anchorTime: Float, $repeat: RepeatMode, $volume: Int) { \
     updatePlayQueue(id: $id, playQueueItemId: $item, progressInMilliseconds: $progress, \
     streamSettings: $settings, playState: $state, deviceId: $device, \
     anchorPositionMs: $anchorPosition, anchorServerTimeMs: $anchorTime, repeatMode: $repeat, \
     volume: $volume) { id } }";

pub const MARK_PLAYED: &str = "mutation MarkPlayed($type: MediaType!, $id: ID!) { \
     markPlayed(mediaType: $type, mediaId: $id) { id } }";

pub const SET_RATING: &str = "mutation SetRating($type: RatingMediaType!, $id: ID!, $rating: Int) { \
     setRating(mediaType: $type, mediaId: $id, rating: $rating) }";

/// Every document, for the tests.
/// [`UPDATE_PLAY_QUEUE`] for a server from before 6.3, which does not know
/// of the volume.
pub const UPDATE_PLAY_QUEUE_PLAIN: &str = "mutation UpdatePlayQueue($id: ID!, $item: ID!, \
     $progress: Int!, $settings: StreamSettingsInput, $state: PlayState, $device: ID, \
     $anchorPosition: Int, $anchorTime: Float, $repeat: RepeatMode) { \
     updatePlayQueue(id: $id, playQueueItemId: $item, progressInMilliseconds: $progress, \
     streamSettings: $settings, playState: $state, deviceId: $device, \
     anchorPositionMs: $anchorPosition, anchorServerTimeMs: $anchorTime, repeatMode: $repeat) \
     { id } }";

// Devices, what plays where, and playing along
//
// A server from before 6.3 does not know of the volume and refuses a
// document that names it, so those that do come without it as well.

/// Only a server that knows of the volume takes this.
/// The player closed: the session ends at once, and with it what the
/// server converts for it.
pub const END_PLAYBACK: &str =
    "mutation EndPlayback($queue: ID!) { endPlayback(playQueueId: $queue) }";

/// How far the user is in each book that was read or listened to lately,
/// as a whole. A server from before it told that refuses the question.
pub const BOOK_RESUME: &str =
    "query BookResume($id: ID) { bookById(id: $id) { resumeChapter { id } } }";

pub const BOOK_PROGRESS: &str = "query BookProgress($library: ID) { recentlyWatched(libraryId: $library) { \
     chapter { book { id progress { progress finished } } } \
     book { id progress { progress finished } } } }";

pub const KNOWS_VOLUME: &str =
    "query KnowsVolume { serverActivitySnapshot { nowPlaying { volume } } }";

macro_rules! session {
    () => {
        "fragment Session on PlaybackSession { playQueueId playQueueItemId userId userName \
         mediaType mediaId title durationInMilliseconds mediaFileId artworkImageId \
         progressInMilliseconds playState updatedAt controllable followerCount deviceId \
         deviceName anchorPositionMs anchorServerTimeMs repeatMode volume activityKind }"
    };
}
macro_rules! session_plain {
    () => {
        "fragment Session on PlaybackSession { playQueueId playQueueItemId userId userName \
         mediaType mediaId title durationInMilliseconds mediaFileId artworkImageId \
         progressInMilliseconds playState updatedAt controllable followerCount deviceId \
         deviceName anchorPositionMs anchorServerTimeMs repeatMode activityKind }"
    };
}
macro_rules! device {
    () => {
        "fragment Device on Device { deviceId name platform online lastSeenAt }"
    };
}
macro_rules! sharing {
    () => {
        "fragment Sharing on PlaybackSharingSettings { nowPlayingScope controlScope \
         nowPlayingAllowedUserIds controlAllowedUserIds }"
    };
}

pub const REGISTER_DEVICE: &str = document!(
    "mutation RegisterDevice($device: ID!, $name: String!, $platform: DevicePlatform!) { \
     registerDevice(deviceId: $device, name: $name, platform: $platform) { ...Device } }",
    device
);

pub const PING_DEVICE: &str =
    "mutation PingDevice($device: ID!) { pingDevice(deviceId: $device) }";

pub const RENAME_DEVICE: &str = document!(
    "mutation RenameDevice($device: ID!, $name: String!) { \
     renameDevice(deviceId: $device, name: $name) { ...Device } }",
    device
);

pub const REMOVE_DEVICE: &str =
    "mutation RemoveDevice($device: ID!) { removeDevice(deviceId: $device) }";

pub const MY_DEVICES: &str = document!("query MyDevices { myDevices { ...Device } }", device);

pub const SEND_DEVICE_COMMAND: &str = "mutation SendDeviceCommand($device: ID!, \
     $command: DeviceCommandType!, $type: MediaType, $id: ID, $start: ID, $queue: ID, \
     $position: Float, $target: ID) { \
     sendDeviceCommand(deviceId: $device, command: $command, mediaType: $type, mediaId: $id, \
     startId: $start, playQueueId: $queue, positionInMilliseconds: $position, \
     targetDeviceId: $target) }";

pub const DEVICE_COMMANDS: &str = "subscription DeviceCommands($device: ID!) { \
     deviceCommands(deviceId: $device) { command mediaType mediaId startId playQueueId \
     positionInMilliseconds targetDeviceId timestamp } }";

pub const NOW_PLAYING: &str = document!(
    "query NowPlaying { serverActivitySnapshot { nowPlaying { ...Session } } }",
    session
);

pub const NOW_PLAYING_CHANGES: &str = document!(
    "subscription NowPlayingChanges { nowPlaying { ...Session } }",
    session
);

pub const NOW_PLAYING_PLAIN: &str = document!(
    "query NowPlaying { serverActivitySnapshot { nowPlaying { ...Session } } }",
    session_plain
);

pub const NOW_PLAYING_CHANGES_PLAIN: &str = document!(
    "subscription NowPlayingChanges { nowPlaying { ...Session } }",
    session_plain
);

pub const SEND_PLAYBACK_COMMAND_PLAIN: &str = "mutation SendPlaybackCommand($queue: ID!, \
     $command: PlaybackCommandType!, $position: Int, $item: ID, $repeat: RepeatMode) { \
     sendPlaybackCommand(playQueueId: $queue, command: $command, \
     positionInMilliseconds: $position, playQueueItemId: $item, repeatMode: $repeat) }";

pub const PLAYBACK_COMMANDS_PLAIN: &str = "subscription PlaybackCommands($queue: ID!) { \
     playbackCommands(playQueueId: $queue) { command positionInMilliseconds playQueueItemId \
     targetDeviceId repeatMode timestamp } }";

pub const SEND_PLAYBACK_COMMAND: &str = "mutation SendPlaybackCommand($queue: ID!, \
     $command: PlaybackCommandType!, $position: Int, $item: ID, $repeat: RepeatMode, \
     $volume: Int) { \
     sendPlaybackCommand(playQueueId: $queue, command: $command, \
     positionInMilliseconds: $position, playQueueItemId: $item, repeatMode: $repeat, \
     volume: $volume) }";

pub const PLAYBACK_COMMANDS: &str = "subscription PlaybackCommands($queue: ID!) { \
     playbackCommands(playQueueId: $queue) { command positionInMilliseconds playQueueItemId \
     targetDeviceId repeatMode volume timestamp } }";

pub const REMOVE_PLAY_QUEUE_ITEM: &str = document!(
    "mutation RemovePlayQueueItem($queue: ID!, $item: ID!) { \
     removePlayQueueItem(playQueueId: $queue, playQueueItemId: $item) { ...Queue } }",
    queue,
    chapter,
    podcast_episode,
    movie,
    episode,
    track,
    image,
    metadata,
    status,
    file_brief
);

pub const FOLLOW_PLAY_QUEUE: &str = "mutation FollowPlayQueue($queue: ID!, $device: String!, \
     $active: Boolean!) { \
     followPlayQueue(playQueueId: $queue, deviceId: $device, active: $active) }";

pub const SESSION_FOLLOWERS: &str = "query SessionFollowers($queue: ID!) { \
     sessionFollowers(playQueueId: $queue) { userId userName deviceId deviceName since } }";

pub const REMOVE_FOLLOWER: &str = "mutation RemoveFollower($queue: ID!, $user: ID!, \
     $device: String) { removeFollower(playQueueId: $queue, userId: $user, deviceId: $device) }";

pub const SHARING: &str = document!(
    "query Sharing { playbackSharingSettings { ...Sharing } shareableUsers { id name } }",
    sharing
);

pub const UPDATE_SHARING: &str = document!(
    "mutation UpdateSharing($input: PlaybackSharingSettingsInput!) { \
     updatePlaybackSharingSettings(input: $input) { ...Sharing } }",
    sharing
);

pub const SET_SESSION_SHARING: &str = "mutation SetSessionSharing($queue: ID!, \
     $scope: RemoteControlScope, $users: [ID!]) { \
     setSessionSharing(playQueueId: $queue, controlScope: $scope, allowedUserIds: $users) }";

macro_rules! photo {
    () => {
        "fragment PhotoF on Photo { id kind takenAt width height durationMs blurHash favorite \
         nodeUrl mediaFileId hasPreview fileName trashedAt }"
    };
}
macro_rules! photo_album {
    () => {
        "fragment PhotoAlbumF on PhotoAlbum { id name isOwner role canContribute canManage photoCount \
         owner { id name } cover { ...PhotoF } }"
    };
}

/// Whether the server has photos, and what goes with them.
pub const PHOTO_CONFIG: &str = document!(
    "query PhotoConfig { photoConfig { available uploadNodeUrl placesEnabled trashRetentionDays } }"
);

/// How many photos each month holds, newest first.
pub const PHOTO_BUCKETS: &str = document!(
    "query PhotoBuckets($filter: PhotoFilterInput) { \
     photoTimelineBuckets(filter: $filter) { month count } }"
);

/// The photos of one month.
pub const PHOTO_TIMELINE: &str = document!(
    "query PhotoTimeline($filter: PhotoFilterInput, $month: String!) { \
     photoTimeline(filter: $filter, month: $month) { ...PhotoF } }",
    photo
);

/// The newest photos, for a row.
pub const RECENT_PHOTOS: &str = document!(
    "query RecentPhotos($filter: PhotoFilterInput, $limit: Int) { \
     recentPhotos(filter: $filter, limit: $limit) { ...PhotoF } }",
    photo
);

/// All there is to tell about one photo.
pub const PHOTO_DETAIL: &str = document!(
    "query PhotoDetail($id: ID!) { photo(id: $id) { ...PhotoF \
     takenAtOffsetMinutes folder sizeBytes mimeType make model lens fNumber exposureTime iso \
     focalLength latitude longitude altitude canDelete \
     place { id name state country } uploadedBy { id name } albums { id name } } }",
    photo
);

pub const PHOTO_FOLDERS: &str = document!(
    "query PhotoFolders($scope: PhotoScope) { \
     photoFolders(scope: $scope) { directoryId path count cover { ...PhotoF } } }",
    photo
);

pub const PHOTO_ALBUMS: &str = document!(
    "query PhotoAlbums { photoAlbums { ...PhotoAlbumF } }",
    photo_album,
    photo
);

pub const PHOTO_PLACES: &str = document!(
    "query PhotoPlaces($filter: PhotoFilterInput) { photoPlaces(filter: $filter) { count \
     place { id name state country } cover { ...PhotoF } } }",
    photo
);

pub const SET_PHOTO_FAVORITE: &str = document!(
    "mutation SetPhotoFavorite($ids: [ID!]!, $favorite: Boolean!) { \
     setPhotoFavorite(ids: $ids, favorite: $favorite) }"
);

pub const TRASH_PHOTOS: &str =
    document!("mutation TrashPhotos($ids: [ID!]!) { trashPhotos(ids: $ids) }");

pub const RESTORE_PHOTOS: &str =
    document!("mutation RestorePhotos($ids: [ID!]!) { restorePhotos(ids: $ids) }");

pub const PURGE_PHOTOS: &str =
    document!("mutation PurgePhotos($ids: [ID!]) { purgePhotos(ids: $ids) }");

pub const CREATE_PHOTO_ALBUM: &str = document!(
    "mutation CreatePhotoAlbum($name: String!) { createPhotoAlbum(name: $name) { ...PhotoAlbumF } }",
    photo_album,
    photo
);

pub const RENAME_PHOTO_ALBUM: &str = document!(
    "mutation RenamePhotoAlbum($id: ID!, $name: String!) { \
     renamePhotoAlbum(id: $id, name: $name) { id } }"
);

pub const DELETE_PHOTO_ALBUM: &str =
    document!("mutation DeletePhotoAlbum($id: ID!) { deletePhotoAlbum(id: $id) }");

pub const SET_PHOTO_ALBUM_COVER: &str = document!(
    "mutation SetPhotoAlbumCover($id: ID!, $photo: ID) { \
     setPhotoAlbumCover(id: $id, photoId: $photo) { id } }"
);

pub const ADD_PHOTOS_TO_ALBUM: &str = document!(
    "mutation AddPhotosToAlbum($album: ID!, $photos: [ID!]!) { \
     addPhotosToAlbum(albumId: $album, photoIds: $photos) }"
);

pub const REMOVE_PHOTOS_FROM_ALBUM: &str = document!(
    "mutation RemovePhotosFromAlbum($album: ID!, $photos: [ID!]!) { \
     removePhotosFromAlbum(albumId: $album, photoIds: $photos) }"
);


macro_rules! account_settings {
    () => {
        "fragment AccountF on UserSettings { preferredAudioLanguages preferredSubtitleLanguages \
         directPlay transcode maxVideoHeight autoSkipIntro hideSubtitlesMatchingAudio }"
    };
}

/// All the user chose for the account, to change it.
pub const ACCOUNT_SETTINGS: &str = document!(
    "query AccountSettings { userSettings { ...AccountF } }",
    account_settings
);

pub const UPDATE_ACCOUNT_SETTINGS: &str = document!(
    "mutation UpdateAccountSettings($input: UserSettingsInput!) { \
     updateUserSettings(input: $input) { ...AccountF } }",
    account_settings
);


pub const PLAYBACK_HISTORY: &str = document!(
    "query PlaybackHistory($type: MediaType!, $id: ID!) { \
     playbackHistory(mediaType: $type, mediaId: $id) { id watched updatedAt chapter { number } } }"
);

pub const TRACK_PLAYBACK_HISTORY: &str = document!(
    "query TrackPlaybackHistory($scope: TrackHistoryScope!, $id: ID!) { \
     trackPlaybackHistory(scope: $scope, id: $id) { id watched updatedAt track { ...TrackF } } }",
    track,
    image,
    metadata,
    file_brief
);

pub const DELETE_WATCH_STATUS: &str =
    document!("mutation DeleteWatchStatus($id: ID!) { deleteWatchStatus(id: $id) }");

pub const ATTRIBUTIONS: &str = document!("query Attributions { attributions { name url notice license } }");

pub const SEARCH_PODCAST_DIRECTORY: &str = document!(
    "query SearchPodcastDirectory($term: String!) { \
     searchPodcastDirectory(term: $term) { name author feedUrl artworkUrl } }"
);

pub const SUBSCRIBE_PODCAST: &str =
    document!("mutation SubscribePodcast($feed: String!) { subscribePodcast(feedUrl: $feed) { id } }");

pub const DOWNLOAD_PODCAST_EPISODE: &str = document!(
    "mutation DownloadPodcastEpisode($id: ID!) { downloadPodcastEpisode(episodeId: $id) }"
);

pub const SET_PODCAST_ORDER: &str = document!(
    "mutation SetPodcastOrder($id: ID!, $order: SortingOrder!) { \
     setPodcastEpisodeOrder(podcastId: $id, order: $order) }"
);

pub const UNSUBSCRIBE_PODCAST: &str =
    document!("mutation UnsubscribePodcast($id: ID!) { unsubscribePodcast(id: $id) }");

pub const PLAYLIST_BRIEF: &str =
    document!("query PlaylistBrief($id: ID!) { playlistById(id: $id) { id name type libraryId } }");

pub const UPDATE_PLAYLIST: &str = document!(
    "mutation UpdatePlaylist($id: ID!, $input: PlaylistInput!) { updatePlaylist(id: $id, input: $input) { id } }"
);

pub const MOVE_PLAYLIST_ITEM: &str = document!(
    "mutation MovePlaylistItem($playlist: ID!, $entry: ID!, $after: ID) { \
     movePlaylistItem(playlistId: $playlist, playlistItemId: $entry, afterPlaylistItemId: $after) { id } }"
);

pub const IMAGE_CANDIDATES: &str = document!(
    "query ImageCandidates($target: ImageTargetInput!, $type: ImageType!) { \
     imageCandidates(target: $target, type: $type) { \
     current { id selected sourceUri source language directory { servingNode { url } } } \
     remote { previewUrl sourceUri width height language } } }"
);

pub const SELECT_IMAGE: &str = document!("mutation SelectImage($id: ID!) { selectImage(imageId: $id) { id } }");

pub const SELECT_REMOTE_IMAGE: &str = document!(
    "mutation SelectRemoteImage($target: ImageTargetInput!, $type: ImageType!, $source: String!) { \
     selectRemoteImage(target: $target, type: $type, sourceUri: $source) { id } }"
);

pub const CLEAR_SELECTED_IMAGE: &str = document!(
    "mutation ClearSelectedImage($target: ImageTargetInput!, $type: ImageType!) { \
     clearSelectedImage(target: $target, type: $type) }"
);

/// Has the server fetch anew what it tells of one item, by its kind.
pub const REFRESH_MOVIE: &str = "mutation RefreshMovie($id: ID!) { refreshMovie(movieId: $id) }";
pub const REFRESH_SHOW: &str = "mutation RefreshShow($id: ID!) { refreshShow(showId: $id) }";
pub const REFRESH_EPISODE: &str = "mutation RefreshEpisode($id: ID!) { refreshEpisode(episodeId: $id) }";
pub const REFRESH_PERSON: &str = "mutation RefreshPerson($id: ID!) { refreshPerson(personId: $id) }";
pub const REFRESH_ALBUM: &str = "mutation RefreshAlbum($id: ID!) { refreshAlbum(albumId: $id) }";
pub const REFRESH_TRACK: &str = "mutation RefreshTrack($id: ID!) { refreshTrack(trackId: $id) }";

pub const REFRESH_PODCASTS: &str = "mutation RefreshPodcasts { refreshPodcasts }";

pub const SELECT_VIDEO_FRAME: &str = "mutation SelectVideoFrame($target: ImageTargetInput!, $type: ImageType!, \
     $file: ID!, $position: Int!) { \
     selectVideoFrame(target: $target, type: $type, mediaFileId: $file, positionMs: $position) { id } }";

pub const DELETE_IMAGE: &str = "mutation DeleteImage($id: ID!) { deleteImage(imageId: $id) }";

macro_rules! photo_root {
    () => {
        "fragment PhotoRootF on PhotoRoot { id name visibleToAll albumName photoCount \
         owner { id name } directory { name library { name } } }"
    };
}

pub const PHOTO_ROOTS: &str = document!("query PhotoRoots { photoRoots { ...PhotoRootF } }", photo_root);

pub const SET_PHOTO_ROOT_OWNER: &str = document!(
    "mutation SetPhotoRootOwner($root: ID!, $user: ID, $all: Boolean) { \
     setPhotoRootOwner(rootId: $root, userId: $user, visibleToAll: $all) { ...PhotoRootF } }",
    photo_root
);

pub const DEAD_LETTER_COUNT: &str = "query DeadLetterCount { deadLetterCount }";

macro_rules! saved_view {
    () => {
        "fragment ViewF on SavedView { id name kind libraryId sorting sortingOrder \
         filter { match limit conditions { field operator value } \
         groups { match conditions { field operator value } \
         groups { match conditions { field operator value } \
         groups { match conditions { field operator value } } } } } }"
    };
}

pub const SAVED_VIEWS: &str = document!(
    "query SavedViews($library: ID) { savedViews(libraryId: $library) { ...ViewF } }",
    saved_view
);

pub const CREATE_SAVED_VIEW: &str = document!(
    "mutation CreateSavedView($input: SavedViewInput!) { createSavedView(input: $input) { ...ViewF } }",
    saved_view
);

pub const UPDATE_SAVED_VIEW: &str = document!(
    "mutation UpdateSavedView($id: ID!, $input: SavedViewInput!) { \
     updateSavedView(id: $id, input: $input) { ...ViewF } }",
    saved_view
);

pub const DELETE_SAVED_VIEW: &str = "mutation DeleteSavedView($id: ID!) { deleteSavedView(id: $id) }";

/// What fits the rules of a view, of the kinds a playlist cannot hold.
pub const FILTERED_ARTISTS: &str = document!(
    "query FilteredArtists($library: ID, $page: Int, $size: Int, $sorting: SortingEnum, $order: SortingOrder, $filter: MediaFilterInput) { \
     persons(libraryId: $library, page: $page, size: $size, sorting: $sorting, sortingOrder: $order, filter: $filter) { \
     totalElements content { ...ArtistF } } }",
    artist,
    image,
    metadata
);

pub const FILTERED_ALBUMS: &str = document!(
    "query FilteredAlbums($library: ID, $page: Int, $size: Int, $sorting: SortingEnum, $order: SortingOrder, $filter: MediaFilterInput) { \
     albums(libraryId: $library, page: $page, size: $size, sorting: $sorting, sortingOrder: $order, filter: $filter) { \
     totalElements content { ...AlbumF } } }",
    album,
    image
);

pub const FILTERED_SHOWS: &str = document!(
    "query FilteredShows($library: ID, $page: Int, $size: Int, $sorting: SortingEnum, $order: SortingOrder, $filter: MediaFilterInput) { \
     shows(libraryId: $library, page: $page, size: $size, sorting: $sorting, sortingOrder: $order, filter: $filter) { \
     totalElements content { ...ShowF } } }",
    show,
    image,
    metadata
);

/// The order the user last chose for each library, on any device.
pub const LIBRARY_SORTINGS: &str = "query LibrarySortings { libraries { id sorting sortingOrder } }";

pub const SET_LIBRARY_SORTING: &str = "mutation SetLibrarySorting($library: ID!, $sorting: SortingEnum!, \
     $order: SortingOrder!) { setLibrarySorting(libraryId: $library, sorting: $sorting, sortingOrder: $order) }";

pub const PHOTO_ALBUM_MEMBERS: &str = "query PhotoAlbumMembers($id: ID!) { \
     photoAlbum(id: $id) { members { role user { id name } } } shareableUsers { id name } }";

pub const SET_PHOTO_ALBUM_MEMBER: &str = "mutation SetPhotoAlbumMember($album: ID!, $user: ID!, \
     $role: PhotoAlbumRole) { setPhotoAlbumMember(albumId: $album, userId: $user, role: $role) }";

pub const LEAVE_PHOTO_ALBUM: &str = "mutation LeavePhotoAlbum($album: ID!) { leavePhotoAlbum(albumId: $album) }";

pub const ADD_PLAY_QUEUE_ALBUM: &str = document!(
    "mutation AddPlayQueueAlbum($queue: ID!, $album: ID!) { \
     addPlayQueueAlbum(playQueueId: $queue, albumId: $album) { ...Queue } }",
    queue,
    chapter,
    podcast_episode,
    movie,
    episode,
    track,
    image,
    metadata,
    status,
    file_brief
);

pub const ALL: &[&str] = &[
    REFRESH_MOVIE,
    REFRESH_SHOW,
    REFRESH_EPISODE,
    REFRESH_PERSON,
    REFRESH_ALBUM,
    REFRESH_TRACK,
    REFRESH_PODCASTS,
    SELECT_VIDEO_FRAME,
    DELETE_IMAGE,
    PHOTO_ROOTS,
    SET_PHOTO_ROOT_OWNER,
    DEAD_LETTER_COUNT,
    SAVED_VIEWS,
    CREATE_SAVED_VIEW,
    UPDATE_SAVED_VIEW,
    DELETE_SAVED_VIEW,
    FILTERED_ARTISTS,
    FILTERED_ALBUMS,
    FILTERED_SHOWS,
    LIBRARY_SORTINGS,
    SET_LIBRARY_SORTING,
    PHOTO_ALBUM_MEMBERS,
    SET_PHOTO_ALBUM_MEMBER,
    LEAVE_PHOTO_ALBUM,
    ADD_PLAY_QUEUE_ALBUM,
    IMAGE_CANDIDATES,
    SELECT_IMAGE,
    SELECT_REMOTE_IMAGE,
    CLEAR_SELECTED_IMAGE,
    PLAYLIST_BRIEF,
    UPDATE_PLAYLIST,
    MOVE_PLAYLIST_ITEM,
    SEARCH_PODCAST_DIRECTORY,
    SUBSCRIBE_PODCAST,
    DOWNLOAD_PODCAST_EPISODE,
    SET_PODCAST_ORDER,
    UNSUBSCRIBE_PODCAST,
    ATTRIBUTIONS,
    TRACK_PLAYBACK_HISTORY,
    ACCOUNT_SETTINGS,
    UPDATE_ACCOUNT_SETTINGS,
    PHOTO_CONFIG,
    PHOTO_BUCKETS,
    PHOTO_TIMELINE,
    RECENT_PHOTOS,
    PHOTO_DETAIL,
    PHOTO_FOLDERS,
    PHOTO_ALBUMS,
    PHOTO_PLACES,
    SET_PHOTO_FAVORITE,
    TRASH_PHOTOS,
    RESTORE_PHOTOS,
    PURGE_PHOTOS,
    CREATE_PHOTO_ALBUM,
    RENAME_PHOTO_ALBUM,
    DELETE_PHOTO_ALBUM,
    SET_PHOTO_ALBUM_COVER,
    ADD_PHOTOS_TO_ALBUM,
    REMOVE_PHOTOS_FROM_ALBUM,
    ME,
    LIBRARIES,
    AM_ADMIN,
    ADMIN_LIBRARIES,
    ADMIN_USERS,
    SET_LIBRARY_VISIBLE_TO_ALL,
    SET_USER_LIBRARY_ACCESS,
    SCAN_LIBRARIES,
    REFRESH_METADATA,
    REBUILD_SEARCH_INDEX,
    SERVER_INFO,
    SERVER_ACTIVITY,
    SERVER_ACTIVITY_PLAIN,
    SERVER_ACTIVITY_CHANGES,
    SERVER_ACTIVITY_CHANGES_PLAIN,
    KNOWS_DIAGNOSTICS,
    DEAD_LETTERS,
    REPLAY_DEAD_LETTERS,
    DISCARD_DEAD_LETTERS,
    REPUBLISH_EVENT,
    CONSISTENCY_REPORT,
    MAINTENANCE,
    TRANSCODE_STATE,
    MEDIA_FILES_OF_MOVIE,
    MEDIA_FILES_OF_EPISODE,
    USER_SETTINGS,
    CREATE_STREAM_TOKEN,
    MOVIES,
    SHOWS,
    ARTISTS,
    ALBUMS,
    TRACKS,
    EPISODES,
    MOVIE,
    SHOW,
    SHOW_EPISODES,
    SEASON,
    EPISODE,
    ARTIST,
    ALBUM,
    TRACK,
    BOOKS,
    BOOK,
    BOOK_TO_READ,
    SERIES_LIST,
    SERIES,
    UPDATE_READING_PROGRESS,
    SET_SERIES_DIRECTION,
    CHAPTER,
    PODCASTS,
    PODCAST,
    PODCAST_EPISODES,
    PODCAST_EPISODE,
    RECENTLY_WATCHED,
    SEARCH,
    SEARCH_IN,
    CAST,
    PERSON_CREDITS,
    RELATED_SHOWS,
    DISCOVER_MOVIES,
    DISCOVER_SHOWS,
    DISCOVER_ALBUMS,
    DISCOVER_PODCASTS,
    PLAYLISTS,
    PLAYLIST,
    FILTERED_TRACKS,
    FILTERED_MOVIES,
    FILTERED_EPISODES,
    CREATE_PLAY_QUEUE,
    GET_PLAY_QUEUE,
    PLAY_QUEUE_PROGRESS,
    ADD_PLAY_QUEUE_ITEM,
    MOVE_PLAY_QUEUE_ITEM,
    ADD_PLAYLIST_ITEM,
    CREATE_PLAYLIST,
    DELETE_PLAYLIST,
    REMOVE_PLAYLIST_ITEM,
    UPDATE_PLAY_QUEUE,
    UPDATE_PLAY_QUEUE_PLAIN,
    KNOWS_VOLUME,
    BOOK_RESUME,
    BOOK_PROGRESS,
    END_PLAYBACK,
    NOW_PLAYING_PLAIN,
    NOW_PLAYING_CHANGES_PLAIN,
    SEND_PLAYBACK_COMMAND_PLAIN,
    PLAYBACK_COMMANDS_PLAIN,
    MARK_PLAYED,
    PLAYBACK_HISTORY,
    DELETE_WATCH_STATUS,
    SET_RATING,
    REGISTER_DEVICE,
    PING_DEVICE,
    RENAME_DEVICE,
    REMOVE_DEVICE,
    MY_DEVICES,
    SEND_DEVICE_COMMAND,
    DEVICE_COMMANDS,
    NOW_PLAYING,
    NOW_PLAYING_CHANGES,
    SEND_PLAYBACK_COMMAND,
    PLAYBACK_COMMANDS,
    REMOVE_PLAY_QUEUE_ITEM,
    FOLLOW_PLAY_QUEUE,
    SESSION_FOLLOWERS,
    REMOVE_FOLLOWER,
    SHARING,
    UPDATE_SHARING,
    SET_SESSION_SHARING,
];
