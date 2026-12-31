import AVFoundation
import MediaPlayer
#if canImport(UIKit)
import UIKit
#endif

/// What plays, as iOS knows it: the lock screen, the control centre, a
/// headset and a watch show it and control it, and the sound goes on when
/// the app is not on screen (which needs `UIBackgroundModes: audio`).
///
/// It does not listen to the core itself: the events of the core have one
/// reader, the model of the app. `ResumeDialog`, which is there for as long
/// as a server is connected, hands over what the model knows whenever that
/// changes (see `hear`).
@MainActor
final class Playback {
    static let shared = Playback()

    private var started = false
    private var item: Item?
    private var video = false
    private var paused = false
    private var loading = false
    private var positionMs: Int64 = 0
    private var hasNext = false
    private var speed = 1.0
    /// The position the system was last told, and when.
    private var told: Int64 = 0
    private var toldAt = Date()
    private var picture: MPMediaItemArtwork?
    /// Paused because another app took the sound for a moment.
    private var interrupted = false

    private func act(_ work: @escaping @MainActor () async throws -> Void) {
        Task { @MainActor in
            do {
                try await work()
            } catch {
                NSLog("girens: %@", String(describing: error))
            }
        }
    }

    /// Takes what the buttons of the system ask to the core. Once.
    private func start() {
        if started {
            return
        }
        started = true
        Sound.prepare()

        let commands = MPRemoteCommandCenter.shared()
        on(commands.playCommand) { try await bridge.resume() }
        on(commands.pauseCommand) { try await bridge.pause() }
        on(commands.togglePlayPauseCommand) { try await bridge.playPause() }
        on(commands.nextTrackCommand) { try await bridge.next() }
        on(commands.previousTrackCommand) { try await bridge.previous() }
        on(commands.stopCommand) { try await bridge.stop() }
        commands.skipForwardCommand.preferredIntervals = [30]
        on(commands.skipForwardCommand) { try await bridge.seekBy(seconds: 30) }
        commands.skipBackwardCommand.preferredIntervals = [10]
        on(commands.skipBackwardCommand) { try await bridge.seekBy(seconds: -10) }
        commands.changePlaybackPositionCommand.addTarget { [weak self] event in
            guard let to = (event as? MPChangePlaybackPositionCommandEvent)?.positionTime else {
                return .commandFailed
            }
            Task { @MainActor in
                self?.act { try await bridge.seekTo(positionMs: UInt64(max(0, to) * 1000)) }
            }
            return .success
        }

        #if os(iOS)
        // A call or an alarm: the system pauses the player itself, and what
        // played goes on when it says so. Headphones that are pulled out
        // pause the player of the system too, which the core hears of.
        NotificationCenter.default.addObserver(
            forName: AVAudioSession.interruptionNotification, object: nil, queue: .main
        ) { note in
            let type = (note.userInfo?[AVAudioSessionInterruptionTypeKey] as? UInt)
                .flatMap(AVAudioSession.InterruptionType.init)
            let options = AVAudioSession.InterruptionOptions(
                rawValue: note.userInfo?[AVAudioSessionInterruptionOptionKey] as? UInt ?? 0
            )
            let resumes = options.contains(.shouldResume)
            Task { @MainActor in
                Playback.shared.interruption(type, resumes: resumes)
            }
        }
        #endif
    }

    private func on(_ command: MPRemoteCommand, _ work: @escaping @MainActor () async throws -> Void) {
        command.addTarget { [weak self] _ in
            Task { @MainActor in
                self?.act(work)
            }
            return .success
        }
    }

    #if os(iOS)
    private func interruption(_ type: AVAudioSession.InterruptionType?, resumes: Bool) {
        switch type {
        case .began:
            if item != nil && !paused {
                interrupted = true
                act { try await bridge.pause() }
            }
        case .ended:
            if interrupted {
                interrupted = false
                if resumes {
                    Sound.active(true)
                    act { try await bridge.resume() }
                }
            }
        default:
            break
        }
    }
    #endif

