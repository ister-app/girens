#if os(macOS)
import AppKit
import SwiftUI

/// What a Mac asks of the app itself, apart from its windows: it stays when
/// its window is closed, as a player of music does, and its place in the
/// Dock has the buttons of what plays.
@MainActor
final class MacDelegate: NSObject, NSApplicationDelegate {
    func applicationDidFinishLaunching(_ notification: Notification) {
        NotificationCenter.default.addObserver(
            self, selector: #selector(closing(_:)), name: NSWindow.willCloseNotification, object: nil
        )
    }

    /// Music goes on without a window; the Dock brings the window back.
    func applicationShouldTerminateAfterLastWindowClosed(_ sender: NSApplication) -> Bool {
        false
    }

    /// A film has nothing to show without its window: it waits there.
    @objc private func closing(_ notification: Notification) {
        guard let window = notification.object as? NSWindow, window.toolbar != nil, window.canBecomeMain,
              let playing = AppModel.shared.playing, playing.video, !playing.paused
        else { return }
        AppModel.shared.act { try await bridge.playPause() }
    }

    func applicationDockMenu(_ sender: NSApplication) -> NSMenu? {
        let model = AppModel.shared
        guard let playing = model.playing else { return nil }
        let menu = NSMenu()
        menu.autoenablesItems = false
        let title = [playing.item.title, playing.item.subtitle].compactMap { $0 }.joined(separator: " – ")
        menu.addItem(line(title, nil, enabled: false))
        menu.addItem(.separator())
        menu.addItem(line(L(playing.paused ? "play" : "pause"), #selector(playPause)))
        menu.addItem(line(L("next"), #selector(next), enabled: model.player?.hasNext == true))
        menu.addItem(line(L("previous"), #selector(previous)))
        menu.addItem(line(L("stop"), #selector(stop)))
        return menu
    }

    private func line(_ title: String, _ action: Selector?, enabled: Bool = true) -> NSMenuItem {
        let item = NSMenuItem(title: title, action: action, keyEquivalent: "")
        item.target = self
        item.isEnabled = enabled
        return item
    }

    @objc private func playPause() { AppModel.shared.act { try await bridge.playPause() } }
    @objc private func next() { AppModel.shared.act { try await bridge.next() } }
    @objc private func previous() { AppModel.shared.act { try await bridge.previous() } }
    @objc private func stop() { AppModel.shared.stop() }
}

/// Opens the window the model asks for: only a view can.
struct WindowOpener: ViewModifier {
    @ObservedObject private var model = AppModel.shared
    @Environment(\.openWindow) private var openWindow

    func body(content: Content) -> some View {
        content.onChange(of: model.windowAsked) { _, asked in
            if let asked {
                openWindow(id: asked)
                model.windowAsked = nil
            }
        }
    }
}

/// What plays in a small window of its own that stays above the others, for
/// while one works in another app.
struct MiniWindow: View {
    @EnvironmentObject private var model: AppModel
    @Environment(\.openWindow) private var openWindow

    var body: some View {
        VStack(spacing: 10) {
            if let playing = model.playing {
                let duration = Double(playing.item.durationMs ?? 0)
                HStack(spacing: 12) {
                    Cover(item: playing.item)
                        .frame(width: 56, height: 56)
                        .clipShape(RoundedRectangle(cornerRadius: 6))
                    VStack(alignment: .leading, spacing: 2) {
                        Text(playing.item.title).font(.headline).lineLimit(1)
                        if let under = playing.item.subtitle {
                            Text(under).font(.subheadline).foregroundStyle(.secondary).lineLimit(1)
                        }
                    }
                    .frame(maxWidth: .infinity, alignment: .leading)
                    main
                }
                if duration > 0 {
                    ProgressLine(value: Double(playing.positionMs) / duration)
                    HStack {
                        Text(clock(playing.positionMs))
                        Spacer()
                        Text(clock(Int64(duration)))
                    }
                    .font(.caption.monospacedDigit())
                    .foregroundStyle(.secondary)
                }
                HStack(spacing: 20) {
                    button("backward.end.fill", L("previous"), size: 18) { try await bridge.previous() }
                    button(playing.paused ? "play.fill" : "pause.fill", L(playing.paused ? "play" : "pause"), size: 26) {
                        try await bridge.playPause()
                    }
                    button("forward.end.fill", L("next"), size: 18) { try await bridge.next() }
                        .disabled(model.player?.hasNext != true)
                }
            } else {
                HStack {
                    Text(L("nothing_plays")).foregroundStyle(.secondary)
                    Spacer()
                    main
                }
            }
        }
        .buttonStyle(.borderless)
        .padding(.horizontal, 16)
        .padding(.bottom, 14)
        .padding(.top, 4)
        .frame(width: 320)
        .background(.regularMaterial)
        .modifier(WindowOpener())
    }

    /// Back to the window with everything in it, also after it was closed.
    private var main: some View {
        Button {
            openWindow(id: "main")
            NSApp.activate()
        } label: {
            Image(systemName: "macwindow").font(.system(size: 16)).frame(width: 30, height: 30)
        }
        .accessibilityLabel(L("show_main_window"))
        .help(L("show_main_window"))
    }

    private func button(
        _ symbol: String, _ name: String, size: CGFloat, _ work: @escaping () async throws -> Void
    ) -> some View {
        Button {
            model.act(work)
        } label: {
            Image(systemName: symbol)
                .font(.system(size: size))
                .frame(width: 40, height: 36)
                .contentShape(Rectangle())
        }
        .accessibilityLabel(name)
        .help(name)
    }
}
#endif
