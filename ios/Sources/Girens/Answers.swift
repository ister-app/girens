import SwiftUI

/// What the server answered before, by what was asked. A page that is come
/// back to shows it at once, and where the user was in it, while the server
/// is asked again. Of one server: forgotten when another is used.
@MainActor
enum Answers {
    private static var known: [String: Any] = [:]
    /// What was asked, oldest first, to forget the oldest when there is much.
    private static var order: [String] = []

    static func get<T>(_ what: String) -> T? {
        known[what] as? T
    }

    static func put(_ what: String, _ answer: Any) {
        if known[what] == nil {
            order.append(what)
            if order.count > 400 {
                known[order.removeFirst()] = nil
            }
        }
        known[what] = answer
    }

    static func clear() {
        known = [:]
        order = []
    }
}

/// Shows the list the server gives for `what`: the one of last time at
/// once, then the new one. Asked again whenever `again` changes. `content`
/// gets `nil` until there is an answer, and an empty list when the server
/// gives none.
///
///     Answered("home/continue", again: model.homeVersion) {
///         try await bridge.continueWatching()
///     } content: { items in
///         ItemRow(title: L("continue_watching"), items: items) { … }
///     }
struct Answered<T, Content: View>: View {
    private struct Asked: Hashable {
        var what: String?
        var again: AnyHashable
    }

    let what: String?
    let again: AnyHashable
    let ask: () async throws -> [T]
    let content: ([T]?) -> Content

    @State private var answer: [T]?
    /// What `answer` is the answer to.
    @State private var answered: String?

    init(
        _ what: String?,
        again: AnyHashable = 0,
        ask: @escaping () async throws -> [T],
        @ViewBuilder content: @escaping ([T]?) -> Content
    ) {
        self.what = what
        self.again = again
        self.ask = ask
        self.content = content
    }

    private var shown: [T]? {
        guard let what else { return nil }
        return answered == what ? answer : Answers.get(what)
    }

    var body: some View {
        content(shown)
            .task(id: Asked(what: what, again: again)) {
                guard let what else {
                    answer = nil
                    answered = nil
                    return
                }
                do {
                    let fresh = try await ask()
                    Answers.put(what, fresh)
                    answer = fresh
                    answered = what
                } catch is CancellationError {
                } catch {
                    // What was shown stays; without it there is nothing to
                    // wait for.
                    if shown == nil {
                        answer = []
                        answered = what
                    }
                }
            }
    }
}
