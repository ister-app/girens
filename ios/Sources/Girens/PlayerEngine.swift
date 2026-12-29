import AVFoundation
import Foundation
import VideoToolbox

/// What plays on iOS: the player of the system, which the core speaks to in
/// the words of mpv (see `PagePlayer` in the bindings). It plays what the
/// system can: files in MP4 and lists of short files (HLS).
///
/// The core calls from its own thread and wants its answer at once, so what
/// it may ask for is kept beside the player and the player itself is only
/// touched on the main thread.
final class PlayerEngine: NSObject, PagePlayer, @unchecked Sendable {
    static let shared = PlayerEngine()

    /// What the interface shows the video of. Main thread only.
    let player = AVPlayer()
    /// Set by a check that plays where people are: no sound, whatever is asked.
    var silenced = false {
        didSet {
            // Without it the sound is back; the player mutes anew when asked.
            player.isMuted = silenced
        }
    }
    /// What the interface draws itself. Main thread only.
    let shown = Shown()

    /// What is on screen apart from the video. Changed on the main thread
    /// only.
    final class Shown: ObservableObject {
        /// The line of the subtitles for now.
        @Published var subtitle: String?
    }

    private struct Track {
        var type: String
        var id: Int64
        var title: String?
        var language: String?
    }

    /// What the core may ask for.
    private struct Known {
        var loaded = false
        var paused = true
        var time = 0.0
        var duration: Double?
        var speed = 1.0
        var volume = 100.0
        var muted = false
        var aspect: Double?
        var tracks: [Track] = []
    }

    private struct Cue {
        var from: Double
        var to: Double
        var text: String
    }

    private let lock = NSLock()
    private var known = Known()

    // The rest is for the main thread.
    private weak var bridge: Bridge?
    /// Counts what was loaded, so that what comes late for the last one is
    /// dropped.
    private var generation = 0
    private var loaded = false
    private var ended = false
    private var wantedPause = true
    /// Where what is loaded next starts, in seconds; told before it is loaded.
    private var startAt: Double = 0
    private var speed: Float = 1
    private var subtitleDelay = 0.0
    private var audio: [AVMediaSelectionOption] = []
    private var audioGroup: AVMediaSelectionGroup?
    /// Subtitles that were added beside the stream, by their id.
    private var added: [(id: Int64, title: String?, cues: [Cue])] = []
    private var selectedSubtitles: Int64?
    private var watching: [NSKeyValueObservation] = []
    private var notes: [NSObjectProtocol] = []
    private var ticking: Any?

    /// Has the core hear what the player does. Called once, when the core
    /// started, on the main thread.
    func connect(to bridge: Bridge) {
        self.bridge = bridge
        bridge.setPagePlayer(player: self)
        player.allowsExternalPlayback = true
        ticking = player.addPeriodicTimeObserver(
            forInterval: CMTime(seconds: 0.25, preferredTimescale: 600),
            queue: .main
        ) { [weak self] time in
            self?.tick(time.seconds)
        }
        watching.append(player.observe(\.timeControlStatus) { [weak self] player, _ in
            DispatchQueue.main.async { self?.statusChanged(player.timeControlStatus) }
        })
    }

    // MARK: What the core asks

    func set(name: String, value: PlayerValue) {
        change { known in
            switch (name, value) {
            case ("pause", .flag(let paused)): known.paused = paused
            case ("speed", .double(let speed)): known.speed = speed
            case ("volume", .double(let volume)): known.volume = volume
            case ("volume", .int(let volume)): known.volume = Double(volume)
            case ("mute", .flag(let muted)): known.muted = muted
            case ("playback-time", .double(let time)), ("time-pos", .double(let time)):
                if known.loaded { known.time = time }
            default: break
            }
        }
        DispatchQueue.main.async { self.apply(name, value) }
    }

