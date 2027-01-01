import SwiftUI

/// An item with what belongs to it: the seasons and episodes of a series,
/// the tracks of an album, who is in a film.
struct DetailsScreen: View {
    @EnvironmentObject private var model: AppModel
    let opened: Item

    /// What the server tells of the item alone, which is more than a list knows.
    @State private var fetched: Item?

    private var item: Item {
        if opened.kind == .playlist {
            return opened
        }
        if let fetched, fetched.id == opened.id {
            return fetched
        }
        return Answers.get("item:\(opened.id)") ?? opened
    }

    var body: some View {
        let item = item
        Group {
            switch item.kind {
            case .photo:
                // A Plex server calls an album of photos a photo too.
                if item.photoAlbum {
                    PhotoAlbumScreen(album: item)
                } else {
                    PlexPhotoScreen(photo: item)
                }
            case .album, .artist, .playlist:
                MusicDetails(item: item)
            default:
                VideoDetails(item: item)
            }
        }
        .navigationTitle(item.title)
        .navigationBarTitleDisplayMode(.inline)
        .task(id: "\(opened.id)|\(model.homeVersion)") {
            if opened.kind == .playlist {
                return
            }
            do {
                let fresh = try await bridge.item(id: opened.id)
                Answers.put("item:\(opened.id)", fresh)
                fetched = fresh
            } catch is CancellationError {
            } catch {
                model.say(said(error))
            }
        }
    }
}

/// The stars the user gives an item; pressing the ones given takes them
/// back. On a dark picture (`light`) the stars are yellow on white.
struct RatingStars: View {
    @EnvironmentObject private var model: AppModel
    let item: Item
    var light = false

    /// What the user just gave: shown at once, and put right by the server
    /// when it refuses.
    @State private var pressed: Int?

    private var given: Int {
        pressed ?? Int((item.userRating ?? 0) / 2)
    }

    var body: some View {
        HStack(spacing: 0) {
            ForEach(1...5, id: \.self) { star in
                Button {
                    let stars = given == star ? 0 : star
                    pressed = stars
                    let id = item.id
                    model.act {
                        try await bridge.rate(id: id, rating: Float(stars * 2))
                        model.changed()
                    }
                } label: {
                    Image(systemName: star > given ? "star" : "star.fill")
                        .font(.title3)
                        .foregroundStyle(colour(star))
                        // No smaller to press than a finger.
                        .frame(minWidth: 44, minHeight: 44)
                        .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .accessibilityLabel(L("rate_stars", star))
            }
        }
        // The first star stands where the text of the page starts.
        .padding(.leading, light ? 0 : -10)
        // A tick in the hand for each star given or taken back.
        .sensoryFeedback(.selection, trigger: pressed)
        .onChange(of: "\(item.id)|\(item.userRating ?? -1)") { _, _ in
            pressed = nil
        }
    }

    private func colour(_ star: Int) -> Color {
        if star > given {
            return light ? Color.white.opacity(0.35) : Color(.tertiaryLabel)
        }
        return light ? Color.yellow : girensYellow
    }
}

extension Item {
    /// Whether the user can rate this kind of item.
    fileprivate var rates: Bool {
        kind == .movie || kind == .show || kind == .episode || kind == .album || kind == .track
    }
}

/// What an item is about: a few lines of it, and all of it when asked.
private struct DetailsSummary: View {
    let item: Item
    @State private var whole = false

    var body: some View {
        if let text = item.summary, !text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
            VStack(alignment: .leading, spacing: 4) {
                Text(text)
                    .font(.subheadline)
                    .lineLimit(whole ? nil : 4)
                    // No wider than reads well.
                    .frame(maxWidth: 760, alignment: .leading)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .contentShape(Rectangle())
                    .onTapGesture { whole.toggle() }
                    .accessibilityAction { whole.toggle() }
                if text.count > 240 {
                    Button(whole ? L("less") : L("more")) { whole.toggle() }
                        .font(.subheadline)
                }
            }
        }
    }
}

/// How wide a button to play with is: on an iPhone as wide as the room it
/// gets, on a Mac as wide as a button is there.
private struct ButtonWidth: ViewModifier {
    func body(content: Content) -> some View {
        #if os(macOS)
        content.frame(minWidth: 120)
        #else
        content.frame(maxWidth: .infinity)
        #endif
    }
}

/// The buttons to play an item with.
private struct PlayButtons: View {
    @EnvironmentObject private var model: AppModel
    let item: Item

    var body: some View {
        let resumes = item.playable && item.viewOffsetMs > 0
        HStack(spacing: 8) {
            Button {
                model.play(item, start: resumes ? .resume : .ask)
            } label: {
                Label(
                    resumes ? L("resume_from", clock(Int64(item.viewOffsetMs))) : L("play"),
                    systemImage: "play.fill"
                )
                .lineLimit(1)
                .modifier(ButtonWidth())
            }
            .buttonStyle(.borderedProminent)
            if !item.playable {
                Button {
                    model.play(item, shuffle: true)
                } label: {
                    Label(L("shuffle"), systemImage: "shuffle")
                        .lineLimit(1)
                        .modifier(ButtonWidth())
                }
                .buttonStyle(.bordered)
            }
        }
        .controlSize(.large)
    }
}

/// What else can be done with the item of a page, as the menu of its bar.
private struct ItemMenu: ViewModifier {
    @EnvironmentObject private var model: AppModel
    @Environment(\.onPicture) private var onPicture
    let item: Item

    @State private var deletes = false
    @State private var renames = false
    @State private var name = ""
    /// The rules of the dynamic playlist that is shown, while they are being changed.
    @State private var rules: SmartEdit?
    @State private var unfollows = false
    @State private var elsewhere = false
    /// Asks how many episodes to keep.
    @State private var howMany = false
    /// Asks how good the copy of a video is to be, and of how many
    /// episodes (`next`) it is asked.
    @State private var howGood = false
    @State private var next: Int?
    /// Whether the user runs the server: then its artwork and podcasts are theirs to change.
    @State private var admin = false
    /// Whether that server can be asked about the file of the item.
    @State private var onServer = false
    /// Whether the user keeps this item on the device.
    @State private var kept: Bool?

    private var resumes: Bool { item.playable && item.viewOffsetMs > 0 }

    private var devices: [RemoteDevice] {
        (model.remote?.devices ?? []).filter { !$0.own && $0.online }
    }

