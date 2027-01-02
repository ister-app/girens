#if os(macOS)
import AppKit
import SwiftUI

/// The settings on a Mac: a window of their own, opened from the menu of
/// the app or with ⌘ and a comma, with the groups every Girens has as the
/// tabs along its top.
struct MacSettings: View {
    @EnvironmentObject private var model: AppModel

    var body: some View {
        Group {
            if case .connected(let server) = model.stage {
                Tabs(server: server)
            } else {
                Text(L("no_server_settings")).foregroundStyle(.secondary).padding(40)
            }
        }
        .frame(width: 620, height: 520)
        // As in the main window: settings in groups, on or off as a switch.
        .formStyle(.grouped)
        .toggleStyle(.switch)
        .menuStyle(.borderlessButton)
        .buttonStyle(.borderless)
    }
}

private struct Tabs: View {
    @EnvironmentObject private var model: AppModel
    let server: ServerInfo

    /// Who runs the server gets the tab to do so.
    @State private var admin = false
    @State private var diagnostics = false
    @State private var signsOut = false
    /// What there is to set about this computer and the server.
    @State private var computer = ThisComputer()

    var body: some View {
        TabView {
            PlaybackSettings(server: server)
                .tabItem { Label(L("playback"), systemImage: "play") }
            if server.hasAccountSettings {
                LanguageSettings()
                    .tabItem { Label(L("language_settings"), systemImage: "captions.bubble") }
            }
            SleepSettings()
                .tabItem { Label(L("sleep_timer"), systemImage: "moon.zzz") }
            if server.hasAccountSettings {
                SharingSettingsScreen()
                    .tabItem { Label(L("sharing_settings"), systemImage: "person.2") }
            }
            if server.hasDevices {
                DevicesScreen()
                    .tabItem { Label(L("devices"), systemImage: "laptopcomputer.and.iphone") }
            }
            account
                .tabItem { Label(L("account"), systemImage: "person.crop.circle") }
            // Also for who does not run the server, when this computer can help it.
            if admin || computer.shows {
                Form {
                    ThisComputerSections(computer: computer, onOpen: manage)
                    if admin {
                        SwiftUI.Section {
                            ManagementLines(diagnostics: diagnostics, onOpen: manage)
                        } footer: {
                            Text(L("management_in_window")).font(.footnote).foregroundStyle(.secondary)
                        }
                    }
                }
                .tabItem { Label(L(admin ? "server_management" : "server"), systemImage: "server.rack") }
            }
            AboutScreen()
                .tabItem { Label(L("about"), systemImage: "info.circle") }
        }
        .task(id: server.id) {
            admin = Answers.get("settings/admin") ?? false
            diagnostics = Answers.get("settings/diagnostics") ?? false
            if let asked = try? await bridge.isAdmin() {
                admin = asked
                Answers.put("settings/admin", asked)
                diagnostics = asked ? ((try? await bridge.hasDiagnostics()) ?? diagnostics) : false
                Answers.put("settings/diagnostics", diagnostics)
            }
            computer = await ThisComputer.ask(admin: admin)
        }
    }

    private var account: some View {
        Form {
            SwiftUI.Section {
                SettingsLine(
                    symbol: "person.crop.circle.fill",
                    title: model.account?.name ?? server.name ?? L("server"),
                    about: [model.account == nil ? nil : server.name, server.host]
                        .compactMap { $0 }.joined(separator: " · ")
                )
            }
            SwiftUI.Section {
                AccountLines(signsOut: $signsOut)
            }
        }
        .signOutDialog($signsOut)
    }

    /// Running the server needs room: its pages show in the main window.
    private func manage(_ part: SettingsPart) {
        model.select(.settings)
        model.pages = []
        model.aside = AppModel.Aside(tab: .settings, page: .settings(part: part))
        NSApp.windows.first { $0.canBecomeMain && $0.toolbar != nil }?.makeKeyAndOrderFront(nil)
    }
}
#endif
