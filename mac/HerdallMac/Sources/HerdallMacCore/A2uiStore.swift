import Foundation

public let missionControlSurfaceId = "mission_control"
public let sessionDetailSurfacePrefix = "session_detail:"
public let a2uiVersion = "1.0"

/// Reactive A2UI v1.0 RFC 6901 JSON Pointer surface store for macOS.
public final class A2uiStore {
    private var surfaces: [String: [String: Any]] = [:]
    private var activeDetailSurfaceId: String?
    private let decoder = JSONDecoder()

    public private(set) var missionState: MissionControlState = MissionControlState()
    public private(set) var detailState: SessionDetailState?

    public init() {}

    public func reset() {
        surfaces.removeAll()
        missionState = MissionControlState()
        detailState = nil
    }

    public func setWatchedDetailSession(_ sessionKey: String?) {
        activeDetailSurfaceId = sessionKey.map { "\(sessionDetailSurfacePrefix)\($0)" }
        if let active = activeDetailSurfaceId {
            projectDetail(surfaceId: active)
        } else {
            detailState = nil
        }
    }

    @discardableResult
    public func applyRawJson(_ rawJson: String) -> Bool {
        guard let data = rawJson.data(using: .utf8),
              let obj = try? JSONSerialization.jsonObject(with: data) as? [String: Any]
        else { return false }

        guard (obj["version"] as? String) == a2uiVersion else { return false }

        var changed = false
        if let create = obj["createSurface"] as? [String: Any],
           let surfaceId = create["surfaceId"] as? String
        {
            let model = (create["dataModel"] as? [String: Any]) ?? [:]
            surfaces[surfaceId] = model
            reprojectSurface(surfaceId)
            changed = true
        }

        if let update = obj["updateDataModel"] as? [String: Any],
           let surfaceId = update["surfaceId"] as? String,
           let path = update["path"] as? String
        {
            let current = surfaces[surfaceId] ?? [:]
            let value = update["value"] ?? NSNull()
            surfaces[surfaceId] = Self.applyPointerUpdate(root: current, path: path, value: value)
            reprojectSurface(surfaceId)
            changed = true
        }

        if let del = obj["deleteSurface"] as? [String: Any],
           let surfaceId = del["surfaceId"] as? String
        {
            surfaces.removeValue(forKey: surfaceId)
            if surfaceId == missionControlSurfaceId {
                missionState = MissionControlState()
            } else if surfaceId == activeDetailSurfaceId {
                detailState = nil
            }
            changed = true
        }

        return changed
    }

    private func reprojectSurface(_ surfaceId: String) {
        if surfaceId == missionControlSurfaceId {
            projectMissionControl()
        } else if surfaceId == activeDetailSurfaceId {
            projectDetail(surfaceId: surfaceId)
        }
    }

    private func decodeValue<T: Decodable>(_ raw: Any?) -> T? {
        guard let raw, !(raw is NSNull) else { return nil }
        guard JSONSerialization.isValidJSONObject(raw),
              let data = try? JSONSerialization.data(withJSONObject: raw)
        else { return nil }
        return try? decoder.decode(T.self, from: data)
    }

    private func projectMissionControl() {
        guard let root = surfaces[missionControlSurfaceId] else { return }
        let host: HostInfo = decodeValue(root["host"]) ?? HostInfo()
        let summary: MissionSummary = decodeValue(root["summary"]) ?? MissionSummary()
        let attention: [AttentionItem] = decodeValue(root["attention"]) ?? []
        let order: [String] = decodeValue(root["order"]) ?? []

        var sessions: [String: SessionSnapshot] = [:]
        if let sessionsObj = root["sessions"] as? [String: Any] {
            for (k, v) in sessionsObj {
                if let snap: SessionSnapshot = decodeValue(v) {
                    sessions[k] = snap
                }
            }
        }

        var quotas: [AgentQuota] = []
        if let quotasArr = root["quotas"] as? [Any] {
            for item in quotasArr {
                if let q: AgentQuota = decodeValue(item) {
                    quotas.append(q)
                }
            }
        }

        let flightLog: DailyFlightLog = decodeValue(root["flight_log"]) ?? DailyFlightLog()

        var next = MissionControlState()
        next.host = host
        next.summary = summary
        next.attention = attention
        next.sessions = sessions
        next.order = order
        next.quotas = quotas
        next.flightLog = flightLog
        next.isInitialLoaded = true
        missionState = next
    }