    /// The video the system plays as it is, as the servers name it, with the
    /// most bits a colour and the largest picture (see `Plays::told` in the
    /// core). H.264 is decoded everywhere; the rest is asked.
    private static let playedVideo: String = {
        var formats = ["h264:8:4096x2304"]
        if VTIsHardwareDecodeSupported(kCMVideoCodecType_HEVC) {
            formats += ["hevc:10", "hdr10", "hlg"]
            // Dolby Vision with no other picture under it needs a screen for it.
            #if os(macOS)
            let dolby = AVPlayer.eligibleForHDRPlayback
            #else
            let dolby = AVPlayer.availableHDRModes.contains(.dolbyVision)
            #endif
            if dolby { formats.append("dovi") }
        }
        if VTIsHardwareDecodeSupported(kCMVideoCodecType_AV1) { formats.append("av1:10") }
        return formats.joined(separator: ",")
    }()

    func get(name: String) -> PlayerValue? {
        switch name {
        case "played-video": return .text(value: Self.playedVideo)
        case "played-sound": return .text(value: "aac,mp3,ac3,eac3,alac,flac,pcm,pcm_s16le,pcm_s24le")
        // A file in Matroska or MPEG-TS it does not open.
        case "played-containers": return .text(value: "mp4")
        default: break
        }
        let known = read()
        switch name {
        case "pause": return .flag(value: known.paused)
        case "time-pos", "playback-time": return known.loaded ? .double(value: known.time) : nil
        case "duration": return known.duration.map { .double(value: $0) }
        case "speed": return .double(value: known.speed)
        case "volume": return .double(value: known.volume)
        case "mute": return .flag(value: known.muted)
        case "video-params/aspect": return known.aspect.map { .double(value: $0) }
        case "track-list/count": return .int(value: Int64(known.tracks.count))
        default: break
        }
        // `track-list/<index>/<what>`
        let parts = name.split(separator: "/")
        guard parts.count == 3, parts[0] == "track-list", let index = Int(parts[1]),
              known.tracks.indices.contains(index) else {
            return nil
        }
        let track = known.tracks[index]
        switch parts[2] {
        case "type": return .text(value: track.type)
        case "id": return .int(value: track.id)
        case "title": return track.title.map { .text(value: $0) }
        case "lang": return track.language.map { .text(value: $0) }
        default: return nil
        }
    }

    func command(name: String, args: [String]) -> String? {
        switch name {
        case "loadfile":
            guard let first = args.first, let url = fileURL(first) ?? URL(string: first) else {
                return "no address to load"
            }
            change { known in
                known = Known(speed: known.speed, volume: known.volume, muted: known.muted)
                known.loaded = true
            }
            DispatchQueue.main.async { self.load(url) }
        case "stop":
            change { $0.loaded = false }
            DispatchQueue.main.async { self.stop() }
        case "sub-add":
            guard let first = args.first, let url = fileURL(first) ?? URL(string: first) else {
                return "no subtitles to add"
            }
            let select = args.count > 1 && args[1] == "select"
            let title = args.count > 2 ? args[2] : nil
            DispatchQueue.main.async { self.addSubtitles(url, select: select, title: title) }
        case "seek":
            // So many seconds from where it is: forward, or back when negative.
            guard let first = args.first, let seconds = Double(first) else {
                return "no time to seek by"
            }
            DispatchQueue.main.async {
                guard self.loaded else { return }
                var to = max(0, self.player.currentTime().seconds + seconds)
                if let length = self.player.currentItem?.duration.seconds, length.isFinite {
                    to = min(to, max(0, length - 1))
                }
                self.apply("time-pos", .double(value: to))
            }
        default:
            break
        }
        return nil
    }

