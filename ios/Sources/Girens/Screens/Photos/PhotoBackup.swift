#if os(iOS)
import BackgroundTasks
import Foundation
import Network
import Photos
#if canImport(UIKit)
import UIKit
#endif

/// How the backup of the photos of this device is doing.
struct BackupStatus: Equatable {
    var running = false
    var done = 0
    var total = 0
    /// When the last run ended, in milliseconds since 1970; 0 for never.
    var lastRun: Int64 = 0
    /// How many photos the last run could not send.
    var failed = 0
    /// How many photos still wait.
    var waiting = 0
    /// Why the last run did not start, when it did not.
    var held: Held?
}

/// What keeps a run of the backup from starting.
enum Held {
    case noPermission, noWifi, noServer
}

/// A photo or video of this device: what the library knows it by, when it
/// was taken, and what it is noted as once it was sent.
private struct Shot: Sendable {
    var asset: String
    var takenMs: Int64?
    var mark: String
}

private struct Unreadable: Error {}

/// The backup of the photos and videos of this device to the Ister server
/// that was in use when the user switched it on. A run sends what was not
/// sent yet, newest first; the server knows a photo it has by its content
/// and takes none twice. Runs start when the app does or comes to the
/// front, when the user asks, and now and then by themselves when iOS
/// gives the app time for it. A run goes on for as long as iOS lets it
/// after the app left the screen.
@MainActor
final class PhotoBackup: ObservableObject {
    static let shared = PhotoBackup()

    /// The name iOS knows the runs by that it starts itself: to be listed
    /// under `BGTaskSchedulerPermittedIdentifiers` in the Info.plist.
    static let task = "nl.g4d.Girens.photo-backup"

    /// How long after a run the next one starts by itself.
    private static let pause: TimeInterval = 6 * 3600

    @Published private(set) var status = BackupStatus()

    private let kept = UserDefaults.standard
    private let index: URL
    private let network = NWPathMonitor()
    private var started = false
    private var running = false
    /// Whether the run that goes is to end early.
    private var stopped = false
    private var background = UIBackgroundTaskIdentifier.invalid

    /// What was sent: `asset:modified` of each, so that a changed photo goes again.
    private var sent = Set<String>()

