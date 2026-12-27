import Foundation
import Network

/// Looks for Chromecasts, and what else receives Google Cast, on the network.
/// An application may only listen there through the system (Bonjour), so
/// this does the looking and hands what it finds to the core, which plays
/// on them.
@MainActor
final class CastFinder {
    static let shared = CastFinder()

    private var browser: NWBrowser?
    /// The receivers that are being asked their address, by name.
    private var asking: [String: NWConnection] = [:]
    /// The receivers the core was told of, by name.
    private var told: Set<String> = []

    func start() {
        guard browser == nil else {
            return
        }
        let browser = NWBrowser(for: .bonjourWithTXTRecord(type: "_googlecast._tcp", domain: nil), using: NWParameters())
        browser.browseResultsChangedHandler = { [weak self] results, _ in
            Task { @MainActor in self?.heard(results) }
        }
        browser.stateUpdateHandler = { [weak self] state in
            // Refused by the user, or no network: nothing is found, and a
            // next time may go better.
            if case .failed = state {
                Task { @MainActor in self?.stop() }
            }
        }
        browser.start(queue: .main)
        self.browser = browser
    }

    func stop() {
        browser?.cancel()
        browser = nil
        for connection in asking.values {
            connection.cancel()
        }
        asking = [:]
        // A next look tells them all again: the core may have forgotten them.
        told = []
    }

    private func heard(_ results: Set<NWBrowser.Result>) {
        var there: Set<String> = []
        for result in results {
            guard case let .service(name, _, _, _) = result.endpoint else {
                continue
            }
            there.insert(name)
            if told.contains(name) || asking[name] != nil {
                continue
            }
            var shown = ""
            var model = ""
            if case let .bonjour(text) = result.metadata {
                shown = text["fn"] ?? ""
                model = text["md"] ?? ""
            }
            ask(name, shown, model, result.endpoint)
        }
        for gone in told.subtracting(there) {
            told.remove(gone)
            Task { try? await bridge.receiverLost(id: gone) }
        }
    }

    /// Bonjour names a receiver, not where it is: a connection that is let
    /// go of as soon as it is there tells its address.
    private func ask(_ name: String, _ shown: String, _ model: String, _ endpoint: NWEndpoint) {
        let parameters = NWParameters.tcp
        // The core connects by number: one without a zone to it.
        (parameters.defaultProtocolStack.internetProtocol as? NWProtocolIP.Options)?.version = .v4
        let connection = NWConnection(to: endpoint, using: parameters)
        asking[name] = connection
        connection.stateUpdateHandler = { [weak self] state in
            Task { @MainActor in
                guard let self, self.asking[name] === connection else {
                    return
                }
                switch state {
                case .ready:
                    if case let .hostPort(host, port)? = connection.currentPath?.remoteEndpoint {
                        let address = "\(host)".split(separator: "%").first.map(String.init) ?? ""
                        self.told.insert(name)
                        Task {
                            try? await bridge.receiverFound(id: name, name: shown, model: model, host: address, port: port.rawValue)
                        }
                    }
                    self.asking[name] = nil
                    connection.cancel()
                case .failed, .waiting:
                    self.asking[name] = nil
                    connection.cancel()
                default:
                    break
                }
            }
        }
        connection.start(queue: .main)
    }
}
