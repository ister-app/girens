import SwiftUI

/// How long a place stays in view before what is on it is asked for.
private let flyBy: UInt64 = 120_000_000

/// A long list in pages, as far as they were fetched, and how long it is.
@MainActor
final class Listing<T>: ObservableObject {
    typealias Page = (items: [T], total: Int)

    let size: Int
    private let ask: (_ offset: UInt32, _ size: UInt32) async throws -> Page
    /// How long the list is; `nil` until the server told.
    @Published private(set) var total: Int?
    /// Which state of the list this is: another one after it was asked for again.
    @Published private(set) var round = 0
    @Published private var pages: [Int: [T]] = [:]
    private var asked = Set<Int>()
    /// What came for the next state of the list, while that is asked for.
    private var coming: [Int: Page] = [:]
    private var refreshes = 0

    init(size: Int, ask: @escaping (_ offset: UInt32, _ size: UInt32) async throws -> Page) {
        self.size = size
        self.ask = ask
    }

    subscript(index: Int) -> T? {
        guard index >= 0, let page = pages[index / size], index % size < page.count else { return nil }
        return page[index % size]
    }

    /// Whether the page of this place was fetched, also when nothing is on the place.
    func has(_ index: Int) -> Bool { pages[index / size] != nil }

    private func length(_ page: Int, _ answer: Page, known: Int?) -> Int {
        // A page that is not full is the last, whatever the server counted.
        let end = page * size + answer.items.count
        return answer.items.count < size ? min(end, known ?? end) : max(answer.total, end)
    }

    /// Fetches the page this place is on, unless that was done. Goes on
    /// when the place is out of view again: the page may still be in it.
    func want(_ index: Int) {
        let page = index / size
        guard asked.insert(page).inserted else { return }
        let mine = round
        Task {
            do {
                let answer = try await ask(UInt32(page * size), UInt32(size))
                // The list was asked for again meanwhile: this is of an older state.
                guard mine == round else { return }
                pages[page] = answer.items
                total = length(page, answer, known: total)
            } catch {
                // Asked again when it comes in view again.
                if mine == round { asked.remove(page) }
            }
        }
    }

    /// Asks for the list again, or for the first time. What shows stays
    /// until the new state of all of it is there. Without an answer the
    /// first time `failed` is told, and there is nothing to show.
    func refresh(failed: (Error) -> Void) async {
        refreshes += 1
        let mine = refreshes
        do {
            let first = try await ask(0, UInt32(size))
            guard mine == refreshes else { return }
            var length = length(0, first, known: nil)
            coming = [0: first]
            let others = pages.keys.filter { $0 > 0 && $0 * size < length }.map { page in
                Task {
                    if let answer = try? await ask(UInt32(page * size), UInt32(size)), mine == refreshes {
                        coming[page] = answer
                    }
                }
            }
            for other in others { await other.value }
            guard mine == refreshes else { return }
            for (page, answer) in coming where page > 0 {
                length = self.length(page, answer, known: length)
            }
            pages = coming.mapValues { $0.items }
            asked = Set(coming.keys)
            coming = [:]
            total = length
            round += 1
        } catch is CancellationError {
        } catch {
            guard mine == refreshes, total == nil else { return }
            failed(error)
            total = 0
        }
    }
}

/// Shows the long list that goes by the name `what`. What was fetched is
/// kept for when the user comes back to it. With `again` it is asked for
/// again when that changes and when the page comes back; without, what was
/// fetched holds.
struct Listed<T, Content: View>: View {
    let what: String
    let again: AnyHashable?
    let size: Int
    let failed: (Error) -> Void
    let ask: (_ offset: UInt32, _ size: UInt32) async throws -> Listing<T>.Page
    let content: (Listing<T>) -> Content

    init(
        _ what: String,
        again: AnyHashable? = nil,
        size: Int = 60,
        failed: @escaping (Error) -> Void = { _ in },
        ask: @escaping (_ offset: UInt32, _ size: UInt32) async throws -> Listing<T>.Page,
        @ViewBuilder content: @escaping (Listing<T>) -> Content
    ) {
        self.what = what
        self.again = again
        self.size = size
        self.failed = failed
        self.ask = ask
        self.content = content
    }

    var body: some View {
        ListedPages(listing: listing, again: again, failed: failed, content: content).id(what)
    }

    @MainActor
    private var listing: Listing<T> {
        if let known: Listing<T> = Answers.get("listing:\(what)") {
            return known
        }
        let new = Listing<T>(size: size, ask: ask)
        Answers.put("listing:\(what)", new)
        return new
    }
}

private struct ListedPages<T, Content: View>: View {
    @ObservedObject var listing: Listing<T>
    let again: AnyHashable?
    let failed: (Error) -> Void
    let content: (Listing<T>) -> Content

    var body: some View {
        content(listing)
            .task(id: again) {
                if again == nil && listing.total != nil { return }
                await listing.refresh(failed: failed)
            }
    }
}

/// The places of a long list, for in a lazy grid or stack: as many as there
/// are, or `until` for as long as that is not known. A place has the shape
/// `bone` gives it until what is on it is there, which is asked for once it
/// is in view for more than a moment.
struct Places<T, Bones: View, Content: View>: View {
    @ObservedObject var listing: Listing<T>
    var until = 24
    @ViewBuilder let bone: (Int) -> Bones
    @ViewBuilder let content: (Int, T) -> Content

    var body: some View {
        ForEach(0..<(listing.total ?? until), id: \.self) { index in
            if let item = listing[index] {
                content(index, item)
            } else if !listing.has(index) {
                bone(index)
                    .task(id: listing.round) {
                        guard listing.total != nil else { return }
                        try? await Task.sleep(nanoseconds: flyBy)
                        if !Task.isCancelled {
                            listing.want(index)
                        }
                    }
            }
        }
    }
}
