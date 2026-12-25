import AVFoundation
import MediaPlayer
import SwiftUI
import WatchLink

// What the watch carries and plays by itself, with the iPhone out of
// reach: the files the iPhone sent along (`WatchCarrier` there), a note of
// what they are, and a player for them.

/// The files the watch carries, and what is known of them.
final class Trunk {
    /// Where the files are. Not in a place the system empties by itself.
    static let folder: URL = {
        let folder = FileManager.default.urls(for: .documentDirectory, in: .userDomainMask)[0]
            .appendingPathComponent("carried", isDirectory: true)
        try? FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        // The iPhone has them too: no need for a copy in a backup.
        var values = URLResourceValues()
        values.isExcludedFromBackup = true
        var marked = folder
        try? marked.setResourceValues(values)
        return folder
    }()

    private static let list = folder.appendingPathComponent("luggage.json")

    /// What is on the disk; nothing where that is made up.
    private let kept: Bool
    private(set) var luggage: Luggage

    /// What the watch carries, as it was written down.
    init() {
        kept = true
        luggage = (try? Data(contentsOf: Self.list)).flatMap { try? JSONDecoder().decode(Luggage.self, from: $0) }
            ?? Luggage()
    }

    /// Made-up luggage, of which there are no files.
    init(madeUp luggage: Luggage) {
        kept = false
        self.luggage = luggage
    }

    func change(_ change: (inout Luggage) -> Void) {
        let before = luggage
        change(&luggage)
        guard kept, luggage != before, let data = try? JSONEncoder().encode(luggage) else { return }
        try? data.write(to: Self.list, options: .atomic)
    }

    /// The file of a piece; `nil` when it is not there any more.
    func file(of piece: Carried) -> URL? {
        let file = Self.folder.appendingPathComponent(piece.file)
        return !kept || FileManager.default.fileExists(atPath: file.path) ? file : nil
    }

    /// A piece came, with the picture of its group.
    func take(_ piece: Carried, cover: Data?) {
        var old: String?
        change { old = $0.add(piece) }
        if let old {
            try? FileManager.default.removeItem(at: Self.folder.appendingPathComponent(old))
        }
        if let cover, kept {
            try? cover.write(to: Self.cover(of: piece.group), options: .atomic)
        }
    }

    func remove(group: String) {
        var gone: [String] = []
        change { gone = $0.remove(group: group) }
        guard kept else { return }
        for file in gone {
            try? FileManager.default.removeItem(at: Self.folder.appendingPathComponent(file))
        }
        try? FileManager.default.removeItem(at: Self.cover(of: group))
    }

    private static func cover(of group: String) -> URL {
        let name = String(group.map { $0.isLetter || $0.isNumber || $0 == "-" ? $0 : "_" })
        return folder.appendingPathComponent("cover-\(name).jpg")
    }

    /// Keeps the picture of a group the watch plays without carrying it,
    /// where it has none of it.
    static func keep(cover: Data, of group: String) {
        let file = Self.cover(of: group)
        if !FileManager.default.fileExists(atPath: file.path) {
            try? cover.write(to: file, options: .atomic)
        }
    }

    static func hasCover(of group: String) -> Bool {
        FileManager.default.fileExists(atPath: Self.cover(of: group).path)
    }

    func cover(of group: String) -> UIImage? {
        kept ? UIImage(contentsOfFile: Self.cover(of: group).path) : nil
    }

    /// Puts a file that came from the iPhone where the watch keeps them.
    /// Called while the system still has the file: it takes it back after.
    static func keep(_ file: URL, as piece: Carried, linked: Bool = false) -> Bool {
        let target = folder.appendingPathComponent(piece.file)
        try? FileManager.default.removeItem(at: target)
        do {
            if linked {
                // The same file under a second name: it takes no room twice.
                try FileManager.default.linkItem(at: file, to: target)
            } else {
                try FileManager.default.moveItem(at: file, to: target)
            }
            return true
        } catch {
            NSLog("girens: trunk: %@ was not kept: %@", piece.file, String(describing: error))
            return false
        }
    }
}