    private func projectDetail(surfaceId: String) {
        guard let root = surfaces[surfaceId],
              let session: SessionSnapshot = decodeValue(root["session"])
        else { return }
        let events: [CanonicalEvent] = decodeValue(root["events"]) ?? []
        let milestones: [Milestone] = decodeValue(root["milestones"]) ?? []
        detailState = SessionDetailState(
            surfaceId: surfaceId,
            session: session,
            events: events,
            milestones: milestones
        )
    }

    /// Applies a "More time" response to the projected state right away, before the daemon's
    /// snapshot update lands. Only moves a deadline forward, so a late or stale response never
    /// shortens it; the next update from the daemon's data model is authoritative. Mirrors the
    /// KMP `A2uiStore.applyGateExpiry`.
    @discardableResult
    public func applyGateExpiry(gateId: String, expiresAtMs: Int64, maxExpiresAtMs: Int64?) -> Bool {
        func patch(_ raw: Any?) -> [String: Any]? {
            guard var session = raw as? [String: Any],
                  var waiting = session["waiting"] as? [String: Any],
                  var gate = waiting["gate"] as? [String: Any],
                  (gate["gate_id"] as? String) == gateId
            else { return nil }
            let current = (gate["expires_at_ms"] as? NSNumber)?.int64Value ?? 0
            guard expiresAtMs > current else { return nil }
            gate["expires_at_ms"] = NSNumber(value: expiresAtMs)
            if let maxExpiresAtMs {
                gate["max_expires_at_ms"] = NSNumber(value: maxExpiresAtMs)
            }
            waiting["gate"] = gate
            session["waiting"] = waiting
            return session
        }

        var changed = false
        if var mission = surfaces[missionControlSurfaceId],
           var sessions = mission["sessions"] as? [String: Any]
        {
            var missionChanged = false
            for (key, raw) in sessions {
                if let patched = patch(raw) {
                    sessions[key] = patched
                    missionChanged = true
                }
            }
            if missionChanged {
                mission["sessions"] = sessions
                surfaces[missionControlSurfaceId] = mission
                projectMissionControl()
                changed = true
            }
        }
        if let active = activeDetailSurfaceId,
           var detail = surfaces[active],
           let patched = patch(detail["session"])
        {
            detail["session"] = patched
            surfaces[active] = detail
            projectDetail(surfaceId: active)
            changed = true
        }
        return changed
    }

    public static func unescapePointerToken(_ token: String) -> String {
        token
            .replacingOccurrences(of: "~1", with: "/")
            .replacingOccurrences(of: "~0", with: "~")
    }

    public static func applyPointerUpdate(
        root: [String: Any],
        path: String,
        value: Any
    ) -> [String: Any] {
        let trimmed = path.trimmingCharacters(in: .whitespacesAndNewlines)
        if trimmed.isEmpty || trimmed == "/" {
            return (value as? [String: Any]) ?? [:]
        }
        let withoutSlash = trimmed.hasPrefix("/") ? String(trimmed.dropFirst()) : trimmed
        let segments = withoutSlash.split(separator: "/", omittingEmptySubsequences: false)
            .map { unescapePointerToken(String($0)) }
        return setNested(root, segments: segments, index: 0, value: value)
    }

    private static func setNested(
        _ obj: [String: Any],
        segments: [String],
        index: Int,
        value: Any
    ) -> [String: Any] {
        let key = segments[index]
        var next = obj
        if index == segments.count - 1 {
            if value is NSNull {
                next.removeValue(forKey: key)
            } else {
                next[key] = value
            }
        } else {
            let child = (next[key] as? [String: Any]) ?? [:]
            next[key] = setNested(child, segments: segments, index: index + 1, value: value)
        }
        return next
    }
}