    /// What plays now, as the model of the app knows it; `nil` when nothing
    /// does. Called whenever that changes, which while it plays is a few
    /// times a second: the system is only told what it cannot count itself.
    func hear(_ playing: Playing?, hasNext: Bool, speed: Double) {
        start()
        guard let playing else {
            end()
            return
        }
        var tells = false
        if item == nil {
            Sound.active(true)
            tells = true
        }
        if item?.id != playing.item.id {
            picture = nil
            fetchPicture(playing.item)
        }
        if item != playing.item || video != playing.video || paused != playing.paused
            || loading != playing.loading || self.hasNext != hasNext || self.speed != speed {
            tells = true
        }
        if paused && !playing.paused {
            Sound.active(true)
        }
        item = playing.item
        video = playing.video || playing.item.isVideo
        paused = playing.paused
        loading = playing.loading
        positionMs = playing.positionMs
        self.hasNext = hasNext
        self.speed = speed
        // The system counts on by itself; it only has to hear of a jump.
        let passed = Date().timeIntervalSince(toldAt) * 1000 * speed
        let expected = paused || loading ? told : told + Int64(passed)
        if tells || abs(positionMs - expected) > 1500 {
            tell()
        }
    }

    private func end() {
        guard item != nil else { return }
        item = nil
        picture = nil
        interrupted = false
        MPNowPlayingInfoCenter.default().nowPlayingInfo = nil
        #if os(macOS)
        MPNowPlayingInfoCenter.default().playbackState = .stopped
        #endif
        Sound.active(false)
    }

    /// The cover of what plays, for the lock screen.
    private func fetchPicture(_ playing: Item) {
        guard let key = playing.cover else { return }
        Task { @MainActor in
            guard let file = try? await bridge.cover(item: playing.id, picture: key, width: 640, height: 640),
                  let image = await Task.detached(operation: { PlatformImage(contentsOfFile: file) }).value,
                  self.item?.id == playing.id else {
                return
            }
            self.picture = Playback.artwork(image)
            self.tell()
        }
    }

    /// Made apart from the main thread's own: the system asks for the
    /// picture from whichever thread it likes.
    private nonisolated static func artwork(_ image: PlatformImage) -> MPMediaItemArtwork {
        MPMediaItemArtwork(boundsSize: image.size) { _ in image }
    }

    /// Tells the system what plays and where playback is.
    private func tell() {
        guard let item else { return }
        told = positionMs
        toldAt = Date()
        var info: [String: Any] = [
            MPMediaItemPropertyTitle: item.title,
            MPNowPlayingInfoPropertyElapsedPlaybackTime: Double(positionMs) / 1000,
            MPNowPlayingInfoPropertyPlaybackRate: paused || loading ? 0.0 : speed,
            MPNowPlayingInfoPropertyDefaultPlaybackRate: speed,
            MPNowPlayingInfoPropertyMediaType:
                (video ? MPNowPlayingInfoMediaType.video : MPNowPlayingInfoMediaType.audio).rawValue,
        ]
        if let artist = item.performers ?? item.grandparentTitle ?? item.parentTitle {
            info[MPMediaItemPropertyArtist] = artist
        }
        if let album = item.parentTitle {
            info[MPMediaItemPropertyAlbumTitle] = album
        }
        if let duration = item.durationMs {
            info[MPMediaItemPropertyPlaybackDuration] = Double(duration) / 1000
        }
        if let picture {
            info[MPMediaItemPropertyArtwork] = picture
        }
        MPNowPlayingInfoCenter.default().nowPlayingInfo = info
        #if os(macOS)
        // A Mac sends its media keys to the app that says it plays.
        MPNowPlayingInfoCenter.default().playbackState = paused ? .paused : .playing
        #endif

        // The system has room for one pair of buttons beside the one that
        // pauses: a little back and on in a video, the queue for sound.
        let commands = MPRemoteCommandCenter.shared()
        commands.skipForwardCommand.isEnabled = video
        commands.skipBackwardCommand.isEnabled = video
        commands.previousTrackCommand.isEnabled = !video
        commands.nextTrackCommand.isEnabled = !video && hasNext
        commands.changePlaybackPositionCommand.isEnabled = item.durationMs != nil
    }
}

/// The sound of the app as the system knows it. An iPhone has to be told
/// that this is something to listen to, and when it starts and ends; a Mac
/// plays whatever it is given.
private enum Sound {
    static func prepare() {
        #if os(iOS)
        try? AVAudioSession.sharedInstance().setCategory(.playback, mode: .default)
        #endif
    }

    static func active(_ on: Bool) {
        #if os(iOS)
        try? AVAudioSession.sharedInstance().setActive(on, options: on ? [] : .notifyOthersOnDeactivation)
        #endif
    }
}
