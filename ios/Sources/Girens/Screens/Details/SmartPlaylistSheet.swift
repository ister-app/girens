import SwiftUI

/// The rules of a dynamic playlist while they are being changed, for a
/// sheet to show.
struct SmartEdit: Identifiable {
    /// The id of the playlist.
    let id: String
    let known: SmartPlaylist
}

/// What a rule looks at: a text, a number, a date or yes and no.
private enum SmartSort {
    case text, number, date, flag
}

/// Something a rule can look at, by the name the server knows it by.
private struct SmartField {
    let id: String
    let name: String
    let sort: SmartSort
}

/// How something can be compared; `fixed` is the value that goes with it.
private struct SmartWay {
    let id: String
    let name: String
    var fixed: String?
}

/// A rule as the form shows it.
private struct SmartLine: Identifiable {
    let id = UUID()
    var field = "TITLE"
    /// The place of the way to compare in the list of its field.
    var how = 0
    var value = ""
}

private func smartFields(music: Bool, holds: Kind? = nil) -> [SmartField] {
    var fields = [SmartField(id: "TITLE", name: L("smart_title"), sort: .text)]
    // An artist has no artist or album of their own to look at.
    if music && holds != .artist {
        fields.append(SmartField(id: "ARTIST_NAME", name: L("smart_artist"), sort: .text))
        fields.append(SmartField(id: "ALBUM_NAME", name: L("smart_album"), sort: .text))
    }
    fields.append(SmartField(id: "GENRE", name: L("smart_genre"), sort: .text))
    fields.append(SmartField(id: "RELEASE_YEAR", name: L("smart_year"), sort: .number))
    fields.append(SmartField(id: "RATING", name: L("smart_rating"), sort: .number))
    if music {
        fields.append(SmartField(id: "PLAY_COUNT", name: L("smart_times_played"), sort: .number))
        fields.append(SmartField(id: "LAST_PLAYED_AT", name: L("smart_last_played"), sort: .date))
    } else {
        fields.append(SmartField(id: "WATCHED", name: L("smart_watched"), sort: .flag))
    }
    fields.append(SmartField(id: "DATE_ADDED", name: L("smart_added"), sort: .date))
    return fields
}

private func smartWays(of sort: SmartSort) -> [SmartWay] {
    switch sort {
    case .text:
        return [
            SmartWay(id: "CONTAINS", name: L("smart_contains")),
            SmartWay(id: "NOT_CONTAINS", name: L("smart_not_contains")),
            SmartWay(id: "EQUALS", name: L("smart_is")),
            SmartWay(id: "NOT_EQUALS", name: L("smart_is_not")),
        ]
    case .number:
        return [
            SmartWay(id: "EQUALS", name: L("smart_is")),
            SmartWay(id: "GREATER_THAN", name: L("smart_more_than")),
            SmartWay(id: "LESS_THAN", name: L("smart_less_than")),
        ]
    case .date:
        return [
            SmartWay(id: "IN_LAST_DAYS", name: L("smart_in_last_days")),
            SmartWay(id: "AFTER", name: L("smart_after")),
            SmartWay(id: "BEFORE", name: L("smart_before")),
        ]
    case .flag:
        return [
            SmartWay(id: "EQUALS", name: L("smart_yes"), fixed: "true"),
            SmartWay(id: "EQUALS", name: L("smart_no"), fixed: "false"),
        ]
    }
}

/// The orders a dynamic playlist can be in, by the name the server knows
/// them by.
private let smartOrders: [(id: String, name: String)] = [
    ("titleSort:asc", "smart_by_name"),
    ("titleSort:desc", "smart_by_name_last_first"),
    ("addedAt:desc", "smart_newest_first"),
    ("addedAt:asc", "smart_oldest_first"),
    ("year:desc", "smart_by_year_newest"),
    ("year:asc", "smart_by_year_oldest"),
]

/// The rules of a dynamic playlist, which holds whatever fits them: to make
/// one, or to change the one with `id`.
struct SmartPlaylistSheet: View {
    @EnvironmentObject private var model: AppModel
    @Environment(\.dismiss) private var dismiss

    /// The playlist that is changed; none makes a new one.
    let id: String?
    /// Told the id of the playlist once the server has it.
    let onSaved: (String) -> Void
    /// The view that is made or changed, when it is one and not a
    /// playlist; one without an id is new. `kinds` is what it can show.
    let view: SavedView?
    let kinds: [Kind]
    let onViewSaved: (SavedView) -> Void
    @State private var holds: Kind

    @State private var name: String
    @State private var section: String
    @State private var any: Bool
    @State private var limit: Int
    @State private var sort: String
    @State private var rules: [SmartLine]
    @State private var busy = false
    /// What went wrong when the server was asked; shown in the form, as
    /// the sheet is over what else would tell it.
    @State private var failed: String?