    func body(content: Content) -> some View {
        content
            .toolbar {
                ToolbarItem(placement: .topBarTrailing) {
                    Menu {
                        choices
                    } label: {
                        Label(L("more"), systemImage: "ellipsis.circle")
                    }
                    .tint(onPicture ? Color.white : girensYellow)
                }
            }
            .task(id: item.id) {
                if model.account?.kind == .ister {
                    admin = (try? await bridge.isAdmin()) ?? false
                } else {
                    admin = false
                }
                if admin && bridge.hasServerFiles(item: item.id) {
                    onServer = (try? await bridge.hasDiagnostics()) ?? false
                } else {
                    onServer = false
                }
            }
            .task(id: "\(item.id)|\(model.downloadsVersion)") {
                let id = item.id
                kept = (try? await bridge.kept()).map { all in all.contains { $0.id == id } }
            }
            .background {
                // Each on a view of its own: one view presents one thing.
                Color.clear.alert(L("delete_playlist"), isPresented: $deletes) {
                    Button(L("delete"), role: .destructive) {
                        let id = item.id
                        model.change { try await bridge.deletePlaylist(playlist: id) }
                        model.back()
                    }
                    Button(L("cancel"), role: .cancel) {}
                } message: {
                    Text(L("delete_playlist_confirm", item.title))
                }
                Color.clear.alert(L("rename"), isPresented: $renames) {
                    TextField(L("playlist_name"), text: $name)
                    Button(L("rename")) { rename() }
                    Button(L("cancel"), role: .cancel) {}
                }
                Color.clear.sizedSheet(item: $rules) { edit in
                    SmartPlaylistSheet(
                        id: edit.id, known: edit.known, libraries: SmartPlaylistSheet.libraries(of: model.sections)
                    ) { _ in
                        rules = nil
                        saved(edit.id)
                    }
                    .environmentObject(model)
                }
                Color.clear.alert(L("unfollow_podcast"), isPresented: $unfollows) {
                    Button(L("unfollow_podcast"), role: .destructive) {
                        let id = item.id
                        model.act {
                            try await bridge.unfollowPodcast(podcast: id)
                            model.refreshLibrary()
                            model.changed()
                            model.back()
                        }
                    }
                    Button(L("cancel"), role: .cancel) {}
                } message: {
                    Text(L("unfollow_podcast_about", item.title))
                }
                Color.clear.confirmationDialog(L("keep_how_many"), isPresented: $howMany, titleVisibility: .visible) {
                    ForEach(keepCounts, id: \.self) { count in
                        Button(LP("keep_next_episodes", count)) { askQuality(next: count) }
                    }
                    Button(L("keep_all_episodes")) { askQuality(next: nil) }
                    Button(L("cancel"), role: .cancel) {}
                } message: {
                    Text(L("keep_how_many_about"))
                }
                Color.clear.confirmationDialog(L("keep_quality"), isPresented: $howGood, titleVisibility: .visible) {
                    ForEach(qualities, id: \.self) { quality in
                        Button(quality.title) { model.keep(item, keep: true, next: next, quality: quality) }
                    }
                    Button(L("cancel"), role: .cancel) {}
                } message: {
                    Text(L("keep_quality_about"))
                }
                Color.clear.confirmationDialog(L("play_on"), isPresented: $elsewhere, titleVisibility: .visible) {
                    ForEach(devices, id: \.id) { device in
                        Button(device.name) {
                            let id = item.id
                            model.act { try await bridge.playOn(deviceId: device.id, itemId: id) }
                        }
                    }
                }
            }
    }

    /// After how many: how good. Once the first question is off the screen.
    /// Nothing is asked where there is nothing to choose.
    private func askQuality(next: Int?, after wait: UInt64 = 400_000_000) {
        guard qualities.count > 1 else {
            model.keep(item, keep: true, next: next, quality: .original)
            return
        }
        self.next = next
        Task { @MainActor in
            try? await Task.sleep(nanoseconds: wait)
            howGood = true
        }
    }

    private var qualities: [KeepQuality] { KeepQuality.all }

    private func rename() {
        let name = name.trimmingCharacters(in: .whitespaces)
        if name.isEmpty {
            return
        }
        let item = item
        model.change {
            try await bridge.renamePlaylist(playlist: item.id, name: name)
            model.renamed(item, name: name)
        }
    }

    /// Asks for the rules of the playlist and shows them to be changed.
    private func editRules() {
        let id = item.id
        model.act {
            if let known = try await bridge.smartPlaylist(playlist: id) {
                rules = SmartEdit(id: id, known: known)
            } else {
                model.say(L("smart_rules_elsewhere"))
            }
        }
    }

    /// Has the page show the playlist as it is now: what it holds, and its
    /// name, which the list of playlists knows.
    private func saved(_ id: String) {
        let item = item
        model.act {
            if let fresh = try await bridge.playlists().first(where: { $0.id == id }) {
                model.renamed(item, name: fresh.title)
            }
            model.changed()
        }
    }

    @ViewBuilder
    private var choices: some View {
        if resumes {
            Button {
                model.play(item, start: .beginning)
            } label: {
                Label(L("from_beginning"), systemImage: "backward.end")
            }
        }
        QueueChoices(model: model, item: item)
        if item.kind == .playlist && !item.smart {
            Button {
                name = item.title
                renames = true
            } label: {
                Label(L("rename"), systemImage: "pencil")
            }
        }
        if model.canDownload && item.kind != .playlist && item.kind != .artist {
            let kept = kept == true
            Button {
                // Of a series a few episodes are enough for most.
                if !kept && (item.kind == .show || item.kind == .season) {
                    howMany = true
                } else if !kept && (item.kind == .movie || item.kind == .episode || item.kind == .clip) {
                    askQuality(next: nil, after: 0)
                } else {
                    model.keep(item, keep: !kept)
                }
            } label: {
                Label(
                    kept ? L("stop_keeping") : L("keep_offline"),
                    systemImage: kept ? "trash" : "arrow.down.circle"
                )
            }
        }
        if item.playable && !devices.isEmpty {
            Button {
                elsewhere = true
            } label: {
                Label(L("play_on"), systemImage: "tv")
            }
        }
        if model.keepsHistory(item: item) {
            Button {
                model.showsHistory = item
            } label: {
                Label(L("play_history"), systemImage: "clock.arrow.circlepath")
            }
        }
        if admin && bridge.hasArtwork(item: item.id) {
            Button {
                model.choosesArtwork = item
            } label: {
                Label(L("choose_artwork"), systemImage: "photo")
            }
        }
        if admin && bridge.hasRefresh(item: item.id) {
            Button {
                let id = item.id
                model.act {
                    try await bridge.refreshItem(item: id)
                    model.say(L("admin_started"))
                }
            } label: {
                Label(L("mng_refresh_item"), systemImage: "arrow.triangle.2.circlepath")
            }
        }
        if onServer {
            Button {
                model.open(.settings(part: .fileOnServer(item: item.id)))
            } label: {
                Label(L("diag_file_on_server"), systemImage: "stethoscope")
            }
        }
        if item.isVideo || item.kind == .show || item.kind == .season {
            Button {
                let item = item
                model.act {
                    if item.watched {
                        try await bridge.markUnwatched(id: item.id)
                    } else {
                        try await bridge.markWatched(id: item.id)
                    }
                    model.changed()
                }
            } label: {
                Label(
                    item.watched ? L("mark_unwatched") : L("mark_watched"),
                    systemImage: item.watched ? "circle" : "checkmark.circle"
                )
            }
        }
        if let newest = item.newestFirst, item.id.hasPrefix("podcast-") {
            Button {
                // The server keeps the order; the page asks for the podcast
                // and its episodes again.
                let id = item.id
                model.change { try await bridge.setPodcastOrder(podcast: id, newestFirst: !newest) }
            } label: {
                Label(
                    newest ? L("oldest_episodes_first") : L("newest_episodes_first"),
                    systemImage: "arrow.up.arrow.down"
                )
            }
        }
        if admin && item.id.hasPrefix("podcast-") {
            Button(role: .destructive) {
                unfollows = true
            } label: {
                Label(L("unfollow_podcast"), systemImage: "minus.circle")
            }
        }
        if item.kind == .playlist && item.smart && model.canSmartPlaylists {
            Button {
                editRules()
            } label: {
                Label(L("smart_edit"), systemImage: "slider.horizontal.3")
            }
        }
        if item.kind == .playlist {
            Button(role: .destructive) {
                deletes = true
            } label: {
                Label(L("delete_playlist"), systemImage: "trash")
            }
        }
    }
}

