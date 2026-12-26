#if CORE
import AVFoundation
import Foundation
import MediaPlayer
import WatchLink

/// What the core plays on the watch: the player of the system, which the
/// core speaks to in the words of mpv (see `PagePlayer` in the bindings),
/// as on the iPhone (`PlayerEngine` there). Sound only.
///
/// The core calls from its own thread and wants its answer at once, so what
/// it may ask for is kept beside the player and the player itself is only
/// touched on the main thread.
final class WatchEngine: NSObject, PagePlayer, @unchecked Sendable {
    static let shared = WatchEngine()

    private struct Known {
        var loaded = false
        var paused = true
        var time = 0.0
        var duration: Double?
        var speed = 1.0
        var volume = 100.0
        var muted = false
    }

    private let lock = NSLock()
    private var known = Known()

    // The rest is for the main thread.
    private let player = AVPlayer()
    private weak var bridge: Bridge?
    /// Counts what was loaded, so that what comes late for the last one is
    /// dropped.
    private var generation = 0
    private var loaded = false
    private var ended = false
    private var watching: [NSKeyValueObservation] = []
    private var notes: [NSObjectProtocol] = []
    private var ticking: Any?
    /// Why what was asked for does not play.
    var failed: ((String) -> Void)?
    /// How loud the watch plays, of 100: its own, whatever the core asks.
    var volume = UserDefaults.standard.object(forKey: "volume") as? Int ?? 100 {
        didSet { player.volume = Float(min(100, max(0, volume))) / 100 }
    }