    init(id: String? = nil, known: SmartPlaylist? = nil, libraries: [Section], onSaved: @escaping (String) -> Void) {
        self.id = id
        self.onSaved = onSaved
        view = nil
        kinds = []
        onViewSaved = { _ in }
        _holds = State(initialValue: .other)
        let section = known?.section ?? libraries.first?.id ?? ""
        _name = State(initialValue: known?.name ?? "")
        _section = State(initialValue: section)
        _any = State(initialValue: known?.any ?? false)
        _limit = State(initialValue: Int(known?.limit ?? 0))
        _sort = State(initialValue: known?.sort ?? "titleSort:asc")
        // The rules that are there already, as the form shows them.
        let fields = smartFields(music: section.hasPrefix("artist-"))
        let shown = (known?.rules ?? []).map { rule in
            let ways = smartWays(of: fields.first(where: { $0.id == rule.field })?.sort ?? .text)
            let how = ways.firstIndex { $0.id == rule.operator && ($0.fixed == nil || $0.fixed == rule.value) }
            return SmartLine(field: rule.field, how: how ?? 0, value: rule.value ?? "")
        }
        _rules = State(initialValue: shown.isEmpty ? [SmartLine()] : shown)
    }

    /// The rules of a view instead: what it shows, under which name and in
    /// which order. Its library stays what it is.
    init(view: SavedView, kinds: [Kind], onSaved: @escaping (SavedView) -> Void) {
        id = view.id.isEmpty ? nil : view.id
        self.onSaved = { _ in }
        self.view = view
        self.kinds = kinds.contains(view.holds) ? kinds : kinds + [view.holds]
        onViewSaved = onSaved
        let section = view.section ?? ""
        _holds = State(initialValue: view.holds)
        _name = State(initialValue: view.name)
        _section = State(initialValue: section)
        _any = State(initialValue: view.any)
        _limit = State(initialValue: Int(view.limit ?? 0))
        _sort = State(initialValue: view.sort ?? "titleSort:asc")
        let fields = smartFields(music: Self.music(section, view.holds), holds: view.holds)
        let shown = view.rules.map { rule in
            let ways = smartWays(of: fields.first(where: { $0.id == rule.field })?.sort ?? .text)
            let how = ways.firstIndex { $0.id == rule.operator && ($0.fixed == nil || $0.fixed == rule.value) }
            return SmartLine(field: rule.field, how: how ?? 0, value: rule.value ?? "")
        }
        _rules = State(initialValue: shown.isEmpty ? [SmartLine()] : shown)
    }

    /// Whether the rules are about music: by the library, or for a view
    /// over every library by what it shows.
    private static func music(_ section: String, _ holds: Kind) -> Bool {
        section.hasPrefix("artist-") || holds == .artist || holds == .album || holds == .track
    }

    /// The libraries that can have such a playlist: films, shows and music.
    static func libraries(of sections: [Section]) -> [Section] {
        sections.filter { $0.id.hasPrefix("movie-") || $0.id.hasPrefix("show-") || $0.id.hasPrefix("artist-") }
    }

    private var libraries: [Section] { Self.libraries(of: model.sections) }

    private var fields: [SmartField] {
        if view != nil {
            return smartFields(music: Self.music(section, holds), holds: holds)
        }
        return smartFields(music: section.hasPrefix("artist-"))
    }

    private func ways(of rule: SmartLine) -> [SmartWay] {
        smartWays(of: fields.first(where: { $0.id == rule.field })?.sort ?? .text)
    }

    /// What is asked for, or nothing while something is missing.
    private var wanted: SmartPlaylist? {
        let name = name.trimmingCharacters(in: .whitespacesAndNewlines)
        if name.isEmpty || (section.isEmpty && view == nil) || rules.isEmpty {
            return nil
        }
        var asked: [SmartRule] = []
        for rule in rules {
            let ways = ways(of: rule)
            guard ways.indices.contains(rule.how) else {
                return nil
            }
            let way = ways[rule.how]
            let value = way.fixed ?? rule.value.trimmingCharacters(in: .whitespacesAndNewlines)
            if value.isEmpty {
                return nil
            }
            asked.append(SmartRule(field: rule.field, operator: way.id, value: value))
        }
        return SmartPlaylist(
            name: name, section: section, any: any, rules: asked,
            limit: limit > 0 ? UInt32(clamping: limit) : nil, sort: sort
        )
    }