    /// What to play at `url`. A copy on the device has no ending to its
    /// name to tell what it is, so that is read from how the file begins.
    private func asset(_ url: URL) -> AVURLAsset {
        // The copy of a stream is a folder with a list in it, which only
        // plays when a server hands it over.
        if url.isFileURL, url.pathExtension.lowercased() == "m3u8",
           let served = CopyServer.shared.address(of: url) {
            return AVURLAsset(url: served)
        }
        guard url.isFileURL, url.pathExtension.isEmpty,
              let file = try? FileHandle(forReadingFrom: url),
              let start = try? file.read(upToCount: 12), start.count >= 12 else {
            return AVURLAsset(url: url)
        }
        try? file.close()
        let bytes = [UInt8](start)
        let kind: String? = if bytes[4...7].elementsEqual("ftyp".utf8) {
            "video/mp4"
        } else if bytes.starts(with: "ID3".utf8) || (bytes[0] == 0xFF && bytes[1] & 0xE0 == 0xE0) {
            "audio/mpeg"
        } else if bytes.starts(with: "fLaC".utf8) {
            "audio/flac"
        } else if bytes.starts(with: "RIFF".utf8) {
            "audio/wav"
        } else if bytes[0] == 0x47 {
            "video/mp2t"
        } else {
            nil
        }
        guard let kind else { return AVURLAsset(url: url) }
        return AVURLAsset(url: url, options: [AVURLAssetOverrideMIMETypeKey: kind])
    }

    private func fileURL(_ path: String) -> URL? {
        path.hasPrefix("/") ? URL(fileURLWithPath: path) : nil
    }

    private func read() -> Known {
        lock.lock()
        defer { lock.unlock() }
        return known
    }

    private func change(_ work: (inout Known) -> Void) {
        lock.lock()
        work(&known)
        lock.unlock()
    }

    // MARK: On the main thread

    private func tell(_ told: PlayerTold) {
        bridge?.playerTold(told: told)
    }

    private func apply(_ name: String, _ value: PlayerValue) {
        switch (name, value) {
        case ("pause", .flag(let paused)):
            wantedPause = paused
            if paused {
                player.pause()
            } else if loaded {
                player.playImmediately(atRate: speed)
            }
        case ("playback-time", .double(let time)), ("time-pos", .double(let time)):
            guard loaded else { return }
            let of = generation
            ended = false
            player.seek(
                to: CMTime(seconds: time, preferredTimescale: 600),
                toleranceBefore: .zero,
                toleranceAfter: .zero
            ) { [weak self] finished in
                DispatchQueue.main.async {
                    guard let self, finished, of == self.generation, self.loaded else { return }
                    self.tell(.playbackRestart)
                }
            }
        case ("speed", .double(let wanted)):
            speed = Float(wanted)
            player.defaultRate = speed
            if player.timeControlStatus != .paused {
                player.rate = speed
            }
        case ("volume", .double(let volume)):
            player.volume = Float(min(1, max(0, volume / 100)))
        case ("volume", .int(let volume)):
            player.volume = Float(min(1, max(0, Double(volume) / 100)))
        case ("mute", .flag(let muted)):
            player.isMuted = muted || silenced
        case ("loop-file", .text(let loop)):
            player.actionAtItemEnd = loop == "inf" ? .none : .pause
        case ("sub-delay", .double(let delay)):
            subtitleDelay = delay
        case ("start", .text(let start)):
            // Seconds, or `none` for the beginning.
            startAt = max(0, Double(start) ?? 0)
        case ("aid", .int(let id)):
            selectAudio(id)
        case ("aid", .double(let id)):
            selectAudio(Int64(id))
        case ("sid", .int(let id)):
            selectedSubtitles = id
        case ("sid", .double(let id)):
            selectedSubtitles = Int64(id)
        case ("sid", _):
            // `no`: none.
            selectedSubtitles = nil
            shown.subtitle = nil
        default:
            break
        }
    }

    private func release() {
        for note in notes {
            NotificationCenter.default.removeObserver(note)
        }
        notes = []
        // The first watches the player itself.
        watching.removeSubrange(1...)
        audio = []
        audioGroup = nil
        added = []
        selectedSubtitles = nil
        shown.subtitle = nil
        player.replaceCurrentItem(with: nil)
    }

    /// What was last asked to play, also when it failed: for a check.
    private(set) var lastAsked: URL?