/// The ways to put an item in a queue or a playlist, as lines of a menu.
struct QueueChoices: View {
    let model: AppModel
    let item: Item

    var body: some View {
        if item.kind != .playlist {
            Button {
                let id = item.id
                model.act { try await bridge.enqueue(id: id, next: true) }
            } label: {
                Label(L("play_next"), systemImage: "text.line.first.and.arrowtriangle.forward")
            }
            Button {
                let id = item.id
                model.act { try await bridge.enqueue(id: id, next: false) }
            } label: {
                Label(L("add_to_queue"), systemImage: "text.badge.plus")
            }
            // Something plays elsewhere: its queue can take this too.
            if item.playable && (model.remote?.sessions ?? []).contains(where: { !$0.own }) {
                Button {
                    model.addsToSession = item
                } label: {
                    Label(L("add_to_session"), systemImage: "tv")
                }
            }
            if item.kind == .track || item.kind == .movie || item.kind == .episode {
                Button {
                    model.picksPlaylist = item
                } label: {
                    Label(L("add_to_playlist"), systemImage: "music.note.list")
                }
            }
        }
    }
}

/// The playlists there are, to add an item to one of; or a new one.
struct PlaylistPicker: View {
    @EnvironmentObject private var model: AppModel
    let item: Item

    @State private var playlists: [Item] = []
    @State private var makes = false
    @State private var name = ""

    var body: some View {
        NavigationStack {
            List {
                Button {
                    name = ""
                    makes = true
                } label: {
                    Label(L("new_playlist"), systemImage: "plus")
                }
                ForEach(playlists, id: \.id) { playlist in
                    Button {
                        add(to: playlist)
                    } label: {
                        Text(playlist.title).foregroundStyle(Color.primary)
                    }
                }
            }
            .navigationTitle(L("add_to_playlist"))
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button(L("cancel")) { model.picksPlaylist = nil }
                }
            }
            .alert(L("new_playlist"), isPresented: $makes) {
                TextField(L("playlist_name"), text: $name)
                Button(L("create")) { create() }
                Button(L("cancel"), role: .cancel) {}
            }
        }
        .presentationDetents([.medium, .large])
        .task(id: item.id) {
            // Sound goes with sound and video with video.
            let sound = item.kind == .track
            let all = (try? await bridge.playlists()) ?? []
            playlists = all.filter { $0.playlistKind == nil || ($0.playlistKind == "audio") == sound }
        }
    }

    private func add(to playlist: Item) {
        let id = item.id
        model.picksPlaylist = nil
        model.change {
            try await bridge.addToPlaylist(playlist: playlist.id, item: id)
            model.say(L("added_to_playlist"))
        }
    }

    private func create() {
        let name = name.trimmingCharacters(in: .whitespaces)
        if name.isEmpty {
            return
        }
        let id = item.id
        model.picksPlaylist = nil
        model.change {
            _ = try await bridge.createPlaylist(name: name, item: id)
            model.say(L("added_to_playlist"))
        }
    }
}

/// The menu at the end of a line of a list. In `playlist` the line can be
/// taken out; `onUp` and `onDown` move it a place.
struct LineMenu: View {
    @EnvironmentObject private var model: AppModel
    let item: Item
    var playlist: Item?
    var onUp: (() -> Void)?
    var onDown: (() -> Void)?

    var body: some View {
        Menu {
            QueueChoices(model: model, item: item)
            if model.keepsHistory(item: item) {
                Button {
                    model.showsHistory = item
                } label: {
                    Label(L("play_history"), systemImage: "clock.arrow.circlepath")
                }
            }
            if let onUp {
                Button(action: onUp) {
                    Label(L("move_up"), systemImage: "arrow.up")
                }
            }
            if let onDown {
                Button(action: onDown) {
                    Label(L("move_down"), systemImage: "arrow.down")
                }
            }
            if let playlist, let entry = item.playlistEntry {
                Button(role: .destructive) {
                    model.change { try await bridge.removeFromPlaylist(playlist: playlist.id, entry: entry) }
                } label: {
                    Label(L("remove_from_playlist"), systemImage: "minus.circle")
                }
            }
        } label: {
            Image(systemName: "ellipsis")
                .foregroundStyle(Color.secondary)
                .frame(width: 40, height: 44)
                .contentShape(Rectangle())
        }
        .accessibilityLabel(L("more"))
    }
}

/// The place of the episodes of a season.
private struct LoadingEpisodes: View {
    var body: some View {
        SkeletonLines(count: 4, ratio: 16.0 / 9.0)
    }
}

/// A film, a series, a season, an episode or a clip: its wide picture with
/// the button to play it, then what it is, who is in it and what is like it.
private struct VideoDetails: View {
    @EnvironmentObject private var model: AppModel
    let item: Item

    #if !os(macOS)
    /// Whether the picture at the head has scrolled away under the bar.
    @State private var away = false
    #endif

    var body: some View {
        #if os(macOS)
        page(top: 0)
        #else
        // The picture runs to the top of the screen, under the bar.
        GeometryReader { room in
            let top = room.safeAreaInsets.top
            page(top: top, room: room.size).modifier(BarOverHead(title: item.title, away: away))
        }
        #endif
    }

