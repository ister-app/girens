import Foundation
import Network

/// How the sleep timer starts by itself: between which times of the day,
/// and after how long or how many items playback then pauses. Kept on this
/// device only.
enum SleepPrefs {
    private static let kept = UserDefaults.standard

    private static func number(_ name: String, _ otherwise: Int) -> Int {
        kept.object(forKey: "sleep." + name) as? Int ?? otherwise
    }

    /// Whether the timer starts by itself when playback begins at night.
    static var auto: Bool {
        get { kept.bool(forKey: "sleep.auto") }
        set { kept.set(newValue, forKey: "sleep.auto") }
    }

    /// From when, in minutes of the day.
    static var from: Int {
        get { number("from", 22 * 60) }
        set { kept.set(newValue, forKey: "sleep.from") }
    }

    /// Until when, in minutes of the day; before `from` it is the next morning.
    static var until: Int {
        get { number("until", 6 * 60) }
        set { kept.set(newValue, forKey: "sleep.until") }
    }

    /// Whether the timer counts items, and not minutes.
    static var countsItems: Bool {
        get { kept.bool(forKey: "sleep.countsItems") }
        set { kept.set(newValue, forKey: "sleep.countsItems") }
    }

    static var minutes: Int {
        get { number("minutes", 30) }
        set { kept.set(newValue, forKey: "sleep.minutes") }
    }

    static var items: Int {
        get { number("items", 2) }
        set { kept.set(newValue, forKey: "sleep.items") }
    }

    /// Whether it is now between `from` and `until`.
    static func isNight() -> Bool {
        let now = Calendar.current.dateComponents([.hour, .minute], from: Date())
        return within((now.hour ?? 0) * 60 + (now.minute ?? 0), from: from, until: until)
    }

    /// Whether `now` lies from `from` up to `until`, which may be past midnight.
    static func within(_ now: Int, from: Int, until: Int) -> Bool {
        if from == until {
            return false
        }
        if from < until {
            return now >= from && now < until
        }
        return now >= from || now < until
    }
}

/// How copies for offline are fetched. Kept on this device only.
enum DownloadPrefs {
    private static let kept = UserDefaults.standard
    private static let watching: NWPathMonitor = {
        let monitor = NWPathMonitor()
        monitor.start(queue: DispatchQueue(label: "girens-network"))
        return monitor
    }()

    /// Has the network watched, so that `mayRun` can tell at once.
    static func start() {
        _ = watching
    }

    /// Whether downloads that start by themselves wait for a network that is
    /// not metered.
    static var wifiOnly: Bool {
        get { kept.bool(forKey: "downloads.wifiOnly") }
        set { kept.set(newValue, forKey: "downloads.wifiOnly") }
    }

    /// Whether what is kept from now on is fetched as a smaller copy.
    static var smaller: Bool {
        get { kept.bool(forKey: "downloads.smaller") }
        set { kept.set(newValue, forKey: "downloads.smaller") }
    }

    /// Whether a download may start by itself now.
    static func mayRun() -> Bool {
        if !wifiOnly {
            return true
        }
        let path = watching.currentPath
        return path.status == .satisfied && !path.isExpensive
    }
}
