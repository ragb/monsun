// Finding Music Assistant servers on the network with Bonjour, as iOS wants it.
//
// monsun-core's discovery opens multicast sockets of its own, which iOS allows on a device only
// with an entitlement Apple grants on request; the Network framework's browser needs just the
// local network permission and NSBonjourServices.

import Foundation
import Network
import Synchronization

enum ServerBrowser {
    private static let queue = DispatchQueue(label: "io.github.ragb.monsun.servers")

    /// Looks for servers for `seconds`, then works out each one's address.
    static func find(seconds: Double = 3) async -> [FoundServer] {
        let browser = NWBrowser(for: .bonjourWithTXTRecord(type: "_mass._tcp", domain: nil), using: .tcp)
        let seen = Shared<Set<NWBrowser.Result>>([])
        browser.browseResultsChangedHandler = { results, _ in seen.set(results) }
        browser.start(queue: queue)
        try? await Task.sleep(for: .seconds(seconds))
        browser.cancel()

        var servers: [FoundServer] = []
        await withTaskGroup(of: FoundServer?.self) { group in
            for result in seen.get() {
                group.addTask { await server(result) }
            }
            for await server in group {
                if let server, !servers.contains(where: { $0.url == server.url }) {
                    servers.append(server)
                }
            }
        }
        return servers.sorted { $0.name.localizedStandardCompare($1.name) == .orderedAscending }
    }

    private static func server(_ result: NWBrowser.Result) async -> FoundServer? {
        var txt: [String: String] = [:]
        if case .bonjour(let record) = result.metadata {
            txt = record.dictionary
        }
        let name = ["name", "friendly_name"].lazy.compactMap { txt[$0] }.first { !$0.isEmpty }
            ?? "Music Assistant"
        let advertised = ["internal_url", "base_url"].lazy.compactMap { txt[$0] }
            .first { $0.hasPrefix("http://") || $0.hasPrefix("https://") }
        if let advertised {
            var url = advertised
            while url.hasSuffix("/") { url.removeLast() }
            return FoundServer(name: name, url: url)
        }
        guard let address = await address(of: result.endpoint) else { return nil }
        return FoundServer(name: name, url: "http://\(address)")
    }

    /// The service's IPv4 address and port, by connecting to it.
    private static func address(of endpoint: NWEndpoint) async -> String? {
        let parameters = NWParameters.tcp
        if let ip = parameters.defaultProtocolStack.internetProtocol as? NWProtocolIP.Options {
            ip.version = .v4
        }
        let connection = NWConnection(to: endpoint, using: parameters)
        let answered = Shared(false)
        return await withCheckedContinuation { continuation in
            let answer: @Sendable (String?) -> Void = { address in
                guard !answered.swap(true) else { return }
                connection.cancel()
                continuation.resume(returning: address)
            }
            connection.stateUpdateHandler = { state in
                switch state {
                case .ready:
                    if case .hostPort(let host, let port) = connection.currentPath?.remoteEndpoint {
                        var text = "\(host)"
                        if let percent = text.firstIndex(of: "%") { text = String(text[..<percent]) }
                        answer("\(text):\(port.rawValue)")
                    } else {
                        answer(nil)
                    }
                case .failed, .cancelled:
                    answer(nil)
                default:
                    break
                }
            }
            connection.start(queue: queue)
            queue.asyncAfter(deadline: .now() + 3) { answer(nil) }
        }
    }
}

/// A value the browser's handlers, on their queue, and the async code share.
private final class Shared<Value: Sendable>: Sendable {
    private let value: Mutex<Value>
    init(_ value: Value) { self.value = Mutex(value) }
    func get() -> Value { value.withLock { $0 } }
    func set(_ new: Value) { value.withLock { $0 = new } }
    func swap(_ new: Value) -> Value { value.withLock { old in defer { old = new }; return old } }
}
