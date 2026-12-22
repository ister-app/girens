import Foundation

/// `1:02:03` or `2:03`.
func clock(_ milliseconds: Int64) -> String {
    let seconds = max(0, milliseconds) / 1000
    let (hours, minutes, rest) = (seconds / 3600, seconds / 60 % 60, seconds % 60)
    return hours > 0
        ? String(format: "%d:%02d:%02d", Int(hours), Int(minutes), Int(rest))
        : String(format: "%d:%02d", Int(minutes), Int(rest))
}

/// A length in whole minutes: rounded, and never the "0 min" of a short clip.
func minutes(_ milliseconds: Int64) -> String {
    "\(max(1, (milliseconds + 30_000) / 60_000)) min"
}

extension Item {
    var isVideo: Bool { kind == .movie || kind == .episode || kind == .clip }

    /// A book, a comic or a chapter of one: its cover stands upright,
    /// unlike that of an album.
    var isBook: Bool { id.hasPrefix("book-") || id.hasPrefix("chapter-") }

    /// Whether the picture of the item is square, like the sleeve of an album.
    var isSquare: Bool {
        !isBook && (kind == .artist || kind == .album || kind == .track || kind == .playlist)
    }

    /// Width over height of the picture of the item.
    var coverRatio: CGFloat {
        if isSquare || kind == .photo {
            return 1
        }
        return kind == .clip ? 16.0 / 9.0 : 2.0 / 3.0
    }

    /// What to write under the title in a list or on a card.
    var subtitle: String? {
        func joined(_ parts: [String?]) -> String? {
            let there = parts.compactMap { $0 }
            return there.isEmpty ? nil : there.joined(separator: " · ")
        }
        switch kind {
        case .episode: return joined([grandparentTitle, seasonEpisode])
        case .track: return grandparentTitle ?? parentTitle
        case .album: return joined([parentTitle, year.map(String.init)])
        case .season: return parentTitle
        default: return year.map(String.init)
        }
    }

    /// Something one keeps up with rather than plays over and over: an
    /// episode of a podcast or a chapter of a book.
    var isFollowed: Bool { id.hasPrefix("podcast") || id.hasPrefix("chapter-") }

    /// The book a chapter is of, when the item is a chapter that knows it:
    /// a card to go on with shows the book, with the chapter under it.
    var bookTitle: String? { id.hasPrefix("chapter-") ? parentTitle : nil }

    /// When the item came out, as the user writes a date.
    var released: String? {
        guard let day = originallyAvailableAt, let date = Item.days.date(from: String(day.prefix(10))) else {
            return nil
        }
        return date.formatted(date: .abbreviated, time: .omitted)
    }

    /// Reads the `2026-12-22` of the server.
    private static let days: DateFormatter = {
        let formatter = DateFormatter()
        formatter.locale = Locale(identifier: "en_US_POSIX")
        formatter.dateFormat = "yyyy-MM-dd"
        return formatter
    }()

    /// What a line of a podcast or a book says under the title: that the
    /// server has yet to fetch it, when it came out, and how much is left
    /// of one that was begun.
    var followedDetail: String? {
        guard isFollowed else { return nil }
        var parts: [String] = []
        if pending {
            parts.append(L("not_fetched_yet"))
        }
        if let released {
            parts.append(released)
        }
        if let duration = durationMs, viewOffsetMs > 0, Int64(duration) > Int64(viewOffsetMs) {
            parts.append(L("time_left", clock(Int64(duration) - Int64(viewOffsetMs))))
        }
        return parts.isEmpty ? nil : parts.joined(separator: " · ")
    }

    /// How far the user is in the item, from 0 to 1; `nil` when not begun.
    /// For a book that is how far in the whole book, not in a chapter.
    var progress: Double? {
        if let whole = wholeProgress {
            return whole > 0 ? min(1, whole) : nil
        }
        guard let duration = durationMs, duration > 0, viewOffsetMs > 0 else { return nil }
        return min(1, max(0, Double(viewOffsetMs) / Double(duration)))
    }
}

extension String {
    /// As a name in a list of the system reads: with a capital.
    var capitalizedFirst: String { prefix(1).capitalized + dropFirst() }
}
