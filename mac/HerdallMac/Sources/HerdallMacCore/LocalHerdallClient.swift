import Foundation

/// Raw, for the log. `plainSentence(for:)` has the words for the screen.
public enum LocalClientError: Error {
    case missingToken
    case invalidResponse
    /// `code` is the daemon's stable name for the error, when it sent one.
    case httpError(Int, String, code: String? = nil)
    /// A reply was sent and the connection ended before the answer: it may have arrived.
    case replyUnconfirmed
}

public final class LocalHerdallClient {
    public let herdallRoot: URL
    private let session: URLSession
    private let slowSession: URLSession
    private let streamSession: URLSession
    private let decoder = JSONDecoder()
    private let encoder = JSONEncoder()

    public init(herdallRoot: URL? = nil) {
        if let custom = herdallRoot {
            self.herdallRoot = custom
        } else if let env = ProcessInfo.processInfo.environment["HERDALL_HOME"], !env.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
            self.herdallRoot = URL(fileURLWithPath: env)
        } else {
            self.herdallRoot = FileManager.default.homeDirectoryForCurrentUser.appendingPathComponent(".herdall")
        }

        let cfg = URLSessionConfiguration.ephemeral
        cfg.timeoutIntervalForRequest = 8
        cfg.timeoutIntervalForResource = 15
        cfg.connectionProxyDictionary = [:]
        self.session = URLSession(configuration: cfg)

        // For calls that wait for an agent (up to 25 s) or set agents up (up to 30 s).
        let slowCfg = URLSessionConfiguration.ephemeral
        slowCfg.timeoutIntervalForRequest = 45
        slowCfg.timeoutIntervalForResource = 45
        slowCfg.connectionProxyDictionary = [:]
        self.slowSession = URLSession(configuration: slowCfg)

