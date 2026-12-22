import SwiftUI

extension BookInfo {
    /// Whether there is something of the book to read in the app.
    var reads: Bool { files.contains { $0.format != .other } }

    /// How far the user is, when that is somewhere between the covers.
    fileprivate var underway: Double? {
        guard let progress, !finished, progress > 0, progress < 1 else { return nil }
        return progress
    }

    /// The file of the book that can be kept on this device, when there is one.
    fileprivate var keepable: BookFile? {
        files.first { $0.format == .epub } ?? files.first { $0.format == .cbz || $0.format == .pdf }
    }
}

/// How many series are asked for at a time.
private let seriesPage = 60

/// The columns of a grid of covers.
private let coverColumns = [GridItem(.adaptive(minimum: 132), spacing: 8, alignment: .top)]

/// The cover of a series of comics.
private struct SeriesCover: View {
    let series: ComicSeries

    var body: some View {
        FetchedPicture(key: series.cover == nil ? nil : "series|\(series.id)", blur: series.coverBlur) { size in
            try await bridge.cover(
                item: series.id, picture: series.cover ?? "", width: UInt32(size.width), height: UInt32(size.height)
            )
        }
    }
}

/// The series of a library of comics, as far as the grid was scrolled.
struct ComicsTab: View {
    let library: ComicLibrary

    var body: some View {
        // Another library starts with nothing.
        ComicsGrid(library: library).id(library.id)
    }
}

private struct ComicsGrid: View {
    @EnvironmentObject private var model: AppModel
    let library: ComicLibrary

    @State private var series: [ComicSeries] = []
    @State private var total: Int?
    /// How many are wanted: more once the end of what is there shows.
    @State private var wanted = seriesPage

    var body: some View {
        Group {
            if let total {
                if series.isEmpty {
                    Text(L("empty"))
                        .foregroundStyle(.secondary)
                        .frame(maxWidth: .infinity, maxHeight: .infinity)
                } else {
                    ScrollView {
                        LazyVGrid(columns: coverColumns, spacing: 8) {
                            ForEach(Array(series.enumerated()), id: \.element.id) { index, one in
                                card(one)
                                    .onAppear {
                                        if index >= series.count - 6, series.count < total {
                                            wanted = max(wanted, series.count + seriesPage)
                                        }
                                    }
                            }
                        }
                        .padding(12)
                    }
                }
            } else {
                ScrollView {
                    LazyVGrid(columns: coverColumns, spacing: 8) {
                        ForEach(0..<12, id: \.self) { _ in SkeletonCard() }
                    }
                    .padding(12)
                }
                .scrollDisabled(true)
            }
        }
        .task(id: wanted) { await fetch() }
    }

    private func card(_ one: ComicSeries) -> some View {
        Button {
            model.open(.series(series: one))
        } label: {
            VStack(alignment: .leading, spacing: 0) {
                SeriesCover(series: one)
                    .aspectRatio(2.0 / 3.0, contentMode: .fit)
                    .clipShape(RoundedRectangle(cornerRadius: coverCorner))
                Text(one.title)
                    .font(.subheadline)
                    .lineLimit(1)
                    .padding(.top, 6)
                Text(one.year.map { String($0) } ?? " ")
                    .font(.caption)
                    .foregroundStyle(.secondary)
                    .lineLimit(1)
                    .padding(.bottom, 4)
            }
            .padding(.horizontal, 2)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
    }

    private func fetch() async {
        while series.count < wanted, total == nil || series.count < (total ?? 0) {
            do {
                let page = try await bridge.comicSeries(
                    library: library.id, offset: UInt32(series.count), size: UInt32(seriesPage)
                )
                if Task.isCancelled { return }
                total = Int(page.total)
                if page.series.isEmpty {
                    total = series.count
                    break
                }
                // A series the server names twice would break the grid.
                let known = Set(series.map(\.id))
                let new = page.series.filter { !known.contains($0.id) }
                if new.isEmpty {
                    total = series.count
                    break
                }
                series.append(contentsOf: new)
            } catch is CancellationError {
                return
            } catch {
                total = total ?? 0
                return
            }
        }
    }
}

/// A series of comics: what it is and its volumes, each to read.
struct SeriesScreen: View {
    @EnvironmentObject private var model: AppModel
    let brief: ComicSeries

    @State private var asked: ComicSeries?

    private struct Asking: Hashable {
        var id: String
        var version: Int
    }