    private init() {
        let support = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask)[0]
        index = support.appendingPathComponent("photo-backup-sent")
    }

    /// Whether the backup goes to the server of this account.
    static func isFor(_ account: String?) -> Bool {
        shared.isFor(account)
    }

    /// Reads what was sent before and has the runs start that start by
    /// themselves. Once, while the app starts: iOS wants to know then what
    /// it may start later.
    func start() {
        if started {
            return
        }
        started = true
        if let lines = try? String(contentsOf: index, encoding: .utf8) {
            for line in lines.split(separator: "\n") where !line.isEmpty {
                sent.insert(String(line))
            }
        }
        status = BackupStatus(
            lastRun: Int64(kept.double(forKey: "photo-backup.lastRun")),
            failed: kept.integer(forKey: "photo-backup.failed"),
            waiting: kept.integer(forKey: "photo-backup.waiting")
        )
        network.start(queue: DispatchQueue(label: "girens-backup-network"))
        UIDevice.current.isBatteryMonitoringEnabled = true
        if scheduled {
            BGTaskScheduler.shared.register(forTaskWithIdentifier: Self.task, using: .main) { task in
                Task { @MainActor in
                    await PhotoBackup.shared.runFor(task)
                }
            }
        }
        let told = NotificationCenter.default
        told.addObserver(
            forName: UIApplication.didBecomeActiveNotification, object: nil, queue: .main
        ) { _ in
            Task { @MainActor in PhotoBackup.shared.cameToFront() }
        }
        told.addObserver(
            forName: UIApplication.didEnterBackgroundNotification, object: nil, queue: .main
        ) { _ in
            Task { @MainActor in PhotoBackup.shared.schedule() }
        }
        if enabled {
            runNow()
        }
    }

    private(set) var enabled: Bool {
        get { kept.bool(forKey: "photo-backup.enabled") }
        set { kept.set(newValue, forKey: "photo-backup.enabled") }
    }

    /// The account whose server the photos go to.
    private var account: String? {
        get { kept.string(forKey: "photo-backup.account") }
        set { kept.set(newValue, forKey: "photo-backup.account") }
    }

    private(set) var wifiOnly: Bool {
        get { kept.object(forKey: "photo-backup.wifiOnly") as? Bool ?? true }
        set { kept.set(newValue, forKey: "photo-backup.wifiOnly") }
    }

    private(set) var chargingOnly: Bool {
        get { kept.bool(forKey: "photo-backup.chargingOnly") }
        set { kept.set(newValue, forKey: "photo-backup.chargingOnly") }
    }

    /// Switches the backup on, to the server of `account`, or off.
    func enable(_ on: Bool, account: String?) {
        objectWillChange.send()
        enabled = on
        if on {
            self.account = account
            runNow()
        }
        schedule()
    }

    func setWifiOnly(_ on: Bool) {
        objectWillChange.send()
        wifiOnly = on
        schedule()
    }

    func setChargingOnly(_ on: Bool) {
        objectWillChange.send()
        chargingOnly = on
        schedule()
    }

    /// Whether the backup goes to the server of this account.
    func isFor(_ account: String?) -> Bool {
        enabled && account != nil && self.account == account
    }

    /// Whether the app may see the photos of the device: all of them, or
    /// the ones the user chose to show it.
    var permitted: Bool {
        let status = PHPhotoLibrary.authorizationStatus(for: .readWrite)
        return status == .authorized || status == .limited
    }

    /// Asks the user to let the app see the photos of the device, when
    /// that was not asked before. Whether it may.
    func askPermission() async -> Bool {
        if permitted {
            return true
        }
        // iOS ends an app that asks without saying what for.
        if Bundle.main.object(forInfoDictionaryKey: "NSPhotoLibraryUsageDescription") == nil {
            return false
        }
        let status = await PHPhotoLibrary.requestAuthorization(for: .readWrite)
        return status == .authorized || status == .limited
    }

    /// Starts a run now, whatever the regular one waits for but Wi-Fi.
    func runNow() {
        Task { await run(byItself: false) }
    }

    // MARK: Runs that start by themselves

    /// Whether iOS was told, in the Info.plist, that it may start runs.
    private var scheduled: Bool {
        let named = Bundle.main.object(forInfoDictionaryKey: "BGTaskSchedulerPermittedIdentifiers") as? [String]
        return named?.contains(Self.task) == true
    }

    /// Brings the runs that iOS starts in line with what the user chose.
    private func schedule() {
        if !scheduled {
            return
        }
        if !enabled {
            BGTaskScheduler.shared.cancel(taskRequestWithIdentifier: Self.task)
            return
        }
        let asked = BGProcessingTaskRequest(identifier: Self.task)
        asked.requiresNetworkConnectivity = true
        asked.requiresExternalPower = chargingOnly
        // Soon when a run did not come to its end.
        let wait = status.waiting > 0 || status.running ? 15 * 60 : Self.pause
        asked.earliestBeginDate = Date().addingTimeInterval(wait)
        do {
            try BGTaskScheduler.shared.submit(asked)
        } catch {
            NSLog("girens-backup: no run was planned: %@", String(describing: error))
        }
    }

    /// A run that iOS starts, also without the app on screen.
    private func runFor(_ task: BGTask) async {
        // The one after this.
        schedule()
        task.expirationHandler = {
            Task { @MainActor in PhotoBackup.shared.stopped = true }
        }
        let ended = await run(byItself: true)
        task.setTaskCompleted(success: ended)
    }

    /// The app is on screen again: what waits goes on, and a new run
    /// starts when the last one is a while ago.
    private func cameToFront() {
        stopped = false
        if !enabled || running {
            return
        }
        let since = Date().timeIntervalSince1970 - Double(status.lastRun) / 1000
        if status.waiting > 0 || status.held != nil || since > 3600 {
            runNow()
        }
    }

    // MARK: A run

    private var onWifi: Bool {
        let path = network.currentPath
        return path.status == .satisfied && !path.isExpensive
    }

    private var charging: Bool {
        let state = UIDevice.current.batteryState
        return state == .charging || state == .full
    }

    /// Whether a server is connected. Without the app on screen nobody
    /// else connects: then to the one that was used last.
    private func connected() async -> Bool {
        if UIApplication.shared.applicationState == .background {
            do {
                if try await bridge.server() != nil {
                    return true
                }
                try await bridge.prepare()
                if !(try await bridge.accounts()).contains(where: \.active) {
                    return false
                }
                _ = try await bridge.restoreAccount()
                return try await bridge.connectStoredServer()
            } catch {
                return false
            }
        }
        // The app connects when it starts: that may still be going on.
        for _ in 0..<20 {
            if ((try? await bridge.server()) ?? nil) != nil {
                return true
            }
            try? await Task.sleep(nanoseconds: 1_500_000_000)
        }
        return false
    }

    /// The photos and videos of the device, newest first.
    private nonisolated static func shots() -> [Shot] {
        let options = PHFetchOptions()
        options.predicate = NSPredicate(
            format: "mediaType == %d OR mediaType == %d",
            PHAssetMediaType.image.rawValue, PHAssetMediaType.video.rawValue
        )
        options.sortDescriptors = [NSSortDescriptor(key: "creationDate", ascending: false)]
        var found: [Shot] = []
        PHAsset.fetchAssets(with: options).enumerateObjects { asset, _, _ in
            let taken = asset.creationDate.map { Int64($0.timeIntervalSince1970 * 1000) }
            let modified = Int64((asset.modificationDate ?? asset.creationDate)?.timeIntervalSince1970 ?? 0)
            found.append(Shot(
                asset: asset.localIdentifier,
                takenMs: taken.flatMap { $0 > 0 ? $0 : nil },
                mark: "\(asset.localIdentifier):\(modified)"
            ))
        }
        return found
    }

    /// Sends one photo: the file as the camera made it, written out of the
    /// library to a file the core can read.
    private func send(_ shot: Shot) async throws {
        guard let asset = PHAsset.fetchAssets(withLocalIdentifiers: [shot.asset], options: nil).firstObject else {
            throw Unreadable()
        }
        let parts = PHAssetResource.assetResources(for: asset)
        let wanted: [PHAssetResourceType] = asset.mediaType == .video
            ? [.video, .fullSizeVideo]
            : [.photo, .fullSizePhoto]
        guard let part = wanted.compactMap({ kind in parts.first(where: { $0.type == kind }) }).first
            ?? parts.first else {
            throw Unreadable()
        }
        let folder = uploadFolder().appendingPathComponent("backup-" + UUID().uuidString)
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: folder) }
        let name = part.originalFilename.isEmpty ? "photo" : part.originalFilename
        let copy = folder.appendingPathComponent(name)
        let options = PHAssetResourceRequestOptions()
        // A photo that iCloud holds is fetched from there first.
        options.isNetworkAccessAllowed = true
        try await PHAssetResourceManager.default().writeData(for: part, toFile: copy, options: options)
        _ = try await bridge.backupPhoto(path: copy.path, name: name, takenMs: shot.takenMs, asset: shot.asset)
    }

    private func note(_ mark: String) {
        sent.insert(mark)
        let line = Data((mark + "\n").utf8)
        if let file = try? FileHandle(forWritingTo: index) {
            defer { try? file.close() }
            _ = try? file.seekToEnd()
            try? file.write(contentsOf: line)
        } else {
            try? FileManager.default.createDirectory(
                at: index.deletingLastPathComponent(), withIntermediateDirectories: true
            )
            try? line.write(to: index)
        }
    }

    private func endBackground() {
        if background != .invalid {
            UIApplication.shared.endBackgroundTask(background)
            background = .invalid
        }
    }

    /// Sends what was not sent yet. Whether the run came to its end; one
    /// that did not is tried again when the app comes to the front or iOS
    /// gives it time. `byItself` is for a run nobody asked for: it also
    /// waits for the charger when the user wants that.
    @discardableResult
    func run(byItself: Bool) async -> Bool {
        if !enabled || running {
            return true
        }
        running = true
        stopped = false
        // For as long as iOS lets the app go on after it left the screen.
        background = UIApplication.shared.beginBackgroundTask(withName: "photo-backup") {
            MainActor.assumeIsolated {
                PhotoBackup.shared.stopped = true
                PhotoBackup.shared.endBackground()
            }
        }
        defer {
            running = false
            endBackground()
        }

        func held(_ why: Held) -> Bool {
            status.running = false
            status.held = why
            return why != .noServer
        }
        if !permitted {
            return held(.noPermission)
        }
        if wifiOnly && !onWifi {
            return held(.noWifi)
        }
        if byItself && chargingOnly && !charging {
            return true
        }
        do {
            let to = account
            var there = false
            if await connected() {
                there = try await bridge.accounts().contains {
                    $0.active && $0.id == to && $0.kind == .ister
                }
            }
            if !there {
                return held(.noServer)
            }

            let known = sent
            let waiting = await Task.detached(priority: .utility) {
                Self.shots().filter { !known.contains($0.mark) }
            }.value
            status.running = true
            status.done = 0
            status.total = waiting.count
            status.held = nil
            var failed = 0
            var done = 0
            for shot in waiting {
                if stopped || !enabled || (wifiOnly && !onWifi) {
                    break
                }
                do {
                    try await send(shot)
                    note(shot.mark)
                } catch {
                    NSLog("girens-backup: a photo was not sent: %@", String(describing: error))
                    failed += 1
                }
                done += 1
                status.done = done
            }
            let left = waiting.filter { !sent.contains($0.mark) }.count
            let ended = Int64(Date().timeIntervalSince1970 * 1000)
            kept.set(Double(ended), forKey: "photo-backup.lastRun")
            kept.set(failed, forKey: "photo-backup.failed")
            kept.set(left, forKey: "photo-backup.waiting")
            status = BackupStatus(lastRun: ended, failed: failed, waiting: left)
            return done == waiting.count
        } catch {
            NSLog("girens-backup: the backup stopped: %@", String(describing: error))
            status.running = false
            return false
        }
    }
}
#endif