        let sseCfg = URLSessionConfiguration.ephemeral
        sseCfg.timeoutIntervalForRequest = 45
        sseCfg.timeoutIntervalForResource = 0
        sseCfg.connectionProxyDictionary = [:]
        self.streamSession = URLSession(configuration: sseCfg)
    }

    public func readRuntimeMeta() -> RuntimeMeta? {
        let url = herdallRoot.appendingPathComponent("runtime.json")
        guard let data = try? Data(contentsOf: url) else { return nil }
        return try? decoder.decode(RuntimeMeta.self, from: data)
    }

    public func resolvePort() -> Int {
        readRuntimeMeta()?.port ?? 7337
    }

    public func readAuthToken() throws -> String {
        let url = herdallRoot.appendingPathComponent("auth.token")
        guard let raw = try? String(contentsOf: url, encoding: .utf8) else {
            throw LocalClientError.missingToken
        }
        let token = raw.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !token.isEmpty else { throw LocalClientError.missingToken }
        return token
    }

    private func baseURL() -> URL {
        URL(string: "http://127.0.0.1:\(resolvePort())")!
    }

    private func makeRequest(path: String, method: String = "GET", body: Data? = nil) throws -> URLRequest {
        let token = try readAuthToken()
        let url = URL(string: path, relativeTo: baseURL())!
        var req = URLRequest(url: url)
        req.httpMethod = method
        req.setValue("Bearer \(token)", forHTTPHeaderField: "Authorization")
        req.setValue("application/json", forHTTPHeaderField: "Accept")
        if let body {
            req.httpBody = body
            req.setValue("application/json", forHTTPHeaderField: "Content-Type")
        }
        return req
    }

    private func perform<T: Decodable>(_ req: URLRequest, isSlow: Bool = false) async throws -> T {
        let (data, resp) = try await (isSlow ? slowSession : session).data(for: req)
        guard let http = resp as? HTTPURLResponse else { throw LocalClientError.invalidResponse }
        guard (200...299).contains(http.statusCode) else {
            let text = String(data: data, encoding: .utf8) ?? ""
            throw LocalClientError.httpError(
                http.statusCode, text, code: http.value(forHTTPHeaderField: "x-herdall-error-code")
            )
        }
        return try decoder.decode(T.self, from: data)
    }

    public func checkHealth() async -> Bool {
        guard let req = try? makeRequest(path: "/v1/health") else { return false }
        guard let (_, resp) = try? await session.data(for: req),
              let http = resp as? HTTPURLResponse
        else { return false }
        return (200...299).contains(http.statusCode)
    }

    public func fetchSetupStatus() async throws -> SetupStatusResponse {
        try await perform(try makeRequest(path: "/v1/admin/setup-status"))
    }

    public func fetchHandoff(sessionKey: String, targetAgent: AgentKind? = nil) async throws -> HandoffResponse {
        var comps = URLComponents()
        comps.path = "/v1/admin/handoff"
        var items = [URLQueryItem(name: "session_key", value: sessionKey)]
        if let targetAgent {
            items.append(URLQueryItem(name: "target_agent", value: targetAgent.rawValue))
        }
        comps.queryItems = items
        let path = comps.string ?? "/v1/admin/handoff"
        return try await perform(try makeRequest(path: path))
    }

    public func fetchGateConfig() async throws -> GateConfig {
        try await perform(try makeRequest(path: "/v1/admin/gate"))
    }

    public func updateGateConfig(_ patch: GatePatch) async throws -> GateConfig {
        var dict: [String: Any] = [:]
        if let enabled = patch.enabled { dict["enabled"] = enabled }
        if let allowLocalMac = patch.allowLocalMac { dict["allow_local_mac"] = allowLocalMac }
        if let allowRemoteLan = patch.allowRemoteLan { dict["allow_remote_lan"] = allowRemoteLan }
        if let allowRemoteRelay = patch.allowRemoteRelay { dict["allow_remote_relay"] = allowRemoteRelay }
        if let timeoutSec = patch.timeoutSec { dict["timeout_sec"] = timeoutSec }
        if let addDeviceId = patch.addDeviceId { dict["add_device_id"] = addDeviceId }
        if let removeDeviceId = patch.removeDeviceId { dict["remove_device_id"] = removeDeviceId }
        if let enabledAgents = patch.enabledAgents { dict["enabled_agents"] = enabledAgents.map(\.rawValue) }
        if let addAgent = patch.addAgent { dict["add_agent"] = addAgent.rawValue }
        if let removeAgent = patch.removeAgent { dict["remove_agent"] = removeAgent.rawValue }
        let body = try JSONSerialization.data(withJSONObject: dict)
        return try await perform(try makeRequest(path: "/v1/admin/gate", method: "POST", body: body))
    }

    public func decideGate(
        gateId: String,
        payloadDigest: String,
        decision: GateDecision,
        reason: String? = nil,
        answers: [String: String]? = nil,
        rememberForSession: Bool = false
    ) async throws -> GateDecideResponse {
        var payload: [String: Any] = [
            "gate_id": gateId,
            "payload_digest": payloadDigest,
            "decision": decision.rawValue,
        ]
        if let reason, !reason.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
            payload["reason"] = reason
        }
        if let answers, !answers.isEmpty {
            payload["answers"] = answers
        }
        if rememberForSession {
            payload["remember_for_session"] = true
        }
        let body = try JSONSerialization.data(withJSONObject: payload)
        return try await perform(try makeRequest(path: "/v1/gate/decide", method: "POST", body: body))
    }

    /// Asks the daemon for more time on a lease-capable gate (`POST /v1/gate/extend`). Old daemons
    /// answer 404/405; callers only offer this when the gate carries `max_expires_at_ms`.
    public func extendGate(gateId: String, payloadDigest: String) async throws -> GateExtendResponse {
        let payload: [String: Any] = [
            "gate_id": gateId,
            "payload_digest": payloadDigest,
        ]
        let body = try JSONSerialization.data(withJSONObject: payload)
        return try await perform(try makeRequest(path: "/v1/gate/extend", method: "POST", body: body))
    }

    /// Takes back one 30 minute rule of a session, or all of them when `pattern` is nil.
    public func revokeAllowRule(sessionKey: String, pattern: String?) async throws {
        struct Reply: Decodable { let ok: Bool }
        var payload = ["session_key": sessionKey]
        if let pattern { payload["pattern"] = pattern }
        let body = try JSONSerialization.data(withJSONObject: payload)
        let _: Reply = try await perform(try makeRequest(path: "/v1/gate/rules/revoke", method: "POST", body: body))
    }

    /// Seconds a turn must last before the end of it is worth a notification (0 = never).
    public func fetchLongTurnNotifySeconds() async throws -> Int {
        struct Reply: Decodable { let long_turn_notify_secs: Int? }
        let reply: Reply = try await perform(try makeRequest(path: "/v1/admin/apns/status"))
        return reply.long_turn_notify_secs ?? AlertTracker.defaultLongTurnSeconds
    }

    public func fetchTeleportHints(sessionKey: String) async throws -> LocalTeleportHints {
        var comps = URLComponents()
        comps.path = "/v1/admin/teleport"
        comps.queryItems = [URLQueryItem(name: "session_key", value: sessionKey)]
        let path = comps.string ?? "/v1/admin/teleport"
        return try await perform(try makeRequest(path: path))
    }

    public func reportHostPower(_ power: HostPowerState) async throws {
        let body = try encoder.encode(power)
        let _: HostPowerState = try await perform(try makeRequest(path: "/v1/admin/host-power", method: "PUT", body: body))
    }

    public func fetchSteeringConfig() async throws -> SteeringConfig {
        try await perform(try makeRequest(path: "/v1/admin/steering"))
    }

    public func updateSteeringConfig(_ patch: SteeringPatch) async throws -> SteeringConfig {
        var dict: [String: Any] = [:]
        if let enabled = patch.enabled { dict["enabled"] = enabled }
        if let allowLocalMac = patch.allowLocalMac { dict["allow_local_mac"] = allowLocalMac }
        if let allowRemoteLan = patch.allowRemoteLan { dict["allow_remote_lan"] = allowRemoteLan }
        if let allowRemoteRelay = patch.allowRemoteRelay { dict["allow_remote_relay"] = allowRemoteRelay }
        if let addDeviceId = patch.addDeviceId { dict["add_device_id"] = addDeviceId }
        if let removeDeviceId = patch.removeDeviceId { dict["remove_device_id"] = removeDeviceId }
        let body = try JSONSerialization.data(withJSONObject: dict)
        return try await perform(try makeRequest(path: "/v1/admin/steering", method: "POST", body: body))
    }

    public func enqueueSteering(
        sessionKey: String,
        mode: SteeringMode,
        text: String
    ) async throws -> SteeringOpResponse {
        let payload: [String: Any] = [
            "session_key": sessionKey,
            "mode": mode.rawValue,
            "text": text,
        ]
        let body = try JSONSerialization.data(withJSONObject: payload)
        return try await perform(try makeRequest(path: "/v1/steering/enqueue", method: "POST", body: body))
    }

    public func cancelSteering(sessionKey: String, noteId: String? = nil) async throws -> SteeringOpResponse {
        var payload: [String: Any] = ["session_key": sessionKey]
        if let noteId { payload["note_id"] = noteId }
        let body = try JSONSerialization.data(withJSONObject: payload)
        return try await perform(try makeRequest(path: "/v1/steering/cancel", method: "POST", body: body))
    }

    public func requestSafeBrake(sessionKey: String, reason: String? = nil) async throws -> SteeringOpResponse {
        var payload: [String: Any] = ["session_key": sessionKey]
        if let reason, !reason.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
            payload["reason"] = reason
        }
        let body = try JSONSerialization.data(withJSONObject: payload)
        return try await perform(try makeRequest(path: "/v1/steering/brake", method: "POST", body: body))
    }

    public func fetchCatchUpDigest(sinceMs: Int64) async throws -> CatchUpDigest {
        var comps = URLComponents()
        comps.path = "/v1/digest"
        comps.queryItems = [URLQueryItem(name: "since_ms", value: String(sinceMs))]
        let path = comps.string ?? "/v1/digest"
        return try await perform(try makeRequest(path: path))
    }

    /// One page of the sessions that left the list; `beforeMs` is the last event of the oldest known one.
    public func fetchHistory(beforeMs: Int64? = nil) async throws -> HistoryResponse {
        try await perform(try makeRequest(path: "/v1/history" + (beforeMs.map { "?before_ms=\($0)" } ?? "")))
    }

    public func fetchHandoffConfig() async throws -> HandoffConfig {
        try await perform(try makeRequest(path: "/v1/admin/handoff-config"))
    }

    public func fetchFilePreviewConfig() async throws -> FilePreviewConfig {
        try await perform(try makeRequest(path: "/v1/admin/file-preview"))
    }

    public func updateFilePreviewConfig(_ config: FilePreviewConfig) async throws -> FilePreviewConfig {
        let body = try encoder.encode(config)
        return try await perform(try makeRequest(path: "/v1/admin/file-preview", method: "POST", body: body))
    }

    public func updateHandoffConfig(_ patch: HandoffPatch) async throws -> HandoffConfig {
        var dict: [String: Any] = [:]
        if let allowed = patch.allowRemotePlanHandoff { dict["allow_remote_plan_handoff"] = allowed }
        if let allowed = patch.allowRemoteIdleReply { dict["allow_remote_idle_reply"] = allowed }
        if let enabled = patch.openReplyEnabled { dict["open_reply_enabled"] = enabled }
        if let allowed = patch.allowRemoteOpenReply { dict["allow_remote_open_reply"] = allowed }
        if let addRepoRoot = patch.addRepoRoot { dict["add_repo_root"] = addRepoRoot }
        if let removeRepoRoot = patch.removeRepoRoot { dict["remove_repo_root"] = removeRepoRoot }
        if let addDeviceId = patch.addDeviceId { dict["add_device_id"] = addDeviceId }
        if let removeDeviceId = patch.removeDeviceId { dict["remove_device_id"] = removeDeviceId }
        let body = try JSONSerialization.data(withJSONObject: dict)
        return try await perform(
            try makeRequest(path: "/v1/admin/handoff-config", method: "POST", body: body),
            isSlow: patch.openReplyEnabled != nil
        )
    }

    public func fetchOpenReplyStatus() async throws -> OpenReplyStatus {
        try await perform(try makeRequest(path: "/v1/admin/open-reply"))
    }

    public func launchPlanModeHandoff(sessionKey: String, targetAgent: AgentKind) async throws -> HandoffLaunchResponse {
        let payload: [String: Any] = [
            "session_key": sessionKey,
            "target_agent": targetAgent.rawValue,
        ]
        let body = try JSONSerialization.data(withJSONObject: payload)
        return try await perform(try makeRequest(path: "/v1/handoff/launch", method: "POST", body: body))
    }

    /// Sends `text` into a finished session that is still open, or continues a closed one in a new run.
    /// The daemon refuses it while the session runs or waits (HTTP 409); `SessionSnapshot.messageBox`
    /// says when to offer it. A lost connection is no proof that nothing arrived.
    public func replyIdleSession(sessionKey: String, text: String) async throws -> SessionReplyResponse {
        let body = try JSONSerialization.data(withJSONObject: ["session_key": sessionKey, "text": text])
        let request = try makeRequest(path: "/v1/session/reply", method: "POST", body: body)
        do {
            return try await perform(request, isSlow: true)
        } catch let error as URLError where error.code == .timedOut || error.code == .networkConnectionLost {
            throw LocalClientError.replyUnconfirmed
        }
    }

    public func syncHooks(agents: [AgentKind], installBin: Bool = true) async throws -> AdminHooksSyncResponse {
        struct Payload: Encodable {
            let agents: [AgentKind]
            let install_bin: Bool
        }
        let body = try encoder.encode(Payload(agents: agents, install_bin: installBin))
        // With replies on, it also runs the agents' own plugin commands.
        return try await perform(try makeRequest(path: "/v1/admin/hooks/sync", method: "POST", body: body), isSlow: true)
    }

    public func updateBridgeConfig(enabled: Bool, advertiseMdns: Bool = true) async throws -> AdminBridgeConfigResponse {
        struct Payload: Encodable {
            let enabled: Bool
            let advertise_mdns: Bool
        }
        let body = try encoder.encode(Payload(enabled: enabled, advertise_mdns: advertiseMdns))
        return try await perform(try makeRequest(path: "/v1/admin/bridge/config", method: "POST", body: body))
    }

    public func fetchRelayStatus() async throws -> RelayStatusResponse {
        try await perform(try makeRequest(path: "/v1/admin/relay"))
    }

    public func updateRelayConfig(
        enabled: Bool? = nil,
        url: String? = nil,
        pushPrivacyMode: Bool? = nil
    ) async throws -> RelayStatusResponse {
        var dict: [String: Any] = [:]
        if let enabled { dict["enabled"] = enabled }
        if let url { dict["url"] = url }
        if let pushPrivacyMode { dict["push_privacy_mode"] = pushPrivacyMode }
        let body = try JSONSerialization.data(withJSONObject: dict)
        return try await perform(try makeRequest(path: "/v1/admin/relay", method: "POST", body: body))
    }

    public func rotateRelayRoom() async throws -> RelayStatusResponse {
        try await perform(try makeRequest(path: "/v1/admin/relay/rotate", method: "POST"))
    }

    public func startPairing() async throws -> PairStartResponse {
        try await perform(try makeRequest(path: "/v1/admin/pair/start", method: "POST"))
    }

    public func fetchPairingStatus() async throws -> PairingStatusSnapshot {
        try await perform(try makeRequest(path: "/v1/admin/pair/status"))
    }

    public func fetchDevices() async throws -> [PairedDeviceInfo] {
        let resp: DevicesListResponse = try await perform(try makeRequest(path: "/v1/admin/devices"))
        return resp.devices
    }

    public func revokeDevice(deviceId: String) async throws {
        let escaped = deviceId.addingPercentEncoding(withAllowedCharacters: .urlPathAllowed) ?? deviceId
        let req = try makeRequest(path: "/v1/admin/devices/\(escaped)/revoke", method: "POST")
        let (data, resp) = try await session.data(for: req)
        guard let http = resp as? HTTPURLResponse else { throw LocalClientError.invalidResponse }
        guard (200...299).contains(http.statusCode) else {
            throw LocalClientError.httpError(http.statusCode, String(data: data, encoding: .utf8) ?? "")
        }
    }

    public func fetchSurfaceRaw(surfaceId: String) async throws -> String {
        let escaped = surfaceId.addingPercentEncoding(withAllowedCharacters: .urlPathAllowed) ?? surfaceId
        let req = try makeRequest(path: "/v1/a2ui/surfaces/\(escaped)")
        let (data, resp) = try await session.data(for: req)
        guard let http = resp as? HTTPURLResponse else { throw LocalClientError.invalidResponse }
        guard (200...299).contains(http.statusCode) else {
            throw LocalClientError.httpError(http.statusCode, String(data: data, encoding: .utf8) ?? "")
        }
        return String(data: data, encoding: .utf8) ?? ""
    }

    public func sendAction(function: String, sessionKey: String) async throws {
        let payload: [String: Any] = [
            "version": a2uiVersion,
            "callAgentFunction": [
                "callId": "mac-\(UUID().uuidString.prefix(8))",
                "surfaceId": missionControlSurfaceId,
                "function": function,
                "arguments": ["session_key": sessionKey],
            ],
        ]
        let body = try JSONSerialization.data(withJSONObject: payload)
        let req = try makeRequest(path: "/v1/a2ui/action", method: "POST", body: body)
        let (data, resp) = try await session.data(for: req)
        guard let http = resp as? HTTPURLResponse else { throw LocalClientError.invalidResponse }
        guard (200...299).contains(http.statusCode) else {
            throw LocalClientError.httpError(http.statusCode, String(data: data, encoding: .utf8) ?? "")
        }
    }

    /// `kept_open` says that this app knows old news of open windows; without it the daemon leaves those out.
    static func streamPath(detailSession: String?) -> String {
        let path = "/v1/a2ui/stream?include_ended=false&kept_open=true"
        guard let encoded = detailSession?.addingPercentEncoding(withAllowedCharacters: .urlQueryAllowed) else { return path }
        return path + "&detail_session=\(encoded)"
    }

    public func streamA2ui(
        detailSession: String?,
        onConnected: @Sendable @escaping () -> Void,
        onDataFrame: @Sendable @escaping (String) -> Void
    ) async throws {
        var req = try makeRequest(path: Self.streamPath(detailSession: detailSession))
        req.setValue("text/event-stream", forHTTPHeaderField: "Accept")

        let (bytes, resp) = try await streamSession.bytes(for: req)
        guard let http = resp as? HTTPURLResponse else { throw LocalClientError.invalidResponse }
        guard (200...299).contains(http.statusCode) else {
            throw LocalClientError.httpError(http.statusCode, "SSE stream rejected")
        }
        onConnected()

        // NOTE: Do NOT use `bytes.lines` — Foundation's AsyncLineSequence skips empty lines
        // and therefore swallows the blank-line (`\n\n`) SSE event delimiter.
        var parser = SseFrameParser()
        for try await byte in bytes {
            if Task.isCancelled { break }
            if let frame = parser.append(byte) {
                onDataFrame(frame)
            }
        }
        if let trailing = parser.flush() {
            onDataFrame(trailing)
        }
    }
}

