import SwiftUI

/// How many tracks, and how many gigabytes, the music cache may be set to.
private let cacheTracks: [UInt32] = [100, 250, 500, 1000, 2500, 5000]
private let cacheSizes: [UInt64] = [1, 2, 5, 10, 20, 50]
private let gigabyte: UInt64 = 1_000_000_000

/// What is kept on this device, as the page lists it.
private struct KeptList {
    var chosen: [Item]
    var copies: [Item]
    var books: [KeptBook]
}

/// What the user keeps of the server on this device: what was chosen, to
/// stop keeping it, and the copies there are, to play.
struct DownloadsScreen: View {
    @EnvironmentObject private var model: AppModel

    @State private var kept: KeptList?
    @State private var wifi = DownloadPrefs.wifiOnly
    @State private var smaller = DownloadPrefs.smaller
    @State private var clears = false
    @State private var cache: MusicCache?
    @State private var usage: CacheUsage?

    var body: some View {
        SettingsList {
            SwiftUI.Section {
                Toggle(isOn: $wifi) {
                    Text(L("download_wifi_only"))
                    Text(L("download_wifi_only_about"))
                }
                Toggle(isOn: $smaller) {
                    Text(L("download_smaller"))
                    Text(L("download_smaller_about"))
                }
            }
            if let cache {
                musicCache(cache)
            }
            if let kept {
                if kept.chosen.isEmpty && kept.copies.isEmpty && kept.books.isEmpty {
                    Text(L("nothing_kept"))
                        .multilineTextAlignment(.center)
                        .foregroundStyle(.secondary)
                        .frame(maxWidth: .infinity)
                        .padding(.vertical, 16)
                        .listRowBackground(Color.clear)
                } else {
                    state
                    lists(kept)
                }
            }
        }
        .navigationTitle(L("downloads"))
        .navigationBarTitleDisplayMode(.inline)
        .onChange(of: wifi) { _, value in DownloadPrefs.wifiOnly = value }
        .onChange(of: smaller) { _, value in DownloadPrefs.smaller = value }
        .task(id: model.downloadsVersion) { await load() }
        .confirmationDialog(L("remove_all_downloads"), isPresented: $clears, titleVisibility: .visible) {
            Button(L("remove"), role: .destructive) { model.keepNothing() }
            Button(L("cancel"), role: .cancel) {}
        } message: {
            Text(L("remove_all_downloads_about"))
        }
    }

    private func load() async {
        var chosen: [Item] = []
        // What was chosen is kept by its number; the server tells what it is.
        for entry in (try? await bridge.kept()) ?? [] {
            if let item = try? await bridge.item(id: entry.id) {
                chosen.append(item)
            }
        }
        cache = try? await bridge.musicCache()
        usage = try? await bridge.musicCacheUsage()
        // What the cache holds comes and goes by itself: not in the lists.
        let cached = Set(usage?.ids ?? [])
        let copies = ((try? await bridge.offlineItems()) ?? []).filter { !cached.contains($0.id) }
        if Task.isCancelled { return }
        kept = KeptList(chosen: chosen, copies: copies, books: bridge.keptBooks())
    }