/// What the watch plays of what it carries.
struct OwnPlaying: Equatable {
    var queue: [Carried]
    var index: Int
    var positionMs: Int64
    var paused: Bool
    var loading = false

    var piece: Carried { queue[index] }
}

/// A player for what the watch carries.
@MainActor
protocol OwnPlayer: AnyObject {
    /// What plays; `nil` when nothing does.
    var playing: OwnPlaying? { get }
    /// What plays changed, or where it is was just read.
    var changed: (() -> Void)? { get set }
    /// The user is at `positionMs` in a piece, or heard it to the end.
    var heard: ((Carried, Int64, Bool) -> Void)? { get set }
    /// It could not be played; why, for the user.
    var failed: ((String) -> Void)? { get set }
    /// How loud it plays, from 0 to 100, within what the watch is set to.
    var volume: Int { get set }

    /// Plays `queue` from the piece at `index`, each from where `file` has it.
    func play(_ queue: [Carried], at index: Int, file: @escaping (Carried) -> URL?)
    func resume()
    func pause()
    func seek(to positionMs: Int64)
    func skip(to index: Int)
    func stop()
}

extension OwnPlayer {
    func next() {
        guard let playing, playing.index + 1 < playing.queue.count else { return }
        skip(to: playing.index + 1)
    }

    /// Back to the start of the piece, or to the one before it when it had
    /// only just started.
    func previous() {
        guard let playing else { return }
        if playing.positionMs > 3000 || playing.index == 0 {
            seek(to: 0)
        } else {
            skip(to: playing.index - 1)
        }
    }
}

/// The player of the watch: the sound goes to what the user listens with.
@MainActor
final class SoundPlayer: NSObject, OwnPlayer {
    private(set) var playing: OwnPlaying?
    var changed: (() -> Void)?
    var heard: ((Carried, Int64, Bool) -> Void)?
    var failed: ((String) -> Void)?

    private let player = AVPlayer()
    var volume = UserDefaults.standard.object(forKey: "volume") as? Int ?? 100 {
        didSet {
            volume = min(max(0, volume), 100)
            player.volume = Float(volume) / 100
            UserDefaults.standard.set(volume, forKey: "volume")
            changed?()
        }
    }
    private var file: ((Carried) -> URL?)?
    private var ticking: Any?
    private var ended: NSObjectProtocol?
    private var broke: NSObjectProtocol?
    private var commands = false
    private var status: NSKeyValueObservation?
    private var interrupted: NSObjectProtocol?
    /// When how far the user is was noted last.
    private var noted = Date.distantPast

    func play(_ queue: [Carried], at index: Int, file: @escaping (Carried) -> URL?) {
        guard queue.indices.contains(index) else { return }
        note()
        self.file = file
        playing = OwnPlaying(queue: queue, index: index, positionMs: 0, paused: false, loading: true)
        start(from: queue[index].resumes ? queue[index].positionMs : 0)
    }

    /// Opens the piece that is to play, and plays it once the sound has
    /// somewhere to go.
    private func start(from positionMs: Int64) {
        guard var now = playing else { return }
        guard let url = file?(now.piece) else {
            failed?(L("watch_no_file"))
            // The others may still be there.
            if now.index + 1 < now.queue.count {
                now.index += 1
                playing = now
                start(from: 0)
            } else {
                stop()
            }
            return
        }
        // Not right at the end: that would be over before it began.
        let from = positionMs < now.piece.durationMs - 5000 ? positionMs : 0
        now.positionMs = from
        now.loading = true
        playing = now
        watch()
        let item = AVPlayerItem(url: url)
        player.volume = Float(volume) / 100
        player.replaceCurrentItem(with: item)
        if from > 0 {
            player.seek(to: CMTime(value: from, timescale: 1000), toleranceBefore: .zero, toleranceAfter: .zero)
        }
        observe(item)
        show()
        changed?()
        let piece = now.piece
        activate { [weak self] in
            guard let self, self.playing?.piece == piece, self.playing?.paused == false else { return }
            self.player.play()
        }
    }