    private func page(top: CGFloat, room: CGSize = .zero) -> some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 0) {
                #if os(macOS)
                wideHead
                #else
                DetailsHero(item: item, top: top, room: room).background(HeadMark(top: top, away: $away))
                about
                #endif
                if item.kind == .show {
                    Seasons(show: item)
                } else if item.kind == .season {
                    Episodes(of: item)
                }
                CastRow(item: item)
                if item.kind == .show || item.kind == .movie {
                    let id = item.id
                    Answered("related:\(id)") {
                        try await bridge.related(id: id, size: 12)
                    } content: { related in
                        VStack(spacing: 0) {
                            ItemRow(title: L("related"), items: related ?? []) { model.open(.details(item: $0)) }
                        }
                    }
                }
            }
            .padding(.bottom, 16)
        }
        .modifier(ItemMenu(item: item))
    }

    private var about: some View {
        // The name is on the picture above.
        VStack(alignment: .leading, spacing: 8) {
            if !facts.isEmpty {
                Text(facts).font(.subheadline).foregroundStyle(.secondary)
            }
            if let progress = item.progress {
                ProgressLine(value: progress)
            }
            PlayButtons(item: item).padding(.top, 4)
            if item.rates {
                RatingStars(item: item)
            }
            if item.kind == .movie || item.kind == .episode || item.kind == .clip {
                PlayChoices(item: item)
            }
            DetailsSummary(item: item)
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .padding(.horizontal, 16)
        .padding(.bottom, 12)
    }

    #if os(macOS)
    /// Opens the page of what the item is part of.
    private func openParent(_ id: String?) {
        guard let id else { return }
        model.act {
            let parent = try await bridge.item(id: id)
            model.open(.details(item: parent))
        }
    }

    /// On a window with room: the cover beside what the item is, over its
    /// wide picture, which fades into the page.
    private var wideHead: some View {
        // An episode and a clip have a wide picture of their own.
        let own = item.kind == .episode || item.kind == .clip
        let resumes = item.playable && item.viewOffsetMs > 0
        let above = [item.grandparentTitle, item.kind == .episode ? item.parentTitle : nil]
            .compactMap { $0 }.joined(separator: " · ")
        return HStack(alignment: .top, spacing: 28) {
            Cover(item: item, still: own)
                .aspectRatio(own ? 16.0 / 9.0 : 2.0 / 3.0, contentMode: .fit)
                .frame(width: own ? 300 : 190)
                .clipShape(RoundedRectangle(cornerRadius: 10))
                .shadow(color: .black.opacity(0.35), radius: 14, y: 6)
            VStack(alignment: .leading, spacing: 10) {
                if !above.isEmpty {
                    // The series and the season lead to their pages.
                    HStack(spacing: 6) {
                        if let series = item.grandparentTitle {
                            Button(series) { openParent(item.grandparentId) }
                                .disabled(item.grandparentId == nil)
                        }
                        if item.kind == .episode, let season = item.parentTitle {
                            if item.grandparentTitle != nil {
                                Text("·")
                            }
                            Button(season) { openParent(item.parentId) }
                                .disabled(item.parentId == nil)
                        }
                    }
                    .buttonStyle(.plain)
                    .font(.headline)
                    .foregroundStyle(.tint)
                    .lineLimit(1)
                }
                Text(item.title + (item.kind != .episode ? item.year.map { " (\($0))" } ?? "" : ""))
                    .font(.largeTitle.weight(.bold))
                if !facts.isEmpty {
                    Text(facts).font(.subheadline).foregroundStyle(.secondary)
                }
                if let progress = item.progress {
                    ProgressLine(value: progress).frame(maxWidth: 320)
                }
                HStack(spacing: 14) {
                    PlayButtons(item: item).fixedSize()
                    if resumes {
                        Button(L("from_beginning")) { model.play(item, start: .beginning) }
                            .buttonStyle(.bordered)
                            .controlSize(.large)
                    }
                    if item.rates {
                        RatingStars(item: item)
                    }
                }
                .padding(.top, 4)
                if item.kind == .movie || item.kind == .episode || item.kind == .clip {
                    PlayChoices(item: item).padding(.top, 2)
                }
                DetailsSummary(item: item).padding(.top, 4)
            }
            .frame(maxWidth: .infinity, alignment: .leading)
        }
        .padding(.horizontal, 28)
        .padding(.top, 32)
        .padding(.bottom, 16)
        .background(alignment: .top) {
            Cover(item: item, art: true)
                .frame(maxWidth: .infinity)
                .frame(height: 460)
                .clipped()
                .opacity(0.45)
                .mask(LinearGradient(colors: [.black, .black.opacity(0)], startPoint: .top, endPoint: .bottom))
                .allowsHitTesting(false)
        }
    }
    #endif

    private var facts: String {
        let genres = item.genres.prefix(3).joined(separator: ", ")
        let parts: [String?] = [
            item.kind == .episode || item.kind == .season ? item.subtitle : nil,
            item.isVideo ? item.durationMs.map { minutes(Int64($0)) } : nil,
            item.contentRating,
            item.audienceRating.flatMap { $0 > 0 ? String(format: "★ %.1f", $0) : nil },
            genres.isEmpty ? nil : genres,
            item.studio,
            item.status,
            item.watched ? L("watched") : nil,
        ]
        return parts.compactMap { $0 }.joined(separator: " · ")
    }
}

/// The seasons of a series to choose from, and the episodes of the one chosen.
private struct Seasons: View {
    @EnvironmentObject private var model: AppModel
    let show: Item

    /// The season the user chose; the first that is not watched through until then.
    @State private var chosen: String?

    var body: some View {
        let id = show.id
        Answered("children:\(id)", again: model.homeVersion) {
            try await bridge.children(id: id)
        } content: { seasons in
            VStack(spacing: 0) {
                if let seasons {
                    if !seasons.isEmpty {
                        let season = shown(of: seasons)
                        Heading(L("seasons"))
                        SeasonPicker(seasons: seasons, chosen: season) { chosen = $0.id }
                        if let season {
                            Episodes(of: season)
                        }
                    }
                } else {
                    Heading(L("seasons"))
                    // The seasons to choose from.
                    HStack(spacing: 8) {
                        ForEach(0..<3, id: \.self) { _ in Bone(corner: 16).frame(width: 84, height: 32) }
                    }
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .padding(.horizontal, 16)
                    .padding(.bottom, 8)
                    LoadingEpisodes()
                }
            }
        }
    }

    private func shown(of seasons: [Item]) -> Item? {
        seasons.first { $0.id == chosen }
            ?? seasons.first { ($0.viewedLeafCount ?? 0) < ($0.leafCount ?? 1) }
            ?? seasons.first
    }
}

/// The episodes of a season, each a line.
private struct Episodes: View {
    @EnvironmentObject private var model: AppModel
    let season: Item

    init(of season: Item) {
        self.season = season
    }

    var body: some View {
        let id = season.id
        Answered("children:\(id)", again: model.homeVersion) {
            try await bridge.children(id: id)
        } content: { episodes in
            LazyVStack(spacing: 0) {
                if let episodes {
                    ForEach(episodes, id: \.id) { episode in
                        ItemLine(item: episode, numbered: false) {
                            model.open(.details(item: episode))
                        } trailing: {
                            LineMenu(item: episode)
                        }
                    }
                } else {
                    LoadingEpisodes()
                }
            }
        }
    }
}

