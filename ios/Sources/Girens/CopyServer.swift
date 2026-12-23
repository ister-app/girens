import Foundation
import Network

/// Hands the copy of a stream to the player. A copy of a stream is a folder
/// with lists and short files, which the player of iOS and macOS only plays
/// when it comes from a server, not from the disk. This one listens on the
/// device itself, and only there, for as long as the app runs.
final class CopyServer: @unchecked Sendable {
    static let shared = CopyServer()

    private let queue = DispatchQueue(label: "nl.g4d.Girens.copies")
    private var listener: NWListener?
    /// The folders that are handed out, by the name they are asked with.
    private var folders: [String: URL] = [:]

    /// The address to play `list` at, a list in a folder on the disk, or nil
    /// when nothing can listen.
    func address(of list: URL) -> URL? {
        queue.sync {
            guard let port = start() else { return nil }
            let folder = list.deletingLastPathComponent()
            // A name nobody else on the device can guess.
            let name = folders.first(where: { $0.value == folder })?.key ?? UUID().uuidString
            folders = [name: folder]
            return URL(string: "http://127.0.0.1:\(port)/\(name)/\(list.lastPathComponent)")
        }
    }

    private func start() -> UInt16? {
        if let port = listener?.port?.rawValue, port != 0 { return port }
        let parameters = NWParameters.tcp
        parameters.requiredLocalEndpoint = .hostPort(host: .ipv4(.loopback), port: .any)
        parameters.allowLocalEndpointReuse = true
        guard let listener = try? NWListener(using: parameters) else { return nil }
        let ready = DispatchSemaphore(value: 0)
        listener.stateUpdateHandler = { state in
            switch state {
            case .ready, .failed, .cancelled: ready.signal()
            default: break
            }
        }
        listener.newConnectionHandler = { [weak self] connection in
            guard let self else { return }
            connection.start(queue: self.queue)
            self.read(connection, so: Data())
        }
        listener.start(queue: DispatchQueue.global(qos: .userInitiated))
        _ = ready.wait(timeout: .now() + 2)
        guard let port = listener.port?.rawValue, port != 0 else {
            listener.cancel()
            return nil
        }
        self.listener = listener
        return port
    }

    /// Reads one question, answers it, and waits for the next.
    private func read(_ connection: NWConnection, so far: Data) {
        connection.receive(minimumIncompleteLength: 1, maximumLength: 16384) { [weak self] data, _, done, error in
            guard let self, error == nil else { return connection.cancel() }
            var all = far
            if let data { all.append(data) }
            guard let end = all.range(of: Data("\r\n\r\n".utf8)) else {
                // A question is short; what goes on and on is not one.
                if done || all.count > 65536 { return connection.cancel() }
                return self.read(connection, so: all)
            }
            let head = String(decoding: all[..<end.lowerBound], as: UTF8.self)
            let rest = Data(all[end.upperBound...])
            let answer = self.answer(to: head)
            connection.send(content: answer, completion: .contentProcessed { [weak self] failed in
                if failed != nil || done { return connection.cancel() }
                self?.read(connection, so: rest)
            })
        }
    }

    private func answer(to head: String) -> Data {
        let lines = head.components(separatedBy: "\r\n")
        let asked = lines.first?.split(separator: " ").map(String.init) ?? []
        guard asked.count >= 2, asked[0] == "GET" || asked[0] == "HEAD" else {
            return reply("405 Method Not Allowed")
        }
        // `/<name>/<file>`, and nothing that leads out of the folder.
        let path = asked[1].split(separator: "?").first.map(String.init) ?? ""
        let parts = path.split(separator: "/").map { String($0).removingPercentEncoding ?? "" }
        guard parts.count == 2, let folder = folders[parts[0]],
              !parts[1].isEmpty, parts[1] != "..", !parts[1].contains("/"),
              let file = try? FileHandle(forReadingFrom: folder.appendingPathComponent(parts[1])) else {
            return reply("404 Not Found")
        }
        defer { try? file.close() }
        let size = (try? file.seekToEnd()) ?? 0
        var from: UInt64 = 0
        var to = size == 0 ? 0 : size - 1
        var part = false
        let range = lines.first { $0.lowercased().hasPrefix("range:") }?
            .split(separator: "=").last.map(String.init)
        if let range, size > 0 {
            let ends = range.split(separator: "-", omittingEmptySubsequences: false)
                .map { $0.trimmingCharacters(in: .whitespaces) }
            if ends.count == 2, let first = UInt64(ends[0]) {
                from = first
                if let last = UInt64(ends[1]) { to = min(last, size - 1) }
                part = true
            } else if ends.count == 2, ends[0].isEmpty, let last = UInt64(ends[1]) {
                from = size - min(last, size)
                part = true
            }
            if from > to { return reply("416 Range Not Satisfiable", ["Content-Range: bytes */\(size)"]) }
        }
        let length = size == 0 ? 0 : to - from + 1
        var headers = [
            "Content-Type: \(kind(of: parts[1]))",
            "Accept-Ranges: bytes",
        ]
        if part { headers.append("Content-Range: bytes \(from)-\(to)/\(size)") }
        var body = Data()
        if asked[0] == "GET", length > 0 {
            try? file.seek(toOffset: from)
            body = (try? file.read(upToCount: Int(length))) ?? Data()
        }
        return reply(part ? "206 Partial Content" : "200 OK", headers, length: length, body: body)
    }

    private func reply(_ status: String, _ headers: [String] = [], length: UInt64 = 0, body: Data = Data()) -> Data {
        var text = "HTTP/1.1 \(status)\r\nContent-Length: \(length)\r\n"
        for header in headers { text += header + "\r\n" }
        var data = Data((text + "\r\n").utf8)
        data.append(body)
        return data
    }

    private func kind(of name: String) -> String {
        switch (name as NSString).pathExtension.lowercased() {
        case "m3u8": "application/vnd.apple.mpegurl"
        case "ts": "video/mp2t"
        case "mp4", "m4s", "m4v": "video/mp4"
        case "m4a", "aac": "audio/mp4"
        case "vtt": "text/vtt"
        case "srt": "application/x-subrip"
        default: "application/octet-stream"
        }
    }
}