    private func load(_ url: URL) {
        lastAsked = url
        generation += 1
        let of = generation
        if loaded {
            release()
            tell(.endFile)
        }
        loaded = true
        ended = false
        wantedPause = true

        let item = AVPlayerItem(asset: asset(url))
        watching.append(item.observe(\.status) { [weak self] item, _ in
            DispatchQueue.main.async { self?.itemChanged(item, of: of) }
        })
        watching.append(item.observe(\.presentationSize) { [weak self] item, _ in
            let size = item.presentationSize
            guard size.height > 0 else { return }
            self?.change { $0.aspect = Double(size.width / size.height) }
        })
        let center = NotificationCenter.default
        notes.append(center.addObserver(
            forName: AVPlayerItem.didPlayToEndTimeNotification, object: item, queue: .main
        ) { [weak self] _ in
            guard let self, of == self.generation, self.loaded else { return }
            self.ended = true
            self.tell(.property(name: "eof-reached", value: .flag(value: true)))
        })
        notes.append(center.addObserver(
            forName: AVPlayerItem.failedToPlayToEndTimeNotification, object: item, queue: .main
        ) { [weak self] note in
            let error = note.userInfo?[AVPlayerItemFailedToPlayToEndTimeErrorKey] as? Error
            self?.failed(error?.localizedDescription ?? "playback broke off", of: of)
        })
        // Started where it is to play: the beginning is then not fetched first.
        if startAt > 0 {
            item.seek(
                to: CMTime(seconds: startAt, preferredTimescale: 600),
                toleranceBefore: .zero,
                toleranceAfter: .zero,
                completionHandler: nil
            )
        }
        player.replaceCurrentItem(with: item)
        // A server that has no stream to give can take minutes to say so,
        // and the player waits as long: that is no way to find out.
        DispatchQueue.main.asyncAfter(deadline: .now() + Self.patience) { [weak self, weak item] in
            guard let self, let item, item.status == .unknown else { return }
            self.failed("the server gave no stream within \(Int(Self.patience)) seconds", of: of)
        }
    }

    /// How long a stream may take to start, in seconds.
    private static let patience: TimeInterval = 30

    private func stop() {
        guard loaded else { return }
        generation += 1
        loaded = false
        release()
        tell(.endFile)
    }

    /// Why the last stream that failed did, with what the player logged.
    private(set) var lastFailure: String?

    private func failed(_ reason: String, of: Int) {
        guard of == generation, loaded else { return }
        let item = player.currentItem
        let logged = (item?.errorLog()?.events.suffix(3) ?? []).map {
            "\($0.errorStatusCode) \($0.errorDomain) \($0.errorComment ?? "")"
        }
        let under = ((item?.error as NSError?)?.userInfo[NSUnderlyingErrorKey] as? NSError)
            .map { " (\($0.domain) \($0.code) \($0.localizedDescription))" } ?? ""
        lastFailure = ([reason + under] + logged).joined(separator: " | ")
        NSLog("girens: playback failed: %@", lastFailure ?? "")
        loaded = false
        change { $0.loaded = false }
        release()
        tell(.failed(reason: reason))
    }

    private func itemChanged(_ item: AVPlayerItem, of: Int) {
        guard of == generation, loaded else { return }
        switch item.status {
        case .failed:
            failed(item.error?.localizedDescription ?? "cannot be played", of: of)
        case .readyToPlay:
            let duration = item.duration.seconds
            // The core asks where it started, before it is told the time.
            let time = item.currentTime().seconds
            change {
                $0.duration = duration.isFinite ? duration : nil
                if time.isFinite { $0.time = time }
            }
            Task { @MainActor in
                let group = try? await item.asset.loadMediaSelectionGroup(for: .audible)
                guard of == self.generation, self.loaded else { return }
                self.audioGroup = group
                self.audio = group?.options ?? []
                self.tracksChanged()
                self.tell(.playbackRestart)
            }
        default:
            break
        }
    }

