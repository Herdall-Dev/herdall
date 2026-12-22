import Darwin
import Foundation
import Network

/// Discovers `_herdall._tcp` on the local Wi-Fi LAN using `NWBrowser` to read Bonjour TXT
/// records (`fp=<prefix>`) first, then resolves matching services via `NetService` without
/// opening spurious TCP sockets against the Herdall TLS bridge.
final class IosLanDiscovery {
    private let queue = DispatchQueue(label: "dev.herdall.ios.lan-discovery")
    private let onServiceFoundHint: (@MainActor (_ serviceName: String) -> Void)?
    private let onHostResolved: @MainActor (_ host: String, _ port: Int32, _ fpPrefix: String?) -> Void

    private var browser: NWBrowser?
    private var activeResolvers: [String: ServiceResolver] = [:]

    init(
        onServiceFoundHint: (@MainActor (_ serviceName: String) -> Void)? = nil,
        onHostResolved: @escaping @MainActor (_ host: String, _ port: Int32, _ fpPrefix: String?) -> Void
    ) {
        self.onServiceFoundHint = onServiceFoundHint
        self.onHostResolved = onHostResolved
    }

    func start() {
        queue.async { [weak self] in
            guard let self, self.browser == nil else { return }
            let params = NWParameters.tcp
            params.includePeerToPeer = false
            let descriptor = NWBrowser.Descriptor.bonjourWithTXTRecord(type: "_herdall._tcp", domain: "local.")
            let browser = NWBrowser(for: descriptor, using: params)
            browser.browseResultsChangedHandler = { [weak self] results, _ in
                self?.handleResults(results)
            }
            browser.stateUpdateHandler = { [weak self] state in
                if case .failed = state {
                    self?.stopInternal()
                }
            }
            self.browser = browser
            browser.start(queue: self.queue)
        }
    }

    func stop() {
        queue.async { [weak self] in
            self?.stopInternal()
        }
    }

    deinit {
        browser?.cancel()
        browser = nil
        let resolvers = activeResolvers.values
        activeResolvers.removeAll()
        DispatchQueue.main.async {
            resolvers.forEach { $0.cancel() }
        }
    }

    private func stopInternal() {
        browser?.cancel()
        browser = nil
        let resolvers = Array(activeResolvers.values)
        activeResolvers.removeAll()
        DispatchQueue.main.async {
            resolvers.forEach { $0.cancel() }
        }
    }

    private func handleResults(_ results: Set<NWBrowser.Result>) {
        for result in results {
            guard case let .service(name, type, domain, _) = result.endpoint else { continue }
            if let hint = onServiceFoundHint, !name.isEmpty {
                Task { @MainActor in
                    hint(name)
                }
            }
            var fpPrefix: String?
            if case let .bonjour(txtRecord) = result.metadata {
                fpPrefix = txtRecord["fp"]
            }
            let key = "\(name)|\(fpPrefix ?? "")"
            if activeResolvers[key] != nil { continue }

            let resolver = ServiceResolver(
                name: name,
                type: type,
                domain: domain,
                fpPrefix: fpPrefix
            ) { [weak self] ip, port, fp in
                guard let self else { return }
                self.queue.async {
                    self.activeResolvers.removeValue(forKey: key)
                }
                if let ip, port > 0 {
                    Task { @MainActor in
                        self.onHostResolved(ip, Int32(port), fp)
                    }
                }
            }
            activeResolvers[key] = resolver
            DispatchQueue.main.async {
                resolver.start()
            }
        }
    }
}

private final class ServiceResolver: NSObject, NetServiceDelegate {
    private let service: NetService
    private let fpPrefix: String?
    private var completion: ((_ ip: String?, _ port: Int, _ fpPrefix: String?) -> Void)?

    init(
        name: String,
        type: String,
        domain: String,
        fpPrefix: String?,
        completion: @escaping (_ ip: String?, _ port: Int, _ fpPrefix: String?) -> Void
    ) {
        self.service = NetService(domain: domain, type: type, name: name)
        self.fpPrefix = fpPrefix
        self.completion = completion
        super.init()
        self.service.delegate = self
    }

    func start() {
        service.resolve(withTimeout: 5.0)
    }

    func cancel() {
        completion = nil
        service.stop()
        service.delegate = nil
    }

    func netServiceDidResolveAddress(_ sender: NetService) {
        let ip = extractPreferredIP(from: sender.addresses)
        let port = sender.port
        finish(ip: ip, port: port)
    }

    func netService(_ sender: NetService, didNotResolve errorDict: [String: NSNumber]) {
        finish(ip: nil, port: 0)
    }

    private func finish(ip: String?, port: Int) {
        let cb = completion
        completion = nil
        service.stop()
        service.delegate = nil
        cb?(ip, port, fpPrefix)
    }

    private func extractPreferredIP(from addresses: [Data]?) -> String? {
        guard let addresses else { return nil }
        var ipv6Fallback: String?
        for data in addresses {
            let ip: (family: Int32, text: String)? = data.withUnsafeBytes { rawBuf in
                guard let base = rawBuf.baseAddress else { return nil }
                let sa = base.assumingMemoryBound(to: sockaddr.self).pointee
                if sa.sa_family == sa_family_t(AF_INET) {
                    var addr = base.assumingMemoryBound(to: sockaddr_in.self).pointee.sin_addr
                    var buf = [CChar](repeating: 0, count: Int(INET_ADDRSTRLEN))
                    guard inet_ntop(AF_INET, &addr, &buf, socklen_t(INET_ADDRSTRLEN)) != nil else {
                        return nil
                    }
                    return (AF_INET, String(cString: buf))
                } else if sa.sa_family == sa_family_t(AF_INET6) {
                    var addr = base.assumingMemoryBound(to: sockaddr_in6.self).pointee.sin6_addr
                    var buf = [CChar](repeating: 0, count: Int(INET6_ADDRSTRLEN))
                    guard inet_ntop(AF_INET6, &addr, &buf, socklen_t(INET6_ADDRSTRLEN)) != nil else {
                        return nil
                    }
                    let text = String(cString: buf)
                    // Skip link-local fe80:: addresses without scope IDs.
                    if text.lowercased().hasPrefix("fe80:") { return nil }
                    return (AF_INET6, text)
                }
                return nil
            }
            if let ip {
                if ip.family == AF_INET { return ip.text }
                if ipv6Fallback == nil { ipv6Fallback = ip.text }
            }
        }
        return ipv6Fallback
    }
}
