import SwiftUI

/// After what playback pauses when the timer started by itself.
private enum Pauses: Hashable {
    case minutes(Int)
    case items(Int)
}

/// How the sleep timer starts by itself: whether it does, between which
/// times, and after how long or how many items playback then pauses.
struct SleepSettings: View {
    @State private var auto = SleepPrefs.auto
    @State private var from = SleepPrefs.from
    @State private var until = SleepPrefs.until
    @State private var pauses: Pauses = SleepPrefs.countsItems
        ? .items(SleepPrefs.items) : .minutes(SleepPrefs.minutes)

    var body: some View {
        Form {
            SwiftUI.Section {
                Toggle(isOn: $auto) {
                    Text(L("sleep_auto"))
                    Text(L("sleep_auto_about"))
                }
                if auto {
                    DatePicker(L("sleep_from"), selection: time($from), displayedComponents: .hourAndMinute)
                    DatePicker(L("sleep_until"), selection: time($until), displayedComponents: .hourAndMinute)
                }
            } footer: {
                Text(L("sleep_intro"))
            }
            if auto {
                SwiftUI.Section(L("sleep_default")) {
                    Picker(L("sleep_default"), selection: $pauses) {
                        ForEach(sleepMinutes, id: \.self) { choice in
                            Text(L("sleep_minutes", choice)).tag(Pauses.minutes(choice))
                        }
                        ForEach(sleepItems, id: \.self) { choice in
                            Text(LP("sleep_after_items", choice)).tag(Pauses.items(choice))
                        }
                    }
                    .pickerStyle(.inline)
                    .labelsHidden()
                }
            }
        }
        .navigationTitle(L("sleep_timer"))
        .navigationBarTitleDisplayMode(.inline)
        .onChange(of: auto) { _, auto in SleepPrefs.auto = auto }
        .onChange(of: from) { _, from in SleepPrefs.from = from }
        .onChange(of: until) { _, until in SleepPrefs.until = until }
        .onChange(of: pauses) { _, pauses in
            switch pauses {
            case .minutes(let minutes):
                SleepPrefs.countsItems = false
                SleepPrefs.minutes = minutes
            case .items(let items):
                SleepPrefs.countsItems = true
                SleepPrefs.items = items
            }
        }
    }

    /// A time of the day, kept in minutes, as the picker of the system sets it.
    private func time(_ minutes: Binding<Int>) -> Binding<Date> {
        let calendar = Calendar.current
        return Binding(
            get: {
                calendar.date(
                    bySettingHour: minutes.wrappedValue / 60, minute: minutes.wrappedValue % 60, second: 0,
                    of: Date()
                ) ?? Date()
            },
            set: { chosen in
                let parts = calendar.dateComponents([.hour, .minute], from: chosen)
                minutes.wrappedValue = (parts.hour ?? 0) * 60 + (parts.minute ?? 0)
            }
        )
    }
}