    /// Tells the core which tracks there are now.
    private func tracksChanged() {
        var tracks: [Track] = []
        for (index, option) in audio.enumerated() {
            tracks.append(Track(
                type: "audio",
                id: Int64(index + 1),
                title: option.displayName,
                language: option.extendedLanguageTag
            ))
        }
        for subtitles in added {
            tracks.append(Track(type: "sub", id: subtitles.id, title: subtitles.title, language: nil))
        }
        change { $0.tracks = tracks }
        tell(.property(name: "track-list/count", value: .int(value: Int64(tracks.count))))
    }

    private func selectAudio(_ id: Int64) {
        guard let group = audioGroup, audio.indices.contains(Int(id) - 1) else { return }
        player.currentItem?.select(audio[Int(id) - 1], in: group)
    }

    private func statusChanged(_ status: AVPlayer.TimeControlStatus) {
        guard loaded else { return }
        switch status {
        case .paused:
            // At the end the player stops by itself, which is no pause.
            guard !ended else { return }
            change { $0.paused = true }
            tell(.property(name: "pause", value: .flag(value: true)))
        case .playing:
            change { $0.paused = false }
            tell(.property(name: "pause", value: .flag(value: false)))
        default:
            break
        }
    }

    private func tick(_ time: Double) {
        guard loaded, time.isFinite else { return }
        change { $0.time = time }
        tell(.property(name: "time-pos", value: .double(value: time)))
        guard let selected = selectedSubtitles,
              let subtitles = added.first(where: { $0.id == selected }) else {
            return
        }
        let at = time - subtitleDelay
        let line = subtitles.cues.first { $0.from <= at && at < $0.to }?.text
        if shown.subtitle != line {
            shown.subtitle = line
        }
    }

    // MARK: Subtitles beside the stream

    private func addSubtitles(_ url: URL, select: Bool, title: String?) {
        let of = generation
        Task { @MainActor in
            do {
                let (data, _) = try await URLSession.shared.data(from: url)
                guard of == self.generation, self.loaded else { return }
                let text = String(decoding: data, as: UTF8.self)
                let id = Int64(1000 + self.added.count)
                self.added.append((id: id, title: title, cues: Self.cues(in: text)))
                if select {
                    self.selectedSubtitles = id
                }
                self.tracksChanged()
            } catch {
                NSLog("Could not load subtitles: %@", String(describing: error))
            }
        }
    }

    /// `00:01:02.500` or `01:02,500` as seconds.
    private static func seconds(_ stamp: Substring) -> Double {
        stamp.replacingOccurrences(of: ",", with: ".")
            .split(separator: ":")
            .reduce(0) { $0 * 60 + (Double($1) ?? 0) }
    }

    /// The lines of subtitles in SubRip or WebVTT, with when they show.
    private static func cues(in text: String) -> [Cue] {
        var cues: [Cue] = []
        var open: Cue?
        func close() {
            if var cue = open {
                cue.text = cue.text.trimmingCharacters(in: .whitespacesAndNewlines)
                if !cue.text.isEmpty {
                    cues.append(cue)
                }
            }
            open = nil
        }
        let lines = text.replacingOccurrences(of: "\r", with: "").split(
            separator: "\n", omittingEmptySubsequences: false
        )
        for line in lines {
            if let arrow = line.range(of: "-->") {
                close()
                let from = line[..<arrow.lowerBound].trimmingCharacters(in: .whitespaces)
                // What follows the end is where WebVTT places the line.
                let to = line[arrow.upperBound...].trimmingCharacters(in: .whitespaces)
                    .split(separator: " ").first ?? ""
                open = Cue(from: seconds(Substring(from)), to: seconds(to), text: "")
            } else if line.isEmpty {
                close()
            } else if let before = open?.text {
                // Without what styles the line: `<i>`, `{\an8}`.
                let plain = line.replacingOccurrences(
                    of: "<[^>]*>|\\{[^}]*\\}", with: "", options: .regularExpression
                )
                open?.text = before.isEmpty ? plain : before + "\n" + plain
            }
        }
        close()
        return cues.sorted { $0.from < $1.from }
    }
}