    /// The tracks played last, kept without being asked for.
    @ViewBuilder
    private func musicCache(_ cache: MusicCache) -> some View {
        SwiftUI.Section {
            Toggle(isOn: Binding(get: { cache.enabled }, set: { on in change { $0.enabled = on } })) {
                Text(L("music_cache_enabled"))
                Text(L("music_cache_about"))
            }
            if cache.enabled {
                Picker(L("music_cache_max_tracks"), selection: Binding(
                    get: { cache.maxTracks }, set: { most in change { $0.maxTracks = most } }
                )) {
                    ForEach(choices(cacheTracks, with: cache.maxTracks), id: \.self) { Text(String($0)).tag($0) }
                }
                Picker(L("music_cache_max_size"), selection: Binding(
                    get: { cache.maxBytes }, set: { most in change { $0.maxBytes = most } }
                )) {
                    ForEach(choices(cacheSizes.map { $0 * gigabyte }, with: cache.maxBytes), id: \.self) {
                        Text(L("size_gb", Int($0 / gigabyte))).tag($0)
                    }
                }
                if let usage, usage.tracks > 0 {
                    Text(L("music_cache_usage", Int(usage.tracks), ByteCountFormatter.string(
                        fromByteCount: Int64(usage.bytes), countStyle: .file
                    )))
                    .foregroundStyle(.secondary)
                    Button(L("music_cache_clear"), role: .destructive) {
                        model.act { try await bridge.clearMusicCache() }
                    }
                }
            }
        } header: {
            Text(L("music_cache"))
        }
    }

    /// The choices, with what is set now among them.
    private func choices<Number: Comparable>(_ usual: [Number], with now: Number) -> [Number] {
        usual.contains(now) ? usual : (usual + [now]).sorted()
    }

    /// Changes how the music is cached, and has the cache follow.
    private func change(_ change: (inout MusicCache) -> Void) {
        guard var cache else { return }
        change(&cache)
        cache.converted = DownloadPrefs.smaller
        self.cache = cache
        model.act {
            try await bridge.setMusicCache(cache: cache)
            if DownloadPrefs.mayRun() {
                try await bridge.runDownloads()
            }
        }
    }

    /// Whether copies are being fetched, with what to do about it.
    private var state: some View {
        SwiftUI.Section {
            if model.downloading {
                HStack {
                    ProgressView()
                    Text(L("downloading")).foregroundStyle(.secondary).padding(.leading, 8)
                    Spacer(minLength: 8)
                    Button(L("cancel")) {
                        model.act { try await bridge.cancelDownloads() }
                    }
                    .buttonStyle(.borderless)
                }
            } else {
                Button(L("download_now")) {
                    model.act { try await bridge.runDownloads() }
                }
                Button(L("remove_all_downloads"), role: .destructive) { clears = true }
            }
        }
    }

    @ViewBuilder
    private func lists(_ kept: KeptList) -> some View {
        if !kept.books.isEmpty {
            SwiftUI.Section {
                ForEach(kept.books, id: \.fileId) { book in
                    KeptBookLine(book: book)
                }
            } header: {
                Text(L("books")).textCase(nil)
            }
        }
        if !kept.chosen.isEmpty {
            SwiftUI.Section {
                ForEach(kept.chosen, id: \.id) { item in
                    ItemLine(item: item, numbered: false) {
                        model.open(.details(item: item))
                    } trailing: {
                        Button(role: .destructive) {
                            model.keep(item, keep: false)
                        } label: {
                            Image(systemName: "trash").accessibilityLabel(L("stop_keeping"))
                        }
                        .buttonStyle(.borderless)
                        .padding(.leading, 12)
                    }
                    .listRowInsets(EdgeInsets())
                    .swipeActions(edge: .trailing) {
                        Button(role: .destructive) {
                            model.keep(item, keep: false)
                        } label: {
                            Label(L("stop_keeping"), systemImage: "trash")
                        }
                    }
                }
            } header: {
                Text(L("kept")).textCase(nil)
            }
        }
        if !kept.copies.isEmpty {
            SwiftUI.Section {
                ForEach(kept.copies, id: \.id) { item in
                    VStack(spacing: 0) {
                        ItemLine(item: item, numbered: false) {
                            model.act { try await bridge.playOffline(id: item.id) }
                        }
                        if let progress = model.downloadProgress[item.id] {
                            ProgressView(value: progress)
                                .progressViewStyle(.linear)
                                .padding(.horizontal, 16)
                                .padding(.bottom, 4)
                        }
                    }
                    .listRowInsets(EdgeInsets())
                }
            } header: {
                Text(L("available_offline")).textCase(nil)
            }
        }
    }
}
