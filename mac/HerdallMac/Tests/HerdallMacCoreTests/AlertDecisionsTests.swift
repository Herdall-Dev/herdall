@testable import HerdallMacCore
import XCTest

final class AlertDecisionsTests: XCTestCase {
    private let now: Int64 = 1_798_020_000_000 // Wed 2026-12-23 10:00 UTC
    private let hour: Int64 = 3_600_000

    private func session(_ status: String, _ extra: [String: Any] = [:]) throws -> [String: SessionSnapshot] {
        var json: [String: Any] = [
            "session_key": "a", "agent": "claude", "surface": "cli", "project_name": "docs",
            "agent_title": "Rewrite the install guide", "status": status,
            "status_changed_at_ms": now, "last_event_at_ms": now,
        ]
        json.merge(extra) { $1 }
        let snap = try JSONDecoder().decode(SessionSnapshot.self, from: JSONSerialization.data(withJSONObject: json))
        return ["a": snap]
    }

    private func alerts(
        _ before: [String: SessionSnapshot],
        _ after: [String: SessionSnapshot],
        _ preferences: AlertPreferences = AlertPreferences(),
        longTurnSeconds: Int = 60
    ) -> [SessionAlert] {
        var tracker = AlertTracker()
        XCTAssertTrue(tracker.alerts(for: before, preferences: preferences).isEmpty, "the first update is the baseline")
        return tracker.alerts(for: after, preferences: preferences, longTurnSeconds: longTurnSeconds)
    }

    private func done(_ ms: Int64?, _ extra: [String: Any] = [:]) throws -> [String: SessionSnapshot] {
        try session("idle", (ms.map { ["last_turn_duration_ms": $0] } ?? [:]).merging(extra) { $1 })
    }

    // MARK: Finished turns

    func testAnOrdinaryTurnOfAMinuteOrMoreAlerts() throws {
        let running = try session("running")
        XCTAssertTrue(alerts(running, try done(59_999)).isEmpty)
        XCTAssertTrue(alerts(running, try done(nil)).isEmpty)
        let hit = alerts(running, try done(60_000, ["last_outcome_preview": "The guide starts with Homebrew."]))
        XCTAssertEqual(hit.map(\.kind), [.done])
        XCTAssertEqual(hit[0].title, "Done: Rewrite the install guide")
        XCTAssertEqual(hit[0].subtitle, "docs · Claude")
        XCTAssertEqual(hit[0].body, "The guide starts with Homebrew.")
    }

    func testStoppedMutedAndUnwantedTurnsStayQuiet() throws {
        let running = try session("running")
        for reason in ["user_canceled", "user_cancelled", "Canceled", "cancelled"] {
            XCTAssertTrue(alerts(running, try done(90_000, ["last_termination_reason": reason, "watched": true])).isEmpty)
        }
        XCTAssertEqual(alerts(running, try done(90_000, ["last_termination_reason": "completed"])).count, 1)
        XCTAssertTrue(alerts(running, try done(90_000, ["muted": true])).isEmpty)
        XCTAssertTrue(alerts(running, try done(90_000), AlertPreferences(isDone: false)).isEmpty)
        XCTAssertTrue(alerts(running, try done(90_000), longTurnSeconds: 0).isEmpty)
        XCTAssertTrue(alerts(running, try done(90_000), longTurnSeconds: 120).isEmpty)
    }

    func testAWatchedTurnAlertsAtAnyLength() throws {
        let running = try session("running", ["watched": true])
        XCTAssertEqual(alerts(running, try done(4_000, ["watched": true]), AlertPreferences(isDone: false)).count, 1)
    }

    func testAnEndedSessionAlertsOnlyForACustomRun() throws {
        let running = try session("running")
        XCTAssertTrue(alerts(running, try session("ended", ["last_turn_duration_ms": 90_000])).isEmpty)
        XCTAssertEqual(alerts(running, try session("ended", ["last_turn_duration_ms": 90_000, "run": ["title": "Nightly evals"]])).count, 1)
    }

    func testAnAlreadyFinishedSessionNeverAlertsAgain() throws {
        XCTAssertTrue(alerts(try done(90_000), try done(90_000)).isEmpty)
        XCTAssertTrue(alerts([:], try done(90_000)).isEmpty)
    }

    // MARK: Needs you and failed

    private func waiting(since: Int64, _ extra: [String: Any] = [:]) throws -> [String: SessionSnapshot] {
        try session("waiting_input", [
            "waiting": ["reason": "permission", "tool_name": "Bash", "target_summary": "npm test", "since_ms": since],
        ].merging(extra) { $1 })
    }

    func testEachWaitAlertsOnce() throws {
        var tracker = AlertTracker()
        let on = AlertPreferences()
        XCTAssertTrue(tracker.alerts(for: try session("running"), preferences: on).isEmpty)
        let first = tracker.alerts(for: try waiting(since: now), preferences: on)
        XCTAssertEqual(first.map(\.title), ["Needs you: Rewrite the install guide"])
        XCTAssertEqual(first[0].body, "Wants to run npm test")
        XCTAssertTrue(tracker.alerts(for: try waiting(since: now), preferences: on).isEmpty)
        XCTAssertEqual(tracker.alerts(for: try waiting(since: now + 5_000), preferences: on).count, 1)
    }

