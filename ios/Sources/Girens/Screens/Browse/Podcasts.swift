import SwiftUI
#if canImport(UIKit)
import UIKit
#endif

/// Whether what was typed is the address of a feed, and not words to look for.
private func isFeed(_ text: String) -> Bool {
    text.hasPrefix("http://") || text.hasPrefix("https://")
}

/// Adds a podcast to the server: by the address of its feed, or by looking
/// for it in the directory the server asks. The podcast opens once the
/// server follows it.
struct AddPodcastSheet: View {
    @EnvironmentObject private var model: AppModel
    let onClose: () -> Void

    @State private var text = ""
    @State private var busy = false
    /// What the directory found; `nil` before it was asked.
    @State private var found: [FoundPodcast]?
    @FocusState private var focused: Bool

    private var asked: String { text.trimmingCharacters(in: .whitespacesAndNewlines) }

    var body: some View {
        NavigationStack {
            List {
                SwiftUI.Section {
                    HStack {
                        TextField(L("add_podcast_hint"), text: $text)
                            .textInputAutocapitalization(.never)
                            .autocorrectionDisabled()
                            .keyboardType(.webSearch)
                            .submitLabel(.search)
                            .focused($focused)
                            .onSubmit(submit)
                        if busy {
                            ProgressView()
                        } else {
                            let feed = isFeed(asked)
                            Button(action: submit) {
                                Label(L(feed ? "add_podcast" : "search"), systemImage: feed ? "plus" : "magnifyingglass")
                                    .labelStyle(.iconOnly)
                            }
                            .buttonStyle(.borderless)
                            .disabled(asked.isEmpty)
                        }
                    }
                }
                if let found {
                    if found.isEmpty && !busy {
                        Text(L("no_podcasts_found")).foregroundStyle(.secondary)
                    }
                    ForEach(found, id: \.feedUrl) { podcast in
                        Button {
                            follow(podcast.feedUrl)
                        } label: {
                            line(podcast)
                        }
                        .buttonStyle(.plain)
                        .disabled(busy)
                    }
                }
            }
            .navigationTitle(L("add_podcast"))
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button(L("close"), action: onClose)
                }
            }
        }
        .onAppear { focused = true }
    }

    private func line(_ podcast: FoundPodcast) -> some View {
        HStack(spacing: 12) {
            WebPicture(url: podcast.artworkUrl)
                .frame(width: 56, height: 56)
                .clipShape(RoundedRectangle(cornerRadius: coverCorner))
            VStack(alignment: .leading, spacing: 2) {
                Text(podcast.name ?? podcast.feedUrl).lineLimit(1)
                Text(podcast.author ?? podcast.feedUrl)
                    .font(.caption)
                    .foregroundStyle(.secondary)
                    .lineLimit(1)
            }
            Spacer(minLength: 0)
            Image(systemName: "plus").foregroundStyle(.tint).accessibilityLabel(L("add_podcast"))
        }
        .contentShape(Rectangle())
    }

    private func follow(_ feed: String) {
        if busy { return }
        busy = true
        Task {
            do {
                let podcast = try await bridge.item(id: try await bridge.followPodcast(feedUrl: feed))
                busy = false
                model.refreshLibrary()
                onClose()
                model.open(.details(item: podcast))
            } catch {
                busy = false
                model.say(said(error))
            }
        }
    }

    private func submit() {
        let asked = asked
        if asked.isEmpty || busy { return }
        if isFeed(asked) {
            follow(asked)
            return
        }
        busy = true
        Task {
            do {
                found = try await bridge.findPodcasts(term: asked)
            } catch {
                model.say(said(error))
            }
            busy = false
        }
    }
}

/// A small picture from the web, as the directory of podcasts names them.
/// It fills the frame it is given.
struct WebPicture: View {
    let url: String?

    @State private var picture: PlatformImage?

    var body: some View {
        GeometryReader { space in
            ZStack {
                Color(.secondarySystemFill)
                if let picture {
                    Image(uiImage: picture)
                        .resizable()
                        .aspectRatio(contentMode: .fill)
                        .frame(width: space.size.width, height: space.size.height)
                        .clipped()
                }
            }
        }
        .task(id: url) {
            picture = nil
            guard let url, url.hasPrefix("https://"), let address = URL(string: url) else { return }
            var request = URLRequest(url: address)
            request.timeoutInterval = 8
            guard let (data, _) = try? await URLSession.shared.data(for: request), !Task.isCancelled else { return }
            picture = PlatformImage(data: data)
        }
    }
}