    var body: some View {
        let series = asked ?? brief
        ScrollView {
            VStack(alignment: .leading, spacing: 8) {
                if let year = series.year {
                    Text(String(year)).font(.caption).foregroundStyle(.secondary)
                }
                if let summary = series.summary, !summary.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
                    Text(summary).font(.subheadline)
                }
                // Manga reads the other way; the server guesses, the reader knows.
                Toggle(L("right_to_left"), isOn: Binding(
                    get: { series.rightToLeft },
                    set: { to in
                        asked?.rightToLeft = to
                        model.change { try await bridge.setComicDirection(series: series.id, rightToLeft: to) }
                    }
                ))
                .disabled(asked == nil)
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(.horizontal, 16)
            .padding(.top, 8)
            LazyVGrid(columns: coverColumns, spacing: 8) {
                if asked == nil {
                    ForEach(0..<6, id: \.self) { _ in SkeletonCard() }
                }
                ForEach(series.books, id: \.item.id) { book in
                    volume(book, of: series)
                }
            }
            .padding(.horizontal, 12)
            .padding(.top, 8)
            .padding(.bottom, 16)
        }
        .navigationTitle(series.title)
        .task(id: Asking(id: brief.id, version: model.homeVersion)) {
            if let fresh = try? await bridge.comicSeriesDetails(id: brief.id), !Task.isCancelled {
                asked = fresh
            }
        }
    }

    private func volume(_ book: BookInfo, of series: ComicSeries) -> some View {
        var item = book.item
        item.watched = book.finished
        var turned = book
        turned.rightToLeft = series.rightToLeft
        return VStack(alignment: .leading, spacing: 2) {
            ItemCard(item: item) {
                if turned.reads {
                    model.read(turned)
                }
            }
            if let underway = book.underway {
                ProgressView(value: underway).progressViewStyle(.linear).padding(.horizontal, 2)
            }
            KeepBook(book: turned)
        }
    }
}

/// The button to read a book with, on the page of one that can be read;
/// nothing for anything else.
struct BookReading: View {
    @EnvironmentObject private var model: AppModel
    let item: Item

    @State private var asked: BookInfo?

    private struct Asking: Hashable {
        var id: String
        var version: Int
    }

    var body: some View {
        if item.id.hasPrefix("book-") {
            VStack(alignment: .leading, spacing: 6) {
                if let book = asked, book.item.id == item.id, book.reads {
                    MainButton(onClick: { model.read(book) }) {
                        if let underway = book.underway {
                            Text(L("read_on", Int((underway * 100).rounded())))
                        } else {
                            Text(L("read"))
                        }
                    }
                    if let underway = book.underway {
                        ProgressView(value: underway).progressViewStyle(.linear)
                    }
                    KeepBook(book: book)
                }
            }
            .task(id: Asking(id: item.id, version: model.homeVersion)) {
                if let fresh = try? await bridge.bookInfo(item: item.id), !Task.isCancelled {
                    asked = fresh
                }
            }
        }
    }
}

/// Keeps an e-book or a comic on this device, to read without the server,
/// or no longer; nothing for a book that cannot be kept.
struct KeepBook: View {
    let book: BookInfo

    var body: some View {
        if let file = book.keepable {
            // Another file is not being fetched because this one is.
            KeepFile(book: book, file: file).id(file.id)
        }
    }
}

private struct KeepFile: View {
    @EnvironmentObject private var model: AppModel
    let book: BookInfo
    let file: BookFile

    @State private var fetching = false

    var body: some View {
        // Asked again whenever what is kept changed.
        let _ = model.downloadsVersion
        if fetching {
            ProgressView().progressViewStyle(.linear).frame(maxWidth: .infinity).padding(.vertical, 8)
        } else if bridge.isBookKept(fileId: file.id) {
            Button(L("stop_keeping"), systemImage: "trash") {
                bridge.forgetBook(fileId: file.id)
                model.keptChanged()
            }
            .labelStyle(.titleOnly)
            .buttonStyle(.borderless)
            .font(.subheadline)
        } else {
            Button(L("keep_offline"), systemImage: "arrow.down.circle") {
                fetching = true
                model.act {
                    defer {
                        fetching = false
                        model.keptChanged()
                    }
                    if file.format != .epub {
                        try await bridge.keepComic(
                            bookId: book.item.id,
                            fileId: file.id,
                            nodeUrl: file.nodeUrl,
                            title: book.item.title,
                            author: book.item.parentTitle,
                            rightToLeft: book.rightToLeft,
                            location: book.location,
                            progress: book.progress
                        )
                    } else {
                        try await bridge.keepBook(
                            bookId: book.item.id,
                            fileId: file.id,
                            nodeUrl: file.nodeUrl,
                            title: book.item.title,
                            author: book.item.parentTitle,
                            readAloud: file.readAloud,
                            location: book.location,
                            progress: book.progress
                        )
                    }
                }
            }
            .labelStyle(.titleOnly)
            .buttonStyle(.borderless)
            .font(.subheadline)
        }
    }
}