    /// Has the sound go to the headphones or the speaker the user chose;
    /// the system asks which when there is none.
    private func activate(_ then: @escaping () -> Void) {
        let session = AVAudioSession.sharedInstance()
        do {
            try session.setCategory(.playback, mode: .default, policy: .longFormAudio, options: [])
        } catch {
            NSLog("girens: sound: %@", String(describing: error))
        }
        session.activate(options: []) { [weak self] active, error in
            Task { @MainActor in
                guard active else {
                    NSLog("girens: sound: nowhere to play: %@", String(describing: error))
                    // Nothing to listen with was chosen: it waits, paused.
                    self?.playing?.paused = true
                    self?.playing?.loading = false
                    self?.changed?()
                    return
                }
                then()
            }
        }
    }

    private func observe(_ item: AVPlayerItem) {
        if let ended {
            NotificationCenter.default.removeObserver(ended)
        }
        if let broke {
            NotificationCenter.default.removeObserver(broke)
        }
        ended = NotificationCenter.default.addObserver(
            forName: AVPlayerItem.didPlayToEndTimeNotification, object: item, queue: .main
        ) { [weak self] _ in
            Task { @MainActor in self?.finished() }
        }
        broke = NotificationCenter.default.addObserver(
            forName: AVPlayerItem.failedToPlayToEndTimeNotification, object: item, queue: .main
        ) { [weak self] note in
            let error = note.userInfo?[AVPlayerItemFailedToPlayToEndTimeErrorKey] as? Error
            Task { @MainActor in
                self?.failed?(error?.localizedDescription ?? L("watch_no_file"))
                self?.stop()
            }
        }
    }

