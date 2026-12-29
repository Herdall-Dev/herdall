import Foundation

// When the Mac notifies. Pure: the app posts what these return, tests check every rule.

/// What the user wants to hear about ("Notify me when an agent").
public struct AlertPreferences: Equatable, Sendable {
    public var needsMe: Bool
    public var fails: Bool
    public var isDone: Bool
    public var lowLimit: Bool

    public init(needsMe: Bool = true, fails: Bool = true, isDone: Bool = true, lowLimit: Bool = true) {
        self.needsMe = needsMe
        self.fails = fails
        self.isDone = isDone
        self.lowLimit = lowLimit
    }

    public static let none = AlertPreferences(needsMe: false, fails: false, isDone: false, lowLimit: false)
}

public enum SessionAlertKind: String, Equatable, Sendable {
    case needsYou
    case failed
    case done
}

public struct SessionAlert: Equatable, Sendable {
    public let kind: SessionAlertKind
    public let sessionKey: String
    /// Stable per event, so the same one is never posted twice.
    public let identifier: String
    public let title: String
    /// "api-gateway · Claude"
    public let subtitle: String
    public let body: String
}

/// Turns session updates into alerts. The first update only sets the baseline: starting the app
/// never replays what was already there.
public struct AlertTracker: Sendable {
    public static let defaultLongTurnSeconds = 60

    private struct Seen: Equatable, Sendable {
        let status: SessionStatus
        let waitKey: Int64
    }

    private var seen: [String: Seen]?

    public init() {}

    /// Call on every update, also while everything is switched off, so old events stay old.
    /// `longTurnSeconds` is the daemon's setting; 0 switches off alerts for finished turns.
    public mutating func alerts(
        for sessions: [String: SessionSnapshot],
        preferences: AlertPreferences,
        longTurnSeconds: Int = AlertTracker.defaultLongTurnSeconds
    ) -> [SessionAlert] {
        let before = seen
        seen = sessions.mapValues { Seen(status: $0.status, waitKey: Self.waitKey($0)) }
        guard let before else { return [] }
        return sessions.values
            .sorted { $0.sessionKey < $1.sessionKey }
            .compactMap { session in
                Self.alert(
                    for: session,
                    before: before[session.sessionKey],
                    preferences: preferences,
                    longTurnSeconds: longTurnSeconds
                )
            }
    }

    private static func waitKey(_ session: SessionSnapshot) -> Int64 {
        switch session.status {
        case .waitingInput: return session.waiting.map(\.sinceMs).flatMap { $0 > 0 ? $0 : nil } ?? session.statusChangedAtMs
        case .error: return session.statusChangedAtMs
        default: return 0
        }
    }

    private static func alert(
        for session: SessionSnapshot,
        before: Seen?,
        preferences: AlertPreferences,
        longTurnSeconds: Int
    ) -> SessionAlert? {
        guard !session.muted else { return nil }
        switch session.status {
        case .waitingInput, .error:
            let kind: SessionAlertKind = session.status == .error ? .failed : .needsYou
            // An old error that is back in the list because its window is open.
            guard kind == .needsYou || !session.keptOpen else { return nil }
            guard kind == .failed ? preferences.fails : preferences.needsMe else { return nil }
            let key = waitKey(session)
            guard before != Seen(status: session.status, waitKey: key) else { return nil }
            return make(kind, session, moment: key)
        case .idle, .ended:
            guard before?.status == .running || before?.status == .waitingInput,
                  isWorthDoneAlert(session, preferences: preferences, longTurnSeconds: longTurnSeconds)
            else { return nil }
            return make(.done, session, moment: session.lastEventAtMs)
        case .running, .stale:
            return nil
        }
    }

    /// Same rule as the daemon's push (`is_alertable_state`): 60 seconds or more of unattended work,
    /// any length for a watched session, never after the user stopped the turn.
    static func isWorthDoneAlert(
        _ session: SessionSnapshot,
        preferences: AlertPreferences,
        longTurnSeconds: Int
    ) -> Bool {
        guard !wasCanceledByUser(session.lastTerminationReason) else { return false }
        if session.watched { return true }
        guard preferences.isDone, longTurnSeconds > 0 else { return false }
        if session.status == .ended && session.run == nil { return false }
        return (session.lastTurnDurationMs ?? 0) >= Int64(longTurnSeconds) * 1000
    }

    static func wasCanceledByUser(_ reason: String?) -> Bool {
        guard let reason = reason?.trimmingCharacters(in: .whitespacesAndNewlines).lowercased() else { return false }
        return ["user_canceled", "user_cancelled", "canceled", "cancelled"].contains(reason)
    }

