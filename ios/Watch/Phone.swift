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
    /// Plays `item` on the watch itself as the server sends it, without a
    /// copy of it; `false` where the watch does not reach the server.
    func stream(_ item: String) async -> Bool
    /// The iPhone is not there, and the watch answers by itself: what is
    /// played plays on the watch.
    var alone: Bool { get }
    /// What the server knows the watch by, when the watch is a player to
    /// it as well.
    var ownDevice: String? { get }
}

extension Phone {
    func stream(_ item: String) async -> Bool { false }
    var alone: Bool { false }
    var ownDevice: String? { nil }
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
        if case .carry(let item) = read.ask, let entry = fixture.known(item) {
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

#if CORE
/// The iPhone, and behind it the server itself: a watch that has the core
/// asks the iPhone while it is near, and the server when it is not. What it
/// downloads and what it streams it has from the server directly.
@MainActor
final class DirectPhone: Phone {
    var told: ((Reply) -> Void)?
    var reached: ((Reach) -> Void)?
    var received: ((Carried, Data?) -> Void)?
    private let paired = PairedPhone()
    private let core = WatchCore.shared
    private var near = false

    var ownDevice: String? { core.ownDevice }

    func start() {
        paired.told = { [weak self] reply in
            // What the watch fetches itself it knows better than the iPhone.
            var reply = reply
            if let own = self?.core.carrying, !own.isEmpty, reply.carrying != nil {
                reply.carrying = own
            }
            self?.told?(reply)
        }
        paired.received = { [weak self] piece, cover in self?.received?(piece, cover) }
        paired.reached = { [weak self] reach in
            guard let self else { return }
            self.near = reach == .near
            if self.near {
                Task { await self.askPassport() }
            }
            // Without the iPhone there is the server.
            self.reached?(reach != .near && self.core.hasPassport ? .near : reach)
        }
        core.carried = { [weak self] piece, cover in self?.received?(piece, cover) }
        core.carryingChanged = { [weak self] in
            guard let self else { return }
            self.told?(Reply(carrying: self.core.carrying))
        }
        paired.start()
        if core.hasPassport {
            reached?(.near)
        }
    }

    /// Who the user is, as the iPhone knows it now.
    private func askPassport() async {
        if let passport = await paired.ask(.passport)?.passport {
            core.take(passport)
        }
    }

    func ask(_ request: Request) async -> Reply? {
        guard core.hasPassport, let ask = request.ask else {
            return await paired.ask(request)
        }
        switch ask {
        case .carry(let item):
            // From the server, which goes on with the iPhone asleep.
            if let reply = await core.carry(item) {
                return reply
            }
        case .heard(let marks):
            // The watch has its own copies and the iPhone has its own.
            let own = await core.heard(marks)
            let theirs = near ? await paired.ask(request) : nil
            return theirs ?? own
        default:
            break
        }
        if near, var reply = await paired.ask(request) {
            if !core.carrying.isEmpty, reply.carrying != nil {
                reply.carrying = core.carrying
            }
            return reply
        }
        return await core.answer(ask)
    }

    func stream(_ item: String) async -> Bool {
        await core.stream(item)
    }

    var alone: Bool { !near && core.hasPassport }
}
#endif