/// Who is in an item, side by side.
private struct CastRow: View {
    @EnvironmentObject private var model: AppModel
    let item: Item

    var body: some View {
        let id = item.id
        Answered("cast:\(id)") {
            try await bridge.cast(id: id)
        } content: { cast in
            VStack(spacing: 0) {
                if let cast, !cast.isEmpty {
                    Heading(L("cast"))
                    ShelfScroll {
                        LazyHStack(alignment: .top, spacing: 12) {
                            ForEach(cast, id: \.self) { member in
                                CastCard(member: member) { model.open(.details(item: member.page)) }
                            }
                        }
                        .padding(.horizontal, 16)
                    }
                }
            }
        }
    }
}

/// From how many seasons they are chosen from a list.
private let manySeasons = 6

/// Chooses the season whose episodes show. A few stand side by side; many
/// make way for a list to pick from, with an arrow to the season before and
/// the one after, so that nothing has to be scrolled sideways.
private struct SeasonPicker: View {
    let seasons: [Item]
    let chosen: Item?
    let choose: (Item) -> Void

    var body: some View {
        if seasons.count <= manySeasons {
            ShelfScroll {
                HStack(spacing: 8) {
                    ForEach(seasons, id: \.id) { one in
                        Chip(title: one.title, selected: one.id == chosen?.id) { choose(one) }
                    }
                }
                .padding(.horizontal, 16)
            }
        } else {
            let at = seasons.firstIndex { $0.id == chosen?.id } ?? -1
            HStack(spacing: 4) {
                Button {
                    if at > 0 {
                        choose(seasons[at - 1])
                    }
                } label: {
                    Image(systemName: "chevron.backward").frame(width: 40, height: 40)
                }
                .disabled(at <= 0)
                .accessibilityLabel(L("previous"))
                Menu {
                    ForEach(seasons, id: \.id) { one in
                        Button {
                            choose(one)
                        } label: {
                            if one.id == chosen?.id {
                                Label(one.title, systemImage: "checkmark")
                            } else if one.leafCount != nil && one.viewedLeafCount == one.leafCount {
                                Label(one.title, systemImage: "checkmark.circle")
                            } else {
                                Text(one.title)
                            }
                        }
                    }
                } label: {
                    HStack(spacing: 6) {
                        Text("\(chosen?.title ?? "")  \(at + 1) / \(seasons.count)").lineLimit(1)
                        Image(systemName: "chevron.down").font(.caption)
                    }
                    .font(.subheadline)
                    .padding(.horizontal, 14)
                    .padding(.vertical, 8)
                    .background(girensYellow.opacity(0.18), in: Capsule())
                }
                Button {
                    if at + 1 < seasons.count {
                        choose(seasons[at + 1])
                    }
                } label: {
                    Image(systemName: "chevron.forward").frame(width: 40, height: 40)
                }
                .disabled(at >= seasons.count - 1)
                .accessibilityLabel(L("next"))
                Spacer(minLength: 0)
            }
            .padding(.horizontal, 8)
        }
    }
}

/// The tracks of an artist the user played and rated, and the newest ones:
/// chips to choose a list with and its tracks as numbered lines, the first
/// few until more are asked for.
private struct ArtistTracks: View {
    @EnvironmentObject private var model: AppModel
    /// Whose tracks these are.
    let artist: String
    let found: ArtistDiscover

    /// How many lines show before more are asked for.
    private static let few = 5

    @State private var chosen: ArtistList?
    @State private var whole = false

    private var lists: [(name: ArtistList, title: String, tracks: [Item])] {
        [
            (.mostPlayed, L("most_played"), found.mostPlayed),
            (.recentlyPlayed, L("recently_played"), found.recentlyPlayed),
            (.highestRated, L("highest_rated"), found.highestRated),
            (.recentlyAdded, L("recently_added"), found.recentlyAdded),
        ].filter { !$0.tracks.isEmpty }
    }

    var body: some View {
        let lists = lists
        // The list that was chosen stays, unless it has nothing any more.
        if let list = lists.first(where: { $0.name == chosen }) ?? lists.first {
            VStack(alignment: .leading, spacing: 0) {
                ScrollView(.horizontal, showsIndicators: false) {
                    HStack(spacing: 8) {
                        ForEach(lists, id: \.name) { one in
                            Chip(title: one.title, selected: one.name == list.name) {
                                chosen = one.name
                                whole = false
                            }
                        }
                    }
                    .padding(.horizontal, 16)
                }
                .padding(.top, 8)
                .padding(.bottom, 4)
                let shown = whole ? list.tracks : Array(list.tracks.prefix(Self.few))
                ForEach(Array(shown.enumerated()), id: \.element.id) { rank, track in
                    RankedLine(track: track, rank: rank + 1, plays: list.name == .mostPlayed, stars: list.name == .highestRated) {
                        // A track plays its list: the rest of it follows.
                        model.playArtistList(artist, list: list.name, track: track)
                    }
                }
                if list.tracks.count > Self.few {
                    Button(whole ? L("less") : L("more")) { whole.toggle() }
                        .font(.subheadline.weight(.semibold))
                        .padding(.horizontal, 16)
                        .padding(.vertical, 8)
                }
            }
            .frame(maxWidth: .infinity, alignment: .leading)
        }
    }
}

/// A film or a series someone is in: its poster, its name, and under it
/// the year, in how many episodes they are and who they play.
private struct CreditLine: View {
    let credit: Credit
    let action: () -> Void

    private var about: String {
        let parts: [String?] = [
            credit.item.year.map { String($0) },
            credit.episodes > 0 ? LP("episode_count", Int(credit.episodes)) : nil,
            credit.role,
        ]
        return parts.compactMap { $0 }.joined(separator: " · ")
    }

    var body: some View {
        Button(action: action) {
            HStack(spacing: 12) {
                Cover(item: credit.item)
                    .frame(width: 44, height: 66)
                    .clipShape(RoundedRectangle(cornerRadius: 6))
                VStack(alignment: .leading, spacing: 2) {
                    Text(credit.item.title).lineLimit(1)
                    if !about.isEmpty {
                        Text(about).font(.footnote).foregroundStyle(.secondary).lineLimit(1)
                    }
                }
                Spacer(minLength: 0)
            }
            .padding(.horizontal, 16)
            .padding(.vertical, 6)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
    }
}

/// A track as number `rank` of a list of its artist: its cover, its name
/// over the album it is on, and how often it was played (`plays`) or how
/// long it is. With `stars` its rating stands before the album.
private struct RankedLine: View {
    @EnvironmentObject private var model: AppModel
    let track: Item
    let rank: Int
    let plays: Bool
    let stars: Bool
    let action: () -> Void

