import Foundation

/// Makes the requests of the core with those of the system.
///
/// An Apple Watch lets an application open no connection of its own: only
/// what goes through `URLSession` reaches a server from there. Where the
/// core is built to have its requests carried (`httpIsCarried`), this is
/// what carries them.
final class SystemHttp: NSObject, HttpHost, URLSessionDataDelegate, @unchecked Sendable {
    static let shared = SystemHttp()

    private struct Going {
        let answer: HttpAnswer
        let follow: Bool
        var timedOut = false
    }

    private let lock = NSLock()
    /// What is asked, by the number the system gave it.
    private var going: [Int: Going] = [:]
    /// The number the system gave, by the one of the core.
    private var numbers: [UInt64: URLSessionTask] = [:]

    private lazy var session: URLSession = {
        // The core keeps what is to be kept, and tells who it is by itself.
        let configuration = URLSessionConfiguration.ephemeral
        configuration.urlCache = nil
        configuration.requestCachePolicy = .reloadIgnoringLocalCacheData
        configuration.httpCookieStorage = nil
        configuration.httpShouldSetCookies = false
        configuration.httpCookieAcceptPolicy = .never
        let queue = OperationQueue()
        queue.maxConcurrentOperationCount = 1
        return URLSession(configuration: configuration, delegate: self, delegateQueue: queue)
    }()

    func start(request: HttpRequest, answer: HttpAnswer) {
        guard let url = URL(string: request.url) else {
            answer.done(error: "not an address: \(request.url)", timeout: false)
            return
        }
        var asked = URLRequest(url: url)
        asked.httpMethod = request.method
        for header in request.headers {
            asked.addValue(header.value, forHTTPHeaderField: header.name)
        }
        asked.httpBody = request.body
        // For the system this is how long nothing may come, not all of it.
        asked.timeoutInterval = request.idleMs.map { Double($0) / 1000 } ?? 60
        let task = session.dataTask(with: asked)
        lock.lock()
        going[task.taskIdentifier] = Going(answer: answer, follow: request.follow)
        numbers[request.id] = task
        lock.unlock()
        task.resume()
        if let all = request.timeoutMs {
            let id = request.id
            DispatchQueue.global().asyncAfter(deadline: .now() + .milliseconds(Int(clamping: all))) { [weak self] in
                self?.stop(id, timedOut: true)
            }
        }
    }

    func cancel(id: UInt64) {
        stop(id, timedOut: false)
    }

    private func stop(_ id: UInt64, timedOut: Bool) {
        lock.lock()
        let task = numbers[id]
        if let task, timedOut {
            going[task.taskIdentifier]?.timedOut = true
        }
        lock.unlock()
        task?.cancel()
    }

    private func asked(_ task: URLSessionTask) -> Going? {
        lock.lock()
        defer { lock.unlock() }
        return going[task.taskIdentifier]
    }

    func urlSession(
        _ session: URLSession, dataTask: URLSessionDataTask, didReceive response: URLResponse,
        completionHandler: @escaping (URLSession.ResponseDisposition) -> Void
    ) {
        if let going = asked(dataTask), let response = response as? HTTPURLResponse {
            let headers = response.allHeaderFields.compactMap { name, value -> HttpHeader? in
                guard let name = name as? String else { return nil }
                return HttpHeader(name: name, value: "\(value)")
            }
            going.answer.head(
                status: UInt16(clamping: response.statusCode),
                url: response.url?.absoluteString ?? dataTask.originalRequest?.url?.absoluteString ?? "",
                headers: headers
            )
        }
        completionHandler(.allow)
    }

    func urlSession(_ session: URLSession, dataTask: URLSessionDataTask, didReceive data: Data) {
        // An empty piece is how the core is told that all of it came.
        guard !data.isEmpty else { return }
        asked(dataTask)?.answer.data(bytes: data)
    }

    func urlSession(
        _ session: URLSession, task: URLSessionTask, willPerformHTTPRedirection response: HTTPURLResponse,
        newRequest request: URLRequest, completionHandler: @escaping (URLRequest?) -> Void
    ) {
        // Not followed: the answer that sends on is the answer.
        completionHandler(asked(task)?.follow == false ? nil : request)
    }

    func urlSession(_ session: URLSession, task: URLSessionTask, didCompleteWithError error: Error?) {
        lock.lock()
        let going = self.going.removeValue(forKey: task.taskIdentifier)
        numbers = numbers.filter { $0.value !== task }
        lock.unlock()
        guard let going else { return }
        let timedOut = going.timedOut || (error as? URLError)?.code == .timedOut
        going.answer.done(error: error.map { $0.localizedDescription }, timeout: timedOut)
    }
}