    private static func make(_ kind: SessionAlertKind, _ session: SessionSnapshot, moment: Int64) -> SessionAlert {
        let row = session.inboxRow(seenOutcomes: [:], nowMs: moment)
        let body: String
        switch kind {
        case .needsYou, .failed: body = row.line
        case .done: body = session.outcomeCollapsedLead.map { String($0.prefix(240)) } ?? row.line
        }
        return SessionAlert(
            kind: kind,
            sessionKey: session.sessionKey,
            identifier: "\(kind.rawValue)|\(session.sessionKey)|\(moment)",
            title: "\(titleLead(kind)): \(row.title)",
            subtitle: row.place,
            body: body
        )
    }

    private static func titleLead(_ kind: SessionAlertKind) -> String {
        switch kind {
        case .needsYou: return "Needs you"
        case .failed: return "Failed"
        case .done: return "Done"
        }
    }
}

// MARK: - Low limits

public struct LimitAlert: Equatable, Sendable {
    public let agent: AgentKind
    /// `5h` or `7d`.
    public let window: String
    public let identifier: String
    public let title: String
    public let body: String
}

/// One alert per agent, window and reset period at 25% or less, the same rule as the daemon's push
/// (`src/quota_alerts.rs`). `periodEnds` is stored by the app, so a restart never repeats one.
public struct LimitAlertTracker: Equatable, Sendable {
    /// Older numbers never raise an alert.
    static let maxAgeMs: Int64 = 10 * 60_000
    private static let hourMs: Int64 = 3_600_000

    /// "claude.5h" to the end of the reset period that was already alerted.
    public private(set) var periodEnds: [String: Int64]

    public init(periodEnds: [String: Int64] = [:]) {
        self.periodEnds = periodEnds
    }

    public mutating func alerts(
        for quotas: [AgentQuota],
        nowMs: Int64,
        timeZone: TimeZone = .current
    ) -> [LimitAlert] {
        var result: [LimitAlert] = []
        for quota in quotas where nowMs - quota.updatedAtMs <= Self.maxAgeMs {
            for window in quota.visibleWindows(nowMs: nowMs) {
                guard let (usualMs, furthestMs) = Self.lengths(window.label),
                      window.remainingPct <= lowLimitPercent,
                      window.resetsAtMs.map({ $0 > nowMs }) ?? true
                else { continue }
                // Reported resets drift, so periods are told apart by their middle.
                let end = min(window.resetsAtMs ?? nowMs + usualMs, nowMs + furthestMs)
                let middle = window.resetsAtMs == nil ? nowMs : end - usualMs / 2
                let id = "\(quota.agent.rawValue).\(window.label)"
                if let known = periodEnds[id], middle < known { continue }
                periodEnds[id] = end
                result.append(LimitAlert(
                    agent: quota.agent,
                    window: window.label,
                    identifier: "limit.\(id).\(end)",
                    title: window.remainingPct <= 0
                        ? "\(quota.agent.plainName) hit its limit"
                        : "\(quota.agent.plainName): \(window.remainingPct)% left",
                    body: Self.body(window, nowMs: nowMs, timeZone: timeZone)
                ))
            }
        }
        return result
    }

    private static func lengths(_ label: String) -> (usual: Int64, furthest: Int64)? {
        switch label {
        case "5h": return (5 * hourMs, 24 * hourMs)
        case "7d": return (7 * 24 * hourMs, 31 * 24 * hourMs)
        default: return nil
        }
    }

    private static func body(_ window: QuotaWindow, nowMs: Int64, timeZone: TimeZone) -> String {
        let untilReset = window.resetsAtMs.map { $0 - nowMs }
        let isLongerThanUsual = (untilReset ?? 0) > 5 * hourMs + hourMs / 4
        let name: String
        switch window.label {
        case "5h": name = isLongerThanUsual ? "Usage limit." : "5-hour limit."
        default: name = "Weekly limit."
        }
        guard let resetsAtMs = window.resetsAtMs else { return name }
        return "\(name) Resets \(resetTimeLabel(resetsAtMs, nowMs: nowMs, timeZone: timeZone))."
    }
}

/// "at 16:40", or "Fri at 13:00" when the clock alone could mean another day.
public func resetTimeLabel(_ resetsAtMs: Int64, nowMs: Int64, timeZone: TimeZone = .current) -> String {
    let formatter = DateFormatter()
    formatter.locale = Locale(identifier: "en_US_POSIX")
    formatter.timeZone = timeZone
    formatter.dateFormat = resetsAtMs - nowMs <= 12 * 3_600_000 ? "'at' HH:mm" : "EEE 'at' HH:mm"
    return formatter.string(from: Date(timeIntervalSince1970: Double(resetsAtMs) / 1000))
}