    var body: some View {
        HStack(spacing: 0) {
            Button(action: action) {
                HStack(spacing: 0) {
                    Text(String(rank))
                        .font(.subheadline)
                        .monospacedDigit()
                        .foregroundStyle(.secondary)
                        .frame(width: 28, alignment: .leading)
                    Cover(item: track)
                        .frame(width: 44, height: 44)
                        .clipShape(RoundedRectangle(cornerRadius: 6))
                        .padding(.trailing, 12)
                    VStack(alignment: .leading, spacing: 2) {
                        Text(track.title).lineLimit(1)
                        HStack(spacing: 6) {
                            let full = min(5, max(0, Int(((track.userRating ?? 0) / 2).rounded())))
                            if stars && full > 0 {
                                Text(String(repeating: "★", count: full) + String(repeating: "☆", count: 5 - full))
                                    .foregroundStyle(.tint)
                            }
                            Text(track.parentTitle ?? "").foregroundStyle(.secondary).lineLimit(1)
                        }
                        .font(.caption)
                    }
                    Spacer(minLength: 0)
                    Group {
                        if plays {
                            Label(String(track.viewCount), systemImage: "play.fill").labelStyle(.titleAndIcon)
                        } else if let duration = track.durationMs {
                            Text(clock(Int64(duration)))
                        }
                    }
                    .font(.caption)
                    .monospacedDigit()
                    .foregroundStyle(.secondary)
                    .padding(.leading, 12)
                }
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            LineMenu(item: track)
        }
        .padding(.horizontal, 16)
        .padding(.vertical, 6)
    }
}

/// One of a few choices that stand side by side.
private struct Chip: View {
    let title: String
    let selected: Bool
    let action: () -> Void

    var body: some View {
        Button(action: action) {
            Text(title)
                .font(.subheadline)
                .lineLimit(1)
                .padding(.horizontal, 14)
                .padding(.vertical, 8)
                .foregroundStyle(selected ? girensYellow : Color.primary)
                .background(selected ? girensYellow.opacity(0.18) : Color(.secondarySystemFill), in: Capsule())
        }
        .buttonStyle(.plain)
        .accessibilityAddTraits(selected ? .isSelected : [])
    }
}

#if !os(macOS)
/// Tells when the head of a page has scrolled away under the bar, which is
/// `top` high. Goes behind that head.
private struct HeadMark: View {
    let top: CGFloat
    @Binding var away: Bool

    var body: some View {
        GeometryReader { room in
            let now = room.frame(in: .global).maxY < top + 24
            Color.clear.onChange(of: now, initial: true) { _, now in away = now }
        }
    }
}

/// The bar over a page whose head runs to the top of the screen: clear and
/// with white signs on the picture, and with the name of the page only once
/// that has scrolled away.
private struct BarOverHead: ViewModifier {
    @EnvironmentObject private var model: AppModel
    let title: String
    let away: Bool
    /// Tells this page from the others that are open.
    @State private var page = UUID()

    func body(content: Content) -> some View {
        content
            .environment(\.onPicture, !away)
            .toolbar {
                ToolbarItem(placement: .principal) {
                    Text(title).font(.headline).lineLimit(1).opacity(away ? 1 : 0)
                }
            }
            .toolbarBackground(away ? .automatic : .hidden, for: .navigationBar)
            .toolbarColorScheme(away ? nil : .dark, for: .navigationBar)
            .animation(.easeOut(duration: 0.2), value: away)
            // The way back is white on the picture too: yellow cannot be read there.
            .onAppear { model.whiteBar = away ? nil : page }
            .onChange(of: away) { _, away in model.whiteBar = away ? nil : page }
            .onDisappear {
                if model.whiteBar == page {
                    model.whiteBar = nil
                }
            }
    }
}

#endif

private struct OnPictureKey: EnvironmentKey {
    static let defaultValue = false
}

extension EnvironmentValues {
    /// Whether the bar of the page lies on a picture, where its buttons are white.
    var onPicture: Bool {
        get { self[OnPictureKey.self] }
        set { self[OnPictureKey.self] = newValue }
    }
}


/// The wide picture of an item, from the top of the screen (`top` above
/// where the page starts) and running out into the page, with the button
/// that plays it and its name on it.
private struct DetailsHero: View {
    @EnvironmentObject private var model: AppModel
    let item: Item
    var top: CGFloat = 0
    /// The room the page has. Given by the page, which follows the screen
    /// when it is turned: a width the picture asks for itself stays the one
    /// of the screen on its side after it is upright again.
    let room: CGSize

    var body: some View {
        // An episode and a clip have a wide picture of their own.
        let own = item.kind == .episode || item.kind == .clip
        GeometryReader { space in
            Cover(item: item, art: !own, still: true)
                .frame(width: space.size.width, height: space.size.height)
                .clipped()
        }
            .overlay {
                // Darker at the top, where the bar is, and into the colour
                // of the page at the bottom, where the name is.
                LinearGradient(
                    stops: [
                        .init(color: .black.opacity(0.45), location: 0),
                        .init(color: .black.opacity(0), location: 0.3),
                        .init(color: Color.pageBackground.opacity(0), location: 0.45),
                        .init(color: Color.pageBackground.opacity(0.88), location: 0.82),
                        .init(color: Color.pageBackground, location: 1),
                    ],
                    startPoint: .top, endPoint: .bottom
                )
                .allowsHitTesting(false)
            }
            .overlay {
                if item.playable {
                    Button {
                        model.play(item, start: item.viewOffsetMs > 0 ? .resume : .ask)
                    } label: {
                        Image(systemName: "play.fill")
                            .font(.system(size: 28))
                            .foregroundStyle(.white)
                            .frame(width: 64, height: 64)
                            .background(.ultraThinMaterial, in: Circle())
                            .environment(\.colorScheme, .dark)
                    }
                    .buttonStyle(.plain)
                    .shadow(radius: 6)
                    .accessibilityLabel(L("play"))
                }
            }
            .overlay(alignment: .bottomLeading) {
                Text(item.title + (item.kind != .episode ? item.year.map { " (\($0))" } ?? "" : ""))
                    .font(.title.weight(.bold))
                    .lineLimit(3)
                    .padding(.horizontal, 16)
                    .padding(.bottom, 8)
            }
            // Higher than the picture is wide for, so that it has room under
            // the bar; on a wide page no more than leaves the page in view.
            .frame(height: max(160, min(room.width * 0.75, 420, room.height * 0.7)))
            .frame(maxWidth: .infinity)
            .padding(.top, -top)
    }
}

/// Someone of a cast: their picture, their name and who they play.
private struct CastCard: View {
    let member: CastMember
    let action: () -> Void

    var body: some View {
        Button(action: action) {
            VStack(spacing: 0) {
                Picture(id: member.id, key: member.thumb)
                    .frame(width: 72, height: 72)
                    .clipShape(Circle())
                Text(member.name)
                    .font(.caption)
                    .lineLimit(2)
                    .multilineTextAlignment(.center)
                    .padding(.top, 6)
                if let role = member.role {
                    Text(role)
                        .font(.caption2)
                        .foregroundStyle(.secondary)
                        .lineLimit(1)
                }
            }
            .frame(width: 88)
            .padding(.vertical, 4)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
    }
}

/// A line of an album or a book, and where it stands in it.
private struct TrackRow: Identifiable {
    let id: String
    let index: Int
    let item: Item
}

/// An album, an artist or a playlist: its cover before a blur of itself,
/// the buttons to play it, and its tracks or albums.
private struct MusicDetails: View {
    @EnvironmentObject private var model: AppModel
    let item: Item

