#if os(iOS)
import SwiftUI
#if canImport(UIKit)
import UIKit
#endif

/// The backup of the photos of this device to the server in use: whether
/// it is on, when it may run, how it is doing and a way to run it now.
struct BackupSettings: View {
    @EnvironmentObject private var model: AppModel
    @ObservedObject private var backup = PhotoBackup.shared
    @Environment(\.openURL) private var openURL

    private var account: String? { model.account?.id }

    private func change(_ to: Bool) {
        if !to {
            backup.enable(false, account: account)
        } else if backup.permitted {
            backup.enable(true, account: account)
        } else {
            let account = account
            Task {
                if await backup.askPermission() {
                    backup.enable(true, account: account)
                } else {
                    model.say(L("backup_needs_permission"))
                }
            }
        }
    }

    var body: some View {
        let on = backup.isFor(account)
        // On for another server: switching it on here moves it.
        let elsewhere = backup.enabled && !on
        Form {
            SwiftUI.Section {
                SwitchLine(
                    title: L("backup_on"),
                    about: elsewhere ? L("backup_elsewhere") : nil,
                    checked: on,
                    onChange: change
                )
                if on {
                    SwitchLine(title: L("backup_wifi_only"), about: nil, checked: backup.wifiOnly) {
                        backup.setWifiOnly($0)
                    }
                    SwitchLine(
                        title: L("backup_charging_only"),
                        about: L("backup_charging_about"),
                        checked: backup.chargingOnly
                    ) {
                        backup.setChargingOnly($0)
                    }
                }
            } footer: {
                Text(L("backup_intro"))
            }
            if on {
                SwiftUI.Section {
                    state(backup.status)
                }
            }
        }
        .navigationTitle(L("photo_backup"))
        .navigationBarTitleDisplayMode(.inline)
    }

    @ViewBuilder
    private func state(_ status: BackupStatus) -> some View {
        if status.running {
            VStack(alignment: .leading, spacing: 8) {
                Text(L("backup_running", status.done, status.total)).monospacedDigit()
                ProgressView(value: Double(status.done), total: Double(max(status.total, 1)))
            }
        } else {
            VStack(alignment: .leading, spacing: 2) {
                Text(said(status))
                if status.lastRun > 0 {
                    Text(lastRun(status)).font(.footnote).foregroundStyle(.secondary)
                }
            }
            if status.held == .noPermission {
                Button(L("settings")) {
                    if let settings = URL(string: UIApplication.openSettingsURLString) {
                        openURL(settings)
                    }
                }
            }
            Button(L("backup_now")) { backup.runNow() }
        }
    }

    private func said(_ status: BackupStatus) -> String {
        switch status.held {
        case .noPermission: return L("backup_needs_permission")
        case .noWifi: return L("backup_waits_for_wifi")
        case .noServer: return L("backup_no_server")
        case nil: break
        }
        if status.lastRun == 0 {
            return L("backup_never")
        }
        if status.waiting == 0 && status.failed == 0 {
            return L("backup_complete")
        }
        return LP("backup_waiting", status.waiting)
    }

    private func lastRun(_ status: BackupStatus) -> String {
        let ended = Date(timeIntervalSince1970: Double(status.lastRun) / 1000)
        let ago = RelativeDateTimeFormatter().localizedString(for: ended, relativeTo: Date())
        let failed = status.failed > 0 ? LP("photos_failed", status.failed) : nil
        return [L("backup_last_run", ago), failed].compactMap { $0 }.joined(separator: " · ")
    }
}

/// A line of the settings with a switch at its end.
struct SwitchLine: View {
    let title: String
    let about: String?
    let checked: Bool
    let onChange: (Bool) -> Void

    var body: some View {
        Toggle(isOn: Binding(get: { checked }, set: { onChange($0) })) {
            VStack(alignment: .leading, spacing: 2) {
                Text(title)
                if let about {
                    Text(about).font(.footnote).foregroundStyle(.secondary)
                }
            }
        }
    }
}
#endif