    /// Follows the player: where it is, and whether it plays.
    private func watch() {
        guard ticking == nil else { return }
        ticking = player.addPeriodicTimeObserver(
            forInterval: CMTime(value: 1, timescale: 1), queue: .main
        ) { [weak self] time in
            Task { @MainActor in self?.tick(time) }
        }
        guard !commands else { return }
        commands = true
        // The system stops the sound too: for a call, or when the headphones
        // are taken off. The pages then show it as paused.
        status = player.observe(\.timeControlStatus) { [weak self] player, _ in
            let stopped = player.timeControlStatus == .paused
            Task { @MainActor in
                guard stopped, let self else { return }
                self.stoppedBySystem()
            }
        }
        interrupted = NotificationCenter.default.addObserver(
            forName: AVAudioSession.interruptionNotification, object: nil, queue: .main
        ) { [weak self] note in
            let kind = (note.userInfo?[AVAudioSessionInterruptionTypeKey] as? UInt).flatMap(AVAudioSession.InterruptionType.init)
            let options = AVAudioSession.InterruptionOptions(
                rawValue: note.userInfo?[AVAudioSessionInterruptionOptionKey] as? UInt ?? 0
            )
            Task { @MainActor in
                guard let self else { return }
                if kind == .began {
                    self.wasPlaying = self.playing?.paused == false
                    self.stoppedBySystem()
                } else if kind == .ended, self.wasPlaying, options.contains(.shouldResume) {
                    self.wasPlaying = false
                    self.resume()
                }
            }
        }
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
                if self?.playing?.paused == true {
                    self?.resume()
                } else {
                    self?.pause()
                }
            }
            return .success
        }
        centre.nextTrackCommand.addTarget { [weak self] _ in
            Task { @MainActor in self?.next() }
            return .success
        }
        centre.previousTrackCommand.addTarget { [weak self] _ in
            Task { @MainActor in self?.previous() }
            return .success
        }
        centre.changePlaybackPositionCommand.addTarget { [weak self] event in
            guard let event = event as? MPChangePlaybackPositionCommandEvent else { return .commandFailed }
            let to = Int64(event.positionTime * 1000)
            Task { @MainActor in self?.seek(to: to) }
            return .success
        }
    }

    /// Whether it played when something else took the sound.
    private var wasPlaying = false

    /// The player stands still without the user having asked for it.
    private func stoppedBySystem() {
        guard let now = playing, !now.paused, !now.loading, player.timeControlStatus == .paused,
              // Not at the end of a piece: there the next one follows.
              now.positionMs < now.piece.durationMs - 2000 else { return }
        playing?.paused = true
        note()
        show()
        changed?()
    }

    private func tick(_ time: CMTime) {
        guard var now = playing, time.isNumeric else { return }
        let position = Int64(time.seconds * 1000)
        let started = now.loading && player.timeControlStatus == .playing
        if started {
            now.loading = false
        }
        // While it loads the player is still where the piece before it was.
        if !now.loading {
            now.positionMs = position
        }
        guard now != playing else { return }
        playing = now
        if started {
            show()
        }
        changed?()
        if Date().timeIntervalSince(noted) > 15 {
            note()
        }
    }

    /// Notes how far the user is in what plays.
    private func note(ended: Bool = false) {
        guard let playing else { return }
        noted = Date()
        heard?(playing.piece, playing.positionMs, ended)
    }

    private func finished() {
        guard var now = playing else { return }
        now.positionMs = now.piece.durationMs
        playing = now
        note(ended: true)
        if now.index + 1 < now.queue.count {
            now.index += 1
            now.positionMs = 0
            now.paused = false
            playing = now
            start(from: now.piece.resumes ? now.piece.positionMs : 0)
        } else {
            stop()
        }
    }

    func resume() {
        guard playing != nil else { return }
        playing?.paused = false
        changed?()
        activate { [weak self] in
            guard let self, self.playing?.paused == false else { return }
            self.player.play()
            self.show()
        }
    }

    func pause() {
        guard playing != nil else { return }
        player.pause()
        playing?.paused = true
        note()
        show()
        changed?()
    }

    func seek(to positionMs: Int64) {
        guard var now = playing else { return }
        now.positionMs = min(max(0, positionMs), now.piece.durationMs)
        playing = now
        player.seek(to: CMTime(value: now.positionMs, timescale: 1000), toleranceBefore: .zero, toleranceAfter: .zero)
        note()
        show()
        changed?()
    }

    func skip(to index: Int) {
        guard var now = playing, now.queue.indices.contains(index) else { return }
        note()
        now.index = index
        now.paused = false
        playing = now
        start(from: now.piece.resumes ? now.piece.positionMs : 0)
    }

    func stop() {
        note()
        player.pause()
        player.replaceCurrentItem(with: nil)
        playing = nil
        MPNowPlayingInfoCenter.default().nowPlayingInfo = nil
        try? AVAudioSession.sharedInstance().setActive(false, options: .notifyOthersOnDeactivation)
        changed?()
    }

    /// Tells the system what plays, for the page of the watch that shows it.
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
    }
}

/// A player that plays nothing, for the pages on a made-up phone: it says
/// what a real one would.
@MainActor
final class MadeUpPlayer: OwnPlayer {
    private(set) var playing: OwnPlaying?
    var volume = 60 { didSet { changed?() } }
    var changed: (() -> Void)?
    var heard: ((Carried, Int64, Bool) -> Void)?
    var failed: ((String) -> Void)?

    func play(_ queue: [Carried], at index: Int, file: @escaping (Carried) -> URL?) {
        guard queue.indices.contains(index) else { return }
        let piece = queue[index]
        playing = OwnPlaying(queue: queue, index: index, positionMs: piece.resumes ? piece.positionMs : 0, paused: false)
        changed?()
    }

    func resume() {
        playing?.paused = false
        changed?()
    }

    func pause() {
        playing?.paused = true
        if let playing {
            heard?(playing.piece, playing.positionMs, false)
        }
        changed?()
    }

    func seek(to positionMs: Int64) {
        guard let playing else { return }
        self.playing?.positionMs = min(max(0, positionMs), playing.piece.durationMs)
        changed?()
    }

    func skip(to index: Int) {
        guard let playing, playing.queue.indices.contains(index) else { return }
        self.playing?.index = index
        self.playing?.positionMs = 0
        self.playing?.paused = false
        changed?()
    }

    func stop() {
        playing = nil
        changed?()
    }
}