    /// A book without chapters has nothing to play: it is read. Someone
    /// of a cast has the page of an artist, and without albums there is
    /// nothing of them to play either.
    private var plays: Bool {
        if item.kind == .artist && item.childCount == 0 {
            return false
        }
        return !item.id.hasPrefix("book-") || (item.leafCount ?? 1) > 0
    }

    #if !os(macOS)
    /// Whether the head has scrolled away under the bar.
    @State private var away = false
    #endif

    var body: some View {
        #if os(macOS)
        page(top: 0)
        #else
        // The blur of the cover runs to the top of the screen, under the bar.
        GeometryReader { room in
            let top = room.safeAreaInsets.top
            page(top: top).modifier(BarOverHead(title: item.title, away: away))
        }
        #endif
    }

    private func page(top: CGFloat) -> some View {
        HandledScroll {
            VStack(alignment: .leading, spacing: 0) {
                #if os(macOS)
                wideHead
                #else
                MusicHead(item: item, top: top).background(HeadMark(top: top, away: $away))
                about
                #endif
                if item.kind == .artist {
                    ofArtist
                } else {
                    held
                }
            }
            .padding(.bottom, 16)
        }
        .modifier(ItemMenu(item: item))
    }

    #if os(macOS)
    /// On a window with room: the cover large beside what the item is, over
    /// a blur of itself that fades into the page.
    private var wideHead: some View {
        let round = item.kind == .artist
        return HStack(alignment: .top, spacing: 28) {
            Cover(item: item)
                .aspectRatio(item.isBook ? 2.0 / 3.0 : 1, contentMode: .fit)
                .frame(width: item.isBook ? 170 : 220)
                .clipShape(round ? AnyShape(Circle()) : AnyShape(RoundedRectangle(cornerRadius: 10)))
                .shadow(color: .black.opacity(0.35), radius: 14, y: 6)
            VStack(alignment: .leading, spacing: 10) {
                if item.kind == .album, let artist = item.parentTitle {
                    Button {
                        guard let parent = item.parentId else { return }
                        model.act {
                            let artist = try await bridge.item(id: parent)
                            model.open(.details(item: artist))
                        }
                    } label: {
                        Text(artist).font(.headline).foregroundStyle(.tint).lineLimit(1)
                    }
                    .buttonStyle(.plain)
                    .disabled(item.parentId == nil)
                }
                Text(item.title)
                    .font(.largeTitle.weight(.bold))
                    .lineLimit(3)
                if !facts.isEmpty && item.kind == .album {
                    Text(facts).font(.subheadline).foregroundStyle(.secondary)
                }
                HStack(spacing: 14) {
                    if plays {
                        PlayButtons(item: item).fixedSize()
                    }
                    if item.rates {
                        RatingStars(item: item)
                    }
                }
                .padding(.top, 4)
                BookReading(item: item)
                if let summary = item.summary, !summary.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
                    DetailsSummary(item: item).padding(.top, 4)
                }
            }
            .frame(maxWidth: .infinity, alignment: .leading)
        }
        .padding(.horizontal, 28)
        .padding(.top, 32)
        .padding(.bottom, 16)
        .background(alignment: .top) {
            Cover(item: item)
                .frame(maxWidth: .infinity)
                .frame(height: 420)
                .clipped()
                .blur(radius: 50)
                .opacity(0.4)
                .mask(LinearGradient(colors: [.black, .black.opacity(0)], startPoint: .top, endPoint: .bottom))
                .allowsHitTesting(false)
        }
    }
    #endif