    var body: some View {
        NavigationStack {
            Form {
                SwiftUI.Section {
                    LabeledContent(L("smart_name")) {
                        TextField(L("smart_name"), text: $name)
                            .labelsHidden()
                            .multilineTextAlignment(.trailing)
                    }
                    if view != nil {
                        Picker(L("mng_view_shows"), selection: $holds) {
                            ForEach(kinds, id: \.self) { kind in
                                Text(kind.viewTitle).tag(kind)
                            }
                        }
                    }
                    // The library of a playlist is not changed afterwards.
                    if view == nil {
                    Picker(L("smart_library"), selection: $section) {
                        ForEach(libraries, id: \.id) { library in
                            Text(library.title).tag(library.id)
                        }
                        // The library of a playlist that is changed, when
                        // the app does not list it.
                        if !libraries.contains(where: { $0.id == section }) {
                            Text("").tag(section)
                        }
                    }
                    .disabled(id != nil)
                    }
                    Picker(L(view == nil ? "smart_holds_what_fits" : "mng_view_holds_what_fits"), selection: $any) {
                        Text(L("smart_all_rules")).tag(false)
                        Text(L("smart_any_rule")).tag(true)
                    }
                }
                ForEach($rules) { $rule in
                    SwiftUI.Section {
                        line($rule)
                    } header: {
                        if rule.id == rules.first?.id {
                            Text(L("smart_rules"))
                        }
                    }
                }
                SwiftUI.Section {
                    Button {
                        rules.append(SmartLine())
                    } label: {
                        Label(L("smart_add_rule"), systemImage: "plus")
                    }
                }
                SwiftUI.Section {
                    LabeledContent(L("smart_at_most")) {
                        TextField(L("smart_at_most"), value: $limit, format: .number)
                            .labelsHidden()
                            .multilineTextAlignment(.trailing)
                            .keyboardType(.numberPad)
                    }
                } footer: {
                    Text(L("smart_at_most_about"))
                }
                SwiftUI.Section {
                    Picker(L("smart_order"), selection: $sort) {
                        ForEach(smartOrders, id: \.id) { order in
                            Text(L(order.name)).tag(order.id)
                        }
                        // An order of the server the app has no name for.
                        if !smartOrders.contains(where: { $0.id == sort }) {
                            Text(sort).tag(sort)
                        }
                    }
                } footer: {
                    if let failed {
                        Text(failed).foregroundStyle(.red)
                    }
                }
            }
            .formStyle(.grouped)
            .navigationTitle(
                view != nil
                    ? L(id == nil ? "mng_view_new" : "mng_view_change")
                    : id == nil ? L("smart_new") : L("smart_edit_title")
            )
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button(L("cancel")) { dismiss() }
                }
                ToolbarItem(placement: .confirmationAction) {
                    Button(id == nil ? L("create") : L("save")) { save() }
                        .disabled(wanted == nil || busy)
                }
            }
            // Another library holds other things: the rules start over.
            .onChange(of: section) { _, _ in rules = [SmartLine()] }
            // What another kind has to look at differs too.
            .onChange(of: holds) { _, _ in
                let known = Set(fields.map(\.id))
                if rules.contains(where: { !known.contains($0.field) }) {
                    rules = [SmartLine()]
                }
            }
        }
    }

    /// The parts of one rule: what it looks at, how it compares, with what.
    @ViewBuilder
    private func line(_ rule: Binding<SmartLine>) -> some View {
        let ways = ways(of: rule.wrappedValue)
        let known = fields.contains { $0.id == rule.wrappedValue.field }
        Picker(L("smart_rules"), selection: Binding(
            get: { rule.wrappedValue.field },
            set: { field in
                // Another field is compared in other ways: the first of them.
                rule.wrappedValue.field = field
                rule.wrappedValue.how = 0
            }
        )) {
            ForEach(fields, id: \.id) { field in
                Text(field.name).tag(field.id)
            }
            // A field of the server the app has no name for.
            if !known {
                Text(rule.wrappedValue.field).tag(rule.wrappedValue.field)
            }
        }
        .labelsHidden()
        Picker(L("smart_rules"), selection: rule.how) {
            ForEach(Array(ways.enumerated()), id: \.offset) { place, way in
                Text(way.name).tag(place)
            }
        }
        .labelsHidden()
        if ways.indices.contains(rule.wrappedValue.how), ways[rule.wrappedValue.how].fixed == nil {
            TextField(L("smart_value"), text: rule.value)
                .textInputAutocapitalization(.never)
                .autocorrectionDisabled()
        }
        Button(role: .destructive) {
            let id = rule.wrappedValue.id
            rules.removeAll { $0.id == id }
        } label: {
            Label(L("smart_remove_rule"), systemImage: "minus.circle")
        }
        .disabled(rules.count < 2)
    }

    private func save() {
        guard let asked = wanted, !busy else {
            return
        }
        busy = true
        failed = nil
        let id = id
        if let view {
            let wanted = SavedView(
                id: view.id, name: asked.name, holds: holds, section: view.section, any: asked.any,
                rules: asked.rules, limit: asked.limit, sort: asked.sort, plain: true
            )
            Task {
                do {
                    let kept = try await bridge.saveView(view: wanted)
                    busy = false
                    onViewSaved(kept)
                } catch {
                    busy = false
                    if !(error is CancellationError) {
                        NSLog("girens: %@", String(describing: error))
                        failed = said(error)
                    }
                }
            }
            return
        }
        Task {
            do {
                let saved: String
                if let id {
                    try await bridge.updateSmartPlaylist(playlist: id, wanted: asked)
                    saved = id
                } else {
                    saved = try await bridge.createSmartPlaylist(wanted: asked)
                }
                busy = false
                onSaved(saved)
            } catch {
                busy = false
                if !(error is CancellationError) {
                    NSLog("girens: %@", String(describing: error))
                    failed = said(error)
                }
            }
        }
    }
}
