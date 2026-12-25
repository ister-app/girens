import Foundation
import WatchConnectivity
import WatchLink

/// Whether the iPhone can be asked.
enum Reach {
    case near, away, notInstalled
}

/// The app on the iPhone, as the watch talks to it.
@MainActor
protocol Phone: AnyObject {
    /// What the phone tells without being asked.
    var told: ((Reply) -> Void)? { get set }
    /// The phone came near, went away, or has no Girens.
    var reached: ((Reach) -> Void)? { get set }
    /// A piece to carry came, with the picture of its group: its file is
    /// where the watch keeps them (`Trunk`).
    var received: ((Carried, Data?) -> Void)? { get set }
    func start()
    /// The answer; `nil` when there is none.
    func ask(_ request: Request) async -> Reply?
}

/// How long the watch waits for an answer. A phone that has to start the
/// app first takes a few seconds.
private let patience = 12.0

/// The iPhone the watch belongs to.
@MainActor
final class PairedPhone: NSObject, Phone {
    var told: ((Reply) -> Void)?
    var reached: ((Reach) -> Void)?
    var received: ((Carried, Data?) -> Void)?

    func start() {
        guard WCSession.isSupported() else { return }
        WCSession.default.delegate = self
        WCSession.default.activate()
    }

    func ask(_ request: Request) async -> Reply? {
        let session = WCSession.default
        // Just started: the session opens in a moment.
        var waited = 0
        while session.activationState != .activated, waited < 30 {
            try? await Task.sleep(nanoseconds: 100_000_000)
            waited += 1
        }
        guard session.activationState == .activated else {
            NSLog("girens: phone: the session did not open")
            return nil
        }
        guard session.isCompanionAppInstalled else {
            reached?(.notInstalled)
            return nil
        }
        let data = Wire.encode(request)
        NSLog("girens: phone: asks %@, reachable %d", request.what, session.isReachable ? 1 : 0)
        return await withCheckedContinuation { (answer: CheckedContinuation<Reply?, Never>) in
            let once = Once(answer)
            session.sendMessageData(data) { reply in
                once.finish(Wire.reply(reply))
            } errorHandler: { error in
                NSLog("girens: phone: %@", String(describing: error))
                once.finish(nil)
            }
            // The system does not always say that nothing came.
            DispatchQueue.global().asyncAfter(deadline: .now() + patience) {
                once.finish(nil)
            }
        }
    }
}

extension PairedPhone: WCSessionDelegate {
    nonisolated func session(
        _ session: WCSession, activationDidCompleteWith state: WCSessionActivationState, error: Error?
    ) {
        if let error {
            NSLog("girens: phone: %@", String(describing: error))
        }
        guard state == .activated else { return }
        let installed = session.isCompanionAppInstalled, near = session.isReachable
        Task { @MainActor in self.reached?(!installed ? .notInstalled : near ? .near : .away) }
    }

    nonisolated func sessionReachabilityDidChange(_ session: WCSession) {
        let installed = session.isCompanionAppInstalled, near = session.isReachable
        Task { @MainActor in self.reached?(!installed ? .notInstalled : near ? .near : .away) }
    }

    nonisolated func sessionCompanionAppInstalledDidChange(_ session: WCSession) {
        let installed = session.isCompanionAppInstalled, near = session.isReachable
        Task { @MainActor in self.reached?(!installed ? .notInstalled : near ? .near : .away) }
    }

    nonisolated func session(_ session: WCSession, didReceiveMessageData data: Data) {
        let reply = Wire.reply(data)
        Task { @MainActor in self.told?(reply) }
    }

    nonisolated func session(
        _ session: WCSession, didReceiveMessageData data: Data, replyHandler: @escaping (Data) -> Void
    ) {
        let reply = Wire.reply(data)
        replyHandler(Data())
        Task { @MainActor in self.told?(reply) }
    }
}

extension PairedPhone {
    /// A file the phone sent along. The system takes it back when this
    /// returns, so it is put away here and now.
    nonisolated func session(_ session: WCSession, didReceive file: WCSessionFile) {
        guard let parcel = Parcel.read(file.metadata) else {
            NSLog("girens: phone: a file came that says not what it is")
            return
        }
        guard Trunk.keep(file.fileURL, as: parcel.piece) else { return }
        Task { @MainActor in self.received?(parcel.piece, parcel.cover) }
    }
}

/// Gives a continuation its answer once, whoever comes first with one.
private final class Once: @unchecked Sendable {
    private let lock = NSLock()
    private var answer: CheckedContinuation<Reply?, Never>?

    init(_ answer: CheckedContinuation<Reply?, Never>) {
        self.answer = answer
    }

    func finish(_ reply: Reply?) {
        lock.lock()
        let answer = self.answer
        self.answer = nil
        lock.unlock()
        answer?.resume(returning: reply)
    }
}

/// A phone that is made up (`Fixture`), which answers as a real one would.
@MainActor
final class MadeUpPhone: Phone {
    var told: ((Reply) -> Void)?
    var reached: ((Reach) -> Void)?
    var received: ((Carried, Data?) -> Void)?
    private let fixture: Fixture
    private var snapshot: Snapshot?

    init(_ fixture: Fixture) {
        self.fixture = fixture
        snapshot = fixture.snapshot
    }

    func start() {
        reached?(snapshot == nil ? .away : .near)
    }

    func ask(_ request: Request) async -> Reply? {
        // Through the same bytes as a real question and its answer.
        guard let read = Wire.request(Wire.encode(request)),
              let reply = fixture.answer(read, snapshot: &snapshot) else { return nil }
        if case .carry(let item) = read.ask, let entry = fixture.shelf.first(where: { $0.id == item }) {
            // What was asked for comes a moment later, piece by piece.
            Task {
                for index in 0..<(entry.count ?? 1) {
                    try? await Task.sleep(nanoseconds: 300_000_000)
                    received?(Carried(
                        id: "\(entry.id)-\(index + 1)", title: entry.count == nil ? entry.title : "Part \(index + 1)",
                        subtitle: entry.subtitle, group: entry.id, groupTitle: entry.title, index: index,
                        durationMs: 1_500_000, file: "\(entry.id)-\(index + 1).m4a", bytes: 12_000_000,
                        resumes: entry.id.hasPrefix("book") || entry.id.hasPrefix("talk")
                    ), nil)
                }
            }
        }
        return Wire.reply(Wire.encode(reply))
    }
}