/// Byte-level Server-Sent Events parser that preserves blank-line (`\n\n` / `\r\n\r\n`) delimiters.
public struct SseFrameParser: Sendable {
    private var lineBuffer: [UInt8] = []
    private var dataLines: [String] = []

    public init() {
        lineBuffer.reserveCapacity(1024)
    }

    public mutating func append(_ byte: UInt8) -> String? {
        if byte == 0x0A { // '\n'
            if lineBuffer.last == 0x0D { // strip '\r'
                lineBuffer.removeLast()
            }
            let line = String(decoding: lineBuffer, as: UTF8.self)
            lineBuffer.removeAll(keepingCapacity: true)
            return processLine(line)
        } else {
            lineBuffer.append(byte)
            return nil
        }
    }

    public mutating func flush() -> String? {
        if !lineBuffer.isEmpty {
            if lineBuffer.last == 0x0D {
                lineBuffer.removeLast()
            }
            let line = String(decoding: lineBuffer, as: UTF8.self)
            lineBuffer.removeAll(keepingCapacity: false)
            _ = processLine(line)
        }
        guard !dataLines.isEmpty else { return nil }
        let payload = dataLines.joined(separator: "\n")
        dataLines.removeAll(keepingCapacity: false)
        return payload
    }

    private mutating func processLine(_ line: String) -> String? {
        if line.isEmpty {
            guard !dataLines.isEmpty else { return nil }
            let payload = dataLines.joined(separator: "\n")
            dataLines.removeAll(keepingCapacity: true)
            return payload
        }
        if line.hasPrefix(":") {
            return nil
        }
        if line.hasPrefix("data:") {
            let raw = String(line.dropFirst(5))
            dataLines.append(raw.hasPrefix(" ") ? String(raw.dropFirst()) : raw)
        }
        return nil
    }
}

extension LocalHerdallClient: AccessAdmin {
    public func readAccess() async throws -> AccessState {
        async let gate = fetchGateConfig()
        async let steering = fetchSteeringConfig()
        async let handoff = fetchHandoffConfig()
        return try await AccessState(gate: gate, steering: steering, handoff: handoff)
    }

    public func send(_ change: AccessChange) async throws {
        switch change {
        case .gate(let patch): _ = try await updateGateConfig(patch)
        case .steering(let patch): _ = try await updateSteeringConfig(patch)
        case .handoff(let patch): _ = try await updateHandoffConfig(patch)
        }
    }
}