    /// Has the core hear what the player does. Called once, when the core
    /// started, on the main thread.
    func connect(to bridge: Bridge) {
        self.bridge = bridge
        bridge.setPagePlayer(player: self)
        player.volume = Float(min(100, max(0, volume))) / 100
        ticking = player.addPeriodicTimeObserver(
            forInterval: CMTime(seconds: 0.5, preferredTimescale: 600),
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

    func get(name: String) -> PlayerValue? {
        let known = read()
        switch name {
        case "pause": return .flag(value: known.paused)
        case "time-pos", "playback-time": return known.loaded ? .double(value: known.time) : nil
        case "duration": return known.duration.map { .double(value: $0) }
        case "speed": return .double(value: known.speed)
        case "volume": return .double(value: known.volume)
        case "mute": return .flag(value: known.muted)
        case "track-list/count": return .int(value: 0)
        default: return nil
        }
    }

    func command(name: String, args: [String]) -> String? {
        switch name {
        case "loadfile":
            guard let first = args.first,
                  let url = first.hasPrefix("/") ? URL(fileURLWithPath: first) : URL(string: first) else {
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

    /// Has the sound go to the headphones or the speaker the user chose;
    /// the system asks which when there is none.
    private func activate(_ then: @escaping () -> Void) {
        let session = AVAudioSession.sharedInstance()
        do {
            try session.setCategory(.playback, mode: .default, policy: .longFormAudio, options: [])
        } catch {
            NSLog("girens: stream: %@", String(describing: error))
        }
        session.activate(options: []) { [weak self] active, error in
            DispatchQueue.main.async {
                guard let self else { return }
                guard active else {
                    NSLog("girens: stream: nowhere to play: %@", String(describing: error))
                    // Nothing to listen with was chosen: it waits, paused.
                    self.change { $0.paused = true }
                    self.tell(.property(name: "pause", value: .flag(value: true)))
                    return
                }
                then()
            }
        }
    }

    private func apply(_ name: String, _ value: PlayerValue) {
        switch (name, value) {
        case ("pause", .flag(let paused)):
            if paused {
                player.pause()
            } else if loaded {
                let of = generation
                activate {
                    guard of == self.generation, self.loaded, !self.read().paused else { return }
                    self.player.playImmediately(atRate: 1)
                }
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
        case ("mute", .flag(let muted)):
            player.isMuted = muted
        default:
            break
        }
    }

    /// What to play at `url`. A copy on the watch has no ending to its
    /// name to tell what it is, so that is read from how the file begins.
    private func asset(_ url: URL) -> AVURLAsset {
        guard url.isFileURL, url.pathExtension.isEmpty,
              let file = try? FileHandle(forReadingFrom: url),
              let start = try? file.read(upToCount: 12), start.count >= 12 else {
            return AVURLAsset(url: url)
        }
        try? file.close()
        let bytes = [UInt8](start)
        let kind: String?
        if bytes[4...7].elementsEqual("ftyp".utf8) {
            kind = "audio/mp4"
        } else if bytes.starts(with: "ID3".utf8) || (bytes[0] == 0xFF && bytes[1] & 0xE0 == 0xE0) {
            kind = "audio/mpeg"
        } else if bytes.starts(with: "fLaC".utf8) {
            kind = "audio/flac"
        } else if bytes.starts(with: "RIFF".utf8) {
            kind = "audio/wav"
        } else {
            kind = nil
        }
        guard let kind else { return AVURLAsset(url: url) }
        return AVURLAsset(url: url, options: [AVURLAssetOverrideMIMETypeKey: kind])
    }

    private func release() {
        for note in notes {
            NotificationCenter.default.removeObserver(note)
        }
        notes = []
        // The first watches the player itself.
        watching.removeSubrange(1...)
        player.replaceCurrentItem(with: nil)
    }

    private func load(_ url: URL) {
        generation += 1
        let of = generation
        if loaded {
            release()
            tell(.endFile)
        }
        loaded = true
        ended = false

        let item = AVPlayerItem(asset: asset(url))
        watching.append(item.observe(\.status) { [weak self] item, _ in
            DispatchQueue.main.async { self?.itemChanged(item, of: of) }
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
        player.replaceCurrentItem(with: item)
        // A server that has no stream to give can take minutes to say so,
        // and the player waits as long: that is no way to find out.
        DispatchQueue.main.asyncAfter(deadline: .now() + 30) { [weak self, weak item] in
            guard let self, let item, item.status == .unknown else { return }
            self.failed("the server gave no stream within 30 seconds", of: of)
        }
    }

    private func stop() {
        guard loaded else { return }
        generation += 1
        loaded = false
        release()
        tell(.endFile)
    }

    private func failed(_ reason: String, of: Int) {
        guard of == generation, loaded else { return }
        NSLog("girens: stream: failed: %@", reason)
        loaded = false
        change { $0.loaded = false }
        release()
        tell(.failed(reason: reason))
        failed?(reason)
    }

    private func itemChanged(_ item: AVPlayerItem, of: Int) {
        guard of == generation, loaded else { return }
        switch item.status {
        case .failed:
            failed(item.error?.localizedDescription ?? "cannot be played", of: of)
        case .readyToPlay:
            let duration = item.duration.seconds
            change { $0.duration = duration.isFinite ? duration : nil }
            tell(.property(name: "track-list/count", value: .int(value: 0)))
            tell(.playbackRestart)
        default:
            break
        }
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
    }
}

/// What the core plays, as the pages of the watch know a player: they
/// show it as they show what the watch carries.
@MainActor
final class StreamPlayer: OwnPlayer {
    static let shared = StreamPlayer()

    private(set) var playing: OwnPlaying?
    var changed: (() -> Void)?
    var heard: ((Carried, Int64, Bool) -> Void)?
    var failed: ((String) -> Void)? {
        didSet {
            let failed = failed
            WatchEngine.shared.failed = { text in failed?(text) }
        }
    }
    var volume: Int {
        get { WatchEngine.shared.volume }
        set {
            WatchEngine.shared.volume = newValue
            changed?()
        }
    }
    var bridge: Bridge?
    private var reading = false
    private var again = false
    private var ticking: Timer?
    /// The group whose picture was looked for last.
    private var pictured: String?
    private var commands = false

    /// The core says its player changed, or a second went by.
    func look() {
        guard let bridge else { return }
        guard !reading else {
            again = true
            return
        }
        reading = true
        Task {
            let state = try? await bridge.playerState()
            if let current = state?.current {
                await self.picture(of: current, from: bridge)
            }
            self.reading = false
            self.take(state)
            if self.again {
                self.again = false
                self.look()
            }
        }
    }

    /// Has the picture of what plays where the pages look for it: with
    /// those of what the watch carries.
    private func picture(of item: Item, from bridge: Bridge) async {
        let group = WatchBrowse.group(of: item).id
        guard group != pictured else { return }
        pictured = group
        guard !Trunk.hasCover(of: group), let picture = item.cover,
              let file = try? await bridge.cover(item: item.id, picture: picture, width: 160, height: 160),
              let data = try? Data(contentsOf: URL(fileURLWithPath: file)) else { return }
        Trunk.keep(cover: data, of: group)
    }

    /// Tells the system what plays, for its own page of what is playing
    /// and for the buttons of headphones.
    private func show() {
        guard let playing else { return }
        let piece = playing.piece
        MPNowPlayingInfoCenter.default().nowPlayingInfo = [
            MPMediaItemPropertyTitle: piece.title,
            MPMediaItemPropertyArtist: piece.subtitle ?? "",
            MPMediaItemPropertyAlbumTitle: piece.groupTitle,
            MPMediaItemPropertyPlaybackDuration: Double(piece.durationMs) / 1000,
            MPNowPlayingInfoPropertyElapsedPlaybackTime: Double(playing.positionMs) / 1000,
            MPNowPlayingInfoPropertyPlaybackRate: playing.paused || playing.loading ? 0.0 : 1.0,
        ]
        guard !commands else { return }
        commands = true
        let centre = MPRemoteCommandCenter.shared()
        centre.playCommand.addTarget { [weak self] _ in
            Task { @MainActor in self?.resume() }
            return .success
        }
        centre.pauseCommand.addTarget { [weak self] _ in
            Task { @MainActor in self?.pause() }
            return .success
        }
        centre.togglePlayPauseCommand.addTarget { [weak self] _ in
            Task { @MainActor in
                guard let self, let playing = self.playing else { return }
                if playing.paused {
                    self.resume()
                } else {
                    self.pause()
                }
            }
            return .success
        }
        centre.nextTrackCommand.addTarget { [weak self] _ in
            Task { @MainActor in
                guard let self, self.playing != nil else { return }
                self.next()
            }
            return .success
        }
        centre.previousTrackCommand.addTarget { [weak self] _ in
            Task { @MainActor in
                guard let self, self.playing != nil else { return }
                self.previous()
            }
            return .success
        }
    }

    private func take(_ state: PlayerState?) {
        var now: OwnPlaying?
        if let state, state.current != nil, !state.queue.isEmpty {
            let queue = state.queue.enumerated().map { index, item -> Carried in
                let group = WatchBrowse.group(of: item)
                return WatchBrowse.carried(
                    item, group: group.id, title: group.title, index: index, ending: "", bytes: 0, durationMs: nil
                )
            }
            now = OwnPlaying(
                queue: queue, index: min(Int(state.queueIndex), queue.count - 1),
                positionMs: Int64(state.positionMs), paused: state.paused
            )
            if let sought, let told = now {
                // Until the player is where it was sent, that place shows.
                let arrived = told.positionMs >= sought.positionMs - 3000
                    && told.positionMs <= sought.positionMs + Int64(Date().timeIntervalSince(sought.at) * 1000) + 3000
                if arrived || told.piece.id != sought.piece || Date().timeIntervalSince(sought.at) > 15 {
                    self.sought = nil
                } else {
                    now?.positionMs = sought.positionMs
                    now?.loading = true
                }
            }
        } else {
            sought = nil
        }
        if now != playing {
            let shown = now?.piece.id != playing?.piece.id || now?.paused != playing?.paused
                || now?.loading != playing?.loading
            playing = now
            changed?()
            if shown {
                show()
            }
        }
        // While it plays, where it is is looked at every second.
        // And while it is on its way to a place, to see it arrive.
        if let now, !now.paused || sought != nil {
            if ticking == nil {
                ticking = Timer.scheduledTimer(withTimeInterval: 1, repeats: true) { [weak self] _ in
                    Task { @MainActor in self?.look() }
                }
            }
        } else {
            ticking?.invalidate()
            ticking = nil
        }
    }

    private func ask(_ work: @escaping (Bridge) async throws -> Void) {
        guard let bridge else { return }
        Task {
            do {
                try await work(bridge)
            } catch {
                NSLog("girens: stream: %@", String(describing: error))
            }
            self.look()
        }
    }

    /// Files are for the other player.
    func play(_ queue: [Carried], at index: Int, file: @escaping (Carried) -> URL?) {}

    func resume() {
        guard playing?.paused == true else { return }
        ask { try await $0.playPause() }
    }

    func pause() {
        guard playing?.paused == false else { return }
        ask { try await $0.playPause() }
    }

    /// Where the player was sent and has not told to be yet.
    private var sought: (piece: String, positionMs: Int64, at: Date)?

    func seek(to positionMs: Int64) {
        guard var now = playing else { return }
        // It shows there at once: the player has to fetch that place first.
        let to = max(0, now.piece.durationMs > 0 ? min(positionMs, now.piece.durationMs) : positionMs)
        sought = (now.piece.id, to, Date())
        now.positionMs = to
        now.loading = true
        playing = now
        changed?()
        show()
        ask { try await $0.seekTo(positionMs: UInt64(to)) }
    }

    func skip(to index: Int) {
        guard let playing, playing.queue.indices.contains(index) else { return }
        ask { try await $0.playIndex(index: UInt32(index)) }
    }

    func stop() {
        guard playing != nil else { return }
        ask { try await $0.stop() }
    }
}

/// The two players of a watch that has the core as one: the one for the
/// files the watch carries, and the one for what the server sends.
@MainActor
final class BothPlayers: OwnPlayer {
    private let files: OwnPlayer
    private let stream: StreamPlayer
    var changed: (() -> Void)?
    var heard: ((Carried, Int64, Bool) -> Void)?
    var failed: ((String) -> Void)?
    /// A file was asked for last, not something of the server.
    private var filesLast = false
    private var streamed = false

    init(files: OwnPlayer, stream: StreamPlayer) {
        self.files = files
        self.stream = stream
        files.changed = { [weak self] in self?.changed?() }
        files.heard = { [weak self] piece, position, ended in self?.heard?(piece, position, ended) }
        files.failed = { [weak self] text in self?.failed?(text) }
        stream.failed = { [weak self] text in self?.failed?(text) }
        stream.changed = { [weak self] in
            guard let self else { return }
            let streams = self.stream.playing != nil
            if streams, !self.streamed {
                // Something of the server started: that is the last asked for.
                self.filesLast = false
            }
            self.streamed = streams
            // One at a time: what was asked for last.
            if streams, self.files.playing != nil {
                if self.filesLast {
                    self.stream.stop()
                } else {
                    self.files.stop()
                }
            }
            self.changed?()
        }
    }

    private var streams: Bool { stream.playing != nil && !(filesLast && files.playing != nil) }

    private var active: OwnPlayer { streams ? stream : files }

    var playing: OwnPlaying? { streams ? stream.playing : files.playing }

    var volume: Int {
        get { files.volume }
        set {
            files.volume = newValue
            stream.volume = newValue
        }
    }

    func play(_ queue: [Carried], at index: Int, file: @escaping (Carried) -> URL?) {
        filesLast = true
        stream.stop()
        files.play(queue, at: index, file: file)
    }

    func resume() { active.resume() }
    func pause() { active.pause() }
    func seek(to positionMs: Int64) { active.seek(to: positionMs) }
    func skip(to index: Int) { active.skip(to: index) }
    func stop() { active.stop() }
}
#endif