    private var about: some View {
        VStack(alignment: .leading, spacing: 8) {
            if plays {
                PlayButtons(item: item)
            }
            BookReading(item: item)
            if !facts.isEmpty && item.kind == .album {
                Text(facts).font(.footnote).foregroundStyle(.secondary)
            }
            if item.rates {
                RatingStars(item: item)
            }
            if let summary = item.summary, !summary.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
                Text(L("description")).font(.headline)
                DetailsSummary(item: item)
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .padding(.horizontal, 16)
        .padding(.vertical, 12)
    }

    private var facts: String {
        let genres = item.genres.prefix(3).joined(separator: ", ")
        let parts: [String?] = [
            item.originallyAvailableAt ?? item.year.map { String($0) },
            item.contentRating,
            item.audienceRating.flatMap { $0 > 0 ? String(format: "★ %.1f", $0) : nil },
            genres.isEmpty ? nil : genres,
            item.studio,
            item.status,
        ]
        return parts.compactMap { $0 }.joined(separator: " • ")
    }

    /// What the item holds. A playlist and a podcast can be long: they are
    /// as long as they are from the start, and what is in view is asked for.
    @ViewBuilder
    private var held: some View {
        if item.kind == .playlist || item.id.hasPrefix("podcast-") {
            long
        } else {
            whole
        }
    }

    private var long: some View {
        let id = item.id
        let playlist = item.kind == .playlist
        return Listed("children:\(id)", again: model.homeVersion, size: 100, ask: { offset, size in
            let page = playlist
                ? try await bridge.playlistItems(id: id, offset: offset, size: size)
                : try await bridge.childrenPage(id: id, offset: offset, size: size)
            return (page.items, Int(page.total))
        }) { (listing: Listing<Item>) in
            VStack(spacing: 0) {
                if listing.total != 0 {
                    Heading(heading)
                    LazyVStack(spacing: 0) {
                        Places(listing: listing, until: min(max(Int(item.leafCount ?? 8), 1), 12)) { index in
                            bone(index)
                        } content: { index, track in
                            line(track, at: index) { listing[$0] }
                        }
                    }
                }
            }
        }
    }

    private var whole: some View {
        let id = item.id
        return Answered("children:\(id)", again: model.homeVersion) { () async throws -> [Item] in
            try await bridge.children(id: id)
        } content: { held in
            VStack(spacing: 0) {
                if let held {
                    if held.isEmpty {
                        EmptyView()
                    } else if item.kind == .artist {
                        Heading(L("albums"))
                        albums(held, own: true)
                    } else {
                        Heading(heading)
                        LazyVStack(spacing: 0) {
                            ForEach(rows(held)) { row in
                                line(row.item, at: row.index) { held.indices.contains($0) ? held[$0] : nil }
                            }
                        }
                    }
                } else {
                    waiting
                }
            }
        }
    }

    /// An artist: the tracks the user played and rated and the newest
    /// ones, under chips to choose a list with, then the albums, then
    /// those of others the artist is on. The page is as good without the
    /// first and the last, so a failure of those is not told.
    private var ofArtist: some View {
        let id = item.id
        return Answered("artist-discover:\(id)", again: model.homeVersion) { () async throws -> [ArtistDiscover] in
            [try await bridge.artistDiscover(id: id, size: 10)]
        } content: { answer in
            VStack(alignment: .leading, spacing: 0) {
                if let found = answer?.first {
                    ArtistTracks(artist: id, found: found)
                }
                held
                if let others = answer?.first?.appearsOn, !others.isEmpty {
                    // Each says whose it is.
                    Heading(L("appears_on"))
                    albums(others, own: false)
                }
                if let books = answer?.first?.books, !books.isEmpty {
                    // What the artist wrote.
                    Heading(L("books"))
                    albums(books, own: false)
                }
                if let credits = answer?.first?.credits, !credits.isEmpty {
                    // The films and series the artist is in, each once: an
                    // artist is a person, as someone of a cast is.
                    Heading(L("appears_in"))
                    VStack(spacing: 0) {
                        ForEach(credits, id: \.item.id) { credit in
                            CreditLine(credit: credit) { model.open(.details(item: credit.item)) }
                        }
                    }
                }
            }
        }
    }

    /// The place of what the item holds, under the same heading and in the
    /// shape it comes in.
    @ViewBuilder
    private var waiting: some View {
        if item.kind == .artist {
            if item.childCount != 0 {
                Heading(L("albums"))
                LazyVGrid(columns: [GridItem(.adaptive(minimum: 132), spacing: 12, alignment: .top)], spacing: 12) {
                    ForEach(0..<min(max(Int(item.childCount ?? 6), 1), 6), id: \.self) { _ in
                        SkeletonCard(ratio: 1)
                    }
                }
                .padding(.horizontal, 16)
            }
        } else {
            Heading(heading)
            ForEach(0..<min(max(Int(item.leafCount ?? 8), 1), 12), id: \.self) { index in
                bone(index)
            }
        }
    }

    /// The place of a line that is not there yet.
    @ViewBuilder
    private func bone(_ index: Int) -> some View {
        if item.kind == .album {
            SkeletonNumberedLine(index: index, about: item.id.hasPrefix("podcast-"))
        } else {
            SkeletonLine(ratio: item.playlistKind == "video" ? 16.0 / 9.0 : 1)
        }
    }

    private func albums(_ albums: [Item], own: Bool) -> some View {
        LazyVGrid(columns: [GridItem(.adaptive(minimum: 132), spacing: 12, alignment: .top)], spacing: 12) {
            ForEach(albums, id: \.id) { album in
                ItemCard(item: own ? yearOnly(album) : album) { model.open(.details(item: album)) }
            }
        }
        .padding(.horizontal, 16)
    }

    /// On the page of the artist an album says when it came out, not once
    /// more whose it is.
    private func yearOnly(_ album: Item) -> Item {
        var shown = album
        shown.parentTitle = nil
        return shown
    }

    private var heading: String {
        if item.id.hasPrefix("book-") {
            return L("chapters")
        }
        if item.id.hasPrefix("podcast-") {
            return L("podcast_episodes")
        }
        return L("tracks")
    }

    private func rows(_ held: [Item]) -> [TrackRow] {
        held.enumerated().map { TrackRow(id: $0.element.id, index: $0.offset, item: $0.element) }
    }

    /// A line of what the item holds, with `held` for what is on the places
    /// around it, as far as that is known.
    private func line(_ track: Item, at index: Int, held: (Int) -> Item?) -> some View {
        let playlist = item.kind == .playlist ? item : nil
        let id = item.id
        // In a playlist the user fills, a line can go up or down one place.
        let entry = playlist != nil && !item.smart ? track.playlistEntry : nil
        var up: (() -> Void)?
        var down: (() -> Void)?
        if let entry, index == 1 || (index >= 2 && held(index - 2) != nil) {
            let after = held(index - 2)?.playlistEntry
            up = { model.change { try await bridge.moveInPlaylist(playlist: id, entry: entry, after: after) } }
        }
        if let entry, let after = held(index + 1)?.playlistEntry {
            down = { model.change { try await bridge.moveInPlaylist(playlist: id, entry: entry, after: after) } }
        }
        return ItemLine(item: track, numbered: item.kind == .album, albumArtist: item.parentTitle) {
            if item.kind == .playlist {
                model.playFromPlaylist(item, item: track)
            } else if track.playable || track.pending {
                // `play` asks the server for what it has yet to fetch.
                model.play(track)
            } else {
                model.open(.details(item: track))
            }
        } trailing: {
            LineMenu(item: track, playlist: playlist, onUp: up, onDown: down)
        }
    }
}

/// The cover of an album or artist before a blur of itself, with its name.
private struct MusicHead: View {
    @EnvironmentObject private var model: AppModel
    let item: Item
    /// How far above the head the screen starts: the blur runs up to there.
    var top: CGFloat = 0

    var body: some View {
        HStack(spacing: 16) {
            cover
            VStack(alignment: .leading, spacing: 4) {
                Text(item.title + (item.kind == .album ? item.year.map { " (\($0))" } ?? "" : ""))
                    .font(.title2.weight(.semibold))
                    .foregroundStyle(.white)
                    .lineLimit(3)
                if item.kind == .album, let artist = item.parentTitle {
                    Button {
                        guard let parent = item.parentId else { return }
                        model.act {
                            let artist = try await bridge.item(id: parent)
                            model.open(.details(item: artist))
                        }
                    } label: {
                        Text(artist).font(.subheadline.weight(.medium)).foregroundStyle(.white).lineLimit(1)
                    }
                    .buttonStyle(.plain)
                    .disabled(item.parentId == nil)
                }
            }
            Spacer(minLength: 0)
        }
        .padding(.horizontal, 16)
        .padding(.top, 16)
        .padding(.bottom, 28)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background {
            ZStack {
                Cover(item: item).blur(radius: 40)
                // Darker towards the page, into which it runs out.
                LinearGradient(
                    stops: [
                        .init(color: Color.black.opacity(0.45), location: 0),
                        .init(color: Color.black.opacity(0.35), location: 0.7),
                        .init(color: Color.pageBackground, location: 1),
                    ],
                    startPoint: .top,
                    endPoint: .bottom
                )
            }
            .clipped()
            .padding(.top, -top)
        }
    }

    @ViewBuilder
    private var cover: some View {
        if item.kind == .artist {
            Cover(item: item).frame(width: 112, height: 112).clipShape(Circle())
        } else if item.isBook {
            // A book stands upright, at the height an album cover has.
            Cover(item: item).frame(width: 75, height: 112).clipShape(RoundedRectangle(cornerRadius: 10))
        } else {
            Cover(item: item).frame(width: 112, height: 112).clipShape(RoundedRectangle(cornerRadius: 10))
        }
    }
}