    func testUnmutingAnOldWaitStaysQuiet() throws {
        XCTAssertTrue(alerts(try waiting(since: now, ["muted": true]), try waiting(since: now)).isEmpty)
        XCTAssertTrue(alerts(try session("running"), try waiting(since: now, ["muted": true])).isEmpty)
    }

    func testPreferencesChooseAndOffStillKeepsTheBaseline() throws {
        let running = try session("running")
        XCTAssertTrue(alerts(running, try waiting(since: now), AlertPreferences(needsMe: false)).isEmpty)
        XCTAssertTrue(alerts(running, try session("error"), AlertPreferences(fails: false)).isEmpty)
        XCTAssertEqual(alerts(running, try session("error", ["last_error": "429 quota"])).map(\.body), ["Hit its usage limit"])

        var tracker = AlertTracker()
        _ = tracker.alerts(for: running, preferences: .none)
        _ = tracker.alerts(for: try waiting(since: now), preferences: .none)
        XCTAssertTrue(tracker.alerts(for: try waiting(since: now), preferences: AlertPreferences()).isEmpty)
    }

    // MARK: Low limits

    private func quota(_ windows: [(String, Int, Int64?)], agent: AgentKind = .claude, ageMs: Int64 = 0) -> AgentQuota {
        AgentQuota(
            agent: agent,
            windows: windows.map { QuotaWindow(label: $0.0, remainingPct: $0.1, resetsAtMs: $0.2) },
            updatedAtMs: now - ageMs
        )
    }

    private var utc: TimeZone { TimeZone(identifier: "UTC")! }

    func testALowLimitAlertsOncePerAgentWindowAndPeriod() {
        var tracker = LimitAlertTracker()
        let reset = now + 3 * hour
        XCTAssertTrue(tracker.alerts(for: [quota([("5h", 26, reset)])], nowMs: now, timeZone: utc).isEmpty)
        let first = tracker.alerts(for: [quota([("5h", 24, reset)])], nowMs: now, timeZone: utc)
        XCTAssertEqual(first.map(\.title), ["Claude: 24% left"])
        XCTAssertEqual(first.map(\.body), ["5-hour limit. Resets at 13:00."])
        // Lower, used up, a drifting reset time and a restart all belong to the same period.
        XCTAssertTrue(tracker.alerts(for: [quota([("5h", 0, reset + 90_000)])], nowMs: now, timeZone: utc).isEmpty)
        var restarted = LimitAlertTracker(periodEnds: tracker.periodEnds)
        XCTAssertTrue(restarted.alerts(for: [quota([("5h", 10, reset)])], nowMs: now, timeZone: utc).isEmpty)
        // Another window, another agent and the next period are new.
        XCTAssertEqual(tracker.alerts(for: [quota([("7d", 0, now + 48 * hour)])], nowMs: now, timeZone: utc).map(\.body), ["Weekly limit. Resets Fri at 10:00."])
        XCTAssertEqual(tracker.alerts(for: [quota([("5h", 25, reset)], agent: .codex)], nowMs: now, timeZone: utc).count, 1)
        let later = now + 4 * hour
        let next = AgentQuota(agent: .claude, windows: [QuotaWindow(label: "5h", remainingPct: 20, resetsAtMs: later + 4 * hour)], updatedAtMs: later)
        XCTAssertEqual(tracker.alerts(for: [next], nowMs: later, timeZone: utc).count, 1)
    }

    func testSpendUnknownOldAndPastWindowsNeverAlert() {
        var tracker = LimitAlertTracker()
        let soon = now + hour
        XCTAssertTrue(tracker.alerts(for: [quota([("spend", 0, soon), ("quota", 0, nil), ("5h", 3, now - 1)])], nowMs: now).isEmpty)
        XCTAssertTrue(tracker.alerts(for: [quota([("5h", 3, soon)], ageMs: 10 * 60_000 + 1)], nowMs: now).isEmpty)
        XCTAssertEqual(tracker.alerts(for: [quota([("5h", 0, nil)])], nowMs: now).map(\.body), ["5-hour limit."])
    }

    func testAResetFarBeyondTheWindowAlertsOnce() {
        var tracker = LimitAlertTracker()
        let reset = now + 20 * hour
        var sent = 0
        for step in 0..<20 {
            let at = now + Int64(step) * hour
            let q = AgentQuota(agent: .antigravity, windows: [QuotaWindow(label: "5h", remainingPct: 0, resetsAtMs: reset)], updatedAtMs: at)
            sent += tracker.alerts(for: [q], nowMs: at, timeZone: utc).count
        }
        XCTAssertEqual(sent, 1)
    }
}
